mod event;
mod state;

use std::collections::HashMap;
use std::time::{Duration, Instant};

use futures_util::StreamExt;
use tokio::sync::mpsc;
use zbus::fdo::{DBusProxy, PropertiesProxy};
use zbus::names::InterfaceName;
use zbus::zvariant::OwnedValue;
use zbus::{Connection, Proxy};

pub use event::{SpotifyCommand, SpotifyEvent};
pub use state::SpotifyState;

const SPOTIFY_BUS: &str = "org.mpris.MediaPlayer2.spotify";
const MPRIS_PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER_IFACE: &str = "org.mpris.MediaPlayer2.Player";

/// Sends a playback command (`PlayPause`, `Next`, `Previous`) to Spotify over session D-Bus.
pub async fn send_command(cmd: SpotifyCommand) -> zbus::Result<()> {
    let conn = Connection::session().await?;
    let proxy = Proxy::new(&conn, SPOTIFY_BUS, MPRIS_PATH, PLAYER_IFACE).await?;
    let method = match cmd {
        SpotifyCommand::PlayPause => "PlayPause",
        SpotifyCommand::Next => "Next",
        SpotifyCommand::Previous => "Previous",
    };
    proxy.call_noreply(method, &()).await
}

/// Watches Spotify's MPRIS D-Bus interface using push signals (`NameOwnerChanged`,
/// `PropertiesChanged`, and `Seeked`) at 0% idle CPU.
pub async fn watch(tx: mpsc::UnboundedSender<SpotifyEvent>) {
    let Ok(conn) = Connection::session().await else {
        tracing::warn!("failed to connect to session D-Bus for Spotify watcher");
        return;
    };

    if let Ok(state) = fetch_state(&conn).await
        && tx.send(SpotifyEvent::Updated { state }).is_err()
    {
        return;
    }

    let Ok(dbus) = DBusProxy::new(&conn).await else {
        return;
    };
    let Ok(mut owner_stream) = dbus.receive_name_owner_changed().await else {
        return;
    };

    let Ok(props_proxy) = PropertiesProxy::builder(&conn)
        .destination(SPOTIFY_BUS)
        .and_then(|b| b.path(MPRIS_PATH))
        .expect("static Spotify D-Bus destination and path are valid")
        .build()
        .await
    else {
        return;
    };
    let Ok(mut props_stream) = props_proxy.receive_properties_changed().await else {
        return;
    };

    let Ok(player_proxy) = Proxy::new(&conn, SPOTIFY_BUS, MPRIS_PATH, PLAYER_IFACE).await else {
        return;
    };
    let Ok(mut seeked_stream) = player_proxy.receive_signal("Seeked").await else {
        return;
    };

    loop {
        tokio::select! {
            Some(signal) = owner_stream.next() => {
                let Ok(args) = signal.args() else { continue; };
                if args.name().as_str() != SPOTIFY_BUS {
                    continue;
                }
                let event = if args.new_owner().is_none() {
                    SpotifyEvent::Closed
                } else if let Ok(state) = fetch_state(&conn).await {
                    SpotifyEvent::Updated { state }
                } else {
                    continue;
                };
                if tx.send(event).is_err() {
                    break;
                }
            }
            Some(signal) = props_stream.next() => {
                let Ok(args) = signal.args() else { continue; };
                if args.interface_name().as_str() != PLAYER_IFACE {
                    continue;
                }
                if let Ok(state) = fetch_state(&conn).await
                    && tx.send(SpotifyEvent::Updated { state }).is_err()
                {
                    break;
                }
            }
            Some(_signal) = seeked_stream.next() => {
                if let Ok(state) = fetch_state(&conn).await
                    && tx.send(SpotifyEvent::Updated { state }).is_err()
                {
                    break;
                }
            }
            else => break,
        }
    }
}

/// Reads the current Spotify playback + metadata snapshot once over session D-Bus.
pub async fn fetch_state(conn: &Connection) -> zbus::Result<SpotifyState> {
    let props_proxy = PropertiesProxy::builder(conn)
        .destination(SPOTIFY_BUS)?
        .path(MPRIS_PATH)?
        .build()
        .await?;

    let iface = InterfaceName::from_static_str_unchecked(PLAYER_IFACE);
    let all = props_proxy.get_all(iface).await?;

    let is_playing = all
        .get("PlaybackStatus")
        .and_then(|v| String::try_from(v.clone()).ok())
        .is_some_and(|status| status == "Playing");

    let position = all
        .get("Position")
        .and_then(value_to_micros)
        .map(Duration::from_micros)
        .unwrap_or(Duration::ZERO);

    let metadata = all
        .get("Metadata")
        .and_then(|v| HashMap::<String, OwnedValue>::try_from(v.clone()).ok())
        .unwrap_or_default();

    let track_id = metadata
        .get("mpris:trackid")
        .and_then(|v| String::try_from(v.clone()).ok())
        .and_then(|s| s.rsplit('/').next().map(str::to_string))
        .unwrap_or_default();

    let title = metadata
        .get("xesam:title")
        .and_then(|v| String::try_from(v.clone()).ok())
        .unwrap_or_default();

    let artists = metadata
        .get("xesam:artist")
        .and_then(|v| Vec::<String>::try_from(v.clone()).ok())
        .unwrap_or_default();

    let album = metadata
        .get("xesam:album")
        .and_then(|v| String::try_from(v.clone()).ok())
        .filter(|s| !s.is_empty());

    let art_url = metadata
        .get("mpris:artUrl")
        .and_then(|v| String::try_from(v.clone()).ok())
        .filter(|s| !s.is_empty());

    let duration = metadata
        .get("mpris:length")
        .and_then(value_to_micros)
        .map(Duration::from_micros)
        .unwrap_or(Duration::ZERO);

    Ok(SpotifyState {
        track_id,
        title,
        artists,
        album,
        art_url,
        duration,
        is_playing,
        position,
        synced_at: Instant::now(),
    })
}

fn value_to_micros(val: &OwnedValue) -> Option<u64> {
    if let Ok(v) = u64::try_from(val.clone()) {
        return Some(v);
    }
    if let Ok(v) = i64::try_from(val.clone()) {
        return u64::try_from(v).ok();
    }
    None
}
