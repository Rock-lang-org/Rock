use std::collections::{HashMap, HashSet, VecDeque};

use crate::hir::{HirEnum, HirImpl, HirStruct};
use crate::ids::DefId;
use crate::ids::TypeVarId;
use crate::infer::constraints::{Constraint, ConstraintOwner, ConstraintStore, ObligationState};
use crate::infer::{InferenceEngine, UnifyError};
use crate::type_services::projection::ProjectionNormalizer;
use crate::types::{TraitBound, Type};

use super::constructor_obligations::{
    infer_constructor_trait_obligation, infer_explicit_impl_trait_args,
    infer_partially_known_self_obligation,
};
use super::impl_lookup::{callable_trait_satisfied, ImplTableProjections};
use super::type_predicates::{contains_unresolved_type, try_head_is_pending};
use super::BuiltinTraitIds;

#[allow(clippy::too_many_arguments)]
pub(super) fn solve_structural_constraints_to_fixed_point(
    engine: &mut InferenceEngine,
    store: &mut ConstraintStore,
    impls: &HashMap<DefId, HirImpl>,
    selection_index: &crate::selection::SelectionIndex,
    structs: &HashMap<DefId, HirStruct>,
    enums: &HashMap<DefId, HirEnum>,
    builtin_traits: BuiltinTraitIds,
    finalize_pending: bool,
    owners: Option<&HashSet<ConstraintOwner>>,
    changed_type_vars: &mut HashSet<TypeVarId>,
    assumed: &dyn Fn(Option<ConstraintOwner>, &Type, DefId, &[Type]) -> bool,
) {
    let mut queue = VecDeque::from(store.selected_ids(owners));
    let mut queued = queue.iter().copied().collect::<HashSet<_>>();

    while let Some(id) = queue.pop_front() {
        queued.remove(&id);
        if !store.includes_owner(id, owners) {
            continue;
        }
        if store.state(id) == Some(ObligationState::Ambiguous) {
            store.reopen_ambiguous(id);
        }
        if store.state(id) != Some(ObligationState::Pending) {
            continue;
        }
        let generation = engine.substitution_generation();
        if store.last_generation(id) == Some(generation) {
            continue;
        }
        let owner = store.owner(id);
        let assumed =
            |ty: &Type, trait_id: DefId, args: &[Type]| assumed(owner, ty, trait_id, args);
        let assumed: &dyn Fn(&Type, DefId, &[Type]) -> bool = &assumed;
        let Some(constraint) = store.constraint(id).cloned() else {
            continue;
        };
        let state = match constraint {
            Constraint::Equality { left, right, .. } => {
                let mut probe = engine.clone_for_probe();
                match probe.unify(&left, &right) {
                    Ok(()) => {
                        *engine = probe;
                        if contains_unresolved_type(&engine.resolve(&left))
                            || contains_unresolved_type(&engine.resolve(&right))
                        {
                            ObligationState::Pending
                        } else {
                            ObligationState::Solved
                        }
                    }
                    Err(_) => {
                        if contains_unresolved_type(&engine.resolve(&left))
                            || contains_unresolved_type(&engine.resolve(&right))
                        {
                            ObligationState::Pending
                        } else {
                            ObligationState::Failed
                        }
                    }
                }
            }
            Constraint::Coercion {
                actual, expected, ..
            } => {
                let resolved_actual = engine.resolve(&actual);
                let resolved_expected = engine.resolve(&expected);
                if matches!(resolved_expected, Type::TypeVar(_)) {
                    ObligationState::Pending
                } else {
                    let mut probe = engine.clone_for_probe();
                    match unify_argument_coercion(&mut probe, &resolved_actual, &resolved_expected)
                    {
                        Ok(()) => {
                            *engine = probe;
                            if contains_unresolved_type(&engine.resolve(&actual))
                                || contains_unresolved_type(&engine.resolve(&expected))
                            {
                                ObligationState::Pending
                            } else {
                                ObligationState::Solved
                            }
                        }
                        Err(_) => {
                            if contains_unresolved_type(&resolved_actual)
                                || contains_unresolved_type(&resolved_expected)
                            {
                                ObligationState::Pending
                            } else {
                                ObligationState::Failed
                            }
                        }
                    }
                }
            }
            Constraint::Trait {
                ty, bound, span, ..
            } if matches!(engine.resolve(&ty), Type::TypeVar(_))
                && engine
                    .kind_of(&ty)
                    .map(|kind| kind != crate::type_services::kind::Kind::Type)
                    .unwrap_or(false) =>
            {
                infer_constructor_trait_obligation(
                    engine,
                    &ty,
                    &bound,
                    impls,
                    selection_index,
                    structs,
                    enums,
                    builtin_traits,
                    &span,
                    assumed,
                )
            }
            Constraint::Trait { ty, bound, .. }
                if bound.type_args.len() == 2
                    && (builtin_traits.fn_once == Some(bound.trait_id)
                        || builtin_traits.fn_mut == Some(bound.trait_id)
                        || builtin_traits.fn_trait == Some(bound.trait_id)) =>
            {
                let resolved = engine.resolve(&ty);
                // std implements the callable traits for `&F` (when `F: Fn`) and
                // `&mut F` (when `F: FnMut`); infer through the borrow the same way,
                // checking the callee against the trait the borrow requires.
                let (resolved, required_trait) = match resolved {
                    Type::Reference { mutable, inner }
                        if matches!(engine.resolve(&inner), Type::Function { .. }) =>
                    {
                        let required = if mutable {
                            builtin_traits.fn_mut
                        } else {
                            builtin_traits.fn_trait
                        };
                        (engine.resolve(&inner), required.unwrap_or(bound.trait_id))
                    }
                    resolved => (resolved, bound.trait_id),
                };
                let (params, ret) = match resolved.clone() {
                    Type::Function { params, ret, .. } => (params, ret),
                    concrete => {
                        let state = infer_explicit_impl_trait_args(
                            engine,
                            &concrete,
                            &bound,
                            impls,
                            selection_index,
                            structs,
                            enums,
                            builtin_traits,
                            assumed,
                        );
                        store.mark_attempt(id, engine.substitution_generation());
                        store.set_state(id, state);
                        continue;
                    }
                };
                let args = match params.as_slice() {
                    [] => Type::Unit,
                    [param] => param.clone(),
                    params => Type::Tuple(params.to_vec()),
                };
                let mut probe = engine.clone_for_probe();
                if probe.unify(&bound.type_args[0], &args).is_err()
                    || probe.unify(&bound.type_args[1], &ret).is_err()
                {
                    if contains_unresolved_type(&engine.resolve(&bound.type_args[0]))
                        || contains_unresolved_type(&engine.resolve(&bound.type_args[1]))
                    {
                        ObligationState::Pending
                    } else {
                        ObligationState::Failed
                    }
                } else {
                    *engine = probe;
                    // Once argument/result types unify, structural callability
                    // is known even if those types will later be generalized.
                    // Still check receiver capability and safety here.
                    let args = bound
                        .type_args
                        .iter()
                        .map(|ty| engine.resolve(ty))
                        .collect::<Vec<_>>();
                    match callable_trait_satisfied(
                        &engine.resolve(&resolved),
                        required_trait,
                        &args,
                        builtin_traits,
                    ) {
                        Some(true) => ObligationState::Solved,
                        Some(false) => ObligationState::Failed,
                        None => ObligationState::Pending,
                    }
                }
            }
            Constraint::Trait {
                ty, bound, span, ..
            } => {
                // Impl arguments are matched by unification, which cannot see
                // through `&<String as Index Range>::Output` to `&Str`.
                let projections = ImplTableProjections {
                    impls,
                    selection_index,
                };
                let bound = TraitBound {
                    trait_id: bound.trait_id,
                    type_args: bound
                        .type_args
                        .iter()
                        .map(|arg| {
                            ProjectionNormalizer::normalize(&projections, &engine.resolve(arg))
                        })
                        .collect(),
                };
                if contains_unresolved_type(&engine.resolve(&ty)) {
                    infer_partially_known_self_obligation(
                        engine,
                        &ty,
                        &bound,
                        impls,
                        selection_index,
                        structs,
                        enums,
                        builtin_traits,
                        &span,
                        assumed,
                    )
                } else if bound
                    .type_args
                    .iter()
                    .any(|arg| contains_unresolved_type(&engine.resolve(arg)))
                {
                    infer_explicit_impl_trait_args(
                        engine,
                        &engine.resolve(&ty),
                        &bound,
                        impls,
                        selection_index,
                        structs,
                        enums,
                        builtin_traits,
                        assumed,
                    )
                } else {
                    ObligationState::Solved
                }
            }
            Constraint::IntLiteral { var, .. } | Constraint::FloatLiteral { var, .. } => {
                if matches!(engine.resolve(&Type::TypeVar(var)), Type::TypeVar(_)) {
                    ObligationState::Pending
                } else {
                    ObligationState::Solved
                }
            }
            Constraint::Try {
                carrier,
                residual,
                return_ty,
                ..
            } => {
                if [carrier, residual, return_ty]
                    .iter()
                    .any(|ty| try_head_is_pending(&engine.resolve(ty)))
                {
                    ObligationState::Pending
                } else {
                    ObligationState::Solved
                }
            }
        };
        store.mark_attempt(id, engine.substitution_generation());
        store.set_state(id, state);

        let changed = engine.take_changed_type_vars();
        changed_type_vars.extend(changed.iter().copied());
        for var in changed {
            for dependent in store.dependents_for(var).to_vec() {
                if !store.includes_owner(dependent, owners) {
                    continue;
                }
                if store.state(dependent) == Some(ObligationState::Ambiguous) {
                    store.reopen_ambiguous(dependent);
                }
                if store.state(dependent) == Some(ObligationState::Pending)
                    && queued.insert(dependent)
                {
                    queue.push_back(dependent);
                }
            }
        }
        store.refresh_dependencies(id, engine);
    }
    if finalize_pending {
        for id in store.selected_ids(owners) {
            if store.state(id) == Some(ObligationState::Pending) {
                store.set_state(id, ObligationState::Ambiguous);
            }
        }
    }
}

pub(super) fn unify_argument_coercion(
    engine: &mut InferenceEngine,
    actual: &Type,
    expected: &Type,
) -> Result<(), UnifyError> {
    if let (
        Type::Reference {
            mutable: actual_mutable,
            inner: actual_inner,
        },
        Type::Reference {
            mutable: expected_mutable,
            inner: expected_inner,
        },
    ) = (actual, expected)
    {
        if (!expected_mutable || *actual_mutable)
            && matches!(actual_inner.as_ref(), Type::Array(_, _))
            && matches!(expected_inner.as_ref(), Type::Slice(_))
        {
            let Type::Array(actual_element, _) = actual_inner.as_ref() else {
                unreachable!()
            };
            let Type::Slice(expected_element) = expected_inner.as_ref() else {
                unreachable!()
            };
            return engine.unify(actual_element, expected_element);
        }
    }

    engine.unify(actual, expected)
}
