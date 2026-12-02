//! Generic owner remapping over HIR.

use crate::hir::visit::HirMutVisitor;
use crate::hir::*;
use crate::ids::DefId;
use crate::types::{GenericParamId, Type};

struct GenericOwnerRemapper {
    old_owner: DefId,
    new_owner: DefId,
}

impl HirMutVisitor<UnresolvedHir> for GenericOwnerRemapper {
    fn visit_type_mut(&mut self, ty: &mut Type) {
        let old_owner = self.old_owner;
        let new_owner = self.new_owner;
        ty.remap_def_ids(&mut |id| if id == old_owner { new_owner } else { id });
    }

    fn visit_generic_param_id_mut(&mut self, param: &mut GenericParamId) {
        if param.owner == self.old_owner {
            param.owner = self.new_owner;
        }
    }
}

pub(super) fn remap_function_generic_owner(
    func: &mut HirFunction,
    old_owner: DefId,
    new_owner: DefId,
) {
    if old_owner == new_owner {
        return;
    }

    GenericOwnerRemapper {
        old_owner,
        new_owner,
    }
    .visit_function_mut(func);
}
