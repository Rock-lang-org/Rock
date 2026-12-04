use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex as StdMutex};

use rock_lib::diagnostic::{Diagnostic as RockDiagnostic, Diagnostics};
use rock_lib::{ExternArtifactCache, SourceProvider};
use tokio::sync::{Mutex, OwnedMutexGuard, RwLock};
use tokio::task::JoinHandle;
use tower_lsp::jsonrpc::Result;
use tower_lsp::lsp_types::*;
use tower_lsp::{Client, LanguageServer};

use crate::cli::Settings;
use crate::diagnostics::type_hints_to_lsp;
use crate::position::{byte_offset, span_range};
use crate::state::{analysis_config, source_in_scope, AnalysisResult, Document, State};

pub(crate) struct Backend {
    worker: Arc<RefreshWorker>,
    pub(crate) state: Arc<RwLock<State>>,
    refresh_task: StdMutex<ScheduledRefresh>,
}

#[derive(Default)]
struct ScheduledRefresh {
    revision: u64,
    task: Option<JoinHandle<()>>,
}

struct RefreshWorker {
    client: Client,
    settings: Settings,
    state: Arc<RwLock<State>>,
    extern_cache: ExternArtifactCache,
    refresh_lock: Arc<Mutex<()>>,
    inlay_hint_refresh: AtomicBool,
}

impl Backend {
    pub(crate) fn new(client: Client, settings: Settings) -> Self {
        let state = Arc::new(RwLock::new(State::default()));
        let worker = Arc::new(RefreshWorker {
            client,
            settings,
            state: Arc::clone(&state),
            extern_cache: ExternArtifactCache::new(),
            refresh_lock: Arc::new(Mutex::new(())),
            inlay_hint_refresh: AtomicBool::new(false),
        });
        Self {
            worker,
            state,
            refresh_task: StdMutex::default(),
        }
    }

    fn abort_refresh_task(&self) -> Option<JoinHandle<()>> {
        let mut guard = self
            .refresh_task
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let previous = guard.task.take();
        if let Some(handle) = &previous {
            handle.abort();
        }
        previous
    }

    pub(crate) fn schedule_refresh(&self, revision: u64) {
        let worker = Arc::clone(&self.worker);
        let mut guard = self
            .refresh_task
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if revision <= guard.revision {
            return;
        }
        guard.revision = revision;
        if let Some(previous) = guard.task.take() {
            previous.abort();
        }
        guard.task = Some(tokio::spawn(async move {
            worker.refresh(revision).await;
        }));
    }

    #[cfg(test)]
    pub(crate) async fn flush_refresh(&self) {
        let handle = self
            .refresh_task
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .task
            .take();
        if let Some(handle) = handle {
            let _ = handle.await;
        }
    }
}

impl RefreshWorker {
    async fn refresh(&self, revision: u64) {
        tokio::time::sleep(std::time::Duration::from_millis(75)).await;
        let lock = Arc::new(Arc::clone(&self.refresh_lock).lock_owned().await);
        let (pending, providers) = {
            let state = self.state.read().await;
            if state.overlay_revision != revision {
                return;
            }
            let providers = state
                .documents
                .iter()
                .filter_map(|(uri, document)| {
                    uri.to_file_path().ok().map(|path| SourceProvider::Virtual {
                        path,
                        text: document.text.clone(),
                    })
                })
                .collect::<Vec<_>>();
            (state.pending.clone(), providers)
        };
        let mut analyses = Vec::new();
        for (uri, dirty_revision) in pending {
            if self.state.read().await.overlay_revision != revision {
                break;
            }
            self.refresh_document(uri, dirty_revision, &providers, &mut analyses, &lock)
                .await;
        }
        drop(lock);
        if self.inlay_hint_refresh.load(Ordering::Relaxed)
            && self.state.read().await.overlay_revision == revision
        {
            let _ = self.client.inlay_hint_refresh().await;
        }
    }

    async fn refresh_document(
        &self,
        uri: Url,
        revision: u64,
        providers: &[SourceProvider],
        analyses: &mut Vec<(rock_workspace::project::AnalysisProject, AnalysisResult)>,
        lock: &Arc<OwnedMutexGuard<()>>,
    ) {
        let Ok(path) = uri.to_file_path() else {
            return;
        };
        let project_root = rock_workspace::project::find_project_root(&path);
        let project_key = project_root
            .as_ref()
            .map(|root| (root.clone(), path.clone()));
        let cached_project = {
            let state = self.state.read().await;
            if state.pending.get(&uri) != Some(&revision) {
                return;
            }
            project_key
                .as_ref()
                .and_then(|key| state.projects.get(key))
                .cloned()
        };
        let project = match (cached_project, project_root) {
            (Some(project), _) => Ok(Some(project)),
            (None, Some(root)) => {
                let path = path.clone();
                let target = self.settings.target.clone();
                blocking(lock, move || {
                    rock_workspace::project::resolve_analysis_project_for_source(
                        &root,
                        &path,
                        target.as_deref(),
                    )
                    .map(Some)
                    .map_err(|error| Diagnostics(vec![RockDiagnostic::for_project(error, root)]))
                })
                .await
            }
            (None, None) => Ok(None),
        };
        let (analysis, resolved_project) = match project {
            Ok(project) => (
                analyze_target(
                    path,
                    providers,
                    &self.settings,
                    &self.extern_cache,
                    project.as_ref(),
                    analyses,
                    lock,
                )
                .await,
                project,
            ),
            Err(diagnostics) => (Err(diagnostics), None),
        };

        let mut state = self.state.write().await;
        if state.pending.get(&uri) != Some(&revision) {
            return;
        }
        state.pending.remove(&uri);

        let entry = resolved_project
            .as_ref()
            .map(|project| project.entry_file.clone())
            .or_else(|| uri.to_file_path().ok());
        if let (Some(key), Some(project)) = (project_key, resolved_project) {
            state.projects.insert(key, project);
        }

        let diagnostics = match analysis {
            Ok(analysis) => {
                state
                    .analyses
                    .insert(uri.clone(), (true, Arc::clone(&analysis)));
                analysis.warnings.clone()
            }
            Err(diagnostics) => {
                // Keep the last successful snapshot so a temporary edit error does not
                // disable hover and signature help across the whole document.
                diagnostics
            }
        };
        let Some(entry) = entry else {
            return;
        };
        let updates = state.diagnostic_updates(&entry, &uri, &diagnostics);
        drop(state);
        for (uri, version, diagnostics) in updates {
            self.client
                .publish_diagnostics(uri, diagnostics, Some(version))
                .await;
        }
    }
}

pub(crate) async fn blocking<T: Send + 'static>(
    lock: &Arc<OwnedMutexGuard<()>>,
    work: impl FnOnce() -> std::result::Result<T, Diagnostics> + Send + 'static,
) -> std::result::Result<T, Diagnostics> {
    // Aborting the async refresh does not cancel a running blocking closure.
    let guard = Arc::clone(lock);
    tokio::task::spawn_blocking(move || {
        let _guard = guard;
        work()
    })
    .await
    .map_err(|error| {
        Diagnostics(vec![RockDiagnostic::for_internal(format!(
            "language analysis task failed: {error}"
        ))])
    })?
}

async fn analyze_target(
    path: PathBuf,
    providers: &[SourceProvider],
    settings: &Settings,
    extern_cache: &ExternArtifactCache,
    project: Option<&rock_workspace::project::AnalysisProject>,
    analyses: &mut Vec<(rock_workspace::project::AnalysisProject, AnalysisResult)>,
    lock: &Arc<OwnedMutexGuard<()>>,
) -> AnalysisResult {
    if let Some(project) = project {
        if let Some((_, analysis)) = analyses.iter().find(|(target, _)| target == project) {
            return analysis.clone();
        }
    }
    let source_root = project
        .map_or(path.as_path(), |project| &project.entry_file)
        .parent();
    let providers = providers
        .iter()
        .filter(|provider| match provider {
            SourceProvider::Virtual { path, .. } => {
                source_root.is_none_or(|root| source_in_scope(path, root))
            }
            SourceProvider::Artifact { .. } => true,
        })
        .cloned()
        .collect();
    let config = analysis_config(path, providers, settings, project);
    let extern_cache = extern_cache.clone();
    let analysis = blocking(lock, move || {
        rock_lib::analyze_with_extern_cache(&config, &extern_cache).map(Arc::new)
    })
    .await;
    if let Some(project) = project {
        analyses.push((project.clone(), analysis.clone()));
    }
    analysis
}

#[tower_lsp::async_trait]
impl LanguageServer for Backend {
    async fn initialize(&self, params: InitializeParams) -> Result<InitializeResult> {
        self.worker.inlay_hint_refresh.store(
            params
                .capabilities
                .workspace
                .and_then(|workspace| workspace.inlay_hint)
                .and_then(|hints| hints.refresh_support)
                .unwrap_or(false),
            Ordering::Relaxed,
        );
        Ok(InitializeResult {
            capabilities: ServerCapabilities {
                text_document_sync: Some(TextDocumentSyncCapability::Kind(
                    TextDocumentSyncKind::FULL,
                )),
                hover_provider: Some(HoverProviderCapability::Simple(true)),
                inlay_hint_provider: Some(OneOf::Left(true)),
                signature_help_provider: Some(SignatureHelpOptions {
                    trigger_characters: Some(vec![",".to_string()]),
                    retrigger_characters: None,
                    work_done_progress_options: WorkDoneProgressOptions::default(),
                }),
                ..ServerCapabilities::default()
            },
            server_info: Some(ServerInfo {
                name: "rock-lsp".to_string(),
                version: Some(env!("CARGO_PKG_VERSION").to_string()),
            }),
        })
    }

    async fn initialized(&self, _: InitializedParams) {
        self.worker
            .client
            .log_message(MessageType::INFO, "Rock language server initialized")
            .await;
    }

    async fn shutdown(&self) -> Result<()> {
        self.abort_refresh_task();
        Ok(())
    }

    async fn did_open(&self, params: DidOpenTextDocumentParams) {
        let document = params.text_document;
        let mut state = self.state.write().await;
        state.documents.insert(
            document.uri.clone(),
            Document {
                version: document.version,
                text: document.text,
            },
        );
        let revision = state.invalidate_analyses(&document.uri, None);
        drop(state);
        self.schedule_refresh(revision);
    }

    async fn did_change(&self, params: DidChangeTextDocumentParams) {
        let Some(change) = params.content_changes.into_iter().last() else {
            return;
        };
        let uri = params.text_document.uri;
        let mut state = self.state.write().await;
        state.documents.insert(
            uri.clone(),
            Document {
                version: params.text_document.version,
                text: change.text,
            },
        );
        let revision = state.invalidate_analyses(&uri, None);
        drop(state);
        self.schedule_refresh(revision);
    }

    async fn did_save(&self, params: DidSaveTextDocumentParams) {
        let uri = params.text_document.uri;
        let root = uri
            .to_file_path()
            .ok()
            .and_then(|path| rock_workspace::project::find_project_root(&path));
        let mut state = self.state.write().await;
        let revision = state.invalidate_analyses(&uri, root.as_deref());
        if let Some(root) = root {
            state
                .projects
                .retain(|(project_root, _), _| project_root != &root);
        }
        drop(state);
        self.schedule_refresh(revision);
    }

    async fn did_close(&self, params: DidCloseTextDocumentParams) {
        let uri = params.text_document.uri;
        self.abort_refresh_task();
        let mut state = self.state.write().await;
        state.documents.remove(&uri);
        state.analyses.remove(&uri);
        state.pending.remove(&uri);
        let updates = state.close_diagnostic_document(&uri);
        let revision = state.invalidate_analyses(&uri, None);
        drop(state);
        self.worker
            .client
            .publish_diagnostics(uri.clone(), Vec::new(), None)
            .await;
        for (uri, version, diagnostics) in updates {
            self.worker
                .client
                .publish_diagnostics(uri, diagnostics, Some(version))
                .await;
        }
        self.schedule_refresh(revision);
    }

    async fn hover(&self, params: HoverParams) -> Result<Option<Hover>> {
        let position = params.text_document_position_params.position;
        let uri = params.text_document_position_params.text_document.uri;
        let state = self.state.read().await;
        let Some(document) = state.documents.get(&uri) else {
            return Ok(None);
        };
        let Some((_, analysis)) = state.analyses.get(&uri) else {
            return Ok(None);
        };
        let Ok(path) = uri.to_file_path() else {
            return Ok(None);
        };
        let Some(offset) = byte_offset(&document.text, position) else {
            return Ok(None);
        };
        let Some(info) = analysis.hover(&path, offset) else {
            return Ok(None);
        };

        Ok(Some(Hover {
            contents: HoverContents::Markup(MarkupContent {
                kind: MarkupKind::Markdown,
                value: format!("```rock\n{}\n```", info.contents),
            }),
            range: Some(span_range(&info.span, &document.text)),
        }))
    }

    async fn inlay_hint(&self, params: InlayHintParams) -> Result<Option<Vec<InlayHint>>> {
        let uri = params.text_document.uri;
        let state = self.state.read().await;
        let (Some(document), Some((true, analysis)), Ok(path)) = (
            state.documents.get(&uri),
            state.analyses.get(&uri),
            uri.to_file_path(),
        ) else {
            return Ok(None);
        };
        Ok(Some(type_hints_to_lsp(
            analysis,
            &path,
            &document.text,
            params.range,
        )))
    }

    async fn signature_help(&self, params: SignatureHelpParams) -> Result<Option<SignatureHelp>> {
        let position = params.text_document_position_params.position;
        let uri = params.text_document_position_params.text_document.uri;
        let state = self.state.read().await;
        let Some(document) = state.documents.get(&uri) else {
            return Ok(None);
        };
        let Some((_, analysis)) = state.analyses.get(&uri) else {
            return Ok(None);
        };
        let Ok(path) = uri.to_file_path() else {
            return Ok(None);
        };
        let Some(offset) = byte_offset(&document.text, position) else {
            return Ok(None);
        };
        let Some(info) = analysis.signature(&path, offset) else {
            return Ok(None);
        };

        Ok(Some(SignatureHelp {
            signatures: vec![SignatureInformation {
                label: info.label,
                documentation: None,
                parameters: Some(
                    info.parameters
                        .into_iter()
                        .map(|parameter| ParameterInformation {
                            label: ParameterLabel::Simple(parameter),
                            documentation: None,
                        })
                        .collect(),
                ),
                active_parameter: Some(info.active_parameter as u32),
            }],
            active_signature: Some(0),
            active_parameter: Some(info.active_parameter as u32),
        }))
    }
}
