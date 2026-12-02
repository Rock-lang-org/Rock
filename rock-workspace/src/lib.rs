//! Workspace, package, dependency, artifact caching, bundled sysroot, and
//! `rockc` orchestration shared by the `rock` CLI and `rock-lsp`.

pub mod artifact;
pub mod build;
pub mod bundled_sysroot;
pub mod compile;
pub mod deps;
pub mod package;
pub mod progress;
pub mod project;
pub mod rockc;

#[cfg(test)]
mod tests;
