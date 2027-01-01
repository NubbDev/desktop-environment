mod icon;
mod item;
mod menu;
mod watcher;

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex};

use futures_util::StreamExt;
use tokio::sync::mpsc;
use zbus::fdo::DBusProxy;
use zbus::{Connection, Proxy};

pub use icon::resolve_icon_path;
pub use item::{TrayIconData, TrayItem, activate_item, force_kill_pid};
pub use menu::{TrayMenuItem, click_menu_item, fetch_menu};

use item::fetch_item;
use watcher::{StatusNotifierWatcher, WATCHER_BUS, WATCHER_PATH, WatcherCommand, parse_registration};

/// Shared registry of active system tray items suitable for `de_core::SharedStore`.
#[derive(Debug, Default, Clone)]
pub struct TrayState {
    pub items: Vec<TrayItem>,
}

/// Events emitted by [`watch`] whenever tray apps register, update, or exit.
#[derive(Debug, Clone)]
pub enum TrayEvent {
    Updated { items: Vec<TrayItem> },
}

/// Runs the `org.kde.StatusNotifierWatcher` D-Bus service (or attaches as a host if another
/// watcher already owns the bus name) and streams live [`TrayEvent`] snapshots.
pub async fn watch(tx: mpsc::UnboundedSender<TrayEvent>) {
    let Ok(conn) = Connection::session().await else {
        tracing::warn!("failed to connect to session D-Bus for system tray");
        return;
    };

    let (cmd_tx, mut cmd_rx) = mpsc::unbounded_channel();
    let registered_keys = Arc::new(Mutex::new(BTreeSet::<String>::new()));

    let watcher_iface = StatusNotifierWatcher::new(registered_keys.clone(), cmd_tx.clone());
    let own_watcher = conn
        .object_server()
        .at(WATCHER_PATH, watcher_iface)
        .await
        .is_ok()
        && conn.request_name(WATCHER_BUS).await.is_ok();

    if own_watcher {
        tracing::info!("registered org.kde.StatusNotifierWatcher on session D-Bus");
    } else {
        tracing::info!("attaching to existing org.kde.StatusNotifierWatcher as host");
        attach_existing_watcher(&conn, cmd_tx.clone()).await;
    }

    let Ok(dbus) = DBusProxy::new(&conn).await else {
        return;
    };
    let Ok(mut owner_stream) = dbus.receive_name_owner_changed().await else {
        return;
    };

    let mut items_by_key: BTreeMap<String, TrayItem> = BTreeMap::new();

    loop {
        tokio::select! {
            Some(cmd) = cmd_rx.recv() => {
                match cmd {
                    WatcherCommand::Registered { service, object_path } => {
                        match fetch_item(&conn, &service, &object_path).await {
                            Ok(item) => {
                                items_by_key.insert(item.key.clone(), item);
                                if emit(&tx, &items_by_key).is_err() {
                                    break;
                                }
                            }
                            Err(err) => {
                                tracing::debug!(service = %service, error = %err, "failed to fetch tray item");
                            }
                        }
                    }
                    WatcherCommand::Unregistered { service } => {
                        let before = items_by_key.len();
                        items_by_key.retain(|_, item| item.service != service);
                        {
                            let mut guard = registered_keys.lock().expect("watcher lock poisoned");
                            guard.retain(|k| !k.starts_with(&service));
                        }
                        if items_by_key.len() != before && emit(&tx, &items_by_key).is_err() {
                            break;
                        }
                    }
                }
            }
            Some(signal) = owner_stream.next() => {
                let Ok(args) = signal.args() else { continue; };
                if args.new_owner().is_none() {
                    let vanished = args.name().as_str().to_string();
                    let _ = cmd_tx.send(WatcherCommand::Unregistered { service: vanished });
                }
            }
            else => break,
        }
    }
}

async fn attach_existing_watcher(conn: &Connection, cmd_tx: mpsc::UnboundedSender<WatcherCommand>) {
    let Ok(proxy) = Proxy::new(conn, WATCHER_BUS, WATCHER_PATH, WATCHER_BUS).await else {
        return;
    };

    let host_name = format!("org.freedesktop.StatusNotifierHost-{}", std::process::id());
    let _ = proxy
        .call_noreply("RegisterStatusNotifierHost", &(host_name,))
        .await;

    if let Ok(existing) = proxy
        .get_property::<Vec<String>>("RegisteredStatusNotifierItems")
        .await
    {
        for entry in existing {
            let (service, object_path) = parse_registration(&entry, "");
            if !service.is_empty() {
                let _ = cmd_tx.send(WatcherCommand::Registered {
                    service,
                    object_path,
                });
            }
        }
    }

    let conn_clone = conn.clone();
    tokio::spawn(async move {
        let Ok(proxy) = Proxy::new(&conn_clone, WATCHER_BUS, WATCHER_PATH, WATCHER_BUS).await
        else {
            return;
        };
        let Ok(mut reg_stream) = proxy
            .receive_signal("StatusNotifierItemRegistered")
            .await
        else {
            return;
        };
        let Ok(mut unreg_stream) = proxy
            .receive_signal("StatusNotifierItemUnregistered")
            .await
        else {
            return;
        };

        loop {
            tokio::select! {
                Some(sig) = reg_stream.next() => {
                    if let Ok(entry) = sig.body().deserialize::<String>() {
                        let (service, object_path) = parse_registration(&entry, "");
                        if !service.is_empty()
                            && cmd_tx.send(WatcherCommand::Registered { service, object_path }).is_err()
                        {
                            break;
                        }
                    }
                }
                Some(sig) = unreg_stream.next() => {
                    if let Ok(entry) = sig.body().deserialize::<String>() {
                        let (service, _) = parse_registration(&entry, "");
                        if !service.is_empty()
                            && cmd_tx.send(WatcherCommand::Unregistered { service }).is_err()
                        {
                            break;
                        }
                    }
                }
                else => break,
            }
        }
    });
}

fn emit(
    tx: &mpsc::UnboundedSender<TrayEvent>,
    items_by_key: &BTreeMap<String, TrayItem>,
) -> Result<(), mpsc::error::SendError<TrayEvent>> {
    let mut items: Vec<TrayItem> = items_by_key.values().cloned().collect();
    items.sort_by(|a, b| a.id.cmp(&b.id).then_with(|| a.service.cmp(&b.service)));
    tx.send(TrayEvent::Updated { items })
}
