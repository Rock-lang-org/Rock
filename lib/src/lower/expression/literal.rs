//! Literal lowering.

use crate::ast;
use crate::hir::*;
use crate::lexer::Span;
use crate::lower::Lowerer;
use crate::types::{ArrayLen, Type};

impl Lowerer {
    pub(crate) fn lower_literal(&mut self, lit: &ast::Literal) -> HirExpr {
        let span = lit.span.clone();
        match &lit.kind {
            ast::LiteralKind::Bool(b) => HirExpr {
                ty: Type::Bool,
                kind: HirExprKind::BoolLiteral(*b),
                span,
            },
            ast::LiteralKind::Number(n) => self.lower_integer_literal((*n).into(), span),
            ast::LiteralKind::Float(f) => HirExpr {
                ty: Type::F64,
                kind: HirExprKind::FloatLiteral(*f),
                span,
            },
            ast::LiteralKind::String(s) => HirExpr {
                ty: Type::Reference {
                    mutable: false,
                    inner: Box::new(Type::Str),
                },
                kind: HirExprKind::StringLiteral(s.clone()),
                span,
            },
            ast::LiteralKind::Char(c) => {
                let value = match c.as_str() {
                    "\\n" => Some('\n'),
                    "\\t" => Some('\t'),
                    "\\r" => Some('\r'),
                    "\\0" => Some('\0'),
                    "\\\\" => Some('\\'),
                    "\\'" => Some('\''),
                    "\\\"" => Some('"'),
                    _ => {
                        let mut chars = c.chars();
                        chars.next().filter(|_| chars.next().is_none())
                    }
                };
                let Some(value) = value else {
                    self.diagnostics.push_selection_with_span(
                        "character literal must contain exactly one Unicode scalar or supported escape".to_string(),
                        span.clone(),
                    );
                    return self.error_expression_at(span);
                };
                HirExpr {
                    ty: Type::Char,
                    kind: HirExprKind::CharLiteral(value),
                    span,
                }
            }
            ast::LiteralKind::Array(arr) => {
                let elem_ty = self.engine.fresh_type_var_at(span.clone());
                let len = arr.elements.len();
                let elements: Vec<HirExpr> = arr
                    .elements
                    .iter()
                    .map(|e| {
                        let mut element = self.lower_expression(e);
                        self.infer_array_element_type(&mut element, &elem_ty);
                        element
                    })
                    .collect();
                HirExpr {
                    ty: Type::Array(Box::new(elem_ty), ArrayLen::Value(len as u64)),
                    kind: HirExprKind::ArrayLiteral(elements),
                    span,
                }
            }
            ast::LiteralKind::ArrayRepeat { value, len } => {
                let mut value = self.lower_expression(value);
                let elem_ty = self.engine.fresh_type_var_at(value.span.clone());
                self.infer_array_element_type(&mut value, &elem_ty);
                let len = self.lower_array_repeat_len(len, &span);
                HirExpr {
                    ty: Type::Array(Box::new(elem_ty), len),
                    kind: HirExprKind::ArrayRepeat(Box::new(value), len),
                    span,
                }
            }
        }
    }

    fn infer_array_element_type(&mut self, element: &mut HirExpr, elem_ty: &Type) {
        self.infer_integer_literal_type(element);
        // As before, an uncast I64 expression can initialize an array whose
        // element type is inferred from its use. Only literals carry a value.
        if let (false, Type::I64, Type::TypeVar(var)) = (
            matches!(element.kind, HirExprKind::Cast(_, _)),
            self.engine.resolve(&element.ty),
            self.engine.resolve(elem_ty),
        ) {
            self.constraint_store
                .add_int_literal(var, None, element.span.clone());
        } else {
            let _ = self.engine.unify(elem_ty, &element.ty);
        }
    }

    pub(super) fn lower_integer_literal(&mut self, value: i128, span: Span) -> HirExpr {
        let ty = if Type::I64.fits_integer_literal(value) {
            Type::I64
        } else {
            self.integer_literal_type(value, &span)
        };
        HirExpr {
            ty,
            // The HIR stores the machine bits; inference retains the exact value
            // until it has checked that the bits represent it in the chosen type.
            kind: HirExprKind::IntLiteral(value as i64),
            span,
        }
    }

    fn integer_literal_type(&mut self, value: i128, span: &Span) -> Type {
        let ty = self.engine.fresh_type_var_at(span.clone());
        if let Type::TypeVar(var) = ty {
            self.constraint_store
                .add_int_literal(var, Some(value), span.clone());
        }
        ty
    }

    pub(crate) fn infer_integer_literal_type(&mut self, literal: &mut HirExpr) {
        if let (HirExprKind::IntLiteral(value), Type::I64) = (&literal.kind, &literal.ty) {
            literal.ty = self.integer_literal_type((*value).into(), &literal.span);
        }
    }

    /// Checks a literal in a position with an expected type.
    pub(crate) fn check_numeric_literal(&mut self, literal: &mut HirExpr, target: &Type) {
        if self.report_integer_literal_out_of_range(literal, target) {
            *literal = self.error_expression_at(literal.span.clone());
        } else {
            self.coerce_numeric_literal(literal, target);
        }
    }

    pub(super) fn report_integer_literal_out_of_range(
        &mut self,
        literal: &HirExpr,
        target: &Type,
    ) -> bool {
        if let (HirExprKind::IntLiteral(value), Type::I64) = (&literal.kind, &literal.ty) {
            let value = i128::from(*value);
            if target.is_integer() && !target.fits_integer_literal(value) {
                self.diagnostics.push_type_with_span(
                    crate::infer::solve::integer_literal_range_message(
                        value,
                        &self.display_type(target),
                    ),
                    literal.span.clone(),
                );
                return true;
            }
        }
        false
    }

    /// Tries a fitting numeric conversion without issuing a diagnostic, so
    /// operator selection can still prefer an implementation with mixed types.
    pub(crate) fn coerce_numeric_literal(&mut self, literal: &mut HirExpr, target: &Type) {
        let coerces = match (&literal.kind, &literal.ty) {
            (HirExprKind::IntLiteral(value), Type::I64) => {
                *target != Type::I64 && target.fits_integer_literal((*value).into())
            }
            (HirExprKind::FloatLiteral(_), Type::F64) => *target == Type::F32,
            _ => false,
        };
        if !coerces {
            return;
        }
        let span = literal.span.clone();
        let placeholder = HirExpr {
            ty: Type::Unit,
            kind: HirExprKind::Unit,
            span: span.clone(),
        };
        let inner = std::mem::replace(literal, placeholder);
        *literal = HirExpr {
            ty: target.clone(),
            kind: HirExprKind::Cast(Box::new(inner), target.clone()),
            span,
        };
    }

    /// Resolves the length of `[value; len]`: a literal, or a name that must
    /// be a `usize` const generic parameter in scope.
    fn lower_array_repeat_len(&mut self, len: &ast::ParseArrayLen, span: &Span) -> ArrayLen {
        match len {
            ast::ParseArrayLen::Literal(n) => ArrayLen::Value(*n),
            ast::ParseArrayLen::Param(ident) => {
                use crate::type_lowering::TypeLoweringContext;
                match self.const_item_length(&ident.name, ident.span.clone()) {
                    Some(crate::type_lowering::ConstLength::Value(len)) => {
                        return ArrayLen::Value(len)
                    }
                    Some(crate::type_lowering::ConstLength::Const(id)) => {
                        return ArrayLen::Const(id)
                    }
                    Some(crate::type_lowering::ConstLength::Invalid(message)) => {
                        self.diagnostics
                            .push_type_with_span(message, ident.span.clone());
                        return ArrayLen::Error;
                    }
                    None => {}
                }
                let param = self.traversal.body.context().and_then(|context| {
                    let id = context.generic_param_id(&ident.name)?;
                    (context.generic_param_kind(id)
                        == Some(&crate::type_services::kind::Kind::Usize))
                    .then_some(id)
                });
                match param {
                    Some(id) => ArrayLen::Param(id),
                    None => {
                        self.diagnostics.push_type_with_span(
                            format!(
                                "array length '{}' must name a `usize` const generic parameter",
                                ident.name
                            ),
                            span.clone(),
                        );
                        ArrayLen::Error
                    }
                }
            }
        }
    }

    pub(super) fn is_fat_raw_slice_pointer(ty: &Type) -> bool {
        matches!(ty, Type::Pointer(inner) if matches!(inner.as_ref(), Type::Slice(_)))
    }
}
