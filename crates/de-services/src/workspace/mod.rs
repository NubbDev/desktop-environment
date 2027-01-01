use std::collections::BTreeMap;

/// Compositor-agnostic workspace entry displayed by bars and workspace switchers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceInfo {
    pub id: i32,
    pub name: String,
    pub monitor: String,
    pub position: usize,
    pub is_active: bool,
    pub windows: u32,
}

/// Compositor-agnostic workspace lifecycle events pushed from any WM backend (Hyprland, Niri, Sway).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkspaceEvent {
    Snapshot { workspaces: Vec<WorkspaceInfo> },
    Switched { id: i32, monitor: String },
    Created { workspace: WorkspaceInfo },
    Removed { id: i32 },
    Moved { id: i32, monitor: String },
    Renamed { id: i32, name: String },
    MonitorFocused { monitor: String, workspace_id: i32 },
}

/// Shared workspace registry keyed by workspace ID (suitable for storing in `de_core::SharedStore`).
#[derive(Debug, Default, Clone)]
pub struct Workspaces {
    by_id: BTreeMap<i32, WorkspaceInfo>,
}

impl Workspaces {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.by_id.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_id.is_empty()
    }

    pub fn get(&self, id: i32) -> Option<&WorkspaceInfo> {
        self.by_id.get(&id)
    }

    /// Returns all workspaces belonging to `monitor`, ordered by `(position, id)`.
    pub fn for_monitor(&self, monitor: &str) -> Vec<&WorkspaceInfo> {
        let mut list: Vec<&WorkspaceInfo> = self
            .by_id
            .values()
            .filter(|w| w.monitor == monitor)
            .collect();
        list.sort_by_key(|w| (w.position, w.id));
        list
    }

    /// Applies a [`WorkspaceEvent`] delta (or full startup [`WorkspaceEvent::Snapshot`]).
    pub fn apply(&mut self, event: WorkspaceEvent) {
        match event {
            WorkspaceEvent::Snapshot { workspaces } => {
                self.by_id.clear();
                for ws in workspaces {
                    self.by_id.insert(ws.id, ws);
                }
                self.recompute_positions();
            }
            WorkspaceEvent::Switched { id, monitor } => {
                for ws in self.by_id.values_mut() {
                    if ws.monitor == monitor {
                        ws.is_active = ws.id == id;
                    }
                }
            }
            WorkspaceEvent::MonitorFocused {
                monitor,
                workspace_id,
            } => {
                for ws in self.by_id.values_mut() {
                    if ws.monitor == monitor {
                        ws.is_active = ws.id == workspace_id;
                    }
                }
            }
            WorkspaceEvent::Created { workspace } => {
                self.by_id.insert(workspace.id, workspace);
                self.recompute_positions();
            }
            WorkspaceEvent::Removed { id } => {
                self.by_id.remove(&id);
                self.recompute_positions();
            }
            WorkspaceEvent::Moved { id, monitor } => {
                if let Some(ws) = self.by_id.get_mut(&id) {
                    ws.monitor = monitor;
                }
                self.recompute_positions();
            }
            WorkspaceEvent::Renamed { id, name } => {
                if let Some(ws) = self.by_id.get_mut(&id) {
                    ws.name = name;
                }
            }
        }
    }

    fn recompute_positions(&mut self) {
        let mut per_monitor: BTreeMap<String, Vec<i32>> = BTreeMap::new();
        for ws in self.by_id.values() {
            per_monitor
                .entry(ws.monitor.clone())
                .or_default()
                .push(ws.id);
        }

        for ids in per_monitor.values_mut() {
            ids.sort_unstable();
            for (pos, id) in ids.iter().enumerate() {
                if let Some(ws) = self.by_id.get_mut(id) {
                    ws.position = pos;
                }
            }
        }
    }
}
