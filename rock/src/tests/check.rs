use std::{fs, path::Path, process::Command};

use rock_shared::process::dev_target_binary_from_current_exe;

use super::support::{
    prepare_rock_cli, run_command_output, temp_test_dir, write_package_with_options,
};

#[test]
fn check_matches_build_lint_diagnostics_without_emitting_root_products() {
    prepare_rock_cli();
    let rock = dev_target_binary_from_current_exe("rock").unwrap();
    for (entry, source) in [
        ("src/main.rk", "main = ->\n    unused = 1\n    42\n"),
        ("src/lib.rk", "< answer = ->\n    unused = 1\n    42\n"),
    ] {
        let root = temp_test_dir("check_lints");
        write_package_with_options(&root, "example", entry, &[], source, true);
        let run =
            |args: &[&str]| run_command_output(Command::new(&rock).current_dir(&root).args(args));
        let passed = run(&["check", "-Dunused", "-Aunused"]);
        assert!(
            passed.status.success(),
            "{}",
            String::from_utf8_lossy(&passed.stderr)
        );
        assert!(!root.join("build").exists());
        let diagnostics = ["check", "build"].map(|command| {
            let failed = run(&[command, "-Aunused", "-Dunused_variables"]);
            assert_eq!(failed.status.code(), Some(1));
            String::from_utf8(failed.stdout).unwrap()
        });
        assert!(diagnostics[0].contains("unused"), "{}", diagnostics[0]);
        assert_eq!(diagnostics[0], diagnostics[1]);
        fs::remove_dir_all(root).unwrap();
    }
}

fn assert_check_foreign_target_with_packaged_std(triple: &str) {
    prepare_rock_cli();
    let rock = dev_target_binary_from_current_exe("rock").unwrap();
    let rockc = dev_target_binary_from_current_exe("rockc").unwrap();
    let rockup = dev_target_binary_from_current_exe("rockup").unwrap();
    let workspace = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let root = temp_test_dir(&format!("cross_check_{triple}"));
    let sysroot = root.join("sysroot");
    write_package_with_options(
        &root,
        "app",
        "src/main.rk",
        &[],
        "main = !->\n    \"hello\".println!\n",
        false,
    );
    let packaged = run_command_output(
        Command::new(&rockup)
            .args(["dev", "std", "package", "--path"])
            .arg(workspace.join("std"))
            .arg("--sysroot")
            .arg(&sysroot)
            .arg("--rockc")
            .arg(&rockc)
            .args(["--target", triple]),
    );
    assert!(
        packaged.status.success(),
        "{}",
        String::from_utf8_lossy(&packaged.stderr)
    );
    let checked = run_command_output(
        Command::new(&rock)
            .current_dir(&root)
            .env("ROCK_SYSROOT", &sysroot)
            .args(["check", "--target", triple]),
    );
    assert!(
        checked.status.success(),
        "{}",
        String::from_utf8_lossy(&checked.stderr)
    );
    assert!(!root.join("build").exists());
    fs::remove_dir_all(root).unwrap();
}

#[test]
#[ignore = "compiles std from scratch; run in CI with -- --ignored"]
fn check_foreign_targets_with_packaged_std_windows() {
    assert_check_foreign_target_with_packaged_std("x86_64-pc-windows-msvc");
}

#[test]
#[ignore = "compiles std from scratch; run in CI with -- --ignored"]
fn check_foreign_targets_with_packaged_std_macos() {
    assert_check_foreign_target_with_packaged_std("aarch64-apple-darwin");
}
