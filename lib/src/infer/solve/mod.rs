//! Phase 4 constraint solver: discharge accumulated constraints after lowering.
//!
//! This runs between generalization and finalization. It:
//!   - Verifies trait bounds: if a type variable resolved to a concrete type, checks
//!     that the type has an impl for the required trait.
//!   - Checks integer/float literal constraints: if a TypeVar from a literal still
//!     has no concrete type, emits an ambiguity warning.
//!
//! Trait bound violations on concrete types are hard errors.

mod auto_traits;
mod constructor_obligations;
mod copy;
mod impl_lookup;
mod structural;
mod trait_bounds;
mod type_predicates;
mod worklist;

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

use crate::hir::{HirEnum, HirGenericBounds, HirImpl, HirStruct};
use crate::ids::DefId;
use crate::ids::TypeVarId;
use crate::infer::constraints::{ConstraintOwner, ConstraintStore};
use crate::infer::{InferenceEngine, UnifyError};
use crate::language_items::LanguageItems;
use crate::types::{Predicate, TraitBound, Type};
pub(crate) use copy::{collect_copy_generic_params, validate_copy_impls, CopyOracle};
use worklist::solve_constraints_in_place_mode;

/// Declaration bounds available during constraint solving.
///
/// Generic-parameter bounds (`T: Trait`) are already scoped by `GenericParamId.owner`,
/// whereas concrete-subject predicates (`where String: From T` or `where Foo: Bar`)
/// must stay scoped to their declaring item so one declaration's `where` clause cannot
/// satisfy obligations in an unrelated body.
#[derive(Debug, Clone, Default)]
pub(crate) struct ScopedAssumptions {
    pub(crate) base: HirGenericBounds,
    pub(crate) owner_predicates: HashMap<DefId, Vec<Predicate>>,
}

impl ScopedAssumptions {
    pub(crate) fn predicates_for_owner(&self, owner: Option<ConstraintOwner>) -> &[Predicate] {
        match owner {
            Some(ConstraintOwner::Body(def_id)) => self
                .owner_predicates
                .get(&def_id)
                .map(Vec::as_slice)
                .unwrap_or(&[]),
            _ => &[],
        }
    }

    pub(crate) fn bounds_for_owner(
        &self,
        owner: Option<ConstraintOwner>,
    ) -> Cow<'_, HirGenericBounds> {
        let extra = self.predicates_for_owner(owner);
        if extra.is_empty() {
            return Cow::Borrowed(&self.base);
        }
        let mut combined = self.base.clone();
        for predicate in extra {
            if !combined.predicates.contains(predicate) {
                combined.predicates.push(predicate.clone());
            }
        }
        Cow::Owned(combined)
    }

    pub(crate) fn is_assumed(
        &self,
        owner: Option<ConstraintOwner>,
        ty: &Type,
        trait_id: DefId,
        args: &[Type],
        traits: &HashMap<DefId, crate::hir::HirTrait>,
    ) -> bool {
        let matches_predicate = |predicate: &Predicate| {
            let Predicate::Trait {
                subject,
                trait_id: predicate_trait,
                args: predicate_args,
            } = predicate;
            *predicate_trait == trait_id && subject == ty && predicate_args.as_slice() == args
        };
        if self.base.predicates.iter().any(matches_predicate)
            || self
                .predicates_for_owner(owner)
                .iter()
                .any(matches_predicate)
        {
            return true;
        }
        let Type::Generic(param) = ty else {
            return false;
        };
        let required = TraitBound {
            trait_id,
            type_args: args.to_vec(),
        };
        self.base.get(param).is_some_and(|bounds| {
            bounds.iter().any(|bound| {
                trait_bounds::trait_bounds_with_supertraits(ty, bound, traits).contains(&required)
            })
        })
    }
}

#[derive(Debug, Clone)]
pub enum SolveErrorKind {
    Unify {
        context: String,
        error: UnifyError,
    },
    TraitNotImplemented {
        ty: Type,
        trait_name: String,
        trait_args: Vec<Type>,
        context: String,
    },
    TryNonCarrier {
        ty: Type,
    },
    IntegerLiteral {
        found: Type,
    },
    IntegerLiteralOutOfRange {
        value: i128,
        ty: Type,
    },
    /// An obligation still undecided after the final solve. Often a consequence
    /// of a definite failure elsewhere that left its types unsolved.
    Ambiguous {
        context: String,
    },
}

#[derive(Debug, Clone)]
pub struct SolveError {
    pub kind: SolveErrorKind,
    pub span: crate::lexer::Span,
}

impl SolveError {
    #[cfg(test)]
    pub fn contains(&self, pattern: &str) -> bool {
        self.message().contains(pattern)
    }

    #[cfg(test)]
    pub fn message(&self) -> String {
        self.render_with(|ty| ty.to_string())
    }

    pub fn render(&self, engine: &InferenceEngine) -> String {
        self.render_with(|ty| engine.display_type(ty))
    }

    fn render_with(&self, display: impl Fn(&Type) -> String) -> String {
        match &self.kind {
            SolveErrorKind::Unify { context, error } => {
                format!("{context}: {}", error.render_with(&display))
            }
            SolveErrorKind::TraitNotImplemented {
                ty,
                trait_name,
                trait_args,
                context,
            } => {
                let description = if let Type::Function { params, ret, captures, .. } = ty {
                    let params = params.iter().map(&display).collect::<Vec<_>>().join(", ");
                    let captures = captures.iter().map(|capture| {
                        let kind = match capture.kind {
                            crate::types::CaptureKind::SharedBorrow => "shared borrow",
                            crate::types::CaptureKind::MutableBorrow => "mutable borrow",
                            crate::types::CaptureKind::Move => "move",
                        };
                        format!("{kind} of `{}`", display(&capture.ty))
                    }).collect::<Vec<_>>().join(", ");
                    format!("closure `({params}) -> {}` with captures [{captures}]", display(ret))
                } else {
                    format!("type `{}`", display(ty))
                };
                // Users read `FnMut`, not its module path; arguments that are
                // themselves applied types are grouped as in source syntax.
                let trait_name = trait_name.rsplit("::").next().unwrap_or(trait_name);
                let trait_display = if trait_args.is_empty() {
                    trait_name.to_string()
                } else {
                    let args = trait_args
                        .iter()
                        .map(|arg| {
                            let shown = display(arg);
                            if shown.contains(' ') && !shown.starts_with('(') {
                                format!("({shown})")
                            } else {
                                shown
                            }
                        })
                        .collect::<Vec<_>>()
                        .join(", ");
                    format!("{trait_name} {args}")
                };
                format!(
                    "{} does not implement trait `{}` (required by {})",
                    description, trait_display, context
                )
            },
            SolveErrorKind::TryNonCarrier { ty } => {
                format!("Cannot use '?' on non-carrier type {}", display(ty))
            }
            SolveErrorKind::IntegerLiteral { found } => format!(
                "integer literal resolved to non-integer type `{}`",
                display(found)
            ),
            SolveErrorKind::IntegerLiteralOutOfRange { value, ty } => {
                integer_literal_range_message(*value, &display(ty))
            }
            SolveErrorKind::Ambiguous { context } => format!(
                "ambiguous constraint at quiescence: {context}; add type information to select one canonical solution"
            ),
        }
    }

    pub fn is_ambiguity(&self) -> bool {
        matches!(self.kind, SolveErrorKind::Ambiguous { .. })
    }
}

pub(crate) fn integer_literal_range_message(value: i128, ty: &str) -> String {
    format!("integer literal {value} is out of range for `{ty}`")
}

#[derive(Debug, Clone, Copy, Default)]
struct BuiltinTraitIds {
    sized: Option<DefId>,
    copy: Option<DefId>,
    fn_once: Option<DefId>,
    fn_mut: Option<DefId>,
    fn_trait: Option<DefId>,
    send: Option<DefId>,
    owned: Option<DefId>,
    sync: Option<DefId>,
}

impl BuiltinTraitIds {
    fn from_language_items(items: &LanguageItems<DefId>) -> Self {
        Self {
            sized: items.sized.as_ref().map(|items| items.trait_id),
            copy: items.copy,
            fn_once: items.fn_once.as_ref().map(|items| items.trait_id),
            fn_mut: items.fn_mut.as_ref().map(|items| items.trait_id),
            fn_trait: items.fn_trait.as_ref().map(|items| items.trait_id),
            send: items.send.as_ref().map(|items| items.trait_id),
            owned: items.owned.as_ref().map(|items| items.trait_id),
            sync: items.sync.as_ref().map(|items| items.trait_id),
        }
    }
}

/// Result of constraint solving.
pub struct SolveResult {
    /// Hard errors: concrete type violates a required trait bound.
    pub errors: Vec<SolveError>,
    /// TypeVar ids that remain free but have at least one trait bound attached.
    #[cfg(test)]
    pub generic_bounds: HashMap<TypeVarId, Vec<TraitBound>>,
    /// Representatives changed while this worklist invocation was running.
    pub changed_type_vars: Vec<TypeVarId>,
    /// Final-pass trait obligations on a concrete subject whose trait arguments are
    /// still free (`String: From ?x`). The caller either turns them into where
    /// clauses of the owning function during generalization or reports them.
    pub deferred_predicates: Vec<crate::infer::constraints::ObligationId>,
}

/// Solve all constraints in `store`.
///
/// `impls` is the list of all known trait implementations.
/// Trait violations on concrete types are always hard errors.
#[cfg(test)]
pub fn solve_constraints_in_place(
    engine: &mut InferenceEngine,
    store: &mut ConstraintStore,
    impls: &HashMap<DefId, HirImpl>,
    structs: &HashMap<DefId, HirStruct>,
    enums: &HashMap<DefId, HirEnum>,
    traits: &HashMap<DefId, crate::hir::HirTrait>,
    language_items: &LanguageItems<DefId>,
) -> SolveResult {
    let selection_index = crate::selection::SelectionIndex::build(traits, impls);
    solve_constraints_in_place_mode(
        engine,
        store,
        impls,
        structs,
        enums,
        traits,
        &selection_index,
        language_items,
        true,
        None,
        &ScopedAssumptions::default(),
        &HashSet::new(),
    )
}

pub(crate) fn solve_constraints_in_place_for_owners(
    engine: &mut InferenceEngine,
    store: &mut ConstraintStore,
    impls: &HashMap<DefId, HirImpl>,
    structs: &HashMap<DefId, HirStruct>,
    enums: &HashMap<DefId, HirEnum>,
    traits: &HashMap<DefId, crate::hir::HirTrait>,
    selection_index: &crate::selection::SelectionIndex,
    language_items: &LanguageItems<DefId>,
    owners: &HashSet<ConstraintOwner>,
    finalize_pending: bool,
    assumptions: &ScopedAssumptions,
    generalizable: &HashSet<TypeVarId>,
) -> SolveResult {
    solve_constraints_in_place_mode(
        engine,
        store,
        impls,
        structs,
        enums,
        traits,
        selection_index,
        language_items,
        finalize_pending,
        Some(owners),
        assumptions,
        generalizable,
    )
}

#[cfg(test)]
mod tests;
