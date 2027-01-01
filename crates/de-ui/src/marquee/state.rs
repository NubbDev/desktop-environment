use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Direction {
    Forward,
    Backward,
}

/// Private `Widget::Tree` state driving [`super::Marquee`] scrolling at display frame rate
/// with zero `RootMsg` emissions and zero layout invalidations.
#[derive(Debug)]
pub(super) struct MarqueeState {
    pub(super) overflow: f32,
    pub(super) offset: f32,
    direction: Direction,
    paused_since: Option<Instant>,
    last_tick: Option<Instant>,
}

impl Default for MarqueeState {
    fn default() -> Self {
        Self {
            overflow: 0.0,
            offset: 0.0,
            direction: Direction::Forward,
            paused_since: None,
            last_tick: None,
        }
    }
}

impl MarqueeState {
    pub(super) fn set_overflow(&mut self, overflow: f32) {
        let clamped = overflow.max(0.0);
        self.overflow = clamped;
        if clamped <= 0.5 {
            self.offset = 0.0;
            self.direction = Direction::Forward;
            self.paused_since = None;
            self.last_tick = None;
        } else if self.offset > clamped {
            self.offset = clamped;
        }
    }

    pub(super) fn is_overflowing(&self) -> bool {
        self.overflow > 0.5
    }

    /// Advances the ping-pong scroll position for frame timestamp `now`.
    /// Returns `true` if another redraw should be requested.
    pub(super) fn tick(&mut self, now: Instant, speed_px_per_sec: f32, pause: Duration) -> bool {
        if !self.is_overflowing() {
            return false;
        }

        let prev = self.last_tick.replace(now);
        let dt = prev
            .map(|t| now.saturating_duration_since(t).min(Duration::from_millis(50)))
            .unwrap_or(Duration::ZERO);

        if let Some(since) = self.paused_since {
            if now.saturating_duration_since(since) < pause {
                return true;
            }
            self.paused_since = None;
        } else if prev.is_none() {
            // Pause briefly at the start before beginning the first scroll.
            self.paused_since = Some(now);
            return true;
        }

        let delta = speed_px_per_sec * dt.as_secs_f32();
        match self.direction {
            Direction::Forward => {
                self.offset += delta;
                if self.offset >= self.overflow {
                    self.offset = self.overflow;
                    self.direction = Direction::Backward;
                    self.paused_since = Some(now);
                }
            }
            Direction::Backward => {
                self.offset -= delta;
                if self.offset <= 0.0 {
                    self.offset = 0.0;
                    self.direction = Direction::Forward;
                    self.paused_since = Some(now);
                }
            }
        }

        true
    }
}
