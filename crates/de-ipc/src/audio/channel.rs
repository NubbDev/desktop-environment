use serde::{Deserialize, Serialize};

use super::device::{ClientStreamInfo, HardwareNodeInfo};
use super::plugin::{PluginDescriptor, PluginPathsConfig};
use super::routing::{AppRouteRule, RecentAppInfo};
use super::types::{ChannelFormat, ChannelKind, PluginSlot, PortPair};

/// App-owned virtual audio channel definition persisted by `de-audio`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChannelSpec {
    /// Stable slug used to construct PipeWire `node.name = "de-audio.<id>"`.
    pub id: String,
    pub name: String,
    pub kind: ChannelKind,
    pub format: ChannelFormat,
    #[serde(default = "default_volume")]
    pub volume: f32,
    #[serde(default)]
    pub muted: bool,
    /// Saved [`PortPair::name`] that this channel outputs to (Playback) or captures from (Capture).
    #[serde(default)]
    pub target_endpoint: Option<String>,
    /// Ordered linear plugin chain (slot 0 -> slot 1 -> ...).
    #[serde(default)]
    pub plugins: Vec<PluginSlot>,
}

fn default_volume() -> f32 {
    1.0
}

impl ChannelSpec {
    pub fn pw_node_name(&self) -> String {
        format!("de-audio.{}", self.id)
    }
}

/// Full live state returned by `de-audio` over IPC for GUIs and CLI inspection.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct AudioStateSnapshot {
    pub channels: Vec<ChannelSpec>,
    pub endpoints: Vec<PortPair>,
    pub hardware_nodes: Vec<HardwareNodeInfo>,
    pub client_streams: Vec<ClientStreamInfo>,
    #[serde(default)]
    pub app_routes: Vec<AppRouteRule>,
    #[serde(default)]
    pub recent_apps: Vec<RecentAppInfo>,
    #[serde(default)]
    pub available_plugins: Vec<PluginDescriptor>,
    #[serde(default)]
    pub plugin_paths: PluginPathsConfig,
    /// Currently open native plugin editor windows as `(channel_id, slot_index)`.
    #[serde(default)]
    pub open_guis: Vec<(String, usize)>,
}
