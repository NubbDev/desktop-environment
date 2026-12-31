use std::path::Path;

use serde::Serialize;
use serde::de::DeserializeOwned;
use tokio::net::UnixStream;

use crate::codec::{read_frame, write_frame};
use crate::error::IpcError;
use crate::path::socket_path;

/// Client connection to a daemon's [`crate::IpcServer`] Unix socket.
///
/// Supports one-shot request/reply ([`IpcClient::request`]), fire-and-forget sends
/// ([`IpcClient::send`]), and streaming reads ([`IpcClient::recv`]).
///
/// # Example
/// ```rust,no_run
/// use de_ipc::{IpcClient, ShellCommand, ShellReply};
///
/// # async fn toggle_launcher() -> Result<(), de_ipc::IpcError> {
/// let mut client = IpcClient::connect_service("shell").await?;
/// let reply: ShellReply = client
///     .request(&ShellCommand::ToggleSurface { name: "launcher".into() })
///     .await?;
/// assert_eq!(reply, ShellReply::Ok);
/// # Ok(())
/// # }
/// ```
pub struct IpcClient {
    stream: UnixStream,
}

impl IpcClient {
    /// Connects to `$XDG_RUNTIME_DIR/de/<service>.sock`.
    pub async fn connect_service(service: &str) -> Result<Self, IpcError> {
        let path = socket_path(service)?;
        Self::connect(path).await
    }

    /// Connects to a Unix socket at `path`.
    pub async fn connect(path: impl AsRef<Path>) -> Result<Self, IpcError> {
        let stream = UnixStream::connect(path).await?;
        Ok(Self { stream })
    }

    /// Sends one message without waiting for a reply.
    pub async fn send<T: Serialize>(&mut self, msg: &T) -> Result<(), IpcError> {
        write_frame(&mut self.stream, msg).await
    }

    /// Reads the next message from the server (`Ok(None)` on clean EOF).
    pub async fn recv<T: DeserializeOwned>(&mut self) -> Result<Option<T>, IpcError> {
        read_frame(&mut self.stream).await
    }

    /// Sends `req` and awaits a single typed reply.
    pub async fn request<Req, Resp>(&mut self, req: &Req) -> Result<Resp, IpcError>
    where
        Req: Serialize,
        Resp: DeserializeOwned,
    {
        self.send(req).await?;
        self.recv().await?.ok_or(IpcError::Closed)
    }
}
