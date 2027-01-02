use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use de_ipc::{IpcServer, ShellCommand, ShellReply};
use de_services::{WindowEvent, hyprland};
use futures_util::stream::{self, Stream};
use iced::Subscription;
use tokio::sync::{broadcast, mpsc};

static HUB: Mutex<Option<broadcast::Sender<ServiceEnvelope>>> = Mutex::new(None);
static NEXT_SEQ: AtomicU64 = AtomicU64::new(0);
static LAST_APPLIED: AtomicU64 = AtomicU64::new(0);

/// Monotonically sequenced wrapper so multi-monitor docks deduplicate shared events.
#[derive(Debug, Clone)]
pub(crate) struct ServiceEnvelope {
    pub seq: u64,
    pub event: ServiceEvent,
}

/// Background event stream consumed by `de-dock` (window list + IPC launcher toggles).
#[derive(Debug, Clone)]
pub(crate) enum ServiceEvent {
    Window { event: WindowEvent },
    Ipc { command: ShellCommand },
}

pub(crate) fn subscription() -> Subscription<ServiceEnvelope> {
    Subscription::run(service_stream)
}

pub(crate) fn claim_event(seq: u64) -> bool {
    LAST_APPLIED.fetch_max(seq, Ordering::AcqRel) < seq
}

fn service_stream() -> impl Stream<Item = ServiceEnvelope> {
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

fn subscribe_hub() -> broadcast::Receiver<ServiceEnvelope> {
    let mut guard = HUB.lock().expect("dock service hub lock poisoned");
    if let Some(tx) = guard.as_ref() {
        return tx.subscribe();
    }

    let (tx, rx) = broadcast::channel(64);
    spawn_windows(tx.clone());
    spawn_ipc(tx.clone());
    *guard = Some(tx);
    rx
}

fn publish(tx: &broadcast::Sender<ServiceEnvelope>, event: ServiceEvent) {
    let seq = NEXT_SEQ.fetch_add(1, Ordering::Relaxed) + 1;
    let _ = tx.send(ServiceEnvelope { seq, event });
}

fn spawn_windows(hub: broadcast::Sender<ServiceEnvelope>) {
    let (tx, mut rx) = mpsc::unbounded_channel();
    tokio::spawn(hyprland::watch_windows(tx));
    tokio::spawn(async move {
        while let Some(event) = rx.recv().await {
            publish(&hub, ServiceEvent::Window { event });
        }
    });
}

fn spawn_ipc(hub: broadcast::Sender<ServiceEnvelope>) {
    tokio::spawn(async move {
        let server = match IpcServer::bind_service("dock").await {
            Ok(server) => server,
            Err(err) => {
                tracing::warn!(error = %err, "failed to bind de-dock IPC socket");
                return;
            }
        };
        tracing::info!(path = %server.path().display(), "de-dock IPC server listening");

        loop {
            let Ok(mut conn) = server.accept().await else {
                continue;
            };
            let hub = hub.clone();
            tokio::spawn(async move {
                while let Ok(Some(cmd)) = conn.recv::<ShellCommand>().await {
                    let reply = match &cmd {
                        ShellCommand::Ping => ShellReply::Pong,
                        _ => {
                            publish(&hub, ServiceEvent::Ipc { command: cmd });
                            ShellReply::Ok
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
