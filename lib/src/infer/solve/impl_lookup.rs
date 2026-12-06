use std::collections::HashMap;

use crate::hir::{HirEnum, HirImplFor, HirImplReceiverPattern, HirPhase, HirStruct};
use crate::ids::DefId;
use crate::types::{CallableKind, Type};

use super::auto_traits::{auto_trait_satisfied, type_is_sized};
use super::BuiltinTraitIds;

/// Check whether `ty` has an impl of the canonical trait ID in the given impl list.
///
/// Matches on the `type_name` field of `HirImpl`. Generic impls (with
/// `type_generics` non-empty, e.g. `impl<T> Show for Vec<T>`) are treated as
/// matching any type of the right shape.
#[allow(clippy::too_many_arguments)]
pub(super) fn impl_exists_for<P: HirPhase>(
    ty: &Type,
    trait_id: DefId,
    trait_args: &[Type],
    impls: &HashMap<DefId, HirImplFor<P>>,
    selection_index: Option<&crate::selection::SelectionIndex>,
    structs: &HashMap<DefId, HirStruct>,
    enums: &HashMap<DefId, HirEnum>,
    builtin_traits: BuiltinTraitIds,
    assumed: &dyn Fn(&Type, DefId, &[Type]) -> bool,
) -> bool {
    if assumed(ty, trait_id, trait_args) {
        return true;
    }
    if builtin_traits.sized == Some(trait_id) {
        return type_is_sized(ty);
    }
    if builtin_traits.copy == Some(trait_id) {
        if !trait_args.is_empty() {
            return false;
        }
        let element_is_copy = |element: &Type| {
            impl_exists_for(
                element,
                trait_id,
                &[],
                impls,
                selection_index,
                structs,
                enums,
                builtin_traits,
                assumed,
            )
        };
        match ty {
            // Generic parameters are Copy only through an in-scope `T: Copy`
            // assumption; structural facts know nothing about them.
            Type::Generic(_) | Type::TypeVar(_) => return assumed(ty, trait_id, &[]),
            Type::Tuple(elements) => return elements.iter().all(element_is_copy),
            Type::Array(element, _) => return element_is_copy(element),
            Type::Struct { .. } | Type::Enum { .. } => {}
            _ => return crate::type_services::facts::TypeFacts::is_copy(ty),
        }
    }

    if let Some(satisfied) = callable_trait_satisfied(ty, trait_id, trait_args, builtin_traits) {
        return satisfied;
    }

    if explicit_impl_exists_for(
        ty,
        trait_id,
        trait_args,
        impls,
        selection_index,
        structs,
        enums,
        builtin_traits,
        assumed,
    ) {
        return true;
    }

    auto_trait_satisfied(
        ty,
        trait_id,
        impls,
        selection_index,
        structs,
        enums,
        builtin_traits,
        &mut std::collections::HashSet::new(),
        assumed,
    )
}

#[allow(clippy::too_many_arguments)]
pub(super) fn explicit_impl_exists_for<P: HirPhase>(
    ty: &Type,
    trait_id: DefId,
    trait_args: &[Type],
    impls: &HashMap<DefId, HirImplFor<P>>,
    selection_index: Option<&crate::selection::SelectionIndex>,
    structs: &HashMap<DefId, HirStruct>,
    enums: &HashMap<DefId, HirEnum>,
    builtin_traits: BuiltinTraitIds,
    assumed: &dyn Fn(&Type, DefId, &[Type]) -> bool,
) -> bool {
    let marker_provider_crate = if builtin_traits.send == Some(trait_id)
        || builtin_traits.sync == Some(trait_id)
        || builtin_traits.owned == Some(trait_id)
    {
        Some(trait_id.crate_id)
    } else {
        None
    };
    let matches_impl = |id: DefId| {
        if marker_provider_crate.is_some_and(|provider| id.crate_id != provider) {
            return false;
        }
        let Some(imp) = impls.get(&id) else {
            return false;
        };
        if imp.trait_id != Some(trait_id) || !impl_receiver_owner_matches(ty, imp, structs, enums) {
            return false;
        }

        let Some(mut subst) = callable_impl_substitution(imp, ty, trait_id, builtin_traits, impls)
        else {
            return false;
        };

        impl_trait_args_match(&imp.trait_arg_types, trait_args, &mut subst)
            && impl_bounds_satisfied(
                imp,
                &subst,
                impls,
                selection_index,
                structs,
                enums,
                builtin_traits,
                assumed,
            )
    };
    if let Some(index) = selection_index {
        index
            .impls_for_trait(trait_id)
            .iter()
            .copied()
            .any(matches_impl)
    } else {
        let mut impl_ids = impls
            .iter()
            .filter(|(_, imp)| imp.trait_id == Some(trait_id))
            .map(|(id, _)| *id)
            .collect::<Vec<_>>();
        impl_ids.sort();
        impl_ids.into_iter().any(matches_impl)
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn impl_bounds_satisfied<P: HirPhase>(
    imp: &HirImplFor<P>,
    subst: &HashMap<crate::types::GenericParamId, Type>,
    impls: &HashMap<DefId, HirImplFor<P>>,
    selection_index: Option<&crate::selection::SelectionIndex>,
    structs: &HashMap<DefId, HirStruct>,
    enums: &HashMap<DefId, HirEnum>,
    builtin_traits: BuiltinTraitIds,
    assumed: &dyn Fn(&Type, DefId, &[Type]) -> bool,
) -> bool {
    imp.bounds.iter().all(|(generic_param, bounds)| {
        let Some(ty) = subst.get(generic_param) else {
            return false;
        };

        bounds.iter().all(|bound| {
            let type_args: Vec<Type> = bound
                .type_args
                .iter()
                .map(|arg| arg.substitute_generics(subst))
                .collect();
            impl_exists_for(
                ty,
                bound.trait_id,
                &type_args,
                impls,
                selection_index,
                structs,
                enums,
                builtin_traits,
                assumed,
            )
        })
    })
}

pub(super) fn callable_trait_satisfied(
    ty: &Type,
    trait_id: DefId,
    trait_args: &[Type],
    builtin_traits: BuiltinTraitIds,
) -> Option<bool> {
    let required_kind = if builtin_traits.fn_trait == Some(trait_id) {
        CallableKind::Fn
    } else if builtin_traits.fn_mut == Some(trait_id) {
        CallableKind::FnMut
    } else if builtin_traits.fn_once == Some(trait_id) {
        CallableKind::FnOnce
    } else {
        return None;
    };
    let Type::Function {
        params,
        ret,
        callable_kind,
        safety,
        ..
    } = ty
    else {
        return None;
    };
    if trait_args.len() != 2
        || *callable_kind > required_kind
        || *safety == crate::types::FunctionSafety::Unsafe
    {
        return Some(false);
    }
    let args = match params.as_slice() {
        [] => Type::Unit,
        [param] => param.clone(),
        params => Type::Tuple(params.to_vec()),
    };
    let args_match = trait_args[0] == args
        || matches!((&trait_args[0], &args), (Type::Tuple(elements), Type::Unit) if elements.is_empty());
    Some(args_match && trait_args[1] == **ret)
}

/// Reduces impl projections using only the impl table: the unique impl of the
/// projection's trait whose receiver and trait arguments match its base.
pub(super) struct ImplTableProjections<'a, P: HirPhase> {
    pub(super) impls: &'a HashMap<DefId, HirImplFor<P>>,
    pub(super) selection_index: &'a crate::selection::SelectionIndex,
}

impl<P: HirPhase> crate::type_services::projection::ProjectionProvider
    for ImplTableProjections<'_, P>
{
    fn resolve_projection_output(
        &self,
        base_ty: &Type,
        trait_id: DefId,
        assoc_type_id: crate::ids::AssocTypeId,
        trait_args: &[Type],
    ) -> Option<Type> {
        let mut found = None;
        for &id in self.selection_index.impls_for_trait(trait_id) {
            let Some(imp) = self.impls.get(&id) else {
                continue;
            };
            if imp.trait_id != Some(trait_id) {
                continue;
            }
            let Some(subst) = crate::type_services::projection::impl_projection_substitution(
                &imp.receiver_pattern,
                &imp.trait_arg_types,
                base_ty,
                trait_args,
            ) else {
                continue;
            };
            // Two matching impls are ambiguous even when the first lacks the
            // associated type, so track the match itself, not its output.
            if found.is_some() {
                return None;
            }
            found = Some((imp, subst));
        }
        let (imp, subst) = found?;
        imp.associated_types
            .iter()
            .find(|assoc| assoc.id == assoc_type_id)
            .map(|assoc| assoc.ty.substitute_generics(&subst))
    }

    fn find_projection_impl(
        &self,
        base_ty: &Type,
        trait_id: DefId,
        trait_args: &[Type],
    ) -> Option<crate::type_services::projection::ProjectionImpl> {
        let mut found = None;
        for &id in self.selection_index.impls_for_trait(trait_id) {
            let Some(imp) = self.impls.get(&id) else {
                continue;
            };
            if imp.trait_id != Some(trait_id) {
                continue;
            }
            if crate::type_services::projection::impl_projection_substitution(
                &imp.receiver_pattern,
                &imp.trait_arg_types,
                base_ty,
                trait_args,
            )
            .is_none()
            {
                continue;
            }
            if found.is_some() {
                return None;
            }
            found = Some(crate::type_services::projection::ProjectionImpl {
                impl_id: imp.id,
                receiver_pattern: imp.receiver_pattern.clone(),
                trait_arg_types: imp.trait_arg_types.clone(),
                associated_types: imp
                    .associated_types
                    .iter()
                    .map(
                        |assoc| crate::type_services::projection::ProjectionAssociatedType {
                            id: assoc.id,
                            name: assoc.name.clone(),
                            ty: assoc.ty.clone(),
                        },
                    )
                    .collect(),
            });
        }
        found
    }
}

/// A concrete callable that can satisfy a callable bound for no choice of the
/// bound's free variables (`(String) -> Vec I64: FnMut String, (Result ?b, E)`).
pub(super) fn callable_trait_impossible(
    ty: &Type,
    trait_id: DefId,
    trait_args: &[Type],
    builtin_traits: BuiltinTraitIds,
) -> bool {
    let callable_traits = [
        builtin_traits.fn_trait,
        builtin_traits.fn_mut,
        builtin_traits.fn_once,
    ];
    if !callable_traits.contains(&Some(trait_id)) {
        return false;
    }
    let Type::Function { params, ret, .. } = ty else {
        return false;
    };
    // Only the signature shape is decided here: callable kind and captures may
    // still be inferred and are left to the exact check.
    if trait_args.len() != 2 {
        return true;
    }
    let args = match params.as_slice() {
        [] => Type::Unit,
        [param] => param.clone(),
        params => Type::Tuple(params.to_vec()),
    };
    let args_compatible = shapes_compatible(&trait_args[0], &args)
        || matches!((&trait_args[0], &args), (Type::Tuple(elements), Type::Unit) if elements.is_empty());
    !(args_compatible && shapes_compatible(&trait_args[1], ret))
}

/// Whether two types could become equal once their inference variables are
/// solved. Anything not decomposed here is conservatively compatible.
fn shapes_compatible(left: &Type, right: &Type) -> bool {
    let all = |left: &[Type], right: &[Type]| {
        left.len() == right.len()
            && left
                .iter()
                .zip(right)
                .all(|(left, right)| shapes_compatible(left, right))
    };
    match (left, right) {
        (Type::TypeVar(_) | Type::Generic(_) | Type::Projection { .. } | Type::Error, _)
        | (_, Type::TypeVar(_) | Type::Generic(_) | Type::Projection { .. } | Type::Error) => true,
        (Type::Struct { id: a, args: x }, Type::Struct { id: b, args: y })
        | (Type::Enum { id: a, args: x }, Type::Enum { id: b, args: y }) => a == b && all(x, y),
        (Type::Tuple(x), Type::Tuple(y)) => all(x, y),
        (
            Type::Reference {
                mutable: a,
                inner: x,
            },
            Type::Reference {
                mutable: b,
                inner: y,
            },
        ) => a == b && shapes_compatible(x, y),
        (Type::Struct { .. } | Type::Enum { .. } | Type::Tuple(_), _)
        | (_, Type::Struct { .. } | Type::Enum { .. } | Type::Tuple(_)) => false,
        _ => true,
    }
}

pub(super) fn callable_impl_substitution<P: HirPhase>(
    imp: &HirImplFor<P>,
    ty: &Type,
    trait_id: DefId,
    builtin: BuiltinTraitIds,
    impls: &HashMap<DefId, HirImplFor<P>>,
) -> Option<HashMap<crate::types::GenericParamId, Type>> {
    if [builtin.fn_trait, builtin.fn_mut, builtin.fn_once].contains(&Some(trait_id)) {
        if let HirImplReceiverPattern::Exact(pattern) = &imp.receiver_pattern {
            let mut subst = HashMap::new();
            return crate::selection::type_pattern_matches(pattern, ty, &mut subst)
                .then_some(subst);
        }
    }
    crate::selection::impl_receiver_pattern_substitution(imp, ty, impls.values())
}

fn impl_trait_args_match(
    expected: &[Type],
    actual: &[Type],
    subst: &mut HashMap<crate::types::GenericParamId, Type>,
) -> bool {
    if expected.len() != actual.len() {
        return false;
    }

    expected
        .iter()
        .zip(actual.iter())
        .all(|(expected, actual)| {
            matches!((expected, actual), (Type::Tuple(items), Type::Unit) if items.is_empty())
                || matches!((expected, actual), (Type::Unit, Type::Tuple(items)) if items.is_empty())
                || crate::selection::type_pattern_matches(expected, actual, subst)
        })
}

pub(super) fn impl_receiver_owner_matches<P: HirPhase>(
    ty: &Type,
    imp: &HirImplFor<P>,
    structs: &HashMap<DefId, HirStruct>,
    enums: &HashMap<DefId, HirEnum>,
) -> bool {
    let pattern = &imp.receiver_pattern;
    if let (
        Type::Reference { .. } | Type::Array(..) | Type::Tuple(_),
        HirImplReceiverPattern::Exact(
            pattern @ (Type::Reference { .. } | Type::Array(..) | Type::Tuple(_)),
        ),
    ) = (ty, pattern)
    {
        // Generic borrowed, array and tuple receivers have different display
        // spellings once instantiated (`(A, B)` against `(I64, I64)`);
        // compare their structure and nominal IDs instead.
        return crate::selection::type_pattern_matches(pattern, ty, &mut HashMap::new());
    }
    if matches!(pattern, HirImplReceiverPattern::Exact(Type::Generic(_)))
        || matches!(
            pattern,
            HirImplReceiverPattern::Exact(Type::Apply { constructor, .. })
                if matches!(constructor.as_ref(), Type::Generic(_))
        )
    {
        return true;
    }
    if let Some(id) = constructor_owner_id(ty) {
        return (structs.contains_key(&id) || enums.contains_key(&id))
            && receiver_owner_id(imp) == Some(id);
    }
    match ty {
        Type::Struct { id, .. } => structs.contains_key(id) && receiver_owner_id(imp) == Some(*id),
        Type::Enum { id, .. } => enums.contains_key(id) && receiver_owner_id(imp) == Some(*id),
        _ => {
            let ty_name = type_base_name(ty);
            imp.type_name == ty_name
                || (!imp.type_generics.is_empty() && type_shape_matches(&imp.type_name, &ty_name))
        }
    }
}

fn constructor_owner_id(ty: &Type) -> Option<DefId> {
    match ty {
        Type::Constructor { id, .. } | Type::Struct { id, .. } | Type::Enum { id, .. } => Some(*id),
        Type::Apply { constructor, .. } => constructor_owner_id(constructor),
        Type::Lambda { body, .. } => constructor_owner_id(body),
        _ => None,
    }
}

pub(super) fn receiver_owner_id<P: HirPhase>(imp: &HirImplFor<P>) -> Option<DefId> {
    match &imp.receiver_pattern {
        crate::hir::HirImplReceiverPattern::Exact(Type::Struct { id, .. })
        | crate::hir::HirImplReceiverPattern::Exact(Type::Enum { id, .. }) => Some(*id),
        crate::hir::HirImplReceiverPattern::Constructor(ty) => constructor_owner_id(ty),
        crate::hir::HirImplReceiverPattern::Exact(_)
        | crate::hir::HirImplReceiverPattern::SliceFamily { .. } => None,
    }
}

fn fixed_array_len_from_type_name(type_name: &str) -> Option<usize> {
    let inner = type_name.strip_prefix('[')?.strip_suffix(']')?;
    let (_, len) = inner.split_once(';')?;
    len.trim().parse().ok()
}

fn type_shape_matches(candidate: &str, lookup: &str) -> bool {
    if candidate == lookup {
        return true;
    }

    match (
        fixed_array_len_from_type_name(candidate),
        fixed_array_len_from_type_name(lookup),
    ) {
        (Some(candidate_len), Some(lookup_len)) => candidate_len == lookup_len,
        _ => candidate == "Array" && lookup == "Array",
    }
}

/// Return the base name of a type for impl lookup (e.g. "I64", "Vec", "Point").
fn type_base_name(ty: &Type) -> String {
    match ty {
        Type::I8 => "I8".into(),
        Type::I16 => "I16".into(),
        Type::I32 => "I32".into(),
        Type::I64 => "I64".into(),
        Type::U8 => "U8".into(),
        Type::U16 => "U16".into(),
        Type::U32 => "U32".into(),
        Type::U64 => "U64".into(),
        Type::F32 => "F32".into(),
        Type::F64 => "F64".into(),
        Type::Bool => "Bool".into(),
        Type::Str => "Str".into(),
        Type::Char => "Char".into(),
        Type::Slice(_) => "Array".into(),
        Type::Array(_, _) => ty.to_string(),
        Type::Struct { .. } | Type::Enum { .. } => ty.to_string(),
        _ => ty.to_string(),
    }
}
