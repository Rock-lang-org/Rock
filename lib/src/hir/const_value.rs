//! Compile-time values of `const` items.
//!
//! A const's initializer is evaluated once, before types are lowered (array
//! lengths and const generic arguments need the value that early). Every use
//! is then the value itself, materialized here as a literal expression or
//! pattern: a const has no address.

use serde::{Deserialize, Serialize};

use crate::ids::{DefId, FieldId};
use crate::lexer::Span;
use crate::types::Type;

use super::{
    HirBlockFor, HirExprFor, HirExprKindFor, HirFieldLocation, HirLiteralPattern, HirPattern,
    HirPhase, HirStmtFor, HirStructLiteralFieldFor, HirStructPatternField,
};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ConstValue {
    /// The exact value; its type gives the width.
    Int(i128),
    Float(f64),
    Bool(bool),
    Char(char),
    Str(String),
    Unit,
    Tuple(Vec<ConstValue>),
    Array(Vec<ConstValue>),
    Struct {
        id: DefId,
        name: String,
        fields: Vec<ConstField>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConstField {
    pub name: String,
    pub field_id: FieldId,
    /// The field's type in this value, with the struct's arguments applied.
    pub ty: Type,
    pub value: ConstValue,
}

/// A const item's declared type and evaluated value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HirConst {
    pub ty: Type,
    pub value: ConstValue,
}

impl ConstValue {
    /// The value as an array length or const generic argument.
    pub fn as_length(&self) -> Option<u64> {
        match self {
            ConstValue::Int(value) => u64::try_from(*value).ok(),
            _ => None,
        }
    }

    /// Calls `remap` on every definition id inside the value.
    pub fn remap_def_ids(&mut self, remap: &mut dyn FnMut(DefId) -> DefId) {
        match self {
            ConstValue::Struct { id, fields, .. } => {
                *id = remap(*id);
                for field in fields {
                    field.ty.remap_def_ids(&mut |id| remap(id));
                    field.value.remap_def_ids(remap);
                }
            }
            ConstValue::Tuple(values) | ConstValue::Array(values) => {
                for value in values {
                    value.remap_def_ids(remap);
                }
            }
            _ => {}
        }
    }

    /// The value as an expression of type `ty`.
    ///
    /// A scalar is wrapped in a block so that, unlike a written literal, it
    /// keeps the const's declared type instead of adapting to its context.
    pub fn to_expr<P: HirPhase>(&self, ty: &Type, span: Span) -> HirExprFor<P> {
        let expr = self.to_inner_expr(ty, span.clone());
        if matches!(
            expr.kind,
            HirExprKindFor::IntLiteral(_) | HirExprKindFor::FloatLiteral(_)
        ) {
            return HirExprFor {
                ty: ty.clone(),
                kind: HirExprKindFor::Block(HirBlockFor {
                    stmts: vec![HirStmtFor::Expr(expr)],
                    ty: ty.clone(),
                }),
                span,
            };
        }
        expr
    }

    fn to_inner_expr<P: HirPhase>(&self, ty: &Type, span: Span) -> HirExprFor<P> {
        let kind = match self {
            // The HIR stores the machine bits of an integer literal.
            ConstValue::Int(value) => HirExprKindFor::IntLiteral(*value as i64),
            ConstValue::Float(value) => HirExprKindFor::FloatLiteral(*value),
            ConstValue::Bool(value) => HirExprKindFor::BoolLiteral(*value),
            ConstValue::Char(value) => HirExprKindFor::CharLiteral(*value),
            ConstValue::Str(value) => HirExprKindFor::StringLiteral(value.clone()),
            ConstValue::Unit => HirExprKindFor::Unit,
            ConstValue::Tuple(values) => {
                let element_types = match ty {
                    Type::Tuple(types) => types.clone(),
                    _ => Vec::new(),
                };
                HirExprKindFor::TupleLiteral(
                    values
                        .iter()
                        .enumerate()
                        .map(|(index, value)| {
                            let element_ty =
                                element_types.get(index).cloned().unwrap_or(Type::Error);
                            value.to_inner_expr(&element_ty, span.clone())
                        })
                        .collect(),
                )
            }
            ConstValue::Array(values) => {
                let element_ty = match ty {
                    Type::Array(element, _) => element.as_ref().clone(),
                    _ => Type::Error,
                };
                HirExprKindFor::ArrayLiteral(
                    values
                        .iter()
                        .map(|value| value.to_inner_expr(&element_ty, span.clone()))
                        .collect(),
                )
            }
            ConstValue::Struct { id, name, fields } => HirExprKindFor::StructLiteral(
                name.clone(),
                Some(*id),
                fields
                    .iter()
                    .map(|field| HirStructLiteralFieldFor {
                        name: field.name.clone(),
                        value: field.value.to_inner_expr(&field.ty, span.clone()),
                        field: Some(HirFieldLocation {
                            owner: *id,
                            field_id: field.field_id,
                            name: field.name.clone(),
                        }),
                    })
                    .collect(),
            ),
        };
        HirExprFor {
            kind,
            ty: ty.clone(),
            span,
        }
    }

    /// The value as a pattern that matches exactly this value.
    pub fn to_pattern(&self, ty: &Type) -> HirPattern {
        match self {
            ConstValue::Int(value) => HirPattern::Literal(HirLiteralPattern::Int(*value as i64)),
            ConstValue::Float(value) => HirPattern::Literal(HirLiteralPattern::Float(*value)),
            ConstValue::Bool(value) => HirPattern::Literal(HirLiteralPattern::Bool(*value)),
            ConstValue::Char(value) => HirPattern::Literal(HirLiteralPattern::Char(*value)),
            ConstValue::Str(value) => HirPattern::Literal(HirLiteralPattern::String(value.clone())),
            ConstValue::Unit => HirPattern::Tuple(Vec::new()),
            ConstValue::Tuple(values) => {
                let element_types = match ty {
                    Type::Tuple(types) => types.clone(),
                    _ => Vec::new(),
                };
                HirPattern::Tuple(
                    values
                        .iter()
                        .enumerate()
                        .map(|(index, value)| {
                            value.to_pattern(element_types.get(index).unwrap_or(&Type::Error))
                        })
                        .collect(),
                )
            }
            ConstValue::Array(values) => {
                let element_ty = match ty {
                    Type::Array(element, _) => element.as_ref().clone(),
                    _ => Type::Error,
                };
                HirPattern::Array {
                    patterns: values
                        .iter()
                        .map(|value| value.to_pattern(&element_ty))
                        .collect(),
                    rest: None,
                    irrefutable: false,
                }
            }
            ConstValue::Struct { id, name, fields } => HirPattern::Struct(
                name.clone(),
                Some(*id),
                match ty {
                    Type::Struct { args, .. } => args.clone(),
                    _ => Vec::new(),
                },
                fields
                    .iter()
                    .map(|field| HirStructPatternField {
                        name: field.name.clone(),
                        field: Some(HirFieldLocation {
                            owner: *id,
                            field_id: field.field_id,
                            name: field.name.clone(),
                        }),
                        pattern: field.value.to_pattern(&field.ty),
                    })
                    .collect(),
            ),
        }
    }

    /// Rock source for the value, as LSP hover and diagnostics show it.
    pub fn display(&self, ty: &Type) -> String {
        match self {
            ConstValue::Int(value) => value.to_string(),
            ConstValue::Float(value) => {
                let text = value.to_string();
                if text.contains(['.', 'e', 'i', 'N']) {
                    text
                } else {
                    format!("{text}.0")
                }
            }
            ConstValue::Bool(value) => value.to_string(),
            ConstValue::Char(value) => format!("{value:?}"),
            ConstValue::Str(value) => format!("{value:?}"),
            ConstValue::Unit => "()".to_string(),
            ConstValue::Tuple(values) => {
                let element_types = match ty {
                    Type::Tuple(types) => types.clone(),
                    _ => Vec::new(),
                };
                let items = values
                    .iter()
                    .enumerate()
                    .map(|(index, value)| {
                        value.display(element_types.get(index).unwrap_or(&Type::Error))
                    })
                    .collect::<Vec<_>>();
                format!("({})", items.join(", "))
            }
            ConstValue::Array(values) => {
                let element_ty = match ty {
                    Type::Array(element, _) => element.as_ref().clone(),
                    _ => Type::Error,
                };
                let items = values
                    .iter()
                    .map(|value| value.display(&element_ty))
                    .collect::<Vec<_>>();
                format!("[{}]", items.join(", "))
            }
            ConstValue::Struct { name, fields, .. } => {
                let short = name.rsplit("::").next().unwrap_or(name);
                let items = fields
                    .iter()
                    .map(|field| format!("{}: {}", field.name, field.value.display(&field.ty)))
                    .collect::<Vec<_>>();
                format!("{short} {{ {} }}", items.join(", "))
            }
        }
    }
}
