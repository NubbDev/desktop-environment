mod event;
mod raw_client;
mod raw_monitor;
mod raw_workspace;
mod socket;
mod window;

use std::collections::{HashMap, HashSet};
use std::io;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::net::UnixStream;
use tokio::sync::mpsc;

use crate::workspace::{WorkspaceEvent, WorkspaceInfo};
use raw_monitor::RawHyprMonitor;
use raw_workspace::RawHyprWorkspace;

pub use event::RawEvent;
pub use socket::{dispatch_workspace, event_socket_path, request_raw, request_socket_path};
pub use window::{
    close_window, fetch_windows, focus_window, force_kill_window, minimize_window, restore_window,
    watch_windows,
};

/// Fetches the current Hyprland workspaces and active monitor states in a single snapshot.
pub async fn fetch_workspaces() -> io::Result<Vec<WorkspaceInfo>> {
    let (raw_workspaces, raw_monitors) = tokio::try_join!(
        socket::request_json::<Vec<RawHyprWorkspace>>("j/workspaces"),
        socket::request_json::<Vec<RawHyprMonitor>>("j/monitors"),
    )?;

    let active_ids: HashSet<i32> = raw_monitors
        .iter()
        .map(|m| m.active_workspace.id)
        .collect();

    Ok(raw_workspaces
        .into_iter()
        .filter_map(|raw| {
            let is_active = raw.id.is_some_and(|id| active_ids.contains(&id));
            raw.into_regular(is_active)
        })
        .collect())
}

/// Streams [`WorkspaceEvent`]s from Hyprland's `.socket2.sock` using an in-memory workspace
/// mirror to avoid redundant `.socket.sock` queries on switch, move, rename, and remove events.
pub async fn watch(tx: mpsc::UnboundedSender<WorkspaceEvent>) {
    let mut mirror: HashMap<i32, WorkspaceInfo> = HashMap::new();

    loop {
        if let Ok(initial) = fetch_workspaces().await {
            mirror.clear();
            for ws in &initial {
                mirror.insert(ws.id, ws.clone());
            }
            if tx.send(WorkspaceEvent::Snapshot { workspaces: initial }).is_err() {
                return;
            }
        }

        let Ok(path) = event_socket_path() else {
            tracing::warn!("Hyprland environment variables not set; stopping workspace watcher");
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
                tracing::warn!("Hyprland event socket closed; reconnecting");
                break;
            }

            let raw = match line.parse::<RawEvent>() {
                Ok(raw) => raw,
                Err(err) => {
                    tracing::debug!(line = line.trim(), error = %err, "skipped unparsed Hyprland event");
                    continue;
                }
            };

            if let Some(event) = translate_event(raw, &mut mirror).await
                && tx.send(event).is_err()
            {
                return;
            }
        }

        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}

async fn translate_event(
    raw: RawEvent,
    mirror: &mut HashMap<i32, WorkspaceInfo>,
) -> Option<WorkspaceEvent> {
    match raw {
        RawEvent::Ignored => None,
        RawEvent::WorkspaceSwitched { id } => {
            if let Some(ws) = mirror.get(&id) {
                return Some(WorkspaceEvent::Switched {
                    id,
                    monitor: ws.monitor.clone(),
                });
            }
            // Rare fallback if switch arrived before create.
            let fresh = fetch_workspaces().await.ok()?;
            mirror.clear();
            for ws in &fresh {
                mirror.insert(ws.id, ws.clone());
            }
            Some(WorkspaceEvent::Snapshot { workspaces: fresh })
        }
        RawEvent::MonitorFocused { name, workspace_id } => Some(WorkspaceEvent::MonitorFocused {
            monitor: name,
            workspace_id,
        }),
        RawEvent::WorkspaceCreated { id } => {
            if id <= 0 {
                return None;
            }
            let fresh = fetch_workspaces().await.ok()?;
            mirror.clear();
            for ws in &fresh {
                mirror.insert(ws.id, ws.clone());
            }
            let created = mirror.get(&id)?.clone();
            Some(WorkspaceEvent::Created { workspace: created })
        }
        RawEvent::WorkspaceRemoved { id } => {
            mirror.remove(&id);
            Some(WorkspaceEvent::Removed { id })
        }
        RawEvent::WorkspaceMoved { id: Some(id), monitor } => {
            if let Some(ws) = mirror.get_mut(&id) {
                ws.monitor = monitor.clone();
            }
            Some(WorkspaceEvent::Moved { id, monitor })
        }
        RawEvent::WorkspaceMoved { id: None, .. } => None,
        RawEvent::WorkspaceRenamed { id, name } => {
            if let Some(ws) = mirror.get_mut(&id) {
                ws.name = name.clone();
            }
            Some(WorkspaceEvent::Renamed { id, name })
        }
    }
}
