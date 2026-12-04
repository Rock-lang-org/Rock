//! Demand concrete instances from roots and from references encountered while
//! draining the body queue. An available dependency symbol is not an instance
//! until something actually references it.

use crate::ids::{DefId, InstanceId};
use crate::CrateKind;

use super::hir_types::{HirFunction, HirProgram};
use super::{InstanceKey, InstanceOrigin, InstanceRecord, InstanceSymbols, Monomorphizer};

pub(super) struct ObjectInstance {
    pub(super) symbols: InstanceSymbols,
    pub(super) declaration: HirFunction,
}

impl Monomorphizer {
    pub(super) fn demand_object(&mut self, key: &InstanceKey) -> Option<InstanceId> {
        if let Some(id) = self.state.instances.get(key) {
            return Some(id);
        }
        let object = self
            .state
            .object_instances
            .remove(key)
            .or_else(|| self.demand_dependency_object(key))?;
        Some(
            self.state
                .instances
                .intern(key.clone(), |id| InstanceRecord {
                    id,
                    origin: key.origin.clone(),
                    substitution: key.substitution.clone(),
                    symbols: object.symbols,
                    declared: Some(object.declaration),
                    provided_by_object: true,
                    is_specialization: false,
                }),
        )
    }

    pub(super) fn demand_function(&mut self, id: DefId) -> Option<InstanceId> {
        let key = InstanceKey::new(InstanceOrigin::Function(id), Vec::new());
        if let Some(instance) = self.demand_object(&key) {
            return Some(instance);
        }
        if let Some(function) = self.env.concrete_functions.get(&id).cloned() {
            let name = self.env.function_names_by_id.get(&id)?.clone();
            return Some(self.register_function_instance(&name, &function));
        }
        for dep in &self.env.dependency_crates {
            if let Some(func) = dep.bodies().providers().generic_function(id) {
                if func.generic_params.is_empty()
                    && super::hir_types::hir_function_is_codegen_concrete(func)
                {
                    let name = dep
                        .metadata()
                        .interface()
                        .canonical_name(id)
                        .unwrap_or(&func.name)
                        .to_string();
                    let func = func.clone();
                    self.register_concrete_function(name.clone(), func.clone());
                    return Some(self.register_function_instance(&name, &func));
                }
            }
        }
        None
    }

    pub(super) fn seed_function_roots(&mut self) {
        let mut roots = self
            .env
            .concrete_functions
            .keys()
            .copied()
            .filter(|id| {
                id.crate_id == self.env.root_crate_id
                    && match self.env.crate_kind {
                        // Shipped bodies are compiled by the crates calling them.
                        CrateKind::Lib => !crate::hir::function_compiles_downstream(
                            &self.env.concrete_functions[id],
                        ),
                        _ => self
                            .env
                            .function_names_by_id
                            .get(id)
                            .is_some_and(|name| name == "main"),
                    }
            })
            .collect::<Vec<_>>();
        roots.sort();
        for id in roots {
            self.demand_function(id);
        }
    }

    pub(super) fn seed_method_roots(&mut self, program: &HirProgram) {
        if self.env.crate_kind != CrateKind::Lib {
            return;
        }
        let mut methods = program
            .impls
            .values()
            .filter(|imp| {
                imp.id.crate_id == self.env.root_crate_id
                    && imp.type_generics.is_empty()
                    && imp
                        .trait_arg_types
                        .iter()
                        .all(crate::type_services::facts::TypeFacts::is_codegen_concrete)
            })
            .flat_map(|imp| {
                imp.methods
                    .iter()
                    .map(move |(name, method)| (imp, name, method))
            })
            .collect::<Vec<_>>();
        methods.sort_by_key(|(imp, _, method)| (imp.id, method.id));
        for (imp, name, method) in methods {
            if !method.generic_params.is_empty()
                || !super::hir_types::hir_function_is_codegen_concrete(method)
            {
                continue;
            }
            let resolved = if method.body.stmts.is_empty() {
                self.resolve_impl_method_body(imp, name, method)
            } else {
                method.clone()
            };
            // The declared method decides whether the body ships, as it does
            // for the artifact interface; the resolved body must be concrete.
            if !crate::hir::function_requires_downstream_specialization(method)
                && super::hir_types::hir_function_is_codegen_concrete(&resolved)
            {
                self.register_impl_method_instance(imp, name, method);
            }
        }
        let mut defaults = program
            .traits
            .values()
            .filter(|tr| tr.id.crate_id == self.env.root_crate_id)
            .flat_map(|tr| {
                tr.methods.iter().filter_map(move |(name, method)| {
                    Self::should_register_method_instance(method).then_some((tr, name, method))
                })
            })
            .collect::<Vec<_>>();
        defaults.sort_by_key(|(tr, _, method)| (tr.id, method.id));
        for (tr, name, method) in defaults {
            self.register_trait_default_instance(tr.id, &tr.name, name, method);
        }
    }

    /// Keep declaration metadata separate from the processed instance bodies.
    pub(super) fn finish_demanded_functions(&mut self, program: &mut HirProgram) {
        program.functions.clear();
        program.names.functions_by_name.clear();
        for record in self.state.instances.records() {
            if record.provided_by_object || !record.substitution.is_empty() {
                continue;
            }
            let InstanceOrigin::Function(id) = record.origin else {
                continue;
            };
            if !self.env.concrete_functions.contains_key(&id) {
                continue;
            }
            if let Some(body) = self.state.instances.pre_mir_body(record.id) {
                program.functions.insert(id, body.clone());
                program
                    .names
                    .functions_by_name
                    .insert(record.symbols.source_name.clone(), id);
            }
        }
    }
}
