use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;

use crate::hir::{
    function_has_receiver, HirAssociatedTypeDef, HirExpr, HirFunction, HirGenericBounds, HirImpl,
    HirImplReceiverPattern, HirMethodCallTarget, HirSelectedTraitMember, HirTrait,
    HirTraitDispatchKind, HirTypeBinding,
};
use crate::ids::{AssocTypeId, DefId};
use crate::selection::matching::{
    constructor_target_from_applied_type, constructor_target_substitution,
    impl_receiver_pattern_substitution, impl_self_type_substitution, type_pattern_matches,
};
use crate::selection::types::{
    ReceiverAdjustment, ReceiverCandidate, SelectedConstructorMember, SelectedMethod,
    SelectedOrigin, SelectionDiagnostic,
};
use crate::types::{GenericParamId, TraitBound, Type};

mod bound_methods;
mod bounds;
mod concrete_methods;
mod impl_matching;
mod instantiation;
mod projections;
mod self_adjustment;
mod trait_selection;
mod unresolved_methods;
mod unsatisfied_methods;

#[derive(Debug, Default, Clone)]
pub struct SelectionIndex {
    impl_ids: Vec<DefId>,
    impls_by_trait: HashMap<DefId, Vec<DefId>>,
    impls_by_method: HashMap<String, Vec<DefId>>,
}

impl SelectionIndex {
    pub fn build(traits: &HashMap<DefId, HirTrait>, impls: &HashMap<DefId, HirImpl>) -> Self {
        let mut impl_ids: Vec<_> = impls.keys().copied().collect();
        impl_ids.sort();
        let mut impls_by_trait: HashMap<DefId, Vec<DefId>> = HashMap::new();
        let mut impls_by_method: HashMap<String, Vec<DefId>> = HashMap::new();
        for &id in &impl_ids {
            if let Some(imp) = impls.get(&id) {
                Self::index_impl_entry(
                    traits,
                    imp,
                    &mut impls_by_trait,
                    &mut impls_by_method,
                    false,
                );
            }
        }
        Self {
            impl_ids,
            impls_by_trait,
            impls_by_method,
        }
    }

    pub fn insert_impl(&mut self, traits: &HashMap<DefId, HirTrait>, imp: &HirImpl) {
        let id = imp.id;
        let pos = match self.impl_ids.binary_search(&id) {
            Ok(_) => return,
            Err(pos) => pos,
        };
        self.impl_ids.insert(pos, id);
        Self::index_impl_entry(
            traits,
            imp,
            &mut self.impls_by_trait,
            &mut self.impls_by_method,
            true,
        );
    }

    fn push_sorted_unique(bucket: &mut Vec<DefId>, id: DefId, maintain_sorted: bool) {
        if maintain_sorted {
            if let Err(pos) = bucket.binary_search(&id) {
                bucket.insert(pos, id);
            }
        } else if bucket.last() != Some(&id) {
            bucket.push(id);
        }
    }

    fn index_impl_entry(
        traits: &HashMap<DefId, HirTrait>,
        imp: &HirImpl,
        impls_by_trait: &mut HashMap<DefId, Vec<DefId>>,
        impls_by_method: &mut HashMap<String, Vec<DefId>>,
        maintain_sorted: bool,
    ) {
        let id = imp.id;
        for name in imp.methods.keys() {
            Self::push_sorted_unique(
                impls_by_method.entry(name.clone()).or_default(),
                id,
                maintain_sorted,
            );
        }
        if let Some(trait_id) = imp.trait_id {
            Self::push_sorted_unique(
                impls_by_trait.entry(trait_id).or_default(),
                id,
                maintain_sorted,
            );
            if let Some(trait_def) = traits.get(&trait_id) {
                for name in trait_def.methods.keys().chain(trait_def.signatures.keys()) {
                    Self::push_sorted_unique(
                        impls_by_method.entry(name.clone()).or_default(),
                        id,
                        maintain_sorted,
                    );
                }
            }
        }
    }

    pub fn impl_ids(&self) -> &[DefId] {
        &self.impl_ids
    }

    pub fn impls_for_trait(&self, trait_id: DefId) -> &[DefId] {
        self.impls_by_trait
            .get(&trait_id)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    pub fn impls_for_method(&self, method_name: &str) -> &[DefId] {
        self.impls_by_method
            .get(method_name)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }
}

enum SelectionIndexRef<'a> {
    Borrowed(&'a SelectionIndex),
    Owned(SelectionIndex),
}

impl SelectionIndexRef<'_> {
    fn as_ref(&self) -> &SelectionIndex {
        match self {
            Self::Borrowed(index) => index,
            Self::Owned(index) => index,
        }
    }
}

pub struct SelectionService<'a> {
    traits: &'a HashMap<DefId, HirTrait>,
    impls: &'a HashMap<DefId, HirImpl>,
    index: SelectionIndexRef<'a>,
    sized_trait_id: Option<DefId>,
    current_trait: Option<DefId>,
    current_impl_bounds: &'a HirGenericBounds,
    effective_trait_methods: &'a HashMap<(DefId, DefId), DefId>,
    active_obligations: RefCell<HashSet<(Type, TraitBound)>>,
}

struct EffectiveTraitMethod<'a> {
    function: &'a HirFunction,
    inherited_default: bool,
}

fn empty_effective_trait_methods() -> &'static HashMap<(DefId, DefId), DefId> {
    static EMPTY: OnceLock<HashMap<(DefId, DefId), DefId>> = OnceLock::new();
    EMPTY.get_or_init(HashMap::new)
}

impl<'a> SelectionService<'a> {
    pub fn new(
        traits: &'a HashMap<DefId, HirTrait>,
        impls: &'a HashMap<DefId, HirImpl>,
        sized_trait_id: Option<DefId>,
        current_trait: Option<DefId>,
        current_impl_bounds: &'a HirGenericBounds,
    ) -> Self {
        Self {
            traits,
            impls,
            index: SelectionIndexRef::Owned(SelectionIndex::build(traits, impls)),
            sized_trait_id,
            current_trait,
            current_impl_bounds,
            effective_trait_methods: empty_effective_trait_methods(),
            active_obligations: RefCell::new(HashSet::new()),
        }
    }

    pub fn with_index(
        traits: &'a HashMap<DefId, HirTrait>,
        impls: &'a HashMap<DefId, HirImpl>,
        index: &'a SelectionIndex,
        sized_trait_id: Option<DefId>,
        current_trait: Option<DefId>,
        current_impl_bounds: &'a HirGenericBounds,
    ) -> Self {
        Self {
            traits,
            impls,
            index: SelectionIndexRef::Borrowed(index),
            sized_trait_id,
            current_trait,
            current_impl_bounds,
            effective_trait_methods: empty_effective_trait_methods(),
            active_obligations: RefCell::new(HashSet::new()),
        }
    }

    pub fn with_effective_trait_methods(
        mut self,
        effective_trait_methods: &'a HashMap<(DefId, DefId), DefId>,
    ) -> Self {
        self.effective_trait_methods = effective_trait_methods;
        self
    }

    pub(super) fn clone_function_signature(func: &HirFunction) -> HirFunction {
        HirFunction {
            id: func.id,
            name: func.name.clone(),
            generic_params: func.generic_params.clone(),
            generic_bounds: func.generic_bounds.clone(),
            params: func.params.clone(),
            ret_type: func.ret_type.clone(),
            body: crate::hir::HirBlock {
                stmts: Vec::new(),
                ty: Type::Unit,
            },
            is_curried: func.is_curried,
            is_method: func.is_method,
            self_receiver: func.self_receiver,
            is_unsafe: func.is_unsafe,
        }
    }

    #[allow(dead_code)]
    fn impl_ids_in_order(&self) -> impl Iterator<Item = DefId> + '_ {
        self.index.as_ref().impl_ids().iter().copied()
    }

    fn impl_ids_for_trait(&self, trait_id: DefId) -> impl Iterator<Item = DefId> + '_ {
        self.index
            .as_ref()
            .impls_for_trait(trait_id)
            .iter()
            .copied()
    }

    fn impl_ids_for_method(&self, method_name: &str) -> impl Iterator<Item = DefId> + '_ {
        self.index
            .as_ref()
            .impls_for_method(method_name)
            .iter()
            .copied()
    }

    pub fn trait_by_id(&self, id: DefId) -> Option<&HirTrait> {
        self.traits.get(&id)
    }

    pub(super) fn impl_by_id(&self, id: DefId) -> Option<&'a HirImpl> {
        self.impls.get(&id)
    }

    pub fn trait_def_for_member(&self, trait_id: DefId, method_name: &str) -> Option<&HirTrait> {
        let trait_def = self.traits.get(&trait_id)?;
        (Self::trait_member_id_score(trait_def, method_name) > 0).then_some(trait_def)
    }

    pub fn trait_member_id(&self, trait_id: DefId, method_name: &str) -> Option<DefId> {
        let trait_def = self.trait_def_for_member(trait_id, method_name)?;
        trait_def
            .methods
            .get(method_name)
            .map(|method| method.id)
            .or_else(|| trait_def.signatures.get(method_name).map(|sig| sig.id))
    }

    pub(super) fn trait_member_name_by_id(
        &self,
        trait_id: DefId,
        member_id: DefId,
    ) -> Option<&str> {
        let trait_def = self.traits.get(&trait_id)?;
        trait_def
            .methods
            .iter()
            .find_map(|(name, method)| (method.id == member_id).then_some(name.as_str()))
            .or_else(|| {
                trait_def.signatures.iter().find_map(|(name, signature)| {
                    (signature.id == member_id).then_some(name.as_str())
                })
            })
    }

    fn trait_member_id_score(trait_def: &HirTrait, method_name: &str) -> usize {
        let method_score = trait_def
            .methods
            .get(method_name)
            .map(|method| Self::def_id_score(method.id))
            .unwrap_or(0);
        let signature_score = trait_def
            .signatures
            .get(method_name)
            .map(|sig| Self::def_id_score(sig.id))
            .unwrap_or(0);

        method_score.max(signature_score)
    }

    fn def_id_score(id: DefId) -> usize {
        if id.crate_id.0 == u32::MAX {
            1
        } else {
            2
        }
    }
}

fn inferred_rigid_receiver_type(pattern: &HirImplReceiverPattern) -> Option<Type> {
    let ty = match pattern {
        HirImplReceiverPattern::Exact(ty) | HirImplReceiverPattern::Constructor(ty) => ty,
        HirImplReceiverPattern::SliceFamily { element } => {
            return Some(Type::Reference {
                mutable: false,
                inner: Box::new(Type::Slice(Box::new(element.clone()))),
            });
        }
    };

    if !matches!(
        ty,
        Type::Struct { .. }
            | Type::Enum { .. }
            | Type::Reference { .. }
            | Type::Slice(_)
            | Type::Array(_, _)
            | Type::Pointer(_)
            | Type::Tuple(_)
    ) {
        return None;
    }

    (!crate::type_services::visit::type_any(ty, |nested| {
        matches!(
            nested,
            Type::TypeVar(_)
                | Type::Generic(_)
                | Type::Projection { .. }
                | Type::Apply { .. }
                | Type::Constructor { .. }
                | Type::Lambda { .. }
                | Type::BoundVar { .. }
                | Type::Error
        )
    }))
    .then(|| ty.clone())
}

#[cfg(test)]
mod tests;
