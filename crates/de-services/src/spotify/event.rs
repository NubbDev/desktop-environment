use super::SpotifyState;

/// Push events emitted by the Spotify MPRIS watcher.
#[derive(Debug, Clone)]
pub enum SpotifyEvent {
    /// Spotify is running and its playback/metadata state updated.
    Updated { state: SpotifyState },
    /// Spotify exited or disconnected from D-Bus.
    Closed,
}

/// Playback control commands sent directly to Spotify over session D-Bus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpotifyCommand {
    PlayPause,
    Next,
    Previous,
}
