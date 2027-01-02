//! Lightweight, compositor-independent Unix-domain socket IPC for the desktop suite.
//!
//! Each long-running daemon owns its own socket under `$XDG_RUNTIME_DIR/de/<service>.sock`
//! (e.g. `shell.sock`, `audio.sock`, `wallpaper.sock`), so callers talk directly to the
//! service they need without a central broker.
//!
//! Messages are framed as 4-byte big-endian length-prefixed JSON ([`write_frame`] /
//! [`read_frame`]), capped at [`MAX_FRAME_BYTES`] (4 MiB).
//!
//! # Example
//! ```rust,no_run
//! use de_ipc::{IpcClient, IpcServer, ShellCommand, ShellReply};
//!
//! # async fn example() -> Result<(), de_ipc::IpcError> {
//! // Server side (e.g. inside `de-shell`):
//! let server = IpcServer::bind_service("shell").await?;
//! let mut conn = server.accept().await?;
//! if let Some(ShellCommand::Ping) = conn.recv::<ShellCommand>().await? {
//!     conn.send(&ShellReply::Pong).await?;
//! }
//!
//! // Client side (e.g. inside `de-settings` or a keybind CLI):
//! let mut client = IpcClient::connect_service("shell").await?;
//! let reply: ShellReply = client.request(&ShellCommand::Ping).await?;
//! assert_eq!(reply, ShellReply::Pong);
//! # Ok(())
//! # }
//! ```

mod audio;
mod client;
mod codec;
mod error;
mod path;
mod protocol;
mod server;
mod wallpaper;

pub use audio::{
    AppRouteRule, AudioCommand, AudioReply, AudioStateSnapshot, ChannelFormat, ChannelKind,
    ChannelSpec, ClientStreamInfo, EndpointDirection, HardwareNodeInfo, PluginDescriptor,
    PluginFormat, PluginPathsConfig, PluginSlot, PortPair, RecentAppInfo,
};
pub use client::IpcClient;
pub use codec::{MAX_FRAME_BYTES, read_frame, write_frame};
pub use error::IpcError;
pub use path::socket_path;
pub use protocol::{ShellCommand, ShellReply};
pub use server::{IpcConnection, IpcServer};
pub use wallpaper::{
    TransitionKind, TransitionSpec, WallpaperCommand, WallpaperFilter, WallpaperReply,
};
