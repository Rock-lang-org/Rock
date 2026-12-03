//! Direct `DefId` lookup of the function, trait-method or impl-method that owns
//! a body, so per-obligation inference work need not scan every item.

use std::cell::RefCell;
use std::collections::HashMap;

use crate::hir::{HirBlock, HirFunction};
use crate::ids::DefId;
use crate::types::Type;

use super::PartialHir;

/// Where a body lives. The derived order (free functions, then trait methods,
/// then impl methods, each by container id) is the deterministic order in
/// which whole-program passes visit bodies.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum BodySlot {
    Function,
    TraitMethod(DefId),
    ImplMethod(DefId),
}

/// Lazily built `DefId -> BodySlot` index over a [`PartialHir`]. It is rebuilt
/// when the number of functions, traits or impls changes; inference replaces
/// bodies and signatures in place but never adds methods to an existing item.
#[derive(Debug, Default)]
pub(crate) struct BodySlotIndex(RefCell<Option<IndexedSlots>>);

#[derive(Debug)]
struct IndexedSlots {
    shape: [usize; 3],
    slots: HashMap<DefId, BodySlot>,
}

impl PartialHir {
    fn body_shape(&self) -> [usize; 3] {
        [self.functions.len(), self.traits.len(), self.impls.len()]
    }

    fn build_body_slots(&self) -> IndexedSlots {
        let mut slots = HashMap::with_capacity(self.functions.len());
        // Later inserts win: free functions, then trait methods, shadow impls.
        for (&impl_id, imp) in &self.impls {
            for method in imp.methods.values() {
                slots.insert(method.id, BodySlot::ImplMethod(impl_id));
            }
        }
        for (&trait_id, trait_def) in &self.traits {
            for method in trait_def.methods.values() {
                slots.insert(method.id, BodySlot::TraitMethod(trait_id));
            }
        }
        for &id in self.functions.keys() {
            slots.insert(id, BodySlot::Function);
        }
        IndexedSlots {
            shape: self.body_shape(),
            slots,
        }
    }

    fn with_body_slots<R>(&self, read: impl FnOnce(&HashMap<DefId, BodySlot>) -> R) -> R {
        let shape = self.body_shape();
        let mut cache = self.body_slots.0.borrow_mut();
        if cache.as_ref().is_none_or(|index| index.shape != shape) {
            *cache = Some(self.build_body_slots());
        }
        read(
            &cache
                .as_ref()
                .expect("body slot index was just built")
                .slots,
        )
    }

    fn invalidate_body_slots(&self) {
        self.body_slots.0.borrow_mut().take();
    }

    pub(crate) fn body_slot(&self, id: DefId) -> Option<BodySlot> {
        self.with_body_slots(|slots| slots.get(&id).copied())
    }

    /// Every indexed body, in [`BodySlot`] then `DefId` order.
    pub(crate) fn sorted_body_slots(&self) -> Vec<(BodySlot, DefId)> {
        let mut entries = self.with_body_slots(|slots| {
            slots
                .iter()
                .map(|(&id, &slot)| (slot, id))
                .collect::<Vec<_>>()
        });
        entries.sort_unstable();
        entries
    }

    fn body_in_slot(&self, slot: BodySlot, id: DefId) -> Option<&HirFunction> {
        match slot {
            BodySlot::Function => self.functions.get(&id),
            BodySlot::TraitMethod(trait_id) => self
                .traits
                .get(&trait_id)?
                .methods
                .values()
                .find(|method| method.id == id),
            BodySlot::ImplMethod(impl_id) => self
                .impls
                .get(&impl_id)?
                .methods
                .values()
                .find(|method| method.id == id),
        }
    }

    pub(crate) fn body_in_slot_mut(
        &mut self,
        slot: BodySlot,
        id: DefId,
    ) -> Option<&mut HirFunction> {
        match slot {
            BodySlot::Function => self.functions.get_mut(&id),
            BodySlot::TraitMethod(trait_id) => self
                .traits
                .get_mut(&trait_id)?
                .methods
                .values_mut()
                .find(|method| method.id == id),
            BodySlot::ImplMethod(impl_id) => self
                .impls
                .get_mut(&impl_id)?
                .methods
                .values_mut()
                .find(|method| method.id == id),
        }
    }

    /// The function or method with this id, wherever it is declared.
    pub(crate) fn body_owner(&self, id: DefId) -> Option<&HirFunction> {
        if let Some(function) = self.body_in_slot(self.body_slot(id)?, id) {
            return Some(function);
        }
        // An item was replaced by one with different methods; reindex.
        self.invalidate_body_slots();
        self.body_in_slot(self.body_slot(id)?, id)
    }

    /// Moves a body out of its declaration, leaving an empty block, so a pass
    /// can mutate it while reading the rest of the program.
    pub(crate) fn take_body(&mut self, slot: BodySlot, id: DefId) -> Option<HirBlock> {
        self.body_in_slot_mut(slot, id).map(|function| {
            std::mem::replace(
                &mut function.body,
                HirBlock {
                    stmts: Vec::new(),
                    ty: Type::Unit,
                },
            )
        })
    }
}
