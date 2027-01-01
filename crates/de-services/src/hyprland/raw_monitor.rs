use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub(super) struct RawActiveWorkspace {
    pub id: i32,
}

/// Minimal monitor entry from Hyprland `j/monitors` used only to seed initial active workspaces.
#[derive(Debug, Clone, Deserialize)]
pub(super) struct RawHyprMonitor {
    #[serde(rename = "activeWorkspace")]
    pub active_workspace: RawActiveWorkspace,
}
