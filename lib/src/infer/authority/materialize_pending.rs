use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};

use crate::hir::{HirBlock, HirExpr, HirExprKind, HirGenericBounds, HirStmt};
use crate::infer::body_slots::BodySlot;
use crate::infer::{ConstraintOwner, PartialHir};
use crate::lower::ResolveError;
use crate::types::Type;

use super::type_vars::collect_type_vars;
use super::{AuthoritySiteId, MethodAuthorityContext};

pub(super) fn collect_unresolved_authority_vars(
    block: &HirBlock,
    engine: &crate::infer::InferenceEngine,
    output: &mut HashSet<crate::ids::TypeVarId>,
) {
    fn expr(
        node: &HirExpr,
        engine: &crate::infer::InferenceEngine,
        output: &mut HashSet<crate::ids::TypeVarId>,
    ) {
        match &node.kind {
            HirExprKind::Call(callee, args, target) => {
                if target.is_none() {
                    if let HirExprKind::FieldAccess(receiver, _, _) = &callee.kind {
                        collect_type_vars(&engine.resolve(&receiver.ty), output);
                        // Overload selection can depend on arguments as well as
                        // the receiver; keep those variables linked to callers.
                        for arg in args {
                            collect_type_vars(&engine.resolve(&arg.ty), output);
                        }
                    }
                }
                if !matches!(callee.kind, HirExprKind::FieldAccess(..))
                    && matches!(callee.ty, Type::TypeVar(_))
                {
                    collect_type_vars(&engine.resolve(&callee.ty), output);
                    collect_type_vars(&engine.resolve(&node.ty), output);
                }
                expr(callee, engine, output);
                for arg in args {
                    expr(arg, engine, output);
                }
            }
            HirExprKind::Try {
                expr: operand,
                branch_method,
                from_residual_target,
                return_ty,
                ..
            } => {
                if branch_method.is_none() {
                    collect_type_vars(&engine.resolve(&operand.ty), output);
                }
                if from_residual_target.is_none() {
                    collect_type_vars(&engine.resolve(return_ty), output);
                }
                expr(operand, engine, output);
            }
            HirExprKind::MethodCall(receiver, _, args, _, _) => {
                expr(receiver, engine, output);
                for arg in args {
                    expr(arg, engine, output);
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
                collect_unresolved_authority_vars(then_branch, engine, output);
                if let Some(else_branch) = else_branch {
                    collect_unresolved_authority_vars(else_branch, engine, output);
                }
            }
            HirExprKind::Match { scrutinee, arms } => {
                expr(scrutinee, engine, output);
                for arm in arms {
                    if let Some(guard) = &arm.guard {
                        expr(guard, engine, output);
                    }
                    collect_unresolved_authority_vars(&arm.body, engine, output);
                }
            }
            HirExprKind::While { condition, body } => {
                expr(condition, engine, output);
                collect_unresolved_authority_vars(body, engine, output);
            }
            HirExprKind::For { iter, body, .. } => {
                expr(iter, engine, output);
                collect_unresolved_authority_vars(body, engine, output);
            }
            HirExprKind::Block(body)
            | HirExprKind::Loop(body)
            | HirExprKind::UnsafeBlock(body)
            | HirExprKind::Lambda { body, .. } => {
                collect_unresolved_authority_vars(body, engine, output)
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

    for statement in &block.stmts {
        match statement {
            HirStmt::Let { value, .. }
            | HirStmt::Expr(value)
            | HirStmt::Return(Some(value))
            | HirStmt::Break(Some(value)) => expr(value, engine, output),
            HirStmt::Return(None) | HirStmt::Break(None) | HirStmt::Continue => {}
        }
    }
}

pub(super) fn materialize_pending(
    hir: &mut PartialHir,
    selection_index: &crate::selection::SelectionIndex,
    strict: bool,
    try_strict: bool,
    owners: Option<&HashSet<ConstraintOwner>>,
    selected_site: Option<AuthoritySiteId>,
) -> Result<bool, Vec<ResolveError>> {
    // Bodies are materialized against the program as it stood when the pass
    // started. Selected bodies are moved out (their signatures stay in place
    // for lookups, which never read bodies) and written back afterwards.
    let slots = match owners {
        Some(owners) => {
            let mut slots = owners
                .iter()
                .filter_map(|owner| match owner {
                    ConstraintOwner::Body(id) => hir.body_slot(*id).map(|slot| (slot, *id)),
                    ConstraintOwner::Global => None,
                })
                .collect::<Vec<_>>();
            slots.sort_unstable();
            slots
        }
        None => hir.sorted_body_slots(),
    };
    // Imported declarations arrive header-only; their signatures are already
    // final, so an empty foreign body has nothing to materialize.
    let root_crate_id = hir.root_crate_id;
    let mut pending = Vec::with_capacity(slots.len());
    for (slot, id) in slots {
        let Some(function) = hir.body_in_slot_mut(slot, id) else {
            continue;
        };
        if id.crate_id != root_crate_id && function.body.stmts.is_empty() {
            continue;
        }
        let mut working = function.clone_signature();
        working.body = hir
            .take_body(slot, id)
            .expect("body slot was just resolved");
        pending.push((slot, working));
    }

    let mut context = MethodAuthorityContext {
        language_items: hir.language_items.clone(),
        functions: &hir.functions,
        materialized_functions: HashMap::new(),
        traits: &hir.traits,
        impls: &hir.impls,
        selection_index,
        sized_trait_id: hir
            .language_items
            .sized
            .as_ref()
            .map(|items| items.trait_id),
        bounds: HirGenericBounds::new(),
        constraint_store: &mut hir.constraint_store,
        effective_trait_methods: &hir.imported_effective_trait_methods,
        resolver: &hir.resolver,
        structs: &hir.structs,
        engine: RefCell::new(&mut hir.engine),
        try_protocol: hir.language_items.try_protocol.clone(),
        unsafe_context: Cell::new(false),
        mutable_locals: HashSet::new(),
        local_bindings: HashMap::new(),
        next_local_id: 0,
        ambiguous: false,
        selected_site,
        strict,
        try_strict,
    };

    let mut errors = Vec::new();
    let last = pending.len().saturating_sub(1);
    for (index, (slot, function)) in pending.iter_mut().enumerate() {
        context.materialize_function(function, &mut errors);
        // Later bodies read only the materialized signature of a function.
        if *slot == BodySlot::Function && index != last {
            context
                .materialized_functions
                .insert(function.id, function.clone_signature());
        }
    }
    let ambiguous = context.ambiguous;
    for (slot, function) in pending {
        if let Some(target) = hir.body_in_slot_mut(slot, function.id) {
            *target = function;
        }
    }

    if errors.is_empty() {
        Ok(ambiguous)
    } else {
        Err(errors)
    }
}

pub(in crate::infer) fn finalize_method_instantiations(
    hir: &mut PartialHir,
    selection_index: &crate::selection::SelectionIndex,
) -> Result<(), Vec<ResolveError>> {
    materialize_pending(hir, selection_index, true, true, None, None).map(|_| ())
}
