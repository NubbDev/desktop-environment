use std::io;

use tokio::process::Command;

/// Destroys a PipeWire node by numeric ID via `pw-cli destroy`.
pub(crate) async fn destroy_node(node_id: u32) -> io::Result<()> {
    run_checked("pw-cli", &["destroy", &node_id.to_string()]).await
}

/// Creates a passive (`-P`), lingering (`-L`) port-to-port link via `pw-link`.
pub(crate) async fn link_ports_passive(output_port: &str, input_port: &str) -> io::Result<()> {
    run_checked("pw-link", &["-P", "-L", output_port, input_port]).await
}

/// Disconnects an existing PipeWire link by numeric ID via `pw-link -d`.
pub(crate) async fn unlink_id(link_id: u32) -> io::Result<()> {
    run_checked("pw-link", &["-d", &link_id.to_string()]).await
}

async fn run_checked(bin: &str, args: &[&str]) -> io::Result<()> {
    let output = Command::new(bin).args(args).output().await?;
    if output.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    Err(io::Error::other(format!(
        "{bin} {} failed ({}): {}",
        args.join(" "),
        output.status,
        stderr.trim()
    )))
}
