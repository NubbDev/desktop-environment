use serde::{Deserialize, Serialize};

use super::types::ChannelFormat;

/// Audio plugin binary format supported by `de-audio`.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PluginFormat {
    #[default]
    Clap,
    Vst2,
    Vst3,
}

impl PluginFormat {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Clap => "clap",
            Self::Vst2 => "vst2",
            Self::Vst3 => "vst3",
        }
    }
}

/// Discovered CLAP or VST3 plugin metadata with strict Mono/Stereo bus compatibility flags.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginDescriptor {
    pub id: String,
    pub name: String,
    pub vendor: String,
    pub format: PluginFormat,
    /// Full filesystem path to the `.clap` or `.vst3` bundle.
    pub bundle_path: String,
    pub supports_mono: bool,
    pub supports_stereo: bool,
    pub has_gui: bool,
}

impl PluginDescriptor {
    /// Returns `true` if this plugin is compatible with a channel's strict Mono/Stereo bus format.
    pub fn supports_format(&self, format: ChannelFormat) -> bool {
        match format {
            ChannelFormat::Mono => self.supports_mono,
            ChannelFormat::Stereo => self.supports_stereo,
        }
    }
}

/// User-configured extra plugin search directories (just like Carla's Paths settings,
/// essential on NixOS where plugins may live in custom Nix store or profile paths).
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PluginPathsConfig {
    #[serde(default)]
    pub extra_clap_dirs: Vec<String>,
    #[serde(default)]
    pub extra_vst2_dirs: Vec<String>,
    #[serde(default)]
    pub extra_vst3_dirs: Vec<String>,
}
