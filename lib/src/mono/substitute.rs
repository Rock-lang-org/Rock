use std::collections::HashMap;

use super::hir_types::{HirBlock, HirExpr, HirExprKind};
use crate::diagnostic::{Diagnostic, DiagnosticCode};
use crate::hir::visit::{walk_expr_mut, HirMutVisitor};
use crate::hir::AcceptedHir;
use crate::ids::TypeId;
use crate::types::{ArrayLen, GenericParamId, Type};

use super::Monomorphizer;

struct MonoTypeSubstituter<'a> {
    mono: &'a mut Monomorphizer,
    substitution: &'a HashMap<GenericParamId, Type>,
}

impl HirMutVisitor<AcceptedHir> for MonoTypeSubstituter<'_> {
    fn visit_type_mut(&mut self, ty: &mut Type) {
        *ty = self
            .mono
            .substitute_type_with_resolved(ty, self.substitution);
    }

    fn visit_expr_mut(&mut self, expr: &mut HirExpr) {
        match &mut expr.kind {
            HirExprKind::ArrayRepeat(_, len) => {
                if let ArrayLen::Param(param) = len {
                    if let Some(Type::ConstValue(n)) = self.substitution.get(param) {
                        *len = ArrayLen::Value(*n);
                    }
                }
            }
            HirExprKind::ConstParam(param) => match self.substitution.get(param) {
                Some(Type::ConstValue(n)) => match i64::try_from(*n) {
                    Ok(value) => expr.kind = HirExprKind::IntLiteral(value),
                    Err(_) => {
                        self.mono.state.diagnostics.push(
                            Diagnostic::new(
                                format!(
                                    "const generic value {n} does not fit in a signed 64-bit integer"
                                ),
                                expr.span.clone(),
                            )
                            .with_code(DiagnosticCode::Mono),
                        );
                        // Compilation fails on the diagnostic above; the
                        // placeholder only keeps the body well formed.
                        expr.kind = HirExprKind::IntLiteral(0);
                    }
                },
                // Still symbolic (another generic or inference variable):
                // kept for a later substitution round, and post-mono
                // validation reports it if it survives.
                Some(Type::Generic(_) | Type::TypeVar(_) | Type::Error) | None => {}
                Some(other) => {
                    self.mono.state.diagnostics.push(
                        Diagnostic::for_internal(format!(
                            "const generic parameter {param:?} was substituted by non-const type {other:?}"
                        ))
                        .with_code(DiagnosticCode::Mono),
                    );
                }
            },
            _ => {}
        }
        walk_expr_mut(self, expr);
    }
}

impl Monomorphizer {
    /// Materializes a `GenericParamId -> TypeId` substitution map into
    /// `GenericParamId -> Type` once so recursive HIR substitution avoids
    /// rebuilding a map on every visited node.
    pub(super) fn resolve_type_substitution(
        &self,
        substitution: &HashMap<GenericParamId, TypeId>,
    ) -> HashMap<GenericParamId, Type> {
        substitution
            .iter()
            .map(|(param, ty)| (*param, self.type_for(*ty)))
            .collect()
    }

    /// Substitute generic types in a Type using an already-resolved substitution map.
    pub(super) fn substitute_type_with_resolved(
        &mut self,
        ty: &Type,
        substitution: &HashMap<GenericParamId, Type>,
    ) -> Type {
        self.normalize_type(&ty.substitute_generics(substitution))
    }

    /// Substitute generic types in a Type using a `TypeId`-backed substitution map.
    #[cfg_attr(not(test), allow(dead_code))]
    pub(super) fn substitute_type_with_map(
        &mut self,
        ty: &Type,
        substitution: &HashMap<GenericParamId, TypeId>,
    ) -> Type {
        let resolved = self.resolve_type_substitution(substitution);
        self.substitute_type_with_resolved(ty, &resolved)
    }

    pub(super) fn substitute_block(
        &mut self,
        block: &HirBlock,
        substitution: &HashMap<GenericParamId, TypeId>,
    ) -> HirBlock {
        let resolved = self.resolve_type_substitution(substitution);
        self.substitute_block_resolved(block, &resolved)
    }

    pub(super) fn substitute_block_resolved(
        &mut self,
        block: &HirBlock,
        substitution: &HashMap<GenericParamId, Type>,
    ) -> HirBlock {
        let mut cloned = block.clone();
        MonoTypeSubstituter {
            mono: self,
            substitution,
        }
        .visit_block_mut(&mut cloned);
        cloned
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub(super) fn substitute_expr(
        &mut self,
        expr: &HirExpr,
        substitution: &HashMap<GenericParamId, TypeId>,
    ) -> HirExpr {
        let resolved = self.resolve_type_substitution(substitution);
        self.substitute_expr_resolved(expr, &resolved)
    }

    pub(super) fn substitute_expr_resolved(
        &mut self,
        expr: &HirExpr,
        substitution: &HashMap<GenericParamId, Type>,
    ) -> HirExpr {
        let mut cloned = expr.clone();
        MonoTypeSubstituter {
            mono: self,
            substitution,
        }
        .visit_expr_mut(&mut cloned);
        cloned
    }
}

#[cfg(test)]
mod tests;
