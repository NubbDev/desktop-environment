use serde::{Deserialize, Serialize};

/// Discovered physical PipeWire audio device with its individual port names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HardwareNodeInfo {
    pub id: u32,
    pub node_name: String,
    pub description: String,
    pub media_class: String,
    pub output_ports: Vec<String>,
    pub input_ports: Vec<String>,
}

/// Discovered active client audio stream (e.g. Spotify, Firefox, game, Discord).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientStreamInfo {
    pub id: u32,
    pub node_name: String,
    pub app_name: String,
    pub media_class: String,
    pub output_ports: Vec<String>,
    pub input_ports: Vec<String>,
    /// Virtual channel ID (`de-audio.<id>`) this stream is currently linked to, if any.
    #[serde(default)]
    pub routed_channel: Option<String>,
}
