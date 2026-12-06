//! Operator methods a `const` initializer can run.
//!
//! An operator in an initializer means what the impl method selected for its
//! operand types does: the compiler gives operator symbols no meaning of its
//! own. Dependencies expose summaries of arithmetic methods. A selected
//! source method is lowered and checked on first use.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::ast::{self, visit::Visitor};
use crate::collect::context::CollectContext;
use crate::collect::item_index::{IndexedImpl, IndexingIds, ItemIndex};
use crate::collect::{CollectedIdEnvironment, DeclarationItems, Declarations};
use crate::ids::{DefId, IdGen};
use crate::infer::constants::ArithmeticSummary;
use crate::lexer::Span;
use crate::lower::{Lowerer, ResolveError};

#[derive(Default)]
pub(super) struct LocalOperators {
    item_index: ItemIndex,
    sources: BTreeMap<DefId, IndexedImpl>,
    members: HashMap<DefId, HashMap<String, DefId>>,
    evaluating_headers: HashSet<DefId>,
    evaluating_methods: HashSet<DefId>,
    summaries: HashMap<DefId, ArithmeticSummary>,
    pub(super) dependency_methods: HashMap<(DefId, DefId), DefId>,
}

impl LocalOperators {
    pub(super) fn new(index: &ItemIndex, ids: &CollectedIdEnvironment) -> Self {
        Self {
            item_index: index.clone(),
            sources: index
                .impl_sources()
                .map(|(id, source)| (id, source.clone()))
                .collect(),
            members: ids.impl_method_ids_by_owner.clone(),
            ..Self::default()
        }
    }
}

impl CollectContext {
    /// Gather candidate headers before selecting. A header may in turn need a
    /// const length; the active set closes cycles spanning items and impls.
    pub(super) fn prepare_const_operator_headers(&mut self, operator: &str, span: &Span) {
        let candidates = self
            .consts
            .local_operators
            .sources
            .iter()
            .filter(|(_, source)| {
                source
                    .decl
                    .methods
                    .iter()
                    .any(|(name, _)| name.name == operator)
            })
            .map(|(&id, source)| (id, source.clone()))
            .collect::<Vec<_>>();
        for (id, source) in candidates {
            if self
                .impls
                .iter()
                .any(|implementation| implementation.id == id)
            {
                continue;
            }
            if !self.consts.local_operators.evaluating_headers.insert(id) {
                self.push_error_with_span(
                    format!("const dependency cycle through the header of operator '{operator}'"),
                    span.clone(),
                );
                continue;
            }
            let prefix = self.const_module_prefix(&source.module_path);
            let frame = self.modules.enter_qualified_prefix(prefix);
            let members = self
                .consts
                .local_operators
                .members
                .get(&id)
                .cloned()
                .unwrap_or_default();
            let implementation =
                crate::collect::headers::build_impl_with_id(self, &source.decl, id, &members);
            self.modules.leave_qualified_prefix(frame);
            self.consts.local_operators.evaluating_headers.remove(&id);
            self.impls.push(implementation);
        }
    }

    fn const_module_prefix(&self, module: &[String]) -> String {
        self.current_crate_name
            .iter()
            .chain(module)
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join("::")
    }

    /// A snapshot uses the ordinary lowering and selection services with
    /// the declaration headers available at this evaluation point.
    pub(super) fn const_operator_lowerer(&self) -> Result<Lowerer, Vec<ResolveError>> {
        let index = &self.consts.local_operators.item_index;
        let indexing_ids = IndexingIds::new_root();
        let tables = self.names.clone().into_resolver_tables();
        let mut resolver = crate::collect::resolver::build_resolver_tables(
            index,
            indexing_ids.root_module_id(),
            self.current_crate_name.as_deref(),
            &tables.export_aliases,
            tables.canonical_import_aliases,
        );
        resolver
            .item_names_by_id
            .extend(tables.canonical_names_by_id);
        for (module, aliases) in tables.scoped_module_aliases {
            resolver
                .scoped_module_aliases
                .entry(module)
                .or_default()
                .extend(aliases);
        }
        resolver.variant_aliases = self.variant_aliases.clone();
        let items = DeclarationItems::from_named_maps_with_aliases(
            self.functions.clone(),
            self.function_sigs.clone(),
            self.structs.clone(),
            self.enums.clone(),
            self.traits.clone(),
            self.impls.clone(),
            self.externs.clone(),
            self.type_aliases.clone(),
            &resolver.item_names_by_id,
        )?;
        let mut lowerer = Lowerer::from_declarations(Declarations {
            indexing_ids,
            item_index: index.clone(),
            resolver,
            current_def_ids: Default::default(),
            language_items: self.language_items.clone(),
            items,
            function_type_vars: self.function_type_vars.clone(),
            infix_precedence: self.infix_precedence.clone(),
            infix_owners: Default::default(),
            #[cfg(test)]
            loaded_module_paths: Default::default(),
            type_vars: self.type_vars.fork_for_probe(),
            inject_prelude: !self.loaded_prelude_export_ids.is_empty(),
            loaded_prelude_export_ids: self.loaded_prelude_export_ids.clone(),
            #[cfg(test)]
            module_file_cache: Default::default(),
            source_modules: Default::default(),
            source_map: Default::default(),
            consts: self.consts.values.clone(),
        })?;
        // Conformance can allocate synthetic default methods in the probe;
        // their IDs must not collide with any of its source declarations.
        let next_local = index
            .items()
            .iter()
            .map(|item| item.def_id.local.0)
            .chain(
                self.consts
                    .local_operators
                    .members
                    .values()
                    .flat_map(|members| members.values().map(|id| id.local.0)),
            )
            .chain(self.traits.values().flat_map(|definition| {
                definition
                    .methods
                    .values()
                    .map(|method| method.id.local.0)
                    .chain(
                        definition
                            .signatures
                            .values()
                            .map(|signature| signature.id.local.0),
                    )
            }))
            .max()
            .map_or(0, |id| id.saturating_add(1));
        lowerer.local_def_ids = IdGen::with_next_raw(next_local);
        lowerer
            .env
            .imported_effective_trait_methods
            .clone_from(&self.consts.local_operators.dependency_methods);
        crate::lower::traits::conformance::TraitConformancePhase::run(&mut lowerer);
        lowerer
            .modules
            .replace_qualified_module_prefix(self.current_module_prefix().as_deref());
        Ok(lowerer)
    }

    pub(super) fn selected_const_operator_summary(
        &mut self,
        impl_id: DefId,
        method_id: DefId,
    ) -> Result<Option<ArithmeticSummary>, Vec<ResolveError>> {
        if let Some(summary) = self.consts.local_operators.summaries.get(&method_id) {
            return Ok(Some(summary.clone()));
        }
        let Some(source) = self.consts.local_operators.sources.get(&impl_id).cloned() else {
            return Ok(None);
        };
        if !self
            .consts
            .local_operators
            .evaluating_methods
            .insert(method_id)
        {
            return Err(vec![ResolveError::with_span(
                "const dependency cycle through an operator method".to_string(),
                source.decl.name.span(),
            )]);
        }
        let summary = self.lower_const_operator_body(&source, impl_id, method_id);
        self.consts
            .local_operators
            .evaluating_methods
            .remove(&method_id);
        let summary = summary?;
        if let Some(summary) = &summary {
            self.consts
                .local_operators
                .summaries
                .insert(method_id, summary.clone());
        }
        Ok(summary)
    }

    fn lower_const_operator_body(
        &mut self,
        source: &IndexedImpl,
        impl_id: DefId,
        method_id: DefId,
    ) -> Result<Option<ArithmeticSummary>, Vec<ResolveError>> {
        let mut dependencies = OperatorBodyDependencies::default();
        if let Some(method) = self
            .consts
            .local_operators
            .members
            .get(&impl_id)
            .and_then(|members| {
                source
                    .decl
                    .methods
                    .iter()
                    .find(|(name, _)| members.get(&name.name) == Some(&method_id))
            })
            .map(|(_, method)| method)
        {
            method.visit(&mut dependencies);
        }

        let self_ty = self
            .impls
            .iter()
            .find(|implementation| implementation.id == impl_id)
            .and_then(|implementation| match &implementation.receiver_pattern {
                crate::hir::HirImplReceiverPattern::Exact(ty) => Some(ty.clone()),
                _ => None,
            });
        let owner = self_ty.map_or(super::ConstOwner::Module, |self_ty| {
            super::ConstOwner::Impl { self_ty }
        });
        for (path, span) in dependencies.const_paths {
            if let Some(id) = self.resolve_const_path(&path, &source.module_path, &owner) {
                if self.const_value(id, &span).is_none() {
                    // Evaluation reported the failure at its source.
                    return Err(Vec::new());
                }
            }
        }
        for operator in dependencies.operators {
            self.prepare_const_operator_headers(&operator.value, &operator.span);
        }

        let mut lowerer = self.const_operator_lowerer()?;
        let prefix = self.const_module_prefix(&source.module_path);
        lowerer
            .modules
            .replace_qualified_module_prefix(Some(&prefix));
        lowerer.lower_impl_methods(&source.decl, impl_id, Some(method_id));
        let mut partial = crate::lower::pipeline::finish_lowering(lowerer)?;
        partial.current_def_ids.insert(impl_id);
        partial.current_def_ids.insert(method_id);
        let summaries = self.operator_summaries();
        let mut resolved = crate::infer::check_const_operator(partial, summaries)?;
        if let Some(summary) = resolved.constant_arithmetic.remove(&method_id) {
            return Ok(Some(summary));
        }
        let Some(method) = resolved
            .program
            .impls
            .get(&impl_id)
            .and_then(|implementation| {
                implementation
                    .methods
                    .values()
                    .find(|method| method.id == method_id)
            })
        else {
            return Ok(None);
        };
        let mut calls = SelectedOperatorCalls::default();
        crate::hir::visit::HirVisitor::visit_block(&mut calls, &method.body);
        for (called_impl, called_method) in calls.0 {
            if !self.consts.operators.contains_key(&called_method) {
                self.selected_const_operator_summary(called_impl, called_method)?;
            }
        }
        let summaries = crate::infer::constants::method_summaries(
            resolved.program.program(),
            self.operator_summaries(),
        );
        Ok(summaries.get(&method_id).cloned())
    }

    fn operator_summaries(&self) -> HashMap<DefId, ArithmeticSummary> {
        self.consts
            .operators
            .iter()
            .map(|(&id, summary)| (id, summary.clone()))
            .chain(
                self.consts
                    .local_operators
                    .summaries
                    .iter()
                    .map(|(&id, summary)| (id, summary.clone())),
            )
            .collect()
    }
}

#[derive(Default)]
struct SelectedOperatorCalls(Vec<(DefId, DefId)>);

impl crate::hir::visit::HirVisitor<crate::hir::AcceptedHir> for SelectedOperatorCalls {
    fn visit_method_target(&mut self, target: &crate::hir::HirMethodCallTarget) {
        if let Some(ids) = target.impl_id().zip(target.method_id()) {
            self.0.push(ids);
        }
    }
}

#[derive(Default)]
struct OperatorBodyDependencies<'a> {
    const_paths: Vec<(Vec<String>, Span)>,
    operators: Vec<&'a ast::Operator>,
}

impl<'a> Visitor<'a> for OperatorBodyDependencies<'a> {
    fn visit_operator(&mut self, operator: &'a ast::Operator) {
        self.operators.push(operator);
    }

    fn visit_operand(&mut self, operand: &'a ast::Operand) {
        let path = match operand {
            ast::Operand::Ident(path) => Some(&path.path),
            ast::Operand::Instance(instance) if instance.fields.is_empty() => {
                Some(&instance.name.path)
            }
            _ => None,
        };
        if let Some(path) = path {
            let names = crate::lower::path_names(path);
            if names
                .last()
                .is_some_and(|name| crate::parser::is_const_name(name))
            {
                let span = Lowerer::full_path_span(path);
                self.const_paths.push((names, span));
            }
        }
        ast::visit::walk_operand(self, operand);
    }

    fn visit_parse_type(&mut self, ty: &'a ast::ParseType) {
        match ty {
            ast::ParseType::Array {
                len: ast::ParseArrayLen::Param(name),
                ..
            } => {
                self.const_paths
                    .push((vec![name.name.clone()], name.span.clone()));
            }
            ast::ParseType::Type(name) if crate::parser::is_const_name(&name.name) => {
                self.const_paths
                    .push((vec![name.name.clone()], name.span.clone()));
            }
            _ => {}
        }
        ast::visit::walk_parse_type(self, ty);
    }
}
