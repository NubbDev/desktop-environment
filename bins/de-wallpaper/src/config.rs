use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::str::FromStr;

use de_ipc::{TransitionSpec, WallpaperFilter};
use serde::{Deserialize, Serialize};

use crate::span_group::SpanGroup;

/// How a wallpaper scales to fill its target monitor or spanned multi-monitor canvas.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum FitMode {
    #[default]
    Cover,
    Contain,
    Stretch,
}

impl FromStr for FitMode {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_lowercase().as_str() {
            "cover" | "fill" => Ok(Self::Cover),
            "contain" | "fit" => Ok(Self::Contain),
            "stretch" => Ok(Self::Stretch),
            other => Err(format!(
                "unknown fit mode `{other}` (expected cover, contain, or stretch)"
            )),
        }
    }
}

/// Detected media container type for a wallpaper file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum MediaKind {
    Image,
    Gif,
    Video,
}

impl MediaKind {
    pub(crate) fn from_path(path: &Path) -> Self {
        match path
            .extension()
            .and_then(|e| e.to_str())
            .map(str::to_lowercase)
            .as_deref()
        {
            Some("gif") => Self::Gif,
            Some("mp4" | "webm" | "mkv" | "mov" | "avi" | "m4v") => Self::Video,
            _ => Self::Image,
        }
    }
}

/// A single wallpaper asset + playback & live GPU filter configuration.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct WallpaperSource {
    pub path: PathBuf,
    #[serde(default)]
    pub fit: FitMode,
    #[serde(default = "default_fps")]
    pub fps: u32,
    #[serde(default = "default_speed")]
    pub speed: f32,
    #[serde(default)]
    pub filter: WallpaperFilter,
}

fn default_fps() -> u32 {
    30
}

fn default_speed() -> f32 {
    1.0
}

impl WallpaperSource {
    pub(crate) fn new(
        path: PathBuf,
        fit: FitMode,
        fps: u32,
        speed: f32,
        filter: WallpaperFilter,
    ) -> Self {
        Self {
            path,
            fit,
            fps: fps.clamp(1, 144),
            speed: speed.clamp(0.1, 4.0),
            filter,
        }
    }

    pub(crate) fn kind(&self) -> MediaKind {
        MediaKind::from_path(&self.path)
    }

    pub(crate) fn speed_millis(&self) -> u32 {
        (self.speed.clamp(0.1, 4.0) * 1000.0).round() as u32
    }
}

/// Resolved assignment for one monitor.
#[derive(Debug, Clone)]
pub(crate) enum ResolvedAssignment {
    SpanGroup {
        group_name: String,
        members: Vec<String>,
        source: WallpaperSource,
    },
    Single {
        source: WallpaperSource,
    },
}

impl ResolvedAssignment {
    pub(crate) fn source(&self) -> &WallpaperSource {
        match self {
            Self::SpanGroup { source, .. } | Self::Single { source } => source,
        }
    }
}

/// Persisted multi-monitor wallpaper configuration (`~/.config/de/wallpaper.json`).
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct WallpaperConfig {
    #[serde(default)]
    pub span_groups: Vec<SpanGroup>,
    #[serde(default)]
    pub monitors: BTreeMap<String, WallpaperSource>,
    #[serde(default)]
    pub default: Option<WallpaperSource>,
    #[serde(default)]
    pub transition: TransitionSpec,
    #[serde(default)]
    pub paused: bool,
}

impl WallpaperConfig {
    pub(crate) fn config_path() -> PathBuf {
        if let Ok(xdg) = env::var("XDG_CONFIG_HOME")
            && !xdg.is_empty()
        {
            return PathBuf::from(xdg).join("de/wallpaper.json");
        }
        let home = env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
        PathBuf::from(home).join(".config/de/wallpaper.json")
    }

    pub(crate) fn load() -> Self {
        let path = Self::config_path();
        let Ok(raw) = fs::read_to_string(path) else {
            return Self::default();
        };
        serde_json::from_str(&raw).unwrap_or_default()
    }

    pub(crate) fn save(&self) -> io::Result<()> {
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_string_pretty(self)
            .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
        fs::write(path, json)
    }

    /// Resolves the active assignment for `monitor_name` (span group > per-monitor > default).
    pub(crate) fn assignment_for(&self, monitor_name: &str) -> Option<ResolvedAssignment> {
        if let Some(group) = self.span_groups.iter().find(|g| g.includes(monitor_name)) {
            return Some(ResolvedAssignment::SpanGroup {
                group_name: group.name.clone(),
                members: group.monitors.clone(),
                source: group.source.clone(),
            });
        }

        self.monitors
            .get(monitor_name)
            .or(self.default.as_ref())
            .cloned()
            .map(|source| ResolvedAssignment::Single { source })
    }

    pub(crate) fn set_span_group(&mut self, group: SpanGroup) {
        // Remove any existing group with the same name or overlapping explicit monitors.
        self.span_groups.retain(|existing| existing.name != group.name);
        if group.monitors.is_empty() {
            self.span_groups.clear();
        }
        self.span_groups.push(group);
    }

    pub(crate) fn remove_span_group(&mut self, name: &str) {
        self.span_groups.retain(|g| g.name != name);
    }

    pub(crate) fn set_monitor(&mut self, monitor: Option<String>, source: WallpaperSource) {
        match monitor {
            Some(name) => {
                // Remove this monitor from explicit span groups so the per-monitor override wins.
                for group in &mut self.span_groups {
                    group.monitors.retain(|m| m != &name);
                }
                self.span_groups.retain(|g| !g.monitors.is_empty());
                self.monitors.insert(name, source);
            }
            None => {
                self.span_groups.clear();
                self.default = Some(source);
            }
        }
    }

    pub(crate) fn set_filter(&mut self, target: Option<&str>, filter: WallpaperFilter) {
        match target {
            Some(name) => {
                if let Some(group) = self.span_groups.iter_mut().find(|g| g.name == name) {
                    group.source.filter = filter;
                    return;
                }
                if let Some(src) = self.monitors.get_mut(name) {
                    src.filter = filter;
                    return;
                }
                if let Some(group) = self.span_groups.iter_mut().find(|g| g.includes(name)) {
                    group.source.filter = filter;
                }
            }
            None => {
                for group in &mut self.span_groups {
                    group.source.filter = filter;
                }
                for src in self.monitors.values_mut() {
                    src.filter = filter;
                }
                if let Some(src) = self.default.as_mut() {
                    src.filter = filter;
                }
            }
        }
    }

    pub(crate) fn set_speed(&mut self, target: Option<&str>, speed: f32) {
        let speed = speed.clamp(0.1, 4.0);
        match target {
            Some(name) => {
                if let Some(group) = self.span_groups.iter_mut().find(|g| g.name == name) {
                    group.source.speed = speed;
                    return;
                }
                if let Some(src) = self.monitors.get_mut(name) {
                    src.speed = speed;
                    return;
                }
                if let Some(group) = self.span_groups.iter_mut().find(|g| g.includes(name)) {
                    group.source.speed = speed;
                }
            }
            None => {
                for group in &mut self.span_groups {
                    group.source.speed = speed;
                }
                for src in self.monitors.values_mut() {
                    src.speed = speed;
                }
                if let Some(src) = self.default.as_mut() {
                    src.speed = speed;
                }
            }
        }
    }
}
