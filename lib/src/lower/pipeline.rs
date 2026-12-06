use crate::ast;
use crate::collect::item_index::ModuleKind;
use crate::collect::Declarations;
use crate::crate_system::CrateContext;
use crate::infer::PartialHir;
use crate::lower::body_lowerer::BodyLowerer;
use crate::lower::module_context::ModuleLoweringContext;
use crate::lower::session::LoweringSessionServices;
use crate::lower::traits::coherence::CoherencePhase;
use crate::lower::traits::conformance::TraitConformancePhase;
use crate::lower::{Lowerer, ResolveError};

pub(crate) struct LoweringPipeline<'a> {
    program: &'a ast::Program,
    crate_ctx: &'a CrateContext,
    current_crate_name: Option<&'a str>,
}

impl<'a> LoweringPipeline<'a> {
    pub(crate) fn new(
        program: &'a ast::Program,
        crate_ctx: &'a CrateContext,
        current_crate_name: Option<&'a str>,
    ) -> Self {
        Self {
            program,
            crate_ctx,
            current_crate_name,
        }
    }

    pub(crate) fn lower_from_declarations(
        self,
        decls: Declarations,
    ) -> Result<PartialHir, Vec<ResolveError>> {
        let mut lowerer = Lowerer::from_declarations(decls)?;
        let session = LoweringSessionServices::new(
            self.crate_ctx,
            self.current_crate_name,
            self.program.module.filepath.as_deref(),
        );
        session.prepare_lowerer(&mut lowerer);
        lowerer.refresh_type_display_context();
        self.prepare_traits(&mut lowerer);
        self.lower_current_crate_bodies(&mut lowerer);
        finish_lowering(lowerer)
    }

    fn prepare_traits(&self, lowerer: &mut Lowerer) {
        TraitConformancePhase::prepare_explicit_method_selection(lowerer);
        let Some(root_module_id) = lowerer
            .env
            .item_index
            .modules()
            .iter()
            .find(|module| module.kind == ModuleKind::Root)
            .map(|module| module.module_id)
        else {
            lowerer.diagnostics.push_toolchain(
                "missing indexed root module while lowering trait default bodies".to_string(),
            );
            return;
        };
        ModuleLoweringContext::with_qualified_module_context(
            lowerer,
            &self.program.module,
            None,
            |lowerer| lowerer.lower_trait_default_bodies(&self.program.module, root_module_id),
        );
        lowerer.lower_loaded_module_trait_defaults();
        TraitConformancePhase::run(lowerer);
        for (&(_, member), &method) in &lowerer.env.imported_effective_trait_methods {
            if lowerer.env.const_ids.contains(&member) {
                lowerer.env.const_ids.insert(method);
            }
            if let Some(value) = lowerer.env.consts.get(&member).cloned() {
                lowerer.env.consts.entry(method).or_insert(value);
            }
        }
        CoherencePhase::run(lowerer);
    }

    fn lower_current_crate_bodies(&self, lowerer: &mut Lowerer) {
        BodyLowerer::new(lowerer).lower_root_and_loaded_modules(&self.program.module);
    }

}

pub(crate) fn finish_lowering(lowerer: Lowerer) -> Result<PartialHir, Vec<ResolveError>> {
        if lowerer.has_errors() {
            return Err(lowerer.diagnostics.into_errors());
        }
        let items = lowerer.items.into_validated_declarations()?;
        let (functions, _, structs, enums, traits, impls, externs, type_aliases) =
            items.into_id_maps();

        Ok(PartialHir {
            functions,
            structs,
            enums,
            traits,
            impls,
            externs,
            type_aliases,
            engine: lowerer.engine,
            function_type_vars: lowerer.env.function_type_vars,
            constraint_store: lowerer.constraint_store,
            resolver: lowerer.resolver,
            current_def_ids: lowerer.env.current_def_ids,
            root_crate_id: lowerer.env.root_crate_id,
            local_def_ids: lowerer.local_def_ids,
            language_items: lowerer.env.language_items,
            imported_effective_trait_methods: lowerer.env.imported_effective_trait_methods,
            inference_sccs: lowerer.env.inference_sccs.clone(),
            inference_scc_order: lowerer.env.inference_scc_order,
            source_map: lowerer.source_map,
            body_slots: Default::default(),
            consts: lowerer.env.consts,
            const_ids: lowerer.env.const_ids,
            const_length_uses: lowerer.env.const_length_uses,
        })
}

#[cfg(test)]
mod tests;
