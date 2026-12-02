use inkwell::values::BasicValueEnum;

use crate::codegen::{CodeGen, CodegenError};
use crate::ids::TypeId;
use crate::type_context::Ty;

impl<'ctx> CodeGen<'ctx> {
    pub(super) fn compile_array_unpack(
        &mut self,
        values: &[BasicValueEnum<'ctx>],
        arg_type_ids: &[TypeId],
        result: TypeId,
    ) -> Result<BasicValueEnum<'ctx>, CodegenError> {
        let ([value], [arg_ty]) = (values, arg_type_ids) else {
            return Err(CodegenError::from(
                "ArrayUnpack requires one array and a tuple result",
            ));
        };
        let (
            Ty::Array {
                inner: element,
                len: length,
            },
            Ty::Tuple(fields),
        ) = (self.type_view().ty(*arg_ty), self.type_view().ty(result))
        else {
            return Err(CodegenError::from(
                "ArrayUnpack requires one array and a tuple result",
            ));
        };
        if length.concrete() != Some(fields.len() as u64)
            || fields.iter().any(|field| field != element)
        {
            return Err(CodegenError::from(
                "ArrayUnpack result must contain every array element exactly once",
            ));
        }
        let field_count = fields.len();
        let mut tuple = self.llvm_type_id(result)?.into_struct_type().get_undef();
        for index in 0..field_count {
            let field = self
                .builder
                .build_extract_value(value.into_array_value(), index as u32, "unpack_element")
                .map_err(|error| {
                    CodegenError::from(format!("ArrayUnpack extraction failed: {error}"))
                })?;
            tuple = self
                .builder
                .build_insert_value(tuple, field, index as u32, "unpack_tuple")
                .map_err(|error| {
                    CodegenError::from(format!("ArrayUnpack insertion failed: {error}"))
                })?
                .into_struct_value();
        }
        Ok(tuple.into())
    }
}
