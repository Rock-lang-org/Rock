use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use super::CrateContext;
use crate::artifact::ProductCrateIdentity;
use crate::diagnostic::{self, Diagnostics};
use crate::Config;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct ExternArtifactStamp {
    name: String,
    canonical_path: PathBuf,
    len: u64,
    modified: Option<SystemTime>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct ExternCacheKey {
    target_triple: String,
    artifacts: Vec<ExternArtifactStamp>,
}

#[derive(Debug, Default)]
struct ExternCacheState {
    entries: HashMap<ExternCacheKey, Arc<CrateContext>>,
    hits: usize,
    misses: usize,
}

/// Thread-safe cache of decoded external `.rkca` artifact contexts keyed by
/// target triple, canonical path, file size, and modification time.
#[derive(Debug, Clone, Default)]
pub struct ExternArtifactCache {
    inner: Arc<Mutex<ExternCacheState>>,
}

impl ExternArtifactCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&self) {
        let mut state = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        state.entries.clear();
    }

    pub fn len(&self) -> usize {
        self.inner
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .entries
            .len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn hits(&self) -> usize {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).hits
    }

    pub fn misses(&self) -> usize {
        self.inner.lock().unwrap_or_else(|e| e.into_inner()).misses
    }

    pub(crate) fn load_or_get(
        &self,
        extern_artifacts: &[(String, PathBuf)],
        project_path: PathBuf,
        target_triple: &str,
    ) -> Result<Arc<CrateContext>, diagnostic::Diagnostic> {
        if extern_artifacts.is_empty() {
            return Ok(Arc::new(CrateContext::new()));
        }

        let cache_key = build_cache_key(extern_artifacts, target_triple);
        if let Some(key) = &cache_key {
            let mut state = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(cached) = state.entries.get(key).cloned() {
                state.hits += 1;
                return Ok(cached);
            }
            state.misses += 1;
        }

        let mut ctx = CrateContext::new();
        load_extern_artifacts(&mut ctx, extern_artifacts, project_path, target_triple)?;
        let shared = Arc::new(ctx);

        if let Some(key) = cache_key {
            let mut state = self.inner.lock().unwrap_or_else(|e| e.into_inner());
            if state.entries.len() >= 16 && !state.entries.contains_key(&key) {
                state.entries.clear();
            }
            state.entries.insert(key, Arc::clone(&shared));
        }

        Ok(shared)
    }
}

fn build_cache_key(
    extern_artifacts: &[(String, PathBuf)],
    target_triple: &str,
) -> Option<ExternCacheKey> {
    let mut artifacts = Vec::with_capacity(extern_artifacts.len());
    for (name, path) in extern_artifacts {
        let canonical_path = dunce::canonicalize(path).ok()?;
        let metadata = std::fs::metadata(&canonical_path).ok()?;
        artifacts.push(ExternArtifactStamp {
            name: name.clone(),
            canonical_path,
            len: metadata.len(),
            modified: metadata.modified().ok(),
        });
    }
    Some(ExternCacheKey {
        target_triple: target_triple.to_string(),
        artifacts,
    })
}

struct PendingExternArtifact {
    name: String,
    path: PathBuf,
    header: crate::artifact::ProductArtifactHeader,
    file: std::fs::File,
    identity: ProductCrateIdentity,
    dependencies: Vec<ProductCrateIdentity>,
}

pub(crate) fn load_extern_artifacts(
    ctx: &mut CrateContext,
    extern_artifacts: &[(String, PathBuf)],
    project_path: PathBuf,
    target_triple: &str,
) -> Result<(), diagnostic::Diagnostic> {
    let mut pending = Vec::new();
    for (name, path) in extern_artifacts {
        let (header, file) = crate::artifact::ProductArtifactHeader::read_open_from_path_bounded(
            path,
        )
        .map_err(|e| {
            diagnostic::Diagnostic::for_artifact(
                format!(
                    "Failed to read external artifact header '{}' from {}: {}",
                    name,
                    path.display(),
                    e
                ),
                path.clone(),
            )
        })?;
        // Objects built for another target cannot link; reject before codegen.
        let artifact_target = header.crate_identity.target_triple.as_deref();
        if artifact_target != Some(target_triple) {
            return Err(diagnostic::Diagnostic::for_artifact(
                format!(
                    "External artifact '{}' was built for target '{}', but this build targets \
                     '{}'; rebuild it for '{}'",
                    name,
                    artifact_target.unwrap_or("<unknown>"),
                    target_triple,
                    target_triple
                ),
                path.clone(),
            ));
        }
        pending.push(PendingExternArtifact {
            name: name.clone(),
            path: path.clone(),
            identity: header.crate_identity.clone(),
            dependencies: header.identity_dependencies.values().cloned().collect(),
            header,
            file,
        });
    }

    let mut loaded_identities: BTreeSet<ProductCrateIdentity> =
        ctx.product_crate_ids.keys().cloned().collect();
    let pending_identities: BTreeSet<ProductCrateIdentity> = pending
        .iter()
        .map(|artifact| artifact.identity.clone())
        .collect();
    for artifact in &pending {
        for dependency in &artifact.dependencies {
            if !loaded_identities.contains(dependency) && !pending_identities.contains(dependency) {
                return Err(diagnostic::Diagnostic::for_artifact(
                    format!(
                        "External artifact '{}' depends on missing external artifact '{}'",
                        artifact.name, dependency.name
                    ),
                    artifact.path.clone(),
                ));
            }
        }
    }

    while !pending.is_empty() {
        let Some(index) = pending.iter().position(|artifact| {
            artifact
                .dependencies
                .iter()
                .all(|dependency| loaded_identities.contains(dependency))
        }) else {
            let names = pending
                .iter()
                .map(|artifact| artifact.name.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            return Err(diagnostic::Diagnostic::for_project(
                format!(
                    "Failed to resolve external artifact load order for: {}",
                    names
                ),
                project_path,
            ));
        };

        let mut artifact = pending.remove(index);
        // Consumers re-intern the types they use; nothing keeps a context here.
        ctx.load_product_artifact_from_open_file_as_with_type_context(
            &artifact.name,
            artifact.path.clone(),
            &artifact.header,
            &mut artifact.file,
            None,
        )
        .map_err(|e| {
            diagnostic::Diagnostic::for_artifact(
                format!(
                    "Failed to load external artifact '{}' from {}: {}",
                    artifact.name,
                    artifact.path.display(),
                    e
                ),
                artifact.path.clone(),
            )
        })?;
        loaded_identities.insert(artifact.identity);
    }

    Ok(())
}

pub(crate) fn validate_extern_artifact_names(
    config: &Config,
    effective_current_crate_name: &str,
) -> Result<(), Diagnostics> {
    let mut seen = std::collections::BTreeSet::new();
    for (name, _) in &config.extern_artifacts {
        if effective_current_crate_name == name {
            let mut diagnostics = Diagnostics::default();
            diagnostics.push(diagnostic::Diagnostic::for_project(
                format!(
                    "External artifact crate name '{}' conflicts with current crate name '{}'",
                    name, name
                ),
                config.entry_file.clone(),
            ));
            return Err(diagnostics);
        }
        if !seen.insert(name.clone()) {
            let mut diagnostics = Diagnostics::default();
            diagnostics.push(diagnostic::Diagnostic::for_project(
                format!("Duplicate external artifact crate name '{}'", name),
                config.entry_file.clone(),
            ));
            return Err(diagnostics);
        }
    }

    Ok(())
}
