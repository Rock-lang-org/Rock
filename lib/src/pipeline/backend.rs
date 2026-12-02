//! LLVM code generation and artifact/object/executable emission backend.

use inkwell::context::Context;
use inkwell::OptimizationLevel;

use crate::artifact::link::{attach_product_link_records, attach_product_object_path};
use crate::codegen;
use crate::diagnostic::{self, Diagnostics};

use super::mir_prep::{prepare_mir_program, PreparedMirProgram};
use super::{module_name_from_entry, CompileOutput, Config, DebugPrint};

/// Runs the full compilation pipeline through LLVM code generation and output
/// emission. Lint findings are returned as `warnings` on success and prepended
/// to the errors on failure.
pub(super) fn compile_impl(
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

fn emit_llvm_output(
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
    let mut timer = crate::timing::PhaseTimer::from_env();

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
    if let Err(e) = codegen.configure_target(&target) {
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
    let opt = match config.opt_level {
        0 => OptimizationLevel::None,
        1 => OptimizationLevel::Less,
        2 => OptimizationLevel::Default,
        _ => OptimizationLevel::Aggressive,
    };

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
        if let Err(e) = codegen.write_object(&obj_path, &target, opt) {
            let mut diagnostics = Diagnostics::default();
            diagnostics.push(e.into_diagnostic());
            return Err(diagnostics);
        }
        attach_product_object_path(&mut products, &obj_path);
    } else if let Err(e) =
        codegen.write_executable(&exe_path, &target, opt, &link_inputs.object_paths)
    {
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
