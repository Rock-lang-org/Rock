//! Bodies reading `~OverflowChecks!` take the policy of the compilation that
//! generates their code, so they ship to consumers like generic bodies.

use super::visit::{walk_expr, HirVisitor};
use super::*;

pub(crate) const OVERFLOW_CHECKS_INTRINSIC: &str = "OverflowChecks";

pub(crate) fn function_reads_overflow_policy<P: HirPhase>(function: &HirFunctionFor<P>) -> bool {
    struct OverflowPolicyScanner {
        reads: bool,
    }

    impl<P: HirPhase> HirVisitor<P> for OverflowPolicyScanner {
        fn visit_expr(&mut self, expr: &HirExprFor<P>) {
            if self.reads {
                return;
            }
            if matches!(
                &expr.kind,
                HirExprKindFor::Intrinsic { name, .. } if name == OVERFLOW_CHECKS_INTRINSIC
            ) {
                self.reads = true;
                return;
            }
            walk_expr(self, expr);
        }
    }

    let mut scanner = OverflowPolicyScanner { reads: false };
    scanner.visit_block(&function.body);
    scanner.reads
}
