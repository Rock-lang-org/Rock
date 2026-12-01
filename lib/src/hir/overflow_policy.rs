//! Bodies reading `~OverflowChecks!` take the policy of the compilation that
//! generates their code, so they ship to consumers like generic bodies.

use super::*;

pub(crate) const OVERFLOW_CHECKS_INTRINSIC: &str = "OverflowChecks";

pub(crate) fn function_reads_overflow_policy<P: HirPhase>(function: &HirFunctionFor<P>) -> bool {
    block_reads(&function.body)
}

fn block_reads<P: HirPhase>(block: &HirBlockFor<P>) -> bool {
    block.stmts.iter().any(|stmt| match stmt {
        HirStmtFor::Let { value, .. }
        | HirStmtFor::Expr(value)
        | HirStmtFor::Return(Some(value))
        | HirStmtFor::Break(Some(value)) => expr_reads(value),
        HirStmtFor::Return(None) | HirStmtFor::Break(None) | HirStmtFor::Continue => false,
    })
}

fn expr_reads<P: HirPhase>(expr: &HirExprFor<P>) -> bool {
    match &expr.kind {
        HirExprKindFor::Intrinsic { name, args } => {
            name == OVERFLOW_CHECKS_INTRINSIC || args.iter().any(expr_reads)
        }
        HirExprKindFor::ArrayLiteral(values)
        | HirExprKindFor::TupleLiteral(values)
        | HirExprKindFor::EnumVariant(_, _, values, _) => values.iter().any(expr_reads),
        HirExprKindFor::ArrayRepeat(value, _)
        | HirExprKindFor::UnaryOp(_, value)
        | HirExprKindFor::FieldAccess(value, _, _)
        | HirExprKindFor::TupleIndex(value, _)
        | HirExprKindFor::Ref(_, value)
        | HirExprKindFor::Deref(value)
        | HirExprKindFor::Cast(value, _)
        | HirExprKindFor::Try { expr: value, .. } => expr_reads(value),
        HirExprKindFor::BinOp(_, left, right) | HirExprKindFor::Assign(left, right) => {
            expr_reads(left) || expr_reads(right)
        }
        HirExprKindFor::Call(callee, args, _)
        | HirExprKindFor::MethodCall(callee, _, args, _, _) => {
            expr_reads(callee) || args.iter().any(expr_reads)
        }
        HirExprKindFor::StructLiteral(_, _, fields) => {
            fields.iter().any(|field| expr_reads(&field.value))
        }
        HirExprKindFor::If {
            condition,
            then_branch,
            else_branch,
        } => {
            expr_reads(condition)
                || block_reads(then_branch)
                || else_branch.as_ref().is_some_and(|block| block_reads(block))
        }
        HirExprKindFor::Match { scrutinee, arms } => {
            expr_reads(scrutinee)
                || arms
                    .iter()
                    .any(|arm| arm.guard.as_ref().is_some_and(expr_reads) || block_reads(&arm.body))
        }
        HirExprKindFor::While { condition, body } => expr_reads(condition) || block_reads(body),
        HirExprKindFor::For { iter, body, .. } => expr_reads(iter) || block_reads(body),
        HirExprKindFor::Loop(body)
        | HirExprKindFor::Block(body)
        | HirExprKindFor::UnsafeBlock(body)
        | HirExprKindFor::Lambda { body, .. } => block_reads(body),
        HirExprKindFor::IntLiteral(_)
        | HirExprKindFor::ConstParam(_)
        | HirExprKindFor::FloatLiteral(_)
        | HirExprKindFor::BoolLiteral(_)
        | HirExprKindFor::StringLiteral(_)
        | HirExprKindFor::CharLiteral(_)
        | HirExprKindFor::Unit
        | HirExprKindFor::Var(_)
        | HirExprKindFor::ResolvedVar(_) => false,
    }
}
