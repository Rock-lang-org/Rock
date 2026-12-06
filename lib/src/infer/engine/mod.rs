//! Type inference engine implementation

mod binding;
mod errors;
mod folders;
mod fresh_vars;
mod invariant;
mod layered_map;
mod lifecycle;
mod strict;
mod type_var_state;
mod unify;

pub(crate) use errors::non_constructor_type_description;
pub use errors::{InferenceError, UnifyError};

use std::collections::HashMap;
use std::sync::Arc;

use layered_map::LayeredMap;

use crate::ids::{IdGen, TypeVarId};
use crate::lexer::Span;
use crate::type_services::kind::Kind;
use crate::type_services::normalize::TypeNormalizationEnv;
use crate::types::{TraitBound, Type};

/// Type inference engine using unification
pub struct InferenceEngine {
    next_var: IdGen<TypeVarId>,
    substitutions: LayeredMap<TypeVarId, Type>,
    substitution_generation: u64,
    rigid_substitution_generation: u64,
    changed_type_vars: Vec<TypeVarId>,
    /// Trait bounds for type variables (var_id -> list of bounds)
    trait_bounds: LayeredMap<TypeVarId, Vec<TraitBound>>,
    /// Origin span for each fresh type variable (for error messages)
    var_spans: LayeredMap<TypeVarId, Span>,
    var_kinds: LayeredMap<TypeVarId, Kind>,
    // Most probes only read normalization data. Fresh variables in a probe
    // update a private copy rather than changing the parent engine.
    normalization_env: Arc<TypeNormalizationEnv>,
    type_display_context: Arc<crate::type_services::display::TypeDisplayContext>,
    generic_defaults: Vec<(Type, Type)>,
    /// Deferred equalities between unevaluated `Type::ConstItem` and
    /// `Type::ConstValue` / `Type::ConstItem`, verified once consts are evaluated.
    deferred_const_equalities: Vec<(Type, Type)>,
    /// Definite receiver conflicts cached from caller propagation: signature
    /// variables whose direct callers all bind them with mutually incompatible
    /// concrete types, with the call site of each supplied type. Read when the
    /// undetermined-receiver diagnostic names both call sites (issue #209).
    conflicting_receiver_sites: HashMap<TypeVarId, Vec<(Type, Span)>>,
}

#[cfg(test)]
mod tests;

impl Default for InferenceEngine {
    fn default() -> Self {
        Self::new()
    }
}
