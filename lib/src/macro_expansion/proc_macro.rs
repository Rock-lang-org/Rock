use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use bincode::Options;
use serde::{Deserialize, Serialize};

use crate::diagnostic::{Diagnostic, DiagnosticCode, Diagnostics};
use crate::lexer::{Span, Token};

pub const PROC_MACRO_PROTOCOL_VERSION: u32 = 2;
pub const MAX_PROC_MACRO_MESSAGE_BYTES: u64 = 1024 * 1024;
const SHUTDOWN_GRACE_PERIOD: Duration = Duration::from_millis(50);

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProcMacroKind {
    FunctionLike,
    AttributeLike,
    DeriveLike,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProcMacroInputShape {
    TokenStream,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProcMacroCapability {
    Stdio,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcMacroExport {
    pub name: String,
    pub identity: String,
    pub kind: ProcMacroKind,
    pub input_shape: ProcMacroInputShape,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcMacroArtifact {
    pub artifact_format_version: u32,
    pub crate_identity: String,
    pub protocol_version: u32,
    pub host_triple: String,
    pub executable: PathBuf,
    pub capabilities: Vec<ProcMacroCapability>,
    pub exports: Vec<ProcMacroExport>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcMacroRequest {
    pub protocol_version: u32,
    pub compiler_version: String,
    pub macro_name: String,
    pub macro_identity: String,
    pub source_module: Option<String>,
    pub expansion_id: Option<u32>,
    pub input: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProcMacroResponse {
    Expand { output: Vec<u8> },
    Diagnostics { messages: Vec<String> },
}

impl ProcMacroResponse {
    pub fn into_diagnostics_at(self, macro_name: &str, span: Span) -> Diagnostics {
        let mut diagnostics = Diagnostics::default();
        match self {
            ProcMacroResponse::Expand { .. } => {}
            ProcMacroResponse::Diagnostics { messages } => {
                for message in messages {
                    diagnostics.push(
                        Diagnostic::new(
                            format!("Proc macro '{}' failed: {}", macro_name, message),
                            span.clone(),
                        )
                        .with_code(DiagnosticCode::Macro),
                    );
                }
            }
        }
        diagnostics
    }
}

pub fn encode_request(request: &ProcMacroRequest) -> Result<Vec<u8>, bincode::Error> {
    bincode::DefaultOptions::new()
        .with_limit(MAX_PROC_MACRO_MESSAGE_BYTES)
        .serialize(request)
}

pub fn decode_request(bytes: &[u8]) -> Result<ProcMacroRequest, bincode::Error> {
    bincode::DefaultOptions::new()
        .with_limit(MAX_PROC_MACRO_MESSAGE_BYTES)
        .deserialize(bytes)
}

pub fn encode_response(response: &ProcMacroResponse) -> Result<Vec<u8>, bincode::Error> {
    bincode::DefaultOptions::new()
        .with_limit(MAX_PROC_MACRO_MESSAGE_BYTES)
        .serialize(response)
}

pub fn decode_response(bytes: &[u8]) -> Result<ProcMacroResponse, bincode::Error> {
    bincode::DefaultOptions::new()
        .with_limit(MAX_PROC_MACRO_MESSAGE_BYTES)
        .deserialize(bytes)
}

pub fn encode_tokens(tokens: &[Token]) -> Result<Vec<u8>, bincode::Error> {
    bincode::DefaultOptions::new()
        .with_limit(MAX_PROC_MACRO_MESSAGE_BYTES)
        .serialize(tokens)
}

pub fn decode_tokens(bytes: &[u8]) -> Result<Vec<Token>, bincode::Error> {
    bincode::DefaultOptions::new()
        .with_limit(MAX_PROC_MACRO_MESSAGE_BYTES)
        .deserialize(bytes)
}

pub fn write_framed_message(mut writer: impl Write, payload: &[u8]) -> Result<(), String> {
    let len = u32::try_from(payload.len())
        .map_err(|_| "proc macro message exceeds maximum frame length".to_string())?;
    if u64::from(len) > MAX_PROC_MACRO_MESSAGE_BYTES {
        return Err(format!(
            "exceeded maximum proc macro message size of {} bytes",
            MAX_PROC_MACRO_MESSAGE_BYTES
        ));
    }
    writer
        .write_all(&len.to_le_bytes())
        .map_err(|err| err.to_string())?;
    writer.write_all(payload).map_err(|err| err.to_string())?;
    writer.flush().map_err(|err| err.to_string())
}

pub fn read_framed_message(mut reader: impl Read, limit: u64) -> Result<Option<Vec<u8>>, String> {
    let mut len_buf = [0u8; 4];
    let mut read = 0usize;
    while read < len_buf.len() {
        match reader.read(&mut len_buf[read..]) {
            Ok(0) if read == 0 => return Ok(None),
            Ok(0) => {
                return Err("unexpected EOF while reading proc macro message header".to_string());
            }
            Ok(bytes_read) => read += bytes_read,
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(err) => return Err(err.to_string()),
        }
    }

    let len = u64::from(u32::from_le_bytes(len_buf));
    if len > limit {
        return Err(format!(
            "exceeded maximum proc macro message size of {} bytes",
            limit
        ));
    }

    let mut payload = vec![0u8; len as usize];
    let mut filled = 0usize;
    while filled < payload.len() {
        match reader.read(&mut payload[filled..]) {
            Ok(0) => {
                return Err("unexpected EOF while reading proc macro message payload".to_string());
            }
            Ok(bytes_read) => filled += bytes_read,
            Err(err) if err.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(err) => return Err(err.to_string()),
        }
    }

    Ok(Some(payload))
}

#[cfg(test)]
fn read_limited_to_end(mut reader: impl Read, limit: u64) -> Result<Vec<u8>, String> {
    let mut output = Vec::new();
    let mut buffer = [0; 8192];

    loop {
        let bytes_read = reader.read(&mut buffer).map_err(|err| err.to_string())?;
        if bytes_read == 0 {
            return Ok(output);
        }

        if output.len() as u64 + bytes_read as u64 > limit {
            return Err(format!(
                "exceeded maximum proc macro message size of {} bytes",
                limit
            ));
        }

        output.extend_from_slice(&buffer[..bytes_read]);
    }
}

fn kill_and_wait(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

enum WorkerOutcome {
    Response(ProcMacroResponse),
    ProtocolError(String),
}

struct ProcMacroWorker {
    child: Child,
    stdin: Option<ChildStdin>,
    responses: Receiver<Result<Option<Vec<u8>>, String>>,
    stdout_thread: Option<JoinHandle<()>>,
    stderr_thread: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for ProcMacroWorker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ProcMacroWorker")
            .field("pid", &self.child.id())
            .finish()
    }
}

impl ProcMacroWorker {
    fn spawn(executable: &Path) -> Result<Self, String> {
        let mut child = Command::new(executable)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|err| format!("failed to start proc macro: {}", err))?;

        let Some(stdin) = child.stdin.take() else {
            kill_and_wait(&mut child);
            return Err("proc macro stdin unavailable".to_string());
        };
        let Some(mut stdout) = child.stdout.take() else {
            kill_and_wait(&mut child);
            return Err("proc macro stdout unavailable".to_string());
        };
        let Some(mut stderr) = child.stderr.take() else {
            kill_and_wait(&mut child);
            return Err("proc macro stderr unavailable".to_string());
        };

        let (tx, rx) = mpsc::channel();
        let stdout_thread = std::thread::spawn(move || loop {
            match read_framed_message(&mut stdout, MAX_PROC_MACRO_MESSAGE_BYTES) {
                Ok(Some(frame)) => {
                    if tx.send(Ok(Some(frame))).is_err() {
                        break;
                    }
                }
                Ok(None) => {
                    let _ = tx.send(Ok(None));
                    break;
                }
                Err(err) => {
                    let _ = tx.send(Err(err));
                    break;
                }
            }
        });

        let stderr_thread = std::thread::spawn(move || {
            let mut buffer = [0u8; 4096];
            while let Ok(read) = stderr.read(&mut buffer) {
                if read == 0 {
                    break;
                }
            }
        });

        Ok(Self {
            child,
            stdin: Some(stdin),
            responses: rx,
            stdout_thread: Some(stdout_thread),
            stderr_thread: Some(stderr_thread),
        })
    }

    fn is_alive(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    fn call(&mut self, request_bytes: &[u8], timeout: Duration) -> WorkerOutcome {
        let write_result = match self.stdin.as_mut() {
            Some(stdin) => write_framed_message(stdin, request_bytes),
            None => Err("proc macro worker stdin closed".to_string()),
        };

        if let Err(write_err) = write_result {
            return self.exit_diagnostic_or(write_err);
        }

        match self.responses.recv_timeout(timeout) {
            Ok(Ok(Some(bytes))) => match decode_response(&bytes) {
                Ok(response) => WorkerOutcome::Response(response),
                Err(err) => WorkerOutcome::ProtocolError(err.to_string()),
            },
            Ok(Ok(None)) | Err(RecvTimeoutError::Disconnected) => self.exit_diagnostic_or(
                "proc macro worker exited before sending a response".to_string(),
            ),
            Ok(Err(err)) => WorkerOutcome::ProtocolError(err),
            Err(RecvTimeoutError::Timeout) => {
                self.kill_now();
                WorkerOutcome::Response(ProcMacroResponse::Diagnostics {
                    messages: vec!["proc macro timed out".to_string()],
                })
            }
        }
    }

    fn exit_diagnostic_or(&mut self, fallback: String) -> WorkerOutcome {
        drop(self.stdin.take());
        let deadline = Instant::now() + SHUTDOWN_GRACE_PERIOD;
        loop {
            match self.child.try_wait() {
                Ok(Some(status)) if !status.success() => {
                    return WorkerOutcome::Response(ProcMacroResponse::Diagnostics {
                        messages: vec![format!("proc macro exited with {}", status)],
                    });
                }
                Ok(Some(_)) => return WorkerOutcome::ProtocolError(fallback),
                Ok(None) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(1));
                }
                Ok(None) | Err(_) => {
                    kill_and_wait(&mut self.child);
                    return WorkerOutcome::ProtocolError(fallback);
                }
            }
        }
    }

    fn kill_now(&mut self) {
        drop(self.stdin.take());
        kill_and_wait(&mut self.child);
        if let Some(handle) = self.stdout_thread.take() {
            let _ = handle.join();
        }
        if let Some(handle) = self.stderr_thread.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for ProcMacroWorker {
    fn drop(&mut self) {
        drop(self.stdin.take());
        let deadline = Instant::now() + SHUTDOWN_GRACE_PERIOD;
        loop {
            match self.child.try_wait() {
                Ok(Some(_)) => break,
                Ok(None) if Instant::now() < deadline => {
                    std::thread::sleep(Duration::from_millis(1));
                }
                Ok(None) | Err(_) => {
                    kill_and_wait(&mut self.child);
                    break;
                }
            }
        }
        if let Some(handle) = self.stdout_thread.take() {
            let _ = handle.join();
        }
        if let Some(handle) = self.stderr_thread.take() {
            let _ = handle.join();
        }
    }
}

/// Manages persistent proc-macro worker processes keyed by executable path for
/// one macro expansion session, shutting all workers down cleanly on drop.
#[derive(Debug, Default)]
pub struct ProcMacroWorkerPool {
    workers: HashMap<PathBuf, ProcMacroWorker>,
}

impl ProcMacroWorkerPool {
    pub fn new() -> Self {
        Self::default()
    }

    #[cfg(test)]
    pub(crate) fn active_worker_count(&self) -> usize {
        self.workers.len()
    }

    pub fn call(
        &mut self,
        artifact: &ProcMacroArtifact,
        request: &ProcMacroRequest,
        timeout: Duration,
    ) -> Result<ProcMacroResponse, String> {
        if artifact.protocol_version != request.protocol_version {
            return Ok(ProcMacroResponse::Diagnostics {
                messages: vec![format!(
                    "protocol version mismatch: artifact={}, request={}",
                    artifact.protocol_version, request.protocol_version
                )],
            });
        }

        let request_bytes = encode_request(request).map_err(|err| err.to_string())?;
        if u64::from(
            u32::try_from(request_bytes.len())
                .map_err(|_| "proc macro message exceeds maximum frame length".to_string())?,
        ) > MAX_PROC_MACRO_MESSAGE_BYTES
        {
            return Err(format!(
                "exceeded maximum proc macro message size of {} bytes",
                MAX_PROC_MACRO_MESSAGE_BYTES
            ));
        }

        if let Some(worker) = self.workers.get_mut(&artifact.executable) {
            if !worker.is_alive() {
                self.workers.remove(&artifact.executable);
            }
        }

        if !self.workers.contains_key(&artifact.executable) {
            let worker = ProcMacroWorker::spawn(&artifact.executable)?;
            self.workers.insert(artifact.executable.clone(), worker);
        }

        let outcome = self
            .workers
            .get_mut(&artifact.executable)
            .expect("worker must exist after insertion")
            .call(&request_bytes, timeout);

        match outcome {
            WorkerOutcome::Response(response) => {
                if let Some(worker) = self.workers.get_mut(&artifact.executable) {
                    if !worker.is_alive() {
                        self.workers.remove(&artifact.executable);
                    }
                }
                Ok(response)
            }
            WorkerOutcome::ProtocolError(err) => {
                self.workers.remove(&artifact.executable);
                Err(err)
            }
        }
    }
}

pub fn run_proc_macro_process(
    artifact: &ProcMacroArtifact,
    request: &ProcMacroRequest,
    timeout: Duration,
) -> Result<ProcMacroResponse, String> {
    ProcMacroWorkerPool::new().call(artifact, request, timeout)
}

#[cfg(test)]
mod tests;
