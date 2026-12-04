use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::artifact::{
    CompilerProducts, ProductBodies, ProductCrateId, ProductCrateIdentity, ProductIdentityTable,
    ProductLinkData, ProductSourceFingerprint,
};
use crate::backend_api::prepare_mir_program;
use crate::{check, Config, SourceProvider};

#[test]
fn compile_with_products_extracts_ids_from_normal_pipeline() {
    let base = canonical_temp_dir().join(format!(
        "rock_compile_products_{}_{}",
        std::process::id(),
        "normal_pipeline"
    ));
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    let entry_file = base.join("main.rk");
    fs::write(&entry_file, "main = ->\n    0\n").unwrap();

    let output = prepare_mir_program(
        &Config {
            entry_file,
            output_dir: base.join("build"),
            no_prelude: true,
            no_link: true,
            current_crate_name: Some("demo".to_string()),
            ..Config::default()
        },
        true,
    )
    .ok()
    .unwrap();

    let products = output.products.expect("products should be emitted");
    let main_id = products
        .identity_table
        .export_names
        .get("main")
        .copied()
        .expect("main should have a product ID");

    assert!(products.interface.functions.contains_key(&main_id));
    assert_eq!(
        products.identity_table.display_names.get(&main_id),
        Some(&"main".to_string())
    );

    let _ = fs::remove_dir_all(&base);
}

fn check_virtual_lib(source: &str) -> Result<crate::CompileOutput, crate::diagnostic::Diagnostics> {
    let entry_file = PathBuf::from("/virtual/poly_borrowck_lib.rk");
    check(&Config {
        entry_file: entry_file.clone(),
        output_dir: canonical_temp_dir().join("rock_poly_borrowck_unused_out"),
        no_prelude: true,
        no_link: true,
        current_crate_name: Some("poly_lib".to_string()),
        crate_kind: crate::CrateKind::Lib,
        source_providers: vec![SourceProvider::Virtual {
            path: entry_file,
            text: source.to_string(),
        }],
        ..Config::default()
    })
}

#[test]
fn polymorphic_borrowck_rejects_uninstantiated_generic_lib_use_after_move() {
    let result = check_virtual_lib("dup: T -> (T, T)\n< dup = x -> (x, x)\n");
    let errors = result
        .err()
        .expect("uninstantiated generic library function use-after-move must fail check");
    let rendered = errors.to_string();
    assert!(
        rendered.contains("moved") || rendered.contains("move"),
        "expected move diagnostic, got:\n{rendered}"
    );
}

#[test]
fn polymorphic_borrowck_rejects_uninstantiated_generic_lib_dangling_reference() {
    let result = check_virtual_lib(
        "make_dangling: T -> &T\n< make_dangling = x ->\n    local = x\n    &local\n",
    );
    let errors = result.err().expect(
        "uninstantiated generic library function returning local reference must fail check",
    );
    let rendered = errors.to_string();
    assert!(
        rendered.contains("live long enough")
            || rendered.contains("dangling")
            || rendered.contains("escape"),
        "expected escape diagnostic, got:\n{rendered}"
    );
}

#[test]
fn polymorphic_borrowck_accepts_uninstantiated_generic_lib_with_copy_bound() {
    let result = check_virtual_lib(
        "lang copy\n< trait Copy\n\ndup: T -> (T, T) where T: Copy\n< dup = x -> (x, x)\n",
    );
    assert!(result.is_ok(), "{:?}", result.err());
}

#[test]
fn polymorphic_borrowck_inherits_copy_from_supertraits_and_trait_headers() {
    let result = check_virtual_lib(
        "lang copy\n< trait Copy\n\n< trait Plain where Self: Copy\n\
         \n< trait Pair T where T: Copy\n    @pair: T -> (T, T)\n    @pair = x -> (x, x)\n\
         \ndup: T -> (T, T) where T: Plain\n< dup = x -> (x, x)\n",
    );
    assert!(result.is_ok(), "{:?}", result.err());
}

#[test]
fn polymorphic_borrowck_rejects_partial_move_from_generic_drop_type() {
    let result = check_virtual_lib(
        "lang drop\n< trait Drop\n    lang method\n    ~@drop: ()\n\
         \n< struct Owner T\n    < value: T\n\
         \nimpl Drop for Owner T\n    ~@drop = -> return\n\
         \ntake_value: Owner T -> T\n< take_value = owner -> owner.value\n",
    );
    assert!(result.err().unwrap().to_string().contains("implements Drop"));
}

#[test]
fn polymorphic_borrowck_checks_uninstantiated_generic_impl_methods() {
    let bad = check_virtual_lib(
        "< struct Holder T\n    < value: T\n\nimpl Holder T\n    @pair_other: U -> (U, U)\n    @pair_other = x -> (x, x)\n",
    );
    let errors = bad
        .err()
        .expect("uninstantiated generic impl method use-after-move must fail check");
    let rendered = errors.to_string();
    assert!(
        rendered.contains("moved") || rendered.contains("move"),
        "expected move diagnostic, got:\n{rendered}"
    );

    let good = check_virtual_lib(
        "lang copy\n< trait Copy\n\n< struct Holder T\n    < value: T\n\nimpl Holder T\n    @pair_other: U -> (U, U) where U: Copy\n    @pair_other = x -> (x, x)\n",
    );
    assert!(good.is_ok(), "{:?}", good.err());
}

#[test]
fn polymorphic_borrowck_accepts_generic_fnmut_loop() {
    let result = check_virtual_lib(
        r#"lang fn_once
< trait FnOnce Args, Ret
    lang output
    type Output
    lang method
    ~@call_once: Args -> Ret

lang fn_mut
< trait FnMut Args, Ret where Self: FnOnce Args, Ret
    lang output
    type Output
    lang method
    ^@call_mut: Args -> Ret

apply_loop: S -> B -> B where S: FnMut (I64, B), B
< apply_loop = mut step, initial ->
    mut i = 0
    mut acc = initial
    while ~I64Lt i, 3
        acc = step (i, acc)
        i = ~I64Add i, 1
    acc
"#,
    );
    assert!(result.is_ok(), "{:?}", result.err());
}

#[test]
fn compile_with_products_records_canonical_extern_artifact_paths() {
    let workspace_root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf();
    let base = workspace_root.join("target").join("tmp").join(format!(
        "rock_compile_products_{}_{}",
        std::process::id(),
        "canonical_extern_artifact"
    ));
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    let entry_file = base.join("main.rk");
    let dep_artifact = base.join("dep.rkca");
    let dep_object = base.join("dep.o");
    fs::write(&entry_file, "main = ->\n    0\n").unwrap();
    fs::write(&dep_object, []).unwrap();

    CompilerProducts {
        crate_identity: ProductCrateIdentity {
            target_triple: Some(crate::target::Target::host().unwrap().triple),
            ..ProductCrateIdentity::local("dep".to_string())
        },
        identity_table: ProductIdentityTable {
            local_crate: Some(ProductCrateId(0)),
            ..ProductIdentityTable::default()
        },
        interface: crate::artifact::ProductInterface::default(),
        bodies: ProductBodies::default(),
        link: ProductLinkData {
            object_path: Some(dep_object.clone()),
            ..ProductLinkData::default()
        },
        dependencies: Vec::new(),
        source_fingerprint: ProductSourceFingerprint::default(),
        infix_precedence: BTreeMap::new(),
        proc_macros: Vec::new(),
    }
    .write_artifact_to_path(&dep_artifact)
    .unwrap();

    let relative_dep_artifact = relative_workspace_path_from_cwd(&dep_artifact, &workspace_root);
    assert!(!relative_dep_artifact.is_absolute());
    let output = prepare_mir_program(
        &Config {
            entry_file,
            output_dir: base.join("build"),
            extern_artifacts: vec![("dep".to_string(), relative_dep_artifact)],
            no_prelude: true,
            no_link: true,
            current_crate_name: Some("demo".to_string()),
            ..Config::default()
        },
        true,
    )
    .ok()
    .unwrap();

    let products = output.products.expect("products should be emitted");
    let dependency_path = &products.dependencies[0].artifact_path;
    assert!(dependency_path.is_absolute());
    assert_eq!(
        dependency_path,
        &dunce::canonicalize(&dep_artifact).unwrap()
    );

    let _ = fs::remove_dir_all(&base);
}

#[test]
fn compile_with_artifact_source_providers_loads_module_declarations_through_source_database() {
    let base = canonical_temp_dir().join(format!(
        "rock_compile_products_{}_{}",
        std::process::id(),
        "artifact_source_providers"
    ));
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();

    let artifact_path = base.join("demo.rkca");
    let entry_file = PathBuf::from("/artifact/demo/main.rk");
    let util_file = PathBuf::from("/artifact/demo/util.rk");

    let output = prepare_mir_program(
        &Config {
            entry_file: entry_file.clone(),
            output_dir: base.join("build"),
            no_prelude: true,
            no_link: true,
            current_crate_name: Some("demo".to_string()),
            source_providers: vec![
                SourceProvider::Artifact {
                    path: entry_file,
                    artifact_path: artifact_path.clone(),
                    text: "mod util\n> util::answer\nmain = -> answer!\n".to_string(),
                },
                SourceProvider::Artifact {
                    path: util_file,
                    artifact_path,
                    text: "answer = -> 0\n< answer\n".to_string(),
                },
            ],
            ..Config::default()
        },
        true,
    )
    .ok()
    .unwrap();

    let products = output.products.expect("products should be emitted");
    assert_eq!(
        products.crate_identity.source_fingerprint.loaded_files,
        vec![PathBuf::from("main.rk"), PathBuf::from("util.rk")]
    );

    let _ = fs::remove_dir_all(&base);
}

#[test]
fn compile_with_virtual_source_providers_loads_siblings_without_filesystem_probe() {
    let base = canonical_temp_dir().join(format!(
        "rock_compile_products_{}_{}",
        std::process::id(),
        "virtual_source_providers"
    ));
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();

    let entry_file = base.join("main.rk");
    let util_file = base.join("util.rk");
    let output = prepare_mir_program(
        &Config {
            entry_file: entry_file.clone(),
            output_dir: base.join("build"),
            no_prelude: true,
            no_link: true,
            current_crate_name: Some("demo".to_string()),
            source_providers: vec![
                SourceProvider::Virtual {
                    path: entry_file.clone(),
                    text: "mod util\n> util::answer\nmain = -> answer!\n".to_string(),
                },
                SourceProvider::Virtual {
                    path: util_file,
                    text: "answer = -> 7\n< answer\n".to_string(),
                },
            ],
            ..Config::default()
        },
        true,
    )
    .ok()
    .expect("virtual provider-backed compile should not require filesystem sources");

    let products = output.products.expect("products should be emitted");
    assert_eq!(
        products.crate_identity.source_fingerprint.loaded_files,
        vec![PathBuf::from("main.rk"), PathBuf::from("util.rk")]
    );
    assert!(
        !entry_file.exists(),
        "virtual source compile must not create or read an entry file"
    );

    let _ = fs::remove_dir_all(&base);
}

#[test]
fn artifact_source_provider_parse_diagnostic_preserves_source_metadata() {
    let base = canonical_temp_dir().join(format!(
        "rock_compile_products_{}_{}",
        std::process::id(),
        "artifact_provider_diagnostic"
    ));
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();

    let artifact_path = base.join("demo.rkca");
    let entry_file = PathBuf::from("/artifact/demo/main.rk");
    let source_text = "main = -> $\n";
    let diagnostics = match prepare_mir_program(
        &Config {
            entry_file: entry_file.clone(),
            output_dir: base.join("build"),
            no_prelude: true,
            no_link: true,
            current_crate_name: Some("demo".to_string()),
            source_providers: vec![SourceProvider::Artifact {
                path: entry_file.clone(),
                artifact_path: artifact_path.clone(),
                text: source_text.to_string(),
            }],
            ..Config::default()
        },
        true,
    ) {
        Ok(_) => panic!("expected parse error"),
        Err(diagnostics) => diagnostics,
    };

    let diagnostic_source = diagnostics.0[0]
        .source
        .as_ref()
        .expect("provider parse diagnostic should retain source metadata");
    assert_eq!(diagnostic_source.display_path, entry_file);
    assert_eq!(diagnostic_source.text, source_text);
    assert_eq!(
        diagnostic_source.origin,
        crate::diagnostic::DiagnosticSourceOrigin::Artifact { artifact_path }
    );

    let _ = fs::remove_dir_all(&base);
}

#[test]
fn virtual_source_provider_parse_diagnostic_preserves_source_metadata() {
    let entry_file = PathBuf::from("/virtual/demo/main.rk");
    let source_text = "main = -> $\n";
    let diagnostics = match prepare_mir_program(
        &Config {
            entry_file: entry_file.clone(),
            no_prelude: true,
            no_link: true,
            current_crate_name: Some("demo".to_string()),
            source_providers: vec![SourceProvider::Virtual {
                path: entry_file.clone(),
                text: source_text.to_string(),
            }],
            ..Config::default()
        },
        true,
    ) {
        Ok(_) => panic!("expected parse error"),
        Err(diagnostics) => diagnostics,
    };

    let diagnostic_source = diagnostics.0[0]
        .source
        .as_ref()
        .expect("virtual provider parse diagnostic should retain source metadata");
    assert_eq!(diagnostic_source.display_path, entry_file);
    assert_eq!(diagnostic_source.text, source_text);
    assert_eq!(
        diagnostic_source.origin,
        crate::diagnostic::DiagnosticSourceOrigin::Virtual
    );
}

fn relative_workspace_path_from_cwd(path: &Path, workspace_root: &Path) -> PathBuf {
    let cwd = std::env::current_dir().unwrap();
    if let Ok(relative) = path.strip_prefix(&cwd) {
        return relative.to_path_buf();
    }

    let Ok(cwd_relative) = cwd.strip_prefix(workspace_root) else {
        return path.to_path_buf();
    };
    let Ok(path_relative) = path.strip_prefix(workspace_root) else {
        return path.to_path_buf();
    };

    let mut relative = PathBuf::new();
    for component in cwd_relative.components() {
        if matches!(component, Component::Normal(_)) {
            relative.push("..");
        }
    }
    relative.push(path_relative);
    relative
}

#[test]
fn compile_rejects_extern_artifact_named_after_current_crate_before_load() {
    let config = Config {
        entry_file: PathBuf::from("missing-current-source.rk"),
        current_crate_name: Some("app".to_string()),
        extern_artifacts: vec![("app".to_string(), PathBuf::from("missing-self.rkca"))],
        ..Config::default()
    };

    let error = check(&config).expect_err("current-name artifact alias must be rejected");

    assert_eq!(error.0.len(), 1);
    assert_eq!(
        error.0[0].message,
        "External artifact crate name 'app' conflicts with current crate name 'app'",
    );
}

#[test]
fn compile_rejects_extern_artifact_named_after_entry_stem_before_load() {
    let config = Config {
        entry_file: PathBuf::from("app.rk"),
        extern_artifacts: vec![("app".to_string(), PathBuf::from("missing-self.rkca"))],
        ..Config::default()
    };

    let error =
        check(&config).expect_err("entry-stem artifact alias must be rejected before artifact I/O");

    assert_eq!(error.0.len(), 1);
    assert_eq!(
        error.0[0].message,
        "External artifact crate name 'app' conflicts with current crate name 'app'",
    );
}

fn compile_virtual_sources(name: &str, sources: &[(&str, &str)]) -> Result<(), String> {
    let base = PathBuf::from(format!("/virtual/macro_child_modules/{name}"));
    prepare_mir_program(
        &Config {
            entry_file: base.join(sources[0].0),
            output_dir: canonical_temp_dir().join(format!(
                "rock_macro_child_modules_{}_{name}",
                std::process::id()
            )),
            no_prelude: true,
            no_link: true,
            current_crate_name: Some("demo".to_string()),
            source_providers: sources
                .iter()
                .map(|(path, text)| SourceProvider::Virtual {
                    path: base.join(path),
                    text: text.to_string(),
                })
                .collect(),
            ..Config::default()
        },
        true,
    )
    .map(|_| ())
    .map_err(|diagnostics| {
        diagnostics
            .0
            .iter()
            .map(|diagnostic| diagnostic.message.clone())
            .collect::<Vec<_>>()
            .join("\n")
    })
}

fn std_like_products(prelude: &str) -> CompilerProducts {
    let base = PathBuf::from("/virtual/macro_prelude/std");
    let sources = [
        ("lib.rk", "< mod fmt\n< mod text\nmod prelude\n"),
        (
            "fmt.rk",
            "< macro format\n    $x:expr =>\n        $x\n\nmacro hidden\n    =>\n        1\n",
        ),
        ("text.rk", "< macro shout\n    $x:expr =>\n        $x\n"),
        ("prelude.rk", prelude),
    ];
    prepare_mir_program(
        &Config {
            entry_file: base.join("lib.rk"),
            output_dir: canonical_temp_dir()
                .join(format!("rock_macro_prelude_{}", std::process::id())),
            no_prelude: true,
            no_link: true,
            current_crate_name: Some("std".to_string()),
            source_providers: sources
                .iter()
                .map(|(path, text)| SourceProvider::Virtual {
                    path: base.join(path),
                    text: text.to_string(),
                })
                .collect(),
            ..Config::default()
        },
        true,
    )
    .ok()
    .expect("std-like crate should compile")
    .products
    .expect("products should be emitted")
}

#[test]
fn std_prelude_records_reexported_macro_aliases() {
    let products = std_like_products("< std::fmt::format\n< std::text::*\n");

    let mut exported = products
        .interface
        .macros
        .iter()
        .map(|export| export.path.clone())
        .collect::<Vec<_>>();
    exported.sort();
    assert_eq!(exported, vec!["fmt::format", "text::shout"]);
    assert_eq!(
        products.interface.prelude_macros,
        BTreeMap::from([
            ("format".to_string(), "fmt::format".to_string()),
            ("shout".to_string(), "text::shout".to_string()),
        ])
    );
}

#[test]
fn std_prelude_ignores_macros_it_does_not_reexport() {
    let products = std_like_products("< std::fmt::format\n");

    assert_eq!(
        products.interface.prelude_macros,
        BTreeMap::from([("format".to_string(), "fmt::format".to_string())])
    );
}

#[test]
fn macros_expand_inside_child_file_modules() {
    compile_virtual_sources(
        "child",
        &[
            ("main.rk", "mod util\n> util::answer\nmain = -> answer!\n"),
            (
                "util.rk",
                "macro make_answer\n    $name:ident =>\n        $name = -> 42\n\n%make_answer answer\n< answer\n",
            ),
        ],
    )
    .expect("macro invocation in a child file should expand");
}

#[test]
fn macros_expand_inside_nested_child_file_modules() {
    compile_virtual_sources(
        "nested",
        &[
            ("main.rk", "mod util\n> util::deep::answer\nmain = -> answer!\n"),
            ("util.rk", "< mod deep\n"),
            (
                "deep.rk",
                "macro make_answer\n    $name:ident =>\n        $name = -> 42\n\n%make_answer answer\n< answer\n",
            ),
        ],
    )
    .expect("macro invocation in a nested child file should expand");
}

#[test]
fn macro_generated_mod_in_child_file_loads_its_module() {
    compile_virtual_sources(
        "generated_mod",
        &[
            (
                "main.rk",
                "mod util\n> util::deep::answer\nmain = -> answer!\n",
            ),
            (
                "util.rk",
                "macro include_deep\n    =>\n        < mod deep\n\n%include_deep\n",
            ),
            ("deep.rk", "< answer = -> 42\n"),
        ],
    )
    .expect("a macro-generated mod in a child file should be loaded");
}

#[test]
fn macro_errors_in_child_file_modules_are_reported() {
    let error = compile_virtual_sources(
        "child_error",
        &[
            ("main.rk", "mod util\nmain = -> 0\n"),
            (
                "util.rk",
                "macro make_answer\n    $name:ident =>\n        $name = -> 42\n\n%make_answer 1 2\n",
            ),
        ],
    )
    .expect_err("a non-matching macro call in a child file should fail");

    assert!(!error.is_empty());
}

#[test]
fn check_writes_no_output_but_reports_ownership_errors() {
    let base = canonical_temp_dir().join(format!("rock_check_{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    let entry_file = base.join("main.rk");
    let config = |entry_file: PathBuf| Config {
        entry_file,
        output_dir: base.join("build"),
        no_prelude: true,
        emit_llvm: true,
        ..Config::default()
    };

    fs::write(&entry_file, "main = ->\n    0\n").unwrap();
    crate::check(&config(entry_file.clone())).unwrap();
    assert!(
        !base.join("build").exists(),
        "check must not write build output"
    );

    fs::write(
        &entry_file,
        "struct Box\n    < value: I64\n\nmain = ->\n    a = Box\n        value: 1\n    b = a\n    c = a\n    0\n",
    )
    .unwrap();
    let diagnostics = crate::check(&config(entry_file)).unwrap_err();
    assert!(
        diagnostics
            .0
            .iter()
            .any(|d| d.message.contains("use of moved value")),
        "{:?}",
        diagnostics.0
    );
    let _ = fs::remove_dir_all(&base);
}

#[test]
fn check_validates_borrowck_without_emitting_output_files() {
    let base = canonical_temp_dir().join(format!("rock_check_no_llvm_{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();
    let output_dir = base.join("never_created");

    let ok_entry = base.join("ok.rk");
    fs::write(&ok_entry, "main = ->\n    42\n").unwrap();
    let ok_output = crate::check(&Config {
        entry_file: ok_entry,
        output_dir: output_dir.clone(),
        no_prelude: true,
        emit_llvm: true,
        ..Config::default()
    })
    .expect("check should succeed");
    assert!(ok_output.products.is_none());
    assert!(
        !output_dir.exists(),
        "check must not create output directories or emit files"
    );

    let bad_entry = base.join("bad_move.rk");
    fs::write(
        &bad_entry,
        "struct Boxed\n    < v: I64\n\nconsume: Boxed -> I64\nconsume = b -> b.v\n\nmain = ->\n    b = Boxed\n        v: 1\n    x = consume b\n    y = consume b\n    ~IntWrappingAdd x, y\n",
    )
    .unwrap();
    let err = crate::check(&Config {
        entry_file: bad_entry,
        output_dir,
        no_prelude: true,
        ..Config::default()
    })
    .expect_err("check must still run borrow checking");
    assert!(
        err.0
            .iter()
            .any(|d| d.message.to_lowercase().contains("move")),
        "expected move diagnostic from borrowck, got: {:?}",
        err.0
    );

    let _ = fs::remove_dir_all(&base);
}

#[test]
fn analyze_with_extern_cache_reuses_unchanged_artifacts_and_invalidates_on_update() {
    let base =
        canonical_temp_dir().join(format!("rock_analyze_extern_cache_{}", std::process::id()));
    let _ = fs::remove_dir_all(&base);
    fs::create_dir_all(&base).unwrap();

    let dep_entry = base.join("dep.rk");
    let dep_artifact = base.join("dep.rkca");
    let dep_object = base.join("dep.o");
    fs::write(&dep_object, []).unwrap();

    let compile_dep = |source: &str| {
        fs::write(&dep_entry, source).unwrap();
        let mut products = prepare_mir_program(
            &Config {
                entry_file: dep_entry.clone(),
                output_dir: base.join("build"),
                no_prelude: true,
                no_link: true,
                current_crate_name: Some("dep".to_string()),
                crate_kind: crate::CrateKind::Lib,
                ..Config::default()
            },
            true,
        )
        .ok()
        .unwrap()
        .products
        .unwrap();
        products.link.object_path = Some(dep_object.clone());
        products.write_artifact_to_path(&dep_artifact).unwrap();
    };

    compile_dep("< struct Token\n    < x: I64\n");
    let app_entry = base.join("app.rk");
    let cache = crate::ExternArtifactCache::new();
    let app_config = |source: &str| Config {
        entry_file: app_entry.clone(),
        extern_artifacts: vec![("dep".to_string(), dep_artifact.clone())],
        no_prelude: true,
        source_providers: vec![SourceProvider::Virtual {
            path: app_entry.clone(),
            text: source.to_string(),
        }],
        ..Config::default()
    };

    let first = crate::analyze_with_extern_cache(
        &app_config("> dep::Token\nmake = -> Token\n    x: 42\nmain = -> (make!).x\n"),
        &cache,
    );
    assert!(first.is_ok(), "{:?}", first.err());
    assert_eq!(cache.misses(), 1);
    assert_eq!(cache.hits(), 0);

    let second = crate::analyze_with_extern_cache(
        &app_config("> dep::Token\nmain = -> Token\n    x: true\n"),
        &cache,
    );
    assert!(second.is_err());
    assert_eq!(cache.misses(), 1);
    assert_eq!(cache.hits(), 1);

    // Updating the dependency artifact changes its length/timestamp and invalidates the cache.
    std::thread::sleep(std::time::Duration::from_millis(20));
    compile_dep("< struct TokenV2\n    < x: I64\n    < y: I64\n");
    let after_update = crate::analyze_with_extern_cache(
        &app_config("> dep::TokenV2\nmake = -> TokenV2\n    x: 1\n    y: 2\nmain = -> (make!).x\n"),
        &cache,
    );
    assert!(after_update.is_ok(), "{:?}", after_update.err());
    assert_eq!(cache.misses(), 2);
    assert_eq!(cache.hits(), 1);

    let _ = fs::remove_dir_all(&base);
}

// The tools report resolved paths: Darwin's temp dir is a symlink into
// /private, and Windows' may use 8.3 short names.
fn canonical_temp_dir() -> std::path::PathBuf {
    dunce::canonicalize(std::env::temp_dir()).unwrap()
}
