use inkwell::types::BasicType;
use inkwell::values::BasicValueEnum;
use inkwell::AtomicOrdering;

use crate::codegen::{CodeGen, CodegenError};
use crate::ids::TypeId;
use crate::mir::MirIntrinsicId;
use crate::type_context::Ty;

impl<'ctx> CodeGen<'ctx> {
    pub(crate) fn compile_intrinsic_values_with_type_ids(
        &mut self,
        intrinsic: MirIntrinsicId,
        compiled_args: &[BasicValueEnum<'ctx>],
        arg_type_ids: &[TypeId],
        ret_type_id: TypeId,
    ) -> Result<Option<BasicValueEnum<'ctx>>, CodegenError> {
        let normalized_args: Vec<TypeId> = arg_type_ids
            .iter()
            .map(|id| self.normalize_projection_type_id(*id))
            .collect();
        let normalized_ret = self.normalize_projection_type_id(ret_type_id);

        if intrinsic == MirIntrinsicId::ArrayUnpack {
            return self
                .compile_array_unpack(compiled_args, &normalized_args, normalized_ret)
                .map(Some);
        }
        if let MirIntrinsicId::Integer(integer) = intrinsic {
            let Some(&first_arg) = normalized_args.first() else {
                return Err(CodegenError::internal("invalid integer intrinsic arity"));
            };
            if compiled_args.len() != integer.arity()
                || normalized_args.len() != compiled_args.len()
            {
                return Err(CodegenError::internal("invalid integer intrinsic arity"));
            }
            let signed = self.type_view().is_signed_integer(first_arg);
            if !signed && !self.type_view().is_integer(first_arg) {
                return Err(CodegenError::internal(
                    "non-integer arithmetic intrinsic operand",
                ));
            }
            return self.compile_integer_intrinsic(integer, compiled_args, signed);
        }
        if intrinsic.is_value_intrinsic() {
            return self.compile_intrinsic_values(intrinsic, compiled_args, normalized_ret);
        }

        match intrinsic {
            MirIntrinsicId::AtomicU64Store => {
                if compiled_args.len() != 2 {
                    return Err(CodegenError::from(format!(
                        "Atomic U64 store expected 2 arguments, found {}",
                        compiled_args.len()
                    )));
                }
                let instruction = self
                    .builder
                    .build_store(
                        compiled_args[0].into_pointer_value(),
                        compiled_args[1].into_int_value(),
                    )
                    .map_err(|error| {
                        CodegenError::from(format!("Failed atomic U64 store: {error}"))
                    })?;
                instruction
                    .set_atomic_ordering(AtomicOrdering::SequentiallyConsistent)
                    .map_err(|error| {
                        CodegenError::from(format!("Failed atomic U64 store ordering: {error}"))
                    })?;
                instruction.set_alignment(8).map_err(|error| {
                    CodegenError::from(format!("Failed atomic U64 store alignment: {error}"))
                })?;
                Ok(None)
            }
            MirIntrinsicId::ArrayRefToSlice => {
                let Ty::Reference {
                    inner: ret_inner, ..
                } = self.type_view().ty(normalized_ret)
                else {
                    return Err(CodegenError::from(
                        "ArrayRefToSlice expected slice reference result",
                    ));
                };
                if !matches!(self.type_view().ty(*ret_inner), Ty::Slice(_)) {
                    return Err(CodegenError::from(
                        "ArrayRefToSlice expected slice reference result",
                    ));
                }
                let Ty::Reference {
                    inner: array_inner, ..
                } = self.type_view().ty(normalized_args[0])
                else {
                    return Err(CodegenError::from(
                        "ArrayRefToSlice expected borrowed array input",
                    ));
                };
                let array_inner = *array_inner;
                let Ty::Array { len, .. } = *self.type_view().ty(array_inner) else {
                    return Err(CodegenError::from(
                        "ArrayRefToSlice expected borrowed array input",
                    ));
                };

                let array_ptr = compiled_args[0].into_pointer_value();
                let zero = self.context.i64_type().const_int(0, false);
                let array_ty = self.llvm_type_id(array_inner)?;
                let data_ptr = unsafe {
                    self.builder
                        .build_gep(array_ty, array_ptr, &[zero, zero], "array_ref_slice_ptr")
                        .map_err(|e| {
                            CodegenError::from(format!("Failed ArrayRefToSlice gep: {}", e))
                        })?
                };
                self.make_fat_slice_value(
                    data_ptr,
                    self.context.i64_type().const_int(
                        len.concrete()
                            .ok_or_else(|| CodegenError::non_concrete_array_len(len))?,
                        false,
                    ),
                )
                .map(Some)
            }
            MirIntrinsicId::ArrayLen => match self.type_view().ty(normalized_args[0]) {
                Ty::Slice(_) => {
                    let arr = compiled_args[0].into_struct_value();
                    let len = self
                        .builder
                        .build_extract_value(arr, 1, "arr_len")
                        .map_err(|e| {
                            CodegenError::from(format!("Failed to extract array length: {}", e))
                        })?;
                    Ok(Some(len))
                }
                Ty::Reference { inner, .. }
                    if matches!(self.type_view().ty(*inner), Ty::Slice(_) | Ty::Str) =>
                {
                    let arr = match compiled_args[0] {
                        BasicValueEnum::PointerValue(ptr) => self
                            .builder
                            .build_load(self.slice_layout_type(), ptr, "slice_ref_load")
                            .map_err(|e| {
                                CodegenError::from(format!("Failed to load slice ref: {}", e))
                            })?
                            .into_struct_value(),
                        value => value.into_struct_value(),
                    };
                    let len = self
                        .builder
                        .build_extract_value(arr, 1, "arr_len")
                        .map_err(|e| {
                            CodegenError::from(format!("Failed to extract array length: {}", e))
                        })?;
                    Ok(Some(len))
                }
                Ty::Reference { inner, .. } => match self.type_view().ty(*inner) {
                    Ty::Array { len, .. } => Ok(Some(
                        self.context
                            .i64_type()
                            .const_int(
                                len.concrete()
                                    .ok_or_else(|| CodegenError::non_concrete_array_len(*len))?,
                                false,
                            )
                            .into(),
                    )),
                    other => Err(CodegenError::layout(format!(
                        "ArrayLen expected slice/array, got {:?}",
                        other
                    ))),
                },
                Ty::Array { len, .. } => Ok(Some(
                    self.context
                        .i64_type()
                        .const_int(
                            len.concrete()
                                .ok_or_else(|| CodegenError::non_concrete_array_len(*len))?,
                            false,
                        )
                        .into(),
                )),
                other => Err(CodegenError::layout(format!(
                    "ArrayLen expected slice/array, got {:?}",
                    other
                ))),
            },
            MirIntrinsicId::PtrOffset => {
                let ptr = compiled_args[0].into_pointer_value();
                let idx = compiled_args[1].into_int_value();
                let elem_id = match self.type_view().ty(normalized_args[0]) {
                    Ty::Pointer(inner) => *inner,
                    other => {
                        return Err(CodegenError::from(format!(
                            "PtrOffset expected pointer input, got {other:?}"
                        )))
                    }
                };
                let elem_ty = self.llvm_type_id(elem_id)?;
                let result = unsafe {
                    self.builder
                        .build_gep(elem_ty, ptr, &[idx], "ptr_offset")
                        .map_err(|e| CodegenError::from(format!("Failed to build gep: {}", e)))?
                };
                Ok(Some(result.into()))
            }
            MirIntrinsicId::ArrPtr => match self.type_view().ty(normalized_args[0]) {
                Ty::Reference { inner, .. }
                    if matches!(self.type_view().ty(*inner), Ty::Array { .. }) =>
                {
                    Ok(Some(compiled_args[0]))
                }
                Ty::Slice(_) => {
                    let arr = compiled_args[0].into_struct_value();
                    let ptr = self
                        .builder
                        .build_extract_value(arr, 0, "arr_raw_ptr")
                        .map_err(|e| CodegenError::from(format!("Failed ArrPtr: {}", e)))?;
                    Ok(Some(ptr))
                }
                Ty::Reference { inner, .. }
                    if matches!(self.type_view().ty(*inner), Ty::Slice(_) | Ty::Str) =>
                {
                    let arr = match compiled_args[0] {
                        BasicValueEnum::PointerValue(ptr) => self
                            .builder
                            .build_load(self.slice_layout_type(), ptr, "slice_ref_load")
                            .map_err(|e| {
                                CodegenError::from(format!("Failed to load slice ref: {}", e))
                            })?
                            .into_struct_value(),
                        value => value.into_struct_value(),
                    };
                    let ptr = self
                        .builder
                        .build_extract_value(arr, 0, "arr_raw_ptr")
                        .map_err(|e| CodegenError::from(format!("Failed ArrPtr: {}", e)))?;
                    Ok(Some(ptr))
                }
                Ty::Array { .. } => {
                    let array_ty = self.llvm_type_id(normalized_args[0])?;
                    let temp = self
                        .builder
                        .build_alloca(array_ty, "arr_ptr_tmp")
                        .map_err(|e| CodegenError::from(format!("Failed ArrPtr alloca: {}", e)))?;
                    self.builder
                        .build_store(temp, compiled_args[0])
                        .map_err(|e| CodegenError::from(format!("Failed ArrPtr store: {}", e)))?;
                    let zero = self.context.i64_type().const_int(0, false);
                    let ptr = unsafe {
                        self.builder
                            .build_gep(array_ty, temp, &[zero, zero], "arr_raw_ptr")
                            .map_err(|e| CodegenError::from(format!("Failed ArrPtr gep: {}", e)))?
                    };
                    Ok(Some(ptr.into()))
                }
                other => Err(CodegenError::layout(format!(
                    "ArrPtr expected slice/array, got {:?}",
                    other
                ))),
            },
            MirIntrinsicId::SizeOf => {
                let elem_ty = match self.type_view().ty(normalized_args[0]) {
                    Ty::Pointer(inner) => self.llvm_type_id(*inner)?,
                    _ => self.llvm_type_id(normalized_args[0])?,
                };
                let size_val = elem_ty
                    .size_of()
                    .unwrap_or_else(|| self.context.i64_type().const_int(8, false));
                let size_i64 = self
                    .builder
                    .build_int_cast(size_val, self.context.i64_type(), "sizeof_i64")
                    .map_err(|e| CodegenError::from(format!("SizeOf cast: {}", e)))?;
                Ok(Some(size_i64.into()))
            }
            MirIntrinsicId::Forget => Ok(None),
            other => Err(CodegenError::from(format!("Unknown intrinsic: {}", other))),
        }
    }
}
