use std::collections::{HashMap, HashSet};

use crate::hir::{HirEnum, HirImpl, HirImplReceiverPattern, HirStruct, HirTrait, HirTypeAlias};
use crate::ids::{CrateId, DefId};
use crate::type_services::kind::Kind;
use crate::type_services::normalize::{NormalizeError, TypeNormalizationEnv, TypeNormalizer};
use crate::types::{ArrayLen, AssociatedTypeKey, GenericParamId, NominalTypeKind, Type};

mod canonical_targets;
mod errors;
mod orphan;
mod rendering;
mod unifier;
mod validation;

pub use canonical_targets::CanonicalTarget;
use canonical_targets::*;
pub use errors::{CoherenceError, CoherenceErrorKind, CoherenceWitnessBinding};
use orphan::OrphanChecker;
pub use orphan::OrphanViolation;
use rendering::*;
use unifier::*;
pub use validation::validate_coherence;
pub(crate) use validation::validate_coherence_with_ids;

#[cfg(test)]
mod tests;
