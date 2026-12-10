use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicUsize, Ordering},
};

use rock_lib::{
    ast::Module,
    fmt::{format, format_source, FormatInput},
    parser::parse_source,
    Config,
};
use serde_value::Value;

const TARGETS: [&str; 3] = [
    "x86_64-unknown-linux-gnu",
    "aarch64-apple-darwin",
    "x86_64-pc-windows-msvc",
];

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

fn parse(path: &Path, source: &str, config: &Config) -> Module {
    let mut module = parse_source(path.into(), source, config)
        .unwrap_or_else(|error| panic!("{}: {error:?}\n{source}", path.display()));
    module.filepath = None;
    module
}

fn syntax(module: &Module) -> Value {
    let mut value = serde_value::to_value(module).unwrap();
    without_locations(&mut value);
    value
}

fn rock_sources() -> Vec<PathBuf> {
    fn collect(dir: &Path, files: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            if entry.file_type().unwrap().is_dir() {
                if !matches!(
                    entry.file_name().to_str(),
                    Some("target" | "build" | ".git")
                ) {
                    collect(&path, files);
                }
            } else if path.extension().is_some_and(|ext| ext == "rk") {
                files.push(path);
            }
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let mut files = Vec::new();
    for tree in ["docs/book/examples", "examples", "lib/tests/fixtures", "std/src"] {
        collect(&root.join(tree), &mut files);
    }
    files
}

fn for_each_parallel<T: Sync>(items: &[T], f: impl Fn(&T) + Sync) {
    let next = AtomicUsize::new(0);
    let workers = std::thread::available_parallelism()
        .map(usize::from)
        .unwrap_or(1)
        .min(items.len().max(1));
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| loop {
                let idx = next.fetch_add(1, Ordering::Relaxed);
                if idx >= items.len() {
                    break;
                }
                f(&items[idx]);
            });
        }
    });
}

#[test]
fn rock_sources_preserve_syntax_and_format_idempotently() {
    let sources = rock_sources();
    for_each_parallel(&sources, |path| {
        let source = fs::read_to_string(path).unwrap();
        let config = Config::default();
        let once = format_source(path, &source, &config).unwrap();
        let twice = format_source(path, &once, &config).unwrap();
        assert_eq!(once, twice, "unstable formatting: {}", path.display());
        for target in TARGETS {
            let config = Config {
                target: Some(target.into()),
                ..Config::default()
            };
            assert!(
                syntax(&parse(path, &source, &config)) == syntax(&parse(path, &once, &config)),
                "formatting changed syntax: {} for {target}",
                path.display()
            );
        }
    });
}

/// The AST printer (used by `--expand`) has no source to fall back on, so it
/// must print every construct in a form that parses back to the same tree.
#[test]
fn printed_ast_parses_back_to_the_same_syntax() {
    let sources = rock_sources();
    for_each_parallel(&sources, |path| {
        let config = Config::default();
        let source = fs::read_to_string(path).unwrap();
        let module = parse(path, &source, &config);
        let printed = format(FormatInput::module(&module));
        let reparsed = parse(path, &printed, &config);
        assert!(
            syntax(&module) == syntax(&reparsed),
            "printing changed syntax: {}\n{printed}",
            path.display()
        );
        assert_eq!(
            format(FormatInput::module(&reparsed)),
            printed,
            "unstable printing: {}",
            path.display()
        );
    });
}
