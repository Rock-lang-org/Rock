use std::collections::HashSet;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command as ProcessCommand, Output};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use rock_workspace::{
    bundled_sysroot::{current_sysroot_layout, STD_CRATE_NAME},
    package::Package,
};

static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Prepares the tools rock runs: builds the dev `rockc` and `rockup` next to
/// the test binary, where rock looks for them, and captures their output so
/// it shows up in failures instead of the test log. Runs once per process.
pub(crate) fn prepare_dev_tools() {
    static PREPARED: std::sync::OnceLock<()> = std::sync::OnceLock::new();
    PREPARED.get_or_init(|| {
        rock_workspace::progress::set_capture_tool_output(true);
        ensure_dev_binary_built("rockc").unwrap();
        ensure_dev_binary_built("rockup").unwrap();
    });
}

/// Set for isolated test children: the parent already built every dev binary.
const DEV_TOOLS_BUILT: &str = "ROCK_TEST_DEV_TOOLS_BUILT";

/// Prepares the dev tools and the `rock` binary itself, for tests that run the CLI.
pub(crate) fn prepare_rock_cli() {
    prepare_dev_tools();
    ensure_dev_binary_built("rock").unwrap();
}

/// Builds the workspace `package` binary in the profile of the test binary,
/// once per process.
pub(crate) fn ensure_dev_binary_built(package: &str) -> Result<(), String> {
    static BUILT_PACKAGES: std::sync::OnceLock<Mutex<HashSet<String>>> = std::sync::OnceLock::new();
    let built_packages = BUILT_PACKAGES.get_or_init(|| Mutex::new(HashSet::new()));
    let mut built_packages = built_packages
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if built_packages.contains(package) {
        return Ok(());
    }
    // An isolated child reuses the parent's binaries. Cargo relinks a binary
    // into the target directory even on a no-op build, and the parent's other
    // tests could spawn it in that window.
    if std::env::var_os(DEV_TOOLS_BUILT).is_some() {
        built_packages.insert(package.to_string());
        return Ok(());
    }

    let workspace_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .ok_or("Failed to resolve workspace root for dev binary build")?;
    let binary = rock_shared::process::dev_target_binary_from_current_exe(package)?;
    let mut command = rock_shared::process::nested_cargo_command();
    command
        .current_dir(workspace_root)
        .args(["build", "-p", package]);
    if binary.parent().and_then(|dir| dir.file_name()) == Some(OsStr::new("release")) {
        command.arg("--release");
    }
    let output = command
        .output()
        .map_err(|e| format!("Failed to spawn cargo build for {}: {}", package, e))?;
    if !output.status.success() {
        return Err(format!(
            "cargo build -p {} failed with status {}; stdout:\n{}\nstderr:\n{}",
            package,
            output.status,
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ));
    }

    built_packages.insert(package.to_string());
    Ok(())
}

/// Re-run only this test when it needs process-local environment or cwd state.
/// Overrides belong to the child command, never to the concurrent parent suite.
pub(crate) fn run_isolated_test(name: &str, env: &[(&str, &OsStr)]) -> bool {
    const ISOLATED_TEST: &str = "ROCK_ISOLATED_TEST";
    prepare_rock_cli();
    if std::env::var(ISOLATED_TEST).as_deref() == Ok(name) {
        return false;
    }
    let mut command = ProcessCommand::new(std::env::current_exe().unwrap());
    command
        .args([name, "--exact", "--nocapture"])
        .env(ISOLATED_TEST, name)
        .env(DEV_TOOLS_BUILT, "1")
        .env("ROCKC", rock_workspace::rockc::resolve_rockc_path().unwrap());
    for (key, value) in env {
        command.env(key, value);
    }
    let output = run_command_output(&mut command);
    assert!(
        output.status.success(),
        "isolated test {name} failed; stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        String::from_utf8_lossy(&output.stdout).contains("1 passed"),
        "isolated test filter must execute exactly one test: {name}"
    );
    true
}

pub(crate) fn temp_test_dir(name: &str) -> PathBuf {
    prepare_dev_tools();
    let id = TEST_COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = canonical_temp_dir().join(format!("rock_cli_{}_{}_{}", name, std::process::id(), id));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

pub(crate) fn write_package(
    root: &Path,
    name: &str,
    lib_path: &str,
    deps: &[(&str, String)],
    source: &str,
) {
    write_package_with_options(root, name, lib_path, deps, source, false);
}

pub(crate) fn write_package_with_options(
    root: &Path,
    name: &str,
    lib_path: &str,
    deps: &[(&str, String)],
    source: &str,
    no_std: bool,
) {
    let target = if Path::new(lib_path).file_name() == Some(OsStr::new("main.rk")) {
        "[[bin]]"
    } else {
        "[lib]"
    };
    let mut manifest = format!(
        "[crate]\nname = \"{}\"\nversion = \"0.1.0\"\nno_std = {}\n\n{}\npath = \"{}\"\n",
        name, no_std, target, lib_path
    );

    if !deps.is_empty() {
        manifest.push_str("\n[dependencies]\n");
        for (dep_name, dep_path) in deps {
            manifest.push_str(&format!("{} = {{ path = '{}' }}\n", dep_name, dep_path));
        }
    }

    fs::create_dir_all(root).unwrap();
    fs::write(root.join("rock.toml"), manifest).unwrap();

    let lib_file = root.join(lib_path);
    if let Some(parent) = lib_file.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(lib_file, source).unwrap();
}

pub(crate) fn build_project(
    root: &Path,
    profile: rock_workspace::package::BuildProfile,
) -> Result<PathBuf, String> {
    let products = rock_workspace::build::build_project_for_target(root, profile, Vec::new(), None)?;
    let paths = products.paths().cloned().collect::<Vec<_>>();
    assert_eq!(
        paths.len(),
        1,
        "single-target fixture must have one build output"
    );
    Ok(paths[0].clone())
}

pub(crate) fn run_project(
    root: &Path,
    profile: rock_workspace::package::BuildProfile,
    args: &[String],
) -> Result<i32, String> {
    rock_workspace::build::run_project(root, profile, Vec::new(), args, None)
}

pub(super) fn assert_sysroot_std_files_exist() {
    let layout = current_sysroot_layout().unwrap();

    assert!(layout.std_artifact.exists());
    assert!(layout.std_object.exists());
    assert!(layout.manifest_path.exists());
    assert!(layout.components_path.exists());
}

pub(super) fn write_answer_std(root: &Path, answer: i32) {
    write_package(
        root,
        STD_CRATE_NAME,
        "lib.rk",
        &[],
        "< mod prelude\n< mod math\n",
    );
    fs::write(root.join("prelude.rk"), "< std::math::answer\n").unwrap();
    fs::write(
        root.join("math.rk"),
        format!("< answer = -> {}\n< answer\n", answer),
    )
    .unwrap();
}

pub(crate) fn load_package(root: PathBuf) -> Package {
    Package::load(root).unwrap()
}

pub(crate) fn load_dependency_package(root: PathBuf, project_root: &Path) -> Package {
    let mut package = load_package(root);
    package.use_project_build(&dunce::canonicalize(project_root).unwrap());
    package
}

pub(crate) fn run_command_output(command: &mut ProcessCommand) -> Output {
    command
        .output()
        .unwrap_or_else(|e| panic!("failed to spawn child process with captured output: {}", e))
}

pub(crate) fn assert_executable_exit_code(executable: &Path, expected: i32) {
    let mut command = ProcessCommand::new(executable);
    let output = run_command_output(&mut command);

    assert_eq!(
        output.status.code(),
        Some(expected),
        "expected {} to exit with {}; stdout:\n{}\nstderr:\n{}",
        executable.display(),
        expected,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn isolated_test_overrides_are_child_local() {
    let previous = std::env::var_os("ROCK_TEST_CHILD_VALUE");
    let previous_dir = std::env::current_dir().unwrap();
    if run_isolated_test(
        "tests::support::isolated_test_overrides_are_child_local",
        &[("ROCK_TEST_CHILD_VALUE", OsStr::new("child-only"))],
    ) {
        assert_eq!(std::env::var_os("ROCK_TEST_CHILD_VALUE"), previous);
        assert_eq!(std::env::current_dir().unwrap(), previous_dir);
        return;
    }
    assert_eq!(
        std::env::var("ROCK_TEST_CHILD_VALUE").unwrap(),
        "child-only"
    );
    let root = temp_test_dir("isolated_cwd");
    std::env::set_current_dir(&root).unwrap();
    assert_eq!(std::env::current_dir().unwrap(), root);
    std::env::set_current_dir(previous_dir).unwrap();
    fs::remove_dir_all(root).unwrap();
}

#[test]
fn test_run_command_output_captures_child_stdout_and_stderr() {
    #[cfg(not(windows))]
    let mut command = {
        let mut command = ProcessCommand::new("sh");
        command.args([
            "-c",
            "printf visible-stdout; printf visible-stderr >&2; exit 3",
        ]);
        command
    };
    #[cfg(windows)]
    let mut command = {
        let mut command = ProcessCommand::new("powershell");
        command.args([
            "-NoProfile",
            "-Command",
            "[Console]::Out.Write('visible-stdout'); [Console]::Error.Write('visible-stderr'); exit 3",
        ]);
        command
    };

    let output = run_command_output(&mut command);

    assert_eq!(output.status.code(), Some(3));
    assert_eq!(String::from_utf8_lossy(&output.stdout), "visible-stdout");
    assert_eq!(String::from_utf8_lossy(&output.stderr), "visible-stderr");
}

// The tools report resolved paths: Darwin's temp dir is a symlink into
// /private, and Windows' may use 8.3 short names.
fn canonical_temp_dir() -> std::path::PathBuf {
    dunce::canonicalize(std::env::temp_dir()).unwrap()
}
