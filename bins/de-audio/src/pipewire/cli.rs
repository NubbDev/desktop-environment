use std::io;

use de_ipc::{ChannelFormat, ChannelKind, ChannelSpec};
use tokio::process::Command;

/// Creates a lingering PipeWire virtual node for `spec` via `pw-cli create-node adapter`.
///
/// - Playback channels use `media.class = "Audio/Sink"` with `monitor.channel-volumes = true`.
/// - Capture channels use `media.class = "Audio/Source/Virtual"` so apps like Discord or
///   voice mods can select them directly as a microphone without routing to speakers.
pub(crate) async fn create_virtual_channel(spec: &ChannelSpec) -> io::Result<()> {
    let node_name = spec.pw_node_name();
    let media_class = match spec.kind {
        ChannelKind::Playback => "Audio/Sink",
        ChannelKind::Capture => "Audio/Source/Virtual",
    };
    let positions = match spec.format {
        ChannelFormat::Mono => "[ MONO ]",
        ChannelFormat::Stereo => "[ FL FR ]",
    };

    let safe_desc = spec.name.replace('"', "\\\"");
    let props = format!(
        "{{ factory.name=support.null-audio-sink \
         node.name=\"{node_name}\" \
         node.description=\"{safe_desc}\" \
         media.class=\"{media_class}\" \
         object.linger=true \
         monitor.channel-volumes=true \
         audio.position={positions} }}"
    );

    let output = Command::new("pw-cli")
        .args(["create-node", "adapter", &props])
        .output()
        .await?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(io::Error::other(format!(
            "pw-cli create-node `{node_name}` failed: {}",
            stderr.trim()
        )));
    }

    Ok(())
}

/// Destroys a PipeWire object by numeric ID via `pw-cli destroy <id>`.
pub(crate) async fn destroy_node(id: u32) -> io::Result<()> {
    let output = Command::new("pw-cli")
        .args(["destroy", &id.to_string()])
        .output()
        .await?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(io::Error::other(format!(
            "pw-cli destroy {id} failed: {}",
            stderr.trim()
        )));
    }

    Ok(())
}

/// Creates a passive, lingering port-to-port link (`pw-link -P -L <out> <in>`).
pub(crate) async fn link_ports_passive(out_port: &str, in_port: &str) -> io::Result<()> {
    let output = Command::new("pw-link")
        .args(["-P", "-L", out_port, in_port])
        .output()
        .await?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        // Ignore already-exists errors cleanly.
        if !stderr.contains("File exists") {
            return Err(io::Error::other(format!(
                "pw-link -P -L `{out_port}` -> `{in_port}` failed: {}",
                stderr.trim()
            )));
        }
    }

    Ok(())
}

/// Disconnects an existing PipeWire link by numeric ID (`pw-link -d <id>`).
pub(crate) async fn unlink_id(link_id: u32) -> io::Result<()> {
    let output = Command::new("pw-link")
        .args(["-d", &link_id.to_string()])
        .output()
        .await?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(io::Error::other(format!(
            "pw-link -d {link_id} failed: {}",
            stderr.trim()
        )));
    }

    Ok(())
}

/// Sets a PipeWire node's linear volume (`0.0..=1.5`) via `wpctl set-volume`.
pub(crate) async fn set_volume(node_id: u32, volume: f32) -> io::Result<()> {
    let clamped = volume.clamp(0.0, 1.5);
    let output = Command::new("wpctl")
        .args(["set-volume", &node_id.to_string(), &format!("{clamped:.3}")])
        .output()
        .await?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(io::Error::other(format!(
            "wpctl set-volume {node_id} failed: {}",
            stderr.trim()
        )));
    }

    Ok(())
}

/// Sets a PipeWire node's mute state via `wpctl set-mute`.
pub(crate) async fn set_muted(node_id: u32, muted: bool) -> io::Result<()> {
    let state = if muted { "1" } else { "0" };
    let output = Command::new("wpctl")
        .args(["set-mute", &node_id.to_string(), state])
        .output()
        .await?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(io::Error::other(format!(
            "wpctl set-mute {node_id} failed: {}",
            stderr.trim()
        )));
    }

    Ok(())
}
