use std::collections::{HashMap, HashSet};

use crate::diagnostic::Diagnostics;
use crate::lexer::Span;
use crate::mir::dataflow::{run_fixpoint, Analysis};
use crate::mir::{
    Constant, Local, MirBackendContract, MirFunction, MirFunctionId, MirProgram, Operand, Place,
    ReferenceOrigin, StatementKind, Terminator,
};
use crate::type_context::TypeView;

use super::*;

impl BorrowChecker {
    /// Return-origin summaries of every function in `roots` and of everything
    /// they transitively call; the summaries of other functions are never read
    /// while checking `roots`.
    ///
    /// Computes the same fixpoint as recomputing every summary from the
    /// previous round until nothing changes, but a round only recomputes
    /// functions whose callees' summaries changed in the round before: a
    /// summary reads nothing but its own body and its callees' summaries.
    pub(super) fn reference_return_summaries<'p>(
        program: &'p MirProgram,
        roots: impl IntoIterator<Item = &'p MirFunctionId>,
    ) -> HashMap<MirFunctionId, OriginSet> {
        let view = TypeView::new(&program.type_context);
        let mut callers: HashMap<&MirFunctionId, Vec<&MirFunctionId>> = HashMap::new();
        let mut summarized: Vec<&MirFunctionId> = Vec::new();
        let mut visited: HashSet<&MirFunctionId> = HashSet::new();
        let mut stack: Vec<&MirFunctionId> = roots.into_iter().collect();
        while let Some(id) = stack.pop() {
            if !visited.insert(id) {
                continue;
            }
            let Some(func) = program.functions.get(id) else {
                continue;
            };
            if type_id_tracks_origin(view, &program.backend_contract, func.ret_type) {
                summarized.push(id);
            }
            for callee in Self::summary_callees(func) {
                let Some((callee, _)) = program.functions.get_key_value(&callee) else {
                    continue;
                };
                callers.entry(callee).or_default().push(id);
                stack.push(callee);
            }
        }
        let summarized_set: HashSet<&MirFunctionId> = summarized.iter().copied().collect();

        let mut summaries: HashMap<MirFunctionId, OriginSet> = HashMap::new();
        let mut dirty = summarized;
        while !dirty.is_empty() {
            // Every summary of a round reads the previous round's summaries,
            // so updates are applied only once the round is computed.
            let round: Vec<_> = dirty
                .into_iter()
                .map(|id| {
                    let origins = Self::reference_return_origins(
                        &program.functions[id],
                        &program.type_context,
                        &program.backend_contract,
                        &summaries,
                    );
                    (id, origins)
                })
                .collect();
            let mut changed = Vec::new();
            for (id, origins) in round {
                let updated = if origins.is_empty() {
                    summaries.remove(id).is_some()
                } else if summaries.get(id) == Some(&origins) {
                    false
                } else {
                    summaries.insert(id.clone(), origins);
                    true
                };
                if updated {
                    changed.push(id);
                }
            }

            let mut queued = HashSet::new();
            dirty = changed
                .into_iter()
                .flat_map(|callee| callers.get(callee).into_iter().flatten().copied())
                .filter(|caller| summarized_set.contains(caller) && queued.insert(*caller))
                .collect();
        }
        summaries
    }

    /// Functions whose summary `ReferenceEscapeAnalysis` may read while
    /// analysing `func`: the constant callees of its call terminators.
    fn summary_callees(func: &MirFunction) -> impl Iterator<Item = MirFunctionId> + '_ {
        func.basic_blocks
            .iter()
            .filter_map(|block| match &block.terminator {
                Some(Terminator::Call {
                    func: Operand::Constant(Constant::Callable(callable)),
                    ..
                }) => callable.function_id(),
                _ => None,
            })
    }

    pub(super) fn reference_return_origins(
        func: &MirFunction,
        type_context: &crate::type_context::TypeContext,
        backend_contract: &MirBackendContract,
        return_summaries: &HashMap<MirFunctionId, OriginSet>,
    ) -> OriginSet {
        let analysis = ReferenceEscapeAnalysis::new(
            func,
            type_context,
            backend_contract,
            return_summaries,
            MissingSummaryMode::Defer,
        );
        let results = run_fixpoint(&analysis, func);
        let return_place = Place {
            local: Local(0),
            projection: Vec::new(),
        };
        let mut origins = OriginSet::default();

        for (block_idx, block) in func.basic_blocks.iter().enumerate() {
            if !matches!(block.terminator, Some(Terminator::Return { .. })) {
                continue;
            }
            for (place, block_origins) in &results.exit_sets[block_idx].origins {
                if ReferenceEscapeAnalysis::place_is_prefix(&return_place, place) {
                    origins.extend(block_origins.iter().copied());
                }
            }
        }

        origins
    }

    /// Reports references to temporaries or locals that escape `func`, given
    /// the conservative origin fixpoint `results` of `analysis` on `func`.
    /// Callers skip it when no local tracks origins and the return type holds
    /// no reference, since nothing can escape then.
    pub(super) fn validate_reference_escapes_with_origins(
        func: &MirFunction,
        analysis: &ReferenceEscapeAnalysis<'_>,
        results: &crate::mir::dataflow::Results<ReferenceOriginState>,
        diagnostics: &mut Diagnostics,
    ) {
        Self::validate_temporary_reference_storage(func, analysis, results, diagnostics);

        if !type_id_contains_reference(
            TypeView::new(analysis.type_context),
            analysis.backend_contract,
            func.ret_type,
        ) {
            return;
        }

        let return_place = Place {
            local: Local(0),
            projection: Vec::new(),
        };
        for (block_idx, block) in func.basic_blocks.iter().enumerate() {
            if !matches!(block.terminator, Some(Terminator::Return { .. })) {
                continue;
            }
            for (place, origins) in &results.exit_sets[block_idx].origins {
                if !ReferenceEscapeAnalysis::place_is_prefix(&return_place, place) {
                    continue;
                }

                for origin in origins {
                    match origin {
                        ReferenceOrigin::Temporary(local) => {
                            diagnostics.push(mir_diagnostic(
                                "Cannot return reference to temporary value".to_string(),
                                Self::origin_span(func, *local),
                            ));
                        }
                        ReferenceOrigin::Local(local) => {
                            diagnostics.push(mir_diagnostic(
                                "Cannot return reference to local value because it does not live long enough"
                                    .to_string(),
                                Self::origin_span(func, *local),
                            ));
                        }
                        ReferenceOrigin::Param(_)
                        | ReferenceOrigin::Static
                        | ReferenceOrigin::UnknownExternal => {}
                    }
                }
            }
        }
    }

    fn validate_temporary_reference_storage(
        func: &MirFunction,
        analysis: &ReferenceEscapeAnalysis<'_>,
        results: &crate::mir::dataflow::Results<ReferenceOriginState>,
        diagnostics: &mut Diagnostics,
    ) {
        for (block_idx, block) in func.basic_blocks.iter().enumerate() {
            if !results.reachable[block_idx] {
                continue;
            }
            let mut state = results.entry_sets[block_idx].clone();
            for stmt in &block.statements {
                if let StatementKind::Assign(dest, rvalue) = &stmt.kind {
                    Self::report_temporary_reference_origins(
                        func,
                        diagnostics,
                        analysis.temporary_origins_for_assignment(&state, dest, rvalue),
                    );
                }
                analysis.apply_statement(&mut state, stmt);
            }

            if let Some(Terminator::Call {
                func: callable,
                args,
                destination,
                ..
            }) = &block.terminator
            {
                Self::report_temporary_reference_origins(
                    func,
                    diagnostics,
                    analysis.temporary_origins_for_call(&state, callable, args, destination),
                );
            }
        }
    }

    fn report_temporary_reference_origins(
        func: &MirFunction,
        diagnostics: &mut Diagnostics,
        temporaries: impl IntoIterator<Item = Local>,
    ) {
        for temporary in temporaries {
            diagnostics.push(mir_diagnostic(
                "Cannot store reference to temporary value because it does not live long enough"
                    .to_string(),
                Self::origin_span(func, temporary),
            ));
        }
    }

    pub(super) fn origin_span(func: &MirFunction, local: Local) -> Option<Span> {
        func.local_decls
            .get(local.0)
            .and_then(|decl| decl.span.clone())
    }
}
