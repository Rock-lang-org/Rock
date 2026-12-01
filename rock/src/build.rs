use std::{
    fs,
    path::{Path, PathBuf},
    time::Instant,
};

use rock_shared::manifest::CrateTarget;

use crate::{
    artifact::{collect_root_artifacts, ensure_artifact, ArtifactBuildState},
    compile::output_executable_path,
    package::{BuildProfile, Package},
    progress,
    rockc::{build_root_invocation, check_root_invocation, resolve_rockc_path, run_invocation},
};

#[derive(Debug, Default)]
pub(crate) struct BuildProducts {
    pub(crate) library: Option<PathBuf>,
    pub(crate) binaries: Vec<BinaryProduct>,
}

#[derive(Debug)]
pub(crate) struct BinaryProduct {
    pub(crate) name: String,
    pub(crate) path: PathBuf,
}

impl BuildProducts {
    pub(crate) fn paths(&self) -> impl Iterator<Item = &PathBuf> {
        self.library
            .iter()
            .chain(self.binaries.iter().map(|binary| &binary.path))
    }
}

/// Builds every target of the project for `target_triple`, or for the host
/// when it is `None`. Foreign-target outputs go under `build/<triple>/`.
pub(crate) fn build_project_for_target(
    project_root: &Path,
    profile: BuildProfile,
    lint_args: Vec<String>,
    target_triple: Option<String>,
) -> Result<BuildProducts, String> {
    let package = load_project(project_root, profile, lint_args, target_triple)?;
    let binaries = package.manifest.binaries().cloned().collect::<Vec<_>>();
    build_targets(package, binaries)
}

fn load_project(
    project_root: &Path,
    profile: BuildProfile,
    lint_args: Vec<String>,
    target_triple: Option<String>,
) -> Result<Package, String> {
    let mut package = Package::load(project_root.to_path_buf())?;
    package.profile = profile;
    package.lint_args = lint_args;
    // Store the canonical triple: it names the build directory and the
    // sysroot std component.
    package.target_triple = target_triple
        .map(|triple| rock_shared::target::Target::parse(&triple).map(|target| target.triple))
        .transpose()?;
    Ok(package)
}

pub(crate) fn check_project(
    project_root: &Path,
    profile: BuildProfile,
    lint_args: Vec<String>,
    target_triple: Option<String>,
) -> Result<(), String> {
    let started = Instant::now();
    let mut package = load_project(project_root, profile, lint_args, target_triple)?;
    let mut targets: Vec<_> = package.manifest.binaries().cloned().collect();
    let library = package.manifest.library().cloned();
    let mut state =
        ArtifactBuildState::for_targets(&package, targets.len() + usize::from(library.is_some()))?;
    let mut artifacts = collect_root_artifacts(&package, &mut state)?;
    if let Some(library) = library {
        if targets.is_empty() {
            targets.push(library);
        } else {
            // Each binary imports its sibling library as a dependency.
            artifacts.push(crate::rockc::ExternArtifact {
                name: package.manifest.crate_.name.clone(),
                path: ensure_artifact(&package.root_dir, &mut state)?,
            });
        }
    }
    for target in targets {
        package.target = target;
        progress::compiling(&package);
        run_invocation(
            check_root_invocation(resolve_rockc_path()?, &package, &artifacts),
            &package,
            Some(&state.progress),
            &format!("checking {}", package.entry_file().display()),
        )?;
        state.progress.complete();
    }
    progress::finished(profile, started.elapsed(), &state.progress);
    Ok(())
}

fn build_targets(
    mut package: Package,
    binaries: Vec<CrateTarget>,
) -> Result<BuildProducts, String> {
    let started = Instant::now();
    let has_library = package.manifest.library().is_some();
    let mut state =
        ArtifactBuildState::for_targets(&package, usize::from(has_library) + binaries.len())?;
    let mut products = BuildProducts::default();
    if has_library {
        products.library = Some(ensure_artifact(&package.root_dir, &mut state)?);
    }
    if !binaries.is_empty() {
        let mut artifacts = collect_root_artifacts(&package, &mut state)?;
        if let Some(library) = &products.library {
            artifacts.push(crate::rockc::ExternArtifact {
                name: package.manifest.crate_.name.clone(),
                path: library.clone(),
            });
        }
        for target in binaries {
            let CrateTarget::Bin { name, .. } = &target else {
                continue;
            };
            let name = name.clone();
            package.target = target;
            let output_dir = package.binary_build_dir();
            fs::create_dir_all(&output_dir).map_err(|e| {
                format!(
                    "Failed to create build directory {}: {}",
                    output_dir.display(),
                    e
                )
            })?;
            let invocation = build_root_invocation(resolve_rockc_path()?, &package, &artifacts);
            progress::compiling(&package);
            run_invocation(
                invocation,
                &package,
                Some(&state.progress),
                &format!(
                    "root executable for crate '{}' (binary '{}')",
                    package.manifest.crate_.name, name
                ),
            )?;
            // rockc names its executable after the entry file. Isolate intermediate
            // products per target, then publish under the manifest's binary name.
            let emitted = output_executable_path(
                &output_dir,
                &package.entry_file(),
                package.target()?.exe_suffix(),
            );
            let path = package.executable_path(&name)?;
            fs::rename(&emitted, &path).map_err(|e| {
                format!(
                    "Failed to publish binary '{}' at {}: {}",
                    name,
                    path.display(),
                    e
                )
            })?;
            products.binaries.push(BinaryProduct { name, path });
            state.progress.complete();
        }
    }
    progress::finished(package.profile, started.elapsed(), &state.progress);
    Ok(products)
}

pub(crate) fn run_project(
    project_root: &Path,
    profile: BuildProfile,
    lint_args: Vec<String>,
    args: &[String],
    binary: Option<&str>,
) -> Result<i32, String> {
    let mut package = Package::load(project_root.to_path_buf())?;
    package.profile = profile;
    package.lint_args = lint_args;
    let binaries = package.manifest.binaries().cloned().collect::<Vec<_>>();
    let selected = if let Some(name) = binary {
        let target = binaries.iter().find(|target| matches!(target, CrateTarget::Bin { name: candidate, .. } if candidate == name))
            .ok_or_else(|| format!("No binary named '{}' in package '{}'", name, package.manifest.crate_.name))?;
        Some(target.clone())
    } else if binaries.len() > 1 {
        let names = binaries
            .iter()
            .filter_map(|target| match target {
                CrateTarget::Bin { name, .. } => Some(name.as_str()),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join(", ");
        return Err(format!(
            "Multiple binaries are available: {}. Select one with `rock run --bin <name>`",
            names
        ));
    } else {
        binaries.into_iter().next()
    };
    let crate_name = package.manifest.crate_.name.clone();
    let products = build_targets(package, selected.into_iter().collect())?;
    let Some(executable) = products.binaries.first() else {
        println!(
            "Crate '{}' is a library; there is no binary to execute.",
            crate_name
        );
        return Ok(0);
    };
    let status = std::process::Command::new(&executable.path)
        .args(args)
        .status()
        .map_err(|e| {
            format!(
                "Failed to run binary '{}' at {}: {}",
                executable.name,
                executable.path.display(),
                e
            )
        })?;

    Ok(status.code().unwrap_or(1))
}
