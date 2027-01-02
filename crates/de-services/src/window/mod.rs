mod capture;

pub use capture::{WindowThumbnail, capture_thumbnails};

/// Compositor-agnostic running window metadata displayed by App Dock and window switchers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowInfo {
    /// Compositor window identifier (e.g. Hyprland `"0x55a..."`).
    pub address: String,
    pub class: String,
    pub title: String,
    pub workspace_id: i32,
    pub workspace_name: String,
    pub pid: i32,
    pub is_active: bool,
    pub is_minimized: bool,
}

/// Lifecycle updates pushed from the compositor window watcher.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WindowEvent {
    Snapshot { windows: Vec<WindowInfo> },
}

/// Shared registry of open desktop windows stored in `de_core::SharedStore`.
#[derive(Debug, Default, Clone)]
pub struct Windows {
    pub list: Vec<WindowInfo>,
}

impl Windows {
    pub fn apply(&mut self, event: WindowEvent) {
        match event {
            WindowEvent::Snapshot { windows } => {
                self.list = windows;
            }
        }
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }
}
