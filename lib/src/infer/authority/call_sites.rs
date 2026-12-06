//! Caller agreement for inferred (signatureless) function headers.
//!
//! A signatureless function is generalized and instantiated per call, except
//! for variables the body uses as a member, operator, field or tuple-index
//! receiver: instance propagation seeds those from callers. That is only sound
//! while every direct caller agrees on the type: with `f "hi"` and `f 'c'` the
//! header must stay generic instead of being committed to the first caller.

use std::collections::{HashMap, HashSet};

use crate::hir::{HirBlock, HirExpr, HirExprKind, HirStmt, HirVarRef, HirVarTarget};
use crate::ids::{DefId, TypeVarId};
use crate::infer::{InferenceEngine, PartialHir};
use crate::lexer::Span;
use crate::lower::ResolveError;
use crate::types::Type;

/// Argument types of every direct call, keyed by callee.
fn collect_call_arguments(hir: &PartialHir) -> HashMap<DefId, Vec<Vec<(Type, Span)>>> {
    let mut calls = HashMap::<DefId, Vec<Vec<(Type, crate::lexer::Span)>>>::new();
    for function in all_functions(hir) {
        block(&function.body, &mut |node| {
            if let HirExprKind::Call(callee, args, _) = &node.kind {
                if let HirExprKind::ResolvedVar(HirVarRef {
                    target: HirVarTarget::Function(function_id),
                    ..
                }) = &callee.kind
                {
                    calls.entry(*function_id).or_default().push(
                        args.iter()
                            .map(|arg| (arg.ty.clone(), arg.span.clone()))
                            .collect(),
                    );
                }
            }
        });
    }
    calls
}

/// Only direct calls consume caller-seeded signature variables during propagation.
pub(super) fn collect_direct_callees(body: &HirBlock, callees: &mut HashSet<DefId>) {
    block(body, &mut |node| {
        if let HirExprKind::Call(callee, _, _) = &node.kind {
            if let HirExprKind::ResolvedVar(HirVarRef {
                target: HirVarTarget::Function(id),
                ..
            }) = &callee.kind
            {
                callees.insert(*id);
            }
        }
    });
}

/// Visits every direct call to a function item in `body` with its arguments.
pub(super) fn for_each_direct_call(body: &HirBlock, visit: &mut dyn FnMut(DefId, &[HirExpr])) {
    block(body, &mut |node| {
        if let HirExprKind::Call(callee, args, _) = &node.kind {
            if let HirExprKind::ResolvedVar(HirVarRef {
                target: HirVarTarget::Function(id),
                ..
            }) = &callee.kind
            {
                visit(*id, args);
            }
        }
    });
}

fn all_functions(hir: &PartialHir) -> impl Iterator<Item = &crate::hir::HirFunction> {
    hir.functions
        .values()
        .chain(hir.impls.values().flat_map(|imp| imp.methods.values()))
        .chain(hir.traits.values().flat_map(|tr| tr.methods.values()))
}

fn block(node: &HirBlock, calls: &mut dyn FnMut(&HirExpr)) {
    for stmt in &node.stmts {
        match stmt {
            HirStmt::Let { value, .. }
            | HirStmt::Expr(value)
            | HirStmt::Return(Some(value))
            | HirStmt::Break(Some(value)) => expr(value, calls),
            HirStmt::Return(None) | HirStmt::Break(None) | HirStmt::Continue => {}
        }
    }
}

fn expr(node: &HirExpr, calls: &mut dyn FnMut(&HirExpr)) {
    calls(node);
    match &node.kind {
        HirExprKind::Call(callee, args, _) => {
            expr(callee, calls);
            for arg in args {
                expr(arg, calls);
            }
        }
        HirExprKind::MethodCall(receiver, _, args, _, _) => {
            expr(receiver, calls);
            for arg in args {
                expr(arg, calls);
            }
        }
        HirExprKind::Try { expr: inner, .. }
        | HirExprKind::FieldAccess(inner, _, _)
        | HirExprKind::Deref(inner)
        | HirExprKind::Ref(_, inner)
        | HirExprKind::Cast(inner, _)
        | HirExprKind::TupleIndex(inner, _)
        | HirExprKind::UnaryOp(_, inner)
        | HirExprKind::ArrayRepeat(inner, _) => expr(inner, calls),
        HirExprKind::If {
            condition,
            then_branch,
            else_branch,
        } => {
            expr(condition, calls);
            block(then_branch, calls);
            if let Some(else_branch) = else_branch {
                block(else_branch, calls);
            }
        }
        HirExprKind::Match { scrutinee, arms } => {
            expr(scrutinee, calls);
            for arm in arms {
                if let Some(guard) = &arm.guard {
                    expr(guard, calls);
                }
                block(&arm.body, calls);
            }
        }
        HirExprKind::While { condition, body } => {
            expr(condition, calls);
            block(body, calls);
        }
        HirExprKind::For { iter, body, .. } => {
            expr(iter, calls);
            block(body, calls);
        }
        HirExprKind::Block(body)
        | HirExprKind::Loop(body)
        | HirExprKind::UnsafeBlock(body)
        | HirExprKind::Lambda { body, .. } => block(body, calls),
        HirExprKind::Assign(left, right) | HirExprKind::BinOp(_, left, right) => {
            expr(left, calls);
            expr(right, calls);
        }
        HirExprKind::Intrinsic { args, .. }
        | HirExprKind::TupleLiteral(args)
        | HirExprKind::ArrayLiteral(args)
        | HirExprKind::EnumVariant(_, _, args, _) => {
            for arg in args {
                expr(arg, calls);
            }
        }
        HirExprKind::StructLiteral(_, _, fields) => {
            for field in fields {
                expr(&field.value, calls);
            }
        }
        HirExprKind::Var(_)
        | HirExprKind::ResolvedVar(_)
        | HirExprKind::IntLiteral(_)
        | HirExprKind::ConstParam(_)
        | HirExprKind::Const(_)
        | HirExprKind::FloatLiteral(_)
        | HirExprKind::BoolLiteral(_)
        | HirExprKind::StringLiteral(_)
        | HirExprKind::CharLiteral(_)
        | HirExprKind::Unit => {}
    }
}

/// One caller argument that binds a signature variable.
#[derive(Debug, Clone)]
struct CallerSite {
    /// The type the argument supplies for the variable.
    ty: Type,
    /// The caller argument.
    span: Span,
    /// The variable is the whole parameter type, so `ty` is the argument's own
    /// type rather than a part of it.
    whole_argument: bool,
}

/// Record the instance type each source variable takes in one caller argument,
/// with that argument as its call site.
fn match_instance(
    engine: &InferenceEngine,
    source: &Type,
    instance: &Type,
    span: &Span,
    out: &mut HashMap<TypeVarId, Vec<CallerSite>>,
) {
    match_instance_at(engine, source, instance, span, true, out);
}

fn match_instance_at(
    engine: &InferenceEngine,
    source: &Type,
    instance: &Type,
    span: &Span,
    whole_argument: bool,
    out: &mut HashMap<TypeVarId, Vec<CallerSite>>,
) {
    let source = engine.resolve(source);
    let instance = engine.resolve(instance);
    match (&source, &instance) {
        (Type::TypeVar(id), _) => out.entry(*id).or_default().push(CallerSite {
            ty: instance,
            span: span.clone(),
            whole_argument,
        }),
        (
            Type::Reference { inner: source, .. },
            Type::Reference {
                inner: instance, ..
            },
        )
        | (Type::Pointer(source), Type::Pointer(instance))
        | (Type::Slice(source), Type::Slice(instance))
        | (Type::Array(source, _), Type::Array(instance, _)) => {
            match_instance_at(engine, source, instance, span, false, out)
        }
        (Type::Tuple(sources), Type::Tuple(instances))
        | (
            Type::Struct { args: sources, .. },
            Type::Struct {
                args: instances, ..
            },
        )
        | (
            Type::Enum { args: sources, .. },
            Type::Enum {
                args: instances, ..
            },
        ) => {
            for (source, instance) in sources.iter().zip(instances) {
                match_instance_at(engine, source, instance, span, false, out);
            }
        }
        (
            Type::Function {
                params: sources,
                ret: source_ret,
                ..
            },
            Type::Function {
                params: instances,
                ret: instance_ret,
                ..
            },
        ) => {
            for (source, instance) in sources.iter().zip(instances) {
                match_instance_at(engine, source, instance, span, false, out);
            }
            match_instance_at(engine, source_ret, instance_ret, span, false, out);
        }
        // `F A` against `Vec I64` or `Result I64, E`: like the unifier, the
        // arguments take the leading instance arguments and the constructor
        // variable the section over them (`λx. Result x, E`).
        (
            Type::Apply {
                constructor,
                args: sources,
            },
            Type::Struct {
                args: instances, ..
            }
            | Type::Enum {
                args: instances, ..
            },
        ) => {
            let Some(head) = crate::type_services::normalize::leading_hole_constructor(
                &instance,
                sources.len(),
                |ty| engine.kind_of(ty).ok(),
            ) else {
                return;
            };
            match_instance_at(engine, constructor, &head, span, false, out);
            for (source, instance) in sources.iter().zip(instances) {
                match_instance_at(engine, source, instance, span, false, out);
            }
        }
        _ => {}
    }
}

/// Variables the body uses as a field or tuple-index receiver. Both need one
/// concrete type, so these stay caller-seeded: a disagreeing caller is then a type
/// error at its call instead of a generic body that cannot be instantiated.
pub(super) fn field_receiver_vars(
    hir: &PartialHir,
    function: &crate::hir::HirFunction,
) -> HashSet<TypeVarId> {
    let mut vars = HashSet::new();
    // `x.name args` is still `Call(FieldAccess ..)` before materialization:
    // a method call, not a field use. The walk is pre-order, so a call's
    // callee span is known before the callee itself is visited.
    let mut method_callees = HashSet::new();
    block(&function.body, &mut |node| {
        if let HirExprKind::Call(callee, _, _) = &node.kind {
            if matches!(callee.kind, HirExprKind::FieldAccess(_, _, None)) {
                method_callees.insert((callee.span.start, callee.span.end));
            }
        }
        if method_callees.contains(&(node.span.start, node.span.end)) {
            return;
        }
        if let HirExprKind::FieldAccess(receiver, _, _) | HirExprKind::TupleIndex(receiver, _) =
            &node.kind
        {
            let mut ty = hir.engine.resolve(&receiver.ty);
            while let Type::Reference { inner, .. } = ty {
                ty = *inner;
            }
            if let Type::TypeVar(id) = ty {
                vars.insert(id);
            }
        }
        // A deferred dereference needs to know whether its operand is a
        // reference or a raw pointer, which only a concrete caller can tell.
        if let HirExprKind::Deref(operand) = &node.kind {
            if let Type::TypeVar(id) = hir.engine.resolve(&operand.ty) {
                vars.insert(id);
            }
        }
    });
    vars
}

/// Caller-agreement check for inferred (signatureless) headers.
struct CallerConflicts {
    /// Signature variables whose direct callers disagree or cannot yet be
    /// proved to agree. Such variables must not be seeded from a particular
    /// caller.
    vars: HashSet<TypeVarId>,
    /// Definite conflicts: variables every direct caller binds with mutually
    /// incompatible concrete types, with the call site of each supplied type.
    sites: HashMap<TypeVarId, Vec<CallerSite>>,
}

/// Signature variables whose direct callers disagree or cannot yet be proved
/// to agree. Such variables must not be seeded from a particular caller.
pub(super) fn conflicting_caller_vars(hir: &PartialHir) -> HashSet<TypeVarId> {
    caller_conflicts(hir).vars
}

fn caller_conflicts(hir: &PartialHir) -> CallerConflicts {
    let calls = collect_call_arguments(hir);
    let mut conflicting = HashSet::new();
    let mut sites = HashMap::new();
    for (function_id, call_args) in calls {
        if call_args.len() < 2 {
            continue;
        }
        let Some(function) = hir.functions.get(&function_id) else {
            continue;
        };
        if !function.generic_params.is_empty() {
            continue;
        }
        let struct_bound = field_receiver_vars(hir, function);
        let mut instances = HashMap::<TypeVarId, Vec<CallerSite>>::new();
        // Calls that bound each variable. A variable can occur in several
        // parameters, so counting its instances would let one caller that
        // binds it twice hide another caller that binds it not at all.
        let mut binding_calls = HashMap::<TypeVarId, HashSet<usize>>::new();
        for (call_index, args) in call_args.iter().enumerate() {
            let mut call_instances = HashMap::<TypeVarId, Vec<CallerSite>>::new();
            for (param, (arg, span)) in function.params.iter().zip(args) {
                match_instance(&hir.engine, &param.ty, arg, span, &mut call_instances);
            }
            for (var, types) in call_instances {
                binding_calls.entry(var).or_default().insert(call_index);
                instances.entry(var).or_default().extend(types);
            }
        }
        for (var, typed_instances) in instances {
            if struct_bound.contains(&var) {
                continue;
            }
            // An unresolved caller is not evidence of agreement. Committing a
            // different caller now would irreversibly specialize this header
            // before the unresolved call can reveal its own receiver type.
            let every_call_binds = binding_calls
                .get(&var)
                .is_some_and(|calls| calls.len() == call_args.len());
            if !every_call_binds
                || typed_instances.iter().any(|CallerSite { ty, .. }| {
                    crate::type_services::visit::type_any(ty, |nested| {
                        matches!(nested, Type::TypeVar(_) | Type::Projection { .. })
                    })
                })
            {
                conflicting.insert(var);
                continue;
            }
            let mut probe = hir.engine.clone_for_probe();
            let mut iter = typed_instances.iter();
            let Some(CallerSite { ty: first, .. }) = iter.next() else {
                continue;
            };
            if iter.any(|CallerSite { ty: other, .. }| probe.unify(first, other).is_err()) {
                conflicting.insert(var);
                let mut sorted = typed_instances;
                sorted.sort_by_key(|site| (site.span.file_path.clone(), site.span.start));
                sites.insert(var, sorted);
            }
        }
    }
    CallerConflicts {
        vars: conflicting,
        sites,
    }
}

/// Name the callers behind undetermined receivers (issue #209). The strict pass
/// reports a receiver nothing fixed as "no caller fixes it"; when its direct
/// callers do fix it, but with incompatible types, that is the real cause, so
/// the error says so and labels each call site with the type it supplies.
/// Runs once, on the error path, with every body back in place.
pub(in crate::infer) fn name_conflicting_callers(hir: &PartialHir, errors: &mut [ResolveError]) {
    if !errors
        .iter()
        .any(|error| error.unfixed_receiver().is_some())
    {
        return;
    }
    let sites = caller_conflicts(hir).sites;
    if sites.is_empty() {
        return;
    }
    let mut keys = sites.keys().copied().collect::<Vec<_>>();
    keys.sort();
    let key_for = |var: TypeVarId| {
        let target = hir.engine.resolve(&Type::TypeVar(var));
        keys.iter()
            .copied()
            .find(|key| hir.engine.resolve(&Type::TypeVar(*key)) == target)
    };
    for error in errors {
        let Some(receiver) = error.unfixed_receiver() else {
            continue;
        };
        let labels = if let Some(key) = key_for(receiver.var) {
            sites[&key]
                .iter()
                .map(|site| {
                    let ty = hir.engine.display_type(&site.ty);
                    // A type matched inside the argument is not the argument's
                    // own type, so do not call it that.
                    if site.whole_argument {
                        (format!("called with `{ty}` here"), site.span.clone())
                    } else {
                        (format!("this argument supplies `{ty}`"), site.span.clone())
                    }
                })
                .collect::<Vec<_>>()
        } else if let Some(labels) = receiver
            .called
            .and_then(|(base, calls)| called_receiver_labels(hir, &sites, key_for(base)?, calls))
        {
            labels
        } else {
            continue;
        };
        error.message = format!(
            "cannot infer the receiver type of '{}': callers supply conflicting types",
            receiver.method
        );
        error.labels = labels
            .into_iter()
            .map(|(message, span)| crate::diagnostic::DiagnosticLabel::new(message, span))
            .collect();
    }
}

/// Labels for a receiver that is the result of calling a parameter the callers
/// fix with function types (`make!.area!` with `area_of (-> circle)` and
/// `area_of (-> square)`): each caller supplies the receiver through what its
/// argument returns. `None` unless every caller's argument can be called
/// `calls` times and the results disagree.
fn called_receiver_labels(
    hir: &PartialHir,
    sites: &HashMap<TypeVarId, Vec<CallerSite>>,
    base: TypeVarId,
    calls: usize,
) -> Option<Vec<(String, Span)>> {
    let mut returned = Vec::new();
    for site in &sites[&base] {
        let mut ty = hir.engine.resolve(&site.ty);
        for _ in 0..calls {
            while let Type::Reference { inner, .. } = ty {
                ty = *inner;
            }
            let Type::Function { ret, .. } = ty else {
                return None;
            };
            ty = hir.engine.resolve(&ret);
        }
        returned.push((ty, site));
    }
    // The arguments may differ in what they capture yet return the same type.
    let mut probe = hir.engine.clone_for_probe();
    let (first, rest) = returned.split_first()?;
    if !rest
        .iter()
        .any(|(ty, _)| probe.unify(&first.0, ty).is_err())
    {
        return None;
    }
    Some(
        returned
            .into_iter()
            .map(|(ty, site)| {
                let ty = hir.engine.display_type(&ty);
                let message = if site.whole_argument && calls == 1 {
                    format!("this argument returns `{ty}`")
                } else {
                    format!("this argument supplies `{ty}`")
                };
                (message, site.span.clone())
            })
            .collect(),
    )
}

/// After inference, every direct call to a non-generic function must agree with
/// its final parameter types. Caller seeding is unchecked, so a disagreement
/// that inference could not generalize away is reported here, not in codegen.
/// The error also names the first call whose argument agrees with the parameter
/// type, since that caller is what fixed it (issue #209).
pub(in crate::infer) fn check_monomorphic_call_arguments(hir: &PartialHir) -> Vec<ResolveError> {
    let mut errors = Vec::new();
    let mut calls = collect_call_arguments(hir).into_iter().collect::<Vec<_>>();
    calls.sort_by_key(|(id, _)| *id);
    let unresolved = |ty: &Type| {
        crate::type_services::visit::type_any(ty, |ty| {
            matches!(ty, Type::TypeVar(_) | Type::Generic(_))
        })
    };
    for (function_id, mut call_args) in calls {
        let Some(function) = hir.functions.get(&function_id) else {
            continue;
        };
        if !function.generic_params.is_empty() {
            continue;
        }
        // Source order, so "the first agreeing call" is stable.
        call_args.sort_by_key(|args| {
            args.first()
                .map(|(_, span)| (span.file_path.clone(), span.start))
        });
        for (index, param) in function.params.iter().enumerate() {
            let expected = hir.engine.resolve(&param.ty);
            if unresolved(&expected) {
                continue;
            }
            let mut agreeing = None;
            let mut mismatches = Vec::new();
            for args in &call_args {
                let Some((arg, span)) = args.get(index) else {
                    continue;
                };
                let actual = hir.engine.resolve(arg);
                if unresolved(&actual) {
                    continue;
                }
                let mut probe = hir.engine.clone_for_probe();
                match probe.unify(&expected, &actual) {
                    Ok(_) => {
                        agreeing.get_or_insert_with(|| span.clone());
                    }
                    Err(error) => mismatches.push((error.render(&hir.engine), span.clone())),
                }
            }
            for (rendered, span) in mismatches {
                let message = format!(
                    "argument to '{}' does not match its inferred parameter type: {}",
                    function.name, rendered
                );
                let labels = agreeing
                    .iter()
                    .map(|fixed_by| {
                        crate::diagnostic::DiagnosticLabel::new(
                            format!(
                                "parameter type `{}` comes from this call",
                                hir.engine.display_type(&expected)
                            ),
                            fixed_by.clone(),
                        )
                    })
                    .collect();
                let mut error = ResolveError::with_span_code(
                    message,
                    span,
                    crate::diagnostic::DiagnosticCode::Type,
                );
                error.labels = labels;
                errors.push(error);
            }
        }
    }
    errors
}
