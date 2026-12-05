use super::*;
use crate::{language_items::LanguageItemRole, parser::parse_string, Config};
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

mod diagnostics;
mod matching;
mod proc_macros;
mod repetition;

fn proc_macro_artifact_with_response(
    macro_name: &str,
    response: proc_macro::ProcMacroResponse,
) -> (proc_macro::ProcMacroArtifact, PathBuf) {
    // Parallel tests can see the same timestamp and overwrite each other's
    // response files or try to install the host at the same path.
    static NEXT_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let response = proc_macro::encode_response(&response).unwrap();
    let id = NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let temp_dir = canonical_temp_dir().join(format!(
        "rock-proc-macro-test-{}-{nonce}-{id}",
        std::process::id(),
    ));
    fs::create_dir(&temp_dir).unwrap();
    let host = temp_dir.join(fake_host_name());
    fs::write(host.with_extension("response"), response).unwrap();
    write_fake_host(&host);

    let artifact = proc_macro::ProcMacroArtifact {
        artifact_format_version: crate::artifact::PRODUCT_ARTIFACT_FORMAT_VERSION,
        crate_identity: "test_macros".to_string(),
        protocol_version: proc_macro::PROC_MACRO_PROTOCOL_VERSION,
        host_triple: "x86_64-unknown-linux-gnu".to_string(),
        executable: host,
        capabilities: vec![proc_macro::ProcMacroCapability::Stdio],
        exports: vec![proc_macro::ProcMacroExport {
            name: macro_name.to_string(),
            identity: format!("test_macros::{macro_name}"),
            kind: proc_macro::ProcMacroKind::FunctionLike,
            input_shape: proc_macro::ProcMacroInputShape::TokenStream,
        }],
    };

    (artifact, temp_dir)
}

fn test_config() -> Config {
    Config {
        entry_file: PathBuf::from("/test.rk"),
        output_dir: PathBuf::new(),
        debug_print: Vec::new(),
        extern_artifacts: Vec::new(),
        source_providers: Vec::new(),
        current_crate_name: None,
        opt_level: 0,
        overflow_checks: None,
        emit_llvm: false,
        no_link: false,
        emit_object: None,
        no_prelude: false,
        target: None,
        crate_kind: Default::default(),
        lint_levels: Default::default(),
        proc_macro_timeout: None,
    }
}

fn assert_program_semantically_eq(actual: &Program, expected: &Program) {
    assert_eq!(
        crate::fmt::format(crate::fmt::FormatInput::program(actual)),
        crate::fmt::format(crate::fmt::FormatInput::program(expected)),
    );
}

fn assert_expands_to(input: &str, expected: &str) {
    let config = test_config();
    let context = MacroExpansionContext::new(&config);

    let expanded =
        expand_macros_with_context(parse_string(input, &config).unwrap(), &context).unwrap();
    let expected = parse_string(expected, &config).unwrap();

    assert_program_semantically_eq(&expanded, &expected);
}

// The tools report resolved paths: Darwin's temp dir is a symlink into
// /private, and Windows' may use 8.3 short names.
fn canonical_temp_dir() -> std::path::PathBuf {
    dunce::canonicalize(std::env::temp_dir()).unwrap()
}

// Persistent test host: speaks length-prefixed framed requests until EOF and
// replies with the bytes of `<exe>.response`, logging its PID per request to
// `<exe>.pids` and obeying optional `<exe>.behavior` (`crash` or `sleep`).
const PERSISTENT_HOST_SRC: &str = r#"
use std::fs::{self, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::path::PathBuf;

fn main() {
    let exe = PathBuf::from(std::env::args().next().expect("argv[0]"));
    let pid = std::process::id();
    let pid_log = exe.with_extension("pids");
    let response_path = exe.with_extension("response");
    let behavior_path = exe.with_extension("behavior");
    let mut stdin = std::io::stdin().lock();
    let mut stdout = std::io::stdout().lock();
    if matches!(fs::read_to_string(&behavior_path).as_deref(), Ok("stall_before_read")) {
        std::thread::sleep(std::time::Duration::from_secs(3));
    }

    loop {
        let mut len_buf = [0u8; 4];
        match stdin.read_exact(&mut len_buf) {
            Ok(()) => {}
            Err(err) if err.kind() == ErrorKind::UnexpectedEof => break,
            Err(err) => panic!("stdin header error: {err}"),
        }
        let len = u32::from_le_bytes(len_buf) as usize;
        let mut payload = vec![0u8; len];
        stdin.read_exact(&mut payload).expect("stdin payload");

        if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&pid_log) {
            let _ = writeln!(f, "{pid}");
        }
        if let Ok(behavior) = fs::read_to_string(&behavior_path) {
            match behavior.trim() {
                "crash" => std::process::exit(1),
                "sleep" => std::thread::sleep(std::time::Duration::from_millis(250)),
                _ => {}
            }
        }
        let response = fs::read(&response_path).expect("response file");
        let resp_len = (response.len() as u32).to_le_bytes();
        stdout.write_all(&resp_len).expect("write len");
        stdout.write_all(&response).expect("write body");
        stdout.flush().expect("flush");
    }
}
"#;

/// Cache the fake host alongside the test executable so repeated runs can
/// reuse it, and cleaning the build directory also removes the host.
fn shared_fake_host_binary() -> &'static PathBuf {
    static BIN: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    BIN.get_or_init(|| {
        use std::hash::{Hash, Hasher};
        let mut hasher = std::collections::hash_map::DefaultHasher::new();
        PERSISTENT_HOST_SRC.hash(&mut hasher);
        let test_executable = std::env::current_exe().unwrap();
        let dir = test_executable
            .parent()
            .unwrap()
            .join(format!("rock-proc-macro-host-bin-{:016x}", hasher.finish()));
        let exe_suffix = if cfg!(windows) { ".exe" } else { "" };
        let bin = dir.join(format!("proc_macro_host_bin{exe_suffix}"));
        if bin.is_file() {
            return bin;
        }
        fs::create_dir_all(&dir).unwrap();
        // Build under a per-process name, then rename into place, so
        // concurrent test processes never see a half-written binary.
        let pid = std::process::id();
        let src = dir.join(format!("host-{pid}.rs"));
        let staged = dir.join(format!("proc_macro_host_bin-{pid}{exe_suffix}"));
        fs::write(&src, PERSISTENT_HOST_SRC).unwrap();
        let status = std::process::Command::new("rustc")
            .arg("--edition")
            .arg("2021")
            .arg(&src)
            .arg("-o")
            .arg(&staged)
            .status()
            .expect("rustc must compile proc-macro test host");
        assert!(
            status.success(),
            "rustc failed building proc-macro test host"
        );
        let _ = fs::remove_file(&src);
        if let Err(error) = fs::rename(&staged, &bin) {
            assert!(bin.is_file(), "failed to publish test host: {error}");
            fs::remove_file(&staged).unwrap();
        }
        bin
    })
}

fn fake_host_name() -> &'static str {
    if cfg!(windows) {
        "proc_macro_host.exe"
    } else {
        "proc_macro_host"
    }
}

fn write_fake_host(host: &std::path::Path) {
    let bin = shared_fake_host_binary();
    // Hardlink creates no open writable fd in this process, avoiding ETXTBSY on fork.
    if fs::hard_link(bin, host).is_err() {
        let status = std::process::Command::new("sh")
            .arg("-c")
            .arg("cp \"$1\" \"$2\" && chmod 755 \"$2\"")
            .arg("sh")
            .arg(bin)
            .arg(host)
            .status()
            .unwrap();
        assert!(status.success());
    }
}
