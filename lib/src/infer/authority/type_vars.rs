use std::collections::HashSet;

use crate::hir::{HirBlock, HirExpr, HirExprKind, HirFunction, HirStmt};
use crate::infer::constraints::Constraint;
use crate::infer::{ConstraintOwner, PartialHir};
use crate::types::Type;

use super::materialize_pending::collect_unresolved_authority_vars;

pub(super) fn collect_type_vars(ty: &Type, vars: &mut HashSet<crate::ids::TypeVarId>) {
    crate::type_services::visit::visit_type(ty, &mut |nested: &Type| {
        if let Type::TypeVar(id) = nested {
            vars.insert(*id);
        }
    });
}

pub(super) fn collect_block_type_vars(
    block: &HirBlock,
    engine: &crate::infer::InferenceEngine,
    output: &mut HashSet<crate::ids::TypeVarId>,
) {
    fn expr(
        node: &HirExpr,
        engine: &crate::infer::InferenceEngine,
        output: &mut HashSet<crate::ids::TypeVarId>,
    ) {
        collect_type_vars(&engine.resolve(&node.ty), output);
        match &node.kind {
            HirExprKind::Call(callee, args, _) | HirExprKind::MethodCall(callee, _, args, _, _) => {
                expr(callee, engine, output);
                for arg in args {
                    expr(arg, engine, output);
                }
            }
            HirExprKind::Try {
                expr: operand,
                output_ty,
                residual_ty,
                return_ty,
                ..
            } => {
                expr(operand, engine, output);
                for ty in [output_ty, residual_ty, return_ty] {
                    collect_type_vars(&engine.resolve(ty), output);
                }
            }
            HirExprKind::FieldAccess(inner, _, _)
            | HirExprKind::Deref(inner)
            | HirExprKind::Ref(_, inner)
            | HirExprKind::Cast(inner, _)
            | HirExprKind::TupleIndex(inner, _)
            | HirExprKind::UnaryOp(_, inner)
            | HirExprKind::ArrayRepeat(inner, _) => expr(inner, engine, output),
            HirExprKind::If {
                condition,
                then_branch,
                else_branch,
            } => {
                expr(condition, engine, output);
                collect_block_type_vars(then_branch, engine, output);
                if let Some(else_branch) = else_branch {
                    collect_block_type_vars(else_branch, engine, output);
                }
            }
            HirExprKind::Match { scrutinee, arms } => {
                expr(scrutinee, engine, output);
                for arm in arms {
                    if let Some(guard) = &arm.guard {
                        expr(guard, engine, output);
                    }
                    collect_block_type_vars(&arm.body, engine, output);
                }
            }
            HirExprKind::While { condition, body } => {
                expr(condition, engine, output);
                collect_block_type_vars(body, engine, output);
            }
            HirExprKind::For { iter, body, .. } => {
                expr(iter, engine, output);
                collect_block_type_vars(body, engine, output);
            }
            HirExprKind::Block(body) | HirExprKind::Loop(body) | HirExprKind::UnsafeBlock(body) => {
                collect_block_type_vars(body, engine, output)
            }
            HirExprKind::Lambda { params, body, .. } => {
                for param in params {
                    collect_type_vars(&engine.resolve(&param.ty), output);
                }
                collect_block_type_vars(body, engine, output);
            }
            HirExprKind::Assign(left, right) | HirExprKind::BinOp(_, left, right) => {
                expr(left, engine, output);
                expr(right, engine, output);
            }
            HirExprKind::Intrinsic { args, .. }
            | HirExprKind::TupleLiteral(args)
            | HirExprKind::ArrayLiteral(args)
            | HirExprKind::EnumVariant(_, _, args, _) => {
                for arg in args {
                    expr(arg, engine, output);
                }
            }
            HirExprKind::StructLiteral(_, _, fields) => {
                for field in fields {
                    expr(&field.value, engine, output);
                }
            }
            HirExprKind::Var(_)
            | HirExprKind::ResolvedVar(_)
            | HirExprKind::IntLiteral(_)
            | HirExprKind::ConstParam(_)
            | HirExprKind::Const(_)
            | HirExprKind::FloatLiteral(_)
            | HirExprKind::BoolLiteral(_)
            | HirExprKind::StringLiteral(_)
            | HirExprKind::CharLiteral(_)
            | HirExprKind::Unit => {}
        }
    }

    collect_type_vars(&engine.resolve(&block.ty), output);
    for statement in &block.stmts {
        match statement {
            HirStmt::Let { ty, value, .. } => {
                collect_type_vars(&engine.resolve(ty), output);
                expr(value, engine, output);
            }
            HirStmt::Expr(value) | HirStmt::Return(Some(value)) | HirStmt::Break(Some(value)) => {
                expr(value, engine, output)
            }
            HirStmt::Return(None) | HirStmt::Break(None) | HirStmt::Continue => {}
        }
    }
}

/// The output variables of the callable bounds on `var` (`R` for
/// `make: FnOnce (), R`).
pub(super) fn callable_outputs(
    hir: &PartialHir,
    var: crate::ids::TypeVarId,
) -> Vec<crate::ids::TypeVarId> {
    let Type::TypeVar(var) = hir.engine.resolve(&Type::TypeVar(var)) else {
        return Vec::new();
    };
    let mut outputs = Vec::new();
    for bound in hir.engine.get_bounds(var) {
        if bound.type_args.len() != 2
            || !hir
                .language_items
                .callable_protocols()
                .any(|(_, id, _)| id == bound.trait_id)
        {
            continue;
        }
        if let Type::TypeVar(output) = hir.engine.resolve(&bound.type_args[1]) {
            if !outputs.contains(&output) {
                outputs.push(output);
            }
        }
    }
    outputs
}

/// `vars` plus, transitively, the outputs of their callable bounds: calling a
/// parameter (`make!`, or `inner = make!` then `inner!`) yields a value whose
/// type the callers fix through what their arguments return.
fn with_callable_outputs(
    hir: &PartialHir,
    mut vars: HashSet<crate::ids::TypeVarId>,
) -> HashSet<crate::ids::TypeVarId> {
    let mut pending = vars.iter().copied().collect::<Vec<_>>();
    while let Some(var) = pending.pop() {
        for output in callable_outputs(hir, var) {
            if vars.insert(output) {
                pending.push(output);
            }
        }
    }
    vars
}

fn signature_vars(hir: &PartialHir, function: &HirFunction) -> HashSet<crate::ids::TypeVarId> {
    let mut vars = HashSet::new();
    for ty in function
        .params
        .iter()
        .map(|param| &param.ty)
        .chain(std::iter::once(&function.ret_type))
    {
        collect_type_vars(&hir.engine.resolve(ty), &mut vars);
    }
    vars
}

/// Signature variables an unresolved method, operator or field site of the body
/// depends on: selecting that member needs one concrete receiver type.
pub(super) fn receiver_signature_vars(
    hir: &PartialHir,
    function: &HirFunction,
) -> HashSet<crate::ids::TypeVarId> {
    receiver_signature_vars_from(hir, function, &mut HashSet::new())
}

/// Also transitive: a signature variable passed to a parameter of another
/// signatureless function that must itself be caller-seeded (`f = a -> square
/// a` where `square = x -> x * x`) needs a concrete caller type too, or the
/// inner receiver is only ever seen through `f`'s fresh instantiation.
fn receiver_signature_vars_from(
    hir: &PartialHir,
    function: &HirFunction,
    visiting: &mut HashSet<crate::ids::DefId>,
) -> HashSet<crate::ids::TypeVarId> {
    let signature = with_callable_outputs(hir, signature_vars(hir, function));
    let mut authority_vars = HashSet::new();
    collect_unresolved_authority_vars(&function.body, &hir.engine, &mut authority_vars);
    let mut result: HashSet<_> = signature.intersection(&authority_vars).copied().collect();

    if !visiting.insert(function.id) {
        return result;
    }
    let mut calls = Vec::new();
    super::call_sites::for_each_direct_call(&function.body, &mut |id, args| {
        calls.push((
            id,
            args.iter().map(|arg| arg.ty.clone()).collect::<Vec<_>>(),
        ));
    });
    for (callee_id, arg_types) in calls {
        let Some(callee) = hir.functions.get(&callee_id) else {
            continue;
        };
        if callee_id == function.id
            || !callee.generic_params.is_empty()
            || callee.params.iter().any(|param| param.is_ref)
        {
            continue;
        }
        let callee_vars = receiver_signature_vars_from(hir, callee, visiting);
        if callee_vars.is_empty() {
            continue;
        }
        for (param, arg_ty) in callee.params.iter().zip(&arg_types) {
            let mut param_vars = HashSet::new();
            collect_type_vars(&hir.engine.resolve(&param.ty), &mut param_vars);
            if param_vars.is_disjoint(&callee_vars) {
                continue;
            }
            let mut arg_vars = HashSet::new();
            collect_type_vars(&hir.engine.resolve(arg_ty), &mut arg_vars);
            result.extend(arg_vars.intersection(&signature).copied());
        }
    }
    visiting.remove(&function.id);
    result
}

pub(super) fn constrained_signature_vars(
    hir: &PartialHir,
    function: &HirFunction,
) -> HashSet<crate::ids::TypeVarId> {
    let signature_vars = signature_vars(hir, function);
    let mut shared = HashSet::new();
    for (obligation, constraint) in hir.constraint_store.iter() {
        if hir.constraint_store.owner(obligation) != Some(ConstraintOwner::Body(function.id)) {
            continue;
        }
        let mut obligation_vars = HashSet::new();
        match constraint {
            Constraint::Trait { ty, bound, .. } => {
                if matches!(hir.engine.resolve(ty), Type::TypeVar(_))
                    && (hir
                        .language_items
                        .callable_protocols()
                        .any(|(_, id, _)| id == bound.trait_id)
                        || hir
                            .language_items
                            .fold
                            .as_ref()
                            .is_some_and(|fold| fold.trait_id == bound.trait_id))
                {
                    // Callable and fold requirements are polymorphic predicates, not
                    // evidence fixing the declaration to one caller's type.
                    continue;
                }
                collect_type_vars(&hir.engine.resolve(ty), &mut obligation_vars);
                for arg in &bound.type_args {
                    collect_type_vars(&hir.engine.resolve(arg), &mut obligation_vars);
                }
            }
            Constraint::Equality { left, right, .. } => {
                collect_type_vars(&hir.engine.resolve(left), &mut obligation_vars);
                collect_type_vars(&hir.engine.resolve(right), &mut obligation_vars);
            }
            Constraint::Coercion {
                actual, expected, ..
            } => {
                collect_type_vars(&hir.engine.resolve(actual), &mut obligation_vars);
                collect_type_vars(&hir.engine.resolve(expected), &mut obligation_vars);
            }
            Constraint::Try {
                carrier,
                output,
                residual,
                return_ty,
                ..
            } => {
                for ty in [carrier, output, residual, return_ty] {
                    collect_type_vars(&hir.engine.resolve(ty), &mut obligation_vars);
                }
            }
            Constraint::IntLiteral { var, .. } | Constraint::FloatLiteral { var, .. } => {
                collect_type_vars(
                    &hir.engine.resolve(&Type::TypeVar(*var)),
                    &mut obligation_vars,
                );
            }
        }
        shared.extend(signature_vars.intersection(&obligation_vars).copied());
    }
    shared.extend(receiver_signature_vars(hir, function));
    shared
}
