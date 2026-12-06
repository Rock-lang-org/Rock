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
use crate::types::Type;

/// Argument types of every direct call, keyed by callee.
fn collect_call_arguments(
    hir: &PartialHir,
) -> HashMap<DefId, Vec<Vec<(Type, crate::lexer::Span)>>> {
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

/// Record the instance type and caller argument span each source variable takes
/// in one caller argument.
fn match_instance(
    engine: &InferenceEngine,
    source: &Type,
    instance: &Type,
    span: &crate::lexer::Span,
    out: &mut HashMap<TypeVarId, Vec<(Type, crate::lexer::Span)>>,
) {
    let source = engine.resolve(source);
    let instance = engine.resolve(instance);
    match (&source, &instance) {
        (Type::TypeVar(id), _) => out.entry(*id).or_default().push((instance, span.clone())),
        (
            Type::Reference { inner: source, .. },
            Type::Reference {
                inner: instance, ..
            },
        )
        | (Type::Pointer(source), Type::Pointer(instance))
        | (Type::Slice(source), Type::Slice(instance))
        | (Type::Array(source, _), Type::Array(instance, _)) => {
            match_instance(engine, source, instance, span, out)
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
                match_instance(engine, source, instance, span, out);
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
                match_instance(engine, source, instance, span, out);
            }
            match_instance(engine, source_ret, instance_ret, span, out);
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
            match_instance(engine, constructor, &head, span, out);
            for (source, instance) in sources.iter().zip(instances) {
                match_instance(engine, source, instance, span, out);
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
pub(super) struct CallerConflicts {
    /// Signature variables whose direct callers disagree or cannot yet be
    /// proved to agree. Such variables must not be seeded from a particular
    /// caller.
    pub vars: HashSet<TypeVarId>,
    /// Definite conflicts: variables every direct caller binds with mutually
    /// incompatible concrete types, with the call site of each supplied type.
    /// Used to name both call sites in the undetermined-receiver diagnostic
    /// (issue #209).
    pub sites: HashMap<TypeVarId, Vec<(Type, crate::lexer::Span)>>,
}

/// Signature variables whose direct callers disagree or cannot yet be proved
/// to agree, plus the definite conflicts and their call sites. Such variables
/// must not be seeded from a particular caller.
pub(super) fn caller_conflicts(hir: &PartialHir) -> CallerConflicts {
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
        let mut instances = HashMap::<TypeVarId, Vec<(Type, crate::lexer::Span)>>::new();
        // Calls that bound each variable. A variable can occur in several
        // parameters, so counting its instances would let one caller that
        // binds it twice hide another caller that binds it not at all.
        let mut binding_calls = HashMap::<TypeVarId, HashSet<usize>>::new();
        for (call_index, args) in call_args.iter().enumerate() {
            let mut call_instances = HashMap::<TypeVarId, Vec<(Type, crate::lexer::Span)>>::new();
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
                || typed_instances.iter().any(|(ty, _)| {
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
            let Some((first, _)) = iter.next() else {
                continue;
            };
            if iter.any(|(other, _)| probe.unify(first, other).is_err()) {
                conflicting.insert(var);
                let mut sorted = typed_instances;
                sorted.sort_by_key(|(_, span)| (span.file_path.clone(), span.start));
                sites.insert(var, sorted);
            }
        }
    }
    CallerConflicts {
        vars: conflicting,
        sites,
    }
}

/// After inference, every direct call to a non-generic function must agree with
/// its final parameter types. Caller seeding is unchecked, so a disagreement
/// that inference could not generalize away is reported here, not in codegen.
pub(in crate::infer) fn check_monomorphic_call_arguments(
    hir: &PartialHir,
) -> Vec<crate::lower::ResolveError> {
    let mut errors = Vec::new();
    let mut calls = collect_call_arguments(hir).into_iter().collect::<Vec<_>>();
    calls.sort_by_key(|(id, _)| *id);
    for (function_id, call_args) in calls {
        let Some(function) = hir.functions.get(&function_id) else {
            continue;
        };
        if !function.generic_params.is_empty() {
            continue;
        }
        for args in call_args {
            for (param, (arg, span)) in function.params.iter().zip(args) {
                let expected = hir.engine.resolve(&param.ty);
                let actual = hir.engine.resolve(&arg);
                let unresolved = |ty: &Type| {
                    crate::type_services::visit::type_any(ty, |ty| {
                        matches!(ty, Type::TypeVar(_) | Type::Generic(_))
                    })
                };
                if unresolved(&expected) || unresolved(&actual) {
                    continue;
                }
                let mut probe = hir.engine.clone_for_probe();
                if let Err(error) = probe.unify(&expected, &actual) {
                    errors.push(crate::lower::ResolveError::with_span_code(
                        format!(
                            "argument to '{}' does not match its inferred parameter type: {}",
                            function.name,
                            error.render(&hir.engine)
                        ),
                        span,
                        crate::diagnostic::DiagnosticCode::Type,
                    ));
                }
            }
        }
    }
    errors
}
