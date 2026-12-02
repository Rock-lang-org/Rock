pub use crate::lexer::Span;

pub mod analysis;
pub mod ast;
pub(crate) mod codegen;
pub(crate) mod collect;
pub(crate) mod crate_artifact;
pub(crate) mod crate_system;
mod dead_code;
pub mod diagnostic;
pub mod fmt;
pub(crate) mod hir;
pub(crate) mod ids;
pub(crate) mod infer;
pub(crate) mod intrinsics;
pub(crate) mod language_items;
mod lexer;
pub mod lint;
pub(crate) mod lower;
pub mod macro_expansion;
pub(crate) mod mir;
pub(crate) mod mono;
pub mod parser;
mod pipeline;
pub mod products;
pub(crate) mod selection;
pub mod source_loader;
pub(crate) mod source_map;
pub use rock_shared::sysroot;
pub use rock_shared::target;
pub(crate) mod timing;
pub(crate) mod traits;
pub(crate) mod type_context;
pub(crate) mod type_lowering;
pub(crate) mod type_services;
pub(crate) mod types;

pub use pipeline::{
    analyze, check, compile, compile_with_products, compile_with_warnings, CompileOutput, Config,
    CrateKind, DebugPrint, SourceProvider,
};
pub use source_loader::source_load_errors_to_diagnostics;

#[cfg(test)]
mod layering_tests;
