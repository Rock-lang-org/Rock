use super::*;

pub fn validate_coherence<'a>(
    traits: impl IntoIterator<Item = &'a HirTrait>,
    impls: impl IntoIterator<Item = &'a HirImpl>,
    structs: impl IntoIterator<Item = &'a HirStruct>,
    enums: impl IntoIterator<Item = &'a HirEnum>,
    aliases: impl IntoIterator<Item = &'a HirTypeAlias>,
    sized_trait_id: Option<DefId>,
    fundamental: impl IntoIterator<Item = DefId>,
) -> Vec<String> {
    let traits = traits.into_iter().collect::<Vec<_>>();
    let impls = impls.into_iter().collect::<Vec<_>>();
    let structs = structs.into_iter().collect::<Vec<_>>();
    let enums = enums.into_iter().collect::<Vec<_>>();
    let aliases = aliases.into_iter().collect::<Vec<_>>();
    let display_context = coherence_display_context(&traits, &impls, &structs, &enums, &aliases);
    validate_coherence_with_ids(
        traits.iter().copied(),
        impls.iter().copied(),
        structs.iter().copied(),
        enums.iter().copied(),
        aliases.iter().copied(),
        sized_trait_id,
        fundamental,
    )
    .into_iter()
    .map(|error| {
        error.render_with(
            |ty| {
                crate::type_services::display::display_type_with_context(ty, &display_context)
                    .to_string()
            },
            |id| {
                display_context
                    .definition_name(id)
                    .unwrap_or("<unknown item>")
                    .to_string()
            },
        )
    })
    .collect()
}

pub(crate) fn validate_coherence_with_ids<'a>(
    traits: impl IntoIterator<Item = &'a HirTrait>,
    impls: impl IntoIterator<Item = &'a HirImpl>,
    structs: impl IntoIterator<Item = &'a HirStruct>,
    enums: impl IntoIterator<Item = &'a HirEnum>,
    aliases: impl IntoIterator<Item = &'a HirTypeAlias>,
    sized_trait_id: Option<DefId>,
    fundamental: impl IntoIterator<Item = DefId>,
) -> Vec<CoherenceError> {
    let fundamental = fundamental.into_iter().collect::<HashSet<_>>();
    let traits = traits.into_iter().collect::<Vec<_>>();
    let mut impls = impls.into_iter().collect::<Vec<_>>();
    let structs = structs.into_iter().collect::<Vec<_>>();
    let enums = enums.into_iter().collect::<Vec<_>>();
    let aliases = aliases.into_iter().collect::<Vec<_>>();
    impls.sort_by_key(|imp| def_id_key(imp.id));

    let trait_by_id = traits
        .iter()
        .map(|trait_def| (trait_def.id, *trait_def))
        .collect::<HashMap<_, _>>();
    let env = normalization_env(&traits, &impls, &structs, &enums, &aliases);
    let mut diagnostics = Vec::new();
    let mut targets = HashMap::new();
    let mut trait_args = HashMap::new();

    for imp in &impls {
        let Some(trait_id) = imp.trait_id else {
            continue;
        };
        let Some(trait_def) = trait_by_id.get(&trait_id).copied() else {
            continue;
        };

        let target = match normalize_target(&env, &imp.receiver_pattern) {
            Ok(target) => target,
            Err(error) => {
                diagnostics.push(CoherenceError {
                    impl_id: imp.id,
                    kind: CoherenceErrorKind::InvalidTarget {
                        trait_id,
                        target: imp.receiver_pattern.clone(),
                        error,
                    },
                });
                continue;
            }
        };
        let expected_kind = trait_def
            .target
            .as_ref()
            .map(|target| target.kind.clone())
            .unwrap_or(Kind::Type);
        let actual_kind = match target.kind(&env) {
            Ok(kind) => kind,
            Err(error) => {
                diagnostics.push(CoherenceError {
                    impl_id: imp.id,
                    kind: CoherenceErrorKind::InvalidTarget {
                        trait_id,
                        target: imp.receiver_pattern.clone(),
                        error,
                    },
                });
                continue;
            }
        };
        if actual_kind != expected_kind {
            diagnostics.push(CoherenceError {
                impl_id: imp.id,
                kind: CoherenceErrorKind::TargetKindMismatch {
                    trait_id,
                    expected: expected_kind,
                    actual: actual_kind,
                },
            });
            continue;
        }
        if target.is_constructor() != !matches!(expected_kind, Kind::Type) {
            diagnostics.push(CoherenceError {
                impl_id: imp.id,
                kind: CoherenceErrorKind::TargetCategoryMismatch {
                    trait_id,
                    expected: expected_kind,
                },
            });
            continue;
        }
        if let CanonicalTarget::Constructor(ty) = &target {
            if let Err(error) = validate_constructor_header(ty, &imp_generic_ids(imp)) {
                diagnostics.push(CoherenceError {
                    impl_id: imp.id,
                    kind: CoherenceErrorKind::InvalidConstructorTarget {
                        trait_id,
                        target: ty.clone(),
                        reason: error,
                    },
                });
                continue;
            }
        }

        let normalized_args = imp
            .trait_arg_types
            .iter()
            .map(|arg| TypeNormalizer::new(&env).normalize(arg))
            .collect::<Result<Vec<_>, _>>();
        let args = match normalized_args {
            Ok(args) => args,
            Err(error) => {
                diagnostics.push(CoherenceError {
                    impl_id: imp.id,
                    kind: CoherenceErrorKind::InvalidTraitArguments { trait_id, error },
                });
                continue;
            }
        };
        let orphans = OrphanChecker {
            crate_id: imp.id.crate_id,
            fundamental: &fundamental,
        };
        if let Err(violation) = orphans.check(trait_id, &target, &args) {
            diagnostics.push(CoherenceError {
                impl_id: imp.id,
                kind: CoherenceErrorKind::Orphan {
                    trait_id,
                    target: target.clone(),
                    violation,
                },
            });
        }
        targets.insert(imp.id, target);
        trait_args.insert(imp.id, args);
    }

    let mut impls_by_trait = HashMap::<DefId, Vec<&HirImpl>>::new();
    for imp in &impls {
        if let Some(trait_id) = imp.trait_id {
            impls_by_trait.entry(trait_id).or_default().push(imp);
        }
    }

    #[derive(Default)]
    struct Candidates<'a> {
        all: Vec<&'a HirImpl>,
        nominal: HashMap<DefId, Vec<&'a HirImpl>>,
        other: Vec<&'a HirImpl>,
    }
    let mut groups = HashMap::<_, Candidates>::new();
    for right in impls {
        let Some(trait_id) = right.trait_id else {
            continue;
        };
        let Some(right_target) = targets.get(&right.id) else {
            continue;
        };
        let right_args = &trait_args[&right.id];
        let group = groups.entry((trait_id, right_args.len())).or_default();
        // Only exact struct/enum heads are rigid here; blanket impls and all
        // other target forms still go through the full unifier.
        let head = match right_target {
            CanonicalTarget::Exact(Type::Struct { id, .. } | Type::Enum { id, .. }) => Some(*id),
            _ => None,
        };
        let (specific, other): (&[&HirImpl], &[&HirImpl]) = match head {
            Some(id) => (
                group
                    .nominal
                    .get(&id)
                    .map(Vec::as_slice)
                    .unwrap_or_default(),
                &group.other,
            ),
            None => (&group.all, &[]),
        };
        for &left in specific.iter().chain(other) {
            let left_target = &targets[&left.id];
            let left_args = &trait_args[&left.id];

            let mut unifier = FirstOrderUnifier::new(left, right, sized_trait_id, &env);
            if !left_args
                .iter()
                .zip(right_args)
                .all(|(left, right)| unifier.unify(left, right))
                || !unifier.unify_targets(left_target, right_target)
            {
                continue;
            }
            let witness = unifier.witness();
            if [left, right].into_iter().any(|imp| {
                own_bound_rules_out(imp, trait_id, &witness, &trait_by_id, &impls_by_trait)
            }) {
                continue;
            }
            diagnostics.push(CoherenceError {
                impl_id: left.id,
                kind: CoherenceErrorKind::Overlapping {
                    left_impl_id: left.id,
                    right_impl_id: right.id,
                    trait_id,
                    left_target: left_target.clone(),
                    right_target: right_target.clone(),
                    witness,
                },
            });
        }
        group.all.push(right);
        match head {
            Some(id) => group.nominal.entry(id).or_default().push(right),
            None => group.other.push(right),
        }
    }

    diagnostics.sort_by_key(coherence_error_sort_key);
    diagnostics.dedup();
    diagnostics
}

/// Whether `imp` requires `Param: Trait` of its own trait for a parameter the
/// overlap witness binds to a local-or-upstream struct or enum with no impl of
/// that trait, as `impl Show for &T where T: Show` against
/// `impl Show for &Celsius` when `Celsius` is not `Show`.
///
/// Every impl of a trait for a nominal type lives in the type's crate or the
/// trait's crate, and both are visible here, so this negative reasoning stays
/// valid downstream. It is limited to the impl's own trait and to traits with
/// methods, leaving structurally satisfied marker traits alone.
fn own_bound_rules_out(
    imp: &HirImpl,
    trait_id: DefId,
    witness: &[CoherenceWitnessBinding],
    traits: &HashMap<DefId, &HirTrait>,
    impls_by_trait: &HashMap<DefId, Vec<&HirImpl>>,
) -> bool {
    let has_methods = traits
        .get(&trait_id)
        .is_some_and(|trait_def| !trait_def.methods.is_empty() || !trait_def.signatures.is_empty());
    if !has_methods {
        return false;
    }
    imp.bounds.iter().any(|(param, bounds)| {
        if !bounds.iter().any(|bound| bound.trait_id == trait_id) {
            return false;
        }
        let Some(binding) = witness.iter().find(|binding| binding.parameter == *param) else {
            return false;
        };
        let ty = &binding.value;
        let mut generics = HashSet::new();
        ty.collect_generic_params(&mut generics);
        if !generics.is_empty() || !matches!(ty, Type::Struct { .. } | Type::Enum { .. }) {
            return false;
        }
        !impls_by_trait
            .get(&trait_id)
            .into_iter()
            .flatten()
            .any(|candidate| match &candidate.receiver_pattern {
                HirImplReceiverPattern::Exact(pattern) => {
                    crate::selection::type_pattern_matches(pattern, ty, &mut HashMap::new())
                }
                // Constructor and slice targets: assume they may apply.
                _ => true,
            })
    })
}
