use std::{fs, path::Path};

use rock_lib::{fmt::format_source, parser::parse_source, Config};
use serde_value::Value;

fn without_locations(value: &mut Value) {
    match value {
        Value::Seq(values) => values.iter_mut().for_each(without_locations),
        Value::Option(Some(inner)) | Value::Newtype(inner) => without_locations(inner),
        Value::Map(fields) if fields.contains_key(&Value::String("file_path".into())) => {
            *value = Value::Unit;
        }
        Value::Map(fields) => {
            for (mut key, mut entry) in std::mem::take(fields) {
                without_locations(&mut key);
                without_locations(&mut entry);
                fields.insert(key, entry);
            }
        }
        _ => {}
    }
}

fn syntax(path: &Path, source: &str, config: &Config) -> Value {
    let ast = parse_source(path.into(), source, config)
        .unwrap_or_else(|error| panic!("{}: {error:?}", path.display()));
    let mut value = serde_value::to_value(ast).unwrap();
    without_locations(&mut value);
    value
}

fn check_dir(dir: &Path) {
    for entry in fs::read_dir(dir).unwrap() {
        let entry = entry.unwrap();
        let path = entry.path();
        if entry.file_type().unwrap().is_dir() {
            if !matches!(
                entry.file_name().to_str(),
                Some("target" | "build" | ".git")
            ) {
                check_dir(&path);
            }
        } else if path.extension().is_some_and(|ext| ext == "rk") {
            let source = fs::read_to_string(&path).unwrap();
            let config = Config::default();
            let once = format_source(&path, &source, &config).unwrap();
            let twice = format_source(&path, &once, &config).unwrap();
            assert_eq!(once, twice, "unstable formatting: {}", path.display());
            for target in [
                "x86_64-unknown-linux-gnu",
                "aarch64-apple-darwin",
                "x86_64-pc-windows-msvc",
            ] {
                let config = Config {
                    target: Some(target.into()),
                    ..Config::default()
                };
                assert!(
                    syntax(&path, &source, &config) == syntax(&path, &once, &config),
                    "formatting changed syntax: {} for {target}",
                    path.display()
                );
            }
        }
    }
}

#[test]
fn rock_sources_preserve_syntax_and_format_idempotently() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    for tree in ["docs/examples", "examples", "lib/tests/fixtures", "std/src"] {
        check_dir(&root.join(tree));
    }
}
