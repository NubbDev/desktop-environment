use std::process::Stdio;
use std::time::Duration;

use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::Command;
use tokio::sync::mpsc;

const DEBOUNCE_MS: u64 = 80;

/// Spawns `pw-mon --no-colors` in the background and sends trailing-edge debounced wakeups
/// on `tx` whenever PipeWire adds nodes, ports, or links (catching short-lived notification
/// streams and overriding WirePlumber's automatic direct-to-speaker links).
pub(crate) fn spawn_pw_watcher() -> mpsc::Receiver<()> {
    let (tx, rx) = mpsc::channel(4);

    tokio::spawn(async move {
        let Ok(mut child) = Command::new("pw-mon")
            .arg("--no-colors")
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .kill_on_drop(true)
            .spawn()
        else {
            tracing::warn!("could not spawn `pw-mon`; auto-routing will only run on sync");
            return;
        };

        let Some(stdout) = child.stdout.take() else {
            return;
        };
        let mut lines = BufReader::new(stdout).lines();
        let mut pending = false;
        let debounce = tokio::time::sleep(Duration::from_secs(3600));
        tokio::pin!(debounce);

        loop {
            tokio::select! {
                line = lines.next_line() => {
                    let Ok(Some(line)) = line else {
                        break;
                    };
                    let trimmed = line.trim();
                    let is_relevant = trimmed.starts_with("added:")
                        && (trimmed.contains("PipeWire:Interface:Node")
                            || trimmed.contains("PipeWire:Interface:Port")
                            || trimmed.contains("PipeWire:Interface:Link"));
                    if is_relevant {
                        pending = true;
                        debounce.as_mut().reset(tokio::time::Instant::now() + Duration::from_millis(DEBOUNCE_MS));
                    }
                }
                _ = &mut debounce, if pending => {
                    pending = false;
                    let _ = tx.try_send(());
                }
            }
        }
    });

    rx
}
