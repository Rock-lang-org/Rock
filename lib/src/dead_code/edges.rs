//! The item ids a piece of accepted HIR refers to: callees, constructed and
//! mentioned types, traits named in bounds and method dispatch.

use crate::hir::visit::{
    walk_call_target, walk_expr, walk_method_target, walk_pattern, HirVisitor,
};
use crate::hir::{
    AcceptedHir, AcceptedHirExpr, AcceptedHirFunction, HirCallTarget, HirExprKindFor,
    HirFunctionSig, HirGenericBounds, HirImplReceiverPattern, HirMethodCallTarget, HirPattern,
    HirSelectedMethodTarget, HirVarRef, HirVarTarget,
};
use crate::ids::{DefId, VariantId};
use crate::type_services::visit::visit_type;
use crate::types::{Predicate, Type};

/// Accumulates referenced item ids; duplicates are filtered by the caller.
#[derive(Default)]
pub(super) struct Edges {
    pub(super) ids: Vec<DefId>,
    pub(super) constructed: Vec<(DefId, VariantId)>,
}

impl Edges {
    pub(super) fn generics(&mut self, params: &[crate::types::GenericParamDecl]) {
        for param in params {
            if let Some(default) = &param.default {
                self.ty(default);
            }
        }
    }

    pub(super) fn ty(&mut self, ty: &Type) {
        let ids = &mut self.ids;
        visit_type(ty, &mut |ty: &Type| match ty {
            Type::Struct { id, .. } | Type::Enum { id, .. } | Type::Constructor { id, .. } => {
                ids.push(*id)
            }
            Type::Projection {
                trait_id,
                assoc_type,
                ..
            } => {
                ids.push(*trait_id);
                ids.push(assoc_type.owner);
            }
            _ => {}
        });
    }

    pub(super) fn bounds(&mut self, bounds: &HirGenericBounds) {
        for bound in bounds.values().flatten() {
            self.ids.push(bound.trait_id);
            bound.type_args.iter().for_each(|ty| self.ty(ty));
        }
        self.predicates(&bounds.predicates);
    }

    pub(super) fn predicates(&mut self, predicates: &[Predicate]) {
        for Predicate::Trait {
            subject,
            trait_id,
            args,
        } in predicates
        {
            self.ids.push(*trait_id);
            self.ty(subject);
            args.iter().for_each(|ty| self.ty(ty));
        }
    }

    pub(super) fn receiver(&mut self, pattern: &HirImplReceiverPattern) {
        pattern.visit_types(&mut |ty| self.ty(ty));
    }

    pub(super) fn signature(&mut self, signature: &HirFunctionSig) {
        self.generics(&signature.generic_params);
        signature.params.iter().for_each(|ty| self.ty(ty));
        self.ty(&signature.ret);
        self.bounds(&signature.generic_bounds);
    }

    pub(super) fn function(&mut self, function: &AcceptedHirFunction) {
        self.visit_function(function);
    }
}

impl HirVisitor<AcceptedHir> for Edges {
    fn visit_type(&mut self, ty: &Type) {
        self.ty(ty);
    }

    fn visit_generic_bounds(&mut self, bounds: &HirGenericBounds) {
        self.bounds(bounds);
    }

    fn visit_var_ref(&mut self, var: &HirVarRef) {
        match var.target {
            HirVarTarget::Function(id) | HirVarTarget::Extern(id) => self.ids.push(id),
            HirVarTarget::Local(_) | HirVarTarget::Instance(_) => {}
        }
    }

    fn visit_call_target(&mut self, target: &HirCallTarget) {
        match target {
            HirCallTarget::Function(id) | HirCallTarget::Extern(id) => self.ids.push(*id),
            HirCallTarget::StaticMethod(_)
            | HirCallTarget::Instance(_)
            | HirCallTarget::Local(_)
            | HirCallTarget::Intrinsic(_) => {}
        }
        walk_call_target(self, target);
    }

    fn visit_method_target(&mut self, target: &HirMethodCallTarget) {
        match &target.target {
            HirSelectedMethodTarget::ImplMethod {
                impl_id,
                method_id,
                selected_trait,
            } => {
                self.ids.push(*impl_id);
                self.ids.push(*method_id);
                if let Some(selected) = selected_trait {
                    self.ids.push(selected.trait_id);
                    self.ids.push(selected.member_id);
                }
            }
            HirSelectedMethodTarget::TraitMethod {
                trait_id,
                member_id,
                ..
            } => {
                self.ids.push(*trait_id);
                self.ids.push(*member_id);
            }
        }
        walk_method_target(self, target);
    }

    fn visit_expr(&mut self, expr: &AcceptedHirExpr) {
        match &expr.kind {
            HirExprKindFor::Try {
                control_flow_enum,
                break_variant,
                continue_variant,
                ..
            } => {
                self.ids.extend([
                    *control_flow_enum,
                    break_variant.owner,
                    continue_variant.owner,
                ]);
            }
            HirExprKindFor::StructLiteral(_, id, fields) => {
                self.ids.extend(*id);
                self.ids.extend(
                    fields
                        .iter()
                        .filter_map(|field| field.field.as_ref())
                        .map(|f| f.owner),
                );
            }
            HirExprKindFor::FieldAccess(_, _, Some(field)) => self.ids.push(field.owner),
            HirExprKindFor::EnumVariant(_, _, _, Some(variant)) => {
                self.ids.push(variant.owner);
                self.constructed.push((variant.owner, variant.variant_id));
            }
            _ => {}
        }
        walk_expr(self, expr);
    }

    fn visit_pattern(&mut self, pattern: &HirPattern) {
        match pattern {
            HirPattern::Struct(_, id, _, fields) => {
                self.ids.extend(*id);
                self.ids.extend(
                    fields
                        .iter()
                        .filter_map(|field| field.field.as_ref())
                        .map(|f| f.owner),
                );
            }
            HirPattern::Enum(_, _, Some(variant), _) => self.ids.push(variant.owner),
            _ => {}
        }
        walk_pattern(self, pattern);
    }
}
