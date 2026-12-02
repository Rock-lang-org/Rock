use std::collections::HashMap;

use crate::hir::HirGenericBounds;
use crate::ids::{DefId, HirLocalId, IdGen, Idx};
use crate::types::{GenericParamId, Type};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum BodyOwner {
    Function(DefId),
    ImplMethod {
        impl_id: DefId,
        method_id: DefId,
        method_name: String,
    },
    TraitMethod {
        trait_id: DefId,
        method_id: DefId,
        method_name: String,
    },
}

/// Controls whether an item-level generic scope may introduce fresh implicit
/// single-uppercase-letter generic parameters (e.g. `T` in `id: T -> T`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GenericScopeMode {
    /// Only already-declared parameters in scope are recognized; unknown names
    /// report `unknown type`.
    Closed,
    /// Open declaration-header scope (standalone function signatures): unknown
    /// single ASCII uppercase letters introduce fresh generic parameters.
    OpenImplicit,
}

#[derive(Clone)]
pub(crate) struct GenericLoweringContext {
    owner: DefId,
    params: Vec<String>,
    mode: GenericScopeMode,
}

impl GenericLoweringContext {
    pub(crate) fn closed(owner: DefId, params: Vec<String>) -> Self {
        Self {
            owner,
            params,
            mode: GenericScopeMode::Closed,
        }
    }

    pub(crate) fn open_implicit(owner: DefId, params: Vec<String>) -> Self {
        Self {
            owner,
            params,
            mode: GenericScopeMode::OpenImplicit,
        }
    }

    pub(crate) fn owner(&self) -> DefId {
        self.owner
    }

    pub(crate) fn params(&self) -> &[String] {
        &self.params
    }

    pub(crate) fn allows_implicit_generics(&self) -> bool {
        self.mode == GenericScopeMode::OpenImplicit
    }

    pub(crate) fn push_implicit(&mut self, name: String) -> usize {
        debug_assert!(self.allows_implicit_generics());
        self.params.push(name);
        self.params.len() - 1
    }
}

pub(crate) struct BodyLoweringContext {
    owner: BodyOwner,
    generic_owner: Option<DefId>,
    generic_params: Vec<String>,
    generic_param_ids: HashMap<String, GenericParamId>,
    generic_param_kinds: HashMap<GenericParamId, crate::type_services::kind::Kind>,
    impl_bounds: HirGenericBounds,
    return_type_override: Option<Type>,
    in_unsafe: bool,
    local_ids: IdGen<HirLocalId>,
}

impl BodyLoweringContext {
    pub(crate) fn new(
        owner: BodyOwner,
        generic_owner: Option<DefId>,
        generic_params: Vec<String>,
        impl_bounds: HirGenericBounds,
        in_unsafe: bool,
    ) -> Self {
        Self {
            owner,
            generic_owner,
            generic_params,
            generic_param_ids: HashMap::new(),
            generic_param_kinds: HashMap::new(),
            impl_bounds,
            return_type_override: None,
            in_unsafe,
            local_ids: IdGen::<HirLocalId>::new(),
        }
    }

    pub(crate) fn owner(&self) -> &BodyOwner {
        &self.owner
    }

    pub(crate) fn generic_owner(&self) -> Option<DefId> {
        self.generic_owner
    }

    pub(crate) fn generic_params(&self) -> &[String] {
        &self.generic_params
    }

    pub(crate) fn generic_param_id(&self, name: &str) -> Option<GenericParamId> {
        self.generic_param_ids.get(name).copied()
    }

    pub(crate) fn generic_param_kinds(
        &self,
    ) -> impl Iterator<Item = (&GenericParamId, &crate::type_services::kind::Kind)> {
        self.generic_param_kinds.iter()
    }

    pub(crate) fn generic_param_kind(
        &self,
        id: GenericParamId,
    ) -> Option<&crate::type_services::kind::Kind> {
        self.generic_param_kinds.get(&id)
    }

    pub(crate) fn register_generic_param(&mut self, generic: &crate::types::GenericParamDecl) {
        self.generic_param_ids
            .insert(generic.name.clone(), generic.id);
        self.generic_param_kinds
            .insert(generic.id, generic.kind.clone());
    }

    pub(crate) fn replace_generic_context(
        &mut self,
        owner: Option<DefId>,
        params: Vec<String>,
    ) -> (Option<DefId>, Vec<String>) {
        let previous = (
            self.generic_owner,
            std::mem::replace(&mut self.generic_params, params),
        );
        self.generic_owner = owner;
        previous
    }

    pub(crate) fn impl_bounds(&self) -> &HirGenericBounds {
        &self.impl_bounds
    }

    pub(crate) fn return_type_override(&self) -> Option<&Type> {
        self.return_type_override.as_ref()
    }

    pub(crate) fn replace_return_type_override(&mut self, ty: Option<Type>) -> Option<Type> {
        std::mem::replace(&mut self.return_type_override, ty)
    }

    pub(crate) fn in_unsafe(&self) -> bool {
        self.in_unsafe
    }

    pub(crate) fn replace_in_unsafe(&mut self, in_unsafe: bool) -> bool {
        std::mem::replace(&mut self.in_unsafe, in_unsafe)
    }

    pub(crate) fn fresh_local_id(&mut self) -> HirLocalId {
        self.local_ids.fresh()
    }

    pub(crate) fn seed_after_existing_locals(
        &mut self,
        locals: impl IntoIterator<Item = HirLocalId>,
    ) {
        let next = locals
            .into_iter()
            .map(|local| local.raw().saturating_add(1))
            .max()
            .unwrap_or(0);
        self.local_ids = IdGen::<HirLocalId>::with_next_raw(next);
    }
}

#[cfg(test)]
mod tests;
