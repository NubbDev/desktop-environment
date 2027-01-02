mod channel;
mod device;
mod types;

use serde::{Deserialize, Serialize};

pub use channel::{AudioStateSnapshot, ChannelSpec};
pub use device::{ClientStreamInfo, HardwareNodeInfo};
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
    /// Routes a live client stream (e.g. Spotify, game) into or out of a virtual channel.
    RouteClient {
        client_node: String,
        channel_id: String,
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
