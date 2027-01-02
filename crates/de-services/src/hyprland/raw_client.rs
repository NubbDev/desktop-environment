use serde::Deserialize;

use crate::window::WindowInfo;

#[derive(Debug, Default, Deserialize)]
pub(super) struct RawHyprClientWorkspace {
    #[serde(default)]
    pub id: i32,
    #[serde(default)]
    pub name: String,
}

#[derive(Debug, Deserialize)]
pub(super) struct RawHyprClient {
    pub address: String,
    #[serde(default)]
    pub class: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub workspace: RawHyprClientWorkspace,
    #[serde(default)]
    pub pid: i32,
    #[serde(default)]
    pub mapped: bool,
    #[serde(default)]
    pub hidden: bool,
}

impl RawHyprClient {
    pub(super) fn into_window(self, active_address: Option<&str>) -> Option<WindowInfo> {
        if !self.mapped || self.class.is_empty() {
            return None;
        }
        let is_active = active_address.is_some_and(|addr| addr == self.address);
        let is_minimized = self.hidden || self.workspace.name == "special:minimized";

        let title = if self.title.is_empty() {
            self.class.clone()
        } else {
            self.title
        };

        Some(WindowInfo {
            address: self.address,
            class: self.class,
            title,
            workspace_id: self.workspace.id,
            workspace_name: self.workspace.name,
            pid: self.pid,
            is_active,
            is_minimized,
        })
    }
}
