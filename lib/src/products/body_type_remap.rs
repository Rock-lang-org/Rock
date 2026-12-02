use super::interface_types::ProductImplInterface;
use super::type_id_remap::remap_function_interface_signature_types;
use crate::hir::visit::visit_block_types_mut;
use crate::hir::{HirFunctionFor, HirImplFor, HirPhase};

pub(super) fn remap_function_signature_types<P: HirPhase, F>(
    function: &mut HirFunctionFor<P>,
    remap_type: &mut F,
) where
    F: FnMut(&mut crate::types::Type),
{
    for param in &mut function.params {
        remap_type(&mut param.ty);
    }
    remap_type(&mut function.ret_type);
    remap_type(&mut function.body.ty);
}

pub(super) fn remap_function_body_types<P: HirPhase, F>(
    function: &mut HirFunctionFor<P>,
    remap_type: &mut F,
) where
    F: FnMut(&mut crate::types::Type),
{
    visit_block_types_mut(&mut function.body, remap_type);
}

pub(super) fn remap_impl_types<P: HirPhase, F>(imp: &mut HirImplFor<P>, remap_type: &mut F)
where
    F: FnMut(&mut crate::types::Type),
{
    imp.receiver_pattern.visit_types_mut(remap_type);
    for ty in &mut imp.trait_arg_types {
        remap_type(ty);
    }
    for assoc in &mut imp.associated_types {
        remap_type(&mut assoc.ty);
    }
    for bounds in imp.bounds.values_mut() {
        for bound in bounds {
            for ty in &mut bound.type_args {
                remap_type(ty);
            }
        }
    }
    for method in imp.methods.values_mut() {
        for param in &mut method.params {
            remap_type(&mut param.ty);
        }
        remap_type(&mut method.ret_type);
        visit_block_types_mut(&mut method.body, &mut *remap_type);
    }
}

pub(super) fn remap_impl_interface_types<F>(imp: &mut ProductImplInterface, remap_type: &mut F)
where
    F: FnMut(&mut crate::types::Type),
{
    imp.receiver_pattern.visit_types_mut(remap_type);
    for ty in &mut imp.trait_arg_types {
        remap_type(ty);
    }
    for assoc in &mut imp.associated_types {
        remap_type(&mut assoc.ty);
    }
    for bounds in imp.bounds.values_mut() {
        for bound in bounds {
            for ty in &mut bound.type_args {
                remap_type(ty);
            }
        }
    }
    for method in imp.methods.values_mut() {
        remap_function_interface_signature_types(method, remap_type);
    }
}
