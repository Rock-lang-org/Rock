use crate::ids::TypeId;
use crate::mir::{MirBackendContract, MirCallableKey, MirPassMode};
use crate::type_context::Ty;

use super::{CodeGen, CodegenError};

impl<'ctx> CodeGen<'ctx> {
    pub(super) fn validate_mir_backend_contract(
        &mut self,
        mir: &crate::mir::MirProgram,
    ) -> Result<(), CodegenError> {
        let mut messages = crate::mir::validate_backend_contract_against_mir(
            &mir.backend_contract,
            mir.functions.values(),
        )
        .into_iter()
        .map(|error| format!("{:?}", error))
        .collect::<Vec<_>>();

        let observed = crate::mir::backend_contract::runtime_requirements_for_functions(
            mir.functions.values(),
        );
        let missing = observed
            .difference(&mir.backend_contract.runtime_requirements)
            .collect::<Vec<_>>();
        let stale = mir
            .backend_contract
            .runtime_requirements
            .difference(&observed)
            .collect::<Vec<_>>();
        if !missing.is_empty() || !stale.is_empty() {
            messages.push(format!(
                "runtime requirement mismatch: missing {missing:?}, stale {stale:?}"
            ));
        }

        self.validate_mir_backend_contract_type_ids(&mir.backend_contract, &mut messages);
        self.validate_mir_drop_glue_contract(mir, &mut messages)?;

        if messages.is_empty() {
            return Ok(());
        }

        Err(CodegenError::backend_contract(format!(
            "Invalid MIR backend contract: {}",
            messages.join(", ")
        )))
    }

    /// Validates only the codegen-side drop-glue contract when the caller has
    /// already verified the general MIR/runtime agreement (callable contract,
    /// runtime requirements, and TypeIds).
    pub(super) fn validate_mir_drop_glue_only(
        &mut self,
        mir: &crate::mir::MirProgram,
    ) -> Result<(), CodegenError> {
        let mut messages = Vec::new();
        self.validate_mir_drop_glue_contract(mir, &mut messages)?;

        if messages.is_empty() {
            return Ok(());
        }

        Err(CodegenError::backend_contract(format!(
            "Invalid MIR backend contract: {}",
            messages.join(", ")
        )))
    }

    fn validate_mir_backend_contract_type_ids(
        &self,
        contract: &MirBackendContract,
        messages: &mut Vec<String>,
    ) {
        for (key, callable) in &contract.callables {
            for (param_index, param) in callable.signature.params.iter().enumerate() {
                self.validate_mir_backend_contract_type_id(
                    param.semantic_ty,
                    &format!("parameter {param_index} semantic type"),
                    key,
                    messages,
                );
            }

            self.validate_mir_backend_contract_type_id(
                callable.signature.ret.semantic_ty,
                "return semantic type",
                key,
                messages,
            );
            self.validate_mir_backend_contract_type_id(
                callable.signature.ret.abi_ty,
                "return ABI type",
                key,
                messages,
            );
        }
    }

    fn validate_mir_drop_glue_contract(
        &mut self,
        mir: &crate::mir::MirProgram,
        messages: &mut Vec<String>,
    ) -> Result<(), CodegenError> {
        for (place_ty, key) in &mir.backend_contract.drop_glue {
            self.validate_mir_backend_contract_type_id(*place_ty, "dropped type", key, messages);
            let Some(callable) = mir.backend_contract.callable(key) else {
                messages.push(format!(
                    "Drop glue for type {:?} references missing callable key {:?}",
                    place_ty, key
                ));
                continue;
            };
            if callable.signature.params.len() != 1 {
                messages.push(format!(
                    "Drop glue for type {:?} callable {:?} has {} parameters; expected 1 receiver parameter",
                    place_ty,
                    key,
                    callable.signature.params.len(),
                ));
            }
            let Some(receiver) = callable.signature.params.first() else {
                continue;
            };
            self.validate_mir_backend_contract_type_id(
                receiver.semantic_ty,
                "receiver parameter type",
                key,
                messages,
            );
            if receiver.semantic_ty != *place_ty {
                messages.push(format!(
                    "Drop glue for type {:?} callable {:?} has receiver parameter type {:?}",
                    place_ty, key, receiver.semantic_ty
                ));
            }
            if receiver.pass_mode != MirPassMode::Direct {
                messages.push(format!(
                    "Drop glue for type {:?} callable {:?} has receiver pass mode {:?}; expected {:?}",
                    place_ty,
                    key,
                    receiver.pass_mode,
                    MirPassMode::Direct,
                ));
            }
            let ret_semantic_valid = self.validate_mir_backend_contract_type_id(
                callable.signature.ret.semantic_ty,
                "return semantic type",
                key,
                messages,
            );
            let ret_abi_valid = self.validate_mir_backend_contract_type_id(
                callable.signature.ret.abi_ty,
                "return ABI type",
                key,
                messages,
            );
            if ret_semantic_valid
                && ret_abi_valid
                && (!self.type_view().is_unit(callable.signature.ret.semantic_ty)
                    || !self.type_view().is_unit(callable.signature.ret.abi_ty))
            {
                messages.push(format!(
                    "Drop glue for type {:?} callable {:?} returns {:?}/{:?}; expected ()",
                    place_ty,
                    key,
                    callable.signature.ret.semantic_ty,
                    callable.signature.ret.abi_ty,
                ));
            }
        }

        for (_, function) in mir.functions() {
            for block in &function.basic_blocks {
                let Some(crate::mir::Terminator::Drop { place, .. }) = &block.terminator else {
                    continue;
                };
                if function
                    .local_decls
                    .get(place.local.0)
                    .is_some_and(|local| {
                        place.projection.is_empty()
                            && local.source == crate::mir::LocalSource::ReturnPlace
                    })
                {
                    continue;
                }

                let place_ty = self.mir_place_type_id_for_contract_validation(function, place)?;
                let Some(key) = mir.backend_contract.drop_glue.get(&place_ty) else {
                    // Closure values drop through the function stored in their
                    // environment header, not through type-keyed glue.
                    if self.type_view().is_function(place_ty) {
                        continue;
                    }
                    if !Self::mir_place_is_projected_return_place(function, place)
                        && self.mir_drop_without_glue_is_noop(place_ty)
                    {
                        continue;
                    }
                    messages.push(format!(
                        "Missing drop glue contract for MIR drop of type {:?} in MIR function '{}'",
                        place_ty, function.name
                    ));
                    continue;
                };
                if !mir.backend_contract.callables.contains_key(key) {
                    messages.push(format!(
                        "Drop glue for type {:?} references missing callable key {:?}",
                        place_ty, key
                    ));
                    continue;
                }
                let callable = mir
                    .backend_contract
                    .callable(key)
                    .expect("drop glue key existence checked above");
                let Some(receiver) = callable.signature.params.first() else {
                    messages.push(format!(
                        "Drop glue for type {:?} callable {:?} is missing receiver parameter",
                        place_ty, key
                    ));
                    continue;
                };
                if receiver.semantic_ty != place_ty {
                    messages.push(format!(
                        "Drop glue for type {:?} callable {:?} has receiver parameter type {:?}",
                        place_ty, key, receiver.semantic_ty
                    ));
                }
                if receiver.pass_mode != MirPassMode::Direct {
                    messages.push(format!(
                        "Drop glue for type {:?} callable {:?} has receiver pass mode {:?}; expected {:?}",
                        place_ty,
                        key,
                        receiver.pass_mode,
                        MirPassMode::Direct,
                    ));
                }
            }
        }

        Ok(())
    }

    fn validate_mir_backend_contract_type_id(
        &self,
        ty: TypeId,
        label: &str,
        key: &MirCallableKey,
        messages: &mut Vec<String>,
    ) -> bool {
        if self.type_context().contains_type_id(ty) {
            return true;
        }

        messages.push(format!(
            "MIR callable {:?} has unknown {} {:?}",
            key, label, ty,
        ));
        false
    }

    pub(super) fn mir_place_is_projected_return_place(
        function: &crate::mir::MirFunction,
        place: &crate::mir::Place,
    ) -> bool {
        !place.projection.is_empty()
            && function
                .local_decls
                .get(place.local.0)
                .is_some_and(|local| local.source == crate::mir::LocalSource::ReturnPlace)
    }

    fn mir_place_type_id_for_contract_validation(
        &mut self,
        function: &crate::mir::MirFunction,
        place: &crate::mir::Place,
    ) -> Result<TypeId, CodegenError> {
        let local = function.local_decls.get(place.local.0).ok_or_else(|| {
            CodegenError::from(format!(
                "MIR local {} is not available while validating backend contract",
                place.local.0
            ))
        })?;
        if place.projection.is_empty() {
            return Ok(local.ty);
        }

        let mut current_ty = self.normalize_projection_type_id(local.ty);
        let mut unwrapped_downcast_payload = false;
        for projection in &place.projection {
            current_ty = self.normalize_projection_type_id(current_ty);
            current_ty = match projection {
                crate::mir::Projection::Deref => match self.type_view().ty(current_ty) {
                    Ty::Pointer(inner) | Ty::Reference { inner, .. } => {
                        self.normalize_projection_type_id(*inner)
                    }
                    _ => {
                        return Err(CodegenError::from(format!(
                            "MIR deref projection expected pointer or reference, got {}",
                            self.display_type_id_for_diagnostic(current_ty)
                        )))
                    }
                },
                crate::mir::Projection::Field { index, .. } => {
                    if unwrapped_downcast_payload {
                        unwrapped_downcast_payload = false;
                        if *index == 0 {
                            continue;
                        }
                    }
                    let field_ty = self
                        .mir_field_projection_type_id(current_ty, *index)
                        .map_err(|error| {
                            CodegenError::from(format!(
                                "{} in MIR function '{}' local {} projection {:?}",
                                error, function.name, place.local.0, place.projection
                            ))
                        })?;
                    self.normalize_projection_type_id(field_ty)
                }
                crate::mir::Projection::Index(_) => {
                    unwrapped_downcast_payload = false;
                    match self.type_view().ty(current_ty) {
                        Ty::Array { inner, .. } | Ty::Slice(inner) | Ty::Pointer(inner) => {
                            self.normalize_projection_type_id(*inner)
                        }
                        _ => {
                            return Err(CodegenError::from(format!(
                                "MIR index projection expected array, slice, or pointer, got {}",
                                self.display_type_id_for_diagnostic(current_ty)
                            )))
                        }
                    }
                }
                crate::mir::Projection::Downcast(variant_id) => {
                    let Ty::Enum { id, args } = self.type_view().ty(current_ty).clone() else {
                        return Err(CodegenError::from(format!(
                            "MIR downcast projection expected enum, got {}",
                            self.display_type_id_for_diagnostic(current_ty)
                        )));
                    };
                    let payload_ty = self
                        .enum_variant_payload_type_id_by_id(id, &args, variant_id.0 as usize)?
                        .ok_or_else(|| {
                            CodegenError::from(format!(
                                "Unknown MIR enum DefId {:?} variant {}",
                                id, variant_id.0
                            ))
                        })?;
                    unwrapped_downcast_payload =
                        self.enum_variant_payload_is_unwrapped(id, variant_id.0 as usize)?;
                    self.normalize_projection_type_id(payload_ty)
                }
            };
        }

        Ok(self.normalize_projection_type_id(current_ty))
    }
}
