use std::collections::HashMap;
use std::io;

use de_ipc::{ClientStreamInfo, HardwareNodeInfo};
use serde_json::Value;
use tokio::process::Command;

pub(crate) const MANAGED_PREFIX: &str = "de-audio.";

/// Active PipeWire port-to-port link discovered via `pw-dump`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PwLinkInfo {
    pub id: u32,
    pub output_node_name: String,
    pub output_port_name: String,
    pub input_node_name: String,
    pub input_port_name: String,
}

/// Snapshot of PipeWire nodes, ports, managed `de-audio.*` virtual channels, and links.
#[derive(Debug, Default, Clone)]
pub(crate) struct PwGraph {
    pub hardware_nodes: Vec<HardwareNodeInfo>,
    pub client_streams: Vec<ClientStreamInfo>,
    /// `node.name` -> PipeWire numeric `id` for all managed `de-audio.*` nodes.
    pub managed_nodes: HashMap<String, u32>,
    /// `node.name` -> `(output_ports, input_ports)` for all discovered audio nodes.
    pub ports_by_node: HashMap<String, (Vec<String>, Vec<String>)>,
    pub links: Vec<PwLinkInfo>,
}

/// Runs `pw-dump` and parses the live PipeWire object graph.
pub(crate) async fn inspect_graph() -> io::Result<PwGraph> {
    let output = Command::new("pw-dump").output().await?;
    if !output.status.success() {
        return Err(io::Error::other(format!(
            "pw-dump exited with {}",
            output.status
        )));
    }
    parse_pw_dump(&output.stdout)
}

pub(crate) fn parse_pw_dump(raw: &[u8]) -> io::Result<PwGraph> {
    let objects: Vec<Value> = serde_json::from_slice(raw)
        .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;

    let mut node_names_by_id: HashMap<u32, String> = HashMap::new();
    let mut node_meta: Vec<(u32, String, String, String, String)> = Vec::new();
    let mut port_names_by_id: HashMap<u32, (u32, String)> = HashMap::new();
    let mut ports_by_node_id: HashMap<u32, (Vec<String>, Vec<String>)> = HashMap::new();
    let mut raw_links: Vec<(u32, u32, u32, u32, u32)> = Vec::new();

    for obj in &objects {
        let Some(id) = obj.get("id").and_then(Value::as_u64).map(|v| v as u32) else {
            continue;
        };
        let Some(kind) = obj.get("type").and_then(Value::as_str) else {
            continue;
        };
        let props = obj.get("info").and_then(|i| i.get("props"));

        match kind {
            "PipeWire:Interface:Node" => {
                let Some(props) = props else { continue };
                let node_name = prop_str(props, "node.name").unwrap_or_default();
                if node_name.is_empty() {
                    continue;
                }
                let media_class = prop_str(props, "media.class").unwrap_or_default();
                if !node_name.starts_with(MANAGED_PREFIX) && !is_audio_class(&media_class) {
                    continue;
                }
                let description = prop_str(props, "node.description")
                    .or_else(|| prop_str(props, "node.nick"))
                    .unwrap_or_else(|| node_name.clone());
                let app_name = prop_str(props, "application.name")
                    .unwrap_or_else(|| description.clone());

                node_names_by_id.insert(id, node_name.clone());
                node_meta.push((id, node_name, description, app_name, media_class));
            }
            "PipeWire:Interface:Port" => {
                let Some(props) = props else { continue };
                let Some(node_id) = props.get("node.id").and_then(Value::as_u64).map(|v| v as u32)
                else {
                    continue;
                };
                let Some(port_name) = prop_str(props, "port.name") else {
                    continue;
                };
                let dir = obj
                    .get("info")
                    .and_then(|i| i.get("direction"))
                    .and_then(Value::as_str)
                    .or_else(|| prop_str(props, "port.direction").as_deref().map(|_| ""))
                    .unwrap_or("");
                let dir_owned = if dir.is_empty() {
                    prop_str(props, "port.direction").unwrap_or_default()
                } else {
                    dir.to_string()
                };

                port_names_by_id.insert(id, (node_id, port_name.clone()));
                let entry = ports_by_node_id.entry(node_id).or_default();
                if dir_owned == "output" || dir_owned == "out" {
                    entry.0.push(port_name);
                } else if dir_owned == "input" || dir_owned == "in" {
                    entry.1.push(port_name);
                }
            }
            "PipeWire:Interface:Link" => {
                let Some(info) = obj.get("info") else { continue };
                let (Some(out_node), Some(out_port), Some(in_node), Some(in_port)) = (
                    info.get("output-node-id").and_then(Value::as_u64).map(|v| v as u32),
                    info.get("output-port-id").and_then(Value::as_u64).map(|v| v as u32),
                    info.get("input-node-id").and_then(Value::as_u64).map(|v| v as u32),
                    info.get("input-port-id").and_then(Value::as_u64).map(|v| v as u32),
                ) else {
                    continue;
                };
                raw_links.push((id, out_node, out_port, in_node, in_port));
            }
            _ => {}
        }
    }

    let mut graph = PwGraph::default();

    for (id, node_name, description, app_name, media_class) in node_meta {
        let (mut out_ports, mut in_ports) = ports_by_node_id.remove(&id).unwrap_or_default();
        out_ports.sort();
        in_ports.sort();

        graph
            .ports_by_node
            .insert(node_name.clone(), (out_ports.clone(), in_ports.clone()));

        if node_name.starts_with(MANAGED_PREFIX) {
            graph.managed_nodes.insert(node_name, id);
        } else if media_class.starts_with("Stream/") {
            graph.client_streams.push(ClientStreamInfo {
                id,
                node_name,
                app_name,
                media_class,
                output_ports: out_ports,
                input_ports: in_ports,
                routed_channel: None,
            });
        } else {
            graph.hardware_nodes.push(HardwareNodeInfo {
                id,
                node_name,
                description,
                media_class,
                output_ports: out_ports,
                input_ports: in_ports,
            });
        }
    }

    graph
        .hardware_nodes
        .sort_by(|a, b| a.description.cmp(&b.description).then_with(|| a.node_name.cmp(&b.node_name)));
    graph
        .client_streams
        .sort_by(|a, b| a.app_name.cmp(&b.app_name).then_with(|| a.node_name.cmp(&b.node_name)));

    for (link_id, out_node, out_port, in_node, in_port) in raw_links {
        let (Some(out_node_name), Some(in_node_name)) = (
            node_names_by_id.get(&out_node),
            node_names_by_id.get(&in_node),
        ) else {
            continue;
        };
        let (Some((_, out_port_name)), Some((_, in_port_name))) = (
            port_names_by_id.get(&out_port),
            port_names_by_id.get(&in_port),
        ) else {
            continue;
        };

        graph.links.push(PwLinkInfo {
            id: link_id,
            output_node_name: out_node_name.clone(),
            output_port_name: out_port_name.clone(),
            input_node_name: in_node_name.clone(),
            input_port_name: in_port_name.clone(),
        });
    }

    // Annotate each client stream with the `de-audio.<id>` channel it is currently linked to.
    for stream in &mut graph.client_streams {
        stream.routed_channel = detect_routed_channel(stream, &graph.links);
    }

    Ok(graph)
}

fn detect_routed_channel(stream: &ClientStreamInfo, links: &[PwLinkInfo]) -> Option<String> {
    if stream.media_class == "Stream/Output/Audio" {
        links.iter().find_map(|l| {
            if l.output_node_name == stream.node_name
                && stream.output_ports.contains(&l.output_port_name)
            {
                l.input_node_name.strip_prefix(MANAGED_PREFIX).map(str::to_string)
            } else {
                None
            }
        })
    } else {
        links.iter().find_map(|l| {
            if l.input_node_name == stream.node_name
                && stream.input_ports.contains(&l.input_port_name)
            {
                l.output_node_name.strip_prefix(MANAGED_PREFIX).map(str::to_string)
            } else {
                None
            }
        })
    }
}

fn is_audio_class(media_class: &str) -> bool {
    matches!(
        media_class,
        "Audio/Sink"
            | "Audio/Source"
            | "Audio/Source/Virtual"
            | "Audio/Duplex"
            | "Stream/Output/Audio"
            | "Stream/Input/Audio"
    )
}

fn prop_str(props: &Value, key: &str) -> Option<String> {
    props.get(key).and_then(Value::as_str).map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_pro_audio_ports_managed_nodes_and_links() {
        let sample = r#"[
            {
                "id": 42,
                "type": "PipeWire:Interface:Node",
                "info": {
                    "props": {
                        "media.class": "Audio/Sink",
                        "node.name": "alsa_output.pci-0000_01_00.1.pro-output-3",
                        "node.description": "HDMI Pro Audio 8ch"
                    }
                }
            },
            {
                "id": 100,
                "type": "PipeWire:Interface:Port",
                "info": {
                    "direction": "input",
                    "props": { "node.id": 42, "port.name": "playback_AUX0" }
                }
            },
            {
                "id": 101,
                "type": "PipeWire:Interface:Port",
                "info": {
                    "direction": "input",
                    "props": { "node.id": 42, "port.name": "playback_AUX1" }
                }
            },
            {
                "id": 50,
                "type": "PipeWire:Interface:Node",
                "info": {
                    "props": {
                        "media.class": "Audio/Sink",
                        "node.name": "de-audio.music",
                        "node.description": "Music"
                    }
                }
            },
            {
                "id": 110,
                "type": "PipeWire:Interface:Port",
                "info": {
                    "direction": "output",
                    "props": { "node.id": 50, "port.name": "monitor_FL" }
                }
            },
            {
                "id": 60,
                "type": "PipeWire:Interface:Node",
                "info": {
                    "props": {
                        "media.class": "Stream/Output/Audio",
                        "node.name": "spotify",
                        "application.name": "Spotify"
                    }
                }
            },
            {
                "id": 200,
                "type": "PipeWire:Interface:Link",
                "info": {
                    "output-node-id": 50,
                    "output-port-id": 110,
                    "input-node-id": 42,
                    "input-port-id": 100
                }
            }
        ]"#;

        let graph = parse_pw_dump(sample.as_bytes()).unwrap();
        assert_eq!(graph.hardware_nodes.len(), 1);
        assert_eq!(
            graph.hardware_nodes[0].input_ports,
            vec!["playback_AUX0", "playback_AUX1"]
        );
        assert_eq!(graph.managed_nodes.get("de-audio.music"), Some(&50));
        assert_eq!(graph.client_streams.len(), 1);
        assert_eq!(graph.client_streams[0].app_name, "Spotify");
        assert_eq!(graph.links.len(), 1);
        assert_eq!(graph.links[0].output_port_name, "monitor_FL");
        assert_eq!(graph.links[0].input_port_name, "playback_AUX0");
    }
}
