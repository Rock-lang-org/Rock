//! Substitution of trait-impl types into default method bodies.

use std::collections::HashMap;

use crate::hir::visit::visit_function_types_mut;
use crate::hir::*;
use crate::ids::DefId;
use crate::types::{GenericParamId, Type};

pub(super) fn substitute_self(
    ty: &Type,
    impl_type: &Type,
    impl_trait_id: Option<DefId>,
    impl_trait_arg_types: &[Type],
    impl_associated_types: &[HirAssociatedTypeDef],
    generic_subst: &HashMap<GenericParamId, Type>,
) -> Type {
    struct SelfSubstituter<'a> {
        impl_type: &'a Type,
        impl_trait_id: Option<DefId>,
        impl_trait_arg_types: &'a [Type],
        impl_associated_types: &'a [HirAssociatedTypeDef],
        generic_subst: &'a HashMap<GenericParamId, Type>,
    }

    impl crate::type_services::visit::TypeFolder for SelfSubstituter<'_> {
        fn fold_type(&mut self, ty: Type) -> Type {
            match ty {
                Type::Generic(param) => self
                    .generic_subst
                    .get(&param)
                    .cloned()
                    .unwrap_or(Type::Generic(param)),
                Type::Projection {
                    ty,
                    trait_id,
                    assoc_type,
                    trait_args,
                } => {
                    let substituted_ty = self.fold_type(*ty);
                    let substituted_trait_args = trait_args
                        .into_iter()
                        .map(|arg| self.fold_type(arg))
                        .collect::<Vec<_>>();

                    if substituted_ty == *self.impl_type
                        && self.impl_trait_id == Some(trait_id)
                        && assoc_type.owner == trait_id
                        && substituted_trait_args == self.impl_trait_arg_types
                    {
                        if let Some(assoc) = self
                            .impl_associated_types
                            .iter()
                            .find(|item| item.id == assoc_type.assoc_type_id)
                        {
                            return self.fold_type(assoc.ty.clone());
                        }
                    }

                    Type::Projection {
                        ty: Box::new(substituted_ty),
                        trait_id,
                        assoc_type,
                        trait_args: substituted_trait_args,
                    }
                }
                other => crate::type_services::visit::fold_type_children(other, self),
            }
        }
    }

    crate::type_services::visit::fold_type(
        ty.clone(),
        &mut SelfSubstituter {
            impl_type,
            impl_trait_id,
            impl_trait_arg_types,
            impl_associated_types,
            generic_subst,
        },
    )
}

pub(super) fn substitute_trait_impl_types_in_function(
    func: &mut HirFunction,
    impl_type: &Type,
    impl_trait_id: Option<DefId>,
    impl_trait_arg_types: &[Type],
    impl_associated_types: &[HirAssociatedTypeDef],
    generic_subst: &HashMap<GenericParamId, Type>,
) {
    visit_function_types_mut(func, |ty| {
        *ty = substitute_self(
            ty,
            impl_type,
            impl_trait_id,
            impl_trait_arg_types,
            impl_associated_types,
            generic_subst,
        );
    });
}
