use super::{
    dev_target_binary_from_exe, dev_target_binary_from_exes, is_cargo_crate_env,
    nested_cargo_command,
};
use std::{ffi::OsStr, fs, path::PathBuf};

#[test]
fn test_cargo_crate_env_covers_crate_variables_but_not_cargo_configuration() {
    for key in [
        "CARGO",
        "OUT_DIR",
        "CARGO_MANIFEST_DIR",
        "CARGO_MANIFEST_LINKS",
        "CARGO_PKG_NAME",
        "CARGO_PKG_VERSION_MAJOR",
        "CARGO_CRATE_NAME",
        "CARGO_BIN_EXE_rock",
        "CARGO_TARGET_TMPDIR",
    ] {
        assert!(
            is_cargo_crate_env(OsStr::new(key)),
            "{key} should be cleared"
        );
    }
    for key in [
        "CARGO_HOME",
        "CARGO_TARGET_DIR",
        "CARGO_PROFILE_RELEASE_LTO",
        "CARGO_BUILD_JOBS",
        "CARGO_INCREMENTAL",
        "CC",
        "PATH",
    ] {
        assert!(!is_cargo_crate_env(OsStr::new(key)), "{key} should be kept");
    }
}

#[test]
fn test_nested_cargo_command_clears_the_variables_cargo_test_set() {
    // `cargo test` sets these for this very test binary.
    assert!(std::env::var_os("CARGO_MANIFEST_DIR").is_some());
    assert!(std::env::var_os("CARGO_PKG_NAME").is_some());

    let command = nested_cargo_command();
    let removed: Vec<&OsStr> = command
        .get_envs()
        .filter(|(_, value)| value.is_none())
        .map(|(key, _)| key)
        .collect();
    assert!(removed.contains(&OsStr::new("CARGO_MANIFEST_DIR")));
    assert!(removed.contains(&OsStr::new("CARGO_PKG_NAME")));
    assert!(command.get_envs().all(|(_, value)| value.is_none()));
}

#[test]
fn test_dev_target_binary_from_test_binary_uses_profile_dir() {
    let current = PathBuf::from("/workspace/target/debug/deps/rock-abc123");

    assert_eq!(
        dev_target_binary_from_exe(&current, "rockc").unwrap(),
        PathBuf::from("/workspace/target/debug")
            .join(format!("rockc{}", std::env::consts::EXE_SUFFIX))
    );
}

#[test]
fn test_dev_target_binary_from_binary_uses_same_directory() {
    let current = PathBuf::from("/workspace/target/release/rock");

    assert_eq!(
        dev_target_binary_from_exe(&current, "rockc").unwrap(),
        PathBuf::from("/workspace/target/release")
            .join(format!("rockc{}", std::env::consts::EXE_SUFFIX))
    );
}

#[test]
fn test_dev_target_binary_from_artifact_dir_uses_profile_dir() {
    for profile in ["debug", "release"] {
        let profile_dir = PathBuf::from("/workspace/target").join(profile);
        let current = profile_dir.join("build/rock/abc123/out/rock-abc123");
        assert_eq!(
            dev_target_binary_from_exe(&current, "rockc").unwrap(),
            profile_dir.join(format!("rockc{}", std::env::consts::EXE_SUFFIX))
        );
    }
}

#[test]
fn test_dev_target_binary_from_unrelated_out_directory_stays_adjacent() {
    let current = PathBuf::from("/workspace/custom/rock/abc123/out/rock");
    assert_eq!(
        dev_target_binary_from_exe(&current, "rockc").unwrap(),
        current
            .parent()
            .unwrap()
            .join(format!("rockc{}", std::env::consts::EXE_SUFFIX))
    );
}

#[test]
fn test_dev_target_binary_uses_invocation_path_when_current_exe_is_sandboxed() {
    let base = std::env::temp_dir().join(format!("rock-process-test-{}", std::process::id()));
    let profile_dir = base.join("target/debug");
    let rockc = profile_dir.join(format!("rockc{}", std::env::consts::EXE_SUFFIX));
    fs::create_dir_all(&profile_dir).unwrap();
    fs::write(&rockc, b"").unwrap();

    let resolved = dev_target_binary_from_exes(
        &base.join(".sandbox/rock"),
        Some(&profile_dir.join("rock")),
        "rockc",
    )
    .unwrap();

    assert_eq!(resolved, rockc);
    let _ = fs::remove_dir_all(base);
}
