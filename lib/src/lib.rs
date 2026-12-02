pub use crate::lexer::Span;

pub mod analysis;
pub mod artifact;
pub mod ast;
pub(crate) mod collect;
#[doc(hidden)]
pub mod crate_system;
mod dead_code;
pub mod diagnostic;
pub mod fmt;
#[doc(hidden)]
pub mod hir;
#[doc(hidden)]
pub mod ids;
pub(crate) mod infer;
#[doc(hidden)]
pub mod intrinsics;
pub(crate) mod language_items;
#[doc(hidden)]
pub mod lexer;
pub mod lint;
pub(crate) mod lower;
pub mod macro_expansion;
#[doc(hidden)]
pub mod mir;
#[doc(hidden)]
pub mod mono;
pub mod parser;
mod pipeline;
pub(crate) mod selection;
pub mod source_loader;
pub(crate) mod source_map;
pub use rock_shared::sysroot;
pub use rock_shared::target;
#[doc(hidden)]
pub mod timing;
#[doc(hidden)]
pub mod type_context;
pub(crate) mod type_lowering;
#[doc(hidden)]
pub mod type_services;
#[doc(hidden)]
pub mod types;

pub use pipeline::{
    analyze, analyze_with_extern_cache, check, CompileOutput, Config, CrateKind, DebugPrint,
    SourceProvider,
};
pub use crate_system::ExternArtifactCache;
pub use source_loader::source_load_errors_to_diagnostics;

/// Internal compiler handoff surface consumed by backend crates such as
/// `rock-codegen-llvm` and backend integration tests. Not part of the stable
/// public library API.
#[doc(hidden)]
pub mod backend_api {
    pub use crate::artifact::link::{attach_product_link_records, attach_product_object_path};
    pub use crate::crate_system::{CrateContext, DependencyLinkInputs};
    pub use crate::pipeline::{module_name_from_entry, prepare_mir_program, PreparedMirProgram};
    pub use crate::timing::PhaseTimer;
}

#[cfg(test)]
mod layering_tests;
