use crate::ids::TypeId;
#[cfg(test)]
use crate::type_context::TyFunctionCapture;
use crate::type_context::{Ty, TypeContext};
use crate::type_services::facts::TypeFacts;
use crate::type_services::kind::Kind;
#[cfg(test)]
use crate::types::CallableKind;
use crate::types::Type;

#[derive(Clone, Copy)]
pub struct TypeView<'a> {
    context: &'a TypeContext,
}

impl<'a> TypeView<'a> {
    pub fn new(context: &'a TypeContext) -> Self {
        Self { context }
    }

    pub fn ty(&self, id: TypeId) -> &'a Ty {
        self.context.ty(id)
    }

    pub fn try_ty(&self, id: TypeId) -> Option<&'a Ty> {
        self.context.try_ty(id)
    }

    pub fn kind(&self, id: TypeId) -> &'a Kind {
        self.context.kind(id)
    }

    pub fn type_for(&self, id: TypeId) -> Type {
        self.context.type_for(id)
    }

    pub fn id_for_type(&self, ty: &Type) -> Option<TypeId> {
        self.context.id_for_type(ty)
    }

    pub fn find_ty(&self, ty: &Ty) -> Option<TypeId> {
        self.context.find_ty(ty)
    }

    #[cfg(test)]
    pub fn callable_kind(&self, id: TypeId) -> Option<CallableKind> {
        match self.ty(id) {
            Ty::Function { callable_kind, .. } => Some(*callable_kind),
            _ => None,
        }
    }

    #[cfg(test)]
    pub fn captures(&self, id: TypeId) -> Option<&'a [TyFunctionCapture]> {
        match self.ty(id) {
            Ty::Function { captures, .. } => Some(captures),
            _ => None,
        }
    }

    #[cfg(test)]
    pub fn is_slice_shape(&self, id: TypeId) -> bool {
        matches!(self.ty(id), Ty::Slice(_))
    }

    pub fn is_fat_pointer_shape(&self, id: TypeId) -> bool {
        match self.ty(id) {
            Ty::Reference { inner, .. } | Ty::Pointer(inner) => {
                matches!(self.ty(*inner), Ty::Slice(_) | Ty::Str)
            }
            _ => false,
        }
    }

    pub fn is_unit(&self, id: TypeId) -> bool {
        matches!(self.ty(id), Ty::Unit)
    }

    pub fn is_integer(&self, id: TypeId) -> bool {
        matches!(
            self.ty(id),
            Ty::I8 | Ty::I16 | Ty::I32 | Ty::I64 | Ty::U8 | Ty::U16 | Ty::U32 | Ty::U64
        )
    }

    pub fn is_signed_integer(&self, id: TypeId) -> bool {
        matches!(self.ty(id), Ty::I8 | Ty::I16 | Ty::I32 | Ty::I64)
    }

    pub fn is_float(&self, id: TypeId) -> bool {
        matches!(self.ty(id), Ty::F32 | Ty::F64)
    }

    pub fn is_bool(&self, id: TypeId) -> bool {
        matches!(self.ty(id), Ty::Bool)
    }

    pub fn is_char(&self, id: TypeId) -> bool {
        matches!(self.ty(id), Ty::Char)
    }

    pub fn is_function(&self, id: TypeId) -> bool {
        matches!(self.ty(id), Ty::Function { .. })
    }

    pub fn is_copy(&self, id: TypeId) -> bool {
        TypeFacts::is_copy_id(id, |id| self.ty(id))
    }

    pub fn is_copy_with_generics(
        &self,
        id: TypeId,
        copy_generics: &std::collections::BTreeSet<crate::types::GenericParamId>,
    ) -> bool {
        TypeFacts::is_copy_id_with_generics(id, |id| self.ty(id), Some(copy_generics))
    }
}
