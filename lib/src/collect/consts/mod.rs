//! `const` items during collection: registration, name resolution and
//! evaluation.
//!
//! Consts are evaluated here, before any body is lowered, because array
//! lengths and const generic arguments in item signatures and struct fields
//! need their values while those types are lowered. A const is evaluated the
//! first time something needs it, then every remaining one once all
//! declarations are known (struct-valued consts need the struct's fields).

mod evaluate;
mod operators;

use std::collections::{HashMap, HashSet};

use crate::ast;
use crate::collect::context::CollectContext;
use crate::collect::item_index::ItemIndex;
use crate::collect::CollectedIdEnvironment;
use crate::crate_system::CrateContext;
use crate::hir::{HirConst, HirImpl, HirImplReceiverPattern};
use crate::ids::DefId;
use crate::lexer::Span;
use crate::type_lowering::ConstLength;
use crate::types::Type;

use crate::infer::constants::ArithmeticSummary;

/// Where a const is declared, which decides what `Self` means in it.
#[derive(Debug, Clone)]
pub(crate) enum ConstOwner {
    Module,
    Impl { self_ty: Type },
    Trait,
}

#[derive(Debug, Clone)]
pub(crate) struct ConstSource {
    pub(crate) decl: ast::ConstDecl,
    /// Crate-relative path of the declaring module.
    pub(crate) module_path: Vec<String>,
    pub(crate) owner: ConstOwner,
}

#[derive(Default)]
pub(crate) struct ConstTable {
    sources: HashMap<DefId, ConstSource>,
    values: HashMap<DefId, HirConst>,
    /// Consts being evaluated, outermost first, to report cycles.
    in_progress: Vec<DefId>,
    failed: HashSet<DefId>,
    operators: HashMap<DefId, ArithmeticSummary>,
    /// `Type::NAME` consts by the owner type's head (arguments dropped).
    associated: HashMap<(Type, String), DefId>,
    /// Current-crate top-level consts by crate-relative and crate-qualified path.
    paths: HashMap<String, DefId>,
    local_operators: operators::LocalOperators,
}

impl ConstTable {
    pub(crate) fn is_const(&self, id: DefId) -> bool {
        self.values.contains_key(&id) || self.sources.contains_key(&id)
    }

    pub(crate) fn into_values(self) -> HashMap<DefId, HirConst> {
        self.values
    }
}

/// The type an associated const's owner is keyed by: its head, without
/// arguments, so `Pair::MAX` finds the const of `impl Pair T`.
pub(crate) fn owner_head(ty: &Type) -> Type {
    match ty {
        Type::Struct { id, .. } => Type::Struct {
            id: *id,
            args: Vec::new(),
        },
        Type::Enum { id, .. } => Type::Enum {
            id: *id,
            args: Vec::new(),
        },
        ty => ty.clone(),
    }
}

impl CollectContext {
    /// Registers the current crate's top-level consts and the evaluated
    /// consts and operator summaries of every dependency.
    pub(crate) fn seed_consts(
        &mut self,
        item_index: &ItemIndex,
        ids: &CollectedIdEnvironment,
        crate_ctx: &CrateContext,
    ) {
        self.consts.local_operators = operators::LocalOperators::new(item_index, ids);
        for (id, indexed) in item_index.indexed_consts() {
            self.report_const_item_conflicts(item_index, id, &indexed.decl);
            let relative = indexed
                .module_path
                .iter()
                .cloned()
                .chain(std::iter::once(indexed.decl.name.name.clone()))
                .collect::<Vec<_>>()
                .join("::");
            if let Some(crate_name) = &self.current_crate_name {
                self.consts
                    .paths
                    .insert(format!("{crate_name}::{relative}"), id);
            }
            self.consts.paths.insert(relative, id);
            self.consts.sources.insert(
                id,
                ConstSource {
                    decl: indexed.decl.clone(),
                    module_path: indexed.module_path.clone(),
                    owner: ConstOwner::Module,
                },
            );
        }
        for dependency in crate_ctx.extern_crates() {
            let interface = dependency.metadata().interface();
            self.consts.local_operators.dependency_methods.extend(
                interface
                    .effective_trait_methods
                    .iter()
                    .map(|(&key, &method)| (key, method)),
            );
            for (id, value) in &interface.consts {
                self.consts.values.insert(*id, value.clone());
            }
            for imp in interface.impls.values() {
                let HirImplReceiverPattern::Exact(self_ty) = &imp.receiver_pattern else {
                    continue;
                };
                for (name, method) in &imp.methods {
                    if interface.consts.contains_key(&method.id) {
                        self.consts
                            .associated
                            .insert((owner_head(self_ty), name.clone()), method.id);
                    }
                }
            }
            self.consts.operators.extend(
                interface
                    .impls
                    .values()
                    .flat_map(|implementation| implementation.methods.values())
                    .filter_map(|method| {
                        Some((method.id, method.constant_arithmetic.as_ref()?.clone()))
                    }),
            );
        }
    }

    /// A SCREAMING_CASE name can also spell a type, so a const and a type
    /// item of one module may not share it: a use could mean either.
    fn report_const_item_conflicts(
        &mut self,
        item_index: &ItemIndex,
        id: DefId,
        decl: &ast::ConstDecl,
    ) {
        use crate::collect::item_index::ItemKind;
        let Some(module_id) = item_index.get(id).map(|item| item.module_id) else {
            return;
        };
        for other in item_index.defs_named(&decl.name.name) {
            let Some(item) = item_index.get(*other) else {
                continue;
            };
            if item.def_id == id || item.module_id != module_id {
                continue;
            }
            let kind = match item.kind {
                ItemKind::Struct => "struct",
                ItemKind::Enum => "enum",
                ItemKind::Trait => "trait",
                ItemKind::NewType => "type alias",
                ItemKind::Function | ItemKind::FunctionSignature => "const",
                _ => continue,
            };
            // Report a pair of consts once, at the later one.
            if kind == "const" && item.def_id > id {
                continue;
            }
            self.push_error_with_span(
                format!(
                    "name conflict: const '{}' and {kind} '{}' are both declared in this module",
                    decl.name.name, item.name
                ),
                decl.name.span.clone(),
            );
        }
    }

    /// A const may not share its name with a variant imported into its
    /// module, since a bare use could mean either. Prelude and glob imports
    /// yield to the const instead, as they do to any local declaration.
    pub(crate) fn report_const_variant_conflicts(&mut self) {
        let mut conflicts = Vec::new();
        for (id, source) in &self.consts.sources {
            if !matches!(source.owner, ConstOwner::Module) {
                continue;
            }
            let name = &source.decl.name.name;
            let mut keys = vec![if source.module_path.is_empty() {
                name.clone()
            } else {
                format!("{}::{name}", source.module_path.join("::"))
            }];
            if let Some(crate_name) = &self.current_crate_name {
                keys.push(
                    std::iter::once(crate_name.clone())
                        .chain(source.module_path.iter().cloned())
                        .chain(std::iter::once(name.clone()))
                        .collect::<Vec<_>>()
                        .join("::"),
                );
            }
            // A variant of an enum declared in the same module.
            let module = source.module_path.join("::");
            let sibling_variant = self
                .enums
                .values()
                .filter(|enumeration| enumeration.id.crate_id == id.crate_id)
                .find_map(|enumeration| {
                    let path = self
                        .names
                        .canonical_name(enumeration.id)
                        .unwrap_or(enumeration.name.as_str());
                    let path = self
                        .current_crate_name
                        .as_ref()
                        .and_then(|crate_name| path.strip_prefix(&format!("{crate_name}::")))
                        .unwrap_or(path);
                    let enum_module = path.rsplit_once("::").map_or("", |(module, _)| module);
                    (enum_module == module
                        && enumeration
                            .variants
                            .iter()
                            .any(|variant| variant.name == *name))
                    .then(|| crate::type_services::display::short_item_name(path).to_string())
                });
            if let Some(owner) = sibling_variant {
                conflicts.push((
                    format!(
                        "name conflict: const '{name}' and the variant '{owner}::{name}' are both declared in this module"
                    ),
                    source.decl.name.span.clone(),
                ));
                continue;
            }
            if let Some(alias) = keys
                .iter()
                .find_map(|key| self.variant_aliases.get(key))
                .filter(|alias| !alias.fallback)
            {
                let owner = self
                    .names
                    .canonical_name(alias.enum_id)
                    .map(|name| crate::type_services::display::short_item_name(name).to_string())
                    .unwrap_or_else(|| "enum".to_string());
                conflicts.push((
                    format!(
                        "name conflict: const '{name}' and the imported variant '{owner}::{}'",
                        alias.variant
                    ),
                    source.decl.name.span.clone(),
                ));
            }
        }
        conflicts.sort_by(|(_, left), (_, right)| {
            (&left.file_path, left.start).cmp(&(&right.file_path, right.start))
        });
        for (message, span) in conflicts {
            self.push_error_with_span(message, span);
        }
    }

    /// Registers the consts written in an impl, keyed by their member ids.
    pub(crate) fn register_impl_consts(
        &mut self,
        imp: &ast::Impl,
        hir_impl: &HirImpl,
        method_ids: &HashMap<String, DefId>,
        module_path: &[String],
    ) {
        let HirImplReceiverPattern::Exact(self_ty) = &hir_impl.receiver_pattern else {
            return;
        };
        for (_, signature) in &imp.signatures {
            let body = imp
                .methods
                .iter()
                .find(|(name, _)| name.name == signature.name.name)
                .map(|(_, body)| body);
            let Some(decl) = ast::ConstDecl::from_member(signature, body) else {
                continue;
            };
            let Some(id) = method_ids.get(&decl.name.name).copied() else {
                continue;
            };
            self.consts
                .associated
                .insert((owner_head(self_ty), decl.name.name.clone()), id);
            self.consts.sources.insert(
                id,
                ConstSource {
                    decl,
                    module_path: module_path.to_vec(),
                    owner: ConstOwner::Impl {
                        self_ty: self_ty.clone(),
                    },
                },
            );
        }
    }

    /// Registers the default values of the consts written in a trait.
    pub(crate) fn register_trait_consts(
        &mut self,
        decl: &ast::TraitDecl,
        method_ids: &HashMap<String, DefId>,
        module_path: &[String],
    ) {
        for (_, signature) in &decl.signatures {
            let body = decl
                .methods
                .iter()
                .find(|(name, _)| name.name == signature.name.name)
                .map(|(_, body)| body);
            let Some(decl) = ast::ConstDecl::from_member(signature, body) else {
                continue;
            };
            if decl.value.is_none() {
                continue;
            }
            let Some(id) = method_ids.get(&decl.name.name).copied() else {
                continue;
            };
            self.consts.sources.insert(
                id,
                ConstSource {
                    decl,
                    module_path: module_path.to_vec(),
                    owner: ConstOwner::Trait,
                },
            );
        }
    }

    /// The crate-relative path of the module being collected.
    pub(crate) fn current_const_module_path(&self) -> Vec<String> {
        let Some(prefix) = self.current_module_prefix() else {
            return Vec::new();
        };
        let mut segments = prefix.split("::").map(str::to_string).collect::<Vec<_>>();
        if segments.first() == self.current_crate_name.as_ref() {
            segments.remove(0);
        }
        segments
    }

    /// The const a path names from `module_path`, if any.
    pub(crate) fn resolve_const_path(
        &self,
        segments: &[String],
        module_path: &[String],
        owner: &ConstOwner,
    ) -> Option<DefId> {
        if let [owner_name, member] = segments {
            if let Some(head) = self.const_owner_type(owner_name, owner) {
                if let Some(id) = self.consts.associated.get(&(head, member.clone())) {
                    return Some(*id);
                }
            }
        }
        let joined = segments.join("::");
        let relative_module = module_path.join("::");
        let mut candidates = Vec::new();
        if !relative_module.is_empty() {
            candidates.push(format!("{relative_module}::{joined}"));
        }
        candidates.push(joined.clone());
        let found = candidates
            .iter()
            .find_map(|path| self.consts.paths.get(path).copied())
            .or_else(|| {
                (!relative_module.is_empty())
                    .then(|| self.names.scoped_module_alias(&relative_module, &joined))
                    .flatten()
                    .or_else(|| {
                        (!relative_module.is_empty())
                            .then(|| {
                                self.names
                                    .canonical_alias(&format!("{relative_module}::{joined}"))
                            })
                            .flatten()
                    })
                    .or_else(|| self.names.canonical_alias(&joined))
                    .filter(|id| self.consts.is_const(*id))
            })
            .or_else(|| {
                let target = self.names.import_alias(&joined)?;
                let target = self
                    .current_crate_name
                    .as_ref()
                    .and_then(|name| target.strip_prefix(&format!("{name}::")))
                    .unwrap_or(target);
                self.consts.paths.get(target).copied().or_else(|| {
                    self.functions
                        .get(target)
                        .map(|function| function.id)
                        .filter(|id| self.consts.is_const(*id))
                })
            })
            .or_else(|| {
                self.functions
                    .get(&joined)
                    .map(|function| function.id)
                    .filter(|id| self.consts.is_const(*id))
            })?;
        Some(found)
    }

    /// The head type `name` denotes as the owner of an associated const.
    fn const_owner_type(&self, name: &str, owner: &ConstOwner) -> Option<Type> {
        if name == "Self" {
            return match owner {
                ConstOwner::Impl { self_ty } => Some(owner_head(self_ty)),
                _ => None,
            };
        }
        if let Some(primitive) = crate::type_lowering::primitive_type_by_name(name) {
            return Some(primitive);
        }
        use crate::type_lowering::{ResolvedNominalType, TypeLoweringContext};
        let qualified = self
            .current_module_prefix()
            .map(|prefix| format!("{prefix}::{name}"));
        match qualified
            .as_deref()
            .and_then(|name| self.resolve_nominal_type(name))
            .or_else(|| self.resolve_nominal_type(name))?
        {
            ResolvedNominalType::Struct(strukt) => Some(Type::Struct {
                id: strukt.id,
                args: Vec::new(),
            }),
            ResolvedNominalType::Enum(enumeration) => Some(Type::Enum {
                id: enumeration.id,
                args: Vec::new(),
            }),
        }
    }

    /// The value of const `id`, evaluating it on first use. `None` after an
    /// error, which is reported once.
    pub(crate) fn const_value(&mut self, id: DefId, use_span: &Span) -> Option<HirConst> {
        if let Some(value) = self.consts.values.get(&id) {
            return Some(value.clone());
        }
        if self.consts.failed.contains(&id) {
            return None;
        }
        let source = self.consts.sources.get(&id)?.clone();
        if let Some(start) = self.consts.in_progress.iter().position(|item| *item == id) {
            let cycle = self.consts.in_progress[start..]
                .iter()
                .filter_map(|item| self.consts.sources.get(item))
                .map(|source| source.decl.name.name.clone())
                .chain(std::iter::once(source.decl.name.name.clone()))
                .collect::<Vec<_>>();
            self.push_error_with_span(
                format!("const cycle: {} depends on itself", cycle.join(" -> ")),
                use_span.clone(),
            );
            for item in &self.consts.in_progress[start..] {
                self.consts.failed.insert(*item);
            }
            return None;
        }
        self.consts.in_progress.push(id);
        let result = evaluate::evaluate_const(self, &source);
        self.consts.in_progress.pop();
        match result {
            Ok(value) => {
                self.consts.values.insert(id, value.clone());
                Some(value)
            }
            Err(error) => {
                // A cycle already reported the error at the use that closed
                // it, and an empty message means a nested failure that was
                // reported where it happened.
                if !self.consts.failed.contains(&id) && !error.message.is_empty() {
                    self.push_error_with_span(error.message, error.span);
                }
                self.consts.failed.insert(id);
                None
            }
        }
    }

    /// Evaluates every const nothing has needed yet.
    pub(crate) fn evaluate_remaining_consts(&mut self) {
        let mut pending = self
            .consts
            .sources
            .iter()
            .filter(|(id, _)| !self.consts.values.contains_key(id))
            .map(|(id, source)| (source.decl.name.span.clone(), *id))
            .collect::<Vec<_>>();
        pending.sort_by(|(left, _), (right, _)| {
            (&left.file_path, left.start).cmp(&(&right.file_path, right.start))
        });
        for (span, id) in pending {
            self.const_value(id, &span);
        }
    }

    /// The length a const used in a type denotes, for `TypeLoweringContext`.
    pub(crate) fn const_length_for_name(&mut self, name: &str, span: Span) -> Option<ConstLength> {
        let module_path = self.current_const_module_path();
        let id = self.resolve_const_path(&[name.to_string()], &module_path, &ConstOwner::Module)?;
        self.record_type_reference_to_const(span.clone(), id);
        let Some(value) = self.const_value(id, &span) else {
            return Some(ConstLength::Reported);
        };
        Some(const_length(name, &value))
    }

    fn record_type_reference_to_const(&mut self, span: Span, id: DefId) {
        use crate::type_lowering::TypeLoweringContext;
        self.record_type_reference(span, crate::source_map::SourceSymbol::Definition(id));
    }
}

/// `value` as an array length, or why it cannot be one.
pub(crate) fn const_length(name: &str, value: &HirConst) -> ConstLength {
    let is_integer = crate::infer::constants::integer_width(&value.ty).is_some();
    match value.value.as_length() {
        Some(length) if is_integer => ConstLength::Value(length),
        _ if is_integer => ConstLength::Invalid(format!(
            "const '{name}' is {}, which is negative and cannot be an array length or const generic argument",
            value.value.display(&value.ty)
        )),
        _ => ConstLength::Invalid(format!(
            "const '{name}' has type {}; an array length or const generic argument must be a non-negative integer",
            value.ty
        )),
    }
}
