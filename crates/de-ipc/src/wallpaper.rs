use serde::{Deserialize, Serialize};

/// Real-time GPU color & dim filter applied per monitor or span group without restarting video decode.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WallpaperFilter {
    #[serde(default = "default_one")]
    pub brightness: f32,
    #[serde(default = "default_one")]
    pub contrast: f32,
    #[serde(default = "default_one")]
    pub saturation: f32,
    #[serde(default)]
    pub dim: f32,
}

fn default_one() -> f32 {
    1.0
}

impl Default for WallpaperFilter {
    fn default() -> Self {
        Self {
            brightness: 1.0,
            contrast: 1.0,
            saturation: 1.0,
            dim: 0.0,
        }
    }
}

/// OBS-style transition presets when switching wallpapers.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransitionKind {
    None,
    #[default]
    Fade,
    SlideLeft,
    SlideRight,
    SlideUp,
    SlideDown,
    WipeLeft,
    WipeRight,
    WipeUp,
    WipeDown,
    ZoomIn,
    ZoomOut,
    CircleReveal,
}

/// Transition settings sent over IPC or stored in `wallpaper.json`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TransitionSpec {
    #[serde(default)]
    pub kind: TransitionKind,
    #[serde(default = "default_transition_ms")]
    pub duration_ms: u32,
}

fn default_transition_ms() -> u32 {
    500
}

impl Default for TransitionSpec {
    fn default() -> Self {
        Self {
            kind: TransitionKind::Fade,
            duration_ms: default_transition_ms(),
        }
    }
}

/// Commands sent from CLI or `de-settings` to the running `de-wallpaper` daemon.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WallpaperCommand {
    Ping,
    GetConfig,
    SetMonitor {
        /// Target Wayland monitor name (e.g. `"DP-1"`), or `None` to set the default wallpaper.
        monitor: Option<String>,
        path: String,
        #[serde(default)]
        fit: Option<String>,
        #[serde(default)]
        fps: Option<u32>,
        #[serde(default)]
        speed: Option<f32>,
        #[serde(default)]
        filter: Option<WallpaperFilter>,
        #[serde(default)]
        transition: Option<TransitionSpec>,
    },
    /// Spans one wallpaper across a specific list of monitors (or all monitors if `monitors` is empty).
    SetSpanGroup {
        name: String,
        #[serde(default)]
        monitors: Vec<String>,
        path: String,
        #[serde(default)]
        fit: Option<String>,
        #[serde(default)]
        fps: Option<u32>,
        #[serde(default)]
        speed: Option<f32>,
        #[serde(default)]
        filter: Option<WallpaperFilter>,
        #[serde(default)]
        transition: Option<TransitionSpec>,
    },
    RemoveSpanGroup {
        name: String,
    },
    /// Updates GPU color/dim filter in real time without restarting video decode.
    SetFilter {
        /// Monitor name or span group name (or `None` to update default).
        target: Option<String>,
        filter: WallpaperFilter,
    },
    /// Updates playback speed multiplier (`0.1..=4.0`) for a monitor, span group, or default.
    SetSpeed {
        target: Option<String>,
        speed: f32,
    },
    /// Sets the default transition preset & duration for future wallpaper changes.
    SetTransition {
        transition: TransitionSpec,
    },
    SetPaused {
        paused: bool,
    },
    Reload,
}

/// Replies returned by `de-wallpaper` for one-shot [`WallpaperCommand`] requests.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WallpaperReply {
    Ok,
    Pong,
    Config { json: String },
    Error { message: String },
}
