//! LLVM code generation and artifact/object/executable emission backend.

use inkwell::context::Context;
use inkwell::OptimizationLevel;

use rock_lib::backend_api::{
    attach_product_link_records, attach_product_object_path, module_name_from_entry,
    prepare_mir_program, PhaseTimer, PreparedMirProgram,
};
use rock_lib::diagnostic::{self, Diagnostics};
use rock_lib::{CompileOutput, Config, DebugPrint};

use crate::codegen;

/// Runs the full compilation pipeline through LLVM code generation and output
/// emission. Lint findings are returned as `warnings` on success and prepended
/// to the errors on failure.
pub(crate) fn compile_impl(
    config: &Config,
    emit_products: bool,
) -> Result<CompileOutput, Diagnostics> {
    let prepared = prepare_mir_program(config, emit_products)?;
    let warnings = prepared.warnings.clone();
    match emit_llvm_output(config, prepared) {
        Ok(output) => Ok(CompileOutput { warnings, ..output }),
        Err(errors) => {
            let mut all = warnings;
            all.merge(errors);
            Err(all)
        }
    }
}

pub(crate) fn emit_llvm_output(
    config: &Config,
    prepared: PreparedMirProgram,
) -> Result<CompileOutput, Diagnostics> {
    let PreparedMirProgram {
        ast,
        mir_program,
        mut products,
        product_id_remap,
        diagnostic_sources,
        link_inputs,
        target,
        warnings: _,
    } = prepared;
    let mut timer = PhaseTimer::from_env();

    // Phase 6: Code generation
    let context = Context::create();
    let module_name = module_name_from_entry(&config.entry_file);
    let symbol_namespace = config
        .current_crate_name
        .as_deref()
        .unwrap_or(module_name.as_str());

    let mut codegen = codegen::CodeGen::new_with_symbol_namespace(
        &context,
        &module_name,
        symbol_namespace,
        mir_program.type_context.clone(),
    );
    let opt = match config.opt_level {
        0 => OptimizationLevel::None,
        1 => OptimizationLevel::Less,
        2 => OptimizationLevel::Default,
        _ => OptimizationLevel::Aggressive,
    };
    if let Err(e) = codegen.configure_target(&target, opt) {
        let mut diagnostics = Diagnostics::default();
        diagnostics.push(e.into_diagnostic());
        return Err(diagnostics);
    }

    if let Err(e) = codegen.compile_validated_program_from_mir(&mir_program) {
        let mut diagnostics = Diagnostics::default();
        diagnostics.push(e.into_diagnostic());
        let diagnostics = diagnostics.with_sources(&diagnostic_sources);
        return Err(diagnostics);
    }
    timer.lap("codegen");
    attach_product_link_records(
        &mut products,
        &mir_program.backend_contract.artifact_exports,
        codegen.mir_contract_symbol_overrides(),
        product_id_remap.as_ref(),
    )
    .map_err(|error| {
        let mut diagnostics = Diagnostics::default();
        diagnostics.push(diagnostic::Diagnostic::for_internal(error));
        diagnostics
    })?;

    if config.has_debug_print(DebugPrint::Llvm) {
        println!("{}", codegen.get_ir());
    }

    // Create output directory when emitting into it
    if !config.output_dir.as_os_str().is_empty()
        && (!config.no_link || config.emit_llvm || config.emit_object.is_none())
    {
        if let Err(e) = std::fs::create_dir_all(&config.output_dir) {
            let mut diagnostics = Diagnostics::default();
            diagnostics.push(diagnostic::Diagnostic::for_file(
                format!("Failed to create output directory: {}", e),
                config.output_dir.clone(),
            ));
            return Err(diagnostics);
        }
    }

    // Write LLVM IR if requested
    if config.emit_llvm {
        let ir_path = config.output_dir.join(format!("{}.ll", module_name));
        if let Err(e) = codegen.write_ir(&ir_path) {
            let mut diagnostics = Diagnostics::default();
            diagnostics.push(diagnostic::Diagnostic::for_file(
                format!("Failed to write LLVM IR: {}", e),
                ir_path,
            ));
            return Err(diagnostics);
        }
    }

    // Write executable or object file
    let exe_name = format!("{}{}", module_name, target.exe_suffix());
    let exe_path = config.output_dir.join(&exe_name);

    if config.no_link {
        let obj_path = config.emit_object.clone().unwrap_or_else(|| {
            config
                .output_dir
                .join(format!("{}.{}", module_name, target.object_extension()))
        });
        if let Some(parent) = obj_path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            if let Err(e) = std::fs::create_dir_all(parent) {
                let mut diagnostics = Diagnostics::default();
                diagnostics.push(diagnostic::Diagnostic::for_file(
                    format!("Failed to create object output directory: {}", e),
                    parent.to_path_buf(),
                ));
                return Err(diagnostics);
            }
        }
        if let Err(e) = codegen.write_object(&obj_path) {
            let mut diagnostics = Diagnostics::default();
            diagnostics.push(e.into_diagnostic());
            return Err(diagnostics);
        }
        attach_product_object_path(&mut products, &obj_path);
    } else if let Err(e) = codegen.write_executable(&exe_path, &target, &link_inputs.object_paths) {
        let mut diagnostics = Diagnostics::default();
        diagnostics.push(e.into_diagnostic());
        return Err(diagnostics);
    }

    timer.lap("emit");

    Ok(CompileOutput {
        ast,
        products,
        warnings: Diagnostics::default(),
    })
}

#[cfg(test)]
mod tests {
    use std::fs;

    use crate::{compile, compile_with_products};
    use rock_lib::Config;

    fn canonical_temp_dir() -> std::path::PathBuf {
        dunce::canonicalize(std::env::temp_dir()).unwrap()
    }

    #[test]
    fn compile_with_products_records_explicit_object_output_path() {
        let base = canonical_temp_dir().join(format!(
            "rock_compile_products_{}_{}",
            std::process::id(),
            "object_output"
        ));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        let entry_file = base.join("main.rk");
        let object_path = base.join("custom-main.o");
        fs::write(&entry_file, "main = ->\n    0\n").unwrap();

        let output = compile_with_products(&Config {
            entry_file,
            output_dir: base.join("build"),
            no_prelude: true,
            no_link: true,
            emit_object: Some(object_path.clone()),
            current_crate_name: Some("demo".to_string()),
            ..Config::default()
        })
        .unwrap();

        let products = output.products.expect("products should be emitted");
        assert!(object_path.exists());
        assert_eq!(products.link.object_path, Some(object_path));

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn compile_with_products_records_object_backend_symbols() {
        let base = canonical_temp_dir().join(format!(
            "rock_compile_products_{}_{}",
            std::process::id(),
            "object_backend_symbols"
        ));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        let entry_file = base.join("main.rk");
        // The loop keeps `helper` in this object rather than shipping it as
        // an inline candidate.
        fs::write(
            &entry_file,
            "helper = ->\n    while false\n        break\n    1\n\nmain = ->\n    helper!\n",
        )
        .unwrap();

        let output = compile_with_products(&Config {
            entry_file,
            output_dir: base.join("build"),
            no_prelude: true,
            no_link: true,
            current_crate_name: Some("demo".to_string()),
            ..Config::default()
        })
        .unwrap();

        let products = output.products.expect("products should be emitted");
        let helper_id = products
            .identity_table
            .export_names
            .get("helper")
            .copied()
            .expect("helper should have a product ID");
        let record = products
            .link
            .records
            .get(&helper_id)
            .expect("helper should have a link record");
        assert!(record.backend_symbol.starts_with("__rock_"));

        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn compile_reports_output_directory_creation_failure() {
        let base =
            canonical_temp_dir().join(format!("rock_output_dir_failure_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        let entry_file = base.join("main.rk");
        fs::write(&entry_file, "main = ->\n    0\n").unwrap();
        let blocking_file = base.join("not_a_dir");
        fs::write(&blocking_file, "file").unwrap();

        let diagnostics = compile(&Config {
            entry_file,
            output_dir: blocking_file.join("nested"),
            no_prelude: true,
            no_link: true,
            ..Config::default()
        })
        .unwrap_err();

        assert!(
            diagnostics
                .0
                .iter()
                .any(|d| d.message.contains("Failed to create output directory")),
            "{:?}",
            diagnostics.0
        );
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn dead_code_prunes_unreferenced_symbols_from_llvm_ir() {
        let base = canonical_temp_dir().join(format!("rock_dead_code_ir_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&base).unwrap();
        let entry_file = base.join("main.rk");
        fs::write(
            &entry_file,
            "unused = -> 1\n_helper = -> 2\nmain = !-> ()\n",
        )
        .unwrap();

        let mut lint_levels = rock_lib::lint::LintLevels::default();
        lint_levels
            .set("dead_code", rock_lib::lint::LintLevel::Allow)
            .unwrap();
        compile_with_products(&Config {
            entry_file,
            output_dir: base.clone(),
            no_prelude: true,
            no_link: true,
            emit_llvm: true,
            lint_levels,
            ..Config::default()
        })
        .unwrap();
        let ir = fs::read_to_string(base.join("main.ll")).unwrap();
        assert!(!ir.contains("unused"));
        assert!(!ir.contains("_helper"));

        let _ = fs::remove_dir_all(&base);
    }
}
