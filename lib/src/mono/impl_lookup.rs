use std::collections::HashMap;

use crate::ids::DefId;
use crate::types::Type;

use super::hir_types::{HirImpl, HirImplReceiverPattern};
use super::Monomorphizer;

impl Monomorphizer {
    /// Collect all trait impls from the program
    pub(super) fn collect_impls<'a>(&mut self, impls: impl IntoIterator<Item = &'a HirImpl>) {
        for imp in impls {
            if let Some(trait_id) = imp.trait_id {
                self.env.push_trait_impl(trait_id, imp.clone());
            } else {
                self.env.generic_impls.insert(imp.id, imp.clone());
            }
        }
    }

    pub(super) fn impl_receiver_pattern_matches(&self, imp: &HirImpl, recv_ty: &Type) -> bool {
        if self
            .env
            .language_items
            .callable_protocols()
            .any(|(_, id, _)| imp.trait_id == Some(id))
        {
            if let HirImplReceiverPattern::Exact(pattern) = &imp.receiver_pattern {
                return crate::selection::type_pattern_matches(
                    pattern,
                    recv_ty,
                    &mut HashMap::new(),
                );
            }
        }
        crate::selection::impl_receiver_pattern_substitution(
            imp,
            recv_ty,
            self.env.trait_impls.values().flatten(),
        )
        .is_some()
    }

    pub(super) fn impl_by_id(&self, impl_id: DefId) -> Option<&HirImpl> {
        self.env
            .generic_impls
            .get(&impl_id)
            .or_else(|| {
                self.env
                    .trait_impl_index
                    .get(&impl_id)
                    .and_then(|&(trait_id, idx)| {
                        self.env
                            .trait_impls
                            .get(&trait_id)
                            .and_then(|impls| impls.get(idx))
                            .filter(|imp| imp.id == impl_id)
                    })
            })
            .or_else(|| {
                self.env
                    .trait_impls
                    .values()
                    .flat_map(|impls| impls.iter())
                    .find(|imp| imp.id == impl_id)
            })
    }

    pub(super) fn impl_receiver_pattern_by_id(
        &self,
        impl_id: DefId,
    ) -> Option<&HirImplReceiverPattern> {
        self.impl_by_id(impl_id).map(|imp| &imp.receiver_pattern)
    }

    pub(super) fn drop_receiver_matches(&self, imp: &HirImpl, recv_ty: &Type) -> bool {
        self.impl_receiver_pattern_matches(imp, recv_ty)
    }
}

#[cfg(test)]
mod tests;
