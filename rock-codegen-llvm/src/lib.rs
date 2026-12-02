//! LLVM 18 code generation backend for the Rock compiler.
//!
//! Consumes validated [`rock_lib::backend_api::PreparedMirProgram`] values from
//! `rock-lib` and emits LLVM IR, native object files, or linked executables via
//! `inkwell`. Keeping LLVM isolated in this crate allows `rock-lib` and
//! `rock-lsp` to build and test without LLVM 18.

mod backend;
mod codegen;

// The moved backend modules address compiler internals through `crate::`.
pub(crate) use rock_lib::{
    diagnostic, ids, intrinsics, lexer, mir, sysroot, target, type_context, type_services, types,
};
#[cfg(test)]
pub(crate) use rock_lib::mono;

use rock_lib::ast::Program;
use rock_lib::backend_api::PreparedMirProgram;
use rock_lib::diagnostic::Diagnostics;
use rock_lib::{CompileOutput, Config};

pub fn compile(config: &Config) -> Result<Program, Diagnostics> {
    backend::compile_impl(config, false).map(|output| output.ast)
}

/// Like [`compile`], but also returns the warnings of a successful build.
pub fn compile_with_warnings(config: &Config) -> Result<CompileOutput, Diagnostics> {
    backend::compile_impl(config, false)
}

pub fn compile_with_products(config: &Config) -> Result<CompileOutput, Diagnostics> {
    backend::compile_impl(config, true)
}

pub fn emit_mir_program(
    config: &Config,
    prepared: PreparedMirProgram,
) -> Result<CompileOutput, Diagnostics> {
    backend::emit_llvm_output(config, prepared)
}
