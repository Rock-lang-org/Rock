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
        let bodies = self
            .state
            .instances
            .records()
            .filter_map(|record| {
                self.state
                    .instances
                    .pre_mir_body(record.id)
                    .cloned()
                    .map(|body| (record.symbols.source_name.clone(), body))
            })
            .collect::<Vec<_>>();
        let method_ids = self
            .env
            .generic_impls
            .values()
            .chain(self.env.trait_impls.values().flat_map(|impls| impls.iter()))
            .flat_map(|imp| imp.methods.values().map(|method| method.id))
            .collect::<HashSet<_>>();

        for (owner, body) in bodies {
            self.validate_materialized_block(&owner, &body.body, &method_ids);
        }
    }

    fn validate_materialized_block(
        &mut self,
        owner: &str,
        block: &HirBlock,
        method_ids: &HashSet<DefId>,
    ) {
        for stmt in &block.stmts {
            match stmt {
                HirStmt::Let { value, .. }
                | HirStmt::Expr(value)
                | HirStmt::Return(Some(value))
                | HirStmt::Break(Some(value)) => {
                    self.validate_materialized_expr(owner, value, method_ids)
                }
                HirStmt::Return(None) | HirStmt::Break(None) | HirStmt::Continue => {}
            }
        }
    }

    fn validate_materialized_expr(
        &mut self,
        owner: &str,
        expr: &HirExpr,
        method_ids: &HashSet<DefId>,
    ) {
        match &expr.kind {
            HirExprKind::MethodCall(receiver, name, args, _, _target) => {
                self.validate_materialized_expr(owner, receiver, method_ids);
                for arg in args {
                    self.validate_materialized_expr(owner, arg, method_ids);
                }
                self.state.diagnostics.push(
                    crate::diagnostic::Diagnostic::for_internal(
                    format!(
                        "post-monomorphization body '{owner}' retains unmaterialized method call '{name}'"
                    ),
                    )
                    .with_code(DiagnosticCode::Mono),
                );
            }
            HirExprKind::Call(callee, args, target) => {
                self.validate_materialized_expr(owner, callee, method_ids);
                for arg in args {
                    self.validate_materialized_expr(owner, arg, method_ids);
                }
                let unresolved_static = matches!(target, Some(HirCallTarget::StaticMethod(_)));
                let method_def_target = match target {
                    Some(HirCallTarget::Function(id)) => method_ids.contains(id),
                    _ => false,
                };
                let unresolved_field_call =
                    matches!(&callee.kind, HirExprKind::FieldAccess(_, _, None));
                if unresolved_static || method_def_target || unresolved_field_call {
                    self.state.diagnostics.push(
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
                self.validate_materialized_expr(owner, carrier, method_ids);
                if !matches!(branch_target, Some(HirCallTarget::Instance(_)))
                    || !matches!(from_residual_target, HirCallTarget::Instance(_))
                {
                    self.state.diagnostics.push(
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
                    self.state.diagnostics.push(
                        crate::diagnostic::Diagnostic::new(
                            format!(
                                "type `{base_ty}` has no field `{field}` (required by '{owner}' instantiated with this type)"
                            ),
                            expr.span.clone(),
                        )
                        .with_code(DiagnosticCode::Type),
                    );
                }
                self.validate_materialized_expr(owner, base, method_ids)
            }
            HirExprKind::FieldAccess(base, _, _)
            | HirExprKind::TupleIndex(base, _)
            | HirExprKind::UnaryOp(_, base)
            | HirExprKind::Ref(_, base)
            | HirExprKind::Deref(base)
            | HirExprKind::Cast(base, _) => {
                self.validate_materialized_expr(owner, base, method_ids)
            }
            HirExprKind::ArrayLiteral(values) | HirExprKind::TupleLiteral(values) => {
                for value in values {
                    self.validate_materialized_expr(owner, value, method_ids);
                }
            }
            HirExprKind::ArrayRepeat(value, len) => {
                if !len.is_concrete() {
                    self.state.diagnostics.push(
                        crate::diagnostic::Diagnostic::for_internal(format!(
                            "post-monomorphization body '{owner}' retains array repeat length {len:?}"
                        ))
                        .with_code(DiagnosticCode::Mono),
                    );
                }
                self.validate_materialized_expr(owner, value, method_ids);
            }
            HirExprKind::StructLiteral(_, _, fields) => {
                for field in fields {
                    self.validate_materialized_expr(owner, &field.value, method_ids);
                }
            }
            HirExprKind::EnumVariant(_, _, args, _) | HirExprKind::Intrinsic { args, .. } => {
                for arg in args {
                    self.validate_materialized_expr(owner, arg, method_ids);
                }
            }
            HirExprKind::BinOp(_, left, right) | HirExprKind::Assign(left, right) => {
                self.validate_materialized_expr(owner, left, method_ids);
                self.validate_materialized_expr(owner, right, method_ids);
            }
            HirExprKind::If {
                condition,
                then_branch,
                else_branch,
            } => {
                self.validate_materialized_expr(owner, condition, method_ids);
                self.validate_materialized_block(owner, then_branch, method_ids);
                if let Some(else_branch) = else_branch {
                    self.validate_materialized_block(owner, else_branch, method_ids);
                }
            }
            HirExprKind::Match { scrutinee, arms } => {
                self.validate_materialized_expr(owner, scrutinee, method_ids);
                for arm in arms {
                    if let Some(guard) = &arm.guard {
                        self.validate_materialized_expr(owner, guard, method_ids);
                    }
                    self.validate_materialized_block(owner, &arm.body, method_ids);
                }
            }
            HirExprKind::While { condition, body } => {
                self.validate_materialized_expr(owner, condition, method_ids);
                self.validate_materialized_block(owner, body, method_ids);
            }
            HirExprKind::For { iter, body, .. } => {
                self.validate_materialized_expr(owner, iter, method_ids);
                self.validate_materialized_block(owner, body, method_ids);
            }
            HirExprKind::Lambda { body, .. }
            | HirExprKind::Block(body)
            | HirExprKind::Loop(body)
            | HirExprKind::UnsafeBlock(body) => {
                self.validate_materialized_block(owner, body, method_ids)
            }
            HirExprKind::ResolvedVar(reference) => {
                if matches!(reference.target, HirVarTarget::Function(id) if method_ids.contains(&id))
                {
                    self.state.diagnostics.push(
                        crate::diagnostic::Diagnostic::for_internal(format!(
                            "post-monomorphization body '{owner}' retains an unmaterialized static method value"
                        ))
                        .with_code(DiagnosticCode::Mono),
                    );
                }
            }
            HirExprKind::ConstParam(param) => {
                self.state.diagnostics.push(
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
