mod error_reporting;
mod escape_validation;
mod fx_hash;
mod initialization;
mod move_validation;
mod origin_tracking;
mod reference_escape;
mod statement_checks;
mod type_fact_cache;

pub mod accesses;
pub mod borrows;
pub mod closures;
pub mod conflicts;
pub mod diagnostics;
pub mod liveness;
pub mod location;
pub mod paths;
pub mod provenance;

use std::collections::HashMap;

use crate::diagnostic::{Diagnostic, DiagnosticCode, Diagnostics};
use crate::lexer::Span;
use crate::mir::{MirBackendContract, MirFunction, MirFunctionId, MirProgram};
use crate::type_context::TypeView;
use crate::type_services::display::TypeDisplayContext;

use move_validation::*;
use origin_tracking::*;
use reference_escape::*;

fn mir_diagnostic(message: String, span: Option<Span>) -> Diagnostic {
    match span {
        Some(span) => Diagnostic::new(message, span).with_code(DiagnosticCode::Borrow),
        None => Diagnostic::for_internal(message),
    }
}

pub struct BorrowChecker;

impl BorrowChecker {
    /// Checks every function of `program`; `type_names` names nominal types
    /// in diagnostics.
    pub fn run(program: &MirProgram, type_names: &TypeDisplayContext) -> Result<(), Diagnostics> {
        // `program` stays borrowed, hence unchanged, for the whole scope.
        let _type_facts = type_fact_cache::TypeFactCacheScope::enter();
        let mut diagnostics = Diagnostics::default();
        let return_summaries = Self::reference_return_summaries(program, program.functions.keys());
        // One context for the whole program, so its type answers are shared.
        let mut move_validation = MoveValidationContext::new(
            &program.type_context,
            &program.backend_contract,
            type_names,
        );

        for (_, func) in program.functions() {
            if let Err(func_diagnostics) = Self::check_function_with_moves(
                func,
                &program.type_context,
                &program.backend_contract,
                &return_summaries,
                &mut move_validation,
            ) {
                for diag in func_diagnostics.0 {
                    diagnostics.push(diag);
                }
            }
        }

        if diagnostics.0.is_empty() {
            Ok(())
        } else {
            Err(diagnostics)
        }
    }

    pub fn validate_ownership_core(
        &mut self,
        func: &MirFunction,
        type_context: &crate::type_context::TypeContext,
        backend_contract: &MirBackendContract,
        return_summaries: &HashMap<MirFunctionId, OriginSet>,
        type_names: &TypeDisplayContext,
    ) -> Result<(), Diagnostics> {
        let mut move_validation =
            MoveValidationContext::new(type_context, backend_contract, type_names);
        Self::check_function_with_moves(
            func,
            type_context,
            backend_contract,
            return_summaries,
            &mut move_validation,
        )
    }

    /// `validate_ownership_core`, with move validation answers kept in
    /// `move_validation`, which must be built over the same `type_context`
    /// and `backend_contract`.
    fn check_function_with_moves(
        func: &MirFunction,
        type_context: &crate::type_context::TypeContext,
        backend_contract: &MirBackendContract,
        return_summaries: &HashMap<MirFunctionId, OriginSet>,
        move_validation: &mut MoveValidationContext<'_>,
    ) -> Result<(), Diagnostics> {
        // Borrow collection and escape validation read the same reference
        // origin fixpoint; run it once, and only when either needs it.
        let origins = ReferenceEscapeAnalysis::new(
            func,
            type_context,
            backend_contract,
            return_summaries,
            MissingSummaryMode::Conservative,
        );
        let tracks_origins = func.local_decls.iter().any(|decl| {
            type_id_tracks_origin(TypeView::new(type_context), backend_contract, decl.ty)
        });
        let origin_results = (tracks_origins
            || type_id_contains_reference(
                TypeView::new(type_context),
                backend_contract,
                func.ret_type,
            ))
        .then(|| crate::mir::dataflow::run_fixpoint(&origins, func));

        let mut diagnostics = Self::validate_moves_and_initialization(
            func,
            type_context,
            backend_contract,
            return_summaries,
            move_validation,
            &origins,
            origin_results.as_ref().filter(|_| tracks_origins),
        );
        if let Some(origin_results) = &origin_results {
            Self::validate_reference_escapes_with_origins(
                func,
                &origins,
                origin_results,
                &mut diagnostics,
            );
        }
        Self::validate_drop_obligations(func, backend_contract, &mut diagnostics);

        if diagnostics.0.is_empty() {
            Ok(())
        } else {
            Err(diagnostics)
        }
    }
}

#[cfg(test)]
mod tests;
