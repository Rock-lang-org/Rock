//! Operator method selection and unsafe-call reporting.

use crate::hir::*;
use crate::lexer::Span;
use crate::lower::Lowerer;
use crate::selection::{
    OperandMatch, ReceiverCandidate, SelectedMethod, SelectedOrigin, SelectionDiagnostic,
};
use crate::types::Type;
use std::collections::HashMap;

impl Lowerer {
    pub(super) fn autoref_operator_arg_for_selected_method(
        &mut self,
        arg: HirExpr,
        selected: &crate::selection::SelectedMethod,
        index: usize,
    ) -> HirExpr {
        let Some(param) = selected.substituted_params.get(index) else {
            return arg;
        };
        let expected_ty = self.resolve_projection_type(&param.ty);
        let resolved_arg_ty = self.resolve_projection_type(&self.engine.resolve(&arg.ty));

        if matches!(expected_ty, Type::Reference { mutable: false, .. })
            && expected_ty != resolved_arg_ty
        {
            let span = arg.span.clone();
            return HirExpr {
                ty: Type::Reference {
                    mutable: false,
                    inner: Box::new(resolved_arg_ty),
                },
                kind: HirExprKind::Ref(false, Box::new(arg)),
                span,
            };
        }

        arg
    }

    pub(super) fn operator_method_accepts_args(
        &self,
        selected: &crate::selection::SelectedMethod,
        args: &[HirExpr],
    ) -> bool {
        self.operator_args_match(selected, args).is_some()
    }

    /// How the operator method's parameters accept `args`, or `None` when they
    /// do not. Impls of one Self type may differ only in the right-hand side
    /// (`Add I64` and `Add &I64`); an exact parameter match must win over one
    /// that needs the argument auto-referenced.
    pub(super) fn operator_args_match(
        &self,
        selected: &crate::selection::SelectedMethod,
        args: &[HirExpr],
    ) -> Option<OperandMatch> {
        if selected.substituted_params.len() != args.len() {
            return None;
        }

        // Bound arguments belong to the caller: U and V are distinct rigid
        // types even when both instantiate the same trait member.
        let rigid_generics = matches!(selected.origin, SelectedOrigin::TraitBound { .. });
        if !rigid_generics
            && selected
                .substituted_params
                .iter()
                .any(|param| Self::type_has_unresolved_parameter(&param.ty))
        {
            return Some(OperandMatch::Inferred);
        }

        let mut subst = HashMap::new();
        selected
            .substituted_params
            .iter()
            .zip(args)
            .map(|(param, arg)| {
                let expected = self.resolve_projection_type(&param.ty);
                let actual = self.resolve_projection_type(&self.engine.resolve(&arg.ty));
                if !rigid_generics
                    && crate::selection::type_pattern_matches(&expected, &actual, &mut subst)
                {
                    return Some(OperandMatch::Exact);
                }
                let expects_reference = matches!(expected, Type::Reference { .. });
                if Self::type_accepts_inference_vars(&expected, &actual) {
                    // An undetermined argument settles on a by-value parameter
                    // before a reference one, as it did with a single impl.
                    return Some(if expects_reference {
                        OperandMatch::AutoRef
                    } else {
                        OperandMatch::Inferred
                    });
                }
                if let Type::Reference {
                    inner,
                    mutable: false,
                } = expected
                {
                    return ((!rigid_generics
                        && crate::selection::type_pattern_matches(&inner, &actual, &mut subst))
                        || Self::type_accepts_inference_vars(&inner, &actual))
                    .then_some(OperandMatch::AutoRef);
                }
                None
            })
            .try_fold(OperandMatch::Exact, |worst, rank| {
                rank.map(|rank| worst.max(rank))
            })
    }

    pub(super) fn report_unsafe_operator_method_call_if_needed(
        &mut self,
        method_func: &HirFunction,
        method_name: &str,
        span: Span,
    ) {
        if method_func.is_unsafe && !self.is_in_unsafe() {
            self.diagnostics.push_selection_with_span(
                format!(
                    "Call to unsafe function '{}' requires an unsafe block",
                    crate::type_services::display::short_item_name(method_name)
                ),
                span,
            );
        }
    }

    pub(super) fn report_unsafe_operator_function_call_if_needed(
        &mut self,
        target: Option<&HirVarTarget>,
        function_name: &str,
        span: Span,
    ) {
        let is_unsafe = match target {
            Some(HirVarTarget::Function(function_id)) => self
                .items
                .function(*function_id)
                .is_some_and(|func| func.is_unsafe),
            _ => crate::lower::resolution::LowerResolutionContext::new(self)
                .resolve_module_alias_or_item_id(function_name)
                .and_then(|id| self.items.function(id))
                .is_some_and(|func| func.is_unsafe),
        };

        if is_unsafe && !self.is_in_unsafe() {
            self.diagnostics.push_selection_with_span(
                format!(
                    "Call to unsafe function '{}' requires an unsafe block",
                    crate::type_services::display::short_item_name(function_name)
                ),
                span,
            );
        }
    }

    pub(super) fn ambiguous_operator_candidates(
        engine: &crate::infer::InferenceEngine,
        receiver: &Type,
        operation: &str,
        candidates: &[(crate::ids::DefId, Type, Type)],
    ) -> Result<bool, SelectionDiagnostic> {
        if candidates.is_empty() {
            return Ok(false);
        }
        let mut candidate_ids = candidates
            .iter()
            .map(|(impl_id, _, _)| *impl_id)
            .collect::<Vec<_>>();
        candidate_ids.sort();
        candidate_ids.dedup();
        Err(SelectionDiagnostic::AmbiguousCandidates {
            operation: operation.to_string(),
            receiver: engine.resolve(receiver),
            candidates: candidate_ids,
        })
    }

    pub(super) fn ambiguous_unary_operator_candidates(
        engine: &crate::infer::InferenceEngine,
        receiver: &Type,
        operation: &str,
        candidates: &[(crate::ids::DefId, Type)],
    ) -> Result<bool, SelectionDiagnostic> {
        if candidates.is_empty() {
            return Ok(false);
        }
        let mut candidate_ids = candidates
            .iter()
            .map(|(impl_id, _)| *impl_id)
            .collect::<Vec<_>>();
        candidate_ids.sort();
        candidate_ids.dedup();
        Err(SelectionDiagnostic::AmbiguousCandidates {
            operation: operation.to_string(),
            receiver: engine.resolve(receiver),
            candidates: candidate_ids,
        })
    }

    /// Whether the left operand's type implements `method_name` for any right operand.
    pub(super) fn operator_receiver_supports(&mut self, left: &HirExpr, method_name: &str) -> bool {
        let candidates = self.receiver_adjustment_candidates(left.clone());
        let result = self.selection_service().select_concrete_method_matching(
            &candidates,
            method_name,
            |ty| self.resolve_projection_type(&self.engine.resolve(ty)),
            |_| Some(()),
        );
        matches!(
            result,
            Ok(_) | Err(SelectionDiagnostic::AmbiguousCandidates { .. })
        )
    }

    /// The fewest `*` on each operand (left, right) that make a failed binary
    /// operator selectable, found by querying the impls of the dereferenced types.
    pub(super) fn operator_deref_fix(
        &mut self,
        left: &HirExpr,
        right: &HirExpr,
        method_name: &str,
    ) -> Option<(usize, usize)> {
        let lefts = self.peeled_reference_operands(left);
        let rights = self.peeled_reference_operands(right);
        let mut fixes = (0..lefts.len())
            .flat_map(|l| (0..rights.len()).map(move |r| (l, r)))
            .filter(|&(l, r)| l + r > 0)
            .collect::<Vec<_>>();
        fixes.sort_by_key(|&(l, r)| (l + r, l));
        fixes.into_iter().find(|&(l, r)| {
            let candidates = self.receiver_adjustment_candidates(lefts[l].clone());
            matches!(
                self.select_operator_method(
                    &candidates,
                    method_name,
                    std::slice::from_ref(&rights[r])
                ),
                Ok(Some(_))
            )
        })
    }

    /// "dereference `r` with `*r`", naming each operand that needs derefs.
    pub(super) fn operator_deref_help(
        left: &HirExpr,
        left_derefs: usize,
        right: &HirExpr,
        right_derefs: usize,
    ) -> String {
        let fixes = [(left, left_derefs, "left"), (right, right_derefs, "right")]
            .into_iter()
            .filter(|(_, derefs, _)| *derefs > 0)
            .map(|(operand, derefs, side)| {
                let stars = "*".repeat(derefs);
                match &operand.kind {
                    HirExprKind::Var(name)
                    | HirExprKind::ResolvedVar(HirVarRef {
                        name,
                        target: HirVarTarget::Local(_),
                    }) => format!("`{name}` with `{stars}{name}`"),
                    _ => format!("the {side} operand with `{stars}`"),
                }
            })
            .collect::<Vec<_>>();
        format!("dereference {}", fixes.join(" and "))
    }

    /// `operand`, then `*operand`, `**operand`, ... while the type is a reference.
    fn peeled_reference_operands(&self, operand: &HirExpr) -> Vec<HirExpr> {
        let mut peeled = Vec::new();
        let mut current = operand.clone();
        while let Type::Reference { inner, .. } =
            self.resolve_projection_type(&self.engine.resolve(&current.ty))
        {
            let span = current.span.clone();
            let next = HirExpr {
                ty: *inner,
                kind: HirExprKind::Deref(Box::new(current.clone())),
                span,
            };
            peeled.push(std::mem::replace(&mut current, next));
        }
        peeled.push(current);
        peeled
    }

    pub(crate) fn select_operator_method(
        &mut self,
        receiver_candidates: &[ReceiverCandidate],
        method_name: &str,
        args: &[HirExpr],
    ) -> Result<Option<SelectedMethod>, SelectionDiagnostic> {
        let result = self.selection_service().select_concrete_method_matching(
            receiver_candidates,
            method_name,
            |ty| self.resolve_projection_type(&self.engine.resolve(ty)),
            |selected| self.operator_args_match(selected, args),
        );
        match result {
            Ok(selected) => Ok(Some(selected)),
            Err(SelectionDiagnostic::NoImplementation { .. }) => Ok(None),
            Err(error) => Err(error),
        }
    }
}
