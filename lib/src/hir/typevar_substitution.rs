use super::visit::visit_function_types_mut;
use super::*;

/// Substitute only the generic identity or TypeVars reachable from the original
/// self type with a concrete type when injecting trait default methods into
/// concrete impl types.
pub fn substitute_typevars_in_function(
    func: &mut HirFunction,
    source_ty: &Type,
    concrete_ty: &Type,
) {
    let mut target_ids: HashSet<TypeVarId> = HashSet::new();
    let mut target_generic_ids: HashSet<GenericParamId> = HashSet::new();
    crate::type_services::visit::visit_type(source_ty, &mut |nested: &Type| match nested {
        Type::TypeVar(id) => {
            target_ids.insert(*id);
        }
        Type::Generic(id) => {
            target_generic_ids.insert(*id);
        }
        _ => {}
    });

    if target_ids.is_empty() && target_generic_ids.is_empty() {
        return;
    }

    let mut folder = TargetSelfFolder {
        target_ids: &target_ids,
        target_generic_ids: &target_generic_ids,
        concrete_ty,
    };
    visit_function_types_mut(func, |ty| {
        crate::type_services::visit::fold_type_in_place(ty, &mut folder);
    });
}

struct TargetSelfFolder<'a> {
    target_ids: &'a HashSet<TypeVarId>,
    target_generic_ids: &'a HashSet<GenericParamId>,
    concrete_ty: &'a Type,
}

impl crate::type_services::visit::TypeFolder for TargetSelfFolder<'_> {
    fn fold_type(&mut self, ty: Type) -> Type {
        match ty {
            Type::TypeVar(id) if self.target_ids.contains(&id) => self.concrete_ty.clone(),
            Type::Generic(id) if self.target_generic_ids.contains(&id) => self.concrete_ty.clone(),
            other => crate::type_services::visit::fold_type_children(other, self),
        }
    }
}
