use serde::{Deserialize, Serialize};

use super::types::ChannelKind;

/// Persistent auto-routing rule binding an application name to a virtual channel.
///
/// Whenever a matching PipeWire stream appears (including short-lived 1-2s notification
/// sounds or restarted apps), `de-audio daemon` automatically routes it to `channel_id`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppRouteRule {
    /// Application or PipeWire node name to match (case-insensitive, e.g. `"Spotify"`, `"equibop"`).
    pub app_name: String,
    pub kind: ChannelKind,
    pub channel_id: String,
}

/// Recently observed client audio app remembered by `de-audio daemon` even after its
/// short-lived PipeWire stream closes (e.g. notification pings).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecentAppInfo {
    pub app_name: String,
    pub node_name: String,
    pub kind: ChannelKind,
}
