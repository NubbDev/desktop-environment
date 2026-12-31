use std::path::PathBuf;

use thiserror::Error;

/// Errors returned by `de-ipc` socket transport and framing operations.
#[derive(Debug, Error)]
pub enum IpcError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON serialization error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("IPC frame size {size} exceeds limit {max} bytes")]
    MessageTooLarge { size: usize, max: usize },

    #[error("IPC peer closed the connection unexpectedly")]
    Closed,

    #[error("XDG_RUNTIME_DIR is not set or empty")]
    MissingRuntimeDir,

    #[error("IPC socket already has an active listener at {0}")]
    AlreadyRunning(PathBuf),
}
