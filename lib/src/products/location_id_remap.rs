use super::identity_recording::{product_def_id_to_def_id, unambiguous_product_id};
use super::{ProductDefId, ProductIdRemap};
use crate::hir::visit::{
    walk_call_target_mut, walk_expr_mut, walk_method_target_mut, walk_pattern_mut, HirMutVisitor,
};
use crate::hir::{
    HirCallTarget, HirExprFor, HirExprKindFor, HirFunctionFor, HirImplFor, HirMethodCallTarget,
    HirPattern, HirPhase, HirVarRef, HirVarTarget,
};
use crate::ids::DefId;

struct LocationProductIdRemapper<'a> {
    id_remap: &'a ProductIdRemap,
}

impl<P: HirPhase> HirMutVisitor<P> for LocationProductIdRemapper<'_> {
    fn visit_var_ref_mut(&mut self, reference: &mut HirVarRef) {
        match &mut reference.target {
            HirVarTarget::Function(id) | HirVarTarget::Extern(id) => {
                remap_product_def_id_owner(id, self.id_remap);
            }
            HirVarTarget::Instance(_) | HirVarTarget::Local(_) => {}
        }
    }

    fn visit_call_target_mut(&mut self, target: &mut HirCallTarget) {
        match target {
            HirCallTarget::Function(id) | HirCallTarget::Extern(id) => {
                remap_product_def_id_owner(id, self.id_remap);
            }
            HirCallTarget::StaticMethod(_)
            | HirCallTarget::Instance(_)
            | HirCallTarget::Local(_)
            | HirCallTarget::Intrinsic(_) => {}
        }
        walk_call_target_mut::<P, _>(self, target);
    }

    fn visit_method_target_mut(&mut self, target: &mut HirMethodCallTarget) {
        target.for_each_def_id_mut(|id| remap_product_def_id_owner(id, self.id_remap));
        walk_method_target_mut::<P, _>(self, target);
    }

    fn visit_expr_mut(&mut self, expr: &mut HirExprFor<P>) {
        match &mut expr.kind {
            HirExprKindFor::FieldAccess(_, _, Some(location)) => {
                remap_product_def_id_owner(&mut location.owner, self.id_remap);
            }
            HirExprKindFor::StructLiteral(_, struct_id, fields) => {
                if let Some(struct_id) = struct_id {
                    remap_product_def_id_owner(struct_id, self.id_remap);
                }
                for field in fields {
                    if let Some(location) = &mut field.field {
                        remap_product_def_id_owner(&mut location.owner, self.id_remap);
                    }
                }
            }
            HirExprKindFor::EnumVariant(_, _, _, Some(location)) => {
                remap_product_def_id_owner(&mut location.owner, self.id_remap);
            }
            HirExprKindFor::Try {
                control_flow_enum,
                break_variant,
                continue_variant,
                ..
            } => {
                remap_product_def_id_owner(control_flow_enum, self.id_remap);
                remap_product_def_id_owner(&mut break_variant.owner, self.id_remap);
                remap_product_def_id_owner(&mut continue_variant.owner, self.id_remap);
            }
            _ => {}
        }
        walk_expr_mut(self, expr);
    }

    fn visit_pattern_mut(&mut self, pattern: &mut HirPattern) {
        match pattern {
            HirPattern::Struct(_, struct_id, _, fields) => {
                if let Some(struct_id) = struct_id {
                    remap_product_def_id_owner(struct_id, self.id_remap);
                }
                for field in fields {
                    if let Some(location) = &mut field.field {
                        remap_product_def_id_owner(&mut location.owner, self.id_remap);
                    }
                }
            }
            HirPattern::Enum(_, _, Some(location), _) => {
                remap_product_def_id_owner(&mut location.owner, self.id_remap);
            }
            _ => {}
        }
        walk_pattern_mut::<P, _>(self, pattern);
    }
}

pub(super) fn remap_impl_body_location_product_ids<P: HirPhase>(
    imp: &mut HirImplFor<P>,
    id_remap: &ProductIdRemap,
) {
    for method in imp.methods.values_mut() {
        remap_function_body_location_product_ids(method, id_remap);
    }
}

pub(super) fn remap_function_body_location_product_ids<P: HirPhase>(
    function: &mut HirFunctionFor<P>,
    id_remap: &ProductIdRemap,
) {
    LocationProductIdRemapper { id_remap }.visit_block_mut(&mut function.body);
}

#[cfg(test)]
pub(super) fn remap_expr_location_product_ids<P: HirPhase>(
    expr: &mut HirExprFor<P>,
    id_remap: &ProductIdRemap,
) {
    LocationProductIdRemapper { id_remap }.visit_expr_mut(expr);
}

pub(super) fn remap_product_def_id_owner(owner: &mut DefId, id_remap: &ProductIdRemap) {
    if let Some(product_id) = unambiguous_product_id(ProductDefId::from(*owner), id_remap) {
        *owner = product_def_id_to_def_id(product_id);
    }
}
