//! Type inference finalization — converts PartialHir (with type variables)
//! into a fully-typed HirProgram.
mod accepted_validation;
mod authority;
mod body_slots;
pub(crate) mod constants;
pub mod constraints;
mod engine;
mod finalize;
mod generalize;
mod helpers;
mod method_authority;
pub mod solve;
mod type_vars;

pub use constraints::{ConstraintOwner, ConstraintStore, ObligationState};
pub use engine::{InferenceEngine, InferenceError, UnifyError};
mod entry;
mod partial_to_program;
mod quiescence;
mod validation;

pub(crate) use body_slots::BodySlotIndex;
#[cfg(test)]
pub use entry::finalize;
pub(crate) use entry::finalize_with_crates;

use std::collections::{BTreeSet, HashMap, HashSet};

use crate::collect::resolver::ResolverTables;
use crate::hir::{
    AcceptedHirProgram, HirEnum, HirExtern, HirFunction, HirImpl, HirLanguageItems, HirStruct,
    HirTrait, HirTypeAlias,
};
use crate::ids::{DefId, IdGen, LocalDefId, TypeId, TypeVarId};
use crate::lower::ResolveError;
use crate::type_context::{collect_hir_type_ids, HirTypeIds, HirTypeLocation, TypeContext};
use crate::type_services::normalize::TypeNormalizationEnv;
use crate::types::Type;

#[derive(Debug)]
pub struct ResolvedHirProgram {
    pub program: AcceptedHirProgram,
    pub resolver: ResolverTables,
    pub current_def_ids: BTreeSet<DefId>,
    pub root_crate_id: crate::ids::CrateId,
    pub local_def_ids: IdGen<LocalDefId>,
    pub type_context: TypeContext,
    pub type_ids: HirTypeIds,
    pub source_map: crate::source_map::SemanticSourceMap,
    pub(crate) normalization_env: TypeNormalizationEnv,
    pub(crate) constant_arithmetic: HashMap<DefId, constants::ArithmeticSummary>,
    /// Every const's value by the const's id; current-crate entries export.
    pub consts: HashMap<DefId, crate::hir::HirConst>,
}

impl ResolvedHirProgram {
    pub fn from_accepted(
        program: AcceptedHirProgram,
        resolver: ResolverTables,
        current_def_ids: BTreeSet<DefId>,
        root_crate_id: crate::ids::CrateId,
        local_def_ids: IdGen<LocalDefId>,
    ) -> Self {
        let summaries = constants::method_summaries(program.program(), HashMap::new());
        Self::from_accepted_with_normalization_env(
            program,
            resolver,
            current_def_ids,
            root_crate_id,
            local_def_ids,
            TypeNormalizationEnv::new(),
            crate::source_map::SemanticSourceMap::default(),
            summaries,
        )
    }

    fn from_accepted_with_normalization_env(
        program: AcceptedHirProgram,
        resolver: ResolverTables,
        current_def_ids: BTreeSet<DefId>,
        root_crate_id: crate::ids::CrateId,
        local_def_ids: IdGen<LocalDefId>,
        normalization_env: TypeNormalizationEnv,
        source_map: crate::source_map::SemanticSourceMap,
        constant_arithmetic: HashMap<DefId, constants::ArithmeticSummary>,
    ) -> Self {
        let mut type_context = TypeContext::with_normalization_env(normalization_env.clone());
        let type_ids = collect_hir_type_ids(program.program(), &mut type_context);
        Self {
            program,
            resolver,
            current_def_ids,
            root_crate_id,
            local_def_ids,
            type_context,
            type_ids,
            source_map,
            normalization_env,
            constant_arithmetic,
            consts: HashMap::new(),
        }
    }

    pub fn type_id_at(&self, location: &HirTypeLocation) -> Option<TypeId> {
        self.type_ids.get(location)
    }

    pub fn require_type_id_at(&self, location: HirTypeLocation) -> Result<TypeId, ResolveError> {
        self.type_id_at(&location).ok_or_else(|| {
            ResolveError::non_source(format!("missing finalized HIR TypeId at {:?}", location))
        })
    }

    pub fn type_at(&self, id: TypeId) -> Type {
        self.type_context.type_for(id)
    }

    pub fn type_display_context(&self) -> crate::type_services::display::TypeDisplayContext {
        let mut context =
            crate::type_services::display::TypeDisplayContext::from_resolver(&self.resolver);
        context.extend_hir_program(self.program.program());
        context
    }

    pub fn display_type(&self, ty: &Type) -> String {
        crate::type_services::display::display_type_with_context(ty, &self.type_display_context())
            .to_string()
    }
}

/// HIR with type variables still present — output of the lower stage.
pub struct PartialHir {
    pub functions: HashMap<DefId, HirFunction>,
    pub structs: HashMap<DefId, HirStruct>,
    pub enums: HashMap<DefId, HirEnum>,
    pub traits: HashMap<DefId, HirTrait>,
    pub impls: HashMap<DefId, HirImpl>,
    pub externs: HashMap<DefId, HirExtern>,
    pub type_aliases: HashMap<DefId, HirTypeAlias>,
    pub engine: InferenceEngine,
    pub function_type_vars: HashMap<DefId, HashSet<TypeVarId>>,
    pub constraint_store: ConstraintStore,
    pub resolver: ResolverTables,
    pub current_def_ids: BTreeSet<DefId>,
    pub root_crate_id: crate::ids::CrateId,
    pub local_def_ids: IdGen<LocalDefId>,
    pub language_items: HirLanguageItems,
    pub imported_effective_trait_methods: HashMap<(DefId, DefId), DefId>,
    /// Function-to-SCC membership computed before body lowering.
    pub inference_sccs: HashMap<DefId, DefId>,
    /// Dependency-first SCC order, including isolated components.
    pub inference_scc_order: Vec<DefId>,
    pub source_map: crate::source_map::SemanticSourceMap,
    /// Cached `DefId` lookup of the declaration owning each body.
    pub(crate) body_slots: BodySlotIndex,
    /// Pre-evaluated dependency const values; current-crate consts are added
    /// during inference and exported in artifacts.
    pub consts: HashMap<DefId, crate::hir::HirConst>,
    /// Current-crate `const` item IDs to evaluate during inference.
    pub const_ids: HashSet<DefId>,
    /// First type-position use span for each const used as a length or const generic arg.
    pub const_length_uses: HashMap<DefId, crate::lexer::Span>,
}

#[cfg(test)]
mod tests;
