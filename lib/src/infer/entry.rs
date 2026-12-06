use std::collections::HashMap;

use crate::hir::AcceptedHirProgram;
use crate::ids::DefId;
use crate::lower::ResolveError;

use super::partial_to_program::{canonical_names_for_hir, hir_program_from_partial};
use super::quiescence::drive_inference_to_quiescence;
use super::validation::validate_method_ids;
use super::{authority, constants, generalize, PartialHir, ResolvedHirProgram};

/// Finalize types: apply inference substitutions and generalize.
/// Consumes PartialHir and produces a fully-typed HirProgram.
#[cfg(test)]
pub fn finalize(hir: PartialHir) -> Result<ResolvedHirProgram, Vec<ResolveError>> {
    finalize_with_constant_methods(hir, HashMap::new(), true)
}

/// `overflow_checks` is this compilation's policy; constant arithmetic reads
/// it for every `~OverflowChecks!`, including those in dependency summaries.
pub(crate) fn finalize_with_crates(
    hir: PartialHir,
    ctx: &crate::crate_system::CrateContext,
    overflow_checks: bool,
) -> Result<ResolvedHirProgram, Vec<ResolveError>> {
    let mut summaries = HashMap::new();
    for dependency in ctx.extern_crates() {
        for imp in dependency.metadata().interface().impls.values() {
            for method in imp.methods.values() {
                if let Some(summary) = &method.constant_arithmetic {
                    summaries.insert(method.id, summary.clone());
                }
            }
        }
    }
    finalize_with_constant_methods(hir, summaries, overflow_checks)
}

pub(super) fn finalize_with_constant_methods(
    mut hir: PartialHir,
    summaries: HashMap<DefId, constants::ArithmeticSummary>,
    overflow_checks: bool,
) -> Result<ResolvedHirProgram, Vec<ResolveError>> {
    hir.validate_item_ids()?;
    validate_method_ids(&hir)?;
    let selection_index = crate::selection::SelectionIndex::build(&hir.traits, &hir.impls);
    drive_inference_to_quiescence(&mut hir, &selection_index)?;

    // Methods are not represented in the standalone function SCC map; finish
    // their component-local generalization after all body SCCs quiesce.
    generalize::generalize_methods_only(&mut hir);
    authority::finalize_method_instantiations(&mut hir, &selection_index)?;

    // Phase 6: finalize — replace all remaining TypeVars
    let errors = super::finalize::apply_finalization(&mut hir);
    if !errors.is_empty() {
        return Err(errors);
    }
    let canonical_names_by_id = canonical_names_for_hir(&hir);
    let mut consts = std::mem::take(&mut hir.consts);
    let const_ids = std::mem::take(&mut hir.const_ids);
    let const_length_uses = std::mem::take(&mut hir.const_length_uses);
    let deferred_const_equalities = hir.engine.take_deferred_const_equalities();
    let normalization_env = hir.engine.normalization_env();
    let (mut program, resolver, current_def_ids, root_crate_id, local_def_ids, source_map) =
        hir_program_from_partial(hir, &canonical_names_by_id);
    let authority_errors = program.validate_method_authorities();
    if !authority_errors.is_empty() {
        return Err(authority_errors
            .into_iter()
            .map(ResolveError::non_source)
            .collect());
    }
    constants::evaluate_and_materialize_consts(
        &mut program,
        &current_def_ids,
        &const_ids,
        &const_length_uses,
        &mut consts,
        &summaries,
        &deferred_const_equalities,
        &source_map,
    )?;
    let summaries = constants::method_summaries(&program, summaries);
    let constant_errors =
        constants::validate(&program, &current_def_ids, &summaries, overflow_checks);
    if !constant_errors.is_empty() {
        return Err(constant_errors);
    }
    let copy_errors: Vec<_> = super::solve::validate_copy_impls(&program)
        .into_iter()
        .map(|(impl_id, message)| {
            match source_map
                .definition_declaration_span(impl_id)
                .or_else(|| source_map.definition_span(impl_id))
            {
                Some(span) => ResolveError::with_span(message, span.clone()),
                None => ResolveError::non_source(message),
            }
        })
        .collect();
    if !copy_errors.is_empty() {
        return Err(copy_errors);
    }
    let program = AcceptedHirProgram::try_from(program).map_err(|errors| {
        errors
            .into_iter()
            .map(ResolveError::non_source)
            .collect::<Vec<_>>()
    })?;
    let mut resolved = ResolvedHirProgram::from_accepted_with_normalization_env(
        program,
        resolver,
        current_def_ids,
        root_crate_id,
        local_def_ids,
        normalization_env,
        source_map,
        summaries,
    );
    resolved.consts = consts;
    Ok(resolved)
}
