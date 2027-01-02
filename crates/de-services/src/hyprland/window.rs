use std::io;
use std::time::Duration;

use serde::Deserialize;
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::net::UnixStream;
use tokio::process::Command;
use tokio::sync::mpsc;

use crate::window::{WindowEvent, WindowInfo};

use super::raw_client::RawHyprClient;
use super::socket::{self, event_socket_path, request_raw};

#[derive(Debug, Deserialize)]
struct ActiveWindowReply {
    #[serde(default)]
    address: String,
}

/// Fetches all mapped Hyprland windows and marks the currently focused window.
pub async fn fetch_windows() -> io::Result<Vec<WindowInfo>> {
    let (clients, active) = tokio::try_join!(
        socket::request_json::<Vec<RawHyprClient>>("j/clients"),
        socket::request_json::<ActiveWindowReply>("j/activewindow"),
    )?;

    let active_addr = (!active.address.is_empty()).then_some(active.address.as_str());
    let mut windows: Vec<WindowInfo> = clients
        .into_iter()
        .filter_map(|raw| raw.into_window(active_addr))
        .collect();
    windows.sort_by(|a, b| a.class.to_lowercase().cmp(&b.class.to_lowercase()).then_with(|| a.address.cmp(&b.address)));
    Ok(windows)
}

/// Watches Hyprland's `.socket2.sock` for window lifecycle events and emits [`WindowEvent::Snapshot`].
pub async fn watch_windows(tx: mpsc::UnboundedSender<WindowEvent>) {
    loop {
        match fetch_windows().await {
            Ok(windows) => {
                if tx.send(WindowEvent::Snapshot { windows }).is_err() {
                    return;
                }
            }
            Err(err) => {
                tracing::warn!(error = %err, "failed to fetch Hyprland windows");
            }
        }

        let Ok(path) = event_socket_path() else {
            return;
        };

        let Ok(stream) = UnixStream::connect(&path).await else {
            tokio::time::sleep(Duration::from_secs(2)).await;
            continue;
        };

        let mut reader = BufReader::new(stream);
        let mut line = String::new();

        loop {
            line.clear();
            let bytes = reader.read_line(&mut line).await.unwrap_or(0);
            if bytes == 0 {
                break;
            }

            let Some((event_name, _)) = line.split_once(">>") else {
                continue;
            };

            let relevant = matches!(
                event_name,
                "openwindow"
                    | "closewindow"
                    | "activewindowv2"
                    | "windowtitlev2"
                    | "movewindowv2"
                    | "workspacev2"
                    | "focusedmonv2"
            );

            if relevant
                && let Ok(windows) = fetch_windows().await
                && tx.send(WindowEvent::Snapshot { windows }).is_err()
            {
                return;
            }
        }

        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}

/// Focuses `address` (restoring it from `special:minimized` first if `is_minimized` is true).
pub async fn focus_window(address: &str, is_minimized: bool) -> io::Result<()> {
    if is_minimized {
        let _ = restore_window(address).await;
    }

    let lua_cmd = format!("dispatch hl.dsp.focus({{ window = \"address:{address}\" }})");
    if request_raw(&lua_cmd).await.is_ok_and(|r| r.trim() == "ok") {
        return Ok(());
    }

    let legacy_cmd = format!("dispatch focuswindow address:{address}");
    let reply = request_raw(&legacy_cmd).await?;
    if reply.trim() == "ok" {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "Hyprland rejected focus_window({address}): {}",
            reply.trim()
        )))
    }
}

/// Minimizes `address` by moving it silently to Hyprland's `special:minimized` workspace.
pub async fn minimize_window(address: &str) -> io::Result<()> {
    let lua_cmd = format!(
        "dispatch hl.dsp.window.move({{ window = \"address:{address}\", workspace = \"special:minimized\", silent = true }})"
    );
    if request_raw(&lua_cmd).await.is_ok_and(|r| r.trim() == "ok") {
        return Ok(());
    }

    let legacy_cmd = format!("dispatch movetoworkspacesilent special:minimized,address:{address}");
    let reply = request_raw(&legacy_cmd).await?;
    if reply.trim() == "ok" {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "Hyprland rejected minimize_window({address}): {}",
            reply.trim()
        )))
    }
}

/// Restores a minimized window back to the active workspace.
pub async fn restore_window(address: &str) -> io::Result<()> {
    let lua_cmd = format!(
        "dispatch hl.dsp.window.move({{ window = \"address:{address}\", workspace = \"e+0\" }})"
    );
    if request_raw(&lua_cmd).await.is_ok_and(|r| r.trim() == "ok") {
        return Ok(());
    }

    let legacy_cmd = format!("dispatch movetoworkspace e+0,address:{address}");
    let _ = request_raw(&legacy_cmd).await?;
    Ok(())
}

/// Gracefully closes `address`.
pub async fn close_window(address: &str) -> io::Result<()> {
    let lua_cmd = format!("dispatch hl.dsp.window.close({{ window = \"address:{address}\" }})");
    if request_raw(&lua_cmd).await.is_ok_and(|r| r.trim() == "ok") {
        return Ok(());
    }

    let legacy_cmd = format!("dispatch closewindow address:{address}");
    let reply = request_raw(&legacy_cmd).await?;
    if reply.trim() == "ok" {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "Hyprland rejected close_window({address}): {}",
            reply.trim()
        )))
    }
}

/// Force-kills a window's owning process via `kill -9 <pid>`.
pub async fn force_kill_window(pid: i32) -> io::Result<()> {
    if pid <= 0 {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid PID"));
    }
    let status = Command::new("kill")
        .arg("-9")
        .arg(pid.to_string())
        .status()
        .await?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!("kill -9 {pid} exited with {status}")))
    }
}
