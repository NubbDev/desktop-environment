use serde::Deserialize;

use crate::workspace::WorkspaceInfo;

/// Deserialized entry from Hyprland `j/workspaces`.
#[derive(Debug, Clone, Deserialize)]
pub(super) struct RawHyprWorkspace {
    #[serde(default)]
    pub id: Option<i32>,
    pub name: String,
    pub monitor: String,
    #[serde(default)]
    pub windows: u32,
}

impl RawHyprWorkspace {
    /// Converts regular numeric workspaces (`id > 0`) into a WM-agnostic [`WorkspaceInfo`],
    /// skipping special/scratchpad workspaces (`id <= 0` or `None`).
    pub(super) fn into_regular(self, is_active: bool) -> Option<WorkspaceInfo> {
        let id = self.id.filter(|id| *id > 0)?;
        Some(WorkspaceInfo {
            id,
            name: self.name,
            monitor: self.monitor,
            position: 0,
            is_active,
            windows: self.windows,
        })
    }
}
