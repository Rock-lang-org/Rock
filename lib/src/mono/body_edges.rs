use std::collections::HashSet;

use crate::diagnostic::DiagnosticCode;
use crate::ids::DefId;

use super::hir_types::{HirBlock, HirCallTarget, HirExpr, HirExprKind, HirStmt, HirVarTarget};
use super::Monomorphizer;

impl Monomorphizer {
    pub(super) fn materialize_registered_body_edges(&mut self) {
        while let Some(instance_id) = self.state.instances.next_pending_body() {
            let Some(mut body) = self.state.instances.pre_mir_body(instance_id).cloned() else {
                continue;
            };
            let original_id = body.id;
            // Specialized payload ids are not source owners. Keep local spans
            // tied to the definition identified by the instance origin.
            if let Some(record) = self.state.instances.record(instance_id) {
                body.id = match record.origin {
                    super::InstanceOrigin::Function(id) => id,
                    super::InstanceOrigin::ImplMethod { method, .. }
                    | super::InstanceOrigin::TraitDefault { method, .. } => method,
                };
            }
            let mut processed_body = self.process_function(body);
            processed_body.id = original_id;
            self.state
                .instances
                .replace_pre_mir_body(instance_id, processed_body);
        }
    }

    pub(super) fn validate_materialized_body_edges(&mut self) {
        let method_ids = self
            .env
            .generic_impls
            .values()
            .chain(self.env.trait_impls.values().flat_map(|impls| impls.iter()))
            .flat_map(|imp| imp.methods.values().map(|method| method.id))
            .collect::<HashSet<_>>();

        let mut diagnostics = Vec::new();
        for record in self.state.instances.records() {
            let Some(body) = self.state.instances.pre_mir_body(record.id) else {
                continue;
            };
            Self::validate_materialized_block(
                &record.symbols.source_name,
                &body.body,
                &method_ids,
                &mut diagnostics,
            );
        }
        for diagnostic in diagnostics {
            self.state.diagnostics.push(diagnostic);
        }
    }

    fn validate_materialized_block(
        owner: &str,
        block: &HirBlock,
        method_ids: &HashSet<DefId>,
        diagnostics: &mut Vec<crate::diagnostic::Diagnostic>,
    ) {
        for stmt in &block.stmts {
            match stmt {
                HirStmt::Let { value, .. }
                | HirStmt::Expr(value)
                | HirStmt::Return(Some(value))
                | HirStmt::Break(Some(value)) => {
                    Self::validate_materialized_expr(owner, value, method_ids, diagnostics)
                }
                HirStmt::Return(None) | HirStmt::Break(None) | HirStmt::Continue => {}
            }
        }
    }

    fn validate_materialized_expr(
        owner: &str,
        expr: &HirExpr,
        method_ids: &HashSet<DefId>,
        diagnostics: &mut Vec<crate::diagnostic::Diagnostic>,
    ) {
        match &expr.kind {
            HirExprKind::MethodCall(receiver, name, args, _, _target) => {
                Self::validate_materialized_expr(owner, receiver, method_ids, diagnostics);
                for arg in args {
                    Self::validate_materialized_expr(owner, arg, method_ids, diagnostics);
                }
                diagnostics.push(
                    crate::diagnostic::Diagnostic::for_internal(
                    format!(
                        "post-monomorphization body '{owner}' retains unmaterialized method call '{name}'"
                    ),
                    )
                    .with_code(DiagnosticCode::Mono),
                );
            }
            HirExprKind::Call(callee, args, target) => {
                Self::validate_materialized_expr(owner, callee, method_ids, diagnostics);
                for arg in args {
                    Self::validate_materialized_expr(owner, arg, method_ids, diagnostics);
                }
                let unresolved_static = matches!(target, Some(HirCallTarget::StaticMethod(_)));
                let method_def_target = match target {
                    Some(HirCallTarget::Function(id)) => method_ids.contains(id),
                    _ => false,
                };
                let unresolved_field_call =
                    matches!(&callee.kind, HirExprKind::FieldAccess(_, _, None));
                if unresolved_static || method_def_target || unresolved_field_call {
                    diagnostics.push(
                        crate::diagnostic::Diagnostic::for_internal(format!(
                            "post-monomorphization body '{owner}' retains an unmaterialized method call edge"
                        ))
                        .with_code(DiagnosticCode::Mono),
                    );
                }
            }
            HirExprKind::Try {
                expr: carrier,
                branch_target,
                from_residual_target,
                ..
            } => {
                Self::validate_materialized_expr(owner, carrier, method_ids, diagnostics);
                if !matches!(branch_target, Some(HirCallTarget::Instance(_)))
                    || !matches!(from_residual_target, HirCallTarget::Instance(_))
                {
                    diagnostics.push(
                        crate::diagnostic::Diagnostic::for_internal(format!(
                            "post-monomorphization body '{owner}' retains an unmaterialized Try call edge"
                        ))
                        .with_code(DiagnosticCode::Mono),
                    );
                }
            }
            HirExprKind::FieldAccess(base, field, Some(location)) => {
                // Inference fixes the field's struct; an inferred generic body
                // instantiated with another type (callers disagreeing) must fail
                // here as a type error rather than as an invalid MIR projection.
                let mut base_ty = &base.ty;
                while let crate::types::Type::Reference { inner, .. } = base_ty {
                    base_ty = inner;
                }
                if !matches!(base_ty, crate::types::Type::Struct { id, .. } if *id == location.owner)
                {
                    diagnostics.push(
                        crate::diagnostic::Diagnostic::new(
                            format!(
                                "type `{base_ty}` has no field `{field}` (required by '{owner}' instantiated with this type)"
                            ),
                            expr.span.clone(),
                        )
                        .with_code(DiagnosticCode::Type),
                    );
                }
                Self::validate_materialized_expr(owner, base, method_ids, diagnostics)
            }
            HirExprKind::FieldAccess(base, _, _)
            | HirExprKind::TupleIndex(base, _)
            | HirExprKind::UnaryOp(_, base)
            | HirExprKind::Ref(_, base)
            | HirExprKind::Deref(base)
            | HirExprKind::Cast(base, _) => {
                Self::validate_materialized_expr(owner, base, method_ids, diagnostics)
            }
            HirExprKind::ArrayLiteral(values) | HirExprKind::TupleLiteral(values) => {
                for value in values {
                    Self::validate_materialized_expr(owner, value, method_ids, diagnostics);
                }
            }
            HirExprKind::ArrayRepeat(value, len) => {
                if !len.is_concrete() {
                    diagnostics.push(
                        crate::diagnostic::Diagnostic::for_internal(format!(
                            "post-monomorphization body '{owner}' retains array repeat length {len:?}"
                        ))
                        .with_code(DiagnosticCode::Mono),
                    );
                }
                Self::validate_materialized_expr(owner, value, method_ids, diagnostics);
            }
            HirExprKind::StructLiteral(_, _, fields) => {
                for field in fields {
                    Self::validate_materialized_expr(owner, &field.value, method_ids, diagnostics);
                }
            }
            HirExprKind::EnumVariant(_, _, args, _) | HirExprKind::Intrinsic { args, .. } => {
                for arg in args {
                    Self::validate_materialized_expr(owner, arg, method_ids, diagnostics);
                }
            }
            HirExprKind::BinOp(_, left, right) | HirExprKind::Assign(left, right) => {
                Self::validate_materialized_expr(owner, left, method_ids, diagnostics);
                Self::validate_materialized_expr(owner, right, method_ids, diagnostics);
            }
            HirExprKind::If {
                condition,
                then_branch,
                else_branch,
            } => {
                Self::validate_materialized_expr(owner, condition, method_ids, diagnostics);
                Self::validate_materialized_block(owner, then_branch, method_ids, diagnostics);
                if let Some(else_branch) = else_branch {
                    Self::validate_materialized_block(owner, else_branch, method_ids, diagnostics);
                }
            }
            HirExprKind::Match { scrutinee, arms } => {
                Self::validate_materialized_expr(owner, scrutinee, method_ids, diagnostics);
                for arm in arms {
                    if let Some(guard) = &arm.guard {
                        Self::validate_materialized_expr(owner, guard, method_ids, diagnostics);
                    }
                    Self::validate_materialized_block(owner, &arm.body, method_ids, diagnostics);
                }
            }
            HirExprKind::While { condition, body } => {
                Self::validate_materialized_expr(owner, condition, method_ids, diagnostics);
                Self::validate_materialized_block(owner, body, method_ids, diagnostics);
            }
            HirExprKind::For { iter, body, .. } => {
                Self::validate_materialized_expr(owner, iter, method_ids, diagnostics);
                Self::validate_materialized_block(owner, body, method_ids, diagnostics);
            }
            HirExprKind::Lambda { body, .. }
            | HirExprKind::Block(body)
            | HirExprKind::Loop(body)
            | HirExprKind::UnsafeBlock(body) => {
                Self::validate_materialized_block(owner, body, method_ids, diagnostics)
            }
            HirExprKind::ResolvedVar(reference) => {
                if matches!(reference.target, HirVarTarget::Function(id) if method_ids.contains(&id))
                {
                    diagnostics.push(
                        crate::diagnostic::Diagnostic::for_internal(format!(
                            "post-monomorphization body '{owner}' retains an unmaterialized static method value"
                        ))
                        .with_code(DiagnosticCode::Mono),
                    );
                }
            }
            HirExprKind::Const(_) => {}
            HirExprKind::ConstParam(param) => {
                diagnostics.push(
                    crate::diagnostic::Diagnostic::for_internal(format!(
                        "post-monomorphization body '{owner}' retains const generic parameter {param:?}"
                    ))
                    .with_code(DiagnosticCode::Mono),
                );
            }
            HirExprKind::IntLiteral(_)
            | HirExprKind::FloatLiteral(_)
            | HirExprKind::BoolLiteral(_)
            | HirExprKind::StringLiteral(_)
            | HirExprKind::CharLiteral(_)
            | HirExprKind::Unit
            | HirExprKind::Var(_) => {}
        }
    }
}
