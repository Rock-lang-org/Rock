use crate::ast;
use crate::hir::*;
use crate::lower::Lowerer;
use crate::types::Type;

impl Lowerer {
    pub(crate) fn lower_loop(&mut self, loop_expr: &ast::Loop) -> HirExpr {
        match loop_expr {
            ast::Loop::While(cond, body, _) => {
                let condition = self.lower_expression(&cond.expression);
                let span = condition.span.clone();
                let _ = self.engine.unify(&condition.ty, &Type::Bool);

                self.push_scope();
                self.traversal.body.enter_loop(None, self.scope.depth() - 1);
                let body = self.lower_block(body);
                self.traversal.body.leave_loop();
                self.pop_scope();

                HirExpr {
                    ty: Type::Unit,
                    kind: HirExprKind::While {
                        condition: Box::new(condition),
                        body,
                    },
                    span: span.clone(),
                }
            }
            ast::Loop::For(pattern, iter_expr, body, _) => {
                let iter = self.lower_expression(iter_expr);
                let span = iter.span.clone();
                let destructures = Self::param_is_destructuring(pattern);
                let var_name = if destructures {
                    Self::destructured_param_name(pattern)
                } else {
                    self.extract_pattern_binding(pattern).0
                };

                let range_variant = match &iter.kind {
                    HirExprKind::EnumVariant(_, _, _, Some(location)) => self
                        .env
                        .language_items
                        .range
                        .as_ref()
                        .filter(|items| items.enum_id == location.owner)
                        .map(|items| {
                            (
                                location.variant_id == items.exclusive_variant_id,
                                location.variant_id == items.inclusive_variant_id,
                            )
                        }),
                    _ => None,
                };
                let elem_ty = if let Some((exclusive, inclusive)) = range_variant {
                    if !exclusive && !inclusive {
                        self.diagnostics.push_with_span(
                            "for loops currently require a bounded range".to_string(),
                            span.clone(),
                        );
                        return self.error_expression_at(span);
                    }
                    if self.env.language_items.fold.is_some() {
                        return self.lower_fold_loop(pattern, iter, body, span);
                    }
                    Type::I64
                } else {
                    match self.engine.resolve(&iter.ty) {
                        Type::Array(element, _) | Type::Slice(element) => *element,
                        _ => {
                            return self.lower_fold_loop(pattern, iter, body, span);
                        }
                    }
                };

                self.push_scope();
                let local_id = self.fresh_local_id();
                if let (Some(owner), Some(span)) = (
                    self.current_body_def_id(),
                    Self::pattern_binding_span(pattern),
                ) {
                    self.source_map.insert_local_in_scope(
                        owner,
                        local_id,
                        span,
                        self.traversal.body.current_source_scope(),
                    );
                }
                self.scope
                    .define_local(var_name.clone(), elem_ty, false, local_id);
                self.traversal.body.enter_loop(None, self.scope.depth() - 1);
                let prelude = self.param_destructuring_prelude(std::slice::from_ref(pattern));
                let mut body = self.lower_block(body);
                body.stmts.splice(0..0, prelude);
                self.traversal.body.leave_loop();
                self.pop_scope();

                HirExpr {
                    ty: Type::Unit,
                    kind: HirExprKind::For {
                        var: var_name,
                        local_id,
                        iter: Box::new(iter),
                        body,
                    },
                    span,
                }
            }
            ast::Loop::Loop(body, span) => {
                self.push_scope();
                self.traversal.body.enter_loop(None, self.scope.depth() - 1);
                let body = self.lower_block(body);
                self.traversal.body.leave_loop();
                self.pop_scope();
                HirExpr {
                    ty: Type::Unit,
                    kind: HirExprKind::Loop(body),
                    span: span.clone(),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
