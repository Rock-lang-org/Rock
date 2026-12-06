//! `const` items during collection: registration, name resolution, and
//! same-scope conflict checks.
//!
//! Current-crate consts are not evaluated during collection: array lengths and
//! const generic arguments record `ArrayLen::Const(DefId)` / `Type::ConstItem(DefId)`,
//! and the ordinary `lower` + `infer` pipeline lowers, type-checks, evaluates,
//! and normalizes them. Dependency consts arrive pre-evaluated in their
//! artifact interface.

use std::collections::{HashMap, HashSet};

use crate::ast;
use crate::collect::context::CollectContext;
use crate::collect::item_index::ItemIndex;
use crate::crate_system::CrateContext;
use crate::hir::HirConst;
use crate::ids::DefId;
use crate::lexer::Span;
use crate::type_lowering::ConstLength;

#[derive(Debug, Clone)]
struct ConstMeta {
    name: ast::Ident,
    /// Crate-relative path of the declaring module.
    module_path: Vec<String>,
}

#[derive(Default)]
pub(crate) struct ConstTable {
    /// Current-crate top-level const metadata (for conflict diagnostics).
    sources: HashMap<DefId, ConstMeta>,
    /// Current-crate const item IDs (top-level, impl associated, trait default).
    local_ids: HashSet<DefId>,
    /// Pre-evaluated dependency const values loaded from extern crates.
    values: HashMap<DefId, HirConst>,
    /// Current-crate top-level consts by crate-relative and crate-qualified path.
    paths: HashMap<String, DefId>,
    /// First type-position use span for each const referenced as a length or
    /// const generic argument.
    length_uses: HashMap<DefId, Span>,
}

impl ConstTable {
    pub(crate) fn is_const(&self, id: DefId) -> bool {
        self.values.contains_key(&id) || self.local_ids.contains(&id)
    }

    pub(crate) fn into_parts(
        self,
    ) -> (
        HashMap<DefId, HirConst>,
        HashSet<DefId>,
        HashMap<DefId, Span>,
    ) {
        (self.values, self.local_ids, self.length_uses)
    }
}

impl CollectContext {
    /// Registers the current crate's top-level consts and the evaluated
    /// consts of every dependency.
    pub(crate) fn seed_consts(&mut self, item_index: &ItemIndex, crate_ctx: &CrateContext) {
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
            self.consts.local_ids.insert(id);
            self.consts.sources.insert(
                id,
                ConstMeta {
                    name: indexed.decl.name.clone(),
                    module_path: indexed.module_path.clone(),
                },
            );
        }
        for dependency in crate_ctx.extern_crates() {
            let interface = dependency.metadata().interface();
            for (id, value) in &interface.consts {
                self.consts.values.insert(*id, value.clone());
            }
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

    /// A const may not share its name with a variant declared in or explicitly
    /// imported into its module, since a bare use could mean either. Prelude
    /// and glob imports yield to the const instead, as they do to any local
    /// declaration.
    pub(crate) fn report_const_variant_conflicts(&mut self) {
        let mut conflicts = Vec::new();
        for (id, source) in &self.consts.sources {
            let name = &source.name.name;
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
                    source.name.span.clone(),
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
                    source.name.span.clone(),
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
        method_ids: &HashMap<String, DefId>,
    ) {
        for (_, signature) in &imp.signatures {
            if !ast::is_const_member_name(&signature.name.name) {
                continue;
            }
            if let Some(&id) = method_ids.get(&signature.name.name) {
                self.consts.local_ids.insert(id);
            }
        }
    }

    /// Registers the default values of the consts written in a trait.
    pub(crate) fn register_trait_consts(
        &mut self,
        decl: &ast::TraitDecl,
        method_ids: &HashMap<String, DefId>,
    ) {
        for (_, signature) in &decl.signatures {
            if !ast::is_const_member_name(&signature.name.name) {
                continue;
            }
            let has_default = decl
                .methods
                .iter()
                .any(|(name, _)| name.name == signature.name.name);
            if !has_default {
                continue;
            }
            if let Some(&id) = method_ids.get(&signature.name.name) {
                self.consts.local_ids.insert(id);
            }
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

    /// The top-level const a bare or qualified path names from `module_path`, if any.
    pub(crate) fn resolve_const_path(
        &self,
        segments: &[String],
        module_path: &[String],
    ) -> Option<DefId> {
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

    /// The length a const used in a type denotes, for `TypeLoweringContext`.
    pub(crate) fn const_length_for_name(&mut self, name: &str, span: Span) -> Option<ConstLength> {
        let module_path = self.current_const_module_path();
        let id = self.resolve_const_path(&[name.to_string()], &module_path)?;
        self.record_type_reference_to_const(span.clone(), id);
        if let Some(value) = self.consts.values.get(&id) {
            return Some(const_length(name, value));
        }
        self.consts.length_uses.entry(id).or_insert(span);
        Some(ConstLength::Const(id))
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
