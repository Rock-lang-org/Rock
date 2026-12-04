//! Small non-generic bodies ship to consumers like generic ones, so that every
//! compilation that calls them keeps its own internal copy that LLVM can
//! inline. Linked from the producer's object instead, even the integer `==`
//! of std is an opaque call that costs more than the comparison.

use super::visit::{walk_expr, HirVisitor};
use super::*;

/// Largest body, counted in expressions, that ships for inlining. Operator
/// impls and accessors are well below it; loops and closures never ship.
pub(crate) const INLINE_CANDIDATE_MAX_EXPRS: usize = 32;

/// Bodies compiled by each consumer instead of linked from the producer's
/// object: they read `~OverflowChecks!`, or they are small enough to inline.
pub(crate) fn function_compiles_downstream<P: HirPhase>(function: &HirFunctionFor<P>) -> bool {
    super::function_reads_overflow_policy(function) || function_is_inline_candidate(function)
}

pub(crate) fn function_is_inline_candidate<P: HirPhase>(function: &HirFunctionFor<P>) -> bool {
    function.generic_params.is_empty()
        && !function_is_entrypoint(function)
        && !function_is_drop_method(function)
        && !function.body.stmts.is_empty()
        && body_is_small_leaf(&function.body)
}

/// `main` keeps its exported symbol.
fn function_is_entrypoint<P: HirPhase>(function: &HirFunctionFor<P>) -> bool {
    !function.is_method && function.name == "main"
}

/// Drop glue links a type's `~@drop` by symbol from every crate that drops
/// the type, so the method stays with the crate that owns it.
fn function_is_drop_method<P: HirPhase>(function: &HirFunctionFor<P>) -> bool {
    function.is_method
        && function.self_receiver == Some(crate::types::ReceiverMode::Move)
        && (function.name == "drop" || function.name.ends_with("::drop"))
}

fn body_is_small_leaf<P: HirPhase>(body: &HirBlockFor<P>) -> bool {
    struct SizeScanner {
        exprs: usize,
        rejected: bool,
    }

    impl<P: HirPhase> HirVisitor<P> for SizeScanner {
        fn visit_expr(&mut self, expr: &HirExprFor<P>) {
            if self.rejected {
                return;
            }
            self.exprs += 1;
            if self.exprs > INLINE_CANDIDATE_MAX_EXPRS
                || matches!(
                    &expr.kind,
                    HirExprKindFor::While { .. }
                        | HirExprKindFor::For { .. }
                        | HirExprKindFor::Loop(_)
                        | HirExprKindFor::Lambda { .. }
                )
            {
                self.rejected = true;
                return;
            }
            walk_expr(self, expr);
        }
    }

    let mut scanner = SizeScanner {
        exprs: 0,
        rejected: false,
    };
    scanner.visit_block(body);
    !scanner.rejected
}
