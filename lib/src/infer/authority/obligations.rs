use std::collections::{HashMap, HashSet};

use crate::hir::HirFunction;
use crate::infer::body_slots::BodySlot;
use crate::infer::{ConstraintOwner, ObligationState, PartialHir};
use crate::lower::ResolveError;

use super::propagate::propagate_block;
use super::sites::{
    authority_site_dependencies, collect_authority_sites, materialize_authority_site,
};
use super::status::authority_counts;
use super::type_vars::{
    collect_block_type_vars, collect_type_vars, constrained_signature_vars, receiver_signature_vars,
};
use super::{
    AuthorityObligation, AuthorityObligationId, AuthorityObligationKind, AuthorityPassResult,
};

pub(in crate::infer) fn authority_obligations(
    hir: &PartialHir,
    owners: &HashSet<ConstraintOwner>,
) -> Vec<AuthorityObligation> {
    let mut selected_owners = owners
        .iter()
        .copied()
        .filter(|owner| matches!(owner, ConstraintOwner::Body(_)))
        .collect::<Vec<_>>();
    selected_owners.sort();
    let mut obligations = Vec::with_capacity(selected_owners.len() * 2);
    for owner in selected_owners {
        let id = AuthorityObligationId(obligations.len() as u32);
        let mut propagation = AuthorityObligation {
            id,
            owner,
            kind: AuthorityObligationKind::Propagation,
            state: ObligationState::Pending,
            last_generation: u64::MAX,
            attempts: 0,
            context: function_for_owner(hir, owner)
                .map(|function| format!("call and type propagation for '{}'", function.name))
                .unwrap_or_else(|| "call and type propagation".to_string()),
            span: None,
            site: None,
            dependencies: HashSet::new(),
        };
        refresh_authority_dependencies(hir, &mut propagation);
        obligations.push(propagation);

        if let Some(function) = function_for_owner(hir, owner) {
            let mut sites = Vec::new();
            collect_authority_sites(&function.body, &hir.engine, &mut sites);
            for (kind, site, context, span, dependencies) in sites {
                let id = AuthorityObligationId(obligations.len() as u32);
                obligations.push(AuthorityObligation {
                    id,
                    owner,
                    kind,
                    state: ObligationState::Pending,
                    last_generation: u64::MAX,
                    attempts: 0,
                    context,
                    span: Some(span),
                    site: Some(site),
                    dependencies: dependencies
                        .into_iter()
                        .map(|var| {
                            hir.engine
                                .unresolved_type_var_representative_for_dependency(var)
                                .unwrap_or(var)
                        })
                        .collect(),
                });
            }
        }
    }
    obligations
}

pub(in crate::infer) fn run_authority_obligation(
    hir: &mut PartialHir,
    selection_index: &crate::selection::SelectionIndex,
    obligation: &mut AuthorityObligation,
    strict: bool,
    try_strict: bool,
) -> Result<AuthorityPassResult, Vec<ResolveError>> {
    if obligation.state != ObligationState::Pending {
        return Ok(AuthorityPassResult {
            progress: false,
            pending: false,
            ambiguous: obligation.state == ObligationState::Ambiguous,
        });
    }
    let generation = hir.engine.substitution_generation();
    if obligation.last_generation == generation {
        return Ok(AuthorityPassResult {
            progress: false,
            pending: true,
            ambiguous: false,
        });
    }
    let owners = HashSet::from([obligation.owner]);
    let previous_owner = hir.constraint_store.replace_owner(obligation.owner);
    let result = match obligation.kind {
        AuthorityObligationKind::Propagation => {
            propagate_function_instances_for_owners_with_progress(hir, &owners)
        }
        AuthorityObligationKind::DeferredCall
        | AuthorityObligationKind::CallableCall
        | AuthorityObligationKind::MethodCall
        | AuthorityObligationKind::Field
        | AuthorityObligationKind::TryBranch
        | AuthorityObligationKind::FromResidual => materialize_authority_site(
            hir,
            selection_index,
            obligation.owner,
            obligation.site.clone().expect("selection obligation site"),
            strict,
            try_strict,
        ),
    };
    hir.constraint_store.replace_owner(previous_owner);
    let result = result?;
    obligation.last_generation = generation;
    obligation.attempts = obligation.attempts.saturating_add(1);
    if obligation.kind != AuthorityObligationKind::Propagation {
        if result.ambiguous {
            obligation.state = ObligationState::Ambiguous;
        } else if !result.pending {
            obligation.state = ObligationState::Solved;
        }
    }
    refresh_authority_dependencies(hir, obligation);
    Ok(result)
}

fn refresh_authority_dependencies(hir: &PartialHir, obligation: &mut AuthorityObligation) {
    obligation.dependencies.clear();
    let ConstraintOwner::Body(_) = obligation.owner else {
        return;
    };
    let function = function_for_owner(hir, obligation.owner);
    let Some(function) = function else {
        return;
    };
    if let Some(selected_site) = obligation.site.as_ref() {
        if let Some(dependencies) =
            authority_site_dependencies(&function.body, &hir.engine, selected_site)
        {
            obligation.dependencies = dependencies;
        }
    } else {
        for ty in function
            .params
            .iter()
            .map(|param| &param.ty)
            .chain(std::iter::once(&function.ret_type))
        {
            collect_type_vars(&hir.engine.resolve(ty), &mut obligation.dependencies);
        }
        collect_block_type_vars(&function.body, &hir.engine, &mut obligation.dependencies);
    }
    let dependencies = obligation.dependencies.drain().collect::<Vec<_>>();
    for var in dependencies {
        obligation.dependencies.insert(
            hir.engine
                .unresolved_type_var_representative_for_dependency(var)
                .unwrap_or(var),
        );
    }
}

pub(super) fn function_for_owner(hir: &PartialHir, owner: ConstraintOwner) -> Option<&HirFunction> {
    let ConstraintOwner::Body(id) = owner else {
        return None;
    };
    hir.body_owner(id)
}

pub(in crate::infer) fn propagate_function_instances_for_owners_with_progress(
    hir: &mut PartialHir,
    owners: &HashSet<ConstraintOwner>,
) -> Result<AuthorityPassResult, Vec<ResolveError>> {
    let before_counts = authority_counts(hir, Some(owners));
    let mut constrained_vars = HashMap::new();
    let mut callees = HashSet::new();
    for &owner in owners {
        if let Some(function) = function_for_owner(hir, owner) {
            super::call_sites::collect_direct_callees(&function.body, &mut callees);
        }
    }
    // Snapshot before propagation mutates the engine; agreement still considers all callers.
    // The definite conflicts and their call sites are cached on the engine so the
    // undetermined-receiver diagnostic can name both call sites (issue #209).
    let conflicts = super::call_sites::caller_conflicts(hir);
    hir.engine.set_conflicting_receiver_sites(conflicts.sites);
    for id in callees {
        let Some(function) = function_for_owner(hir, ConstraintOwner::Body(id)) else {
            continue;
        };
        if !function.generic_params.is_empty() || function.params.iter().any(|p| p.is_ref) {
            continue;
        }
        // A signatureless free function is generalized after quiescence, so each
        // call instantiates its header fresh instead of seeding it: seeding from
        // one caller is irreversible and merges callers whose argument types are
        // still unsolved. Only receivers of the body's member, operator, field
        // and tuple-index sites need one concrete type; those stay caller-seeded
        // unless callers disagree. Item signatures cannot contain holes, so a
        // non-generic free function with header variables is signatureless; an
        // annotated one has no header variables and takes this branch harmlessly.
        let signatureless_free_function = hir.functions.contains_key(&function.id);
        let mut shared = if signatureless_free_function {
            receiver_signature_vars(hir, function)
        } else {
            constrained_signature_vars(hir, function)
        };
        if !shared.is_empty() {
            shared.retain(|var| !conflicts.vars.contains(var));
        }
        shared.extend(super::call_sites::field_receiver_vars(hir, function));
        if !shared.is_empty() {
            constrained_vars.insert(function.id, shared);
        }
    }
    // Free functions by id, then impl methods by impl and method name; trait
    // methods are not propagated. Each body is moved out while it is walked:
    // propagation reads only callee signatures.
    let mut errors = Vec::new();
    let mut function_ids = Vec::new();
    let mut impl_methods = Vec::new();
    for owner in owners {
        let ConstraintOwner::Body(id) = *owner else {
            continue;
        };
        match hir.body_slot(id) {
            Some(BodySlot::Function) => function_ids.push(id),
            Some(BodySlot::ImplMethod(impl_id)) => {
                if let Some(method) = hir.body_owner(id) {
                    impl_methods.push((impl_id, method.name.clone(), id));
                }
            }
            Some(BodySlot::TraitMethod(_)) | None => {}
        }
    }
    function_ids.sort_unstable();
    impl_methods.sort_unstable();
    for id in function_ids {
        let Some(mut body) = hir.take_body(BodySlot::Function, id) else {
            continue;
        };
        propagate_block(hir, &mut body, &constrained_vars, &mut errors);
        if let Some(function) = hir.functions.get_mut(&id) {
            let _ = hir.engine.unify(&function.ret_type, &body.ty);
            function.ret_type = hir.engine.resolve(&function.ret_type);
            function.body = body;
        }
    }
    for (impl_id, _, id) in impl_methods {
        let slot = BodySlot::ImplMethod(impl_id);
        let Some(mut body) = hir.take_body(slot, id) else {
            continue;
        };
        propagate_block(hir, &mut body, &constrained_vars, &mut errors);
        if let Some(method) = hir.body_in_slot_mut(slot, id) {
            method.body = body;
        }
    }

    if errors.is_empty() {
        let after = authority_counts(hir, Some(owners));
        // Instance propagation may create fresh call-site variables without
        // changing any authority; that is not observable progress for the
        // driver and must not keep waking the same call forever.
        Ok(AuthorityPassResult {
            progress: after != before_counts,
            pending: after.pending_methods > 0
                || after.pending_residuals > 0
                || after.pending_fields > 0,
            ambiguous: false,
        })
    } else {
        Err(errors)
    }
}
