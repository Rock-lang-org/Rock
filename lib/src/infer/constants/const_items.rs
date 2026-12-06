//! Compile-time evaluation and materialization of `const` items during
//! inference.
//!
//! Const initializers are lowered and type-checked by the ordinary `lower` and
//! `infer` phases alongside every other body. Once types and method targets
//! are finalized, this module:
//! 1. Evaluates every current-crate `const` body (using dependency operator
//!    summaries and direct HIR evaluation for same-crate operator methods).
//! 2. Normalizes every `ArrayLen::Const(DefId)` and `Type::ConstItem(DefId)`
//!    across the program to its concrete `u64` length, diagnosing invalid
//!    lengths and cycles.
//! 3. Materializes every `HirExprKind::Const(DefId)` and
//!    `HirPattern::Const(DefId)` to its compile-time literal value.
//! 4. Verifies any deferred const-length equalities recorded during
//!    unification.

use std::collections::{HashMap, HashSet};

use crate::hir::visit::{walk_expr_mut, walk_pattern_mut, walk_program_mut, HirMutVisitor};
use crate::hir::{
    BinOp, ConstField, ConstValue, HirBlock, HirConst, HirExpr, HirExprKind, HirFunction,
    HirPattern, HirProgram, HirSelectedMethodTarget, HirStmt, HirVarTarget,
    OVERFLOW_CHECKS_INTRINSIC,
};
use crate::ids::{DefId, HirLocalId};
use crate::lexer::Span;
use crate::lower::ResolveError;
use crate::source_map::SemanticSourceMap;
use crate::types::visit::{fold_type_children, visit_type_children, TypeFolder, TypeVisitor};
use crate::types::{ArrayLen, Type};

use super::mechanisms::{mechanism, mechanism_arity, truncate, width};
use super::summary::ArithmeticSummary;
use super::{evaluate_operator_summary, ConstScalar, Constant};

const NOT_CONSTANT: &str = "is not a constant expression: a const initializer may only use literals, operators, casts, other consts, and struct, tuple and array literals";
const EVAL_FUEL: usize = 4096;

/// Evaluates all current-crate `const` items, normalizes deferred const
/// lengths (`ArrayLen::Const` / `Type::ConstItem`), materializes const uses
/// (`HirExprKind::Const` / `HirPattern::Const`), and verifies deferred length
/// equalities.
#[allow(clippy::too_many_arguments)]
pub(crate) fn evaluate_and_materialize_consts(
    program: &mut HirProgram,
    current_def_ids: &std::collections::BTreeSet<DefId>,
    const_ids: &HashSet<DefId>,
    const_length_uses: &HashMap<DefId, Span>,
    consts: &mut HashMap<DefId, HirConst>,
    dependency_summaries: &HashMap<DefId, ArithmeticSummary>,
    deferred_const_equalities: &[(Type, Type)],
    source_map: &SemanticSourceMap,
) -> Result<(), Vec<ResolveError>> {
    if const_ids.is_empty() && deferred_const_equalities.is_empty() {
        return Ok(());
    }

    let mut evaluator = ConstEvaluator {
        program,
        current_def_ids,
        const_ids,
        const_length_uses,
        consts,
        dependency_summaries,
        source_map,
        in_progress: Vec::new(),
        failed: HashSet::new(),
        evaluating_methods: HashSet::new(),
        errors: Vec::new(),
    };

    let mut pending: Vec<DefId> = const_ids
        .iter()
        .copied()
        .filter(|id| !evaluator.consts.contains_key(id))
        .collect();
    pending.sort_by(|left, right| {
        let left_span = source_map.definition_declaration_span(*left);
        let right_span = source_map.definition_declaration_span(*right);
        let left_key = left_span.map(|s| (&s.file_path, s.start));
        let right_key = right_span.map(|s| (&s.file_path, s.start));
        left_key.cmp(&right_key).then_with(|| left.cmp(right))
    });

    for id in pending {
        let span = source_map.definition_declaration_span(id).cloned();
        evaluator.evaluate_const(id, span.as_ref());
    }

    // Validate every const used as a length or const generic argument and build
    // the DefId -> u64 length map for type normalization.
    let mut length_map: HashMap<DefId, u64> = HashMap::new();
    let mut length_errors = evaluator.errors;
    let mut validated_lengths: Vec<DefId> = const_length_uses.keys().copied().collect();
    validated_lengths.sort();
    for id in validated_lengths {
        if evaluator.failed.contains(&id) {
            continue;
        }
        if let Some(value) = evaluator.consts.get(&id) {
            let name = const_display_name(program, id);
            match crate::collect::const_length(&name, value) {
                crate::type_lowering::ConstLength::Value(len) => {
                    length_map.insert(id, len);
                }
                crate::type_lowering::ConstLength::Invalid(message) => {
                    let span = const_length_uses
                        .get(&id)
                        .or_else(|| source_map.definition_declaration_span(id))
                        .cloned();
                    length_errors.push(match span {
                        Some(span) => ResolveError::with_span(message, span),
                        None => ResolveError::non_source(message),
                    });
                }
                crate::type_lowering::ConstLength::Const(_) => {}
            }
        }
    }

    // Also include any evaluated integer const that might be referenced in a
    // type without having passed through `const_length_uses` directly (e.g.
    // substituted from a generic alias or dependency).
    for (&id, value) in evaluator.consts.iter() {
        if let std::collections::hash_map::Entry::Vacant(entry) = length_map.entry(id) {
            if let crate::type_lowering::ConstLength::Value(len) =
                crate::collect::const_length("", value)
            {
                entry.insert(len);
            }
        }
    }

    if !length_errors.is_empty() {
        return Err(length_errors);
    }

    // Normalize `Type::ConstItem` / `ArrayLen::Const` inside the evaluated
    // const table itself so exported artifacts carry only concrete lengths.
    let mut folder = ConstLengthFolder {
        lengths: &length_map,
        errors: Vec::new(),
        const_length_uses,
        source_map,
    };
    for value in consts.values_mut() {
        value.ty = folder.fold_type(value.ty.clone());
        normalize_const_value_types(&mut value.value, &mut folder);
    }

    // Normalize all types and materialize all `HirExprKind::Const` /
    // `HirPattern::Const` across the program.
    normalize_program_types_and_consts(
        program,
        consts,
        &length_map,
        const_length_uses,
        source_map,
        &mut folder.errors,
    );

    // Verify deferred const-length equalities recorded during unification.
    for (left, right) in deferred_const_equalities {
        let left_norm = folder.fold_type(left.clone());
        let right_norm = folder.fold_type(right.clone());
        if left_norm != right_norm
            && !matches!(left_norm, Type::Error)
            && !matches!(right_norm, Type::Error)
        {
            let span = first_const_id_in_type(left)
                .or_else(|| first_const_id_in_type(right))
                .and_then(|id| {
                    const_length_uses
                        .get(&id)
                        .or_else(|| source_map.definition_declaration_span(id))
                        .cloned()
                });
            let message = format!(
                "mismatched array or const generic lengths: expected {left_norm}, found {right_norm}"
            );
            folder.errors.push(match span {
                Some(span) => ResolveError::with_span(message, span),
                None => ResolveError::non_source(message),
            });
        }
    }

    if !folder.errors.is_empty() {
        return Err(folder.errors);
    }

    Ok(())
}

struct ConstError {
    message: String,
    span: Option<Span>,
}

fn error<T>(message: impl Into<String>, span: &Span) -> Result<T, ConstError> {
    Err(ConstError {
        message: message.into(),
        span: Some(span.clone()),
    })
}

fn error_opt<T>(message: impl Into<String>, span: Option<&Span>) -> Result<T, ConstError> {
    Err(ConstError {
        message: message.into(),
        span: span.cloned(),
    })
}

struct ConstEvaluator<'a> {
    program: &'a HirProgram,
    current_def_ids: &'a std::collections::BTreeSet<DefId>,
    const_ids: &'a HashSet<DefId>,
    const_length_uses: &'a HashMap<DefId, Span>,
    consts: &'a mut HashMap<DefId, HirConst>,
    dependency_summaries: &'a HashMap<DefId, ArithmeticSummary>,
    source_map: &'a SemanticSourceMap,
    in_progress: Vec<DefId>,
    failed: HashSet<DefId>,
    evaluating_methods: HashSet<DefId>,
    errors: Vec<ResolveError>,
}

impl ConstEvaluator<'_> {
    fn find_const_function(&self, id: DefId) -> Option<&HirFunction> {
        if let Some(function) = self.program.functions.get(&id) {
            return Some(function);
        }
        for imp in self.program.impls.values() {
            if let Some(method) = imp.methods.values().find(|method| method.id == id) {
                return Some(method);
            }
        }
        for tr in self.program.traits.values() {
            if let Some(method) = tr.methods.values().find(|method| method.id == id) {
                return Some(method);
            }
        }
        None
    }

    fn evaluate_const(&mut self, id: DefId, use_span: Option<&Span>) -> Option<HirConst> {
        if let Some(value) = self.consts.get(&id) {
            return Some(value.clone());
        }
        if self.failed.contains(&id) {
            return None;
        }
        if let Some(start) = self.in_progress.iter().position(|item| *item == id) {
            let cycle: Vec<String> = self.in_progress[start..]
                .iter()
                .map(|item| const_display_name(self.program, *item))
                .chain(std::iter::once(const_display_name(self.program, id)))
                .collect();
            let message = format!("const cycle: {} depends on itself", cycle.join(" -> "));
            self.errors.push(match use_span {
                Some(span) => ResolveError::with_span(message, span.clone()),
                None => ResolveError::non_source(message),
            });
            for item in &self.in_progress[start..] {
                self.failed.insert(*item);
            }
            return None;
        }
        let function = self.find_const_function(id)?;
        if !function.generic_params.is_empty() {
            let span = self
                .source_map
                .definition_declaration_span(id)
                .or(use_span)
                .cloned();
            let message = format!(
                "const '{}' cannot have generic parameters",
                const_display_name(self.program, id)
            );
            self.errors.push(match span {
                Some(span) => ResolveError::with_span(message, span),
                None => ResolveError::non_source(message),
            });
            self.failed.insert(id);
            return None;
        }
        let ret_type = function.ret_type.clone();
        let body = function.body.clone();
        self.in_progress.push(id);

        // Evaluate any consts referenced in this const's declared type first so
        // type-level self-cycles (e.g. `const ARR: [U8; ARR] = ...`) are caught.
        let mut type_deps = Vec::new();
        collect_const_ids_in_type(&ret_type, &mut type_deps);
        let mut type_dep_failed = false;
        for dep in type_deps {
            let dep_span = self.const_length_uses.get(&dep).or(use_span).cloned();
            if self.evaluate_const(dep, dep_span.as_ref()).is_none() {
                type_dep_failed = true;
            }
        }

        let result = if type_dep_failed {
            Err(ConstError {
                message: String::new(),
                span: use_span.cloned(),
            })
        } else {
            let mut env = HashMap::new();
            let mut fuel = EVAL_FUEL;
            self.eval_block(&body, &mut env, false, &mut fuel, use_span)
        };
        self.in_progress.pop();

        match result {
            Ok(value) => {
                if let ConstValue::Int(v) = value {
                    if width(&ret_type).is_some() && !fits_integer(v, &ret_type) {
                        let span = body
                            .stmts
                            .last()
                            .and_then(|stmt| match stmt {
                                HirStmt::Expr(expr) => Some(expr.span.clone()),
                                _ => None,
                            })
                            .or_else(|| use_span.cloned());
                        let message = format!(
                            "const evaluation failed: integer overflow ({v} does not fit in {ret_type})"
                        );
                        self.errors.push(match span {
                            Some(span) => ResolveError::with_span(message, span),
                            None => ResolveError::non_source(message),
                        });
                        self.failed.insert(id);
                        return None;
                    }
                }
                let hir_const = HirConst {
                    ty: ret_type,
                    value,
                };
                self.consts.insert(id, hir_const.clone());
                Some(hir_const)
            }
            Err(err) => {
                if !self.failed.contains(&id) && !err.message.is_empty() {
                    self.errors.push(match err.span {
                        Some(span) => ResolveError::with_span(err.message, span),
                        None => ResolveError::non_source(err.message),
                    });
                }
                self.failed.insert(id);
                None
            }
        }
    }

    fn eval_block(
        &mut self,
        block: &HirBlock,
        env: &mut HashMap<HirLocalId, ConstValue>,
        in_operator_body: bool,
        fuel: &mut usize,
        fallback_span: Option<&Span>,
    ) -> Result<ConstValue, ConstError> {
        if !in_operator_body {
            if let [HirStmt::Expr(expr)] = block.stmts.as_slice() {
                return self.eval_expr(expr, env, false, fuel);
            }
            if block.stmts.is_empty() {
                return Ok(ConstValue::Unit);
            }
            return error_opt(format!("this block {NOT_CONSTANT}"), fallback_span);
        }

        let mut last = ConstValue::Unit;
        for stmt in &block.stmts {
            match stmt {
                HirStmt::Let {
                    local_id, value, ..
                } => {
                    let val = self.eval_expr(value, env, true, fuel)?;
                    env.insert(*local_id, val);
                    last = ConstValue::Unit;
                }
                HirStmt::Expr(expr) => {
                    last = self.eval_expr(expr, env, true, fuel)?;
                }
                _ => {
                    return error_opt(
                        "operator body is too complex for const evaluation",
                        fallback_span,
                    );
                }
            }
        }
        Ok(last)
    }

    fn eval_expr(
        &mut self,
        expr: &HirExpr,
        env: &mut HashMap<HirLocalId, ConstValue>,
        in_operator_body: bool,
        fuel: &mut usize,
    ) -> Result<ConstValue, ConstError> {
        if *fuel == 0 {
            return error("const evaluation exceeded step limit", &expr.span);
        }
        *fuel -= 1;

        match &expr.kind {
            HirExprKind::IntLiteral(value) => {
                if width(&expr.ty).is_some() {
                    Ok(ConstValue::Int(truncate(*value as i128, &expr.ty)))
                } else {
                    Ok(ConstValue::Int(*value as i128))
                }
            }
            HirExprKind::FloatLiteral(value) => match expr.ty {
                Type::F32 => Ok(ConstValue::Float(f64::from(*value as f32))),
                _ => Ok(ConstValue::Float(*value)),
            },
            HirExprKind::BoolLiteral(value) => Ok(ConstValue::Bool(*value)),
            HirExprKind::CharLiteral(value) => Ok(ConstValue::Char(*value)),
            HirExprKind::StringLiteral(value) => Ok(ConstValue::Str(value.clone())),
            HirExprKind::Unit => Ok(ConstValue::Unit),
            HirExprKind::Const(id) => match self.evaluate_const(*id, Some(&expr.span)) {
                Some(hir_const) => Ok(hir_const.value),
                None => error(String::new(), &expr.span),
            },
            HirExprKind::ResolvedVar(reference) => match reference.target {
                HirVarTarget::Local(local_id) if in_operator_body => {
                    env.get(&local_id).cloned().ok_or_else(|| ConstError {
                        message: format!("'{}' {NOT_CONSTANT}", reference.name),
                        span: Some(expr.span.clone()),
                    })
                }
                HirVarTarget::Function(id)
                    if self.const_ids.contains(&id) || self.consts.contains_key(&id) =>
                {
                    match self.evaluate_const(id, Some(&expr.span)) {
                        Some(hir_const) => Ok(hir_const.value),
                        None => error(String::new(), &expr.span),
                    }
                }
                _ => error(format!("'{}' {NOT_CONSTANT}", reference.name), &expr.span),
            },
            HirExprKind::Block(block) => {
                self.eval_block(block, env, in_operator_body, fuel, Some(&expr.span))
            }
            HirExprKind::TupleLiteral(elements) => {
                let mut values = Vec::with_capacity(elements.len());
                for element in elements {
                    values.push(self.eval_expr(element, env, in_operator_body, fuel)?);
                }
                if values.is_empty() {
                    Ok(ConstValue::Unit)
                } else {
                    Ok(ConstValue::Tuple(values))
                }
            }
            HirExprKind::ArrayLiteral(elements) => {
                let mut values = Vec::with_capacity(elements.len());
                for element in elements {
                    values.push(self.eval_expr(element, env, in_operator_body, fuel)?);
                }
                Ok(ConstValue::Array(values))
            }
            HirExprKind::ArrayRepeat(element, len) => {
                let value = self.eval_expr(element, env, in_operator_body, fuel)?;
                let count = match len {
                    ArrayLen::Value(n) => *n,
                    ArrayLen::Const(id) => {
                        let Some(hir_const) = self.evaluate_const(*id, Some(&expr.span)) else {
                            return error(String::new(), &expr.span);
                        };
                        let name = const_display_name(self.program, *id);
                        match crate::collect::const_length(&name, &hir_const) {
                            crate::type_lowering::ConstLength::Value(n) => n,
                            crate::type_lowering::ConstLength::Invalid(msg) => {
                                return error(msg, &expr.span);
                            }
                            crate::type_lowering::ConstLength::Const(_) => {
                                return error(String::new(), &expr.span);
                            }
                        }
                    }
                    _ => return error(format!("array length {NOT_CONSTANT}"), &expr.span),
                };
                Ok(ConstValue::Array(vec![value; count as usize]))
            }
            HirExprKind::StructLiteral(name, Some(id), fields) => {
                let mut evaluated_fields = Vec::with_capacity(fields.len());
                for field in fields {
                    let field_id =
                        field
                            .field
                            .as_ref()
                            .map(|loc| loc.field_id)
                            .ok_or_else(|| ConstError {
                                message: format!(
                                    "unresolved field '{}' in const struct",
                                    field.name
                                ),
                                span: Some(field.value.span.clone()),
                            })?;
                    let val = self.eval_expr(&field.value, env, in_operator_body, fuel)?;
                    evaluated_fields.push(ConstField {
                        name: field.name.clone(),
                        field_id,
                        ty: field.value.ty.clone(),
                        value: val,
                    });
                }
                Ok(ConstValue::Struct {
                    id: *id,
                    name: name.clone(),
                    fields: evaluated_fields,
                })
            }
            HirExprKind::Cast(inner, target) => {
                let val = self.eval_expr(inner, env, in_operator_body, fuel)?;
                eval_cast(val, &inner.ty, target, &expr.span)
            }
            HirExprKind::BinOp(op @ (BinOp::And | BinOp::Or), left, right) => {
                let ConstValue::Bool(l) = self.eval_expr(left, env, in_operator_body, fuel)? else {
                    return error("logical operator requires Bool operands", &expr.span);
                };
                let ConstValue::Bool(r) = self.eval_expr(right, env, in_operator_body, fuel)?
                else {
                    return error("logical operator requires Bool operands", &expr.span);
                };
                let result = match op {
                    BinOp::And => l && r,
                    BinOp::Or => l || r,
                    _ => unreachable!(),
                };
                Ok(ConstValue::Bool(result))
            }
            HirExprKind::If {
                condition,
                then_branch,
                else_branch,
            } if in_operator_body => {
                let ConstValue::Bool(cond) =
                    self.eval_expr(condition, env, in_operator_body, fuel)?
                else {
                    return error("condition in const operator must be Bool", &condition.span);
                };
                if cond {
                    self.eval_block(then_branch, env, true, fuel, Some(&expr.span))
                } else if let Some(else_branch) = else_branch {
                    self.eval_block(else_branch, env, true, fuel, Some(&expr.span))
                } else {
                    Ok(ConstValue::Unit)
                }
            }
            HirExprKind::Ref(false, inner) if in_operator_body => {
                self.eval_expr(inner, env, true, fuel)
            }
            HirExprKind::Deref(inner) if in_operator_body => self.eval_expr(inner, env, true, fuel),
            HirExprKind::TupleIndex(inner, index) if in_operator_body => {
                let ConstValue::Tuple(values) = self.eval_expr(inner, env, true, fuel)? else {
                    return error("expected tuple in const operator", &expr.span);
                };
                values
                    .get(*index as usize)
                    .cloned()
                    .ok_or_else(|| ConstError {
                        message: format!("tuple index {index} out of bounds"),
                        span: Some(expr.span.clone()),
                    })
            }
            HirExprKind::Intrinsic { name, args }
                if name == OVERFLOW_CHECKS_INTRINSIC && args.is_empty() =>
            {
                Ok(ConstValue::Bool(true))
            }
            HirExprKind::Intrinsic { name, args } if in_operator_body => {
                let Some(first) = args.first() else {
                    return error(format!("intrinsic '{name}' {NOT_CONSTANT}"), &expr.span);
                };
                if mechanism_arity(name, &first.ty) != Some(args.len()) {
                    return error(format!("intrinsic '{name}' {NOT_CONSTANT}"), &expr.span);
                }
                let mut values = Vec::with_capacity(args.len());
                for arg in args {
                    let val = self.eval_expr(arg, env, true, fuel)?;
                    values.push(const_value_to_constant(&val, &arg.span)?);
                }
                match mechanism(name, &first.ty, &values) {
                    Ok(Some(c)) => Ok(constant_to_const_value(c)),
                    Ok(None) => error(
                        format!("intrinsic '{name}' could not be evaluated at compile time"),
                        &expr.span,
                    ),
                    Err(reason) => error(format!("const evaluation failed: {reason}"), &expr.span),
                }
            }
            HirExprKind::MethodCall(receiver, method_name, args, _, Some(target)) => {
                let HirSelectedMethodTarget::ImplMethod {
                    impl_id, method_id, ..
                } = target.target
                else {
                    return error(
                        format!("a call to '{method_name}' {NOT_CONSTANT}"),
                        &expr.span,
                    );
                };
                let recv_val = self.eval_expr(receiver, env, in_operator_body, fuel)?;
                let mut arg_vals = Vec::with_capacity(args.len() + 1);
                arg_vals.push(recv_val);
                for arg in args {
                    arg_vals.push(self.eval_expr(arg, env, in_operator_body, fuel)?);
                }

                // 1. Dependency (or pre-summarized) operator method.
                if let Some(summary) = self.dependency_summaries.get(&method_id) {
                    let method = self
                        .program
                        .impls
                        .get(&impl_id)
                        .and_then(|imp| imp.methods.values().find(|m| m.id == method_id));
                    let mut scalar_args = Vec::with_capacity(arg_vals.len());
                    for (index, val) in arg_vals.iter().enumerate() {
                        let by_ref = method.is_some_and(|m| {
                            m.params.get(index).is_some_and(|p| {
                                matches!(p.ty, Type::Reference { mutable: false, .. })
                            })
                        });
                        scalar_args.push((const_value_to_scalar(val, &expr.span)?, by_ref));
                    }
                    return match evaluate_operator_summary(summary, &scalar_args) {
                        Ok(Some(ConstScalar::Integer(v))) => Ok(ConstValue::Int(v)),
                        Ok(Some(ConstScalar::Float(v))) => Ok(ConstValue::Float(v)),
                        Ok(Some(ConstScalar::Bool(v))) => Ok(ConstValue::Bool(v)),
                        Ok(None) => error(
                            format!(
                                "the selected implementation of operator '{method_name}' could not evaluate its constant operands"
                            ),
                            &expr.span,
                        ),
                        Err(reason) => {
                            error(format!("const evaluation failed: {reason}"), &expr.span)
                        }
                    };
                }

                // 2. Same-crate operator method: evaluate its typed HIR body directly.
                if !self.current_def_ids.contains(&method_id) {
                    return error(
                        format!(
                            "the selected implementation of operator '{method_name}' has no constant arithmetic body"
                        ),
                        &expr.span,
                    );
                }
                let Some(method) = self
                    .program
                    .impls
                    .get(&impl_id)
                    .and_then(|imp| imp.methods.values().find(|m| m.id == method_id))
                else {
                    return error(
                        format!("a call to '{method_name}' {NOT_CONSTANT}"),
                        &expr.span,
                    );
                };
                if method.is_unsafe || method.params.len() != arg_vals.len() {
                    return error(
                        format!("a call to '{method_name}' {NOT_CONSTANT}"),
                        &expr.span,
                    );
                }
                if !self.evaluating_methods.insert(method_id) {
                    return error(
                        "const dependency cycle through an operator method",
                        &expr.span,
                    );
                }
                let mut method_env = HashMap::new();
                for (param, val) in method.params.iter().zip(arg_vals) {
                    method_env.insert(param.local_id, val);
                }
                let method_body = method.body.clone();
                let res =
                    self.eval_block(&method_body, &mut method_env, true, fuel, Some(&expr.span));
                self.evaluating_methods.remove(&method_id);
                res
            }
            HirExprKind::Call(..) | HirExprKind::FieldAccess(..) => error(
                format!("a call, field access or index {NOT_CONSTANT}"),
                &expr.span,
            ),
            _ => error(format!("this expression {NOT_CONSTANT}"), &expr.span),
        }
    }
}

fn eval_cast(
    value: ConstValue,
    from: &Type,
    target: &Type,
    span: &Span,
) -> Result<ConstValue, ConstError> {
    if from == target {
        return Ok(value);
    }
    match (&value, target) {
        (ConstValue::Int(v), target) if width(target).is_some() => {
            Ok(ConstValue::Int(truncate(*v, target)))
        }
        (ConstValue::Int(v), Type::F64) => Ok(ConstValue::Float(*v as f64)),
        (ConstValue::Int(v), Type::F32) => Ok(ConstValue::Float(f64::from(*v as f32))),
        (ConstValue::Float(v), Type::F64) => Ok(ConstValue::Float(*v)),
        (ConstValue::Float(v), Type::F32) => Ok(ConstValue::Float(f64::from(*v as f32))),
        (ConstValue::Float(v), target) if width(target).is_some() => {
            let truncated = v.trunc();
            let in_range = truncated.is_finite()
                && fits_integer(truncated as i128, target)
                && (truncated as i128) as f64 == truncated;
            if !in_range {
                return error(format!("{v} does not fit in {target}"), span);
            }
            Ok(ConstValue::Int(truncated as i128))
        }
        (ConstValue::Bool(v), target) if width(target).is_some() => {
            Ok(ConstValue::Int(i128::from(*v)))
        }
        (ConstValue::Char(v), target) if width(target).is_some() => {
            Ok(ConstValue::Int(truncate(i128::from(u32::from(*v)), target)))
        }
        (ConstValue::Int(v), Type::Char) if *from == Type::U8 => {
            Ok(ConstValue::Char(char::from(*v as u8)))
        }
        _ => error(
            format!("a cast from {from} to {target} cannot be evaluated in a const initializer"),
            span,
        ),
    }
}

fn fits_integer(value: i128, ty: &Type) -> bool {
    let Some((bits, signed)) = width(ty) else {
        return false;
    };
    let (min, max) = if signed {
        (-(1i128 << (bits - 1)), (1i128 << (bits - 1)) - 1)
    } else {
        (0, (1i128 << bits) - 1)
    };
    value >= min && value <= max
}

fn const_value_to_scalar(value: &ConstValue, span: &Span) -> Result<ConstScalar, ConstError> {
    match value {
        ConstValue::Int(v) => Ok(ConstScalar::Integer(*v)),
        ConstValue::Float(v) => Ok(ConstScalar::Float(*v)),
        ConstValue::Bool(v) => Ok(ConstScalar::Bool(*v)),
        _ => error(
            "only numeric and Bool operands can be evaluated in a const initializer",
            span,
        ),
    }
}

fn const_value_to_constant(value: &ConstValue, span: &Span) -> Result<Constant, ConstError> {
    match value {
        ConstValue::Int(v) => Ok(Constant::Integer(*v)),
        ConstValue::Float(v) => Ok(Constant::Float(*v)),
        ConstValue::Bool(v) => Ok(Constant::Bool(*v)),
        ConstValue::Tuple(vs) => Ok(Constant::Tuple(
            vs.iter()
                .map(|v| const_value_to_constant(v, span))
                .collect::<Result<Vec<_>, _>>()?,
        )),
        _ => error(
            "only numeric and Bool operands can be evaluated in a const initializer",
            span,
        ),
    }
}

fn constant_to_const_value(constant: Constant) -> ConstValue {
    match constant {
        Constant::Integer(v) => ConstValue::Int(v),
        Constant::Float(v) => ConstValue::Float(v),
        Constant::Bool(v) => ConstValue::Bool(v),
        Constant::Ref(inner) => constant_to_const_value(*inner),
        Constant::Tuple(vs) => {
            ConstValue::Tuple(vs.into_iter().map(constant_to_const_value).collect())
        }
    }
}

fn const_display_name(program: &HirProgram, id: DefId) -> String {
    if let Some(function) = program.functions.get(&id) {
        return crate::type_services::display::short_item_name(&function.name).to_string();
    }
    for imp in program.impls.values() {
        if let Some(method) = imp.methods.values().find(|method| method.id == id) {
            return crate::type_services::display::short_item_name(&method.name).to_string();
        }
    }
    for tr in program.traits.values() {
        if let Some(method) = tr.methods.values().find(|method| method.id == id) {
            return crate::type_services::display::short_item_name(&method.name).to_string();
        }
    }
    format!("const#{id:?}")
}

fn collect_const_ids_in_type(ty: &Type, out: &mut Vec<DefId>) {
    struct Collector<'a>(&'a mut Vec<DefId>);
    impl TypeVisitor for Collector<'_> {
        fn visit_type(&mut self, ty: &Type) {
            if let Type::ConstItem(id) = ty {
                self.0.push(*id);
            }
            visit_type_children(ty, self);
        }
    }
    Collector(out).visit_type(ty);
}

fn first_const_id_in_type(ty: &Type) -> Option<DefId> {
    let mut ids = Vec::new();
    collect_const_ids_in_type(ty, &mut ids);
    ids.into_iter().next()
}

struct ConstLengthFolder<'a> {
    lengths: &'a HashMap<DefId, u64>,
    errors: Vec<ResolveError>,
    const_length_uses: &'a HashMap<DefId, Span>,
    source_map: &'a SemanticSourceMap,
}

impl TypeFolder for ConstLengthFolder<'_> {
    fn fold_type(&mut self, ty: Type) -> Type {
        match ty {
            Type::ConstItem(id) => {
                match self.lengths.get(&id) {
                    Some(&len) => Type::ConstValue(len),
                    None => {
                        let span = self
                            .const_length_uses
                            .get(&id)
                            .or_else(|| self.source_map.definition_declaration_span(id))
                            .cloned();
                        let message = "const item cannot be used as an array length or const generic argument".to_string();
                        self.errors.push(match span {
                            Some(span) => ResolveError::with_span(message, span),
                            None => ResolveError::non_source(message),
                        });
                        Type::Error
                    }
                }
            }
            other => fold_type_children(other, self),
        }
    }
}

fn normalize_const_value_types(value: &mut ConstValue, folder: &mut ConstLengthFolder<'_>) {
    match value {
        ConstValue::Struct { fields, .. } => {
            for field in fields {
                field.ty = folder.fold_type(field.ty.clone());
                normalize_const_value_types(&mut field.value, folder);
            }
        }
        ConstValue::Tuple(values) | ConstValue::Array(values) => {
            for item in values {
                normalize_const_value_types(item, folder);
            }
        }
        _ => {}
    }
}

fn normalize_program_types_and_consts(
    program: &mut HirProgram,
    consts: &HashMap<DefId, HirConst>,
    lengths: &HashMap<DefId, u64>,
    const_length_uses: &HashMap<DefId, Span>,
    source_map: &SemanticSourceMap,
    errors: &mut Vec<ResolveError>,
) {
    struct ProgramMaterializer<'a> {
        consts: &'a HashMap<DefId, HirConst>,
        folder: ConstLengthFolder<'a>,
    }

    impl HirMutVisitor<crate::hir::UnresolvedHir> for ProgramMaterializer<'_> {
        fn visit_type_mut(&mut self, ty: &mut Type) {
            *ty = self.folder.fold_type(ty.clone());
        }

        fn visit_expr_mut(&mut self, expr: &mut HirExpr) {
            expr.ty = self.folder.fold_type(expr.ty.clone());
            if let HirExprKind::Const(id) = expr.kind {
                if let Some(value) = self.consts.get(&id) {
                    *expr = value.value.to_expr(&value.ty, expr.span.clone());
                    return;
                }
            }
            if let HirExprKind::ArrayRepeat(_, len) = &mut expr.kind {
                if let ArrayLen::Const(id) = *len {
                    let folded = self.folder.fold_type(Type::ConstItem(id));
                    *len = ArrayLen::from_const_type(&folded);
                }
            }
            walk_expr_mut(self, expr);
        }

        fn visit_pattern_mut(&mut self, pattern: &mut HirPattern) {
            if let HirPattern::Const(id) = pattern {
                if let Some(value) = self.consts.get(id) {
                    *pattern = value.value.to_pattern(&value.ty);
                    return;
                }
            }
            walk_pattern_mut(self, pattern);
        }
    }

    let mut materializer = ProgramMaterializer {
        consts,
        folder: ConstLengthFolder {
            lengths,
            errors: Vec::new(),
            const_length_uses,
            source_map,
        },
    };
    walk_program_mut(&mut materializer, program);

    for strukt in program.structs.values_mut() {
        for param in &mut strukt.generic_params {
            if let Some(default) = &mut param.default {
                *default = materializer.folder.fold_type(default.clone());
            }
        }
        for field in &mut strukt.fields {
            field.ty = materializer.folder.fold_type(field.ty.clone());
        }
    }
    for enumeration in program.enums.values_mut() {
        for param in &mut enumeration.generic_params {
            if let Some(default) = &mut param.default {
                *default = materializer.folder.fold_type(default.clone());
            }
        }
        for variant in &mut enumeration.variants {
            match &mut variant.fields {
                crate::hir::HirVariantFields::Unit => {}
                crate::hir::HirVariantFields::Positional(types) => {
                    for ty in types {
                        *ty = materializer.folder.fold_type(ty.clone());
                    }
                }
                crate::hir::HirVariantFields::Named(fields) => {
                    for field in fields {
                        field.ty = materializer.folder.fold_type(field.ty.clone());
                    }
                }
            }
        }
    }
    for ext in program.externs.values_mut() {
        for ty in &mut ext.params {
            *ty = materializer.folder.fold_type(ty.clone());
        }
        ext.ret = materializer.folder.fold_type(ext.ret.clone());
    }
    for alias in program.type_aliases.values_mut() {
        for param in &mut alias.generic_params {
            if let Some(default) = &mut param.default {
                *default = materializer.folder.fold_type(default.clone());
            }
        }
        alias.ty = materializer.folder.fold_type(alias.ty.clone());
    }

    errors.extend(materializer.folder.errors);
}
