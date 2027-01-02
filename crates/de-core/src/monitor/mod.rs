mod info;
mod spec;

use std::collections::{BTreeMap, HashMap};

use iced_core::window;

pub use info::MonitorInfo;
pub use spec::{MonitorFilter, PerMonitorSpec};

/// Registry of connected Wayland monitors stored automatically in [`crate::SharedStore`].
///
/// Updated live as monitors connect, change mode/scale, or disconnect. Any window can read
/// `store.get::<Monitors>()` in `view()` or `on_update()` to inspect screen names and sizes.
///
/// # Example
/// ```rust,ignore
/// if let Some(monitors) = store.get::<de_core::Monitors>() {
///     if let Some(dp1) = monitors.by_name("DP-1") {
///         let (w, h) = (dp1.width(), dp1.height());
///     }
/// }
/// ```
#[derive(Debug, Default, Clone)]
pub struct Monitors {
    by_id: BTreeMap<u32, MonitorInfo>,
    window_outputs: HashMap<window::Id, u32>,
}

impl Monitors {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn all(&self) -> impl Iterator<Item = &MonitorInfo> {
        self.by_id.values()
    }

    pub fn len(&self) -> usize {
        self.by_id.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_id.is_empty()
    }

    pub fn get(&self, id: u32) -> Option<&MonitorInfo> {
        self.by_id.get(&id)
    }

    pub fn by_name(&self, name: &str) -> Option<&MonitorInfo> {
        self.by_id.values().find(|m| m.name == name)
    }

    pub fn iter(&self) -> impl Iterator<Item = &MonitorInfo> {
        self.by_id.values()
    }

    /// Returns the monitor at `(0, 0)` if present, otherwise the first connected monitor.
    pub fn primary(&self) -> Option<&MonitorInfo> {
        self.by_id
            .values()
            .find(|m| m.position == (0, 0))
            .or_else(|| self.by_id.values().next())
    }

    /// Returns the monitor a given window is currently assigned to, if known.
    pub fn for_window(&self, id: window::Id) -> Option<&MonitorInfo> {
        let output_id = self.window_outputs.get(&id)?;
        self.by_id.get(output_id)
    }

    /// Inserts or updates a monitor. Returns `true` if this monitor ID was newly added.
    pub(crate) fn upsert(&mut self, info: MonitorInfo) -> bool {
        self.by_id.insert(info.id, info).is_none()
    }

    pub(crate) fn remove(&mut self, id: u32) -> Option<MonitorInfo> {
        self.window_outputs.retain(|_, out_id| *out_id != id);
        self.by_id.remove(&id)
    }

    pub(crate) fn set_window_output(&mut self, window: window::Id, output_id: Option<u32>) {
        match output_id {
            Some(out_id) => {
                self.window_outputs.insert(window, out_id);
            }
            None => {
                self.window_outputs.remove(&window);
            }
        }
    }

    pub(crate) fn forget_window(&mut self, window: window::Id) {
        self.window_outputs.remove(&window);
    }
}
