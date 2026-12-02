use std::collections::HashMap;

use super::hir_types::{
    HirBlock, HirCallTarget, HirExpr, HirExprKind, HirMatchArm, HirParam, HirPattern, HirStmt,
    HirStructLiteralField, HirStructPatternField,
};
use crate::diagnostic::{Diagnostic, DiagnosticCode};
use crate::ids::TypeId;
use crate::types::{ArrayLen, GenericParamId, Type};

use super::Monomorphizer;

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

    fn substitute_call_target_resolved(
        &mut self,
        target: &Option<HirCallTarget>,
        substitution: &HashMap<GenericParamId, Type>,
    ) -> Option<HirCallTarget> {
        match target {
            Some(HirCallTarget::StaticMethod(target)) => {
                let mut target = target.clone();
                target.owner_ty =
                    self.substitute_type_with_resolved(&target.owner_ty, substitution);
                target.method.for_each_type_mut(|ty| {
                    *ty = self.substitute_type_with_resolved(ty, substitution)
                });
                Some(HirCallTarget::StaticMethod(target))
            }
            other => other.clone(),
        }
    }

    fn substitute_required_call_target_resolved(
        &mut self,
        target: &HirCallTarget,
        substitution: &HashMap<GenericParamId, Type>,
    ) -> HirCallTarget {
        self.substitute_call_target_resolved(&Some(target.clone()), substitution)
            .expect("required accepted call authority must remain present")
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
        let stmts = block
            .stmts
            .iter()
            .map(|s| self.substitute_stmt_resolved(s, substitution))
            .collect();
        let ty = self.substitute_type_with_resolved(&block.ty, substitution);
        HirBlock { stmts, ty }
    }

    fn substitute_pattern_resolved(
        &mut self,
        pattern: &HirPattern,
        substitution: &HashMap<GenericParamId, Type>,
    ) -> HirPattern {
        match pattern {
            HirPattern::Tuple(patterns) => HirPattern::Tuple(
                patterns
                    .iter()
                    .map(|pattern| self.substitute_pattern_resolved(pattern, substitution))
                    .collect(),
            ),
            HirPattern::Struct(name, struct_id, type_args, field_patterns) => HirPattern::Struct(
                name.clone(),
                *struct_id,
                type_args
                    .iter()
                    .map(|ty| self.substitute_type_with_resolved(ty, substitution))
                    .collect(),
                field_patterns
                    .iter()
                    .map(|field| HirStructPatternField {
                        name: field.name.clone(),
                        field: field.field.clone(),
                        pattern: self.substitute_pattern_resolved(&field.pattern, substitution),
                    })
                    .collect(),
            ),
            HirPattern::Enum(enum_name, variant_name, location, patterns) => HirPattern::Enum(
                enum_name.clone(),
                variant_name.clone(),
                location.clone(),
                patterns
                    .iter()
                    .map(|pattern| self.substitute_pattern_resolved(pattern, substitution))
                    .collect(),
            ),
            HirPattern::Or(patterns) => HirPattern::Or(
                patterns
                    .iter()
                    .map(|pattern| self.substitute_pattern_resolved(pattern, substitution))
                    .collect(),
            ),
            HirPattern::Deref(inner) => HirPattern::Deref(Box::new(
                self.substitute_pattern_resolved(inner, substitution),
            )),
            HirPattern::Array {
                patterns,
                rest,
                irrefutable,
            } => HirPattern::Array {
                patterns: patterns
                    .iter()
                    .map(|pattern| self.substitute_pattern_resolved(pattern, substitution))
                    .collect(),
                rest: *rest,
                irrefutable: *irrefutable,
            },
            HirPattern::Wildcard | HirPattern::Binding { .. } | HirPattern::Literal(_) => {
                pattern.clone()
            }
        }
    }

    fn substitute_stmt_resolved(
        &mut self,
        stmt: &HirStmt,
        substitution: &HashMap<GenericParamId, Type>,
    ) -> HirStmt {
        match stmt {
            HirStmt::Let {
                name,
                local_id,
                ty,
                value,
                mutable,
            } => HirStmt::Let {
                name: name.clone(),
                local_id: *local_id,
                ty: self.substitute_type_with_resolved(ty, substitution),
                value: self.substitute_expr_resolved(value, substitution),
                mutable: *mutable,
            },
            HirStmt::Expr(expr) => HirStmt::Expr(self.substitute_expr_resolved(expr, substitution)),
            HirStmt::Return(Some(expr)) => {
                HirStmt::Return(Some(self.substitute_expr_resolved(expr, substitution)))
            }
            HirStmt::Break(Some(expr)) => {
                HirStmt::Break(Some(self.substitute_expr_resolved(expr, substitution)))
            }
            _ => stmt.clone(),
        }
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
        let ty = self.substitute_type_with_resolved(&expr.ty, substitution);

        let kind = match &expr.kind {
            HirExprKind::Var(name) => HirExprKind::Var(name.clone()),
            HirExprKind::ResolvedVar(reference) => HirExprKind::ResolvedVar(reference.clone()),
            HirExprKind::BinOp(op, lhs, rhs) => HirExprKind::BinOp(
                op.clone(),
                Box::new(self.substitute_expr_resolved(lhs, substitution)),
                Box::new(self.substitute_expr_resolved(rhs, substitution)),
            ),
            HirExprKind::UnaryOp(op, inner) => HirExprKind::UnaryOp(
                op.clone(),
                Box::new(self.substitute_expr_resolved(inner, substitution)),
            ),
            HirExprKind::Call(func, args, target) => HirExprKind::Call(
                Box::new(self.substitute_expr_resolved(func, substitution)),
                args.iter()
                    .map(|a| self.substitute_expr_resolved(a, substitution))
                    .collect(),
                self.substitute_call_target_resolved(target, substitution),
            ),
            HirExprKind::MethodCall(recv, method, args, mode, target) => {
                let mut target = target.clone();
                target.for_each_type_mut(|ty| {
                    *ty = self.substitute_type_with_resolved(ty, substitution)
                });

                HirExprKind::MethodCall(
                    Box::new(self.substitute_expr_resolved(recv, substitution)),
                    method.clone(),
                    args.iter()
                        .map(|a| self.substitute_expr_resolved(a, substitution))
                        .collect(),
                    *mode,
                    target,
                )
            }
            HirExprKind::Try {
                expr,
                branch_method,
                branch_target,
                branch_self_receiver,
                from_residual_target,
                output_ty,
                residual_ty,
                return_ty,
                control_flow_enum,
                break_variant,
                continue_variant,
            } => HirExprKind::Try {
                expr: Box::new(self.substitute_expr_resolved(expr, substitution)),
                branch_method: {
                    let mut target = branch_method.clone();
                    target.for_each_type_mut(|ty| {
                        *ty = self.substitute_type_with_resolved(ty, substitution)
                    });
                    target
                },
                branch_target: self.substitute_call_target_resolved(branch_target, substitution),
                branch_self_receiver: *branch_self_receiver,
                from_residual_target: self
                    .substitute_required_call_target_resolved(from_residual_target, substitution),
                output_ty: self.substitute_type_with_resolved(output_ty, substitution),
                residual_ty: self.substitute_type_with_resolved(residual_ty, substitution),
                return_ty: self.substitute_type_with_resolved(return_ty, substitution),
                control_flow_enum: *control_flow_enum,
                break_variant: break_variant.clone(),
                continue_variant: continue_variant.clone(),
            },
            HirExprKind::FieldAccess(inner, field, location) => {
                let new_inner = self.substitute_expr_resolved(inner, substitution);
                HirExprKind::FieldAccess(Box::new(new_inner), field.clone(), location.clone())
            }
            HirExprKind::TupleIndex(inner, idx) => HirExprKind::TupleIndex(
                Box::new(self.substitute_expr_resolved(inner, substitution)),
                *idx,
            ),
            HirExprKind::ArrayLiteral(elems) => HirExprKind::ArrayLiteral(
                elems
                    .iter()
                    .map(|e| self.substitute_expr_resolved(e, substitution))
                    .collect(),
            ),
            HirExprKind::ArrayRepeat(value, len) => {
                let len = match len {
                    ArrayLen::Param(param) => match substitution.get(param) {
                        Some(Type::ConstValue(n)) => ArrayLen::Value(*n),
                        // Still symbolic or unresolved: post-mono validation reports it.
                        _ => *len,
                    },
                    other => *other,
                };
                HirExprKind::ArrayRepeat(
                    Box::new(self.substitute_expr_resolved(value, substitution)),
                    len,
                )
            }
            HirExprKind::TupleLiteral(elems) => HirExprKind::TupleLiteral(
                elems
                    .iter()
                    .map(|e| self.substitute_expr_resolved(e, substitution))
                    .collect(),
            ),
            HirExprKind::StructLiteral(name, struct_id, fields) => HirExprKind::StructLiteral(
                name.clone(),
                *struct_id,
                fields
                    .iter()
                    .map(|field| HirStructLiteralField {
                        name: field.name.clone(),
                        value: self.substitute_expr_resolved(&field.value, substitution),
                        field: field.field.clone(),
                    })
                    .collect(),
            ),
            HirExprKind::EnumVariant(name1, name2, args, location) => HirExprKind::EnumVariant(
                name1.clone(),
                name2.clone(),
                args.iter()
                    .map(|e| self.substitute_expr_resolved(e, substitution))
                    .collect(),
                location.clone(),
            ),
            HirExprKind::If {
                condition,
                then_branch,
                else_branch,
            } => HirExprKind::If {
                condition: Box::new(self.substitute_expr_resolved(condition, substitution)),
                then_branch: self.substitute_block_resolved(then_branch, substitution),
                else_branch: else_branch
                    .as_ref()
                    .map(|e| self.substitute_block_resolved(e, substitution)),
            },
            HirExprKind::Match { scrutinee, arms } => HirExprKind::Match {
                scrutinee: Box::new(self.substitute_expr_resolved(scrutinee, substitution)),
                arms: arms
                    .iter()
                    .map(|arm| HirMatchArm {
                        pattern: self.substitute_pattern_resolved(&arm.pattern, substitution),
                        guard: arm
                            .guard
                            .as_ref()
                            .map(|g| self.substitute_expr_resolved(g, substitution)),
                        body: self.substitute_block_resolved(&arm.body, substitution),
                    })
                    .collect(),
            },
            HirExprKind::While { condition, body } => HirExprKind::While {
                condition: Box::new(self.substitute_expr_resolved(condition, substitution)),
                body: self.substitute_block_resolved(body, substitution),
            },
            HirExprKind::For {
                var,
                local_id,
                iter,
                body,
            } => HirExprKind::For {
                var: var.clone(),
                local_id: *local_id,
                iter: Box::new(self.substitute_expr_resolved(iter, substitution)),
                body: self.substitute_block_resolved(body, substitution),
            },
            HirExprKind::Loop(body) => {
                HirExprKind::Loop(self.substitute_block_resolved(body, substitution))
            }
            HirExprKind::Block(body) => {
                HirExprKind::Block(self.substitute_block_resolved(body, substitution))
            }
            HirExprKind::UnsafeBlock(body) => {
                HirExprKind::UnsafeBlock(self.substitute_block_resolved(body, substitution))
            }
            HirExprKind::Lambda {
                params,
                body,
                captures,
            } => {
                let new_params = params
                    .iter()
                    .map(|p| HirParam {
                        name: p.name.clone(),
                        local_id: p.local_id,
                        ty: self.substitute_type_with_resolved(&p.ty, substitution),
                        mutable: p.mutable,
                        is_ref: p.is_ref,
                    })
                    .collect();
                let new_captures = captures
                    .iter()
                    .map(|capture| crate::hir::HirClosureCapture {
                        name: capture.name.clone(),
                        local_id: capture.local_id,
                        kind: capture.kind,
                        mutable: capture.mutable,
                        ty: self.substitute_type_with_resolved(&capture.ty, substitution),
                    })
                    .collect();
                HirExprKind::Lambda {
                    params: new_params,
                    body: self.substitute_block_resolved(body, substitution),
                    captures: new_captures,
                }
            }
            HirExprKind::Ref(mutbl, inner) => HirExprKind::Ref(
                mutbl.clone(),
                Box::new(self.substitute_expr_resolved(inner, substitution)),
            ),
            HirExprKind::Deref(inner) => {
                HirExprKind::Deref(Box::new(self.substitute_expr_resolved(inner, substitution)))
            }
            HirExprKind::Cast(inner, ty) => HirExprKind::Cast(
                Box::new(self.substitute_expr_resolved(inner, substitution)),
                self.substitute_type_with_resolved(ty, substitution),
            ),
            HirExprKind::Assign(lhs, rhs) => HirExprKind::Assign(
                Box::new(self.substitute_expr_resolved(lhs, substitution)),
                Box::new(self.substitute_expr_resolved(rhs, substitution)),
            ),
            HirExprKind::Intrinsic { name, args } => HirExprKind::Intrinsic {
                name: name.clone(),
                args: args
                    .iter()
                    .map(|a| self.substitute_expr_resolved(a, substitution))
                    .collect(),
            },
            HirExprKind::ConstParam(param) => match substitution.get(param) {
                Some(Type::ConstValue(n)) => match i64::try_from(*n) {
                    Ok(value) => HirExprKind::IntLiteral(value),
                    Err(_) => {
                        self.diagnostics.push(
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
                        HirExprKind::IntLiteral(0)
                    }
                },
                // Still symbolic (another generic or inference variable):
                // kept for a later substitution round, and post-mono
                // validation reports it if it survives.
                Some(Type::Generic(_) | Type::TypeVar(_) | Type::Error) | None => expr.kind.clone(),
                Some(other) => {
                    self.diagnostics.push(
                        Diagnostic::for_internal(format!(
                            "const generic parameter {param:?} was substituted by non-const type {other:?}"
                        ))
                        .with_code(DiagnosticCode::Mono),
                    );
                    expr.kind.clone()
                }
            },
            _ => expr.kind.clone(),
        };
        HirExpr {
            kind,
            ty,
            span: expr.span.clone(),
        }
    }
}

#[cfg(test)]
mod tests;
