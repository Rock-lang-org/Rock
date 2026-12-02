use std::path::PathBuf;
use std::time::Duration;

use crate::lint::LintLevels;
use crate::target::Target;

pub const DEFAULT_PROC_MACRO_TIMEOUT: Duration = Duration::from_secs(10);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DebugPrint {
    Ast,
    AstFull,
    Expanded,
    Tokens,
    Hir,
    Mir,
    Llvm,
}

impl std::str::FromStr for DebugPrint {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "ast" => Ok(DebugPrint::Ast),
            "ast-full" => Ok(DebugPrint::AstFull),
            "expanded" => Ok(DebugPrint::Expanded),
            "tokens" => Ok(DebugPrint::Tokens),
            "hir" => Ok(DebugPrint::Hir),
            "mir" => Ok(DebugPrint::Mir),
            "llvm" => Ok(DebugPrint::Llvm),
            _ => Err(format!(
                "Unknown debug print: {}\nValid options are: ast, ast-full, expanded, tokens, hir, mir, llvm",
                s
            )),
        }
    }
}

/// What the crate is built as; decides which items are roots for
/// reachability (a bin's exports are crate-internal only).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum CrateKind {
    #[default]
    Bin,
    Lib,
}

#[derive(Debug, Default, Clone)]
pub struct Config {
    pub crate_kind: CrateKind,
    pub lint_levels: LintLevels,
    pub entry_file: PathBuf,
    pub output_dir: PathBuf,
    pub debug_print: Vec<DebugPrint>,
    pub extern_artifacts: Vec<(String, PathBuf)>, // External product artifacts: name=path
    pub source_providers: Vec<SourceProvider>,    // Explicit non-filesystem source inputs
    pub current_crate_name: Option<String>,
    pub opt_level: u8, // 0-3
    /// None selects development checks / release wrapping.
    pub overflow_checks: Option<bool>,
    pub emit_llvm: bool,
    pub no_link: bool,
    pub emit_object: Option<PathBuf>,
    pub no_prelude: bool, // Don't inject std prelude
    /// Target triple; `None` builds for the host.
    pub target: Option<String>,
    /// Per-invocation proc-macro timeout; `None` uses [`DEFAULT_PROC_MACRO_TIMEOUT`].
    pub proc_macro_timeout: Option<Duration>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceProvider {
    Virtual {
        path: PathBuf,
        text: String,
    },
    Artifact {
        path: PathBuf,
        artifact_path: PathBuf,
        text: String,
    },
}

impl Config {
    pub fn has_debug_print(&self, name: DebugPrint) -> bool {
        self.debug_print.contains(&name)
    }

    /// Whether `~OverflowChecks!` reads true in bodies this compilation
    /// generates code for, including bodies shipped by dependencies.
    pub fn overflow_checks_enabled(&self) -> bool {
        self.overflow_checks.unwrap_or(self.opt_level == 0)
    }

    /// The resolved compilation target: the explicit triple, else the host.
    /// Unsupported triples and hosts are errors, never a silent fallback.
    pub fn target(&self) -> Result<Target, String> {
        Target::resolve(self.target.as_deref())
    }

    pub fn effective_proc_macro_timeout(&self) -> Duration {
        self.proc_macro_timeout
            .unwrap_or(DEFAULT_PROC_MACRO_TIMEOUT)
    }
}
