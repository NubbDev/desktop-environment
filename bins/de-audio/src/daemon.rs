use std::io;
use std::sync::Arc;
use std::time::Duration;

use de_ipc::{
    AppRouteRule, AudioCommand, AudioReply, AudioStateSnapshot, ChannelKind, IpcConnection,
    IpcServer, RecentAppInfo,
};
use tokio::sync::Mutex;

use crate::config::AudioConfig;
use crate::dsp::DspManager;
use crate::pipewire::{dump, reconcile, watch};
use crate::plugins::PluginCatalog;

/// Headless background engine owning all virtual audio channels, DSP chains, and PipeWire lifecycle.
pub(crate) struct AudioEngine {
    config: AudioConfig,
    recent_apps: Vec<RecentAppInfo>,
    catalog: PluginCatalog,
    dsp: DspManager,
}

impl AudioEngine {
    pub(crate) fn load() -> Self {
        let config = AudioConfig::load();
        let catalog = PluginCatalog::scan(&config.plugin_paths);
        Self {
            config,
            recent_apps: Vec::new(),
            catalog,
            dsp: DspManager::default(),
        }
    }

    pub(crate) async fn startup_reconcile(&mut self) {
        if self.dsp.sync_channels(&self.config.channels) {
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
        match reconcile::reconcile_all(&self.config).await {
            Ok(graph) => {
                self.record_recent_apps(&graph.client_streams);
                reconcile::apply_app_routes(&self.config, &graph).await;
                tracing::info!(
                    channels = self.config.channels.len(),
                    managed = graph.managed_nodes.len(),
                    hardware = graph.hardware_nodes.len(),
                    streams = graph.client_streams.len(),
                    plugins = self.catalog.plugins.len(),
                    "PipeWire graph reconciled"
                );
            }
            Err(err) => {
                tracing::warn!(error = %err, "initial PipeWire reconcile failed");
            }
        }
    }

    pub(crate) fn shutdown_dsp(&mut self) {
        self.dsp.capture_all_states(&mut self.config.channels);
        let _ = self.config.save();
        self.dsp.shutdown_all();
    }

    /// Triggered by `pw-mon` whenever PipeWire creates new nodes/ports.
    pub(crate) async fn on_pw_event(&mut self) {
        let Ok(graph) = dump::inspect_graph().await else {
            return;
        };
        self.record_recent_apps(&graph.client_streams);
        reconcile::apply_app_routes(&self.config, &graph).await;
    }

    fn record_recent_apps(&mut self, streams: &[de_ipc::ClientStreamInfo]) {
        for s in streams {
            let kind = if s.media_class == "Stream/Output/Audio" {
                ChannelKind::Playback
            } else {
                ChannelKind::Capture
            };
            let already = self.recent_apps.iter().any(|r| {
                r.kind == kind && r.app_name.eq_ignore_ascii_case(&s.app_name)
            });
            if !already {
                self.recent_apps.push(RecentAppInfo {
                    app_name: s.app_name.clone(),
                    node_name: s.node_name.clone(),
                    kind,
                });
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
                self.sync_dsp_and_reconcile().await
            }
            AudioCommand::DeleteChannel { id } => {
                if !self.config.delete_channel(&id) {
                    return AudioReply::Error {
                        message: format!("unknown channel `{id}`"),
                    };
                }
                self.dsp.sync_channels(&self.config.channels);
                self.persist_and_reconcile().await
            }
            AudioCommand::MoveChannel { from, to } => {
                if let Err(message) = self.config.move_channel(from, to) {
                    return AudioReply::Error { message };
                }
                self.persist_only()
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
                    Ok(stream) => {
                        self.config.set_app_route(AppRouteRule {
                            app_name: stream.app_name,
                            kind: ch.kind,
                            channel_id,
                        });
                        self.persist_only()
                    }
                    Err(err) => AudioReply::Error {
                        message: err.to_string(),
                    },
                }
            }
            AudioCommand::UnrouteClient {
                client_node,
                channel_id,
            } => {
                let Some(ch) = self.config.channels.iter().find(|c| c.id == channel_id).cloned()
                else {
                    return AudioReply::Error {
                        message: format!("unknown channel `{channel_id}`"),
                    };
                };
                match reconcile::unroute_client(&client_node, &ch).await {
                    Ok(matched) => {
                        if let Some(stream) = matched {
                            self.config.remove_app_route(&stream.app_name, ch.kind);
                            self.config.remove_app_route(&stream.node_name, ch.kind);
                        } else {
                            self.config.remove_app_route(&client_node, ch.kind);
                        }
                        self.persist_only()
                    }
                    Err(err) => AudioReply::Error {
                        message: err.to_string(),
                    },
                }
            }
            AudioCommand::SetAppRoute {
                app_name,
                kind,
                channel_id,
            } => {
                let Some(ch) = self.config.channels.iter().find(|c| c.id == channel_id).cloned()
                else {
                    return AudioReply::Error {
                        message: format!("unknown channel `{channel_id}`"),
                    };
                };
                self.config.set_app_route(AppRouteRule {
                    app_name: app_name.clone(),
                    kind,
                    channel_id,
                });
                let _ = reconcile::route_client(&app_name, &ch).await;
                self.persist_only()
            }
            AudioCommand::RemoveAppRoute { app_name, kind } => {
                if let Some(ch_id) = self.config.remove_app_route(&app_name, kind)
                    && let Some(ch) = self.config.channels.iter().find(|c| c.id == ch_id).cloned()
                {
                    let _ = reconcile::unroute_client(&app_name, &ch).await;
                }
                self.persist_only()
            }
            AudioCommand::SetVolume { channel_id, volume } => {
                let Some(ch) = self.config.channel_mut(&channel_id) else {
                    return AudioReply::Error {
                        message: format!("unknown channel `{channel_id}`"),
                    };
                };
                ch.volume = volume.clamp(0.0, 2.0);
                self.dsp.set_gain(&channel_id, ch.volume, ch.muted);
                self.persist_only()
            }
            AudioCommand::SetMuted { channel_id, muted } => {
                let Some(ch) = self.config.channel_mut(&channel_id) else {
                    return AudioReply::Error {
                        message: format!("unknown channel `{channel_id}`"),
                    };
                };
                ch.muted = muted;
                self.dsp.set_gain(&channel_id, ch.volume, ch.muted);
                self.persist_only()
            }
            AudioCommand::AddPluginSlot { channel_id, slot } => {
                self.dsp.capture_all_states(&mut self.config.channels);
                if let Err(message) = self.config.add_plugin(&channel_id, slot) {
                    return AudioReply::Error { message };
                }
                if let Some(ch) = self.config.channels.iter().find(|c| c.id == channel_id) {
                    self.dsp.update_chain(ch);
                }
                self.persist_only()
            }
            AudioCommand::RemovePluginSlot { channel_id, index } => {
                self.dsp.capture_all_states(&mut self.config.channels);
                if let Err(message) = self.config.remove_plugin(&channel_id, index) {
                    return AudioReply::Error { message };
                }
                if let Some(ch) = self.config.channels.iter().find(|c| c.id == channel_id) {
                    self.dsp.update_chain(ch);
                }
                self.persist_only()
            }
            AudioCommand::MovePluginSlot {
                channel_id,
                from,
                to,
            } => {
                self.dsp.capture_all_states(&mut self.config.channels);
                if let Err(message) = self.config.move_plugin(&channel_id, from, to) {
                    return AudioReply::Error { message };
                }
                if let Some(ch) = self.config.channels.iter().find(|c| c.id == channel_id) {
                    self.dsp.update_chain(ch);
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
                self.dsp.set_bypass(&channel_id, index, bypassed);
                self.persist_only()
            }
            AudioCommand::RescanPlugins => {
                self.catalog = PluginCatalog::scan(&self.config.plugin_paths);
                AudioReply::Ok
            }
            AudioCommand::AddPluginPath { format, path } => {
                if let Err(message) = self.config.add_plugin_path(format, path) {
                    return AudioReply::Error { message };
                }
                self.catalog = PluginCatalog::scan(&self.config.plugin_paths);
                self.persist_only()
            }
            AudioCommand::RemovePluginPath { format, path } => {
                self.config.remove_plugin_path(format, &path);
                self.catalog = PluginCatalog::scan(&self.config.plugin_paths);
                self.persist_only()
            }
            AudioCommand::OpenPluginGui { channel_id, index } => {
                let Some(ch) = self.config.channels.iter().find(|c| c.id == channel_id) else {
                    return AudioReply::Error {
                        message: format!("unknown channel `{channel_id}`"),
                    };
                };
                let Some(slot) = ch.plugins.get(index) else {
                    return AudioReply::Error {
                        message: format!("plugin index {index} out of range"),
                    };
                };
                let title = format!("{} — {}", ch.name, slot.name);
                match self.dsp.open_gui(&channel_id, index, title) {
                    Ok(()) => AudioReply::Ok,
                    Err(message) => AudioReply::Error { message },
                }
            }
            AudioCommand::ClosePluginGui { channel_id, index } => {
                self.dsp.close_gui(&channel_id, index);
                self.dsp.capture_all_states(&mut self.config.channels);
                self.persist_only()
            }
            AudioCommand::SavePluginStates => {
                self.dsp.capture_all_states(&mut self.config.channels);
                self.persist_only()
            }
            AudioCommand::SyncPipeWire => match reconcile::reconcile_all(&self.config).await {
                Ok(graph) => {
                    self.record_recent_apps(&graph.client_streams);
                    reconcile::apply_app_routes(&self.config, &graph).await;
                    AudioReply::Ok
                }
                Err(err) => AudioReply::Error {
                    message: err.to_string(),
                },
            },
        }
    }

    async fn snapshot(&mut self) -> AudioReply {
        let graph = dump::inspect_graph().await.unwrap_or_default();
        self.record_recent_apps(&graph.client_streams);
        AudioReply::State {
            snapshot: AudioStateSnapshot {
                channels: self.config.channels.clone(),
                endpoints: self.config.endpoints.clone(),
                hardware_nodes: graph.hardware_nodes,
                client_streams: graph.client_streams,
                app_routes: self.config.app_routes.clone(),
                recent_apps: self.recent_apps.clone(),
                available_plugins: self.catalog.plugins.clone(),
                plugin_paths: self.config.plugin_paths.clone(),
                open_guis: self.dsp.open_guis(),
            },
        }
    }

    async fn sync_dsp_and_reconcile(&mut self) -> AudioReply {
        if self.dsp.sync_channels(&self.config.channels) {
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
        self.persist_and_reconcile().await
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
    let mut pw_events = watch::spawn_pw_watcher();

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
            Some(()) = pw_events.recv() => {
                engine.lock().await.on_pw_event().await;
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

    engine.lock().await.shutdown_dsp();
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
