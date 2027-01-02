use std::env;
use std::fs;
use std::io;
use std::path::PathBuf;

use de_ipc::{
    AppRouteRule, ChannelFormat, ChannelKind, ChannelSpec, PluginFormat, PluginPathsConfig,
    PluginSlot, PortPair,
};
use serde::{Deserialize, Serialize};

/// Persisted `de-audio` configuration (`~/.config/de/audio.json`) owning all virtual
/// channels, saved hardware port-pair presets, and ordered plugin chains.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct AudioConfig {
    #[serde(default)]
    pub channels: Vec<ChannelSpec>,
    #[serde(default)]
    pub endpoints: Vec<PortPair>,
    #[serde(default)]
    pub app_routes: Vec<AppRouteRule>,
    #[serde(default)]
    pub plugin_paths: PluginPathsConfig,
}

impl AudioConfig {
    pub(crate) fn config_path() -> PathBuf {
        if let Ok(xdg) = env::var("XDG_CONFIG_HOME")
            && !xdg.is_empty()
        {
            return PathBuf::from(xdg).join("de/audio.json");
        }
        let home = env::var("HOME").unwrap_or_else(|_| "/tmp".to_string());
        PathBuf::from(home).join(".config/de/audio.json")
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

    pub(crate) fn create_channel(
        &mut self,
        name: String,
        kind: ChannelKind,
        format: ChannelFormat,
    ) -> Result<ChannelSpec, String> {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return Err("channel name cannot be empty".into());
        }
        let id = slugify(trimmed);
        if self.channels.iter().any(|c| c.id == id) {
            return Err(format!("channel `{id}` already exists"));
        }

        let spec = ChannelSpec {
            id,
            name: trimmed.to_string(),
            kind,
            format,
            volume: 1.0,
            muted: false,
            target_endpoint: None,
            plugins: Vec::new(),
        };
        self.channels.push(spec.clone());
        Ok(spec)
    }

    pub(crate) fn delete_channel(&mut self, id: &str) -> bool {
        let before = self.channels.len();
        self.channels.retain(|c| c.id != id);
        self.app_routes.retain(|r| r.channel_id != id);
        self.channels.len() != before
    }

    pub(crate) fn move_channel(&mut self, from: usize, to: usize) -> Result<(), String> {
        if from >= self.channels.len() || to >= self.channels.len() {
            return Err("channel index out of range".into());
        }
        let item = self.channels.remove(from);
        self.channels.insert(to, item);
        Ok(())
    }

    pub(crate) fn set_app_route(&mut self, rule: AppRouteRule) {
        if let Some(existing) = self.app_routes.iter_mut().find(|r| {
            r.kind == rule.kind && r.app_name.eq_ignore_ascii_case(&rule.app_name)
        }) {
            existing.channel_id = rule.channel_id;
        } else {
            self.app_routes.push(rule);
        }
    }

    pub(crate) fn remove_app_route(&mut self, app_name: &str, kind: ChannelKind) -> Option<String> {
        let pos = self
            .app_routes
            .iter()
            .position(|r| r.kind == kind && r.app_name.eq_ignore_ascii_case(app_name))?;
        Some(self.app_routes.remove(pos).channel_id)
    }

    pub(crate) fn find_app_route(
        &self,
        app_name: &str,
        node_name: &str,
        kind: ChannelKind,
    ) -> Option<&AppRouteRule> {
        self.app_routes.iter().find(|r| {
            r.kind == kind
                && (r.app_name.eq_ignore_ascii_case(app_name)
                    || r.app_name.eq_ignore_ascii_case(node_name))
        })
    }

    pub(crate) fn save_endpoint(&mut self, endpoint: PortPair) -> Result<(), String> {
        if endpoint.name.trim().is_empty() {
            return Err("endpoint name cannot be empty".into());
        }
        if endpoint.ports.is_empty() {
            return Err("endpoint must specify at least one port".into());
        }
        if let Some(existing) = self
            .endpoints
            .iter_mut()
            .find(|e| e.name.eq_ignore_ascii_case(&endpoint.name))
        {
            *existing = endpoint;
        } else {
            self.endpoints.push(endpoint);
        }
        Ok(())
    }

    pub(crate) fn delete_endpoint(&mut self, name: &str) {
        self.endpoints.retain(|e| !e.name.eq_ignore_ascii_case(name));
        for ch in &mut self.channels {
            if ch
                .target_endpoint
                .as_deref()
                .is_some_and(|t| t.eq_ignore_ascii_case(name))
            {
                ch.target_endpoint = None;
            }
        }
    }

    pub(crate) fn endpoint(&self, name: &str) -> Option<&PortPair> {
        self.endpoints
            .iter()
            .find(|e| e.name.eq_ignore_ascii_case(name))
    }

    pub(crate) fn channel_mut(&mut self, id: &str) -> Option<&mut ChannelSpec> {
        self.channels.iter_mut().find(|c| c.id == id)
    }

    pub(crate) fn add_plugin_path(&mut self, format: PluginFormat, path: String) -> Result<(), String> {
        let trimmed = path.trim();
        if trimmed.is_empty() {
            return Err("plugin path cannot be empty".into());
        }
        let list = match format {
            PluginFormat::Clap => &mut self.plugin_paths.extra_clap_dirs,
            PluginFormat::Vst2 => &mut self.plugin_paths.extra_vst2_dirs,
            PluginFormat::Vst3 => &mut self.plugin_paths.extra_vst3_dirs,
        };
        if !list.iter().any(|p| p == trimmed) {
            list.push(trimmed.to_string());
        }
        Ok(())
    }

    pub(crate) fn remove_plugin_path(&mut self, format: PluginFormat, path: &str) {
        let list = match format {
            PluginFormat::Clap => &mut self.plugin_paths.extra_clap_dirs,
            PluginFormat::Vst2 => &mut self.plugin_paths.extra_vst2_dirs,
            PluginFormat::Vst3 => &mut self.plugin_paths.extra_vst3_dirs,
        };
        list.retain(|p| p != path);
    }

    pub(crate) fn add_plugin(&mut self, channel_id: &str, slot: PluginSlot) -> Result<(), String> {
        let ch = self
            .channel_mut(channel_id)
            .ok_or_else(|| format!("unknown channel `{channel_id}`"))?;
        ch.plugins.push(slot);
        Ok(())
    }

    pub(crate) fn remove_plugin(&mut self, channel_id: &str, index: usize) -> Result<(), String> {
        let ch = self
            .channel_mut(channel_id)
            .ok_or_else(|| format!("unknown channel `{channel_id}`"))?;
        if index >= ch.plugins.len() {
            return Err(format!("plugin index {index} out of range"));
        }
        ch.plugins.remove(index);
        Ok(())
    }

    pub(crate) fn move_plugin(
        &mut self,
        channel_id: &str,
        from: usize,
        to: usize,
    ) -> Result<(), String> {
        let ch = self
            .channel_mut(channel_id)
            .ok_or_else(|| format!("unknown channel `{channel_id}`"))?;
        if from >= ch.plugins.len() || to >= ch.plugins.len() {
            return Err("plugin index out of range".into());
        }
        let item = ch.plugins.remove(from);
        ch.plugins.insert(to, item);
        Ok(())
    }
}

pub(crate) fn slugify(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut last_dash = false;
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
    }
    out.trim_end_matches('-').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use de_ipc::EndpointDirection;

    #[test]
    fn slugify_normalizes_channel_names() {
        assert_eq!(slugify("Music"), "music");
        assert_eq!(slugify("Desk Mic 1!"), "desk-mic-1");
        assert_eq!(slugify("  Game   Chat  "), "game-chat");
    }

    #[test]
    fn channel_endpoint_and_plugin_crud() {
        let mut cfg = AudioConfig::default();
        let ch = cfg
            .create_channel("Music".into(), ChannelKind::Playback, ChannelFormat::Stereo)
            .unwrap();
        assert_eq!(ch.id, "music");
        assert!(
            cfg.create_channel("music".into(), ChannelKind::Playback, ChannelFormat::Stereo)
                .is_err()
        );

        cfg.save_endpoint(PortPair {
            name: "Monitors".into(),
            node_name: "alsa_output.pro-output-3".into(),
            direction: EndpointDirection::Output,
            ports: vec!["playback_AUX0".into(), "playback_AUX1".into()],
        })
        .unwrap();
        cfg.channel_mut("music").unwrap().target_endpoint = Some("Monitors".into());

        cfg.add_plugin(
            "music",
            PluginSlot {
                id: "eq".into(),
                name: "EQ".into(),
                format: "clap".into(),
                bundle_path: "/tmp/eq.clap".into(),
                state_b64: None,
                bypassed: false,
            },
        )
        .unwrap();
        cfg.add_plugin(
            "music",
            PluginSlot {
                id: "comp".into(),
                name: "Compressor".into(),
                format: "vst3".into(),
                bundle_path: "/tmp/comp.vst3".into(),
                state_b64: None,
                bypassed: false,
            },
        )
        .unwrap();
        cfg.move_plugin("music", 1, 0).unwrap();
        assert_eq!(cfg.channels[0].plugins[0].id, "comp");

        cfg.delete_endpoint("monitors");
        assert_eq!(cfg.channels[0].target_endpoint, None);
    }
}
