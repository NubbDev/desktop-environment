use std::io;
use std::sync::Arc;

use de_ipc::{AudioCommand, AudioReply, AudioStateSnapshot, IpcConnection, IpcServer};
use tokio::sync::Mutex;

use crate::config::AudioConfig;
use crate::pipewire::{dump, reconcile};

/// Headless background engine owning all virtual audio channels and PipeWire lifecycle.
pub(crate) struct AudioEngine {
    config: AudioConfig,
}

impl AudioEngine {
    pub(crate) fn load() -> Self {
        Self {
            config: AudioConfig::load(),
        }
    }

    pub(crate) async fn startup_reconcile(&self) {
        match reconcile::reconcile_all(&self.config).await {
            Ok(graph) => {
                tracing::info!(
                    channels = self.config.channels.len(),
                    managed = graph.managed_nodes.len(),
                    hardware = graph.hardware_nodes.len(),
                    streams = graph.client_streams.len(),
                    "PipeWire graph reconciled"
                );
            }
            Err(err) => {
                tracing::warn!(error = %err, "initial PipeWire reconcile failed");
            }
        }
    }

    pub(crate) async fn handle(&mut self, cmd: AudioCommand) -> AudioReply {
        match cmd {
            AudioCommand::Ping => AudioReply::Pong,
            AudioCommand::GetState => self.snapshot().await,
            AudioCommand::CreateChannel { name, kind, format } => {
                if let Err(message) = self.config.create_channel(name, kind, format) {
                    return AudioReply::Error { message };
                }
                self.persist_and_reconcile().await
            }
            AudioCommand::DeleteChannel { id } => {
                if !self.config.delete_channel(&id) {
                    return AudioReply::Error {
                        message: format!("unknown channel `{id}`"),
                    };
                }
                self.persist_and_reconcile().await
            }
            AudioCommand::SaveEndpoint { endpoint } => {
                if let Err(message) = self.config.save_endpoint(endpoint) {
                    return AudioReply::Error { message };
                }
                self.persist_and_reconcile().await
            }
            AudioCommand::DeleteEndpoint { name } => {
                self.config.delete_endpoint(&name);
                self.persist_and_reconcile().await
            }
            AudioCommand::SetChannelEndpoint {
                channel_id,
                endpoint_name,
            } => {
                if let Some(ref ep_name) = endpoint_name
                    && self.config.endpoint(ep_name).is_none()
                {
                    return AudioReply::Error {
                        message: format!("unknown endpoint `{ep_name}`"),
                    };
                }
                let Some(ch) = self.config.channel_mut(&channel_id) else {
                    return AudioReply::Error {
                        message: format!("unknown channel `{channel_id}`"),
                    };
                };
                ch.target_endpoint = endpoint_name;
                self.persist_and_reconcile().await
            }
            AudioCommand::RouteClient {
                client_node,
                channel_id,
            } => {
                let Some(ch) = self.config.channels.iter().find(|c| c.id == channel_id).cloned()
                else {
                    return AudioReply::Error {
                        message: format!("unknown channel `{channel_id}`"),
                    };
                };
                match reconcile::route_client(&client_node, &ch).await {
                    Ok(()) => AudioReply::Ok,
                    Err(err) => AudioReply::Error {
                        message: err.to_string(),
                    },
                }
            }
            AudioCommand::SetVolume { channel_id, volume } => {
                let Some(ch) = self.config.channel_mut(&channel_id) else {
                    return AudioReply::Error {
                        message: format!("unknown channel `{channel_id}`"),
                    };
                };
                ch.volume = volume.clamp(0.0, 2.0);
                self.persist_and_reconcile().await
            }
            AudioCommand::SetMuted { channel_id, muted } => {
                let Some(ch) = self.config.channel_mut(&channel_id) else {
                    return AudioReply::Error {
                        message: format!("unknown channel `{channel_id}`"),
                    };
                };
                ch.muted = muted;
                self.persist_and_reconcile().await
            }
            AudioCommand::AddPluginSlot { channel_id, slot } => {
                if let Err(message) = self.config.add_plugin(&channel_id, slot) {
                    return AudioReply::Error { message };
                }
                self.persist_only()
            }
            AudioCommand::RemovePluginSlot { channel_id, index } => {
                if let Err(message) = self.config.remove_plugin(&channel_id, index) {
                    return AudioReply::Error { message };
                }
                self.persist_only()
            }
            AudioCommand::MovePluginSlot {
                channel_id,
                from,
                to,
            } => {
                if let Err(message) = self.config.move_plugin(&channel_id, from, to) {
                    return AudioReply::Error { message };
                }
                self.persist_only()
            }
            AudioCommand::SetPluginBypass {
                channel_id,
                index,
                bypassed,
            } => {
                let Some(ch) = self.config.channel_mut(&channel_id) else {
                    return AudioReply::Error {
                        message: format!("unknown channel `{channel_id}`"),
                    };
                };
                let Some(slot) = ch.plugins.get_mut(index) else {
                    return AudioReply::Error {
                        message: format!("plugin index {index} out of range"),
                    };
                };
                slot.bypassed = bypassed;
                self.persist_only()
            }
            AudioCommand::SyncPipeWire => match reconcile::reconcile_all(&self.config).await {
                Ok(_) => AudioReply::Ok,
                Err(err) => AudioReply::Error {
                    message: err.to_string(),
                },
            },
        }
    }

    async fn snapshot(&self) -> AudioReply {
        let graph = dump::inspect_graph().await.unwrap_or_default();
        AudioReply::State {
            snapshot: AudioStateSnapshot {
                channels: self.config.channels.clone(),
                endpoints: self.config.endpoints.clone(),
                hardware_nodes: graph.hardware_nodes,
                client_streams: graph.client_streams,
            },
        }
    }

    fn persist_only(&self) -> AudioReply {
        match self.config.save() {
            Ok(()) => AudioReply::Ok,
            Err(err) => AudioReply::Error {
                message: format!("failed to save audio config: {err}"),
            },
        }
    }

    async fn persist_and_reconcile(&self) -> AudioReply {
        if let Err(err) = self.config.save() {
            return AudioReply::Error {
                message: format!("failed to save audio config: {err}"),
            };
        }
        match reconcile::reconcile_all(&self.config).await {
            Ok(_) => AudioReply::Ok,
            Err(err) => AudioReply::Error {
                message: format!("PipeWire reconcile failed: {err}"),
            },
        }
    }
}

/// Runs the headless `de-audio` daemon until `SIGINT` or `SIGTERM`, cleaning up all
/// managed `de-audio.*` PipeWire nodes on exit.
pub(crate) async fn run_daemon() -> io::Result<()> {
    let server = IpcServer::bind_service("audio")
        .await
        .map_err(|err| io::Error::other(err.to_string()))?;
    tracing::info!(socket = %server.path().display(), "de-audio daemon listening");

    let engine = Arc::new(Mutex::new(AudioEngine::load()));
    engine.lock().await.startup_reconcile().await;

    let mut sigterm =
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())?;

    loop {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {
                tracing::info!("received SIGINT, shutting down de-audio");
                break;
            }
            _ = sigterm.recv() => {
                tracing::info!("received SIGTERM, shutting down de-audio");
                break;
            }
            accepted = server.accept() => {
                let Ok(conn) = accepted else {
                    continue;
                };
                let engine = Arc::clone(&engine);
                tokio::spawn(async move {
                    serve_connection(conn, engine).await;
                });
            }
        }
    }

    reconcile::cleanup_all().await;
    Ok(())
}

async fn serve_connection(mut conn: IpcConnection, engine: Arc<Mutex<AudioEngine>>) {
    while let Ok(Some(cmd)) = conn.recv::<AudioCommand>().await {
        let reply = engine.lock().await.handle(cmd).await;
        if conn.send(&reply).await.is_err() {
            break;
        }
    }
}
