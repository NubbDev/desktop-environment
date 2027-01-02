use serde::{Deserialize, Serialize};

use crate::config::WallpaperSource;

/// A named group of monitors sharing one spanned wallpaper.
///
/// When `monitors` is empty, the group spans all connected monitors.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct SpanGroup {
    pub name: String,
    #[serde(default)]
    pub monitors: Vec<String>,
    pub source: WallpaperSource,
}

impl SpanGroup {
    pub(crate) fn includes(&self, monitor_name: &str) -> bool {
        self.monitors.is_empty() || self.monitors.iter().any(|m| m == monitor_name)
    }
}
