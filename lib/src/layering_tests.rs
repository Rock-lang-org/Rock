//! Regression guard for foundation/IR module layering inside `rock-lib`.
//!
//! Ensures foundation and core IR modules never regain upward dependencies on
//! later compilation phases.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

fn collect_crate_references(dir: &Path, root_mod: &str, out: &mut BTreeSet<String>) {
    let entries = fs::read_dir(dir).expect("source directory must be readable");
    for entry in entries {
        let entry = entry.expect("dir entry readable");
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if path.is_dir() {
            if name == "tests" {
                continue;
            }
            collect_crate_references(&path, root_mod, out);
            continue;
        }
        if !name.ends_with(".rs") || name == "tests.rs" {
            continue;
        }
        let content = fs::read_to_string(&path).expect("rust file must be readable");
        let prod = content.split("#[cfg(test)]").next().unwrap_or(&content);
        let bytes = prod.as_bytes();
        let mut i = 0;
        while i + 7 < bytes.len() {
            if &bytes[i..i + 7] == b"crate::"
                && (i == 0 || !(bytes[i - 1].is_ascii_alphanumeric() || bytes[i - 1] == b'_'))
            {
                let start = i + 7;
                let mut end = start;
                while end < bytes.len()
                    && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_')
                {
                    end += 1;
                }
                if end > start {
                    let target = &prod[start..end];
                    if target != root_mod {
                        out.insert(target.to_string());
                    }
                }
                i = end;
            } else {
                i += 1;
            }
        }
    }
}

fn check_allowed_edges(module: &str, allowed: &[&str]) {
    let src_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mod_path = src_dir.join(module);
    let mut found = BTreeSet::new();
    if mod_path.is_dir() {
        collect_crate_references(&mod_path, module, &mut found);
    } else {
        let file_path = src_dir.join(format!("{module}.rs"));
        let content = fs::read_to_string(&file_path).expect("module file readable");
        let prod = content.split("#[cfg(test)]").next().unwrap_or(&content);
        for part in prod.split("crate::").skip(1) {
            let ident: String = part
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            if !ident.is_empty() && ident != module {
                found.insert(ident);
            }
        }
    }

    // Filter to actual top-level module names in `lib/src/`.
    let top_level_mods: BTreeSet<String> = fs::read_dir(&src_dir)
        .unwrap()
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if entry.path().is_dir() {
                Some(name)
            } else if name.ends_with(".rs") && name != "lib.rs" {
                Some(name.trim_end_matches(".rs").to_string())
            } else {
                None
            }
        })
        .collect();

    let allowed_set: BTreeSet<&str> = allowed.iter().copied().collect();
    let unexpected: Vec<String> = found
        .into_iter()
        .filter(|dep| top_level_mods.contains(dep) && !allowed_set.contains(dep.as_str()))
        .collect();
    assert!(
        unexpected.is_empty(),
        "module `{module}` gained forbidden upward dependencies: {unexpected:?} (allowed: {allowed:?})"
    );
}

#[test]
fn foundation_and_ir_modules_have_no_upward_dependencies() {
    check_allowed_edges("timing", &[]);
    check_allowed_edges("ast", &["lexer"]);
    check_allowed_edges("fmt", &["ast", "lexer", "parser"]);
    check_allowed_edges("types", &["ids"]);
    check_allowed_edges("intrinsics", &["types"]);
    check_allowed_edges("language_items", &["ids", "types"]);
    check_allowed_edges("diagnostic", &["lexer", "parser"]);
    check_allowed_edges("source_loader", &["ast", "diagnostic", "lexer", "parser"]);
    check_allowed_edges("source_map", &["ids", "lexer", "types"]);
    check_allowed_edges(
        "hir",
        &["ids", "intrinsics", "language_items", "lexer", "types"],
    );
    check_allowed_edges(
        "selection",
        &[
            "collect",
            "hir",
            "ids",
            "lexer",
            "type_lowering",
            "type_services",
            "types",
        ],
    );
}

#[test]
fn artifact_does_not_depend_on_pipeline() {
    let src_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src")
        .join("artifact");
    let mut found = BTreeSet::new();
    collect_crate_references(&src_dir, "artifact", &mut found);
    assert!(
        !found.contains("pipeline"),
        "artifact must not depend on pipeline"
    );
}

#[test]
fn rock_lib_has_no_llvm_or_codegen_dependency() {
    let manifest_path = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
    let manifest = fs::read_to_string(&manifest_path).expect("Cargo.toml must be readable");
    assert!(
        !manifest.contains("inkwell"),
        "lib/Cargo.toml must not depend on inkwell"
    );
    assert!(
        !manifest.contains("llvm-sys"),
        "lib/Cargo.toml must not depend on llvm-sys"
    );
    let mir_prep_path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("src")
        .join("pipeline")
        .join("mir_prep.rs");
    let content = fs::read_to_string(&mir_prep_path).expect("mir_prep.rs must be readable");
    let prod = content.split("#[cfg(test)]").next().unwrap_or(&content);
    assert!(
        !prod.contains("inkwell"),
        "pipeline/mir_prep.rs must not reference inkwell"
    );
    assert!(
        !prod.contains("crate::codegen"),
        "pipeline/mir_prep.rs must not reference crate::codegen"
    );
}
