use crate::support::*;
use bincode::Options;
use serde::Serialize;
use std::fs;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::Ordering;
use std::time::SystemTime;
use std::time::UNIX_EPOCH;

#[test]
fn test_declarative_macro_expands_user_program() {
    let (_stdout, success) = compile_and_run_with_status(
        r#"macro make_main
    =>
        main = -> 0
%make_main"#,
    );

    assert!(success);
}

#[test]
fn test_declarative_macro_can_produce_call_argument_holes() {
    let output = compile_and_run(
        r#"macro make_main
    =>
        combine = a, b, c -> a * 100 + b * 10 + c
        main = ->
            section = combine 1, _, 3
            section 2 .println!
            0
%make_main"#,
    );

    assert_eq!(output.trim(), "123");
}

#[test]
fn test_declarative_macros_expand_in_expression_position() {
    let output = compile_and_run(
        r#"macro format
    $first:expr $( , $rest:expr )* =>
        ($first).show! $( .concat (($rest).show!) )*

macro println
    $first:expr $( , $rest:expr )* =>
        (%format $first $( , $rest )*).println!

add = a, b -> a + b

main = !->
    name = String::from "rock"
    greeting = %format "Hello ", name, ", you are ", 42
    greeting.println!
    name.println!
    %println "sum: ", (add 1, 2), " bool: ", true
    %println "alone"
    joined = (%format "a", 1).concat (%format "b", 2)
    joined.println!
    for x in [1, 2]
        %println "x = ", x
"#,
    );

    assert_eq!(
        output,
        "Hello rock, you are 42\nrock\nsum: 3 bool: true\nalone\na1b2\nx = 1\nx = 2\n"
    );
}

#[test]
fn test_std_format_and_println_macros_come_from_the_prelude() {
    let output = compile_and_run(
        r#"add = a, b -> a + b

main = !->
    name = String::from "rock"
    greeting = %format "Hello ", name, ", you are ", 42
    greeting.println!
    name.println!
    %println "sum: ", (add 1, 2), " bool: ", true, " char: ", 'c'
    %println "alone"
"#,
    );

    assert_eq!(
        output,
        "Hello rock, you are 42\nrock\nsum: 3 bool: true char: c\nalone\n"
    );
}

#[test]
fn test_local_macro_shadows_std_prelude_macro() {
    let output = compile_and_run(
        r#"macro format
    $x:expr =>
        ("local ").show! .concat (($x).show!)

main = !->
    (%format 1).println!
"#,
    );

    assert_eq!(output, "local 1\n");
}

#[test]
fn test_exported_macros_are_imported_across_crates() {
    let id = TEST_COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = test_temp_dir(id);
    fs::create_dir_all(dir.join("mylib")).unwrap();
    let _cleanup = TestDirCleanup(dir.clone());

    let library_entry = dir.join("mylib").join("lib.rk");
    fs::write(&library_entry, "< mod text\n").unwrap();
    fs::write(
        dir.join("mylib").join("text.rk"),
        r#"< macro join
    $first:expr $( , $rest:expr )* =>
        ($first).show! $( .concat (($rest).show!) )*

macro secret
    =>
        1
"#,
    )
    .unwrap();
    let mut library_config = test_config(library_entry, dir.join("mylib_build"));
    library_config.current_crate_name = Some("mylib".to_string());
    library_config.no_link = true;
    let products = rock_codegen_llvm::compile_with_products(&library_config)
        .expect("library with an exported macro should compile")
        .products
        .expect("library products");
    let exported = products
        .interface
        .macros
        .iter()
        .map(|export| export.path.as_str())
        .collect::<Vec<_>>();
    assert_eq!(exported, vec!["text::join"]);
    let artifact = dir.join("mylib.rkca");
    products.write_artifact_to_path(&artifact).unwrap();

    let consumer = |name: &str, source: &str| {
        let entry = dir.join(format!("{name}.rk"));
        fs::write(&entry, source).unwrap();
        let mut config = test_config(entry, dir.clone());
        config
            .extern_artifacts
            .push(("mylib".to_string(), artifact.clone()));
        rock_codegen_llvm::compile(&config).map(|_| {
            let output = Command::new(dir.join(name)).output().unwrap();
            String::from_utf8_lossy(&output.stdout).to_string()
        })
    };
    let main_body = "main = !->\n    (%join \"a\", 1, true).println!\n";

    let imported = consumer("imported", &format!("> mylib::text::join\n{main_body}"))
        .expect("an imported macro should expand");
    assert_eq!(imported, "a1true\n");

    let missing = consumer("missing", main_body)
        .expect_err("a dependency macro is not visible without an import");
    assert!(missing.contains("Unknown macro '%join'"), "{missing:?}");

    let private = consumer(
        "private",
        "> mylib::text::secret\nmain = !->\n    x = %secret\n",
    )
    .expect_err("a macro declared without `<` is not exported");
    assert!(private.contains("Unknown macro '%secret'"), "{private:?}");
}

const INTEGR_PERSISTENT_HOST_SRC: &str = r#"
use std::fs;
use std::io::{ErrorKind, Read, Write};
use std::path::PathBuf;

fn main() {
    let exe = PathBuf::from(std::env::args().next().expect("argv[0]"));
    let response_path = exe.with_extension("response");
    let mut stdin = std::io::stdin().lock();
    let mut stdout = std::io::stdout().lock();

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
        let response = fs::read(&response_path).expect("response file");
        stdout
            .write_all(&(response.len() as u32).to_le_bytes())
            .expect("write len");
        stdout.write_all(&response).expect("write body");
        stdout.flush().expect("flush");
    }
}
"#;

fn shared_integration_host_binary() -> &'static PathBuf {
    static BIN: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    BIN.get_or_init(|| {
        let dir = canonical_temp_dir().join(format!(
            "rock-integration-proc-macro-host-bin-{}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).unwrap();
        let src = dir.join("host.rs");
        let exe_suffix = if cfg!(windows) { ".exe" } else { "" };
        let bin = dir.join(format!("proc_macro_host_bin{exe_suffix}"));
        fs::write(&src, INTEGR_PERSISTENT_HOST_SRC).unwrap();
        let status = std::process::Command::new("rustc")
            .arg("--edition")
            .arg("2021")
            .arg(&src)
            .arg("-o")
            .arg(&bin)
            .status()
            .expect("rustc must compile integration proc-macro host");
        assert!(status.success());
        bin
    })
}

fn proc_macro_host_with_response(
    response: rock_lib::macro_expansion::proc_macro::ProcMacroResponse,
) -> (
    rock_lib::macro_expansion::proc_macro::ProcMacroArtifact,
    PathBuf,
) {
    let response = rock_lib::macro_expansion::proc_macro::encode_response(&response).unwrap();
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let temp_dir = canonical_temp_dir().join(format!(
        "rock-integration-proc-macro-{}-{nonce}",
        std::process::id()
    ));
    fs::create_dir_all(&temp_dir).unwrap();
    let host_name = if cfg!(windows) {
        "proc_macro_host.exe"
    } else {
        "proc_macro_host"
    };
    let host = temp_dir.join(host_name);
    let bin = shared_integration_host_binary();
    if fs::hard_link(bin, &host).is_err() {
        let status = std::process::Command::new("sh")
            .arg("-c")
            .arg("cp \"$1\" \"$2\" && chmod 755 \"$2\"")
            .arg("sh")
            .arg(bin)
            .arg(&host)
            .status()
            .unwrap();
        assert!(status.success());
    }
    fs::write(host.with_extension("response"), response).unwrap();

    let artifact = rock_lib::macro_expansion::proc_macro::ProcMacroArtifact {
        artifact_format_version: rock_lib::artifact::PRODUCT_ARTIFACT_FORMAT_VERSION,
        crate_identity: "integration_macros".to_string(),
        protocol_version: rock_lib::macro_expansion::proc_macro::PROC_MACRO_PROTOCOL_VERSION,
        host_triple: "x86_64-unknown-linux-gnu".to_string(),
        executable: host,
        capabilities: vec![rock_lib::macro_expansion::proc_macro::ProcMacroCapability::Stdio],
        exports: vec![rock_lib::macro_expansion::proc_macro::ProcMacroExport {
            name: "make_main".to_string(),
            identity: "integration_macros::make_main".to_string(),
            kind: rock_lib::macro_expansion::proc_macro::ProcMacroKind::FunctionLike,
            input_shape: rock_lib::macro_expansion::proc_macro::ProcMacroInputShape::TokenStream,
        }],
    };

    (artifact, temp_dir)
}

#[derive(Serialize)]
struct ProcMacroToken {
    token_type: ProcMacroTokenType,
    span: ProcMacroSpan,
}

#[derive(Serialize)]
struct ProcMacroSpan {
    file_path: PathBuf,
    start: usize,
    end: usize,
}

#[derive(Serialize)]
#[allow(dead_code)]
enum ProcMacroTokenType {
    Ident(String),
    Type(String),
    Number(String),
    Float(String),
    Operator(String),
    Comment(String),
    StuckOperator(String),
    NativeOperator(String),
    Keyword(String),
    MacroVar(String),
    MacroInvoc(String),
    MacroRepeatOpen,
    MacroRepeatClose,
    Equal,
    OpenParen,
    CloseParen,
    OpenBracket,
    CloseBracket,
    OpenBrace,
    CloseBrace,
    Char(String),
    String(String),
    Arrow,
    CurriedArrow,
    TypeLambda,
    FatArrow,
    Coma,
    Colon,
    DoubleColon,
    Dot,
    DoubleDot,
    SpacedDot,
    Caret,
    Tilde,
    Arobase,
    Interogation,
    Ampersand,
    Indent(u8),
    Underscore,
    Eol,
    Eof,
}

fn proc_macro_token(token_type: ProcMacroTokenType) -> ProcMacroToken {
    ProcMacroToken {
        token_type,
        span: ProcMacroSpan {
            file_path: PathBuf::from("<proc-macro-output>"),
            start: 0,
            end: 0,
        },
    }
}

fn encode_generated_main_tokens() -> Vec<u8> {
    let generated_tokens = vec![
        proc_macro_token(ProcMacroTokenType::Indent(0)),
        proc_macro_token(ProcMacroTokenType::Ident("main".to_string())),
        proc_macro_token(ProcMacroTokenType::Equal),
        proc_macro_token(ProcMacroTokenType::Arrow),
        proc_macro_token(ProcMacroTokenType::Number("0".to_string())),
        proc_macro_token(ProcMacroTokenType::Eol),
        proc_macro_token(ProcMacroTokenType::Indent(0)),
        proc_macro_token(ProcMacroTokenType::Eol),
        proc_macro_token(ProcMacroTokenType::Eof),
    ];

    bincode::DefaultOptions::new()
        .with_limit(rock_lib::macro_expansion::proc_macro::MAX_PROC_MACRO_MESSAGE_BYTES)
        .serialize(&generated_tokens)
        .unwrap()
}

#[test]
fn test_function_like_proc_macro_expands_through_public_macro_api() {
    let config = rock_lib::Config {
        entry_file: PathBuf::new(),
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
    };
    let response = rock_lib::macro_expansion::proc_macro::ProcMacroResponse::Expand {
        output: encode_generated_main_tokens(),
    };
    let (artifact, temp_dir) = proc_macro_host_with_response(response);
    let expanded = (|| {
        let input_program = rock_lib::parser::parse_string("%make_main", &config).unwrap();
        let context = rock_lib::macro_expansion::MacroExpansionContext::new(&config)
            .with_proc_macro_artifact(artifact);

        rock_lib::macro_expansion::expand_macros_with_context(input_program, &context)
    })();

    let _ = fs::remove_dir_all(temp_dir);
    let expanded = expanded.unwrap();

    assert!(expanded.module.top_level_from_ident("main").is_some());
}

#[test]
fn test_same_crate_macro_import_ignores_module_load_order() {
    let id = TEST_COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = test_temp_dir(id);
    fs::create_dir_all(&dir).unwrap();

    // `user` loads before `defs`, and the macro is imported from inside it.
    fs::write(
        dir.join("user.rk"),
        "> defs::twice\n\n< doubled = x -> %twice x\n",
    )
    .unwrap();
    fs::write(
        dir.join("defs.rk"),
        "< macro twice\n    $x:expr =>\n        ($x) + ($x)\n",
    )
    .unwrap();
    fs::write(
        dir.join("test.rk"),
        "mod user\nmod defs\n> user::doubled\n\nmain = ->\n    (doubled 21).println!\n    0\n",
    )
    .unwrap();

    let mut config = test_config(dir.join("test.rk"), dir.clone());
    config.no_prelude = true;
    rock_codegen_llvm::compile(&config).expect("same-crate macro import must resolve");
    let output = Command::new(dir.join("test")).output().unwrap();
    let _ = fs::remove_dir_all(&dir);

    assert!(output.status.success());
    assert_eq!(String::from_utf8_lossy(&output.stdout), "42\n");
}

#[test]
fn test_std_io_error_show_formats_each_variant() {
    let output = compile_and_run(
        r#"> std::io::IoError

main = !->
    (IoError::Os 2).show!.println!
    IoError::InvalidPath .show!.println!
    IoError::WriteZero .show!.println!
"#,
    );

    assert_eq!(output.lines().next(), Some("IoError(Os(2))"), "{output}");
    assert_eq!(
        output.lines().nth(1),
        Some("IoError(InvalidPath)"),
        "{output}"
    );
    assert!(output.contains("IoError(WriteZero)"), "{output}");
    assert_eq!(output.lines().count(), 3, "{output}");
}

/// Publishes a `mylib` artifact whose `text::join` macro expands to `"dep"`.
fn publish_mylib_with_join_macro(dir: &std::path::Path) -> PathBuf {
    fs::create_dir_all(dir.join("mylib")).unwrap();
    let library_entry = dir.join("mylib").join("lib.rk");
    fs::write(&library_entry, "< mod text\n< f = -> 1\n").unwrap();
    fs::write(
        dir.join("mylib").join("text.rk"),
        "< macro join\n    =>\n        \"dep\"\n",
    )
    .unwrap();
    let mut library_config = test_config(library_entry, dir.join("mylib_build"));
    library_config.current_crate_name = Some("mylib".to_string());
    library_config.no_link = true;
    let products = rock_codegen_llvm::compile_with_products(&library_config)
        .expect("library should compile")
        .products
        .expect("library products");
    let artifact = dir.join("mylib.rkca");
    products.write_artifact_to_path(&artifact).unwrap();
    artifact
}

#[test]
fn test_module_named_like_a_dependency_is_rejected() {
    let id = TEST_COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = test_temp_dir(id);
    fs::create_dir_all(&dir).unwrap();
    let _cleanup = TestDirCleanup(dir.clone());
    let artifact = publish_mylib_with_join_macro(&dir);

    let file_module = dir.join("file_module.rk");
    fs::write(dir.join("mylib.rk"), "< g = -> 2\n").unwrap();
    fs::write(&file_module, "mod mylib\nmain = -> 0\n").unwrap();

    for entry in [file_module] {
        let mut config = test_config(entry, dir.clone());
        config
            .extern_artifacts
            .push(("mylib".to_string(), artifact.clone()));
        let error = rock_codegen_llvm::compile(&config)
            .expect_err("a module named like a dependency must be rejected");
        assert!(
            error.contains("module `mylib` conflicts with dependency `mylib`"),
            "{error:?}"
        );
    }
}

#[test]
fn test_own_and_dependency_macros_with_the_same_path_are_distinct() {
    let id = TEST_COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = test_temp_dir(id);
    fs::create_dir_all(&dir).unwrap();
    let _cleanup = TestDirCleanup(dir.clone());
    let artifact = publish_mylib_with_join_macro(&dir);
    fs::write(
        dir.join("text.rk"),
        "< macro join\n    =>\n        \"own\"\n",
    )
    .unwrap();

    let run = |name: &str, import: &str| {
        let entry = dir.join(format!("{name}.rk"));
        fs::write(
            &entry,
            format!("mod text\n> {import}\nmain = !->\n    (%join).println!\n"),
        )
        .unwrap();
        let mut config = test_config(entry, dir.clone());
        config.current_crate_name = Some("app".to_string());
        config
            .extern_artifacts
            .push(("mylib".to_string(), artifact.clone()));
        rock_codegen_llvm::compile(&config).expect("macro import should resolve");
        let output = Command::new(dir.join(name)).output().unwrap();
        String::from_utf8_lossy(&output.stdout).to_string()
    };

    assert_eq!(run("from_dependency", "mylib::text::join"), "dep\n");
    assert_eq!(run("from_self", "app::text::join"), "own\n");
}

#[test]
fn test_named_crate_does_not_resolve_own_macros_without_crate_prefix() {
    let id = TEST_COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = test_temp_dir(id);
    fs::create_dir_all(&dir).unwrap();
    let _cleanup = TestDirCleanup(dir.clone());
    fs::write(
        dir.join("text.rk"),
        "< macro join\n    =>\n        \"own\"\n",
    )
    .unwrap();
    let entry = dir.join("bare.rk");
    fs::write(
        &entry,
        "mod text\n> text::join\nmain = !->\n    (%join).println!\n",
    )
    .unwrap();
    let mut config = test_config(entry, dir.clone());
    config.current_crate_name = Some("app".to_string());
    let error = rock_codegen_llvm::compile(&config)
        .expect_err("own macros of a named crate are imported through the crate name");
    assert!(error.contains("Unknown macro '%join'"), "{error:?}");
}

// The tools report resolved paths: Darwin's temp dir is a symlink into
// /private, and Windows' may use 8.3 short names.
fn canonical_temp_dir() -> std::path::PathBuf {
    dunce::canonicalize(std::env::temp_dir()).unwrap()
}
