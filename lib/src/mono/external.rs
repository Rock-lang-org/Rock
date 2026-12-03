use super::hir_types::hir_function_is_codegen_concrete;
#[cfg(test)]
use super::hir_types::impl_requires_downstream_specialization;
use crate::crate_system::CrateContext;
#[cfg(test)]
use crate::crate_system::ExternCrateRef;

use super::Monomorphizer;

impl Monomorphizer {
    fn instantiate_dependency_trait_default(
        &mut self,
        trait_id: crate::ids::DefId,
        trait_generic_count: usize,
        trait_args: &[crate::types::Type],
        local_method: &super::hir_types::HirFunction,
        provider: &super::hir_types::HirFunction,
    ) -> super::hir_types::HirFunction {
        let generic_ids = (0..=trait_generic_count)
            .map(|index| crate::types::GenericParamId {
                owner: trait_id,
                index: index as u32,
            })
            .collect::<Vec<_>>();
        let mut substitution = generic_ids
            .iter()
            .take(trait_generic_count)
            .zip(trait_args)
            .map(|(id, ty)| (*id, self.intern_type(ty)))
            .collect::<std::collections::HashMap<_, _>>();

        for (provider_param, local_param) in provider.params.iter().zip(&local_method.params) {
            self.extract_generics_from_type(
                &provider_param.ty,
                &local_param.ty,
                &generic_ids,
                &mut substitution,
            );
        }
        self.extract_generics_from_type(
            &provider.ret_type,
            &local_method.ret_type,
            &generic_ids,
            &mut substitution,
        );

        let mut instantiated = provider.clone();
        instantiated.id = local_method.id;
        instantiated.name = local_method.name.clone();
        instantiated.generic_params = local_method.generic_params.clone();
        instantiated.generic_bounds = local_method.generic_bounds.clone();
        for (provider_param, local_param) in
            instantiated.params.iter_mut().zip(&local_method.params)
        {
            provider_param.ty = local_param.ty.clone();
        }
        instantiated.ret_type = local_method.ret_type.clone();
        instantiated.is_curried = local_method.is_curried;
        instantiated.is_method = local_method.is_method;
        instantiated.self_receiver = local_method.self_receiver;
        instantiated.is_unsafe = local_method.is_unsafe;
        instantiated.body = self.substitute_block(&provider.body, &substitution);
        instantiated
    }

    /// Process a program with external crate support
    pub(super) fn process_with_crates(
        &mut self,
        mut program: super::hir_types::HirProgram,
        crate_ctx: &CrateContext,
    ) -> super::hir_types::HirProgram {
        self.process_with_crates_impl(&mut program, crate_ctx);
        let mut canonical_names_by_id = Self::canonical_names_from_indexes(&program);
        canonical_names_by_id.extend(
            self.env
                .resolver
                .item_names_by_id
                .iter()
                .map(|(id, name)| (*id, name.clone())),
        );
        program.rebuild_indexes_with_canonical_names(&canonical_names_by_id);
        self.finish_instance_symbols();
        program
    }

    fn resolve_trait_with_defaults(
        &self,
        trait_id: crate::ids::DefId,
    ) -> Option<&crate::hir::AcceptedHirTrait> {
        self.env
            .local_traits_with_defaults
            .get(&trait_id)
            .or_else(|| {
                self.env
                    .dependency_crates
                    .iter()
                    .find_map(|dep| dep.bodies().providers().trait_with_defaults(trait_id))
            })
    }

    pub(super) fn resolve_impl_method_body(
        &mut self,
        imp: &super::hir_types::HirImpl,
        method_name: &str,
        method: &super::hir_types::HirFunction,
    ) -> super::hir_types::HirFunction {
        for dep in &self.env.dependency_crates {
            if let Some(generic_imp) = dep.bodies().providers().generic_impl(imp.id) {
                if let Some(body_method) = generic_imp
                    .methods
                    .values()
                    .find(|candidate| candidate.id == method.id)
                    .or_else(|| generic_imp.methods.get(method_name))
                {
                    if !body_method.body.stmts.is_empty() {
                        return body_method.clone();
                    }
                }
            }
        }
        if let Some(trait_id) = imp.trait_id {
            if let Some(trait_def) = self.resolve_trait_with_defaults(trait_id).cloned() {
                if let Some(default) = trait_def.methods.get(method_name) {
                    if method.id != default.id {
                        return self.instantiate_dependency_trait_default(
                            trait_id,
                            trait_def.generic_params.len(),
                            &imp.trait_arg_types,
                            method,
                            default,
                        );
                    }
                }
            }
        }
        method.clone()
    }

    pub(super) fn resolve_impl_method_body_by_ids(
        &mut self,
        impl_id: crate::ids::DefId,
        trait_id: Option<crate::ids::DefId>,
        method: &super::hir_types::HirFunction,
    ) -> Option<super::hir_types::HirFunction> {
        for dep in &self.env.dependency_crates {
            if let Some(generic_imp) = dep.bodies().providers().generic_impl(impl_id) {
                if let Some(body_method) = generic_imp
                    .methods
                    .values()
                    .find(|candidate| candidate.id == method.id)
                    .or_else(|| generic_imp.methods.get(&method.name))
                {
                    if !body_method.body.stmts.is_empty() {
                        return Some(body_method.clone());
                    }
                }
            }
        }
        let trait_id = trait_id?;
        let trait_def = self.resolve_trait_with_defaults(trait_id)?.clone();
        let imp = self.env.generic_impls.get(&impl_id).or_else(|| {
            self.env
                .trait_impls
                .get(&trait_id)
                .and_then(|impls| impls.iter().find(|imp| imp.id == impl_id))
        })?;
        let method_key = imp
            .methods
            .iter()
            .find(|(_, candidate)| candidate.id == method.id)
            .map(|(name, _)| name.as_str())
            .unwrap_or(method.name.as_str());
        let default = trait_def.methods.get(method_key)?;
        if method.id == default.id {
            return None;
        }
        let trait_args = imp.trait_arg_types.clone();
        Some(self.instantiate_dependency_trait_default(
            trait_id,
            trait_def.generic_params.len(),
            &trait_args,
            method,
            default,
        ))
    }

    pub(super) fn demand_dependency_object(
        &self,
        key: &crate::mono::InstanceKey,
    ) -> Option<super::demand::ObjectInstance> {
        if !key.substitution.is_empty() {
            return None;
        }
        match key.origin {
            crate::mono::InstanceOrigin::Function(id) => {
                for dep in &self.env.dependency_crates {
                    let Some(raw_func) = dep.metadata().interface().functions.get(&id) else {
                        continue;
                    };
                    if raw_func.reads_overflow_policy
                        || dep.bodies().providers().generic_function(id).is_some()
                    {
                        return None;
                    }
                    let Some((name, func)) = dep.metadata().interface().function_item(id) else {
                        continue;
                    };
                    let mut declared = accepted_function_declaration(&func);
                    let backend_symbol =
                        dep.crate_ref().imported_function_symbol(&name, &declared)?;
                    declared.name = name.clone();
                    return Some(super::demand::ObjectInstance {
                        symbols: crate::mono::InstanceSymbols::new(name, backend_symbol),
                        declaration: declared,
                    });
                }
                None
            }
            crate::mono::InstanceOrigin::ImplMethod {
                ref owner,
                method: method_id,
            } => {
                for dep in &self.env.dependency_crates {
                    if dep.link().backend_symbol(method_id).is_none() {
                        continue;
                    }
                    let raw_imp = match owner {
                        crate::mono::InstanceImplOwner::Named(impl_id) => {
                            dep.metadata().interface().impls.get(impl_id)
                        }
                        crate::mono::InstanceImplOwner::BuiltinSlice => {
                            dep.metadata().interface().impls.values().find(|imp| {
                                matches!(imp.owner, crate::hir::HirImplOwner::BuiltinSlice)
                                    && imp.methods.values().any(|m| m.id == method_id)
                            })
                        }
                    };
                    let Some(raw_imp) = raw_imp else {
                        continue;
                    };
                    let Some((method_name, raw_method)) = raw_imp
                        .methods
                        .iter()
                        .find(|(_, method)| method.id == method_id)
                    else {
                        continue;
                    };
                    if raw_method.reads_overflow_policy {
                        return None;
                    }
                    let Some(hir_imp) = dep.metadata().interface().impl_item(raw_imp.id) else {
                        continue;
                    };
                    let imp = accepted_impl_declaration(&hir_imp, &raw_imp.receiver_pattern);
                    let Some(declared_method) = imp.methods.get(method_name) else {
                        continue;
                    };
                    let Some(backend_symbol) = dep.crate_ref().imported_impl_method_symbol(
                        &imp,
                        method_name,
                        declared_method,
                    ) else {
                        continue;
                    };
                    let mut declared = declared_method.clone();
                    declared.name = format!("{}::{}", dep.name(), method_name);
                    return Some(super::demand::ObjectInstance {
                        symbols: crate::mono::InstanceSymbols::new(
                            declared.name.clone(),
                            backend_symbol,
                        ),
                        declaration: declared,
                    });
                }
                None
            }
            crate::mono::InstanceOrigin::TraitDefault { .. } => None,
        }
    }

    fn dependency_provides_function_object(
        crate_ctx: &CrateContext,
        func: &super::hir_types::HirFunction,
    ) -> bool {
        let name = &func.name;
        crate_ctx.extern_crates().any(|dep| {
            dep.metadata()
                .interface()
                .functions
                .get(&func.id)
                .is_some_and(|raw| {
                    !raw.reads_overflow_policy && dep.imported_function_symbol(name, func).is_some()
                })
        })
    }

    fn process_with_crates_impl(
        &mut self,
        program: &mut super::hir_types::HirProgram,
        crate_ctx: &CrateContext,
    ) {
        self.env.language_items = program.language_items.clone();
        self.env.dependency_crates = crate_ctx.extern_crate_arcs().collect();
        self.env.local_traits_with_defaults = program
            .traits
            .iter()
            .filter(|(_, trait_def)| {
                trait_def
                    .methods
                    .values()
                    .any(|method| !method.body.stmts.is_empty())
            })
            .map(|(id, trait_def)| (*id, trait_def.clone()))
            .collect();
        self.env.drop_trait_id = program
            .language_items
            .drop
            .as_ref()
            .map(|items| items.trait_id);
        self.env.drop_method_id = program
            .language_items
            .drop
            .as_ref()
            .map(|items| items.method_id);
        self.register_effective_trait_methods(program);
        self.register_nominal_field_types(program);
        let mut impls = program.impls.values().collect::<Vec<_>>();
        impls.sort_by_key(|imp| imp.id);
        self.collect_impls(impls.iter().copied());

        for (name, func) in Self::take_functions_in_id_order(program) {
            if crate_ctx.extern_crates().any(|dependency| {
                dependency
                    .body_providers()
                    .generic_function(func.id)
                    .is_some()
            }) {
                continue;
            }
            if Self::dependency_provides_function_object(crate_ctx, &func) {
                continue;
            }

            let is_entrypoint = name == "main" && func.generic_params.is_empty();
            if is_entrypoint
                || (func.generic_params.is_empty() && hir_function_is_codegen_concrete(&func))
            {
                self.register_concrete_function(name, func);
            } else {
                self.register_generic_function(name, func);
            }
        }

        self.seed_function_roots();
        self.seed_method_roots(program);
        self.materialize_registered_body_edges();
        self.finish_demanded_functions(program);
        self.validate_materialized_body_edges();
    }

    #[cfg(test)]
    fn record_imported_impl(
        &mut self,
        crate_name: &str,
        imp: &super::hir_types::HirImpl,
        dep: Option<ExternCrateRef<'_>>,
    ) {
        let Some(dep) = dep else {
            return;
        };

        for method_name in Self::method_names_in_id_order(&imp.methods) {
            let Some(method) = imp.methods.get(&method_name) else {
                continue;
            };
            if !dep.provides_impl_method_body(imp, method) {
                continue;
            }

            let Some(backend_symbol) = dep.imported_impl_method_symbol(imp, &method_name, method)
            else {
                continue;
            };
            let origin = self.method_instance_origin(imp, method);
            let instance_key = crate::mono::InstanceKey::new(origin.clone(), Vec::new());
            let mut declared = method.clone();
            declared.name = format!("{}::{}", crate_name, method_name);

            self.state.object_instances.insert(
                instance_key,
                super::demand::ObjectInstance {
                    symbols: crate::mono::InstanceSymbols::new(
                        declared.name.clone(),
                        backend_symbol.clone(),
                    ),
                    declaration: declared,
                },
            );
        }
    }

    /// Load external generic function payloads into the canonical ID-keyed store.
    #[cfg(test)]
    fn load_external_generic_functions(&mut self, crate_ctx: &CrateContext) {
        for dep in crate_ctx.extern_crates() {
            let metadata = dep.metadata();

            for imp in metadata.interface().impl_items() {
                let receiver_pattern = metadata
                    .interface()
                    .impls
                    .get(&imp.id)
                    .map(|imp| &imp.receiver_pattern)
                    .expect("validated artifact impl must have canonical receiver authority");
                let imp = accepted_impl_declaration(&imp, receiver_pattern);
                if imp.trait_name.is_some()
                    && (dep.provides_impl_body(&imp) || dep.provides_any_impl_method_body(&imp))
                {
                    let Some(trait_id) = imp.trait_id else {
                        continue;
                    };
                    self.env
                        .trait_impls
                        .entry(trait_id)
                        .or_insert_with(Vec::new)
                        .push(imp);
                }
            }

            for (id, func) in dep.body_providers().generic_functions() {
                let provider_name = dep
                    .metadata()
                    .interface()
                    .canonical_name(*id)
                    .unwrap_or(&func.name)
                    .to_string();
                if func.generic_params.is_empty() && hir_function_is_codegen_concrete(func) {
                    // Shipped only for its overflow policy: compile it here.
                    self.register_concrete_function(provider_name, func.clone());
                } else {
                    self.register_external_generic_function(provider_name, func.clone());
                }
            }

            for imp in dep.body_providers().generic_impls().values() {
                if imp.trait_name.is_some() {
                    let Some(trait_id) = imp.trait_id else {
                        continue;
                    };
                    self.env
                        .trait_impls
                        .entry(trait_id)
                        .or_insert_with(Vec::new)
                        .push(imp.clone());
                } else if impl_requires_downstream_specialization(imp) {
                    self.env.generic_impls.insert(imp.id, imp.clone());
                }
            }
        }
    }
}

fn accepted_function_declaration(
    function: &crate::hir::HirFunction,
) -> super::hir_types::HirFunction {
    crate::hir::HirFunctionFor {
        id: function.id,
        name: function.name.clone(),
        generic_params: function.generic_params.clone(),
        generic_bounds: function.generic_bounds.clone(),
        params: function.params.clone(),
        ret_type: function.ret_type.clone(),
        body: crate::hir::HirBlockFor {
            stmts: Vec::new(),
            ty: function.ret_type.clone(),
        },
        is_curried: function.is_curried,
        is_method: function.is_method,
        self_receiver: function.self_receiver,
        is_unsafe: function.is_unsafe,
    }
}

fn accepted_impl_declaration(
    imp: &crate::hir::HirImpl,
    receiver_pattern: &crate::hir::HirImplReceiverPattern,
) -> super::hir_types::HirImpl {
    crate::hir::HirImplFor {
        id: imp.id,
        owner: imp.owner.clone(),
        type_name: imp.type_name.clone(),
        type_generics: imp.type_generics.clone(),
        receiver_pattern: receiver_pattern.clone(),
        trait_name: imp.trait_name.clone(),
        trait_id: imp.trait_id,
        trait_generics: imp.trait_generics.clone(),
        trait_arg_types: imp.trait_arg_types.clone(),
        associated_types: imp.associated_types.clone(),
        bounds: imp.bounds.clone(),
        methods: imp
            .methods
            .iter()
            .map(|(name, method)| {
                (
                    name.clone(),
                    crate::hir::HirFunctionFor {
                        id: method.id,
                        name: method.name.clone(),
                        generic_params: method.generic_params.clone(),
                        generic_bounds: method.generic_bounds.clone(),
                        params: method.params.clone(),
                        ret_type: method.ret_type.clone(),
                        body: crate::hir::HirBlockFor {
                            stmts: Vec::new(),
                            ty: method.ret_type.clone(),
                        },
                        is_curried: method.is_curried,
                        is_method: method.is_method,
                        self_receiver: method.self_receiver,
                        is_unsafe: method.is_unsafe,
                    },
                )
            })
            .collect(),
    }
}

#[cfg(test)]
mod tests;
