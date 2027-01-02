mod channel;
mod device;
mod plugin;
mod routing;
mod types;

use serde::{Deserialize, Serialize};

pub use channel::{AudioStateSnapshot, ChannelSpec};
pub use device::{ClientStreamInfo, HardwareNodeInfo};
pub use plugin::{PluginDescriptor, PluginFormat, PluginPathsConfig};
pub use routing::{AppRouteRule, RecentAppInfo};
pub use types::{ChannelFormat, ChannelKind, EndpointDirection, PluginSlot, PortPair};

/// Commands sent from `de-audio` GUI/CLI or `de-shell` to the headless `de-audio` daemon.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AudioCommand {
    Ping,
    GetState,
    CreateChannel {
        name: String,
        kind: ChannelKind,
        format: ChannelFormat,
    },
    DeleteChannel {
        id: String,
    },
    MoveChannel {
        from: usize,
        to: usize,
    },
    SaveEndpoint {
        endpoint: PortPair,
    },
    DeleteEndpoint {
        name: String,
    },
    /// Assigns a channel's hardware destination (Playback) or hardware source (Capture).
    SetChannelEndpoint {
        channel_id: String,
        endpoint_name: Option<String>,
    },
    /// Routes a live client stream (e.g. Spotify, game) into or out of a virtual channel
    /// and saves a persistent auto-route rule for it.
    RouteClient {
        client_node: String,
        channel_id: String,
    },
    /// Disconnects a live client stream from a virtual channel and removes its auto-route rule.
    UnrouteClient {
        client_node: String,
        channel_id: String,
    },
    /// Saves a persistent auto-route rule (even for currently silent/short-lived apps) and
    /// routes any currently active matching streams.
    SetAppRoute {
        app_name: String,
        kind: ChannelKind,
        channel_id: String,
    },
    /// Removes a persistent auto-route rule and disconnects matching active streams.
    RemoveAppRoute {
        app_name: String,
        kind: ChannelKind,
    },
    SetVolume {
        channel_id: String,
        volume: f32,
    },
    SetMuted {
        channel_id: String,
        muted: bool,
    },
    AddPluginSlot {
        channel_id: String,
        slot: PluginSlot,
    },
    RemovePluginSlot {
        channel_id: String,
        index: usize,
    },
    MovePluginSlot {
        channel_id: String,
        from: usize,
        to: usize,
    },
    SetPluginBypass {
        channel_id: String,
        index: usize,
        bypassed: bool,
    },
    /// Rescans all default + user-configured CLAP and VST3 plugin directories.
    RescanPlugins,
    /// Adds a custom CLAP or VST3 plugin search folder (persisted in `~/.config/de/audio.json`).
    AddPluginPath {
        format: PluginFormat,
        path: String,
    },
    /// Removes a custom CLAP or VST3 plugin search folder.
    RemovePluginPath {
        format: PluginFormat,
        path: String,
    },
    /// Opens a plugin slot's native X11/XWayland editor window on demand.
    OpenPluginGui {
        channel_id: String,
        index: usize,
    },
    /// Closes a plugin slot's native editor window while audio keeps processing in the background.
    ClosePluginGui {
        channel_id: String,
        index: usize,
    },
    /// Snapshots all loaded plugin parameter/chunk states and persists them to `~/.config/de/audio.json`.
    SavePluginStates,
    SyncPipeWire,
}

/// Replies returned by the `de-audio` daemon.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AudioReply {
    Ok,
    Pong,
    State { snapshot: AudioStateSnapshot },
    Error { message: String },
}
