mod callable;
pub(crate) mod coherence;
mod matching;
mod service;
mod types;

pub use matching::{
    constructor_target_from_applied_type, generic_substitution_for_owner,
    impl_receiver_pattern_substitution, impl_self_type_substitution,
    infer_generic_subst_from_types, receiver_pattern_substitution, target_matches_impl,
    type_pattern_matches,
};
#[cfg(test)]
pub use matching::seed_receiver_substitution_from_impl;
pub use service::{SelectionIndex, SelectionService};
pub use types::{
    OperandMatch, ReceiverAdjustment, ReceiverCandidate, SelectedConstructorMember, SelectedMethod,
    SelectedOrigin, SelectionDiagnostic,
};
