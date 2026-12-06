//! Positional enum constructors used as function values.

use crate::ast;
use crate::hir::{
    HirBlock, HirExpr, HirExprKind, HirParam, HirStmt, HirVarRef, HirVarTarget, HirVariantFields,
};
use crate::lexer::Span;
use crate::lower::Lowerer;
use crate::types::{FunctionSafety, Type};

impl Lowerer {
    pub(crate) fn enum_constructor_value(
        &mut self,
        mut expr: HirExpr,
        path: Option<&[ast::IdentOrType]>,
    ) -> HirExpr {
        let HirExprKind::EnumVariant(_, _, args, Some(location)) = &expr.kind else {
            return expr;
        };
        if !args.is_empty() {
            return expr;
        }
        let Type::Enum {
            args: type_args, ..
        } = &expr.ty
        else {
            return expr;
        };
        let Some(enumeration) = self.items.enumeration(location.owner) else {
            return expr;
        };
        let Some(variant) = enumeration
            .variants
            .iter()
            .find(|variant| variant.id == location.variant_id)
        else {
            return expr;
        };
        let fields = match &variant.fields {
            HirVariantFields::Positional(fields) => fields,
            HirVariantFields::Named(fields) if !fields.is_empty() => {
                if let Some(path) = path {
                    return self.report_variant_arity(path, fields.len(), 0, expr.span, false);
                }
                return expr;
            }
            _ => return expr,
        };
        if fields.is_empty() {
            return expr;
        }
        let substitution = crate::selection::generic_substitution_for_owner(
            &enumeration.generic_params,
            type_args,
        );
        let param_types = fields
            .iter()
            .map(|ty| ty.substitute_generics(&substitution))
            .collect::<Vec<_>>();
        let params = param_types
            .iter()
            .enumerate()
            .map(|(index, ty)| HirParam {
                name: format!("<variant-arg-{index}>"),
                local_id: self.fresh_local_id(),
                ty: ty.clone(),
                mutable: false,
                is_ref: false,
            })
            .collect::<Vec<_>>();
        let span = expr.span.clone();
        if let HirExprKind::EnumVariant(_, _, args, _) = &mut expr.kind {
            *args = params
                .iter()
                .map(|param| HirExpr {
                    ty: param.ty.clone(),
                    kind: HirExprKind::ResolvedVar(HirVarRef {
                        name: param.name.clone(),
                        target: HirVarTarget::Local(param.local_id),
                    }),
                    span: span.clone(),
                })
                .collect();
        }
        let ret = expr.ty.clone();
        HirExpr {
            ty: Self::lambda_function_type(param_types, ret.clone(), FunctionSafety::Safe, &[]),
            kind: HirExprKind::Lambda {
                params,
                body: HirBlock {
                    ty: ret,
                    stmts: vec![HirStmt::Expr(expr)],
                },
                captures: Vec::new(),
            },
            span,
        }
    }

    pub(crate) fn report_variant_arity(
        &mut self,
        path: &[ast::IdentOrType],
        expected: usize,
        supplied: usize,
        span: Span,
        parenthesized: bool,
    ) -> HirExpr {
        let name = crate::lower::path_names(path).join("::");
        let noun = if expected == 1 { "value" } else { "values" };
        let verb = if supplied == 1 { "was" } else { "were" };
        let message =
            format!("variant `{name}` takes {expected} {noun} but {supplied} {verb} supplied");
        if parenthesized && expected > 0 && supplied > expected {
            self.diagnostics.push_type_with_help(
                message,
                span.clone(),
                "a call takes every comma-separated argument after it; to build a tuple, \
                 put parentheses around the variant call before the separating comma",
            );
        } else {
            self.diagnostics.push_type_with_span(message, span.clone());
        }
        self.error_expression_at(span)
    }
}
