use std::env;
use std::io;

use serde::de::DeserializeOwned;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UnixStream;

fn hypr_dir() -> io::Result<String> {
    let sig = env::var("HYPRLAND_INSTANCE_SIGNATURE")
        .map_err(|_| io::Error::new(io::ErrorKind::NotFound, "HYPRLAND_INSTANCE_SIGNATURE not set"))?;
    let runtime = env::var("XDG_RUNTIME_DIR")
        .map_err(|_| io::Error::new(io::ErrorKind::NotFound, "XDG_RUNTIME_DIR not set"))?;
    Ok(format!("{runtime}/hypr/{sig}"))
}

pub fn event_socket_path() -> io::Result<String> {
    Ok(format!("{}/.socket2.sock", hypr_dir()?))
}

pub fn request_socket_path() -> io::Result<String> {
    Ok(format!("{}/.socket.sock", hypr_dir()?))
}

/// Sends a raw command to Hyprland's `.socket.sock` and reads the full response.
pub async fn request_raw(cmd: &str) -> io::Result<String> {
    let path = request_socket_path()?;
    let mut stream = UnixStream::connect(path).await?;
    stream.write_all(cmd.as_bytes()).await?;
    stream.shutdown().await?;

    let mut response = String::new();
    stream.read_to_string(&mut response).await?;
    Ok(response)
}

/// Sends a JSON query (e.g. `j/workspaces`, `j/monitors`) to Hyprland and deserializes it.
pub(super) async fn request_json<T: DeserializeOwned>(cmd: &str) -> io::Result<T> {
    let response = request_raw(cmd).await?;
    let trimmed = response.trim();
    serde_json::from_str(trimmed).map_err(|err| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("failed to parse Hyprland response for `{cmd}`: {err}"),
        )
    })
}

/// Switches Hyprland to regular workspace `id` directly over `.socket.sock`.
pub async fn dispatch_workspace(id: i32) -> io::Result<()> {
    let cmd = format!("dispatch workspace {id}");
    let _ = request_raw(&cmd).await?;
    Ok(())
}
