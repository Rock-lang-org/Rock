#[cfg(test)]
use std::collections::HashMap;

use crate::hir;
use crate::ids::DefId;
use crate::types::Type;

use super::hir_types::{
    HirExpr, HirExprKind, HirFunction, HirImpl, HirImplOwner, HirVarRef, HirVarTarget,
};
use super::{
    InstanceId, InstanceImplOwner, InstanceKey, InstanceOrigin, InstanceRecord, InstanceSymbols,
    Monomorphizer,
};

impl Monomorphizer {
    pub(super) fn function_instance_origin(&self, func: &HirFunction) -> InstanceOrigin {
        InstanceOrigin::Function(func.id)
    }

    pub(super) fn register_concrete_function(&mut self, name: String, func: HirFunction) {
        self.env.function_names_by_id.entry(func.id).or_insert(name);
        self.env.concrete_functions.insert(func.id, func);
    }

    pub(super) fn concrete_function_by_id(&self, id: DefId) -> Option<HirFunction> {
        self.env.concrete_functions.get(&id).cloned()
    }

    /// A dependency shipped this body for every consumer to compile, so this
    /// compilation's copy stays internal even when its own size check would
    /// not ship it: an impl ships whole when any one of its methods does.
    fn dependency_ships_function(&self, id: DefId) -> bool {
        self.env
            .dependency_crates
            .iter()
            .any(|dep| dep.bodies().providers().generic_function(id).is_some())
    }

    fn dependency_ships_impl(&self, imp: &HirImpl) -> bool {
        self.env
            .dependency_crates
            .iter()
            .any(|dep| dep.bodies().providers().generic_impls().contains_key(&imp.id))
    }

    pub(super) fn register_generic_function(&mut self, name: String, func: HirFunction) {
        self.env.function_names_by_id.entry(func.id).or_insert(name);
        self.env.generic_functions.insert(func.id, func);
    }

    #[cfg(test)]
    pub(super) fn register_external_generic_function(&mut self, name: String, func: HirFunction) {
        self.register_generic_function(name, func);
    }

    #[cfg(test)]
    pub(super) fn method_names_in_id_order(methods: &HashMap<String, HirFunction>) -> Vec<String> {
        let mut methods = methods
            .iter()
            .map(|(name, method)| (method.id, name.clone()))
            .collect::<Vec<_>>();
        methods.sort_by_key(|(id, _)| *id);
        methods.into_iter().map(|(_, name)| name).collect()
    }

    pub(super) fn generic_function_by_id(&self, id: DefId) -> Option<(String, HirFunction)> {
        if let Some(func) = self.env.generic_functions.get(&id) {
            let name = self.env.function_names_by_id.get(&id)?.clone();
            return Some((name, func.clone()));
        }
        for dep in &self.env.dependency_crates {
            if let Some(func) = dep.bodies().providers().generic_function(id) {
                let name = dep
                    .metadata()
                    .interface()
                    .canonical_name(id)
                    .unwrap_or(&func.name)
                    .to_string();
                return Some((name, func.clone()));
            }
        }
        None
    }

    fn impl_owner_identity(&self, imp: &HirImpl) -> InstanceImplOwner {
        match &imp.owner {
            HirImplOwner::BuiltinSlice => InstanceImplOwner::BuiltinSlice,
            HirImplOwner::Named(_) => InstanceImplOwner::Named(imp.id),
        }
    }

    pub(super) fn lookup_instance_function(&self, instance_id: InstanceId) -> Option<HirFunction> {
        self.state.instances.pre_mir_body(instance_id).cloned()
    }

    pub(super) fn instance_callable_expr(
        &self,
        display_name: String,
        instance_id: InstanceId,
        ty: Type,
        span: crate::lexer::Span,
    ) -> HirExpr {
        HirExpr {
            kind: HirExprKind::ResolvedVar(HirVarRef {
                name: display_name,
                target: HirVarTarget::Instance(instance_id),
            }),
            ty,
            span,
        }
    }

    pub(super) fn method_instance_origin(
        &self,
        imp: &HirImpl,
        method: &HirFunction,
    ) -> InstanceOrigin {
        InstanceOrigin::ImplMethod {
            owner: self.impl_owner_identity(imp),
            method: method.id,
        }
    }

    pub(super) fn register_function_instance(
        &mut self,
        source_name: &str,
        func: &HirFunction,
    ) -> InstanceId {
        let origin = InstanceOrigin::Function(func.id);
        let key = InstanceKey::new(origin.clone(), Vec::new());
        if let Some(id) = self.demand_object(&key) {
            return id;
        }
        let body = func.clone();
        let is_specialization =
            hir::function_compiles_downstream(func) || self.dependency_ships_function(func.id);

        let instance_id = self.state.instances.intern(key, |id| InstanceRecord {
            id,
            origin,
            substitution: Vec::new(),
            symbols: InstanceSymbols::pending(source_name),
            declared: None,
            provided_by_object: false,
            is_specialization,
        });
        self.state.instances.insert_pre_mir_body(instance_id, body);
        instance_id
    }

    pub(super) fn register_impl_method_instance(
        &mut self,
        imp: &HirImpl,
        method_name: &str,
        method: &HirFunction,
    ) -> InstanceId {
        let origin = self.method_instance_origin(imp, method);
        let key = InstanceKey::new(origin.clone(), Vec::new());
        if let Some(id) = self.demand_object(&key) {
            return id;
        }
        if let Some(instance_id) = self.state.instances.get(&key) {
            return instance_id;
        }
        let body = if method.body.stmts.is_empty() {
            self.resolve_impl_method_body(imp, method_name, method)
        } else {
            method.clone()
        };
        let backend_symbol = String::new();
        // Every compilation keeps its own copy, resolved with its own policy.
        // The declared method decides, as it does for the artifact interface:
        // an inherited trait default links from the impl's object.
        let is_specialization =
            hir::function_compiles_downstream(method) || self.dependency_ships_impl(imp);

        let instance_id = self.state.instances.intern(key, |id| InstanceRecord {
            id,
            origin,
            substitution: Vec::new(),
            symbols: InstanceSymbols::new(
                format!("{}::{}", imp.type_name, method_name),
                backend_symbol,
            ),
            declared: None,
            provided_by_object: false,
            is_specialization,
        });
        self.state.instances.insert_pre_mir_body(instance_id, body);
        instance_id
    }

    pub(super) fn should_register_method_instance(method: &HirFunction) -> bool {
        !hir::function_requires_downstream_specialization(method)
            && hir::hir_function_is_codegen_concrete(method)
    }

    pub(super) fn register_trait_default_instance(
        &mut self,
        trait_id: DefId,
        trait_name: &str,
        method_name: &str,
        method: &HirFunction,
    ) -> InstanceId {
        let origin = InstanceOrigin::TraitDefault {
            trait_id,
            method: method.id,
        };
        let key = InstanceKey::new(origin.clone(), Vec::new());
        if let Some(instance_id) = self.state.instances.get(&key) {
            return instance_id;
        }
        let backend_symbol = String::new();
        let body = method.clone();
        let is_specialization = hir::function_compiles_downstream(method);

        let instance_id = self.state.instances.intern(key, |id| InstanceRecord {
            id,
            origin,
            substitution: Vec::new(),
            symbols: InstanceSymbols::new(
                format!("{}::{}", trait_name, method_name),
                backend_symbol,
            ),
            declared: None,
            provided_by_object: false,
            is_specialization,
        });
        self.state.instances.insert_pre_mir_body(instance_id, body);
        instance_id
    }
}
