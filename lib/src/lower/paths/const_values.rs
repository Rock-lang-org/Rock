//! Uses of `const` items. A const has no address: each use is its value,
//! evaluated during collection, written out as a literal expression or
//! pattern. A trait const read through a generic parameter (`T::MAX`) is the
//! exception, since its impl is chosen at monomorphization: it is a call of
//! the zero-argument associated function the const is.

use crate::ast;
use crate::hir::*;
use crate::ids::DefId;
use crate::lexer::Span;
use crate::lower::resolution::LowerResolutionContext;
use crate::lower::Lowerer;
use crate::types::Type;

impl Lowerer {
    /// The const a value path names, if it names one.
    pub(crate) fn const_for_value_path(&mut self, names: &[String]) -> Option<DefId> {
        let id = match names {
            [] => return None,
            [name] => match LowerResolutionContext::new(self)
                .resolve_identifier_value(name)?
                .target
            {
                Some(HirVarTarget::Function(id)) => id,
                _ => return None,
            },
            _ => {
                let qualified = LowerResolutionContext::new(self)
                    .resolve_qualified_value_path(names)
                    .and_then(|resolved| match resolved.target {
                        Some(HirVarTarget::Function(id)) => Some(id),
                        _ => None,
                    });
                match qualified {
                    Some(id) => id,
                    None => self.concrete_associated_const(names)?,
                }
            }
        };
        self.env.consts.contains_key(&id).then_some(id)
    }

    /// The impl const `Owner::NAME` names for a concrete owner type.
    fn concrete_associated_const(&mut self, names: &[String]) -> Option<DefId> {
        if !ast::is_const_member_name(names.last()?) {
            return None;
        }
        let resolved = LowerResolutionContext::new(self)
            .resolve_static_method_path(names)
            .ok()??;
        resolved.target.impl_id()?;
        resolved.target.method_id()
    }

    /// The value of const `id` used at `span`.
    pub(crate) fn const_use_expr(&mut self, id: DefId, span: Span) -> Option<HirExpr> {
        let value = self.env.consts.get(&id)?.clone();
        self.record_source_reference(
            span.clone(),
            crate::source_map::SourceSymbol::Definition(id),
        );
        Some(value.value.to_expr(&value.ty, span))
    }

    /// A const named through a static path (`Owner::NAME`, `T::NAME`): its
    /// value once the impl is known, otherwise a call of the associated
    /// function, resolved at monomorphization. `None` for a function.
    pub(crate) fn static_const_member(
        &mut self,
        callee: &HirExpr,
        target: &HirStaticMethodTarget,
    ) -> Option<HirExpr> {
        let HirExprKind::ResolvedVar(reference) = &callee.kind else {
            return None;
        };
        let member = reference.name.rsplit("::").next()?;
        if !ast::is_const_member_name(member) {
            return None;
        }
        if target.method.impl_id().is_some() {
            if let Some(method_id) = target.method.method_id() {
                if let Some(expr) = self.const_use_expr(method_id, callee.span.clone()) {
                    return Some(expr);
                }
            }
        }
        let Type::Function { ret, .. } = &callee.ty else {
            return None;
        };
        Some(HirExpr {
            ty: ret.as_ref().clone(),
            kind: HirExprKind::Call(
                Box::new(callee.clone()),
                Vec::new(),
                Some(HirCallTarget::StaticMethod(target.clone())),
            ),
            span: callee.span.clone(),
        })
    }

    /// A pattern that names a const (`EMPTY => ...`): it matches the const's
    /// value. `None` when the pattern names something else.
    pub(crate) fn const_pattern(
        &mut self,
        pattern: &ast::InstancePattern,
        expected_ty: &Type,
    ) -> Option<HirPattern> {
        if !matches!(
            &pattern.args,
            ast::FieldsPatternOrArgumentsPattern::Arguments(args) if args.is_empty()
        ) {
            return None;
        }
        let names = crate::lower::path_names(&pattern.name.path);
        let span = Lowerer::full_path_span(&pattern.name.path);
        let Some(id) = self.const_for_value_path(&names) else {
            if let [owner, member] = names.as_slice() {
                if ast::is_const_member_name(member)
                    && self.current_generic_param_id_for_name(owner).is_some()
                {
                    self.diagnostics.push_type_with_span(
                        format!(
                            "'{owner}::{member}' depends on a generic parameter, so it cannot be a pattern; compare it in a guard instead"
                        ),
                        span.clone(),
                    );
                    return Some(HirPattern::Wildcard);
                }
            }
            return None;
        };
        let value = self.env.consts.get(&id)?.clone();
        self.record_source_reference(
            span.clone(),
            crate::source_map::SourceSymbol::Definition(id),
        );
        if let Err(error) = self.engine.unify(expected_ty, &value.ty) {
            self.diagnostics.push_type_with_span(
                format!("pattern type mismatch: {}", error.render(&self.engine)),
                span,
            );
            return Some(HirPattern::Wildcard);
        }
        Some(value.value.to_pattern(&value.ty))
    }
}
