use std::path::PathBuf;

use crate::IpcError;

/// Resolves `$XDG_RUNTIME_DIR/de/<service>.sock` (e.g. `shell`, `audio`, `wallpaper`).
pub fn socket_path(service: &str) -> Result<PathBuf, IpcError> {
    let runtime_dir = std::env::var("XDG_RUNTIME_DIR").map_err(|_| IpcError::MissingRuntimeDir)?;
    if runtime_dir.is_empty() {
        return Err(IpcError::MissingRuntimeDir);
    }
    Ok(PathBuf::from(runtime_dir)
        .join("de")
        .join(format!("{service}.sock")))
}
