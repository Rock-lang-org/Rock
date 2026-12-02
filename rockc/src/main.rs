use std::path::PathBuf;

use clap::{CommandFactory, FromArgMatches, Parser, ValueEnum};
use rock_lib::lint::{LintLevel, LintLevels};
use rock_lib::{diagnostic::Diagnostics, CrateKind, DebugPrint};

mod artifact_deps;
mod artifact_emit;
mod artifact_validation;
mod print_request;
mod source_commands;
use artifact_emit::normalize_product_object_path;
use artifact_validation::validate_artifact;
use print_request::print_request_output;
use source_commands::{expand_config, format_config};

fn main() {
    if let Err(e) = run() {
        e.report();

        std::process::exit(1);
    }
}

fn run() -> Result<(), Diagnostics> {
    let config = Config::parse_from_args(std::env::args_os()).unwrap_or_else(|error| error.exit());
    run_config(config)
}

fn run_config(config: Config) -> Result<(), Diagnostics> {
    if let Some(output) = print_request_output(&config)? {
        println!("{}", output);
        return Ok(());
    }

    if config.format {
        return format_config(config);
    }

    if config.expand {
        return expand_config(config);
    }

    if let Some(path) = &config.validate_artifact {
        return validate_artifact(path);
    }

    let check = config.check;
    let emit_artifact = config.emit_artifact.clone();
    // A binary compiles only what `main` reaches, so its exports have no
    // object code for dependents to link against.
    if emit_artifact.is_some() && config.crate_type != CrateType::Lib {
        return Err(diagnostics_from_message(
            "--emit-artifact requires --crate-type lib so exported items are compiled",
        ));
    }
    let compiler_config = config.into_compiler_config()?;
    if emit_artifact.is_some() && !compiler_config.no_link {
        return Err(diagnostics_from_message(
            "--emit-artifact requires --no-link so the product artifact records an object file",
        ));
    }

    if check {
        rock_lib::check(&compiler_config)?.warnings.report();
    } else if let Some(path) = emit_artifact {
        let output = rock_lib::compile_with_products(&compiler_config)?;
        output.warnings.report();
        let mut products = output.products.ok_or_else(|| {
            diagnostics_from_message("Compiler did not produce product data for artifact emission")
        })?;
        normalize_product_object_path(&path, &mut products);
        if let Some(parent) = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
        {
            std::fs::create_dir_all(parent).map_err(|err| {
                diagnostics_from_message(format!(
                    "Failed to create artifact directory {}: {}",
                    parent.display(),
                    err
                ))
            })?;
        }
        products
            .write_artifact_to_path(&path)
            .map_err(diagnostics_from_message)?;
    } else {
        rock_lib::compile_with_warnings(&compiler_config)?
            .warnings
            .report();
    }

    Ok(())
}

#[derive(Debug, Clone, Copy, ValueEnum, PartialEq, Eq)]
enum PrintValue {
    ArtifactDeps,
    Sysroot,
    TargetLibdir,
    TargetTriple,
    Cfg,
}

#[derive(Parser, Debug)]
#[command(version, about = "Rock compiler", long_about = None)]
pub struct Config {
    #[arg(long)]
    entry_file: Option<PathBuf>,
    #[arg(long, default_value = "build")]
    output_dir: PathBuf,
    /// Check the crate through LLVM lowering without emitting files
    #[arg(long, conflicts_with_all = ["emit_llvm", "emit_object", "emit_artifact", "format", "expand", "print", "validate_artifact"])]
    check: bool,
    #[arg(long, default_value = None)]
    debug_print: Option<String>,
    #[arg(long, value_enum)]
    print: Option<PrintValue>,
    /// Crate name for product identity and codegen symbol qualification
    #[arg(long)]
    crate_name: Option<String>,
    /// Build without optimization (default)
    #[arg(long, conflicts_with = "release")]
    debug: bool,
    /// Build with full optimization
    #[arg(long, conflicts_with = "debug")]
    release: bool,
    /// Override integer overflow checks (true/false), independently of optimization.
    #[arg(long, action = clap::ArgAction::Set)]
    overflow_checks: Option<bool>,
    /// Emit LLVM IR file
    #[arg(long)]
    emit_llvm: bool,
    /// Don't link, just produce object file
    #[arg(long)]
    no_link: bool,
    /// Emit product-backed compiler artifact to this path
    #[arg(long)]
    emit_artifact: Option<PathBuf>,
    /// Emit object file to this exact path
    #[arg(long)]
    emit_object: Option<PathBuf>,
    /// Don't inject std prelude
    #[arg(long)]
    no_prelude: bool,
    /// Don't auto-load bundled std from the sysroot
    #[arg(long)]
    no_std: bool,
    /// Override the compiler sysroot
    #[arg(long)]
    sysroot: Option<PathBuf>,
    /// Target triple to compile for (defaults to the host)
    #[arg(long)]
    target: Option<String>,
    /// External product artifacts in name=path format
    #[arg(long)]
    extern_artifact: Vec<String>,
    /// Format parsed modules in place and print them
    #[arg(long)]
    format: bool,
    /// Expand macros, print modules, and stop before lowering/compilation
    #[arg(long)]
    expand: bool,
    /// Validate a product artifact can be loaded and its object path exists
    #[arg(long)]
    validate_artifact: Option<PathBuf>,
    /// What the crate is built as: `lib` roots reachability at its public exports
    #[arg(long, value_enum, default_value_t = CrateType::Bin)]
    crate_type: CrateType,
    /// Allow a lint or lint group, silencing its warnings
    ///
    /// Lints: `unused_imports`, `unused_variables`, `dead_code`; the `unused`
    /// group names all three. Flags apply in command-line order, later ones win.
    #[arg(short = 'A', long = "allow", value_name = "LINT")]
    allow: Vec<String>,
    /// Warn on a lint or lint group (the default for every lint)
    ///
    /// Lints: `unused_imports`, `unused_variables`, `dead_code`; the `unused`
    /// group names all three. Flags apply in command-line order, later ones win.
    #[arg(short = 'W', long = "warn", value_name = "LINT")]
    warn: Vec<String>,
    /// Deny a lint or lint group, turning its warnings into errors
    ///
    /// Lints: `unused_imports`, `unused_variables`, `dead_code`; the `unused`
    /// group names all three. Flags apply in command-line order, later ones win.
    #[arg(short = 'D', long = "deny", value_name = "LINT")]
    deny: Vec<String>,
    /// `-A/-W/-D` overrides in command-line order (later ones win).
    #[arg(skip)]
    lint_overrides: Vec<(LintLevel, String)>,
}

#[derive(Debug, Clone, Copy, ValueEnum, PartialEq, Eq)]
enum CrateType {
    Bin,
    Lib,
}

impl Config {
    /// Parses arguments, keeping `-A/-W/-D` in their command-line order.
    fn parse_from_args<I, T>(args: I) -> Result<Self, clap::Error>
    where
        I: IntoIterator<Item = T>,
        T: Into<std::ffi::OsString> + Clone,
    {
        let matches = Config::command().try_get_matches_from(args)?;
        let mut config = Config::from_arg_matches(&matches)?;
        let mut overrides = Vec::new();
        for (id, level) in [
            ("allow", LintLevel::Allow),
            ("warn", LintLevel::Warn),
            ("deny", LintLevel::Deny),
        ] {
            let (Some(indices), Some(values)) =
                (matches.indices_of(id), matches.get_many::<String>(id))
            else {
                continue;
            };
            overrides.extend(
                indices
                    .zip(values)
                    .map(|(index, name)| (index, level, name.clone())),
            );
        }
        overrides.sort_by_key(|(index, _, _)| *index);
        config.lint_overrides = overrides
            .into_iter()
            .map(|(_, level, name)| (level, name))
            .collect();
        Ok(config)
    }

    fn lint_levels(&self) -> Result<LintLevels, Diagnostics> {
        let mut levels = LintLevels::default();
        for (level, name) in &self.lint_overrides {
            levels.set(name, *level).map_err(diagnostics_from_message)?;
        }
        Ok(levels)
    }

    fn into_compiler_config(self) -> Result<rock_lib::Config, Diagnostics> {
        let config = self;
        // Pass the canonical triple on, so aliases such as `arm64-apple-darwin`
        // name the same target everywhere downstream.
        let target = match &config.target {
            Some(_) => Some(config.resolved_target()?.triple),
            None => None,
        };
        let lint_levels = config.lint_levels()?;
        let entry_file = config.entry_file.ok_or_else(|| {
            diagnostics_from_message("Missing required --entry-file unless --print is used")
        })?;

        let extern_artifacts = config
            .extern_artifact
            .iter()
            .map(|s| parse_name_path(s, "extern-artifact"))
            .collect::<Result<Vec<_>, _>>()?;

        let debug_print = config
            .debug_print
            .map(|s| {
                s.split(',')
                    .map(|item| item.parse::<DebugPrint>())
                    .collect::<Result<Vec<_>, _>>()
            })
            .transpose()
            .map_err(diagnostics_from_message)?
            .unwrap_or_default();

        Ok(rock_lib::Config {
            crate_kind: match config.crate_type {
                CrateType::Bin => CrateKind::Bin,
                CrateType::Lib => CrateKind::Lib,
            },
            lint_levels,
            entry_file,
            output_dir: config.output_dir,
            debug_print,
            meta_files: Vec::new(),
            extern_artifacts,
            source_providers: Vec::new(),
            current_crate_name: config.crate_name,
            opt_level: if config.release { 3 } else { 0 },
            overflow_checks: config.overflow_checks,
            emit_llvm: config.emit_llvm,
            no_link: config.no_link,
            emit_object: config.emit_object,
            no_prelude: config.no_prelude,
            no_std: config.no_std,
            sysroot: config.sysroot,
            target,
        })
    }

    /// The selected target, rejecting unsupported triples up front.
    fn resolved_target(&self) -> Result<rock_lib::target::Target, Diagnostics> {
        rock_lib::target::Target::resolve(self.target.as_deref()).map_err(diagnostics_from_message)
    }
}

fn diagnostics_from_message(message: impl Into<String>) -> Diagnostics {
    let mut diagnostics = Diagnostics::default();
    diagnostics.push(rock_lib::diagnostic::Diagnostic::for_toolchain(
        message.into(),
    ));
    diagnostics
}

fn parse_name_path(input: &str, flag: &str) -> Result<(String, PathBuf), Diagnostics> {
    let Some((name, path)) = input.split_once('=') else {
        return Err(diagnostics_from_message(format!(
            "Invalid --{} format: '{}'. Expected name=path",
            flag, input
        )));
    };
    if name.is_empty() || path.is_empty() {
        return Err(diagnostics_from_message(format!(
            "Invalid --{} format: '{}'. Expected name=path",
            flag, input
        )));
    }

    Ok((name.to_string(), PathBuf::from(path)))
}

#[cfg(test)]
mod tests;
