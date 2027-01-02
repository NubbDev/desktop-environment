use serde::{Deserialize, Serialize};

/// Whether a virtual audio channel handles playback (`Audio/Sink`) or mic capture (`Audio/Source/Virtual`).
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChannelKind {
    #[default]
    Playback,
    Capture,
}

/// Strict channel bus format used for both PipeWire port layout and plugin filtering.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChannelFormat {
    Mono,
    #[default]
    Stereo,
}

/// Direction of a saved hardware port-pair preset.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EndpointDirection {
    /// Physical output destination (e.g. speakers or headphones receiving audio from a playback channel).
    #[default]
    Output,
    /// Physical input source (e.g. microphone feeding audio into a capture channel).
    Input,
}

/// Saved hardware port-level pairing (handles multi-channel "Pro Audio" devices cleanly).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortPair {
    /// User-facing preset name (e.g. `"Monitors"`, `"Headphones"`, `"Desk Mic"`).
    pub name: String,
    /// Stable PipeWire `node.name` of the hardware device.
    pub node_name: String,
    pub direction: EndpointDirection,
    /// Exact ordered PipeWire port names (1 port for mono, 2 ports for stereo, e.g. `["playback_AUX0", "playback_AUX1"]`).
    pub ports: Vec<String>,
}

/// A single ordered plugin slot inside a channel's linear DSP chain (slot 0, 1, 2...).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginSlot {
    pub id: String,
    pub name: String,
    /// `"clap"` or `"vst3"`.
    pub format: String,
    /// Full filesystem path to the `.clap` or `.vst3` bundle on disk.
    #[serde(default)]
    pub bundle_path: String,
    /// Base64-encoded serialized plugin state (`CLAP_EXT_STATE` or VST2 chunk/params).
    #[serde(default)]
    pub state_b64: Option<String>,
    #[serde(default)]
    pub bypassed: bool,
}
