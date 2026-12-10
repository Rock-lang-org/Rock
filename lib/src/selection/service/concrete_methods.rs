use super::*;

impl<'a> SelectionService<'a> {
    #[cfg(test)]
    pub fn select_concrete_method<F>(
        &self,
        receiver_candidates: &[ReceiverCandidate],
        method_name: &str,
        mut normalize: F,
    ) -> Result<SelectedMethod, SelectionDiagnostic>
    where
        F: FnMut(&Type) -> Type,
    {
        for receiver_candidate in receiver_candidates {
            let mut candidates = self.select_concrete_method_candidates(
                std::slice::from_ref(receiver_candidate),
                method_name,
                &mut normalize,
            );
            Self::prefer_exact_receiver(&mut candidates, receiver_candidate.adjustment);
            let receiver_ty = normalize(&receiver_candidate.expr.ty);
            retain_preferred(&mut candidates, |candidate| {
                self.impl_self_is_receiver_type(candidate, &receiver_ty)
            });
            match candidates.len() {
                0 => continue,
                1 => return Ok(candidates.pop().expect("one candidate")),
                _ => {
                    return Err(SelectionDiagnostic::AmbiguousCandidates {
                        operation: method_name.to_string(),
                        receiver: normalize(&receiver_candidate.expr.ty),
                        candidates: candidates
                            .iter()
                            .filter_map(|candidate| {
                                candidate.target.impl_id().or(candidate.target.method_id())
                            })
                            .collect(),
                    })
                }
            }
        }
        Err(SelectionDiagnostic::NoImplementation {
            operation: method_name.to_string(),
            receiver: receiver_candidates
                .first()
                .map(|candidate| normalize(&candidate.expr.ty))
                .unwrap_or(Type::Error),
        })
    }

    /// Select a method at the first receiver step with a best candidate.
    ///
    /// `rank` rejects a candidate with `None` or ranks how well it accepts the
    /// call's arguments; lower is better. Within a step, candidates are
    /// narrowed by [`Self::prefer_closest_candidates`]; each preference only
    /// narrows candidates that would otherwise be ambiguous.
    pub fn select_concrete_method_matching<N, M, R>(
        &self,
        receiver_candidates: &[ReceiverCandidate],
        method_name: &str,
        mut normalize: N,
        mut rank: M,
    ) -> Result<SelectedMethod, SelectionDiagnostic>
    where
        N: FnMut(&Type) -> Type,
        M: FnMut(&SelectedMethod) -> Option<R>,
        R: Ord + Copy,
    {
        for receiver_candidate in receiver_candidates {
            let receiver_ty = normalize(&receiver_candidate.expr.ty);
            let candidates = self
                .select_concrete_method_candidates(
                    std::slice::from_ref(receiver_candidate),
                    method_name,
                    &mut normalize,
                )
                .into_iter()
                .filter_map(|candidate| rank(&candidate).map(|rank| (rank, candidate)))
                .collect::<Vec<_>>();
            let mut candidates = self.prefer_closest_candidates(
                candidates,
                receiver_candidate.adjustment,
                &receiver_ty,
            );
            match candidates.len() {
                0 => continue,
                1 => return Ok(candidates.pop().expect("one candidate")),
                _ => {
                    let mut candidate_ids = candidates
                        .iter()
                        .filter_map(|candidate| {
                            candidate.target.impl_id().or(candidate.target.method_id())
                        })
                        .collect::<Vec<_>>();
                    candidate_ids.sort();
                    candidate_ids.dedup();
                    return Err(SelectionDiagnostic::AmbiguousCandidates {
                        operation: method_name.to_string(),
                        receiver: normalize(&receiver_candidate.expr.ty),
                        candidates: candidate_ids,
                    });
                }
            }
        }

        Err(SelectionDiagnostic::NoImplementation {
            operation: method_name.to_string(),
            receiver: receiver_candidates
                .first()
                .map(|candidate| normalize(&candidate.expr.ty))
                .unwrap_or(Type::Error),
        })
    }

    pub(crate) fn prefer_exact_receiver(
        candidates: &mut Vec<SelectedMethod>,
        adjustment: ReceiverAdjustment,
    ) {
        retain_preferred(candidates, |candidate| {
            candidate.receiver_adjustment == adjustment
        });
    }

    /// Narrow one receiver step's ranked candidates to the closest matches:
    /// the step's own receiver adjustment beats another one, duplicate targets
    /// collapse, an impl written for the receiver type beats one reached by
    /// adding or peeling a reference, and then the lowest argument rank wins.
    /// Each preference only drops candidates when a preferred one exists, so a
    /// unique candidate is kept.
    pub fn prefer_closest_candidates<R: Ord + Copy>(
        &self,
        mut candidates: Vec<(R, SelectedMethod)>,
        adjustment: ReceiverAdjustment,
        receiver_ty: &Type,
    ) -> Vec<SelectedMethod> {
        retain_preferred(&mut candidates, |(_, candidate)| {
            candidate.receiver_adjustment == adjustment
        });
        let mut seen_targets = Vec::new();
        candidates.retain(|(_, candidate)| {
            let target = (candidate.target.impl_id(), candidate.target.method_id());
            if seen_targets.contains(&target) {
                false
            } else {
                seen_targets.push(target);
                true
            }
        });
        retain_preferred(&mut candidates, |(_, candidate)| {
            self.impl_self_is_receiver_type(candidate, receiver_ty)
        });
        if let Some(best) = candidates.iter().map(|(rank, _)| *rank).min() {
            candidates.retain(|(rank, _)| *rank == best);
        }
        candidates
            .into_iter()
            .map(|(_, candidate)| candidate)
            .collect()
    }

    /// Whether the candidate's impl is written for `receiver_ty` itself, not
    /// only for a type that receiver matching reaches by adding or peeling a
    /// reference (`impl … for &T` serving `T`, `impl … for T` serving `&T`).
    /// Candidates that are not impl members are never demoted.
    fn impl_self_is_receiver_type(&self, candidate: &SelectedMethod, receiver_ty: &Type) -> bool {
        let Some(imp) = candidate
            .target
            .impl_id()
            .and_then(|impl_id| self.impls.get(&impl_id))
        else {
            return true;
        };
        impl_self_type_substitution(imp, receiver_ty, self.impls.values()).is_some()
    }

    pub fn select_concrete_method_candidates<F>(
        &self,
        receiver_candidates: &[ReceiverCandidate],
        method_name: &str,
        mut normalize: F,
    ) -> Vec<SelectedMethod>
    where
        F: FnMut(&Type) -> Type,
    {
        receiver_candidates
            .iter()
            .fold(Vec::new(), |mut found, candidate| {
                let candidate_ty = normalize(&candidate.expr.ty);
                let mut candidates = self
                    .impl_ids_for_method(method_name)
                    .filter_map(|id| self.impls.get(&id))
                    .filter_map(|imp| {
                        self.select_impl_method_candidate(
                            imp,
                            candidate,
                            &candidate_ty,
                            method_name,
                        )
                        .map(|selected| (imp.id, selected))
                    })
                    .collect::<Vec<_>>();
                candidates.sort_by_key(|candidate| candidate.0);
                candidates.dedup_by_key(|candidate| candidate.0);
                found.extend(candidates.into_iter().map(|candidate| candidate.1));

                found
            })
    }

    fn select_impl_method_candidate(
        &self,
        imp: &'a HirImpl,
        candidate: &ReceiverCandidate,
        candidate_ty: &Type,
        method_name: &str,
    ) -> Option<SelectedMethod> {
        let method = self.impl_method(imp, method_name)?;
        if !function_has_receiver(method) {
            return None;
        }
        if !self.impl_matches_receiver_type(imp, candidate_ty) {
            return None;
        }
        let subst = impl_receiver_pattern_substitution(imp, candidate_ty, self.impls.values())?;
        let receiver_adjustment =
            self.method_self_type_adjustment(imp, method, candidate_ty, candidate.can_autoref_mut)?;
        let receiver_adjustment = if receiver_adjustment == ReceiverAdjustment::None {
            candidate.adjustment
        } else {
            receiver_adjustment
        };
        self.instantiate_impl_method_func(
            imp,
            &candidate.expr,
            candidate_ty,
            method,
            method_name,
            subst,
            receiver_adjustment,
        )
    }

    /// Select a method for a receiver whose nominal head is still unknown.
    ///
    /// This is deliberately limited to rigid, fully concrete implementation
    /// patterns.  It materializes a unique method obligation without guessing
    /// an HKT constructor or an abstract receiver head.
    pub fn select_inferred_method_candidates<F>(
        &self,
        receiver: &HirExpr,
        method_name: &str,
        mut normalize: F,
    ) -> Vec<SelectedMethod>
    where
        F: FnMut(&Type) -> Type,
    {
        self.impl_ids_for_method(method_name)
            .filter_map(|id| self.impls.get(&id))
            .filter_map(|imp| {
                if !self
                    .impl_method(imp, method_name)
                    .is_some_and(function_has_receiver)
                {
                    return None;
                }
                let receiver_ty = inferred_rigid_receiver_type(&imp.receiver_pattern)?;
                let synthetic_receiver = HirExpr {
                    ty: receiver_ty,
                    kind: receiver.kind.clone(),
                    span: receiver.span.clone(),
                };
                let candidate = ReceiverCandidate {
                    expr: synthetic_receiver,
                    adjustment: ReceiverAdjustment::None,
                    can_autoref_mut: false,
                };
                let candidate_ty = normalize(&candidate.expr.ty);
                let selected =
                    self.select_impl_method_candidate(imp, &candidate, &candidate_ty, method_name)?;
                selected.pending_impl_bounds.is_empty().then_some(selected)
            })
            .collect()
    }

    pub fn mut_receiver_method_requires_mutable_receiver<F>(
        &self,
        receiver_candidates: &[ReceiverCandidate],
        method_name: &str,
        mut normalize: F,
    ) -> bool
    where
        F: FnMut(&Type) -> Type,
    {
        receiver_candidates.iter().any(|candidate| {
            let candidate_ty = normalize(&candidate.expr.ty);
            self.impl_ids_for_method(method_name)
                .filter_map(|id| self.impls.get(&id))
                .any(|imp| {
                    if !self.impl_matches_receiver_type(imp, &candidate_ty) {
                        return false;
                    }
                    let Some(subst) =
                        self.impl_receiver_substitution(imp, method_name, &candidate_ty)
                    else {
                        return false;
                    };
                    if !self.impl_bounds_satisfied(imp, &subst) {
                        return false;
                    }
                    let Some(method) = self.impl_method(imp, method_name) else {
                        return false;
                    };
                    if method.self_receiver != Some(crate::types::ReceiverMode::Mut) {
                        return false;
                    }
                    self.impl_method_self_type_adjustment(imp, method_name, &candidate_ty, true)
                        .is_some()
                        && !candidate.can_autoref_mut
                })
        })
    }
}

/// Keep only the preferred items when at least one exists.
fn retain_preferred<T>(items: &mut Vec<T>, mut preferred: impl FnMut(&T) -> bool) {
    if items.iter().any(&mut preferred) {
        items.retain(preferred);
    }
}
