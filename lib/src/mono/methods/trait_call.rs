use crate::ids::{CrateId, DefId, LocalDefId};
use crate::mono::hir_types::{HirCallTarget, HirExpr, HirExprKind, HirFunction, HirImpl};
use crate::types::Type;
use std::collections::HashMap;

use crate::mono::Monomorphizer;

impl Monomorphizer {
    /// Monomorphize a trait method call by finding the impl and specializing it
    pub(in crate::mono) fn monomorphize_trait_method_call(
        &mut self,
        method_name: &str,
        args: &[HirExpr],
        expr: &mut HirExpr,
    ) -> Result<(), crate::mono::MonoError> {
        let span = expr.span.clone();
        let error = |kind| crate::mono::MonoError {
            kind,
            span: span.clone(),
        };
        let selected_target = match &expr.kind {
            HirExprKind::MethodCall(_, _, _, _, target) => target.clone(),
            _ => {
                return Err(error(crate::mono::MonoErrorKind::InvalidBindings {
                    target: crate::hir::HirSelectedMethodTarget::TraitMethod {
                        trait_id: DefId::new(CrateId(0), LocalDefId(u32::MAX)),
                        member_id: DefId::new(CrateId(0), LocalDefId(u32::MAX - 1)),
                        trait_args: Vec::new(),
                        dispatch: crate::hir::HirTraitDispatchKind::TraitBound,
                    },
                }))
            }
        };
        let trait_id = selected_target.trait_id().ok_or_else(|| {
            error(crate::mono::MonoErrorKind::InvalidBindings {
                target: selected_target.target.clone(),
            })
        })?;
        let member_id = selected_target.method_id().ok_or_else(|| {
            error(crate::mono::MonoErrorKind::InvalidBindings {
                target: selected_target.target.clone(),
            })
        })?;
        let mut matching = Vec::new();
        let trait_impls = if let Some(impl_id) = selected_target.impl_id() {
            self.impl_by_id(impl_id).cloned().into_iter().collect()
        } else {
            self.env
                .trait_impls
                .get(&trait_id)
                .cloned()
                .unwrap_or_default()
        };
        for imp in trait_impls {
            if !Self::impl_matches_method_target(&imp, Some(&selected_target)) {
                continue;
            }
            let selected_impl = selected_target
                .impl_id()
                .is_some_and(|impl_id| impl_id == imp.id);
            let method = self.method_for_selected_target(&imp, &selected_target);
            // An impl chosen at selection carries its own substitution.
            let exact_self = method
                .filter(|_| !selected_impl)
                .and_then(|method| Self::exact_impl_self(&imp, method, args));
            let receiver_ty = exact_self.clone().unwrap_or_else(|| args[0].ty.clone());
            if exact_self.is_none() && !self.impl_receiver_pattern_matches(&imp, &receiver_ty) {
                continue;
            }
            if !self.impl_trait_args_match_selected_target(
                &imp,
                &receiver_ty,
                Some(&selected_target),
            ) {
                continue;
            }

            if let Some(method) = method {
                let type_args =
                    if !method.generic_params.is_empty() || !imp.type_generics.is_empty() {
                        let receiver_type_args = if selected_impl {
                            self.extract_type_args_from_selected_target(&imp, &selected_target)
                                .unwrap_or_default()
                        } else {
                            self.extract_type_args_from_receiver_pattern(
                                &imp,
                                &receiver_ty,
                                selected_target.trait_args(),
                            )
                            .unwrap_or_default()
                        };

                        if receiver_type_args.len() != imp.type_generics.len() {
                            continue;
                        }

                        let Some(type_args) = self.combine_impl_and_method_type_args(
                            method,
                            args,
                            &receiver_type_args,
                            &imp.type_generics,
                            imp.id,
                            &selected_target,
                        ) else {
                            continue;
                        };
                        type_args
                    } else {
                        Vec::new()
                    };
                matching.push((
                    method.clone(),
                    type_args,
                    imp.type_generics.clone(),
                    imp.type_name.clone(),
                    imp.clone(),
                    exact_self.is_some(),
                ));
            }
        }

        matching.sort_by_key(|candidate| candidate.4.id);
        matching.dedup_by_key(|candidate| candidate.4.id);
        // Receiver patterns also match through one added or removed
        // reference, so a `&I64` receiver fits both `impl … for I64` and
        // `impl … for &T`. As in Rust's by-value probe, the impl written for
        // exactly the type behind an `@` receiver wins.
        if matching.iter().any(|candidate| candidate.5) {
            matching.retain(|candidate| candidate.5);
        }
        // Coherence lets `impl … for &Str` sit beside
        // `impl … for &T where T: Show` because `Str` is not `Show`; the
        // patterns alone match both, so drop impls whose bounds fail.
        if matching.len() > 1 {
            let receiver = &args[0].ty;
            let holding = matching
                .iter()
                .map(|candidate| self.impl_bounds_hold_for(&candidate.4, receiver))
                .collect::<Vec<_>>();
            if holding.iter().any(|holds| *holds) {
                let mut holding = holding.into_iter();
                matching.retain(|_| holding.next().unwrap_or(true));
            }
        }
        let mut matching = matching
            .into_iter()
            .map(|(method, type_args, type_generics, type_name, imp, _)| {
                (method, type_args, type_generics, type_name, imp)
            })
            .collect::<Vec<_>>();
        if matching.len() > 1 {
            return Err(error(crate::mono::MonoErrorKind::AmbiguousImpls {
                trait_id,
                member_id,
                impls: matching.iter().map(|candidate| candidate.4.id).collect(),
            }));
        }
        let found = matching.pop();

        if let Some((method, type_args, type_generics, impl_type_name, imp)) = found {
            let origin = self.method_instance_origin(&imp, &method);
            let substitution = type_args.clone();
            let needs_specialization =
                !method.generic_params.is_empty() || !type_generics.is_empty();
            let instance_key = crate::mono::InstanceKey::new(origin.clone(), substitution.clone());
            let backend_symbol = String::new();
            if let Some(instance_id) = self.state.instances.get(&instance_key) {
                if self.rewrite_to_existing_instance_call(expr, args, instance_id) {
                    return Ok(());
                }
            }
            if !needs_specialization {
                let instance_id = self.state.instances.get(&instance_key).unwrap_or_else(|| {
                    self.register_impl_method_instance(&imp, &method.name, &method)
                });
                if !self.rewrite_to_existing_instance_call(expr, args, instance_id) {
                    return Err(error(crate::mono::MonoErrorKind::MissingInstance {
                        origin,
                    }));
                }
                return Ok(());
            }

            let instance_id =
                self.state
                    .instances
                    .intern(instance_key, |id| crate::mono::InstanceRecord {
                        id,
                        origin: origin.clone(),
                        substitution: substitution.clone(),
                        symbols: crate::mono::InstanceSymbols::new(
                            format!("{}::{}", impl_type_name, method_name),
                            backend_symbol.clone(),
                        ),
                        declared: None,
                        provided_by_object: false,
                        is_specialization: true,
                    });

            let receiver_suffix = Self::receiver_mono_suffix(&args[0].ty);
            let specialized_name = format!(
                "{}_{}_{}_mono_{}",
                impl_type_name, receiver_suffix, method_name, self.state.counter
            );
            self.state.counter += 1;

            let specialized_func = self.specialize_impl_method(
                &method,
                &type_args,
                &type_generics,
                &specialized_name,
                imp.id,
                imp.trait_id,
            );

            self.state
                .instances
                .insert_pre_mir_body(instance_id, specialized_func.clone());

            let mut call_args = vec![args[0].clone()];
            for arg in &args[1..] {
                call_args.push(arg.clone());
            }

            let param_types = specialized_func
                .params
                .iter()
                .map(|param| param.ty.clone())
                .collect();
            let specialized_ret_ty = specialized_func.ret_type.clone();

            let callee = self.instance_callable_expr(
                format!("{}::{}", impl_type_name, method_name),
                instance_id,
                Type::function_with_safety(
                    param_types,
                    specialized_ret_ty.clone(),
                    crate::types::FunctionSafety::from_is_unsafe(specialized_func.is_unsafe),
                ),
                expr.span.clone(),
            );
            expr.kind = HirExprKind::Call(
                Box::new(callee),
                call_args,
                Some(HirCallTarget::Instance(instance_id)),
            );
            expr.ty = specialized_ret_ty;
            Ok(())
        } else {
            Err(error(crate::mono::MonoErrorKind::NoMatchingImpl {
                trait_id,
                member_id,
            }))
        }
    }

    /// Whether `imp`'s where-clauses hold once its receiver pattern is
    /// matched against `receiver`, as far as a concrete impl can show.
    fn impl_bounds_hold_for(&self, imp: &HirImpl, receiver: &Type) -> bool {
        crate::selection::impl_receiver_pattern_substitution(
            imp,
            receiver,
            self.env.trait_impls.values().flatten(),
        )
        .is_some_and(|subst| self.impl_bounds_hold(imp, &subst, 4))
    }

    fn impl_bounds_hold(
        &self,
        imp: &HirImpl,
        subst: &HashMap<crate::types::GenericParamId, Type>,
        depth: usize,
    ) -> bool {
        imp.bounds.iter().all(|(param, bounds)| {
            let Some(ty) = subst.get(param) else {
                return true;
            };
            bounds
                .iter()
                .all(|bound| self.type_has_impl(ty, bound.trait_id, depth))
        })
    }

    /// Whether some impl of `trait_id` is written for exactly `ty` with
    /// bounds that hold. A trait with no impls at all (a marker the
    /// compiler provides) counts as held, and so does running out of depth.
    fn type_has_impl(&self, ty: &Type, trait_id: DefId, depth: usize) -> bool {
        let Some(impls) = self.env.trait_impls.get(&trait_id) else {
            return true;
        };
        if depth == 0 || impls.is_empty() {
            return true;
        }
        impls.iter().any(|imp| {
            let mut subst = HashMap::new();
            let matches = match &imp.receiver_pattern {
                crate::hir::HirImplReceiverPattern::Exact(pattern) => {
                    crate::selection::type_pattern_matches(pattern, ty, &mut subst)
                }
                pattern => match crate::selection::receiver_pattern_substitution(pattern, ty) {
                    Some(found) => {
                        subst = found;
                        true
                    }
                    None => false,
                },
            };
            matches && self.impl_bounds_hold(imp, &subst, depth - 1)
        })
    }

    /// The `Self` type a call passes when `imp`'s written type matches it
    /// exactly: the receiver behind its reference for `@`/`mut @` methods,
    /// the receiver itself for `~@` ones.
    fn exact_impl_self(imp: &HirImpl, method: &HirFunction, args: &[HirExpr]) -> Option<Type> {
        let crate::hir::HirImplReceiverPattern::Exact(pattern) = &imp.receiver_pattern else {
            return None;
        };
        let receiver = &args.first()?.ty;
        let self_ty = match (method.self_receiver, receiver) {
            (
                Some(crate::types::ReceiverMode::Shared | crate::types::ReceiverMode::Mut),
                Type::Reference { inner, .. },
            ) => inner.as_ref(),
            (Some(crate::types::ReceiverMode::Move), _) => receiver,
            _ => return None,
        };
        crate::selection::type_pattern_matches(pattern, self_ty, &mut HashMap::new())
            .then(|| self_ty.clone())
    }
}
