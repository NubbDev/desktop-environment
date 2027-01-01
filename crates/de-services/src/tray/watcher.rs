use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use tokio::sync::mpsc;
use zbus::interface;
use zbus::message::Header;
use zbus::object_server::SignalEmitter;

pub(crate) const WATCHER_BUS: &str = "org.kde.StatusNotifierWatcher";
pub(crate) const WATCHER_PATH: &str = "/StatusNotifierWatcher";

#[derive(Debug, Clone)]
pub(crate) enum WatcherCommand {
    Registered { service: String, object_path: String },
    Unregistered { service: String },
}

/// D-Bus server implementing `org.kde.StatusNotifierWatcher` so apps like Discord, Steam,
/// Spotify, and OBS register their tray items directly with `de-shell`.
pub(crate) struct StatusNotifierWatcher {
    items: Arc<Mutex<BTreeSet<String>>>,
    tx: mpsc::UnboundedSender<WatcherCommand>,
}

impl StatusNotifierWatcher {
    pub(crate) fn new(
        items: Arc<Mutex<BTreeSet<String>>>,
        tx: mpsc::UnboundedSender<WatcherCommand>,
    ) -> Self {
        Self { items, tx }
    }
}

#[interface(name = "org.kde.StatusNotifierWatcher")]
impl StatusNotifierWatcher {
    async fn register_status_notifier_item(
        &self,
        service_or_path: &str,
        #[zbus(header)] header: Header<'_>,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) {
        let sender = header
            .sender()
            .map(|s| s.to_string())
            .unwrap_or_default();

        let (service, object_path) = parse_registration(service_or_path, &sender);
        if service.is_empty() {
            return;
        }

        let key = format!("{service}{object_path}");
        {
            let mut guard = self.items.lock().expect("watcher items lock poisoned");
            guard.insert(key.clone());
        }

        let _ = Self::status_notifier_item_registered(&emitter, &key).await;
        let _ = self.tx.send(WatcherCommand::Registered {
            service,
            object_path,
        });
    }

    async fn register_status_notifier_host(
        &self,
        _service: &str,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) {
        let _ = Self::status_notifier_host_registered(&emitter).await;
    }

    #[zbus(property)]
    fn registered_status_notifier_items(&self) -> Vec<String> {
        self.items
            .lock()
            .expect("watcher items lock poisoned")
            .iter()
            .cloned()
            .collect()
    }

    #[zbus(property)]
    fn is_status_notifier_host_registered(&self) -> bool {
        true
    }

    #[zbus(property)]
    fn protocol_version(&self) -> i32 {
        0
    }

    #[zbus(signal)]
    async fn status_notifier_item_registered(
        emitter: &SignalEmitter<'_>,
        service: &str,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn status_notifier_item_unregistered(
        emitter: &SignalEmitter<'_>,
        service: &str,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn status_notifier_host_registered(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}

/// Splits an SNI registration argument into `(bus_name, object_path)`.
pub(crate) fn parse_registration(arg: &str, sender: &str) -> (String, String) {
    let trimmed = arg.trim();
    if trimmed.starts_with('/') {
        (sender.to_string(), trimmed.to_string())
    } else if let Some((svc, path)) = trimmed.split_once('/') {
        (svc.to_string(), format!("/{path}"))
    } else {
        (trimmed.to_string(), "/StatusNotifierItem".to_string())
    }
}
