use std::path::{Path, PathBuf};

use serde::Serialize;
use serde::de::DeserializeOwned;
use tokio::net::{UnixListener, UnixStream};

use crate::codec::{read_frame, write_frame};
use crate::error::IpcError;
use crate::path::socket_path;

/// Unix-domain socket server owned by a single daemon (e.g. `de-shell`, `de-audio`, `de-wallpaper`).
///
/// Automatically creates parent directories, probes existing socket files so a running
/// daemon is never stomped (returning [`IpcError::AlreadyRunning`]), cleans up stale
/// leftover socket files, and removes its socket file on `Drop`.
///
/// # Example
/// ```rust,no_run
/// use de_ipc::{IpcServer, ShellCommand, ShellReply};
///
/// # async fn serve() -> Result<(), de_ipc::IpcError> {
/// let server = IpcServer::bind_service("shell").await?;
/// loop {
///     let mut conn = server.accept().await?;
///     while let Some(cmd) = conn.recv::<ShellCommand>().await? {
///         let reply = match cmd {
///             ShellCommand::Ping => ShellReply::Pong,
///             _ => ShellReply::Ok,
///         };
///         conn.send(&reply).await?;
///     }
/// }
/// # }
/// ```
pub struct IpcServer {
    path: PathBuf,
    listener: UnixListener,
}

impl IpcServer {
    /// Binds a Unix socket at `$XDG_RUNTIME_DIR/de/<service>.sock`.
    pub async fn bind_service(service: &str) -> Result<Self, IpcError> {
        let path = socket_path(service)?;
        Self::bind(path).await
    }

    /// Binds a Unix socket at `path`, cleaning up a stale socket file if no active listener responds.
    pub async fn bind(path: impl Into<PathBuf>) -> Result<Self, IpcError> {
        let path = path.into();
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }

        if path.exists() {
            // Probe whether a live daemon is already listening before removing the socket file.
            if UnixStream::connect(&path).await.is_ok() {
                return Err(IpcError::AlreadyRunning(path));
            }
            let _ = std::fs::remove_file(&path);
        }

        let listener = UnixListener::bind(&path)?;
        Ok(Self { path, listener })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub async fn accept(&self) -> Result<IpcConnection, IpcError> {
        let (stream, _) = self.listener.accept().await?;
        Ok(IpcConnection { stream })
    }
}

impl Drop for IpcServer {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// An accepted client connection on [`IpcServer`].
pub struct IpcConnection {
    stream: UnixStream,
}

impl IpcConnection {
    pub async fn recv<T: DeserializeOwned>(&mut self) -> Result<Option<T>, IpcError> {
        read_frame(&mut self.stream).await
    }

    pub async fn send<T: Serialize>(&mut self, msg: &T) -> Result<(), IpcError> {
        write_frame(&mut self.stream, msg).await
    }
}
