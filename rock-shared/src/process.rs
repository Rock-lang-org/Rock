use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus};

/// A `cargo` command for building workspace binaries from a process Cargo
/// itself launched (a test binary, a `cargo run`).
///
/// Cargo hands its child the variables it sets for the crate being run
/// (`CARGO_MANIFEST_DIR`, `CARGO_PKG_NAME`, `OUT_DIR`, ...). Build scripts such
/// as ring's watch those through `rerun-if-env-changed`, and Cargo compares
/// them against its own environment, so a nested build that inherits them
/// reruns those scripts and invalidates the outer build's artifacts: every
/// `cargo build` after it recompiles them again. Clearing them keeps the
/// nested build in step with the outer one. Cargo's own configuration
/// variables (`CARGO_HOME`, `CARGO_TARGET_DIR`, `CARGO_PROFILE_*`, ...) stay.
pub fn nested_cargo_command() -> Command {
    // Reuse the toolchain that launched us rather than whatever `cargo` PATH
    // resolves to, which could rebuild the whole workspace with another rustc.
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let mut command = Command::new(cargo);
    for (key, _) in std::env::vars_os() {
        if is_cargo_crate_env(&key) {
            command.env_remove(key);
        }
    }
    command
}

fn is_cargo_crate_env(key: &OsStr) -> bool {
    let Some(key) = key.to_str() else {
        return false;
    };
    matches!(
        key,
        "CARGO"
            | "OUT_DIR"
            | "CARGO_MANIFEST_DIR"
            | "CARGO_MANIFEST_PATH"
            | "CARGO_MANIFEST_LINKS"
            | "CARGO_CRATE_NAME"
            | "CARGO_BIN_NAME"
            | "CARGO_PRIMARY_PACKAGE"
            | "CARGO_TARGET_TMPDIR"
            | "CARGO_RUSTC_CURRENT_DIR"
    ) || key.starts_with("CARGO_PKG_")
        || key.starts_with("CARGO_BIN_EXE_")
}

pub fn dev_target_binary_from_current_exe(binary_name: &str) -> Result<PathBuf, String> {
    let current_exe = std::env::current_exe()
        .map_err(|e| format!("Failed to resolve current executable path: {}", e))?;
    let invoked_exe = std::env::args_os().next().map(PathBuf::from);
    dev_target_binary_from_exes(&current_exe, invoked_exe.as_deref(), binary_name)
}

fn dev_target_binary_from_exes(
    current_exe: &Path,
    invoked_exe: Option<&Path>,
    binary_name: &str,
) -> Result<PathBuf, String> {
    let current_exe_candidate = dev_target_binary_from_exe(current_exe, binary_name)?;
    if current_exe_candidate.exists() {
        return Ok(current_exe_candidate);
    }

    // Sandboxed launchers can expose current_exe() through a private path while
    // preserving Cargo's original executable path in argv[0].
    if let Some(invoked_exe) = invoked_exe {
        let invoked_exe_candidate = dev_target_binary_from_exe(invoked_exe, binary_name)?;
        if invoked_exe_candidate.exists() {
            return Ok(invoked_exe_candidate);
        }
    }

    Ok(current_exe_candidate)
}

pub fn dev_target_binary_from_exe(
    current_exe: &Path,
    binary_name: &str,
) -> Result<PathBuf, String> {
    // Cargo's artifact-dir layout places test executables in
    // <profile>/build/<crate>/<hash>/out rather than <profile>/deps.
    let artifact_profile = current_exe
        .parent()
        .filter(|dir| dir.ends_with("out"))
        .and_then(|dir| dir.parent())
        .and_then(|dir| dir.parent())
        .and_then(|dir| dir.parent())
        .filter(|dir| dir.ends_with("build"))
        .and_then(|dir| dir.parent());
    let profile_dir = if let Some(profile_dir) = artifact_profile {
        profile_dir.to_path_buf()
    } else if current_exe
        .parent()
        .and_then(|parent| parent.file_name())
        .and_then(|name| name.to_str())
        == Some("deps")
    {
        current_exe
            .parent()
            .and_then(|deps| deps.parent())
            .ok_or_else(|| {
                format!(
                    "Failed to resolve Cargo profile directory from {}",
                    current_exe.display()
                )
            })?
            .to_path_buf()
    } else {
        current_exe
            .parent()
            .ok_or_else(|| {
                format!(
                    "Failed to resolve executable directory from {}",
                    current_exe.display()
                )
            })?
            .to_path_buf()
    };

    let executable_name = if cfg!(windows) {
        format!("{}.exe", binary_name)
    } else {
        binary_name.to_string()
    };
    Ok(profile_dir.join(executable_name))
}

/// Returns the child process exit code, or `1` when terminated by signal.
pub fn exit_code(status: ExitStatus) -> i32 {
    status.code().unwrap_or(1)
}

#[cfg(test)]
mod tests;
