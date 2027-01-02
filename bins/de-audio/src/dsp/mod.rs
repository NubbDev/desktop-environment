mod clap_ext;
mod clap_plugin;
mod pw_filter;
mod state_codec;
mod vst2_plugin;
mod vst3_host;
mod vst3_plugin;
mod x11_window;

use std::collections::{HashMap, HashSet};

use de_ipc::ChannelSpec;

use pw_filter::{ChannelDspNode, DspCommand};

/// Manages unified native PipeWire channel + DSP nodes (`de-audio.<id>`) for every virtual channel.
#[derive(Default)]
pub(crate) struct DspManager {
    nodes: HashMap<String, ChannelDspNode>,
}

impl DspManager {
    /// Ensures every configured channel has its unified native PipeWire node (`de-audio.<id>`),
    /// removing deleted channels. Returns `true` if any new node was spawned.
    pub(crate) fn sync_channels(&mut self, channels: &[ChannelSpec]) -> bool {
        let want: HashSet<&str> = channels.iter().map(|c| c.id.as_str()).collect();
        self.nodes.retain(|id, _| want.contains(id.as_str()));

        let mut spawned_any = false;
        for ch in channels {
            if !self.nodes.contains_key(&ch.id) {
                self.nodes.insert(ch.id.clone(), ChannelDspNode::spawn(ch));
                spawned_any = true;
            }
        }
        spawned_any
    }

    pub(crate) fn update_chain(&self, channel: &ChannelSpec) {
        if let Some(node) = self.nodes.get(&channel.id) {
            node.send(DspCommand::UpdateChain {
                plugins: channel.plugins.clone(),
            });
        }
    }

    pub(crate) fn set_gain(&self, channel_id: &str, volume: f32, muted: bool) {
        if let Some(node) = self.nodes.get(channel_id) {
            node.send(DspCommand::SetGain { volume, muted });
        }
    }

    pub(crate) fn set_bypass(&self, channel_id: &str, index: usize, bypassed: bool) {
        if let Some(node) = self.nodes.get(channel_id) {
            node.send(DspCommand::SetBypass { index, bypassed });
        }
    }

    pub(crate) fn open_gui(&self, channel_id: &str, index: usize, title: String) -> Result<(), String> {
        let node = self
            .nodes
            .get(channel_id)
            .ok_or_else(|| format!("no active DSP chain for channel `{channel_id}`"))?;
        node.send(DspCommand::OpenGui { index, title });
        Ok(())
    }

    pub(crate) fn close_gui(&self, channel_id: &str, index: usize) {
        if let Some(node) = self.nodes.get(channel_id) {
            node.send(DspCommand::CloseGui { index });
        }
    }

    pub(crate) fn open_guis(&self) -> Vec<(String, usize)> {
        let mut out = Vec::new();
        for (ch_id, node) in &self.nodes {
            for idx in node.open_gui_indices() {
                out.push((ch_id.clone(), idx));
            }
        }
        out.sort();
        out
    }

    pub(crate) fn capture_all_states(&self, channels: &mut [ChannelSpec]) {
        for ch in channels.iter_mut() {
            if ch.plugins.is_empty() {
                continue;
            }
            let Some(node) = self.nodes.get(&ch.id) else {
                continue;
            };
            let Some(states) = node.snapshot_states() else {
                continue;
            };
            for (slot, state) in ch.plugins.iter_mut().zip(states) {
                if state.is_some() {
                    slot.state_b64 = state;
                }
            }
        }
    }

    pub(crate) fn shutdown_all(&mut self) {
        self.nodes.clear();
    }
}
