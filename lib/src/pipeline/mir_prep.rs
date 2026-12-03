//! LLVM-free pipeline stages from source frontend through borrow checking and
//! MIR contract validation.

use crate::artifact::fingerprint::product_source_fingerprint;
use crate::artifact::identity::{
    product_dependencies_from_config, product_dependency_crate_identities_from_context,
};
use crate::artifact::{
    CompilerProducts, ProductCrateIdentity, ProductIdRemap, ProductInfixOperator, ProductLinkData,
};
use crate::ast::Program;
use crate::crate_system::DependencyLinkInputs;
use crate::diagnostic::{self, DiagnosticSourceMap, Diagnostics};
use crate::target::Target;
use crate::{analysis, mir, mono};

use super::frontend::{compile_frontend, FrontendOutput};
use super::{CompileOutput, Config, DebugPrint};

pub struct PreparedMirProgram {
    pub ast: Program,
    pub mir_program: mir::MirProgram,
    pub products: Option<CompilerProducts>,
    pub product_id_remap: Option<ProductIdRemap>,
    pub diagnostic_sources: DiagnosticSourceMap,
    pub link_inputs: DependencyLinkInputs,
    pub target: Target,
    pub warnings: Diagnostics,
}

/// Runs frontend, monomorphization, MIR building, borrow checking, and MIR
/// contract validation without touching LLVM.
pub fn prepare_mir_program(
    config: &Config,
    emit_products: bool,
) -> Result<PreparedMirProgram, Diagnostics> {
    let mut frontend = compile_frontend(config)?;
    let warnings = std::mem::take(&mut frontend.analysis.warnings);
    if warnings.has_errors() {
        return Err(warnings);
    }
    let mut timer = crate::timing::PhaseTimer::from_env();
    // Borrow check polymorphic MIR for every function and method in the crate
    // BEFORE reachability pruning and monomorphization, so uninstantiated
    // generic library items cannot bypass borrow checking.
    match build_and_run_polymorphic_borrowck(&frontend) {
        Ok(()) => {}
        Err(errors) => {
            let mut all = warnings;
            all.merge(errors);
            return Err(all);
        }
    }
    timer.lap("poly-borrowck");
    frontend.reachability.prune(&mut frontend.analysis.hir);
    timer.lap("hir-prune");

    match prepare_mir_from_frontend(config, emit_products, frontend) {
        Ok(mut prepared) => {
            prepared.warnings = warnings;
            Ok(prepared)
        }
        Err(errors) => {
            let mut all = warnings;
            all.merge(errors);
            Err(all)
        }
    }
}

/// Validates a crate through borrow checking and MIR contract validation
/// without initializing LLVM or emitting any output files.
pub(super) fn check_impl(config: &Config) -> Result<CompileOutput, Diagnostics> {
    let prepared = prepare_mir_program(config, false)?;
    Ok(CompileOutput {
        ast: prepared.ast,
        products: None,
        warnings: prepared.warnings,
    })
}

fn build_and_run_polymorphic_borrowck(frontend: &FrontendOutput) -> Result<(), Diagnostics> {
    let poly_mir = mir::builder::MirBuilder::build_polymorphic_for_borrowck(
        frontend.analysis.hir.program.program(),
        frontend.analysis.hir.root_crate_id,
        Some(&frontend.analysis.hir.source_map),
        Some(&frontend.analysis.hir.type_context),
    )
    .map_err(|diagnostics| diagnostics.with_sources(&frontend.diagnostic_sources))?;

    let mut type_names = crate::type_services::display::TypeDisplayContext::default();
    type_names.extend_nominal_names(frontend.analysis.hir.program.program());
    mir::borrowck::BorrowChecker::run(&poly_mir, &type_names)
        .map_err(|diagnostics| diagnostics.with_sources(&frontend.diagnostic_sources))
}

fn prepare_mir_from_frontend(
    config: &Config,
    emit_products: bool,
    frontend: FrontendOutput,
) -> Result<PreparedMirProgram, Diagnostics> {
    let FrontendOutput {
        reachability: _,
        analysis: analysis::Analysis { ast, hir, .. },
        crate_ctx: ctx,
        diagnostic_sources,
        loaded_prelude_export_ids,
        infix_precedence,
        infix_owners,
        fingerprint_source_files,
        source_db,
        effective_current_crate_name,
        exported_macros,
        prelude_macros,
        target,
    } = frontend;
    let mut timer = crate::timing::PhaseTimer::from_env();
    let crate_ctx = &ctx;

    let source_fingerprint =
        product_source_fingerprint(config, &source_db, &fingerprint_source_files);
    let mut current_crate_identity =
        ProductCrateIdentity::local(effective_current_crate_name.clone())
            .with_source_fingerprint(source_fingerprint.clone());
    current_crate_identity.target_triple = Some(target.triple.clone());
    let compilation_identity = mono::CompilationIdentityContext::new(
        hir.root_crate_id,
        current_crate_identity.clone(),
        crate_ctx
            .product_crate_ids
            .iter()
            .map(|(identity, crate_id)| (*crate_id, identity.clone()))
            .collect(),
    );

    let (products, product_id_remap) = if emit_products {
        let (mut products, product_id_remap) = CompilerProducts::from_resolved_hir_with_remap(
            current_crate_identity,
            &hir,
            product_dependencies_from_config(config),
            product_dependency_crate_identities_from_context(crate_ctx),
            source_fingerprint,
            ProductLinkData::default(),
        )
        .map_err(|error| {
            let mut diagnostics = Diagnostics::default();
            diagnostics.push(diagnostic::Diagnostic::for_internal(error));
            diagnostics
        })?;
        if config.current_crate_name.as_deref() == Some("std") {
            products.record_prelude_export_ids(
                loaded_prelude_export_ids
                    .iter()
                    .map(|(alias, export)| (alias.clone(), export.clone())),
            );
        }
        products.infix_precedence = infix_precedence
            .into_iter()
            .map(|(name, precedence)| {
                let declaring_crate = infix_owners
                    .get(&name)
                    .cloned()
                    .unwrap_or_else(|| effective_current_crate_name.clone());
                let operator = ProductInfixOperator {
                    precedence,
                    declaring_crate,
                };
                (name, operator)
            })
            .collect();
        products.interface.macros = exported_macros;
        products.interface.prelude_macros = prelude_macros;
        (Some(products), Some(product_id_remap))
    } else {
        (None, None)
    };

    timer.lap("products");

    // Phase 5: Monomorphization and MIR validation
    let mut monomorphized = mono::monomorphize_with_crates(
        hir,
        crate_ctx,
        compilation_identity,
        config.crate_kind,
        config.overflow_checks_enabled(),
    )
    .map_err(|diagnostics| diagnostics.with_sources(&diagnostic_sources))?;
    timer.lap("mono");
    let instance_bodies = mir::builder::MirBuilder::take_mir_instance_bodies(&mut monomorphized)
        .map_err(|diagnostics| diagnostics.with_sources(&diagnostic_sources))?;
    timer.lap("mir-bodies");

    let mir_program = mir::builder::MirBuilder::build_monomorphized_with_instance_bodies(
        &monomorphized,
        &instance_bodies,
    )
    .map_err(|diagnostics| diagnostics.with_sources(&diagnostic_sources))?;
    timer.lap("mir-build");
    if config.has_debug_print(DebugPrint::Mir) {
        println!("{:#?}", mir_program);
    }
    let mut type_names = crate::type_services::display::TypeDisplayContext::default();
    type_names.extend_nominal_names(&monomorphized.program);
    // Not redundant with poly-borrowck, even for non-generic items: polymorphic
    // MIR has no drop glue, so partial moves out of `Drop` types are only caught
    // here, and so are some escaping closures (integration tests
    // `drops::test_*partial_move_from_direct_drop_type_is_rejected`,
    // `closures::test_borrowing_closure_cannot_outlive_inner_scope`).
    if let Err(diagnostics) = mir::borrowck::BorrowChecker::run(&mir_program, &type_names) {
        return Err(diagnostics.with_sources(&diagnostic_sources));
    }
    let agreement = mir::agreement::check_mir_runtime_agreement(&mir_program);
    if !agreement.is_clean() {
        let mut diagnostics = Diagnostics::default();
        diagnostics.push(diagnostic::Diagnostic::for_internal(format!(
            "MIR/codegen agreement failed: {:?}",
            agreement
        )));
        return Err(diagnostics);
    }
    timer.lap("borrowck");

    let link_inputs = crate_ctx.dependency_link_inputs();
    Ok(PreparedMirProgram {
        ast,
        mir_program,
        products,
        product_id_remap,
        diagnostic_sources,
        link_inputs,
        target,
        warnings: Diagnostics::default(),
    })
}
