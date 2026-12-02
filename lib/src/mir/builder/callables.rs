use crate::hir::{HirCallTarget, HirMethodCallTarget, HirVarTarget};
use crate::ids::DefId;
use crate::types::Type;

use crate::mir::{MirCallable, MirFieldIdentity, MirIntrinsicId, Projection};

use super::*;

impl<'a> MirBuilder<'a> {
    pub(super) fn callable_for_var_target(&self, target: &HirVarTarget) -> Option<MirCallable> {
        match target {
            HirVarTarget::Function(id) => Some(MirCallable::Resolved(
                self.callable_key_for_def_id(*id, crate::mir::MirCallableKey::Function(*id)),
            )),
            HirVarTarget::Extern(id) => Some(MirCallable::Resolved(
                self.callable_key_for_def_id(*id, crate::mir::MirCallableKey::Extern(*id)),
            )),
            HirVarTarget::Instance(id) => Some(MirCallable::Resolved(
                crate::mir::MirCallableKey::Instance(*id),
            )),
            HirVarTarget::Local(_) => None,
        }
    }

    pub(super) fn callable_for_expr(&self, expr: &HirExpr, ret_ty: &Type) -> Option<MirCallable> {
        match &expr.kind {
            HirExprKind::ResolvedVar(reference) => {
                self.callable_for_var_target_with_return(&reference.target, ret_ty)
            }
            _ => None,
        }
    }

    pub(super) fn callable_for_call_target(
        &self,
        target: &HirCallTarget,
        _ret_ty: &Type,
    ) -> Option<MirCallable> {
        match target {
            HirCallTarget::Function(id) => Some(MirCallable::Resolved(
                self.callable_key_for_def_id(*id, crate::mir::MirCallableKey::Function(*id)),
            )),
            HirCallTarget::Extern(id) => Some(MirCallable::Resolved(
                self.callable_key_for_def_id(*id, crate::mir::MirCallableKey::Extern(*id)),
            )),
            HirCallTarget::Instance(id) => Some(MirCallable::Resolved(
                crate::mir::MirCallableKey::Instance(*id),
            )),
            HirCallTarget::Local(_) => None,
            HirCallTarget::Intrinsic(name) => MirIntrinsicId::from_name(name)
                .map(|id| MirCallable::Resolved(crate::mir::MirCallableKey::Intrinsic(id))),
            HirCallTarget::StaticMethod(static_target) => {
                if self.polymorphic_mode {
                    static_target
                        .method
                        .method_id()
                        .map(|id| MirCallable::Resolved(crate::mir::MirCallableKey::Function(id)))
                } else {
                    panic!("unmaterialized static method target reached MIR lowering")
                }
            }
        }
    }

    fn callable_key_for_def_id(
        &self,
        id: DefId,
        fallback: crate::mir::MirCallableKey,
    ) -> crate::mir::MirCallableKey {
        if self.method_def_ids.contains(&id) {
            if self.polymorphic_mode {
                return fallback;
            }
            panic!("unmaterialized method DefId reached MIR lowering: {id:?}");
        }
        self.callable_instances_by_def_id
            .get(&id)
            .copied()
            .map(crate::mir::MirCallableKey::Instance)
            .unwrap_or(fallback)
    }

    fn callable_for_var_target_with_return(
        &self,
        target: &HirVarTarget,
        _ret_ty: &Type,
    ) -> Option<MirCallable> {
        match target {
            HirVarTarget::Function(id) => Some(MirCallable::Resolved(
                self.callable_key_for_def_id(*id, crate::mir::MirCallableKey::Function(*id)),
            )),
            _ => self.callable_for_var_target(target),
        }
    }

    pub(super) fn field_access_resolves_to_struct_field(
        &self,
        base_ty: &Type,
        field_name: &str,
        location: Option<&crate::hir::HirFieldLocation>,
    ) -> bool {
        let Type::Struct { id, .. } = base_ty else {
            return false;
        };
        let Some((_, fields)) = self.program.struct_by_id(*id) else {
            return false;
        };

        location
            .filter(|location| location.owner == fields.id)
            .is_some_and(|location| {
                fields.fields.iter().any(|field| {
                    field.id == location.field_id
                        && field.name == location.name
                        && field.name == *field_name
                })
            })
    }

    pub(super) fn unknown_field_message(&self, base_ty: &Type, field_name: &str) -> String {
        let type_name = match base_ty {
            Type::Struct { id, .. } => self
                .program
                .indexes
                .structs_by_id
                .get(id)
                .cloned()
                .unwrap_or_else(|| base_ty.to_string()),
            Type::Enum { id, .. } => self
                .program
                .indexes
                .enums_by_id
                .get(id)
                .cloned()
                .unwrap_or_else(|| base_ty.to_string()),
            _ => base_ty.to_string(),
        };

        format!("Unknown field '{}' on struct '{}'", field_name, type_name)
    }

    pub(super) fn method_receiver_mode_for_callable(
        &self,
        callable: &MirCallable,
    ) -> Option<crate::types::ReceiverMode> {
        match callable {
            MirCallable::Resolved(crate::mir::MirCallableKey::Instance(id)) => self
                .method_instance_receiver_modes
                .get(id)
                .copied()
                .flatten(),
            MirCallable::Resolved(crate::mir::MirCallableKey::Function(id))
                if self.polymorphic_mode =>
            {
                self.receiver_mode_by_def_id(*id)
            }
            _ => None,
        }
    }

    pub(super) fn receiver_mode_by_def_id(&self, id: DefId) -> Option<crate::types::ReceiverMode> {
        if let Some(function) = self.program.functions.get(&id) {
            return function.self_receiver;
        }
        for imp in self.program.impls.values() {
            if let Some(method) = imp.methods.values().find(|method| method.id == id) {
                return method.self_receiver;
            }
        }
        for trt in self.program.traits.values() {
            if let Some(method) = trt.methods.values().find(|method| method.id == id) {
                return method.self_receiver;
            }
            if let Some(sig) = trt.signatures.values().find(|sig| sig.id == id) {
                return sig.self_receiver;
            }
        }
        None
    }

    pub(super) fn method_call_signature_and_receiver(
        &self,
        target: &HirMethodCallTarget,
        explicit_receiver: Option<crate::types::ReceiverMode>,
    ) -> (Option<Vec<Type>>, Option<crate::types::ReceiverMode>) {
        let Some(method_id) = target.method_id() else {
            return (None, explicit_receiver);
        };
        let subst: HashMap<crate::types::GenericParamId, Type> = target
            .owner_substitution
            .iter()
            .chain(target.method_substitution.iter())
            .map(|binding| (binding.param, binding.ty.clone()))
            .collect();
        let raw_params_and_receiver = self
            .program
            .impls
            .values()
            .find_map(|imp| imp.methods.values().find(|m| m.id == method_id))
            .map(|method| {
                (
                    method
                        .params
                        .iter()
                        .map(|p| p.ty.clone())
                        .collect::<Vec<_>>(),
                    method.self_receiver,
                )
            })
            .or_else(|| {
                self.program.traits.values().find_map(|trt| {
                    trt.methods
                        .values()
                        .find(|m| m.id == method_id)
                        .map(|method| {
                            (
                                method
                                    .params
                                    .iter()
                                    .map(|p| p.ty.clone())
                                    .collect::<Vec<_>>(),
                                method.self_receiver,
                            )
                        })
                        .or_else(|| {
                            trt.signatures
                                .values()
                                .find(|sig| sig.id == method_id)
                                .map(|sig| (sig.params.clone(), sig.self_receiver))
                        })
                })
            })
            .or_else(|| {
                self.program.functions.get(&method_id).map(|function| {
                    (
                        function
                            .params
                            .iter()
                            .map(|p| p.ty.clone())
                            .collect::<Vec<_>>(),
                        function.self_receiver,
                    )
                })
            });
        match raw_params_and_receiver {
            Some((params, receiver)) => {
                let params = params
                    .into_iter()
                    .map(|ty| {
                        if subst.is_empty() {
                            ty
                        } else {
                            ty.substitute_generics(&subst)
                        }
                    })
                    .collect();
                (Some(params), explicit_receiver.or(receiver))
            }
            None => (None, explicit_receiver),
        }
    }

    pub(super) fn field_projection(
        &self,
        index: usize,
        owner: Option<crate::ids::DefId>,
        field_id: Option<crate::ids::FieldId>,
    ) -> Projection {
        Projection::Field {
            index,
            identity: owner
                .zip(field_id)
                .map(|(owner, field_id)| MirFieldIdentity::new(owner, field_id)),
        }
    }
}
