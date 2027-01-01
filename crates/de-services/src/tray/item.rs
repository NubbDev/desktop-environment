use std::collections::HashMap;
use std::io;
use std::path::PathBuf;

use tokio::process::Command;
use zbus::fdo::{DBusProxy, PropertiesProxy};
use zbus::names::{BusName, InterfaceName};
use zbus::zvariant::{OwnedObjectPath, OwnedValue};
use zbus::{Connection, Proxy};

use super::icon::{best_pixmap_to_rgba, resolve_icon_path};

pub(crate) const SNI_IFACE: &str = "org.kde.StatusNotifierItem";

/// Resolved visual payload for a system tray icon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrayIconData {
    Rgba {
        width: u32,
        height: u32,
        pixels: Vec<u8>,
    },
    FilePath {
        path: PathBuf,
    },
    None,
}

/// Snapshot of a single `StatusNotifierItem` registered on the session bus.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayItem {
    /// Unique watcher key (`"<bus_name><object_path>"`, e.g. `":1.92/StatusNotifierItem"`).
    pub key: String,
    pub service: String,
    pub object_path: String,
    pub id: String,
    pub title: String,
    pub icon: TrayIconData,
    pub menu_path: Option<String>,
    pub pid: Option<u32>,
}

/// Reads all standard `StatusNotifierItem` properties and the owning PID from session D-Bus.
pub(crate) async fn fetch_item(
    conn: &Connection,
    service: &str,
    object_path: &str,
) -> zbus::Result<TrayItem> {
    let props_proxy = PropertiesProxy::builder(conn)
        .destination(service.to_string())?
        .path(object_path.to_string())?
        .build()
        .await?;

    let iface = InterfaceName::from_static_str_unchecked(SNI_IFACE);
    let all: HashMap<String, OwnedValue> = props_proxy.get_all(iface).await?;

    let id = prop_string(&all, "Id").unwrap_or_else(|| service.to_string());
    let title = prop_string(&all, "Title")
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| id.clone());

    let icon_name = prop_string(&all, "IconName");
    let theme_path = prop_string(&all, "IconThemePath");
    let pixmaps = all
        .get("IconPixmap")
        .and_then(|v| Vec::<(i32, i32, Vec<u8>)>::try_from(v.clone()).ok())
        .unwrap_or_default();

    let icon = resolve_tray_icon(icon_name.as_deref(), theme_path.as_deref(), pixmaps);

    let menu_path = all
        .get("Menu")
        .and_then(|v| OwnedObjectPath::try_from(v.clone()).ok())
        .map(|p| p.to_string())
        .filter(|p| !p.is_empty() && p != "/");

    let pid = lookup_pid(conn, service).await;

    Ok(TrayItem {
        key: format!("{service}{object_path}"),
        service: service.to_string(),
        object_path: object_path.to_string(),
        id,
        title,
        icon,
        menu_path,
        pid,
    })
}

/// Calls `org.kde.StatusNotifierItem::Activate(x, y)` to open and focus the app.
pub async fn activate_item(service: &str, object_path: &str, x: i32, y: i32) -> zbus::Result<()> {
    let conn = Connection::session().await?;
    let proxy = Proxy::new(&conn, service, object_path, SNI_IFACE).await?;
    proxy.call_noreply("Activate", &(x, y)).await
}

/// Sends `SIGTERM` (and falls back to `SIGKILL` if requested) to terminate a tray app process.
pub async fn force_kill_pid(pid: u32) -> io::Result<()> {
    let status = Command::new("kill")
        .arg("-9")
        .arg(pid.to_string())
        .status()
        .await?;
    if !status.success() {
        return Err(io::Error::other(format!(
            "kill -9 {pid} exited with {status}"
        )));
    }
    Ok(())
}

fn resolve_tray_icon(
    icon_name: Option<&str>,
    theme_path: Option<&str>,
    pixmaps: Vec<(i32, i32, Vec<u8>)>,
) -> TrayIconData {
    // Prefer crisp theme/file icon when available, falling back to raw ARGB32 IconPixmap
    // (or vice versa when Electron/Discord only provides IconPixmap).
    if let Some(name) = icon_name
        && let Some(path) = resolve_icon_path(name, theme_path)
    {
        return TrayIconData::FilePath { path };
    }

    if let Some((width, height, pixels)) = best_pixmap_to_rgba(pixmaps) {
        return TrayIconData::Rgba {
            width,
            height,
            pixels,
        };
    }

    TrayIconData::None
}

async fn lookup_pid(conn: &Connection, service: &str) -> Option<u32> {
    let dbus = DBusProxy::new(conn).await.ok()?;
    let bus_name = BusName::try_from(service).ok()?;
    dbus.get_connection_unix_process_id(bus_name).await.ok()
}

fn prop_string(map: &HashMap<String, OwnedValue>, key: &str) -> Option<String> {
    map.get(key)
        .and_then(|v| String::try_from(v.clone()).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}
