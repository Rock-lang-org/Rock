//! Evaluation of `const` initializers.
//!
//! Initializers are a small constant language: literals, operators, casts,
//! other consts, and struct, tuple and array literals of those. Operands are
//! typed as they are evaluated; an integer or float literal stays flexible
//! until an operand, the const's declared type or a cast fixes its type, as
//! it would when the body is type-checked later.

use crate::ast;
use crate::collect::context::CollectContext;
use crate::hir::{ConstField, ConstValue, HirConst, HirExprKind};
use crate::infer::constants::{
    evaluate_operator_summary, integer_width, truncate_integer, ConstScalar,
};
use crate::lexer::Span;
use crate::type_lowering::TypeLowerer;
use crate::types::{ArrayLen, Type};

use super::{ConstOwner, ConstSource};

pub(super) struct ConstError {
    pub(super) message: String,
    pub(super) span: Span,
}

fn error<T>(message: impl Into<String>, span: &Span) -> Result<T, ConstError> {
    Err(ConstError {
        message: message.into(),
        span: span.clone(),
    })
}

const NOT_CONSTANT: &str = "is not a constant expression: a const initializer may only use literals, operators, casts, other consts, and struct, tuple and array literals";

#[derive(Debug, Clone)]
struct Typed {
    value: ConstValue,
    ty: Type,
    /// An unsuffixed numeric literal whose type is not fixed yet.
    flexible: bool,
}

impl Typed {
    fn fixed(value: ConstValue, ty: Type) -> Self {
        Self {
            value,
            ty,
            flexible: false,
        }
    }
}

/// Evaluates `source` in its declaring module.
pub(super) fn evaluate_const(
    context: &mut CollectContext,
    source: &ConstSource,
) -> Result<HirConst, ConstError> {
    let prefix = context
        .current_crate_name
        .iter()
        .cloned()
        .chain(source.module_path.iter().cloned())
        .collect::<Vec<_>>()
        .join("::");
    let prefix_frame = (!prefix.is_empty()).then(|| context.modules.enter_qualified_prefix(prefix));
    let result = Evaluator {
        context: &mut *context,
        module_path: &source.module_path,
        owner: &source.owner,
        fallback: source.decl.name.span.clone(),
    }
    .evaluate_decl(&source.decl);
    if let Some(frame) = prefix_frame {
        context.modules.leave_qualified_prefix(frame);
    }
    result
}

struct Evaluator<'a> {
    context: &'a mut CollectContext,
    module_path: &'a [String],
    owner: &'a ConstOwner,
    /// The const's name, for expressions without a span of their own.
    fallback: Span,
}

impl Evaluator<'_> {
    fn evaluate_decl(&mut self, decl: &ast::ConstDecl) -> Result<HirConst, ConstError> {
        let ty = self.lower_type(&decl.ty, &decl.name.span)?;
        let Some(value) = &decl.value else {
            return error(
                format!("const '{}' has no value", decl.name.name),
                &decl.name.span,
            );
        };
        let typed = self.expression(value, Some(&ty))?;
        let typed = self.coerce(
            typed,
            &ty,
            &expression_span(value).unwrap_or(decl.name.span.clone()),
        )?;
        Ok(HirConst {
            ty,
            value: typed.value,
        })
    }

    fn lower_type(&mut self, ty: &ast::ParseType, span: &Span) -> Result<Type, ConstError> {
        // A const's type is closed: it cannot introduce generic parameters.
        let owner = self.context.generics.owner();
        let frame = owner.map(|owner| self.context.generics.enter(owner, Vec::new(), Vec::new()));
        let was_closed = self.context.generics.set_closed(true);
        let errors_before = self.context.errors.len();
        let lowered = TypeLowerer::lower_parse_type(&mut *self.context, ty);
        self.context.generics.set_closed(was_closed);
        if let Some(frame) = frame {
            self.context.generics.leave(frame);
        }
        if self.context.errors.len() > errors_before || matches!(lowered, Type::Error) {
            // The type error itself was reported by type lowering.
            return error(String::new(), span);
        }
        Ok(lowered)
    }

    /// `typed` as a value of `ty`, fixing a flexible literal's type.
    fn coerce(&self, typed: Typed, ty: &Type, span: &Span) -> Result<Typed, ConstError> {
        if typed.ty == *ty {
            return Ok(typed);
        }
        if typed.flexible {
            return retype(typed, ty, span);
        }
        error(
            format!("mismatched types: expected {ty}, found {}", typed.ty),
            span,
        )
    }

    fn expression(
        &mut self,
        expr: &ast::Expression,
        expected: Option<&Type>,
    ) -> Result<Typed, ConstError> {
        match expr {
            ast::Expression::BinopExpr(..) => {
                let mut operands = Vec::new();
                let mut operators = Vec::new();
                let mut current = expr;
                while let ast::Expression::BinopExpr(left, operator, right) = current {
                    operands.push(Operand::Unary(left));
                    operators.push(operator);
                    current = right;
                }
                operands.push(Operand::Expression(current));
                self.operator_chain(&operands, &operators, expected)
            }
            ast::Expression::UnaryExpr(unary) => self.unary(unary, expected),
            ast::Expression::CastExpr(inner, target) => {
                let span = expression_span(inner).unwrap_or_else(|| self.fallback.clone());
                let target = self.lower_type(target, &span)?;
                let typed = self.expression(inner, None)?;
                cast(typed, &target, &span)
            }
            ast::Expression::Range(range) => error(format!("a range {NOT_CONSTANT}"), &range.span),
        }
    }

    /// Splits at the loosest operator, the rightmost among equals, as the
    /// lowering of operator chains does.
    fn operator_chain(
        &mut self,
        operands: &[Operand<'_>],
        operators: &[&ast::Operator],
        expected: Option<&Type>,
    ) -> Result<Typed, ConstError> {
        if operators.is_empty() {
            return self.operand(&operands[0], expected);
        }
        let mut split_at = 0;
        let mut loosest = u8::MAX;
        for (index, operator) in operators.iter().enumerate() {
            let Some(precedence) = self.context.infix_precedence.get(&operator.value).copied()
            else {
                return error(
                    format!("unknown operator '{}'", operator.value),
                    &operator.span,
                );
            };
            if precedence <= loosest {
                loosest = precedence;
                split_at = index;
            }
        }
        let operator = operators[split_at];
        let left_operands = &operands[..=split_at];
        let right_operands = &operands[split_at + 1..];
        let left_operators = &operators[..split_at];
        let right_operators = &operators[split_at + 1..];
        if operator.value == "&&" || operator.value == "||" {
            let left = self.operator_chain(left_operands, left_operators, Some(&Type::Bool))?;
            let right = self.operator_chain(right_operands, right_operators, Some(&Type::Bool))?;
            let (ConstValue::Bool(left), ConstValue::Bool(right)) = (&left.value, &right.value)
            else {
                return error(
                    format!("operator '{}' needs Bool operands", operator.value),
                    &operator.span,
                );
            };
            let value = if operator.value == "&&" {
                *left && *right
            } else {
                *left || *right
            };
            return Ok(Typed::fixed(ConstValue::Bool(value), Type::Bool));
        }
        let left = self.operator_chain(left_operands, left_operators, None)?;
        let right = self.operator_chain(right_operands, right_operators, None)?;
        self.binary(operator, left, right, expected)
    }

    fn binary(
        &mut self,
        operator: &ast::Operator,
        mut left: Typed,
        mut right: Typed,
        expected: Option<&Type>,
    ) -> Result<Typed, ConstError> {
        let span = &operator.span;
        match (left.flexible, right.flexible) {
            (true, false) => left = retype(left, &right.ty.clone(), span)?,
            (false, true) => right = retype(right, &left.ty.clone(), span)?,
            (true, true) => {
                if let Some(ty) = expected.filter(|ty| is_numeric(ty)) {
                    left = retype(left, ty, span)?;
                    right = retype(right, ty, span)?;
                }
            }
            (false, false) => {}
        }
        self.context
            .prepare_const_operator_headers(&operator.value, span);
        let mut lowerer = match self.context.const_operator_lowerer() {
            Ok(lowerer) => lowerer,
            Err(errors) => {
                self.context.errors.extend(errors);
                return error(String::new(), span);
            }
        };
        let call = lowerer.lower_binary_operator(
            left.value.to_expr(&left.ty, span.clone()),
            right.value.to_expr(&right.ty, span.clone()),
            &operator.value,
            Some(span),
        );
        if lowerer.has_errors() {
            self.context.errors.extend(lowerer.errors().iter().cloned());
            return error(String::new(), span);
        }
        let HirExprKind::MethodCall(_, _, _, _, Some(target)) = &call.kind else {
            return error(
                format!(
                    "operator '{}' has no constant method implementation",
                    operator.value
                ),
                span,
            );
        };
        let ret = lowerer.resolve_projection_type(&lowerer.engine.resolve(&call.ty));
        self.evaluate_selected(target, &[left.value, right.value], ret, operator)
    }

    fn evaluate_selected(
        &mut self,
        target: &crate::hir::HirMethodCallTarget,
        values: &[ConstValue],
        ret: Type,
        operator: &ast::Operator,
    ) -> Result<Typed, ConstError> {
        let span = &operator.span;
        let Some((impl_id, method_id)) = target.impl_id().zip(target.method_id()) else {
            return error(
                "could not select a concrete const operator implementation",
                span,
            );
        };
        let Some(method) = self
            .context
            .impls
            .iter()
            .find(|implementation| implementation.id == impl_id)
            .and_then(|implementation| {
                implementation
                    .methods
                    .values()
                    .find(|method| method.id == method_id)
            })
        else {
            return error("could not resolve the selected const operator", span);
        };
        let operands = values
            .iter()
            .zip(&method.params)
            .map(|(value, param)| {
                Ok((
                    scalar(value, span)?,
                    matches!(param.ty, Type::Reference { mutable: false, .. }),
                ))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let summary = self.operator_summary(impl_id, method_id, operator)?;
        self.run(&summary, &operands, ret, operator)
    }

    fn operator_summary(
        &mut self,
        impl_id: crate::ids::DefId,
        method_id: crate::ids::DefId,
        operator: &ast::Operator,
    ) -> Result<crate::infer::constants::ArithmeticSummary, ConstError> {
        if let Some(summary) = self.context.consts.operators.get(&method_id) {
            return Ok(summary.clone());
        }
        match self
            .context
            .selected_const_operator_summary(impl_id, method_id)
        {
            Ok(Some(summary)) => Ok(summary),
            Ok(None) => error(
                format!(
                    "the selected implementation of operator '{}' has no constant arithmetic body",
                    operator.value
                ),
                &operator.span,
            ),
            Err(errors) => {
                self.context.errors.extend(errors);
                error(String::new(), &operator.span)
            }
        }
    }

    fn run(
        &self,
        summary: &crate::infer::constants::ArithmeticSummary,
        args: &[(ConstScalar, bool)],
        ret: Type,
        operator: &ast::Operator,
    ) -> Result<Typed, ConstError> {
        match evaluate_operator_summary(summary, args) {
            Ok(Some(ConstScalar::Integer(value))) => Ok(Typed::fixed(ConstValue::Int(value), ret)),
            Ok(Some(ConstScalar::Float(value))) => Ok(Typed::fixed(ConstValue::Float(value), ret)),
            Ok(Some(ConstScalar::Bool(value))) => Ok(Typed::fixed(ConstValue::Bool(value), ret)),
            Ok(None) => error(
                format!(
                    "the selected implementation of operator '{}' could not evaluate its constant operands",
                    operator.value,
                ),
                &operator.span,
            ),
            Err(reason) => error(
                format!("const evaluation failed: {reason}"),
                &operator.span,
            ),
        }
    }

    fn operand(
        &mut self,
        operand: &Operand<'_>,
        expected: Option<&Type>,
    ) -> Result<Typed, ConstError> {
        match operand {
            Operand::Unary(unary) => self.unary(unary, expected),
            Operand::Expression(expr) => self.expression(expr, expected),
        }
    }

    fn unary(
        &mut self,
        unary: &ast::UnaryExpr,
        expected: Option<&Type>,
    ) -> Result<Typed, ConstError> {
        match unary {
            ast::UnaryExpr::PrimaryExpr(primary) => self.primary(primary, expected),
            ast::UnaryExpr::UnaryExpr(operator, inner) => {
                // `-` written on a numeric literal is part of the literal, as
                // in the lowering of literals.
                if operator.value == "-" {
                    if let Some(literal) = plain_literal(inner) {
                        match &literal.kind {
                            ast::LiteralKind::Number(value) => {
                                return number(-i128::from(*value), expected, &literal.span)
                            }
                            ast::LiteralKind::Float(value) => {
                                return float(-*value, expected, &literal.span)
                            }
                            _ => {}
                        }
                    }
                }
                let mut operand = self.unary(inner, expected.filter(|ty| is_numeric(ty)))?;
                if operand.flexible {
                    if let Some(ty) = expected.filter(|ty| is_numeric(ty)) {
                        operand = retype(operand, ty, &operator.span)?;
                    }
                }
                let span = &operator.span;
                self.context
                    .prepare_const_operator_headers(&operator.value, span);
                let mut lowerer = match self.context.const_operator_lowerer() {
                    Ok(lowerer) => lowerer,
                    Err(errors) => {
                        self.context.errors.extend(errors);
                        return error(String::new(), span);
                    }
                };
                let receiver = operand.value.to_expr(&operand.ty, span.clone());
                let receivers = lowerer.receiver_adjustment_candidates(receiver);
                let selection = lowerer.select_operator_method(&receivers, &operator.value, &[]);
                let selected = lowerer
                    .handle_optional_selection(selection, span.clone())
                    .flatten();
                let Some(selected) = selected else {
                    self.context.errors.extend(lowerer.errors().iter().cloned());
                    return error(
                        format!(
                            "no constant implementation of operator '{}' on {}",
                            operator.value, operand.ty
                        ),
                        span,
                    );
                };
                let Some((_, ret, _, target)) =
                    lowerer.selected_method_call_types(&selected, Vec::new())
                else {
                    self.context.errors.extend(lowerer.errors().iter().cloned());
                    return error(String::new(), span);
                };
                self.evaluate_selected(&target, &[operand.value], ret, operator)
            }
        }
    }

    fn primary(
        &mut self,
        primary: &ast::PrimaryExpr,
        expected: Option<&Type>,
    ) -> Result<Typed, ConstError> {
        let span = operand_span(&primary.operand).unwrap_or_else(|| self.fallback.clone());
        if primary
            .secondaries
            .as_ref()
            .is_some_and(|items| !items.is_empty())
        {
            return error(
                format!("a call, field access or index {NOT_CONSTANT}"),
                &span,
            );
        }
        if let Some(annotation) = &primary.type_annotation {
            let ty = self.lower_type(annotation, &span)?;
            let typed = self.operand_value(&primary.operand, Some(&ty), &span)?;
            return self.coerce(typed, &ty, &span);
        }
        self.operand_value(&primary.operand, expected, &span)
    }

    fn operand_value(
        &mut self,
        operand: &ast::Operand,
        expected: Option<&Type>,
        span: &Span,
    ) -> Result<Typed, ConstError> {
        match operand {
            ast::Operand::Literal(literal) => self.literal(literal, expected),
            ast::Operand::Expression(inner) => self.expression(inner, expected),
            ast::Operand::Ident(path) => self.path(&path.path, span),
            ast::Operand::Tuple(tuple) => {
                let element_types = match expected {
                    Some(Type::Tuple(types)) if types.len() == tuple.elements.len() => {
                        types.iter().map(Some).collect::<Vec<_>>()
                    }
                    _ => vec![None; tuple.elements.len()],
                };
                let mut values = Vec::new();
                let mut types = Vec::new();
                for (element, element_ty) in tuple.elements.iter().zip(element_types) {
                    let mut typed = self.expression(element, element_ty)?;
                    let element_span = expression_span(element).unwrap_or(span.clone());
                    typed = match element_ty {
                        Some(ty) => self.coerce(typed, ty, &element_span)?,
                        None => settle(typed),
                    };
                    types.push(typed.ty);
                    values.push(typed.value);
                }
                if values.is_empty() {
                    return Ok(Typed::fixed(ConstValue::Unit, Type::Unit));
                }
                Ok(Typed::fixed(ConstValue::Tuple(values), Type::Tuple(types)))
            }
            // A bare SCREAMING_CASE name parses like a unit struct.
            ast::Operand::Instance(instance)
                if instance.fields.is_empty()
                    && self
                        .context
                        .resolve_const_path(
                            &value_path_names(&instance.name.path),
                            self.module_path,
                            self.owner,
                        )
                        .is_some() =>
            {
                self.path(&instance.name.path, span)
            }
            ast::Operand::Instance(instance) => self.instance(instance, expected, span),
            _ => error(format!("this expression {NOT_CONSTANT}"), span),
        }
    }

    fn literal(
        &mut self,
        literal: &ast::Literal,
        expected: Option<&Type>,
    ) -> Result<Typed, ConstError> {
        let span = &literal.span;
        match &literal.kind {
            ast::LiteralKind::Bool(value) => Ok(Typed::fixed(ConstValue::Bool(*value), Type::Bool)),
            ast::LiteralKind::Number(value) => number(i128::from(*value), expected, span),
            ast::LiteralKind::Float(value) => float(*value, expected, span),
            ast::LiteralKind::String(value) => Ok(Typed::fixed(
                ConstValue::Str(value.clone()),
                Type::Reference {
                    mutable: false,
                    inner: Box::new(Type::Str),
                },
            )),
            ast::LiteralKind::Char(text) => match char_literal(text) {
                Some(value) => Ok(Typed::fixed(ConstValue::Char(value), Type::Char)),
                None => error(
                    "character literal must contain exactly one Unicode scalar or supported escape",
                    span,
                ),
            },
            ast::LiteralKind::Array(array) => {
                let mut element_ty = match expected {
                    Some(Type::Array(element, _)) => Some(element.as_ref().clone()),
                    _ => None,
                };
                let mut values = Vec::new();
                let mut typed_elements = Vec::new();
                for element in &array.elements {
                    let typed = self.expression(element, element_ty.as_ref())?;
                    let element_span = expression_span(element).unwrap_or(span.clone());
                    let typed = match &element_ty {
                        Some(ty) => self.coerce(typed, ty, &element_span)?,
                        None if typed.flexible => typed,
                        None => {
                            element_ty = Some(typed.ty.clone());
                            typed
                        }
                    };
                    typed_elements.push((typed, element_span));
                }
                // Literals before the first typed element take its type.
                let element_ty = match element_ty {
                    Some(ty) => ty,
                    None => typed_elements
                        .first()
                        .map(|(typed, _)| settle(typed.clone()).ty)
                        .unwrap_or(Type::Error),
                };
                for (typed, element_span) in typed_elements {
                    values.push(self.coerce(typed, &element_ty, &element_span)?.value);
                }
                let len = values.len() as u64;
                Ok(Typed::fixed(
                    ConstValue::Array(values),
                    Type::Array(Box::new(element_ty), ArrayLen::Value(len)),
                ))
            }
            ast::LiteralKind::ArrayRepeat { value, len } => {
                let element_expected = match expected {
                    Some(Type::Array(element, _)) => Some(element.as_ref().clone()),
                    _ => None,
                };
                let typed = self.expression(value, element_expected.as_ref())?;
                let element_span = expression_span(value).unwrap_or(span.clone());
                let typed = match &element_expected {
                    Some(ty) => self.coerce(typed, ty, &element_span)?,
                    None => settle(typed),
                };
                let len = match len {
                    ast::ParseArrayLen::Literal(len) => *len,
                    ast::ParseArrayLen::Param(name) => {
                        let id = self
                            .context
                            .resolve_const_path(
                                std::slice::from_ref(&name.name),
                                self.module_path,
                                self.owner,
                            )
                            .ok_or_else(|| ConstError {
                                message: format!("unknown const '{}'", name.name),
                                span: name.span.clone(),
                            })?;
                        let Some(value) = self.context.const_value(id, &name.span) else {
                            return error(String::new(), &name.span);
                        };
                        match super::const_length(&name.name, &value) {
                            crate::type_lowering::ConstLength::Value(len) => len,
                            crate::type_lowering::ConstLength::Invalid(message) => {
                                return error(message, &name.span)
                            }
                            crate::type_lowering::ConstLength::Reported => {
                                return error(String::new(), &name.span)
                            }
                        }
                    }
                };
                let values = vec![typed.value; len as usize];
                Ok(Typed::fixed(
                    ConstValue::Array(values),
                    Type::Array(Box::new(typed.ty), ArrayLen::Value(len)),
                ))
            }
        }
    }

    fn path(&mut self, path: &[ast::IdentOrType], span: &Span) -> Result<Typed, ConstError> {
        let segments = value_path_names(path);
        let Some(id) = self
            .context
            .resolve_const_path(&segments, self.module_path, self.owner)
        else {
            return error(format!("'{}' {NOT_CONSTANT}", segments.join("::")), span);
        };
        match self.context.const_value(id, span) {
            Some(value) => Ok(Typed::fixed(value.value, value.ty)),
            // Reported where that const is evaluated.
            None => error(String::new(), span),
        }
    }

    fn instance(
        &mut self,
        instance: &ast::Instance,
        expected: Option<&Type>,
        span: &Span,
    ) -> Result<Typed, ConstError> {
        use crate::type_lowering::{ResolvedNominalType, TypeLoweringContext};
        let name = crate::collect::context::path_names(&instance.name.path).join("::");
        let qualified = self
            .context
            .current_module_prefix()
            .map(|prefix| format!("{prefix}::{name}"));
        let structure = match qualified
            .as_deref()
            .and_then(|qualified| self.context.resolve_nominal_type(qualified))
            .or_else(|| self.context.resolve_nominal_type(&name))
        {
            Some(ResolvedNominalType::Struct(structure)) => structure,
            _ => return error(format!("unknown struct '{name}'"), span),
        };
        let args = match expected {
            Some(Type::Struct { id, args }) if *id == structure.id => args.clone(),
            _ if structure.generic_params.is_empty() => Vec::new(),
            _ => {
                return error(
                    format!("the type of generic struct '{name}' must be written on the const"),
                    span,
                )
            }
        };
        let substitution = structure
            .generic_params
            .iter()
            .map(|param| param.id)
            .zip(args.iter().cloned())
            .collect::<std::collections::HashMap<_, _>>();
        let mut fields = Vec::new();
        for field in &structure.fields {
            let Some((_, value)) = instance
                .fields
                .iter()
                .find(|(field_name, _)| field_name.name == field.name)
            else {
                return error(
                    format!("missing field '{}' in const struct literal", field.name),
                    span,
                );
            };
            let field_ty = field.ty.substitute_generics(&substitution);
            let typed = self.expression(value, Some(&field_ty))?;
            let field_span = expression_span(value).unwrap_or(span.clone());
            let typed = self.coerce(typed, &field_ty, &field_span)?;
            fields.push(ConstField {
                name: field.name.clone(),
                field_id: field.id,
                ty: field_ty,
                value: typed.value,
            });
        }
        if let Some((unknown, _)) = instance
            .fields
            .iter()
            .find(|(name, _)| !structure.fields.iter().any(|field| field.name == name.name))
        {
            return error(
                format!("struct '{name}' has no field '{}'", unknown.name),
                &unknown.span,
            );
        }
        Ok(Typed::fixed(
            ConstValue::Struct {
                id: structure.id,
                name: structure.name.clone(),
                fields,
            },
            Type::Struct {
                id: structure.id,
                args,
            },
        ))
    }
}

/// The names of a value path; `Owner::NAME` may have parsed as one
/// associated-type segment.
fn value_path_names(path: &[ast::IdentOrType]) -> Vec<String> {
    path.iter()
        .flat_map(|segment| {
            let name = match segment {
                ast::IdentOrType::Ident(ident) => ident.name.clone(),
                ast::IdentOrType::Type(ty) => ty.type_name(),
            };
            name.split("::").map(str::to_string).collect::<Vec<_>>()
        })
        .collect()
}

enum Operand<'e> {
    Unary(&'e ast::UnaryExpr),
    Expression(&'e ast::Expression),
}

fn is_numeric(ty: &Type) -> bool {
    integer_width(ty).is_some() || matches!(ty, Type::F32 | Type::F64)
}

/// A flexible literal in its default type, as an unconstrained literal gets.
fn settle(typed: Typed) -> Typed {
    Typed {
        flexible: false,
        ..typed
    }
}

fn number(value: i128, expected: Option<&Type>, span: &Span) -> Result<Typed, ConstError> {
    let default = if (i64::MIN as i128..=i64::MAX as i128).contains(&value) {
        Type::I64
    } else {
        Type::U64
    };
    let typed = Typed {
        value: ConstValue::Int(value),
        ty: default,
        flexible: true,
    };
    match expected.filter(|ty| is_numeric(ty)) {
        Some(ty) => retype(typed, ty, span),
        None => {
            check_integer(value, &typed.ty, span)?;
            Ok(typed)
        }
    }
}

fn float(value: f64, expected: Option<&Type>, span: &Span) -> Result<Typed, ConstError> {
    let typed = Typed {
        value: ConstValue::Float(value),
        ty: Type::F64,
        flexible: true,
    };
    match expected.filter(|ty| matches!(ty, Type::F32 | Type::F64)) {
        Some(ty) => retype(typed, ty, span),
        None => Ok(typed),
    }
}

fn check_integer(value: i128, ty: &Type, span: &Span) -> Result<(), ConstError> {
    let Some((bits, signed)) = integer_width(ty) else {
        return Ok(());
    };
    let (min, max) = if signed {
        (-(1i128 << (bits - 1)), (1i128 << (bits - 1)) - 1)
    } else {
        (0, (1i128 << bits) - 1)
    };
    if value < min || value > max {
        return error(format!("literal {value} does not fit in {ty}"), span);
    }
    Ok(())
}

/// A flexible literal given the type `ty`.
fn retype(typed: Typed, ty: &Type, span: &Span) -> Result<Typed, ConstError> {
    if !typed.flexible || typed.ty == *ty {
        if typed.ty == *ty {
            return Ok(Typed {
                flexible: false,
                ..typed
            });
        }
        return error(
            format!("mismatched types: expected {ty}, found {}", typed.ty),
            span,
        );
    }
    let value = match (&typed.value, ty) {
        (ConstValue::Int(value), ty) if integer_width(ty).is_some() => {
            check_integer(*value, ty, span)?;
            ConstValue::Int(*value)
        }
        (ConstValue::Int(value), Type::F64) => ConstValue::Float(*value as f64),
        (ConstValue::Int(value), Type::F32) => ConstValue::Float(*value as f32 as f64),
        (ConstValue::Float(value), Type::F64) => ConstValue::Float(*value),
        (ConstValue::Float(value), Type::F32) => ConstValue::Float(*value as f32 as f64),
        _ => {
            return error(
                format!("mismatched types: expected {ty}, found {}", typed.ty),
                span,
            )
        }
    };
    Ok(Typed::fixed(value, ty.clone()))
}

/// `typed as target`, with the conversions integer and float casts perform.
fn cast(typed: Typed, target: &Type, span: &Span) -> Result<Typed, ConstError> {
    let typed = settle(typed);
    let value = match (&typed.value, target) {
        (_, target) if typed.ty == *target => typed.value.clone(),
        (ConstValue::Int(value), target) if integer_width(target).is_some() => {
            ConstValue::Int(truncate_integer(*value, target))
        }
        (ConstValue::Int(value), Type::F64) => ConstValue::Float(*value as f64),
        (ConstValue::Int(value), Type::F32) => ConstValue::Float(*value as f32 as f64),
        (ConstValue::Float(value), Type::F64) => ConstValue::Float(*value),
        (ConstValue::Float(value), Type::F32) => ConstValue::Float(*value as f32 as f64),
        (ConstValue::Float(value), target) if integer_width(target).is_some() => {
            let truncated = value.trunc();
            let in_range = truncated.is_finite()
                && check_integer(truncated as i128, target, span).is_ok()
                && (truncated as i128) as f64 == truncated;
            if !in_range {
                return error(format!("{value} does not fit in {target}"), span);
            }
            ConstValue::Int(truncated as i128)
        }
        (ConstValue::Bool(value), target) if integer_width(target).is_some() => {
            ConstValue::Int(i128::from(*value))
        }
        (ConstValue::Char(value), target) if integer_width(target).is_some() => {
            ConstValue::Int(truncate_integer(i128::from(u32::from(*value)), target))
        }
        (ConstValue::Int(value), Type::Char) if typed.ty == Type::U8 => {
            ConstValue::Char(char::from(*value as u8))
        }
        _ => {
            return error(
                format!(
                    "a cast from {} to {target} cannot be evaluated in a const initializer",
                    typed.ty
                ),
                span,
            )
        }
    };
    Ok(Typed::fixed(value, target.clone()))
}

fn scalar(value: &ConstValue, span: &Span) -> Result<ConstScalar, ConstError> {
    match value {
        ConstValue::Int(value) => Ok(ConstScalar::Integer(*value)),
        ConstValue::Float(value) => Ok(ConstScalar::Float(*value)),
        ConstValue::Bool(value) => Ok(ConstScalar::Bool(*value)),
        _ => error(
            "only numeric and Bool operands can be evaluated in a const initializer",
            span,
        ),
    }
}

fn char_literal(text: &str) -> Option<char> {
    match text {
        "\\n" => Some('\n'),
        "\\t" => Some('\t'),
        "\\r" => Some('\r'),
        "\\0" => Some('\0'),
        "\\\\" => Some('\\'),
        "\\'" => Some('\''),
        "\\\"" => Some('"'),
        _ => {
            let mut chars = text.chars();
            chars.next().filter(|_| chars.next().is_none())
        }
    }
}

fn plain_literal(unary: &ast::UnaryExpr) -> Option<&ast::Literal> {
    match unary {
        ast::UnaryExpr::PrimaryExpr(ast::PrimaryExpr {
            operand: ast::Operand::Literal(literal),
            secondaries: None,
            type_annotation: None,
        }) => Some(literal),
        _ => None,
    }
}

fn operand_span(operand: &ast::Operand) -> Option<Span> {
    match operand {
        ast::Operand::Literal(literal) => Some(literal.span.clone()),
        ast::Operand::Ident(path) if !path.path.is_empty() => {
            Some(crate::lower::Lowerer::full_path_span(&path.path))
        }
        ast::Operand::Instance(instance) if !instance.name.path.is_empty() => {
            Some(crate::lower::Lowerer::full_path_span(&instance.name.path))
        }
        ast::Operand::Expression(inner) => expression_span(inner),
        ast::Operand::Tuple(tuple) => tuple.elements.first().and_then(expression_span),
        ast::Operand::CallHole(span) | ast::Operand::Unsafe(_, span) => Some(span.clone()),
        ast::Operand::SelfIdent(ident) => Some(ident.span.clone()),
        ast::Operand::NativeOperator(operator) => Some(operator.span.clone()),
        ast::Operand::LambdaDecl(lambda) => Some(lambda.span.clone()),
        ast::Operand::MacroInvoc(invoc) => Some(invoc.name.span.clone()),
        _ => None,
    }
}

pub(super) fn expression_span(expr: &ast::Expression) -> Option<Span> {
    match expr {
        ast::Expression::BinopExpr(left, _, _) => unary_span(left),
        ast::Expression::UnaryExpr(unary) => unary_span(unary),
        ast::Expression::CastExpr(inner, _) => expression_span(inner),
        ast::Expression::Range(range) => Some(range.span.clone()),
    }
}

fn unary_span(unary: &ast::UnaryExpr) -> Option<Span> {
    match unary {
        ast::UnaryExpr::PrimaryExpr(primary) => operand_span(&primary.operand),
        ast::UnaryExpr::UnaryExpr(operator, _) => Some(operator.span.clone()),
    }
}
