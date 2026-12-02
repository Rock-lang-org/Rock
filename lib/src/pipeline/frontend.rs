use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use crate::ast::{self, Program};
use crate::crate_system::{
    load_extern_artifacts, validate_extern_artifact_names, CrateContext, ExternArtifactCache,
};
use crate::diagnostic::{self, Diagnostics};
use crate::fmt::debug_ast;
use crate::target::Target;
use crate::{analysis, artifact, collect, infer, lower, macro_expansion, source_loader};

use super::{module_name_from_entry, Config, DebugPrint};

pub(super) struct FrontendOutput {
    pub(super) reachability: crate::dead_code::Reachability,
    pub(super) analysis: analysis::Analysis,
    pub(super) crate_ctx: Arc<CrateContext>,
    pub(super) diagnostic_sources: diagnostic::DiagnosticSourceMap,
    pub(super) loaded_prelude_export_ids:
        std::collections::HashMap<String, crate::artifact::ArtifactExport>,
    pub(super) infix_precedence: std::collections::HashMap<String, u8>,
    pub(super) infix_owners: std::collections::HashMap<String, String>,
    pub(super) fingerprint_source_files: Vec<PathBuf>,
    pub(super) source_db: source_loader::SourceDatabase,
    pub(super) effective_current_crate_name: String,
    pub(super) exported_macros: Vec<artifact::ProductMacroExport>,
    pub(super) prelude_macros: BTreeMap<String, String>,
    pub(super) target: Target,
}

pub(super) fn compile_frontend(config: &Config) -> Result<FrontendOutput, Diagnostics> {
    compile_frontend_with_cache(config, None)
}

pub(super) fn compile_frontend_with_cache(
    config: &Config,
    extern_cache: Option<&ExternArtifactCache>,
) -> Result<FrontendOutput, Diagnostics> {
    let mut timer = crate::timing::PhaseTimer::from_env();
    let effective_current_crate_name = config
        .current_crate_name
        .clone()
        .unwrap_or_else(|| module_name_from_entry(&config.entry_file));

    let target = config.target().map_err(|message| {
        let mut diagnostics = Diagnostics::default();
        diagnostics.push(diagnostic::Diagnostic::for_toolchain(message));
        diagnostics
    })?;
    validate_extern_artifact_names(config, &effective_current_crate_name)?;
    let project_path = config
        .entry_file
        .parent()
        .unwrap_or(&config.entry_file)
        .to_path_buf();
    let ctx = match extern_cache {
        Some(cache) => cache
            .load_or_get(&config.extern_artifacts, project_path, &target.triple)
            .map_err(|diagnostic| {
                let mut diagnostics = Diagnostics::default();
                diagnostics.push(diagnostic);
                diagnostics
            })?,
        None => {
            let mut ctx = CrateContext::new();
            if let Err(diagnostic) = load_extern_artifacts(
                &mut ctx,
                &config.extern_artifacts,
                project_path,
                &target.triple,
            ) {
                let mut diagnostics = Diagnostics::default();
                diagnostics.push(diagnostic);
                return Err(diagnostics);
            }
            Arc::new(ctx)
        }
    };

    timer.lap("load-externs");
    let mut source_db = source_loader::SourceDatabase::new();
    source_db.add_source_providers(&config.source_providers);
    let mut source_graph = match source_db.load_entry(config.entry_file.clone(), config) {
        Ok(graph) => graph,
        Err(errors) => return Err(source_loader::source_load_errors_to_diagnostics(errors)),
    };
    let ast = Program {
        module: source_graph.root_module().clone(),
    };
    timer.lap("load+parse");

    if config.has_debug_print(DebugPrint::AstFull) {
        println!("{:#?}", ast);
    }
    if config.has_debug_print(DebugPrint::Ast) {
        debug_ast(&ast);
    }

    let mut macro_context = macro_expansion::MacroExpansionContext::new(config);
    for artifact in ctx.proc_macro_artifacts() {
        macro_context = macro_context.with_proc_macro_artifact(artifact.clone());
    }
    for (key, decl) in ctx.dependency_macros() {
        macro_context = macro_context.with_importable_macro(key, decl);
    }
    // Same-crate macros are importable with `>` from any module. The source
    // graph already holds every module unexpanded, so they are known before
    // expansion starts and import resolution does not depend on load order.
    let own_macros = collect_crate_exported_macros(
        source_graph.root_module(),
        &source_graph,
        config.current_crate_name.as_deref(),
    );
    for export in &own_macros {
        let key = macro_expansion::MacroKey {
            origin: macro_expansion::MacroOrigin::CurrentCrate,
            path: macro_expansion::exports::macro_path_segments(&export.path),
        };
        macro_context = macro_context.with_importable_macro(key, export.decl.clone());
    }
    // Only the std prelude is injected, and only when std was passed explicitly.
    if !config.no_prelude {
        for (alias, decl) in ctx.prelude_macros("std") {
            macro_context = macro_context.with_prelude_macro(alias, decl);
        }
    }
    let (ast, mut top_level_macros_expanded) =
        macro_expansion::expand_macros_with_context_tracking(ast, &macro_context).map_err(
            |diagnostics| {
                let sources = diagnostic::DiagnosticSourceMap::from_source_database(&source_db);
                diagnostics.with_sources(&sources)
            },
        )?;

    reject_modules_named_like_dependencies(&ast.module, &ctx).map_err(|diagnostics| {
        let sources = diagnostic::DiagnosticSourceMap::from_source_database(&source_db);
        diagnostics.with_sources(&sources)
    })?;

    if config.has_debug_print(DebugPrint::Expanded) {
        println!("{:#?}", ast);
    }

    let mut expand_child_module = |module: ast::Module| {
        macro_expansion::expand_macros_with_context_tracking(Program { module }, &macro_context)
            .map(|(program, expanded)| {
                top_level_macros_expanded |= expanded;
                program.module
            })
    };
    if let Err(errors) = source_db.load_module_declarations(
        &mut source_graph,
        &ast.module,
        config.current_crate_name.as_deref(),
        config,
        &mut expand_child_module,
    ) {
        let sources = diagnostic::DiagnosticSourceMap::from_source_database(&source_db);
        return Err(source_loader::source_load_errors_to_diagnostics(errors).with_sources(&sources));
    }
    let diagnostic_sources = diagnostic::DiagnosticSourceMap::from_source_database(&source_db);
    let exported_macros = if top_level_macros_expanded {
        collect_crate_exported_macros(
            &ast.module,
            &source_graph,
            config.current_crate_name.as_deref(),
        )
    } else {
        own_macros
    };
    let prelude_macros = collect_prelude_macro_aliases(
        &source_graph,
        config.current_crate_name.as_deref(),
        &exported_macros,
    );
    timer.lap("expand");

    let declarations = collect::collect_with_source_graph(
        &ast,
        &source_graph,
        &ctx,
        !config.no_prelude,
        config.current_crate_name.as_deref(),
    )
    .map_err(|errors| Diagnostics::from_resolve_errors(errors).with_sources(&diagnostic_sources))?;
    timer.lap("collect");
    let loaded_prelude_export_ids = declarations.loaded_prelude_export_ids.clone();
    let infix_precedence = declarations.infix_precedence.clone();
    let infix_owners = declarations.infix_owners.clone();
    let fingerprint_source_files = source_graph.loaded_files().to_vec();
    let partial_hir =
        lower::pipeline::LoweringPipeline::new(&ast, &ctx, config.current_crate_name.as_deref())
            .lower_from_declarations(declarations)
            .map_err(|errors| {
                Diagnostics::from_resolve_errors(errors).with_sources(&diagnostic_sources)
            })?;
    timer.lap("lower");
    let hir = infer::finalize_with_crates(partial_hir, &ctx, config.overflow_checks_enabled())
        .map_err(|errors| {
            Diagnostics::from_resolve_errors(errors).with_sources(&diagnostic_sources)
        })?;
    timer.lap("infer");

    let lint_modules = crate::lint::SourceModules {
        root: &ast.module,
        files: crate_relative_file_modules(&source_graph, config.current_crate_name.as_deref()),
        current_crate_name: config.current_crate_name.as_deref(),
    };
    let mut warnings = crate::lint::run_lints(
        &lint_modules,
        &hir,
        &macro_context.import_usage(),
        &config.lint_levels,
    );
    timer.lap("lints");
    let reachability = crate::dead_code::Reachability::compute(
        &hir,
        &lint_modules,
        config,
        loaded_prelude_export_ids.values().map(|export| export.id),
    );
    let mut sink = crate::lint::LintSink::new(&config.lint_levels);
    reachability.warn(&hir, &mut sink);
    warnings.merge(sink.finish());
    warnings.attach_sources(&diagnostic_sources);
    timer.lap("reachability");

    if config.has_debug_print(DebugPrint::Hir) {
        println!("{:#?}", hir.program);
    }

    Ok(FrontendOutput {
        reachability,
        analysis: analysis::Analysis { ast, hir, warnings },
        crate_ctx: ctx,
        diagnostic_sources,
        loaded_prelude_export_ids,
        infix_precedence,
        infix_owners,
        fingerprint_source_files,
        source_db,
        effective_current_crate_name,
        exported_macros,
        prelude_macros,
        target,
    })
}

/// A top-level module sharing a dependency's name would make every path that
/// starts with that name ambiguous between the two, for items and macros alike.
fn reject_modules_named_like_dependencies(
    root: &ast::Module,
    ctx: &CrateContext,
) -> Result<(), Diagnostics> {
    let mut diagnostics = Diagnostics::default();
    for top_level in &root.top_levels {
        let name = match top_level {
            ast::TopLevel::Mod(ident, _) => ident,
            ast::TopLevel::Module(ast::ModuleDecl(inline)) => match &inline.name {
                Some(name) => name,
                None => continue,
            },
            _ => continue,
        };
        if ctx.has_extern_crate(&name.name) {
            diagnostics.push(
                diagnostic::Diagnostic::new(
                    format!("module `{0}` conflicts with dependency `{0}`", name.name),
                    name.span.clone(),
                )
                .with_code(diagnostic::DiagnosticCode::Resolve),
            );
        }
    }

    if diagnostics.0.is_empty() {
        Ok(())
    } else {
        Err(diagnostics)
    }
}

/// Every file module of the crate by crate-relative path.
fn crate_relative_file_modules<'a>(
    source_graph: &'a source_loader::ModuleGraph,
    current_crate_name: Option<&str>,
) -> BTreeMap<String, &'a ast::Module> {
    // Crate-qualified imports may also index the entry file as a module.
    // Its expanded AST is already supplied separately as SourceModules::root.
    source_graph
        .modules()
        .filter(|loaded| {
            loaded.path != source_graph.root_path()
                && loaded.canonical_path != source_graph.root_path()
        })
        .map(|loaded| {
            (
                crate_relative_path(&loaded.qualified_name, current_crate_name),
                &loaded.module,
            )
        })
        .collect()
}

fn crate_relative_path(qualified: &str, current_crate_name: Option<&str>) -> String {
    current_crate_name
        .and_then(|name| qualified.strip_prefix(name)?.strip_prefix("::"))
        .unwrap_or(qualified)
        .to_string()
}

/// Collects this crate's `< macro` declarations with their crate-relative paths.
fn collect_crate_exported_macros(
    root: &ast::Module,
    source_graph: &source_loader::ModuleGraph,
    current_crate_name: Option<&str>,
) -> Vec<artifact::ProductMacroExport> {
    let mut exported = Vec::new();
    macro_expansion::exports::collect_exported_macros(root, "", &mut exported);
    for loaded in source_graph.modules() {
        if loaded.path == source_graph.root_path()
            || loaded.canonical_path == source_graph.root_path()
        {
            continue;
        }
        macro_expansion::exports::collect_exported_macros(
            &loaded.module,
            &crate_relative_path(&loaded.qualified_name, current_crate_name),
            &mut exported,
        );
    }
    exported
}

/// Collects prelude macro re-export aliases when compiling `std`.
fn collect_prelude_macro_aliases(
    source_graph: &source_loader::ModuleGraph,
    current_crate_name: Option<&str>,
    exported: &[artifact::ProductMacroExport],
) -> BTreeMap<String, String> {
    match current_crate_name {
        Some(name @ "std") => source_graph
            .module_by_qualified_name(&format!("{name}::prelude"))
            .map(|prelude| {
                macro_expansion::exports::prelude_macro_aliases(&prelude.module, name, exported)
            })
            .unwrap_or_default(),
        _ => BTreeMap::new(),
    }
}
