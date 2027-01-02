use std::collections::HashSet;
use std::io;
use std::time::Duration;

use de_ipc::{ChannelKind, ChannelSpec, PortPair};

use crate::config::AudioConfig;

use super::cli;
use super::dump::{self, MANAGED_PREFIX, PwGraph};

/// Reconciles PipeWire runtime nodes, volume/mute, and passive port-level links to match `config`.
pub(crate) async fn reconcile_all(config: &AudioConfig) -> io::Result<PwGraph> {
    let mut graph = dump::inspect_graph().await?;

    let desired_names: HashSet<String> = config
        .channels
        .iter()
        .map(ChannelSpec::pw_node_name)
        .collect();

    // 1. Destroy orphaned `de-audio.*` nodes no longer in config.
    for (node_name, node_id) in &graph.managed_nodes {
        if !desired_names.contains(node_name) {
            tracing::info!(node = %node_name, id = node_id, "destroying orphaned virtual channel");
            let _ = cli::destroy_node(*node_id).await;
        }
    }

    // 2. Create missing `de-audio.*` virtual channels.
    let mut created_any = false;
    for ch in &config.channels {
        let node_name = ch.pw_node_name();
        if !graph.managed_nodes.contains_key(&node_name) {
            tracing::info!(channel = %ch.name, node = %node_name, "creating virtual channel");
            cli::create_virtual_channel(ch).await?;
            created_any = true;
        }
    }

    if created_any {
        // Give PipeWire a brief beat to instantiate ports for newly created adapter nodes.
        tokio::time::sleep(Duration::from_millis(120)).await;
        graph = dump::inspect_graph().await?;
    }

    // 3. Apply volume/mute and reconcile passive port-pair links per channel.
    for ch in &config.channels {
        let node_name = ch.pw_node_name();
        if let Some(&node_id) = graph.managed_nodes.get(&node_name) {
            let _ = cli::set_volume(node_id, ch.volume).await;
            let _ = cli::set_muted(node_id, ch.muted).await;
        }

        let target = ch
            .target_endpoint
            .as_deref()
            .and_then(|name| config.endpoint(name));
        reconcile_channel_links(ch, target, &graph).await?;
    }

    dump::inspect_graph().await
}

/// Routes an active client stream (`Stream/Output/Audio` or `Stream/Input/Audio`) into `channel`.
pub(crate) async fn route_client(
    client_node: &str,
    channel: &ChannelSpec,
) -> io::Result<()> {
    let graph = dump::inspect_graph().await?;
    let channel_node = channel.pw_node_name();

    let (ch_out_ports, ch_in_ports) = graph
        .ports_by_node
        .get(&channel_node)
        .cloned()
        .ok_or_else(|| io::Error::other(format!("channel `{channel_node}` not found in PipeWire")))?;

    let (cli_out_ports, cli_in_ports) = graph
        .ports_by_node
        .get(client_node)
        .cloned()
        .ok_or_else(|| io::Error::other(format!("client `{client_node}` not found in PipeWire")))?;

    match channel.kind {
        ChannelKind::Playback => {
            // Disconnect client's existing outgoing playback links.
            for link in &graph.links {
                if link.output_node_name == client_node {
                    let _ = cli::unlink_id(link.id).await;
                }
            }
            link_port_lists(client_node, &cli_out_ports, &channel_node, &ch_in_ports).await?;
        }
        ChannelKind::Capture => {
            // Disconnect client's existing incoming capture links.
            for link in &graph.links {
                if link.input_node_name == client_node {
                    let _ = cli::unlink_id(link.id).await;
                }
            }
            link_port_lists(&channel_node, &ch_out_ports, client_node, &cli_in_ports).await?;
        }
    }

    Ok(())
}

/// Destroys all `de-audio.*` PipeWire nodes cleanly on daemon shutdown.
pub(crate) async fn cleanup_all() {
    let Ok(graph) = dump::inspect_graph().await else {
        return;
    };
    for (name, id) in graph.managed_nodes {
        if name.starts_with(MANAGED_PREFIX) {
            tracing::info!(node = %name, id, "cleaning up virtual channel");
            let _ = cli::destroy_node(id).await;
        }
    }
}

async fn reconcile_channel_links(
    ch: &ChannelSpec,
    target: Option<&PortPair>,
    graph: &PwGraph,
) -> io::Result<()> {
    let ch_node = ch.pw_node_name();
    let Some((ch_out_ports, ch_in_ports)) = graph.ports_by_node.get(&ch_node) else {
        return Ok(());
    };

    let desired_pairs: Vec<(String, String, String, String)> = match (ch.kind, target) {
        (ChannelKind::Playback, Some(ep)) => {
            // Playback channel monitor outputs -> saved hardware output ports (exact Pro Audio pair).
            pair_ports(&ch_node, ch_out_ports, &ep.node_name, &ep.ports)
        }
        (ChannelKind::Capture, Some(ep)) => {
            // Saved hardware mic input ports -> capture channel inputs.
            pair_ports(&ep.node_name, &ep.ports, &ch_node, ch_in_ports)
        }
        _ => Vec::new(),
    };

    // Unlink any stale hardware-side links for this channel.
    for link in &graph.links {
        let is_channel_hw_link = match ch.kind {
            ChannelKind::Playback => link.output_node_name == ch_node,
            ChannelKind::Capture => link.input_node_name == ch_node,
        };
        if !is_channel_hw_link {
            continue;
        }

        let still_wanted = desired_pairs.iter().any(|(on, op, in_, ip)| {
            link.output_node_name == *on
                && link.output_port_name == *op
                && link.input_node_name == *in_
                && link.input_port_name == *ip
        });
        if !still_wanted {
            let _ = cli::unlink_id(link.id).await;
        }
    }

    // Create any missing passive links.
    for (out_node, out_port, in_node, in_port) in desired_pairs {
        let exists = graph.links.iter().any(|l| {
            l.output_node_name == out_node
                && l.output_port_name == out_port
                && l.input_node_name == in_node
                && l.input_port_name == in_port
        });
        if !exists {
            let out_full = format!("{out_node}:{out_port}");
            let in_full = format!("{in_node}:{in_port}");
            if let Err(err) = cli::link_ports_passive(&out_full, &in_full).await {
                tracing::warn!(error = %err, "failed to link channel port");
            }
        }
    }

    Ok(())
}

async fn link_port_lists(
    out_node: &str,
    out_ports: &[String],
    in_node: &str,
    in_ports: &[String],
) -> io::Result<()> {
    for (on, op, in_, ip) in pair_ports(out_node, out_ports, in_node, in_ports) {
        cli::link_ports_passive(&format!("{on}:{op}"), &format!("{in_}:{ip}")).await?;
    }
    Ok(())
}

/// Pairs source ports to destination ports cleanly (handles 1->1 mono, 2->2 stereo, and 1->2 mono-to-stereo).
fn pair_ports(
    out_node: &str,
    out_ports: &[String],
    in_node: &str,
    in_ports: &[String],
) -> Vec<(String, String, String, String)> {
    if out_ports.is_empty() || in_ports.is_empty() {
        return Vec::new();
    }

    let mut pairs = Vec::new();
    if out_ports.len() == 1 && in_ports.len() >= 2 {
        // Mono source feeding stereo destination: duplicate to both L and R.
        for dst in in_ports.iter().take(2) {
            pairs.push((
                out_node.to_string(),
                out_ports[0].clone(),
                in_node.to_string(),
                dst.clone(),
            ));
        }
    } else {
        for (src, dst) in out_ports.iter().zip(in_ports.iter()) {
            pairs.push((
                out_node.to_string(),
                src.clone(),
                in_node.to_string(),
                dst.clone(),
            ));
        }
    }
    pairs
}
