use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use de_ipc::{IpcServer, WallpaperCommand, WallpaperReply};
use futures_util::stream::{self, Stream};
use iced::Subscription;
use tokio::sync::broadcast;

use crate::config::WallpaperConfig;

static HUB: Mutex<Option<broadcast::Sender<IpcEnvelope>>> = Mutex::new(None);
static NEXT_SEQ: AtomicU64 = AtomicU64::new(0);
static LAST_APPLIED: AtomicU64 = AtomicU64::new(0);

/// Monotonically sequenced IPC command wrapper so multi-monitor surfaces deduplicate updates.
#[derive(Debug, Clone)]
pub(crate) struct IpcEnvelope {
    pub seq: u64,
    pub command: WallpaperCommand,
}

pub(crate) fn subscription() -> Subscription<IpcEnvelope> {
    Subscription::run(ipc_stream)
}

pub(crate) fn claim_event(seq: u64) -> bool {
    LAST_APPLIED.fetch_max(seq, Ordering::AcqRel) < seq
}

fn ipc_stream() -> impl Stream<Item = IpcEnvelope> {
    let rx = subscribe_hub();
    stream::unfold(rx, |mut rx| async move {
        loop {
            match rx.recv().await {
                Ok(envelope) => return Some((envelope, rx)),
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(broadcast::error::RecvError::Closed) => return None,
            }
        }
    })
}

fn subscribe_hub() -> broadcast::Receiver<IpcEnvelope> {
    let mut guard = HUB.lock().expect("wallpaper IPC hub lock poisoned");
    if let Some(tx) = guard.as_ref() {
        return tx.subscribe();
    }

    let (tx, rx) = broadcast::channel(32);
    spawn_server(tx.clone());
    *guard = Some(tx);
    rx
}

fn spawn_server(hub: broadcast::Sender<IpcEnvelope>) {
    tokio::spawn(async move {
        let server = match IpcServer::bind_service("wallpaper").await {
            Ok(server) => server,
            Err(err) => {
                tracing::warn!(error = %err, "failed to bind de-wallpaper IPC socket");
                return;
            }
        };
        tracing::info!(path = %server.path().display(), "de-wallpaper IPC server listening");

        loop {
            let Ok(mut conn) = server.accept().await else {
                continue;
            };
            let hub = hub.clone();
            tokio::spawn(async move {
                while let Ok(Some(command)) = conn.recv::<WallpaperCommand>().await {
                    let reply = match &command {
                        WallpaperCommand::Ping => WallpaperReply::Pong,
                        WallpaperCommand::GetConfig => {
                            let cfg = WallpaperConfig::load();
                            match serde_json::to_string_pretty(&cfg) {
                                Ok(json) => WallpaperReply::Config { json },
                                Err(err) => WallpaperReply::Error {
                                    message: err.to_string(),
                                },
                            }
                        }
                        _ => {
                            let seq = NEXT_SEQ.fetch_add(1, Ordering::Relaxed) + 1;
                            let _ = hub.send(IpcEnvelope { seq, command });
                            WallpaperReply::Ok
                        }
                    };
                    if conn.send(&reply).await.is_err() {
                        break;
                    }
                }
            });
        }
    });
}
