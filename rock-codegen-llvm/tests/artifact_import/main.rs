use std::fs;
use std::io::Read;
#[cfg(unix)]
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use rock_lib::crate_system::CrateContext;
use rock_lib::hir::{
    AcceptedHirExpr, AcceptedHirFunction, HirExprKindFor as HirExprKind, HirSelectedMethodTarget,
    HirStmtFor as HirStmt,
};
use rock_lib::ids::{CrateId, DefId, LocalDefId};
use rock_lib::artifact::{CompilerProducts, ProductDefId, ProductLanguageItems};
use rock_lib::types::Type;
use rock_lib::Config;

#[path = "../support/std_cache_key.rs"]
mod std_cache_key;
use std_cache_key::{std_cache_compiler_stamp, std_cache_key};

mod const_items;
mod generic_bodies;
mod harness;
mod inline_bodies;
mod language_items;
mod link_symbols;
mod providers;
mod source_free;
mod std_artifact;
mod support;
mod trait_defaults;

use support::*;
