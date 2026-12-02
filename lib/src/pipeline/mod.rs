//! Compilation pipeline: configuration, frontend (source to finalized HIR),
//! and LLVM-free MIR preparation/checking.

mod config;
mod frontend;
mod mir_prep;
#[cfg(test)]
mod tests;

pub use config::{Config, CrateKind, DebugPrint, SourceProvider};
pub use mir_prep::{prepare_mir_program, PreparedMirProgram};

use crate::analysis;
use crate::artifact::CompilerProducts;
use crate::ast::Program;
use crate::crate_system::ExternArtifactCache;
use crate::diagnostic::Diagnostics;

#[derive(Debug, Clone)]
pub struct CompileOutput {
    pub ast: Program,
    pub products: Option<CompilerProducts>,
    /// Lint warnings of a successful compilation.
    pub warnings: Diagnostics,
}

/// Validates a program through type checking, borrow checking, and MIR contract
/// validation without initializing LLVM or writing an object, executable, or IR
/// file.
pub fn check(config: &Config) -> Result<CompileOutput, Diagnostics> {
    mir_prep::check_impl(config)
}

/// Run the source frontend through finalized HIR without MIR or code generation.
pub fn analyze(config: &Config) -> Result<analysis::Analysis, Diagnostics> {
    frontend::compile_frontend(config).map(|frontend| frontend.analysis)
}

/// Run the source frontend while reusing already-decoded external `.rkca`
/// artifact contexts from `cache` when artifact metadata is unchanged.
pub fn analyze_with_extern_cache(
    config: &Config,
    cache: &ExternArtifactCache,
) -> Result<analysis::Analysis, Diagnostics> {
    frontend::compile_frontend_with_cache(config, Some(cache)).map(|frontend| frontend.analysis)
}

pub fn module_name_from_entry(entry_file: &std::path::Path) -> String {
    entry_file
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("main")
        .to_string()
}
