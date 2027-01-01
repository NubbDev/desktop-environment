use std::time::{Duration, Instant};

/// Dedicated Spotify playback snapshot stored in `SharedStore` and shared across apps.
#[derive(Debug, Clone)]
pub struct SpotifyState {
    pub track_id: String,
    pub title: String,
    pub artists: Vec<String>,
    pub album: Option<String>,
    pub art_url: Option<String>,
    pub duration: Duration,
    pub is_playing: bool,
    pub position: Duration,
    pub synced_at: Instant,
}

impl SpotifyState {
    /// Returns the primary artist name, if present.
    pub fn primary_artist(&self) -> Option<&str> {
        self.artists.first().map(String::as_str)
    }

    /// Computes the current playback position without polling D-Bus: advances smoothly
    /// while playing (clamped to `duration`) and freezes while paused.
    pub fn estimated_position(&self, now: Instant) -> Duration {
        if !self.is_playing {
            return self.position.min(self.duration);
        }
        let elapsed = now.saturating_duration_since(self.synced_at);
        let pos = self.position.saturating_add(elapsed);
        if self.duration.is_zero() {
            pos
        } else {
            pos.min(self.duration)
        }
    }

    /// Returns normalized playback progress in `0.0..=1.0`.
    pub fn progress(&self, now: Instant) -> f32 {
        if self.duration.is_zero() {
            return 0.0;
        }
        let pos = self.estimated_position(now).as_secs_f32();
        (pos / self.duration.as_secs_f32()).clamp(0.0, 1.0)
    }
}
