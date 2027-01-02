use std::time::Duration;

use iced_anim::animated::Mode;
use iced_anim::spring::Motion;

/// Quick spring for hover highlights, toggles, and press feedback.
pub fn snappy() -> Mode {
    Mode::Spring(Motion::default().with_duration(Duration::from_millis(160)))
}

/// Balanced spring for panels, pills, and cards.
pub fn smooth() -> Mode {
    Mode::Spring(Motion::default().with_duration(Duration::from_millis(260)))
}

/// Slower spring for larger surface reveals.
pub fn slow() -> Mode {
    Mode::Spring(Motion::default().with_duration(Duration::from_millis(420)))
}

/// Playful bouncy spring for overlay entrances and exits (e.g. App Launcher).
pub fn bouncy() -> Mode {
    Mode::Spring(Motion::BOUNCY.with_duration(Duration::from_millis(340)))
}
