//! Output and linking.
//!
//! Handles writing LLVM IR, object files, and linking executables for the
//! selected compilation target.

use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Once, OnceLock};

use inkwell::passes::PassBuilderOptions;
use inkwell::targets::{
    CodeModel, FileType, InitializationConfig, RelocMode, Target as LlvmTarget, TargetMachine,
    TargetTriple,
};
use inkwell::OptimizationLevel;

use super::{CodeGen, CodegenError};
use crate::target::{Target, TargetOs};

/// Overrides the linker driver for every target (e.g. a cross linker).
const LINKER_ENV: &str = "ROCK_LINKER";

/// The triple handed to LLVM. Darwin objects need a deployment version in the
/// triple, or LLVM emits no LC_BUILD_VERSION and ld64 warns on every link.
/// The minimums match the first macOS release for each architecture that
/// Rust also targets.
fn llvm_triple(target: &Target) -> String {
    match target.os {
        TargetOs::MacOs => {
            let arch = target.triple.split('-').next().unwrap_or("aarch64");
            let version = if arch == "x86_64" {
                "10.12.0"
            } else {
                "11.0.0"
            };
            format!("{arch}-apple-macosx{version}")
        }
        TargetOs::Linux | TargetOs::Windows => target.triple.clone(),
    }
}

fn target_machine(
    target: &Target,
    opt_level: OptimizationLevel,
) -> Result<TargetMachine, CodegenError> {
    static LLVM_INIT: Once = Once::new();
    LLVM_INIT.call_once(|| {
        LlvmTarget::initialize_all(&InitializationConfig::default());
    });

    let triple = TargetTriple::create(&llvm_triple(target));
    let llvm_target = LlvmTarget::from_triple(&triple).map_err(|e| {
        CodegenError::toolchain(format!(
            "LLVM has no backend for target '{}': {}",
            target.triple, e
        ))
    })?;
    // Executables are position-independent on Darwin and Windows.
    let reloc = match target.os {
        TargetOs::Linux => RelocMode::Default,
        TargetOs::MacOs | TargetOs::Windows => RelocMode::PIC,
    };
    llvm_target
        .create_target_machine(&triple, "generic", "", opt_level, reloc, CodeModel::Default)
        .ok_or_else(|| {
            CodegenError::toolchain(format!(
                "Failed to create a target machine for '{}'",
                target.triple
            ))
        })
}

/// The target machine for one compilation, with the optimization level it was
/// built for.
pub(super) struct ConfiguredTarget {
    machine: TargetMachine,
    opt_level: OptimizationLevel,
}

impl<'ctx> CodeGen<'ctx> {
    /// Build the target machine and stamp the module with its triple and data
    /// layout, so emitted IR and layout-dependent constants agree with object
    /// emission. The machine is kept for `write_object`.
    pub(crate) fn configure_target(
        &mut self,
        target: &Target,
        opt_level: OptimizationLevel,
    ) -> Result<(), CodegenError> {
        let machine = target_machine(target, opt_level)?;
        self.module.set_triple(&machine.get_triple());
        self.module
            .set_data_layout(&machine.get_target_data().get_data_layout());
        self.target_machine = Some(ConfiguredTarget { machine, opt_level });
        Ok(())
    }

    /// Write the LLVM IR to a file
    pub(crate) fn write_ir(&self, path: &Path) -> Result<(), CodegenError> {
        self.module
            .print_to_file(path)
            .map_err(|e| CodegenError::output(e.to_string(), path))
    }

    /// Get the LLVM IR as a string
    pub(crate) fn get_ir(&self) -> String {
        self.module.print_to_string().to_string()
    }

    /// Compile to an object file for the target set by `configure_target`.
    pub(crate) fn write_object(&self, path: &Path) -> Result<(), CodegenError> {
        let ConfiguredTarget { machine, opt_level } =
            self.target_machine.as_ref().ok_or_else(|| {
                CodegenError::toolchain(
                    "object emission requested before the target was configured",
                )
            })?;

        // Run optimization passes (skip at O0 — saves time without losing correctness)
        let passes = match opt_level {
            OptimizationLevel::None => None,
            OptimizationLevel::Less => Some("default<O1>"),
            OptimizationLevel::Default => Some("default<O2>"),
            OptimizationLevel::Aggressive => Some("default<O3>"),
        };
        if let Some(passes) = passes {
            self.module
                .run_passes(passes, machine, PassBuilderOptions::create())
                .map_err(|e| CodegenError::toolchain(e.to_string()))?;
        }

        machine
            .write_to_file(&self.module, FileType::Object, path)
            .map_err(|e| CodegenError::output(e.to_string(), path))
    }

    /// Compile to an executable by producing an object and linking
    ///
    /// # Arguments
    /// * `output_path` - Path to the output executable
    /// * `target` - Target the executable runs on
    /// * `crate_objects` - List of object files from external crates to link
    pub(crate) fn write_executable(
        &self,
        output_path: &Path,
        target: &Target,
        crate_objects: &[PathBuf],
    ) -> Result<(), CodegenError> {
        let link = linker_invocation(target, output_path)?;
        let obj_path = output_path.with_extension(target.object_extension());
        self.write_object(&obj_path)?;

        let command = |fuse_ld: Option<&OsString>| {
            let mut cmd = Command::new(&link.program);
            cmd.args(&link.leading)
                .args(fuse_ld)
                .arg(&obj_path)
                .args(crate_objects)
                .args(&link.trailing);
            cmd
        };

        // An auto-detected fast linker the driver may not accept is tried with
        // captured output first; on failure the default linker runs as usual.
        if let Some(FuseLd {
            flag,
            auto_detected: true,
        }) = &link.fuse_ld
        {
            if let Ok(output) = command(Some(flag)).output() {
                if output.status.success() {
                    let _ = std::io::stdout().write_all(&output.stdout);
                    let _ = std::io::stderr().write_all(&output.stderr);
                    let _ = std::fs::remove_file(&obj_path);
                    return Ok(());
                }
            }
        }
        let explicit_fuse_ld = link
            .fuse_ld
            .as_ref()
            .filter(|fuse_ld| !fuse_ld.auto_detected)
            .map(|fuse_ld| &fuse_ld.flag);

        let status = command(explicit_fuse_ld).status().map_err(|e| {
            CodegenError::link(format!(
                "Failed to run linker {}: {}",
                link.program.to_string_lossy(),
                e
            ))
        })?;

        if !status.success() {
            return Err(CodegenError::link(format!(
                "Linking failed with status {status}"
            )));
        }

        let _ = std::fs::remove_file(&obj_path);

        Ok(())
    }
}

/// A linker driver and the arguments placed before and after object inputs;
/// libraries come last so `--as-needed` linkers still resolve them.
struct LinkerInvocation {
    program: OsString,
    leading: Vec<OsString>,
    trailing: Vec<OsString>,
    /// `-fuse-ld=...` for C compiler drivers.
    fuse_ld: Option<FuseLd>,
}

struct FuseLd {
    flag: OsString,
    /// Found on `PATH` rather than requested, so a failed link falls back to
    /// the driver's default linker.
    auto_detected: bool,
}

/// Selects the linker a C compiler driver uses: `ROCK_FUSE_LD=mold|lld|...`
/// forces one, an empty value or `default` keeps the driver's default.
const FUSE_LD_ENV: &str = "ROCK_FUSE_LD";

/// Fast linkers probed on Linux, as `(executable the driver runs, -fuse-ld value)`,
/// fastest first.
const FAST_LINKERS: &[(&str, &str)] = &[("ld.mold", "mold"), ("ld.lld", "lld")];

/// Linux host links without `ROCK_LINKER` auto-detect a fast linker; an
/// explicit `ROCK_FUSE_LD` applies to every `cc`-style driver.
fn fuse_ld(target: &Target, linker_overridden: bool) -> Option<FuseLd> {
    if matches!(target.os, TargetOs::Windows) {
        return None;
    }
    if let Some(value) = std::env::var_os(FUSE_LD_ENV) {
        if value.is_empty() || value == "default" {
            return None;
        }
        let mut flag = OsString::from("-fuse-ld=");
        flag.push(value);
        return Some(FuseLd {
            flag,
            auto_detected: false,
        });
    }
    if !matches!(target.os, TargetOs::Linux) || linker_overridden {
        return None;
    }
    detected_fast_linker().map(|name| FuseLd {
        flag: format!("-fuse-ld={name}").into(),
        auto_detected: true,
    })
}

fn detected_fast_linker() -> Option<&'static str> {
    static DETECTED: OnceLock<Option<&'static str>> = OnceLock::new();
    *DETECTED.get_or_init(|| {
        let path = std::env::var_os("PATH")?;
        let dirs: Vec<PathBuf> = std::env::split_paths(&path).collect();
        FAST_LINKERS
            .iter()
            .find(|(exe, _)| dirs.iter().any(|dir| dir.join(exe).is_file()))
            .map(|(_, name)| *name)
    })
}

/// Selects the linker for `target`. A foreign target without an explicit
/// `ROCK_LINKER` is an error rather than a silent host link.
fn linker_invocation(
    target: &Target,
    output_path: &Path,
) -> Result<LinkerInvocation, CodegenError> {
    let override_linker = std::env::var_os(LINKER_ENV);
    if override_linker.is_none() && !target.is_host() {
        return Err(CodegenError::toolchain(format!(
            "cannot link for target '{}' on host '{}': set {} to a linker driver for that \
             target, or pass --no-link to emit an object file",
            target.triple,
            crate::sysroot::host_target_triple(),
            LINKER_ENV
        )));
    }

    let fuse_ld = fuse_ld(target, override_linker.is_some());
    let os_args = |values: &[&str]| values.iter().map(OsString::from).collect::<Vec<_>>();
    let invocation = match target.os {
        TargetOs::Linux => LinkerInvocation {
            program: override_linker.unwrap_or_else(|| "cc".into()),
            leading: vec!["-o".into(), output_path.into(), "-no-pie".into()],
            trailing: os_args(&["-lm", "-pthread"]),
            fuse_ld,
        },
        // libm and pthreads live in libSystem on Darwin.
        TargetOs::MacOs => LinkerInvocation {
            program: override_linker.unwrap_or_else(|| "cc".into()),
            leading: vec!["-o".into(), output_path.into()],
            trailing: Vec::new(),
            fuse_ld,
        },
        // MSVC link.exe; LIB from the developer environment locates the CRT
        // and SDK import libraries.
        TargetOs::Windows => {
            let mut out = OsString::from("/OUT:");
            out.push(output_path);
            LinkerInvocation {
                program: override_linker.unwrap_or_else(|| "link.exe".into()),
                // 8 MiB main-thread stack, as on Linux; link.exe defaults to 1 MiB.
                leading: vec![
                    "/NOLOGO".into(),
                    out,
                    "/SUBSYSTEM:CONSOLE".into(),
                    "/STACK:8388608".into(),
                ],
                trailing: os_args(&["libcmt.lib", "ws2_32.lib", "kernel32.lib", "shell32.lib"]),
                fuse_ld,
            }
        }
    };
    Ok(invocation)
}
