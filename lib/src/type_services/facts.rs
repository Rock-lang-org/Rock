use std::collections::BTreeSet;

use crate::ids::TypeId;
use crate::type_context::Ty;
use crate::types::{GenericParamId, Type};

pub struct TypeFacts;

impl TypeFacts {
    pub fn is_integer(ty: &Type) -> bool {
        ty.is_integer()
    }

    #[cfg(test)]
    pub fn is_signed_integer(ty: &Type) -> bool {
        ty.is_signed_integer()
    }

    #[cfg(test)]
    pub fn is_unsigned_integer(ty: &Type) -> bool {
        ty.is_unsigned_integer()
    }

    #[cfg(test)]
    pub fn is_float(ty: &Type) -> bool {
        ty.is_float()
    }

    #[cfg(test)]
    pub fn is_numeric(ty: &Type) -> bool {
        ty.is_numeric()
    }

    pub fn is_concrete(ty: &Type) -> bool {
        ty.is_concrete()
    }

    /// Specialization arguments may be closed constructors rather than runtime values.
    #[cfg(test)]
    pub fn is_concrete_type_argument(ty: &Type) -> bool {
        ty.is_concrete_type_argument()
    }

    pub fn is_codegen_concrete(ty: &Type) -> bool {
        ty.is_codegen_concrete()
    }

    pub fn is_copy(ty: &Type) -> bool {
        ty.is_copy()
    }

    pub fn is_copy_id<'a, F>(id: TypeId, ty: F) -> bool
    where
        F: Copy + Fn(TypeId) -> &'a Ty,
    {
        Self::is_copy_id_with_generics(id, ty, None)
    }

    pub fn is_copy_id_with_generics<'a, F>(
        id: TypeId,
        ty: F,
        copy_generics: Option<&BTreeSet<GenericParamId>>,
    ) -> bool
    where
        F: Copy + Fn(TypeId) -> &'a Ty,
    {
        match ty(id) {
            Ty::I8
            | Ty::I16
            | Ty::I32
            | Ty::I64
            | Ty::U8
            | Ty::U16
            | Ty::U32
            | Ty::U64
            | Ty::F32
            | Ty::F64
            | Ty::Bool
            | Ty::Char
            | Ty::Unit
            | Ty::Str
            | Ty::Slice(_)
            | Ty::Pointer(_) => true,
            Ty::Function { .. } => false,
            Ty::Reference { mutable: false, .. } => true,
            Ty::Tuple(elems) => elems
                .iter()
                .all(|elem| Self::is_copy_id_with_generics(*elem, ty, copy_generics)),
            Ty::Array { inner, .. } => Self::is_copy_id_with_generics(*inner, ty, copy_generics),
            Ty::Generic(param) => copy_generics.is_some_and(|set| set.contains(param)),
            Ty::Reference { mutable: true, .. }
            | Ty::Projection { .. }
            | Ty::Struct { .. }
            | Ty::Enum { .. }
            | Ty::TypeVar(_)
            | Ty::Constructor { .. }
            | Ty::Apply { .. }
            | Ty::Lambda { .. }
            | Ty::BoundVar { .. }
            | Ty::Error
            | Ty::ConstValue(_)
            | Ty::Never => false,
        }
    }

    #[cfg(test)]
    pub fn contains_reference(ty: &Type) -> bool {
        ty.contains_reference()
    }
}

#[cfg(test)]
mod tests;
