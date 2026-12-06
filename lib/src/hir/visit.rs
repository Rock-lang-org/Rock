//! Phase-generic immutable and mutable HIR visitors.
//!
//! All exhaustive recursive traversals over HIR bodies, signatures, patterns,
//! and call/method targets should build on [`HirVisitor`] or [`HirMutVisitor`]
//! rather than hand-rolling `match &expr.kind` boilerplate.

use super::*;

/// Read-only recursive visitor over HIR parameterized by [`HirPhase`].
///
/// Override any `visit_*` method to inspect or short-circuit a node; call the
/// matching `walk_*` free function to continue traversing its children.
pub trait HirVisitor<P: HirPhase>: Sized {
    fn visit_type(&mut self, _ty: &Type) {}

    fn visit_generic_param_id(&mut self, _param: GenericParamId) {}

    /// Called when a local binding is introduced by a parameter, `let`, `for`,
    /// closure parameter, or pattern binding.
    fn bind_local(&mut self, _name: &str, _local: HirLocalId) {}

    fn visit_var_ref(&mut self, _var: &HirVarRef) {}

    fn visit_call_target(&mut self, target: &HirCallTarget) {
        walk_call_target(self, target);
    }

    fn visit_method_target(&mut self, target: &HirMethodCallTarget) {
        walk_method_target(self, target);
    }

    fn visit_generic_bounds(&mut self, bounds: &HirGenericBounds) {
        walk_generic_bounds(self, bounds);
    }

    fn visit_pattern(&mut self, pattern: &HirPattern) {
        walk_pattern(self, pattern);
    }

    fn visit_stmt(&mut self, stmt: &HirStmtFor<P>) {
        walk_stmt(self, stmt);
    }

    fn visit_block(&mut self, block: &HirBlockFor<P>) {
        walk_block(self, block);
    }

    fn visit_expr(&mut self, expr: &HirExprFor<P>) {
        walk_expr(self, expr);
    }

    fn visit_function(&mut self, function: &HirFunctionFor<P>) {
        walk_function(self, function);
    }

    #[allow(dead_code)]
    fn visit_impl(&mut self, imp: &HirImplFor<P>) {
        walk_impl(self, imp);
    }

    #[allow(dead_code)]
    fn visit_trait(&mut self, tr: &HirTraitFor<P>) {
        walk_trait(self, tr);
    }

    #[allow(dead_code)]
    fn visit_program(&mut self, program: &HirProgramFor<P>) {
        walk_program(self, program);
    }
}

pub fn walk_call_target<P: HirPhase, V: HirVisitor<P>>(visitor: &mut V, target: &HirCallTarget) {
    if let HirCallTarget::StaticMethod(target) = target {
        visitor.visit_type(&target.owner_ty);
        visitor.visit_method_target(&target.method);
    }
}

pub fn walk_method_target<P: HirPhase, V: HirVisitor<P>>(
    visitor: &mut V,
    target: &HirMethodCallTarget,
) {
    for ty in target.trait_args() {
        visitor.visit_type(ty);
    }
    if let Some(self_ty) = target.trait_self_ty() {
        visitor.visit_type(self_ty);
    }
    for binding in target
        .owner_substitution
        .iter()
        .chain(&target.method_substitution)
    {
        visitor.visit_generic_param_id(binding.param);
        visitor.visit_type(&binding.ty);
    }
}

pub fn walk_generic_bounds<P: HirPhase, V: HirVisitor<P>>(
    visitor: &mut V,
    bounds: &HirGenericBounds,
) {
    for (param, trait_bounds) in bounds {
        visitor.visit_generic_param_id(*param);
        for bound in trait_bounds {
            for ty in &bound.type_args {
                visitor.visit_type(ty);
            }
        }
    }
    for predicate in &bounds.predicates {
        match predicate {
            crate::types::Predicate::Trait { subject, args, .. } => {
                visitor.visit_type(subject);
                for arg in args {
                    visitor.visit_type(arg);
                }
            }
        }
    }
}

pub fn walk_pattern<P: HirPhase, V: HirVisitor<P>>(visitor: &mut V, pattern: &HirPattern) {
    match pattern {
        HirPattern::Wildcard | HirPattern::Literal(_) | HirPattern::Const(_) => {}
        HirPattern::Binding { name, local_id, .. } => visitor.bind_local(name, *local_id),
        HirPattern::Deref(inner) => visitor.visit_pattern(inner),
        HirPattern::Tuple(patterns)
        | HirPattern::Array { patterns, .. }
        | HirPattern::Enum(_, _, _, patterns)
        | HirPattern::Or(patterns) => {
            for pattern in patterns {
                visitor.visit_pattern(pattern);
            }
        }
        HirPattern::Struct(_, _, type_args, fields) => {
            for ty in type_args {
                visitor.visit_type(ty);
            }
            for field in fields {
                visitor.visit_pattern(&field.pattern);
            }
        }
    }
}

pub fn walk_stmt<P: HirPhase, V: HirVisitor<P>>(visitor: &mut V, stmt: &HirStmtFor<P>) {
    match stmt {
        HirStmtFor::Let {
            name,
            local_id,
            ty,
            value,
            ..
        } => {
            visitor.visit_type(ty);
            visitor.visit_expr(value);
            visitor.bind_local(name, *local_id);
        }
        HirStmtFor::Expr(expr) | HirStmtFor::Return(Some(expr)) | HirStmtFor::Break(Some(expr)) => {
            visitor.visit_expr(expr)
        }
        HirStmtFor::Return(None) | HirStmtFor::Break(None) | HirStmtFor::Continue => {}
    }
}

pub fn walk_block<P: HirPhase, V: HirVisitor<P>>(visitor: &mut V, block: &HirBlockFor<P>) {
    visitor.visit_type(&block.ty);
    for stmt in &block.stmts {
        visitor.visit_stmt(stmt);
    }
}

pub fn walk_expr<P: HirPhase, V: HirVisitor<P>>(visitor: &mut V, expr: &HirExprFor<P>) {
    visitor.visit_type(&expr.ty);
    match &expr.kind {
        HirExprKindFor::IntLiteral(_)
        | HirExprKindFor::FloatLiteral(_)
        | HirExprKindFor::BoolLiteral(_)
        | HirExprKindFor::StringLiteral(_)
        | HirExprKindFor::CharLiteral(_)
        | HirExprKindFor::Unit
        | HirExprKindFor::Var(_)
        | HirExprKindFor::Const(_) => {}
        HirExprKindFor::ConstParam(param) => visitor.visit_generic_param_id(*param),
        HirExprKindFor::ResolvedVar(reference) => visitor.visit_var_ref(reference),
        HirExprKindFor::ArrayLiteral(elems)
        | HirExprKindFor::TupleLiteral(elems)
        | HirExprKindFor::EnumVariant(_, _, elems, _)
        | HirExprKindFor::Intrinsic { args: elems, .. } => {
            for elem in elems {
                visitor.visit_expr(elem);
            }
        }
        HirExprKindFor::ArrayRepeat(value, len) => {
            visitor.visit_expr(value);
            if let crate::types::ArrayLen::Param(param) = len {
                visitor.visit_generic_param_id(*param);
            }
        }
        HirExprKindFor::FieldAccess(inner, _, _)
        | HirExprKindFor::TupleIndex(inner, _)
        | HirExprKindFor::UnaryOp(_, inner)
        | HirExprKindFor::Ref(_, inner)
        | HirExprKindFor::Deref(inner) => visitor.visit_expr(inner),
        HirExprKindFor::Cast(inner, ty) => {
            visitor.visit_expr(inner);
            visitor.visit_type(ty);
        }
        HirExprKindFor::BinOp(_, lhs, rhs) | HirExprKindFor::Assign(lhs, rhs) => {
            visitor.visit_expr(lhs);
            visitor.visit_expr(rhs);
        }
        HirExprKindFor::Call(func, args, target) => {
            visitor.visit_expr(func);
            for arg in args {
                visitor.visit_expr(arg);
            }
            if let Some(target) = target {
                visitor.visit_call_target(target);
            }
        }
        HirExprKindFor::MethodCall(recv, _, args, _, target) => {
            visitor.visit_expr(recv);
            for arg in args {
                visitor.visit_expr(arg);
            }
            if let Some(target) = P::method_authority(target) {
                visitor.visit_method_target(target);
            }
        }
        HirExprKindFor::Try {
            expr,
            branch_method,
            branch_target,
            from_residual_target,
            output_ty,
            residual_ty,
            return_ty,
            ..
        } => {
            visitor.visit_expr(expr);
            if let Some(target) = P::method_authority(branch_method) {
                visitor.visit_method_target(target);
            }
            if let Some(target) = branch_target {
                visitor.visit_call_target(target);
            }
            if let Some(target) = P::residual_authority(from_residual_target) {
                visitor.visit_call_target(target);
            }
            visitor.visit_type(output_ty);
            visitor.visit_type(residual_ty);
            visitor.visit_type(return_ty);
        }
        HirExprKindFor::StructLiteral(_, _, fields) => {
            for field in fields {
                visitor.visit_expr(&field.value);
            }
        }
        HirExprKindFor::If {
            condition,
            then_branch,
            else_branch,
        } => {
            visitor.visit_expr(condition);
            visitor.visit_block(then_branch);
            if let Some(else_branch) = else_branch {
                visitor.visit_block(else_branch);
            }
        }
        HirExprKindFor::Match { scrutinee, arms } => {
            visitor.visit_expr(scrutinee);
            for arm in arms {
                visitor.visit_pattern(&arm.pattern);
                if let Some(guard) = &arm.guard {
                    visitor.visit_expr(guard);
                }
                visitor.visit_block(&arm.body);
            }
        }
        HirExprKindFor::While { condition, body } => {
            visitor.visit_expr(condition);
            visitor.visit_block(body);
        }
        HirExprKindFor::For {
            var,
            local_id,
            iter,
            body,
        } => {
            visitor.visit_expr(iter);
            visitor.bind_local(var, *local_id);
            visitor.visit_block(body);
        }
        HirExprKindFor::Loop(body)
        | HirExprKindFor::Block(body)
        | HirExprKindFor::UnsafeBlock(body) => visitor.visit_block(body),
        HirExprKindFor::Lambda {
            params,
            body,
            captures,
        } => {
            for param in params {
                visitor.visit_type(&param.ty);
                visitor.bind_local(&param.name, param.local_id);
            }
            for capture in captures {
                visitor.visit_type(&capture.ty);
            }
            visitor.visit_block(body);
        }
    }
}

pub fn walk_function<P: HirPhase, V: HirVisitor<P>>(visitor: &mut V, function: &HirFunctionFor<P>) {
    for param in &function.generic_params {
        visitor.visit_generic_param_id(param.id);
        if let Some(default) = &param.default {
            visitor.visit_type(default);
        }
    }
    visitor.visit_generic_bounds(&function.generic_bounds);
    for param in &function.params {
        visitor.visit_type(&param.ty);
        visitor.bind_local(&param.name, param.local_id);
    }
    visitor.visit_type(&function.ret_type);
    visitor.visit_block(&function.body);
}

#[allow(dead_code)]
pub fn walk_impl<P: HirPhase, V: HirVisitor<P>>(visitor: &mut V, imp: &HirImplFor<P>) {
    for param in imp.type_generics.iter().chain(&imp.trait_generics) {
        visitor.visit_generic_param_id(param.id);
        if let Some(default) = &param.default {
            visitor.visit_type(default);
        }
    }
    imp.receiver_pattern
        .visit_types(&mut |ty| visitor.visit_type(ty));
    for ty in &imp.trait_arg_types {
        visitor.visit_type(ty);
    }
    for assoc in &imp.associated_types {
        visitor.visit_type(&assoc.ty);
    }
    visitor.visit_generic_bounds(&imp.bounds);
    for method in imp.methods.values() {
        visitor.visit_function(method);
    }
}

#[allow(dead_code)]
pub fn walk_trait<P: HirPhase, V: HirVisitor<P>>(visitor: &mut V, tr: &HirTraitFor<P>) {
    for param in tr.generic_params.iter().chain(tr.target.iter()) {
        visitor.visit_generic_param_id(param.id);
        if let Some(default) = &param.default {
            visitor.visit_type(default);
        }
    }
    for predicate in &tr.predicates {
        match predicate {
            crate::types::Predicate::Trait { subject, args, .. } => {
                visitor.visit_type(subject);
                for arg in args {
                    visitor.visit_type(arg);
                }
            }
        }
    }
    for sig in tr.signatures.values() {
        for param in &sig.generic_params {
            visitor.visit_generic_param_id(param.id);
            if let Some(default) = &param.default {
                visitor.visit_type(default);
            }
        }
        visitor.visit_generic_bounds(&sig.generic_bounds);
        for ty in &sig.params {
            visitor.visit_type(ty);
        }
        visitor.visit_type(&sig.ret);
    }
    for method in tr.methods.values() {
        visitor.visit_function(method);
    }
}

#[allow(dead_code)]
pub fn walk_program<P: HirPhase, V: HirVisitor<P>>(visitor: &mut V, program: &HirProgramFor<P>) {
    for function in program.functions.values() {
        visitor.visit_function(function);
    }
    for imp in program.impls.values() {
        visitor.visit_impl(imp);
    }
    for tr in program.traits.values() {
        visitor.visit_trait(tr);
    }
}

/// In-place mutable recursive visitor over HIR parameterized by [`HirPhase`].
///
/// Override any `visit_*_mut` method to rewrite nodes or fields; call the
/// matching `walk_*_mut` free function to recurse into children.
pub trait HirMutVisitor<P: HirPhase>: Sized {
    fn visit_type_mut(&mut self, _ty: &mut Type) {}

    fn visit_generic_param_id_mut(&mut self, _param: &mut GenericParamId) {}

    fn visit_var_ref_mut(&mut self, _var: &mut HirVarRef) {}

    fn visit_call_target_mut(&mut self, target: &mut HirCallTarget) {
        walk_call_target_mut(self, target);
    }

    fn visit_method_target_mut(&mut self, target: &mut HirMethodCallTarget) {
        walk_method_target_mut(self, target);
    }

    fn visit_generic_bounds_mut(&mut self, bounds: &mut HirGenericBounds) {
        walk_generic_bounds_mut(self, bounds);
    }

    fn visit_pattern_mut(&mut self, pattern: &mut HirPattern) {
        walk_pattern_mut(self, pattern);
    }

    fn visit_stmt_mut(&mut self, stmt: &mut HirStmtFor<P>) {
        walk_stmt_mut(self, stmt);
    }

    fn visit_block_mut(&mut self, block: &mut HirBlockFor<P>) {
        walk_block_mut(self, block);
    }

    fn visit_expr_mut(&mut self, expr: &mut HirExprFor<P>) {
        walk_expr_mut(self, expr);
    }

    fn visit_function_mut(&mut self, function: &mut HirFunctionFor<P>) {
        walk_function_mut(self, function);
    }

    #[allow(dead_code)]
    fn visit_impl_mut(&mut self, imp: &mut HirImplFor<P>) {
        walk_impl_mut(self, imp);
    }

    #[allow(dead_code)]
    fn visit_trait_mut(&mut self, tr: &mut HirTraitFor<P>) {
        walk_trait_mut(self, tr);
    }

    #[allow(dead_code)]
    fn visit_program_mut(&mut self, program: &mut HirProgramFor<P>) {
        walk_program_mut(self, program);
    }
}

pub fn walk_call_target_mut<P: HirPhase, V: HirMutVisitor<P>>(
    visitor: &mut V,
    target: &mut HirCallTarget,
) {
    if let HirCallTarget::StaticMethod(target) = target {
        visitor.visit_type_mut(&mut target.owner_ty);
        visitor.visit_method_target_mut(&mut target.method);
    }
}

pub fn walk_method_target_mut<P: HirPhase, V: HirMutVisitor<P>>(
    visitor: &mut V,
    target: &mut HirMethodCallTarget,
) {
    if let Some(trait_args) = target.trait_args_mut() {
        for ty in trait_args {
            visitor.visit_type_mut(ty);
        }
    }
    if let HirSelectedMethodTarget::TraitMethod {
        self_ty: Some(self_ty),
        ..
    } = &mut target.target
    {
        visitor.visit_type_mut(self_ty);
    }
    for binding in target
        .owner_substitution
        .iter_mut()
        .chain(target.method_substitution.iter_mut())
    {
        visitor.visit_generic_param_id_mut(&mut binding.param);
        visitor.visit_type_mut(&mut binding.ty);
    }
}

pub fn walk_generic_bounds_mut<P: HirPhase, V: HirMutVisitor<P>>(
    visitor: &mut V,
    bounds: &mut HirGenericBounds,
) {
    let old_map = std::mem::take(&mut **bounds);
    for (mut param, mut trait_bounds) in old_map {
        visitor.visit_generic_param_id_mut(&mut param);
        for bound in &mut trait_bounds {
            for ty in &mut bound.type_args {
                visitor.visit_type_mut(ty);
            }
        }
        bounds.entry(param).or_default().extend(trait_bounds);
    }
    for predicate in &mut bounds.predicates {
        match predicate {
            crate::types::Predicate::Trait { subject, args, .. } => {
                visitor.visit_type_mut(subject);
                for arg in args {
                    visitor.visit_type_mut(arg);
                }
            }
        }
    }
}

pub fn walk_pattern_mut<P: HirPhase, V: HirMutVisitor<P>>(
    visitor: &mut V,
    pattern: &mut HirPattern,
) {
    match pattern {
        HirPattern::Wildcard
        | HirPattern::Binding { .. }
        | HirPattern::Literal(_)
        | HirPattern::Const(_) => {}
        HirPattern::Deref(inner) => visitor.visit_pattern_mut(inner),
        HirPattern::Tuple(patterns)
        | HirPattern::Array { patterns, .. }
        | HirPattern::Enum(_, _, _, patterns)
        | HirPattern::Or(patterns) => {
            for pattern in patterns {
                visitor.visit_pattern_mut(pattern);
            }
        }
        HirPattern::Struct(_, _, type_args, fields) => {
            for ty in type_args {
                visitor.visit_type_mut(ty);
            }
            for field in fields {
                visitor.visit_pattern_mut(&mut field.pattern);
            }
        }
    }
}

pub fn walk_stmt_mut<P: HirPhase, V: HirMutVisitor<P>>(visitor: &mut V, stmt: &mut HirStmtFor<P>) {
    match stmt {
        HirStmtFor::Let { ty, value, .. } => {
            visitor.visit_type_mut(ty);
            visitor.visit_expr_mut(value);
        }
        HirStmtFor::Expr(expr) | HirStmtFor::Return(Some(expr)) | HirStmtFor::Break(Some(expr)) => {
            visitor.visit_expr_mut(expr)
        }
        HirStmtFor::Return(None) | HirStmtFor::Break(None) | HirStmtFor::Continue => {}
    }
}

pub fn walk_block_mut<P: HirPhase, V: HirMutVisitor<P>>(
    visitor: &mut V,
    block: &mut HirBlockFor<P>,
) {
    visitor.visit_type_mut(&mut block.ty);
    for stmt in &mut block.stmts {
        visitor.visit_stmt_mut(stmt);
    }
}

pub fn walk_expr_mut<P: HirPhase, V: HirMutVisitor<P>>(visitor: &mut V, expr: &mut HirExprFor<P>) {
    visitor.visit_type_mut(&mut expr.ty);
    match &mut expr.kind {
        HirExprKindFor::IntLiteral(_)
        | HirExprKindFor::FloatLiteral(_)
        | HirExprKindFor::BoolLiteral(_)
        | HirExprKindFor::StringLiteral(_)
        | HirExprKindFor::CharLiteral(_)
        | HirExprKindFor::Unit
        | HirExprKindFor::Var(_)
        | HirExprKindFor::Const(_) => {}
        HirExprKindFor::ConstParam(param) => visitor.visit_generic_param_id_mut(param),
        HirExprKindFor::ResolvedVar(reference) => visitor.visit_var_ref_mut(reference),
        HirExprKindFor::ArrayLiteral(elems)
        | HirExprKindFor::TupleLiteral(elems)
        | HirExprKindFor::EnumVariant(_, _, elems, _)
        | HirExprKindFor::Intrinsic { args: elems, .. } => {
            for elem in elems {
                visitor.visit_expr_mut(elem);
            }
        }
        HirExprKindFor::ArrayRepeat(value, len) => {
            visitor.visit_expr_mut(value);
            if let crate::types::ArrayLen::Param(param) = len {
                visitor.visit_generic_param_id_mut(param);
            }
        }
        HirExprKindFor::FieldAccess(inner, _, _)
        | HirExprKindFor::TupleIndex(inner, _)
        | HirExprKindFor::UnaryOp(_, inner)
        | HirExprKindFor::Ref(_, inner)
        | HirExprKindFor::Deref(inner) => visitor.visit_expr_mut(inner),
        HirExprKindFor::Cast(inner, ty) => {
            visitor.visit_expr_mut(inner);
            visitor.visit_type_mut(ty);
        }
        HirExprKindFor::BinOp(_, lhs, rhs) | HirExprKindFor::Assign(lhs, rhs) => {
            visitor.visit_expr_mut(lhs);
            visitor.visit_expr_mut(rhs);
        }
        HirExprKindFor::Call(func, args, target) => {
            visitor.visit_expr_mut(func);
            for arg in args {
                visitor.visit_expr_mut(arg);
            }
            if let Some(target) = target {
                visitor.visit_call_target_mut(target);
            }
        }
        HirExprKindFor::MethodCall(recv, _, args, _, target) => {
            visitor.visit_expr_mut(recv);
            for arg in args {
                visitor.visit_expr_mut(arg);
            }
            if let Some(target) = P::method_authority_mut(target) {
                visitor.visit_method_target_mut(target);
            }
        }
        HirExprKindFor::Try {
            expr,
            branch_method,
            branch_target,
            from_residual_target,
            output_ty,
            residual_ty,
            return_ty,
            ..
        } => {
            visitor.visit_expr_mut(expr);
            if let Some(target) = P::method_authority_mut(branch_method) {
                visitor.visit_method_target_mut(target);
            }
            if let Some(target) = branch_target {
                visitor.visit_call_target_mut(target);
            }
            if let Some(target) = P::residual_authority_mut(from_residual_target) {
                visitor.visit_call_target_mut(target);
            }
            visitor.visit_type_mut(output_ty);
            visitor.visit_type_mut(residual_ty);
            visitor.visit_type_mut(return_ty);
        }
        HirExprKindFor::StructLiteral(_, _, fields) => {
            for field in fields {
                visitor.visit_expr_mut(&mut field.value);
            }
        }
        HirExprKindFor::If {
            condition,
            then_branch,
            else_branch,
        } => {
            visitor.visit_expr_mut(condition);
            visitor.visit_block_mut(then_branch);
            if let Some(else_branch) = else_branch {
                visitor.visit_block_mut(else_branch);
            }
        }
        HirExprKindFor::Match { scrutinee, arms } => {
            visitor.visit_expr_mut(scrutinee);
            for arm in arms {
                visitor.visit_pattern_mut(&mut arm.pattern);
                if let Some(guard) = &mut arm.guard {
                    visitor.visit_expr_mut(guard);
                }
                visitor.visit_block_mut(&mut arm.body);
            }
        }
        HirExprKindFor::While { condition, body } => {
            visitor.visit_expr_mut(condition);
            visitor.visit_block_mut(body);
        }
        HirExprKindFor::For { iter, body, .. } => {
            visitor.visit_expr_mut(iter);
            visitor.visit_block_mut(body);
        }
        HirExprKindFor::Loop(body)
        | HirExprKindFor::Block(body)
        | HirExprKindFor::UnsafeBlock(body) => visitor.visit_block_mut(body),
        HirExprKindFor::Lambda {
            params,
            body,
            captures,
        } => {
            for param in params {
                visitor.visit_type_mut(&mut param.ty);
            }
            for capture in captures {
                visitor.visit_type_mut(&mut capture.ty);
            }
            visitor.visit_block_mut(body);
        }
    }
}

pub fn walk_function_mut<P: HirPhase, V: HirMutVisitor<P>>(
    visitor: &mut V,
    function: &mut HirFunctionFor<P>,
) {
    for param in &mut function.generic_params {
        visitor.visit_generic_param_id_mut(&mut param.id);
        if let Some(default) = &mut param.default {
            visitor.visit_type_mut(default);
        }
    }
    visitor.visit_generic_bounds_mut(&mut function.generic_bounds);
    for param in &mut function.params {
        visitor.visit_type_mut(&mut param.ty);
    }
    visitor.visit_type_mut(&mut function.ret_type);
    visitor.visit_block_mut(&mut function.body);
}

#[allow(dead_code)]
pub fn walk_impl_mut<P: HirPhase, V: HirMutVisitor<P>>(visitor: &mut V, imp: &mut HirImplFor<P>) {
    for param in imp
        .type_generics
        .iter_mut()
        .chain(imp.trait_generics.iter_mut())
    {
        visitor.visit_generic_param_id_mut(&mut param.id);
        if let Some(default) = &mut param.default {
            visitor.visit_type_mut(default);
        }
    }
    imp.receiver_pattern
        .visit_types_mut(&mut |ty| visitor.visit_type_mut(ty));
    for ty in &mut imp.trait_arg_types {
        visitor.visit_type_mut(ty);
    }
    for assoc in &mut imp.associated_types {
        visitor.visit_type_mut(&mut assoc.ty);
    }
    visitor.visit_generic_bounds_mut(&mut imp.bounds);
    for method in imp.methods.values_mut() {
        visitor.visit_function_mut(method);
    }
}

#[allow(dead_code)]
pub fn walk_trait_mut<P: HirPhase, V: HirMutVisitor<P>>(visitor: &mut V, tr: &mut HirTraitFor<P>) {
    for param in tr.generic_params.iter_mut().chain(tr.target.iter_mut()) {
        visitor.visit_generic_param_id_mut(&mut param.id);
        if let Some(default) = &mut param.default {
            visitor.visit_type_mut(default);
        }
    }
    for predicate in &mut tr.predicates {
        match predicate {
            crate::types::Predicate::Trait { subject, args, .. } => {
                visitor.visit_type_mut(subject);
                for arg in args {
                    visitor.visit_type_mut(arg);
                }
            }
        }
    }
    for sig in tr.signatures.values_mut() {
        for param in &mut sig.generic_params {
            visitor.visit_generic_param_id_mut(&mut param.id);
            if let Some(default) = &mut param.default {
                visitor.visit_type_mut(default);
            }
        }
        visitor.visit_generic_bounds_mut(&mut sig.generic_bounds);
        for ty in &mut sig.params {
            visitor.visit_type_mut(ty);
        }
        visitor.visit_type_mut(&mut sig.ret);
    }
    for method in tr.methods.values_mut() {
        visitor.visit_function_mut(method);
    }
}

#[allow(dead_code)]
pub fn walk_program_mut<P: HirPhase, V: HirMutVisitor<P>>(
    visitor: &mut V,
    program: &mut HirProgramFor<P>,
) {
    for function in program.functions.values_mut() {
        visitor.visit_function_mut(function);
    }
    for imp in program.impls.values_mut() {
        visitor.visit_impl_mut(imp);
    }
    for tr in program.traits.values_mut() {
        visitor.visit_trait_mut(tr);
    }
}

struct TypeMutAdapter<F>(F);

impl<P: HirPhase, F: FnMut(&mut Type)> HirMutVisitor<P> for TypeMutAdapter<F> {
    fn visit_type_mut(&mut self, ty: &mut Type) {
        (self.0)(ty);
    }
}

/// Applies `f` to every [`Type`] occurring anywhere inside `block`.
pub fn visit_block_types_mut<P: HirPhase>(block: &mut HirBlockFor<P>, f: impl FnMut(&mut Type)) {
    TypeMutAdapter(f).visit_block_mut(block);
}

/// Applies `f` to every [`Type`] occurring anywhere inside `function`
/// (generic defaults, bounds, parameters, return type, and body).
pub fn visit_function_types_mut<P: HirPhase>(
    function: &mut HirFunctionFor<P>,
    f: impl FnMut(&mut Type),
) {
    TypeMutAdapter(f).visit_function_mut(function);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::{CrateId, LocalDefId};

    #[test]
    fn visitor_and_mut_visitor_traverse_types_locals_and_generic_params() {
        let old_owner = DefId::new(CrateId(0), LocalDefId(1));
        let new_owner = DefId::new(CrateId(0), LocalDefId(9));
        let param_id = GenericParamId {
            owner: old_owner,
            index: 0,
        };
        let mut func = HirFunction {
            id: old_owner,
            name: "demo".to_string(),
            generic_params: vec![crate::types::GenericParamDecl::type_param(param_id, "T")],
            generic_bounds: HirGenericBounds::new(),
            params: vec![HirParam {
                name: "x".to_string(),
                local_id: HirLocalId(0),
                ty: Type::Generic(param_id),
                mutable: false,
                is_ref: false,
            }],
            ret_type: Type::Generic(param_id),
            body: HirBlock {
                ty: Type::Generic(param_id),
                stmts: vec![HirStmt::Let {
                    name: "y".to_string(),
                    local_id: HirLocalId(1),
                    ty: Type::Generic(param_id),
                    mutable: false,
                    value: HirExpr {
                        kind: HirExprKind::ArrayRepeat(
                            Box::new(HirExpr {
                                kind: HirExprKind::ConstParam(param_id),
                                ty: Type::U64,
                                span: Span::test(),
                            }),
                            crate::types::ArrayLen::Param(param_id),
                        ),
                        ty: Type::Generic(param_id),
                        span: Span::test(),
                    },
                }],
            },
            is_curried: false,
            is_method: false,
            self_receiver: None,
            is_unsafe: false,
        };

        #[derive(Default)]
        struct Collector {
            locals: Vec<String>,
            generic_params: usize,
            types: usize,
        }

        impl HirVisitor<UnresolvedHir> for Collector {
            fn visit_type(&mut self, _ty: &Type) {
                self.types += 1;
            }
            fn visit_generic_param_id(&mut self, _param: GenericParamId) {
                self.generic_params += 1;
            }
            fn bind_local(&mut self, name: &str, _local: HirLocalId) {
                self.locals.push(name.to_string());
            }
        }

        let mut collector = Collector::default();
        collector.visit_function(&func);
        assert_eq!(collector.locals, vec!["x", "y"]);
        assert_eq!(collector.generic_params, 3);
        assert!(collector.types >= 6);

        struct OwnerRewriter {
            old_owner: DefId,
            new_owner: DefId,
        }

        impl HirMutVisitor<UnresolvedHir> for OwnerRewriter {
            fn visit_type_mut(&mut self, ty: &mut Type) {
                let (old, new) = (self.old_owner, self.new_owner);
                ty.remap_def_ids(&mut |id| if id == old { new } else { id });
            }
            fn visit_generic_param_id_mut(&mut self, param: &mut GenericParamId) {
                if param.owner == self.old_owner {
                    param.owner = self.new_owner;
                }
            }
        }

        OwnerRewriter {
            old_owner,
            new_owner,
        }
        .visit_function_mut(&mut func);

        assert_eq!(func.generic_params[0].id.owner, new_owner);
        assert_eq!(
            func.ret_type,
            Type::Generic(GenericParamId {
                owner: new_owner,
                index: 0,
            })
        );
        match &func.body.stmts[0] {
            HirStmt::Let { value, .. } => match &value.kind {
                HirExprKind::ArrayRepeat(inner, crate::types::ArrayLen::Param(len_param)) => {
                    assert_eq!(len_param.owner, new_owner);
                    assert!(matches!(
                        inner.kind,
                        HirExprKind::ConstParam(p) if p.owner == new_owner
                    ));
                }
                other => panic!("unexpected expr kind: {other:?}"),
            },
            other => panic!("unexpected stmt: {other:?}"),
        }
    }
}
