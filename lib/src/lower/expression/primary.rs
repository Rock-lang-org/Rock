//! Primary expression and operand lowering.

use super::operand::ExprUse;
use crate::ast;
use crate::hir::*;
use crate::lower::Lowerer;
use crate::types::Type;

impl Lowerer {
    pub(crate) fn lower_primary_expr(&mut self, primary: &ast::PrimaryExpr) -> HirExpr {
        self.lower_primary_expr_with_use(primary, ExprUse::Value)
    }

    pub(crate) fn lower_primary_expr_with_use(
        &mut self,
        primary: &ast::PrimaryExpr,
        use_kind: ExprUse,
    ) -> HirExpr {
        self.lower_primary_expr_with_context(primary, use_kind, false)
    }

    pub(super) fn lower_primary_expr_with_context(
        &mut self,
        primary: &ast::PrimaryExpr,
        use_kind: ExprUse,
        parenthesized: bool,
    ) -> HirExpr {
        if let Some(lambda) = Self::desugar_call_holes(primary) {
            return self.lower_lambda(&lambda);
        }
        if let Some(rewritten) = self.variant_payload_call(primary) {
            return self.lower_primary_expr_with_context(&rewritten, use_kind, parenthesized);
        }

        let mut result = if use_kind == ExprUse::Value {
            self.lower_operand(&primary.operand)
        } else {
            self.lower_operand_with_use(&primary.operand, use_kind)
        };
        // A directly applied variant stays on the construction path; without
        // arguments its positional payload is a first-class constructor.
        if use_kind == ExprUse::Value
            && !matches!(
                primary
                    .secondaries
                    .as_ref()
                    .and_then(|secondaries| secondaries.first()),
                Some(ast::SecondaryExpr::Arguments(_))
            )
        {
            result = self.enum_constructor_value(result, Self::bare_variant_path(&primary.operand));
        }

        // Apply type annotation if present
        if let Some(ann) = &primary.type_annotation {
            self.source_map.record_type_annotation(ann.span());
            let ann_ty = self.lower_annotation_type(ann);
            let expected = self.engine.resolve(&ann_ty);
            self.check_numeric_literal(&mut result, &expected);
            if let Err(e) = self.engine.unify(&result.ty, &ann_ty) {
                self.diagnostics.push_type_with_span(
                    format!("Type annotation mismatch: {}", e.render(&self.engine)),
                    ann.span(),
                );
            }
            result.ty = ann_ty;
        }

        // Apply secondaries (function calls, field access, indexing)
        if let Some(secondaries) = &primary.secondaries {
            for (index, secondary) in secondaries.iter().enumerate() {
                if let (
                    0,
                    ast::SecondaryExpr::Arguments(args),
                    HirExprKind::EnumVariant(_, _, payload, _),
                ) = (index, secondary, &result.kind)
                {
                    if let (true, Some(path)) = (
                        payload.is_empty(),
                        Self::bare_variant_path(&primary.operand),
                    ) {
                        result = self.apply_variant_arguments(
                            result,
                            args,
                            path,
                            parenthesized && secondaries.len() == 1,
                        );
                        continue;
                    }
                }
                let secondary_use = if use_kind == ExprUse::AssignmentPlace
                    && secondaries[index..].iter().all(|secondary| {
                        matches!(
                            secondary,
                            ast::SecondaryExpr::Dot(_) | ast::SecondaryExpr::Indice(_)
                        )
                    }) {
                    ExprUse::AssignmentPlace
                } else {
                    ExprUse::Value
                };
                let method_as_value = matches!(secondary, ast::SecondaryExpr::Dot(_))
                    && secondary_use == ExprUse::Value
                    && !matches!(
                        secondaries.get(index + 1),
                        Some(ast::SecondaryExpr::Arguments(_))
                    );
                result = self.apply_secondary(result, secondary, secondary_use, method_as_value);
            }
        }

        result
    }

    fn bare_variant_path(operand: &ast::Operand) -> Option<&[ast::IdentOrType]> {
        match operand {
            ast::Operand::Ident(path) => Some(&path.path),
            ast::Operand::Instance(instance) if instance.fields.is_empty() => {
                Some(&instance.name.path)
            }
            ast::Operand::Expression(expr) => match expr.as_ref() {
                ast::Expression::UnaryExpr(ast::UnaryExpr::PrimaryExpr(primary))
                    if primary.secondaries.is_none() && primary.type_annotation.is_none() =>
                {
                    Self::bare_variant_path(&primary.operand)
                }
                _ => None,
            },
            _ => None,
        }
    }

    fn desugar_call_holes(primary: &ast::PrimaryExpr) -> Option<ast::LambdaDecl> {
        let mut rewritten = primary.clone();
        let mut parameters = Vec::new();

        for secondary in rewritten.secondaries.iter_mut().flatten() {
            let ast::SecondaryExpr::Arguments(arguments) = secondary else {
                continue;
            };

            for argument in arguments {
                let Some(span) = Self::call_hole_span(&argument.arg).cloned() else {
                    continue;
                };
                let name = format!("<call-hole-{}>", parameters.len());
                let ident = ast::Ident {
                    name: name.clone(),
                    span: span.clone(),
                };

                parameters.push(ast::Pattern {
                    binding: None,
                    kind: ast::PatternKind::Ident(ast::IdentPattern {
                        name: ident.clone(),
                        mut_: false,
                    }),
                });
                argument.arg =
                    ast::Expression::UnaryExpr(ast::UnaryExpr::PrimaryExpr(ast::PrimaryExpr {
                        operand: ast::Operand::Ident(ast::IdentifierPath {
                            path: vec![ast::IdentOrType::Ident(ident)],
                        }),
                        secondaries: None,
                        type_annotation: None,
                    }));
            }
        }

        if parameters.is_empty() {
            return None;
        }

        let span = parameters
            .first()
            .and_then(Self::pattern_binding_span)
            .expect("call-hole lambda has a generated parameter span");
        Some(ast::LambdaDecl {
            parameters,
            body: ast::Block {
                statements: vec![ast::Statement::Expression(ast::Expression::UnaryExpr(
                    ast::UnaryExpr::PrimaryExpr(rewritten),
                ))],
            },
            arrow_kind: ast::LambdaArrowKind::Normal,
            span,
        })
    }

    /// Capitalized payloads parse as type arguments: `Some Off` and
    /// `Result::Ok Box`. For a resolved variant, rewrite those arguments
    /// to a constructor call so each payload is lowered as a value.
    fn variant_payload_call(&self, primary: &ast::PrimaryExpr) -> Option<ast::PrimaryExpr> {
        let ast::Operand::Instance(instance) = &primary.operand else {
            return None;
        };
        let (ast::IdentOrType::Type(ast::ParseType::Application(application)), prefix) =
            instance.name.path.split_last()?
        else {
            return None;
        };
        if !instance.fields.is_empty() {
            return None;
        }
        let mut path = prefix.to_vec();
        match application.constructor.as_ref() {
            ast::ParseType::Type(head) if head.generics.is_empty() => {
                path.push(ast::IdentOrType::Type(ast::ParseType::Type(head.clone())));
            }
            ast::ParseType::Associated { base, member } if base.generics.is_empty() => {
                path.push(ast::IdentOrType::Type(ast::ParseType::Type(base.clone())));
                path.push(ast::IdentOrType::Ident(member.clone()));
            }
            _ => return None,
        }
        crate::lower::resolution::LowerResolutionContext::new(self)
            .resolve_enum_variant_path(&crate::lower::path_names(&path))?;
        let arguments = application
            .args
            .iter()
            .map(|arg| {
                let path = match arg {
                    ast::ParseType::Type(_) | ast::ParseType::Application(_) => {
                        vec![ast::IdentOrType::Type(arg.clone())]
                    }
                    ast::ParseType::Associated { base, member } => vec![
                        ast::IdentOrType::Type(ast::ParseType::Type(base.clone())),
                        ast::IdentOrType::Type(ast::ParseType::Type(ast::ParseTypeInner {
                            name: member.name.clone(),
                            generics: Vec::new(),
                            span: member.span.clone(),
                        })),
                    ],
                    _ => return None,
                };
                Some({
                    ast::Argument {
                        arg: ast::Expression::UnaryExpr(ast::UnaryExpr::PrimaryExpr(
                            ast::PrimaryExpr {
                                operand: ast::Operand::Instance(ast::Instance {
                                    name: ast::TypePath { path },
                                    fields: Default::default(),
                                }),
                                secondaries: None,
                                type_annotation: None,
                            },
                        )),
                    }
                })
            })
            .collect::<Option<Vec<_>>>()?;
        let mut rewritten = primary.clone();
        rewritten.operand = ast::Operand::Instance(ast::Instance {
            name: ast::TypePath { path },
            fields: Default::default(),
        });
        let mut secondaries = vec![ast::SecondaryExpr::Arguments(arguments)];
        secondaries.extend(primary.secondaries.iter().flatten().cloned());
        rewritten.secondaries = Some(secondaries);
        Some(rewritten)
    }

    fn call_hole_span(expression: &ast::Expression) -> Option<&crate::lexer::Span> {
        let ast::Expression::UnaryExpr(ast::UnaryExpr::PrimaryExpr(primary)) = expression else {
            return None;
        };
        if primary.secondaries.is_some() || primary.type_annotation.is_some() {
            return None;
        }
        match &primary.operand {
            ast::Operand::CallHole(span) => Some(span),
            _ => None,
        }
    }

    pub(crate) fn lower_operand(&mut self, operand: &ast::Operand) -> HirExpr {
        self.lower_operand_with_use(operand, ExprUse::Value)
    }

    fn lower_operand_with_use(&mut self, operand: &ast::Operand, use_kind: ExprUse) -> HirExpr {
        match operand {
            ast::Operand::Literal(lit) => self.lower_literal(lit),
            ast::Operand::Ident(path) => self.lower_identifier_path(path),
            ast::Operand::CallHole(span) => {
                self.diagnostics.push_with_span(
                    "Call hole '_' is only allowed as a complete function-call argument"
                        .to_string(),
                    span.clone(),
                );
                self.error_expression_at(span.clone())
            }
            ast::Operand::SelfIdent(ident) => {
                let self_ty = self
                    .scope
                    .lookup("self")
                    .map(|binding| binding.ty.clone())
                    .unwrap_or(Type::Error);
                let self_var = HirExpr {
                    ty: self_ty.clone(),
                    kind: HirExprKind::Var("self".to_string()),
                    span: ident.span.clone(),
                };

                if ident.name == "self" {
                    return self_var;
                }

                // @field -> self.field
                let mut field_ty = self.engine.fresh_type_var_at(ident.span.clone());
                let resolved_self = self.engine.resolve(&self_ty);
                let (base_expr, base_ty) = if let Type::Reference { inner, .. } = &resolved_self {
                    let deref_expr = HirExpr {
                        ty: inner.as_ref().clone(),
                        kind: HirExprKind::Deref(Box::new(self_var)),
                        span: ident.span.clone(),
                    };
                    (deref_expr, self.engine.resolve(inner.as_ref()))
                } else {
                    (self_var, resolved_self)
                };

                if let Type::Struct {
                    id,
                    args: ref type_args,
                } = base_ty
                {
                    if let Some(hir_struct) = self.items.structure(id) {
                        let substitution = crate::selection::generic_substitution_for_owner(
                            &hir_struct.generic_params,
                            type_args,
                        );
                        field_ty = hir_struct
                            .fields
                            .iter()
                            .find(|field| field.name == ident.name)
                            .map(|field| field.ty.substitute_generics(&substitution))
                            .unwrap_or(Type::Error);
                    }
                }
                let field = if let Type::Struct { id, .. } = base_ty {
                    self.items.structure(id).and_then(|hir_struct| {
                        hir_struct
                            .fields
                            .iter()
                            .find(|field| field.name == ident.name)
                            .map(|field| HirFieldLocation {
                                owner: hir_struct.id,
                                field_id: field.id,
                                name: ident.name.clone(),
                            })
                    })
                } else {
                    None
                };
                if let Some(field) = field.as_ref() {
                    self.record_source_reference(
                        ident.span.clone(),
                        crate::source_map::SourceSymbol::Field {
                            owner: field.owner,
                            field: field.field_id,
                        },
                    );
                }
                HirExpr {
                    ty: field_ty,
                    kind: HirExprKind::FieldAccess(Box::new(base_expr), ident.name.clone(), field),
                    span: ident.span.clone(),
                }
            }
            ast::Operand::Instance(inst) => self.lower_instance(inst),
            ast::Operand::LambdaDecl(lambda) => self.lower_lambda(lambda),
            ast::Operand::Tuple(tuple) => self.lower_tuple(tuple),
            ast::Operand::If(if_expr) => self.lower_if(if_expr),
            ast::Operand::Match(match_expr) => self.lower_match(match_expr),
            ast::Operand::Loop(loop_expr) => self.lower_loop(loop_expr),
            ast::Operand::Expression(expr) => {
                self.lower_expression_with_context(expr, use_kind, true)
            }
            ast::Operand::Unsafe(block, span) => {
                let body = self.with_unsafe(|s| s.lower_block(block));
                let ty = body.ty.clone();
                HirExpr {
                    ty,
                    kind: HirExprKind::UnsafeBlock(body),
                    span: span.clone(),
                }
            }
            ast::Operand::MacroInvoc(invocation) => {
                // Expansion replaces every macro call it can resolve, so one
                // reaching lowering names an unknown macro.
                self.diagnostics.push_type_with_span(
                    format!("Unknown macro '%{}'", invocation.name.name),
                    invocation.name.span.clone(),
                );
                self.error_expression_at(invocation.name.span.clone())
            }
            ast::Operand::NativeOperator(op) => {
                let ty = if crate::lower::intrinsics::is_intrinsic_name(&op.name) {
                    self.engine.fresh_type_var_at(op.span.clone())
                } else {
                    self.diagnostics.push_type_with_span(
                        format!("Unknown intrinsic '~{}'", op.name),
                        op.span.clone(),
                    );
                    Type::Error
                };
                HirExpr {
                    ty,
                    kind: HirExprKind::Var(op.name.clone()),
                    span: op.span.clone(),
                }
            }
        }
    }
}
