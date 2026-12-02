use inkwell::values::BasicValueEnum;
use inkwell::AddressSpace;

use crate::codegen::{CodeGen, CodegenError};
use crate::ids::TypeId;
use crate::mir::{MirClosure, MirFunctionId};
use crate::type_context::{Ty, TypeView};

use super::super::MirFunctionContext;

impl<'ctx> CodeGen<'ctx> {
    pub(super) fn compile_mir_closure_value(
        &mut self,
        context: &MirFunctionContext<'ctx>,
        closure: &MirClosure,
        expected_ty: TypeId,
    ) -> Result<BasicValueEnum<'ctx>, CodegenError> {
        let closure_function_id = MirFunctionId::Closure(Box::new(closure.id.clone()));
        self.validate_mir_closure_value(context, closure, &closure_function_id, expected_ty)?;
        let symbol = self
            .callables
            .function_symbol(&closure_function_id)
            .cloned()
            .ok_or_else(|| {
                CodegenError::backend_contract(
                    "MIR closure function was not declared before codegen",
                )
            })?;
        let closure_fn = self.functions.get(&symbol).copied().ok_or_else(|| {
            CodegenError::layout(format!(
                "LLVM function '{}' not found for MIR closure",
                symbol
            ))
        })?;

        let mut capture_values = Vec::with_capacity(closure.captures.len());
        for capture in &closure.captures {
            let place = capture.place();
            let (capture_ptr, capture_ty) = self.compile_mir_place_local_id(context, &place)?;
            match capture.kind {
                crate::mir::MirClosureCaptureKind::ByValue => {
                    let value = self
                        .builder
                        .build_load(
                            self.llvm_type_id(capture_ty)?,
                            capture_ptr,
                            &format!("mir_closure_capture_load_{}", capture_values.len()),
                        )
                        .map_err(|e| {
                            CodegenError::from(format!("Failed to load MIR closure capture: {}", e))
                        })?;
                    capture_values.push((value, capture_ty));
                }
                crate::mir::MirClosureCaptureKind::ByRef
                | crate::mir::MirClosureCaptureKind::ByMutRef => {
                    let ref_ty = self.type_context.intern_ty(Ty::Reference {
                        mutable: capture.kind == crate::mir::MirClosureCaptureKind::ByMutRef,
                        inner: capture_ty,
                    });
                    capture_values.push((capture_ptr.into(), ref_ty));
                }
            }
        }

        let env_ptr = if capture_values.is_empty() {
            self.context.ptr_type(AddressSpace::default()).const_null()
        } else {
            // Field 0 is the environment drop function (null when the
            // closure owns nothing needing cleanup); captures follow.
            let ptr_ty = self.context.ptr_type(AddressSpace::default());
            let mut env_fields = vec![ptr_ty.into()];
            env_fields.extend(
                capture_values
                    .iter()
                    .map(|(_, ty)| self.llvm_type_id(*ty))
                    .collect::<Result<Vec<_>, _>>()?,
            );
            let env_ty = self.context.struct_type(&env_fields, false);
            let env_size = env_ty
                .size_of()
                .ok_or_else(|| CodegenError::from("Cannot compute MIR closure environment size"))?;
            let malloc_fn = self
                .functions
                .get("malloc")
                .copied()
                .ok_or_else(|| CodegenError::from("malloc not declared"))?;
            let raw_env_ptr = self
                .builder
                .build_call(malloc_fn, &[env_size.into()], "mir_closure_env_alloc")
                .map_err(|e| {
                    CodegenError::from(format!("Failed to call malloc for MIR closure env: {}", e))
                })?
                .try_as_basic_value()
                .left()
                .ok_or_else(|| CodegenError::from("malloc returned void"))?
                .into_pointer_value();
            let env_ptr = self
                .builder
                .build_pointer_cast(
                    raw_env_ptr,
                    self.context.ptr_type(AddressSpace::default()),
                    "mir_closure_env_ptr",
                )
                .map_err(|e| {
                    CodegenError::from(format!("Failed to cast MIR closure env ptr: {}", e))
                })?;

            let drop_function_id = MirFunctionId::Closure(Box::new(closure.id.env_drop_id()));
            let drop_ptr = match self
                .callables
                .function_symbol(&drop_function_id)
                .and_then(|symbol| self.functions.get(symbol))
            {
                Some(function) => function.as_global_value().as_pointer_value(),
                None => ptr_ty.const_null(),
            };
            let header_ptr = self
                .builder
                .build_struct_gep(env_ty, env_ptr, 0, "mir_closure_env_drop_slot")
                .map_err(|e| {
                    CodegenError::from(format!("Failed to access MIR closure env header: {}", e))
                })?;
            self.builder
                .build_store(header_ptr, drop_ptr)
                .map_err(|e| {
                    CodegenError::from(format!("Failed to store MIR closure env header: {}", e))
                })?;

            for (index, (value, ty)) in capture_values.iter().enumerate() {
                let field_ptr = self
                    .builder
                    .build_struct_gep(
                        env_ty,
                        env_ptr,
                        index as u32 + 1,
                        &format!("mir_closure_capture_store_{}", index),
                    )
                    .map_err(|e| {
                        CodegenError::from(format!("Failed to access MIR closure env: {}", e))
                    })?;
                let coerced = self.coerce_value(*value, self.llvm_type_id(*ty)?)?;
                self.builder.build_store(field_ptr, coerced).map_err(|e| {
                    CodegenError::from(format!("Failed to store MIR closure env: {}", e))
                })?;
            }

            raw_env_ptr
        };

        let code_slot = self
            .builder
            .build_alloca(
                self.context.ptr_type(AddressSpace::default()),
                "mir_closure_code_slot",
            )
            .map_err(|e| {
                CodegenError::from(format!("Failed to allocate MIR closure code slot: {}", e))
            })?;
        self.builder
            .build_store(code_slot, closure_fn.as_global_value().as_pointer_value())
            .map_err(|e| {
                CodegenError::from(format!("Failed to store MIR closure code ptr: {}", e))
            })?;
        let code_ptr = self
            .builder
            .build_load(
                self.context.ptr_type(AddressSpace::default()),
                code_slot,
                "callable_code",
            )
            .map_err(|e| CodegenError::from(format!("Failed to load MIR closure code ptr: {}", e)))?
            .into_pointer_value();

        self.build_callable_value(code_ptr, env_ptr)
    }

    fn validate_mir_closure_value(
        &mut self,
        context: &MirFunctionContext<'ctx>,
        closure: &MirClosure,
        closure_function_id: &MirFunctionId,
        expected_ty: TypeId,
    ) -> Result<(), CodegenError> {
        let Ty::Function {
            params: expected_params,
            ret: expected_ret,
            ..
        } = self.type_view().ty(expected_ty).clone()
        else {
            return Err(CodegenError::layout(format!(
                "MIR closure destination must be a function type, got {}",
                self.display_type_id_for_diagnostic(expected_ty)
            )));
        };
        let metadata = self
            .mir_closure_metadata
            .get(closure_function_id)
            .cloned()
            .ok_or_else(|| {
                CodegenError::backend_contract(
                    "MIR closure metadata was not recorded before codegen",
                )
            })?;

        let view = self.type_view();
        let same_params =
            metadata.params.len() == expected_params.len()
                && metadata.params.iter().zip(expected_params.iter()).all(
                    |(metadata, expected)| same_callable_layout_id(view, *metadata, *expected),
                );
        if !same_params || !same_callable_layout_id(view, metadata.ret, expected_ret) {
            let expected_ret_display = self.display_type_id_for_diagnostic(expected_ret);
            let metadata_ret_display = self.display_type_id_for_diagnostic(metadata.ret);
            return Err(CodegenError::layout(format!(
                "MIR closure signature mismatch for '{}': expected ({}) -> {}, target ({}) -> {}",
                closure.display_name,
                expected_params
                    .iter()
                    .map(|ty| self.display_type_id_for_diagnostic(*ty))
                    .collect::<Vec<_>>()
                    .join(", "),
                expected_ret_display,
                metadata
                    .params
                    .iter()
                    .map(|ty| self.display_type_id_for_diagnostic(*ty))
                    .collect::<Vec<_>>()
                    .join(", "),
                metadata_ret_display
            )));
        }

        if closure.captures.len() != metadata.captures.len() {
            return Err(CodegenError::layout(format!(
                "MIR closure capture layout mismatch for '{}': value has {} captures, target has {}",
                closure.display_name,
                closure.captures.len(),
                metadata.captures.len()
            )));
        }

        for (index, (capture, target_ty)) in closure
            .captures
            .iter()
            .zip(metadata.captures.iter())
            .enumerate()
        {
            let place = capture.place();
            let (_, value_ty) = self.compile_mir_place_local_id(context, &place)?;
            let value_ty = match capture.kind {
                crate::mir::MirClosureCaptureKind::ByValue => value_ty,
                crate::mir::MirClosureCaptureKind::ByRef
                | crate::mir::MirClosureCaptureKind::ByMutRef => {
                    self.type_context.intern_ty(Ty::Reference {
                        mutable: capture.kind == crate::mir::MirClosureCaptureKind::ByMutRef,
                        inner: value_ty,
                    })
                }
            };
            // Capture-list provenance is a compile-time ownership fact, not
            // part of the runtime layout (including behind references).
            if !same_callable_layout_id(self.type_view(), value_ty, *target_ty) {
                return Err(CodegenError::layout(format!(
                    "MIR closure capture layout mismatch for '{}': capture {} has type {}, target expects {}",
                    closure.display_name,
                    index,
                    self.display_type_id_for_diagnostic(value_ty),
                    self.display_type_id_for_diagnostic(*target_ty)
                )));
            }
        }

        Ok(())
    }
}

/// Whether two interned types have the same runtime layout. A function value
/// is a code and environment pointer pair whatever it captures, so capture
/// metadata is ignored: a curried stage returning a closure is typed with that
/// closure's captures, while the signature it implements names none.
fn same_callable_layout_id(view: TypeView<'_>, left: TypeId, right: TypeId) -> bool {
    if left == right {
        return true;
    }

    match (view.ty(left), view.ty(right)) {
        (Ty::Slice(l), Ty::Slice(r)) | (Ty::Pointer(l), Ty::Pointer(r)) => {
            same_callable_layout_id(view, *l, *r)
        }
        (
            Ty::Array {
                inner: l_inner,
                len: l_len,
            },
            Ty::Array {
                inner: r_inner,
                len: r_len,
            },
        ) => l_len == r_len && same_callable_layout_id(view, *l_inner, *r_inner),
        (Ty::Tuple(l_elems), Ty::Tuple(r_elems)) => {
            l_elems.len() == r_elems.len()
                && l_elems
                    .iter()
                    .zip(r_elems.iter())
                    .all(|(l, r)| same_callable_layout_id(view, *l, *r))
        }
        (
            Ty::Function {
                params: l_params,
                ret: l_ret,
                safety: l_safety,
                ..
            },
            Ty::Function {
                params: r_params,
                ret: r_ret,
                safety: r_safety,
                ..
            },
        ) => {
            l_safety == r_safety
                && l_params.len() == r_params.len()
                && l_params
                    .iter()
                    .zip(r_params.iter())
                    .all(|(l, r)| same_callable_layout_id(view, *l, *r))
                && same_callable_layout_id(view, *l_ret, *r_ret)
        }
        (
            Ty::Struct {
                id: l_id,
                args: l_args,
            },
            Ty::Struct {
                id: r_id,
                args: r_args,
            },
        )
        | (
            Ty::Enum {
                id: l_id,
                args: l_args,
            },
            Ty::Enum {
                id: r_id,
                args: r_args,
            },
        ) => {
            l_id == r_id
                && l_args.len() == r_args.len()
                && l_args
                    .iter()
                    .zip(r_args.iter())
                    .all(|(l, r)| same_callable_layout_id(view, *l, *r))
        }
        (
            Ty::Reference {
                mutable: l_mut,
                inner: l_inner,
            },
            Ty::Reference {
                mutable: r_mut,
                inner: r_inner,
            },
        ) => l_mut == r_mut && same_callable_layout_id(view, *l_inner, *r_inner),
        (
            Ty::Projection {
                ty: l_ty,
                trait_id: l_trait,
                assoc_type: l_assoc,
                trait_args: l_args,
            },
            Ty::Projection {
                ty: r_ty,
                trait_id: r_trait,
                assoc_type: r_assoc,
                trait_args: r_args,
            },
        ) => {
            l_trait == r_trait
                && l_assoc == r_assoc
                && same_callable_layout_id(view, *l_ty, *r_ty)
                && l_args.len() == r_args.len()
                && l_args
                    .iter()
                    .zip(r_args.iter())
                    .all(|(l, r)| same_callable_layout_id(view, *l, *r))
        }
        (
            Ty::Apply {
                constructor: l_ctor,
                args: l_args,
            },
            Ty::Apply {
                constructor: r_ctor,
                args: r_args,
            },
        ) => {
            same_callable_layout_id(view, *l_ctor, *r_ctor)
                && l_args.len() == r_args.len()
                && l_args
                    .iter()
                    .zip(r_args.iter())
                    .all(|(l, r)| same_callable_layout_id(view, *l, *r))
        }
        (
            Ty::Lambda {
                params: l_params,
                body: l_body,
            },
            Ty::Lambda {
                params: r_params,
                body: r_body,
            },
        ) => l_params == r_params && same_callable_layout_id(view, *l_body, *r_body),
        (l_ty, r_ty) => l_ty == r_ty,
    }
}
