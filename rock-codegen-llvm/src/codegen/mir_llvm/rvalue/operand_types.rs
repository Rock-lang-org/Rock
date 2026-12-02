use crate::codegen::{CodeGen, CodegenError};
use crate::ids::TypeId;
use crate::mir::{Constant, Operand};
use crate::type_context::Ty;

use super::super::MirFunctionContext;

impl<'ctx> CodeGen<'ctx> {
    pub(crate) fn mir_operand_ty_id(
        &mut self,
        context: &MirFunctionContext<'ctx>,
        operand: &Operand,
    ) -> Result<TypeId, CodegenError> {
        match operand {
            Operand::Copy(place) | Operand::Move(place) => {
                let (_, ty) = self.compile_mir_place_local_id(context, place)?;
                Ok(ty)
            }
            Operand::Constant(Constant::Int(_)) => Ok(self.type_context.intern_ty(Ty::I64)),
            Operand::Constant(Constant::Float(_)) => Ok(self.type_context.intern_ty(Ty::F64)),
            Operand::Constant(Constant::Bool(_)) => Ok(self.type_context.intern_ty(Ty::Bool)),
            Operand::Constant(Constant::Char(_)) => Ok(self.type_context.intern_ty(Ty::Char)),
            Operand::Constant(Constant::Unit) => Ok(self.type_context.intern_ty(Ty::Unit)),
            Operand::Constant(Constant::TypeId(id)) => Ok(*id),
            Operand::Constant(constant) => Err(CodegenError::backend_contract(format!(
                "MIR constant type is not available for codegen: {:?}",
                constant
            ))),
        }
    }

    pub(super) fn mir_binary_op_ty_id(
        &mut self,
        context: &MirFunctionContext<'ctx>,
        lhs: &Operand,
        rhs: &Operand,
    ) -> Result<TypeId, CodegenError> {
        let lhs_ty = self.mir_operand_ty_id(context, lhs)?;
        if matches!(lhs, Operand::Constant(Constant::Int(_))) {
            let rhs_ty = self.mir_operand_ty_id(context, rhs)?;
            if self.type_view().is_integer(rhs_ty) {
                return Ok(rhs_ty);
            }
        }
        Ok(lhs_ty)
    }
}
