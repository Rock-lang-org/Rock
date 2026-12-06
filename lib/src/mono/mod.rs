//! Monomorphization pass
//!
//! Specializes generic functions and types by creating concrete versions
//! for each set of type arguments used in the program.

mod hir_types {
    pub type HirProgram = crate::hir::HirProgramFor<crate::hir::AcceptedHir>;
    pub type HirFunction = crate::hir::HirFunctionFor<crate::hir::AcceptedHir>;
    pub type HirImpl = crate::hir::HirImplFor<crate::hir::AcceptedHir>;
    pub type HirBlock = crate::hir::HirBlockFor<crate::hir::AcceptedHir>;
    pub type HirStmt = crate::hir::HirStmtFor<crate::hir::AcceptedHir>;
    pub type HirExpr = crate::hir::HirExprFor<crate::hir::AcceptedHir>;
    pub type HirExprKind = crate::hir::HirExprKindFor<crate::hir::AcceptedHir>;

    #[cfg(test)]
    pub(crate) use crate::hir::impl_requires_downstream_specialization;
    pub(crate) use crate::hir::{
        hir_function_is_codegen_concrete, HirCallTarget, HirImplOwner, HirImplReceiverPattern,
        HirMethodCallTarget, HirParam, HirSelectedMethodTarget, HirVarRef, HirVarTarget,
        HirVariantFields,
    };
}

mod array_lengths;
mod body_edges;
mod callable;
mod demand;
mod diagnostic_context;
mod drop_fields;
mod error;
mod external;
mod identity_context;
mod impl_lookup;
mod methods;
mod process;
mod registration;
mod registry;
mod specialize;
mod substitute;
mod symbol_identity;
mod type_interning;

use crate::collect::resolver::ResolverTables;
use crate::crate_system::CrateContext;
use crate::diagnostic::Diagnostics;
#[cfg(test)]
use crate::hir::AcceptedHirProgram;
use crate::ids::{DefId, HirLocalId, TypeId};
use crate::infer::ResolvedHirProgram;
use crate::source_map::SemanticSourceMap;
use crate::type_context::TypeContext;
use crate::type_services::normalize::TypeNormalizationEnv;
use crate::types::Type;
use hir_types::*;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

pub use crate::ids::InstanceId;
pub use error::{MonoError, MonoErrorKind};
pub(crate) use identity_context::CompilationIdentityContext;
pub use registry::{
    GeneratedMethodInstance, InstanceImplOwner, InstanceKey, InstanceOrigin, InstanceRecord,
    InstanceRegistry, InstanceSymbols, MonomorphizedProgram, PreMirInstanceBodies,
};

/// Monomorphize a program with its session source metadata.
///
/// Source locations are intentionally an explicit input so production callers
/// cannot silently discard binding and declaration spans before MIR lowering.
#[cfg(test)]
pub fn monomorphize(
    program: AcceptedHirProgram,
    source_map: SemanticSourceMap,
) -> Result<MonomorphizedProgram, Diagnostics> {
    let mut mono = Monomorphizer::new().with_source_map(source_map);
    let program = mono.process(program.into_program());
    mono.state.diagnostics.return_if_err()?;
    let (instances, pre_mir_instance_bodies) = mono.state.instances.into_parts();
    Ok(MonomorphizedProgram {
        program,
        instances,
        pre_mir_instance_bodies,
        generated_drop_instances: mono.state.generated_drop_instances,
        type_context: mono.state.type_context,
        source_map: mono.state.source_map,
    })
}

/// Monomorphize a program with external crate support
///
/// This function accepts a CrateContext containing loaded external crates and
/// monomorphizes generic functions from those crates when they are used.
///
/// # Arguments
/// * `program` - The HIR program to monomorphize
/// * `crate_ctx` - The crate context with loaded external crates
///
/// # Returns
/// The monomorphized program wrapper with specialized generic functions
pub(crate) fn monomorphize_with_crates(
    program: ResolvedHirProgram,
    crate_ctx: &CrateContext,
    identity_context: CompilationIdentityContext,
    crate_kind: crate::CrateKind,
    overflow_checks: bool,
) -> Result<MonomorphizedProgram, Diagnostics> {
    let ResolvedHirProgram {
        program,
        resolver,
        type_context,
        normalization_env,
        source_map,
        root_crate_id,
        consts,
        ..
    } = program;
    let mut mono = Monomorphizer::with_type_context(type_context);
    mono.env.crate_kind = crate_kind;
    mono.env.overflow_checks = overflow_checks;
    mono.env.root_crate_id = root_crate_id;
    mono.state.source_map = source_map;
    mono.env.normalization_env = normalization_env.into();
    mono.env.identity_context = identity_context;
    mono.env.resolver = resolver;
    mono.env.consts = consts;
    let program = mono.process_with_crates(program.into_program(), crate_ctx);
    // Shipped bodies decode on first use; one that failed was skipped there.
    for dependency in crate_ctx.extern_crates() {
        for error in dependency.body_providers().decode_errors() {
            mono.state
                .diagnostics
                .push(crate::diagnostic::Diagnostic::for_toolchain(format!(
                    "Failed to load a body shipped by crate '{}': {error}",
                    dependency.name()
                )));
        }
    }
    mono.state.diagnostics.return_if_err()?;
    let (instances, pre_mir_instance_bodies) = mono.state.instances.into_parts();
    Ok(MonomorphizedProgram {
        program,
        instances,
        pre_mir_instance_bodies,
        generated_drop_instances: mono.state.generated_drop_instances,
        type_context: mono.state.type_context,
        source_map: mono.state.source_map,
    })
}

/// Read-only compilation environment and declaration tables seeded before specialization.
struct MonoEnv {
    /// Production uses the explicit target kind; the standalone HIR API
    /// compiles a complete library without source visibility information.
    crate_kind: crate::CrateKind,
    /// Value of `~OverflowChecks!` in every body this compilation generates,
    /// including bodies shipped by dependencies.
    overflow_checks: bool,
    root_crate_id: crate::ids::CrateId,
    language_items: crate::hir::HirLanguageItems,
    /// Concrete function payloads, selected exclusively by canonical identity.
    concrete_functions: HashMap<DefId, HirFunction>,
    /// Generic function payloads, including external providers, keyed by canonical identity.
    generic_functions: HashMap<DefId, HirFunction>,
    /// Source/display names for function symbols after their DefId has been selected.
    function_names_by_id: HashMap<DefId, String>,
    /// Canonicalization environment carried from inference into specialization.
    normalization_env: std::sync::Arc<TypeNormalizationEnv>,
    /// Stable product identities used for backend symbols and fingerprints.
    identity_context: CompilationIdentityContext,
    /// Resolver tables used for canonical instance identity.
    resolver: ResolverTables,
    /// Dependency crate records borrowed via `Arc` for lazy on-demand lookup.
    dependency_crates: Vec<Arc<crate::crate_system::ExternCrateRecord>>,
    /// Local traits with default method bodies for lazy default instantiation.
    local_traits_with_defaults: HashMap<DefId, crate::hir::AcceptedHirTrait>,
    /// Trait implementations keyed by canonical trait identity.
    trait_impls: HashMap<DefId, Vec<HirImpl>>,
    /// Index mapping trait impl DefId to `(trait_id, bucket_idx)` inside `trait_impls`.
    trait_impl_index: HashMap<DefId, (DefId, usize)>,
    /// Concrete implementation methods keyed by `(impl, trait member)`.
    ///
    /// This is copied from HIR after conformance has injected default methods.
    /// Mono must consume this identity relationship instead of rediscovering a
    /// method through its display name.
    effective_trait_methods: HashMap<(DefId, DefId), DefId>,
    /// Standalone generic impls keyed by canonical impl identity.
    generic_impls: HashMap<DefId, HirImpl>,
    /// Nominal field types keyed by canonical struct/enum identity for recursive drop glue.
    nominal_field_types: HashMap<DefId, Vec<Type>>,
    /// Source spans for nominal fields used while materializing recursive drop glue.
    nominal_field_spans: HashMap<DefId, Vec<Option<crate::lexer::Span>>>,
    /// Canonical Drop trait identity from the effective language item registry.
    drop_trait_id: Option<DefId>,
    /// Canonical Drop member identity from the effective language item registry.
    drop_method_id: Option<DefId>,
    /// Evaluated values keyed by the selected associated const's method ID.
    consts: HashMap<DefId, crate::hir::HirConst>,
}

/// Accumulated specialization outputs, interned types, diagnostics, and source spans.
struct MonoState {
    /// Registry of concrete instances.
    instances: InstanceRegistry,
    object_instances: HashMap<InstanceKey, demand::ObjectInstance>,
    /// Intern table for canonical type identities used at mono boundaries.
    type_context: TypeContext,
    /// Counter for generating unique names
    counter: u32,
    /// Exact Drop selections generated by mono, keyed by the concrete receiver type.
    generated_drop_instances: std::collections::BTreeMap<TypeId, GeneratedMethodInstance>,
    /// Selection failures discovered while monomorphizing generated method edges.
    diagnostics: Diagnostics,
    /// Session-only source locations consumed by MIR and diagnostics.
    source_map: SemanticSourceMap,
}

/// Transient per-body and recursive drop-glue traversal state.
#[derive(Default)]
struct MonoTraversal {
    /// Current local types keyed by canonical HIR local identity.
    var_types: HashMap<HirLocalId, TypeId>,
    current_function_owner: Option<DefId>,
    /// Drop impl instance keys currently being specialized for automatic drop glue.
    drop_monomorphization_in_progress: HashSet<(DefId, Vec<TypeId>)>,
    /// Nominal types currently being expanded for field drop specialization.
    drop_field_monomorphization_in_progress: HashSet<TypeId>,
    /// Types already processed by `monomorphize_drop_for_type`.
    monomorphized_drop_types: HashSet<TypeId>,
}

impl MonoEnv {
    pub(super) fn push_trait_impl(&mut self, trait_id: DefId, imp: HirImpl) {
        let impl_id = imp.id;
        let bucket = self.trait_impls.entry(trait_id).or_default();
        let idx = bucket.len();
        bucket.push(imp);
        self.trait_impl_index
            .entry(impl_id)
            .or_insert((trait_id, idx));
    }
}

struct Monomorphizer {
    env: MonoEnv,
    state: MonoState,
    traversal: MonoTraversal,
}

impl Monomorphizer {
    #[cfg(test)]
    fn new() -> Self {
        Self::with_type_context(TypeContext::new())
    }

    #[cfg(test)]
    fn with_source_map(mut self, source_map: SemanticSourceMap) -> Self {
        self.state.source_map = source_map;
        self
    }

    fn with_type_context(type_context: TypeContext) -> Self {
        Self {
            env: MonoEnv {
                crate_kind: crate::CrateKind::Lib,
                overflow_checks: true,
                root_crate_id: crate::ids::CrateId(0),
                language_items: crate::hir::HirLanguageItems::default(),
                concrete_functions: HashMap::new(),
                generic_functions: HashMap::new(),
                function_names_by_id: HashMap::new(),
                normalization_env: Default::default(),
                identity_context: CompilationIdentityContext::local_default(),
                resolver: ResolverTables::default(),
                dependency_crates: Vec::new(),
                local_traits_with_defaults: HashMap::new(),
                trait_impls: HashMap::new(),
                trait_impl_index: HashMap::new(),
                effective_trait_methods: HashMap::new(),
                generic_impls: HashMap::new(),
                nominal_field_types: HashMap::new(),
                nominal_field_spans: HashMap::new(),
                drop_trait_id: None,
                drop_method_id: None,
                consts: HashMap::new(),
            },
            state: MonoState {
                instances: InstanceRegistry::new(),
                object_instances: HashMap::new(),
                type_context,
                counter: 0,
                generated_drop_instances: std::collections::BTreeMap::new(),
                diagnostics: Diagnostics::default(),
                source_map: SemanticSourceMap::default(),
            },
            traversal: MonoTraversal::default(),
        }
    }
}

#[cfg(test)]
mod tests;
