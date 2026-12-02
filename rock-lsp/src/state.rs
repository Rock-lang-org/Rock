use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use rock_lib::analysis::Analysis;
use rock_lib::diagnostic::Diagnostics;
use rock_lib::{Config, SourceProvider};
use tower_lsp::lsp_types::{Diagnostic, Url};

use crate::cli::Settings;
use crate::diagnostics::diagnostic_to_lsp;

pub(crate) type AnalysisResult = std::result::Result<Arc<Analysis>, Diagnostics>;

#[derive(Debug, Clone)]
pub(crate) struct Document {
    pub(crate) version: i32,
    pub(crate) text: String,
}

#[derive(Default)]
pub(crate) struct State {
    pub(crate) documents: HashMap<Url, Document>,
    pub(crate) analyses: HashMap<Url, (bool, Arc<Analysis>)>,
    pub(crate) pending: HashMap<Url, u64>,
    pub(crate) overlay_revision: u64,
    pub(crate) projects: HashMap<(PathBuf, PathBuf), rock_workspace::project::AnalysisProject>,
    diagnostic_entries: HashMap<Url, BTreeMap<PathBuf, Vec<Diagnostic>>>,
    diagnostic_targets: HashMap<Url, PathBuf>,
}

impl State {
    pub(crate) fn invalidate_analyses(&mut self, changed: &Url, saved_root: Option<&Path>) -> u64 {
        self.overlay_revision += 1;
        let Ok(changed) = changed.to_file_path() else {
            return self.overlay_revision;
        };
        for uri in self.documents.keys() {
            let Ok(path) = uri.to_file_path() else {
                continue;
            };
            let root = rock_workspace::project::find_project_root(&path);
            let project = root
                .as_ref()
                .and_then(|root| self.projects.get(&(root.clone(), path.clone())));
            // Modules resolve beside the entry file or in its descendants.
            // Until target resolution succeeds, conservatively use the project root.
            let source_root = project
                .and_then(|project| project.entry_file.parent())
                .or(root.as_deref())
                .or_else(|| path.parent());
            if changed == path
                || source_root.is_some_and(|root| source_in_scope(&changed, root))
                || saved_root.is_some_and(|saved| root.as_deref() == Some(saved))
            {
                self.pending.insert(uri.clone(), self.overlay_revision);
                if let Some((current, _)) = self.analyses.get_mut(uri) {
                    *current = false;
                }
            }
        }
        self.overlay_revision
    }

    pub(crate) fn diagnostic_updates(
        &mut self,
        entry: &Path,
        trigger: &Url,
        diagnostics: &Diagnostics,
    ) -> Vec<(Url, i32, Vec<Diagnostic>)> {
        let previous = self
            .diagnostic_targets
            .insert(trigger.clone(), entry.to_path_buf());
        if let Some(previous) = previous.filter(|previous| previous != entry) {
            let retired = self.retire_diagnostic_target(&previous);
            let mut updates = self.update_target_diagnostics(entry, trigger, diagnostics);
            for update in retired {
                if !updates.iter().any(|current| current.0 == update.0) {
                    updates.push(update);
                }
            }
            return updates;
        }
        self.update_target_diagnostics(entry, trigger, diagnostics)
    }

    pub(crate) fn close_diagnostic_document(
        &mut self,
        uri: &Url,
    ) -> Vec<(Url, i32, Vec<Diagnostic>)> {
        self.diagnostic_entries.remove(uri);
        self.diagnostic_targets
            .remove(uri)
            .map_or_else(Vec::new, |entry| self.retire_diagnostic_target(&entry))
    }

    fn retire_diagnostic_target(&mut self, entry: &Path) -> Vec<(Url, i32, Vec<Diagnostic>)> {
        if self
            .diagnostic_targets
            .values()
            .any(|active| active == entry)
        {
            return Vec::new();
        }
        self.diagnostic_entries
            .iter_mut()
            .filter_map(|(uri, by_target)| {
                by_target.remove(entry)?;
                let document = self.documents.get(uri)?;
                Some((
                    uri.clone(),
                    document.version,
                    Self::merge_diagnostics(by_target),
                ))
            })
            .collect()
    }

    fn merge_diagnostics(by_target: &BTreeMap<PathBuf, Vec<Diagnostic>>) -> Vec<Diagnostic> {
        let mut merged = Vec::new();
        for diagnostic in by_target.values().flatten() {
            if !merged.contains(diagnostic) {
                merged.push(diagnostic.clone());
            }
        }
        merged
    }

    fn update_target_diagnostics(
        &mut self,
        entry: &Path,
        trigger: &Url,
        diagnostics: &Diagnostics,
    ) -> Vec<(Url, i32, Vec<Diagnostic>)> {
        let mut updates = Vec::new();
        for (uri, document) in &self.documents {
            let converted = diagnostics
                .0
                .iter()
                .filter_map(|diagnostic| diagnostic_to_lsp(diagnostic, uri, &document.text))
                .collect::<Vec<_>>();
            let by_target = self.diagnostic_entries.entry(uri.clone()).or_default();
            if converted.is_empty() {
                if by_target.remove(entry).is_none() && uri != trigger {
                    continue;
                }
            } else {
                by_target.insert(entry.to_path_buf(), converted);
            }
            updates.push((
                uri.clone(),
                document.version,
                Self::merge_diagnostics(by_target),
            ));
        }
        updates
    }
}

pub(crate) fn source_in_scope(path: &Path, source_root: &Path) -> bool {
    path.starts_with(source_root)
        || dunce::canonicalize(path).is_ok_and(|path| path.starts_with(source_root))
}

pub(crate) fn analysis_config(
    source_path: PathBuf,
    providers: Vec<SourceProvider>,
    settings: &Settings,
    project: Option<&rock_workspace::project::AnalysisProject>,
) -> Config {
    let mut artifacts = BTreeMap::new();
    if let Some(project) = project {
        artifacts.extend(project.extern_artifacts.iter().cloned());
    }
    artifacts.extend(settings.extern_artifacts.iter().cloned());
    let has_std = artifacts.contains_key("std");

    Config {
        entry_file: project
            .map(|project| project.entry_file.clone())
            .unwrap_or(source_path),
        source_providers: providers,
        extern_artifacts: artifacts.into_iter().collect(),
        current_crate_name: project.and_then(|project| project.current_crate_name.clone()),
        crate_kind: if project.is_some_and(|project| project.current_crate_name.is_some()) {
            rock_lib::CrateKind::Lib
        } else {
            rock_lib::CrateKind::Bin
        },
        no_prelude: settings.no_prelude
            || project
                .map(|project| project.no_prelude)
                .unwrap_or(!has_std),
        target: settings.target.clone(),
        ..Config::default()
    }
}
