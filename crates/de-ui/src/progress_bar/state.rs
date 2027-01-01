use iced_anim::animated::Mode;
use iced_anim::{Animated, Event as AnimEvent};
use iced_core::text::paragraph;

/// Private `Widget::Tree` state driving [`super::AnimatedProgressBar`] at display frame rate
/// with zero messages and zero layout invalidations.
pub(super) struct ProgressState<P: paragraph::Paragraph> {
    pub(super) progress: Animated<f32>,
    pub(super) paragraph: paragraph::Plain<P>,
    pub(super) pending_redraw: bool,
}

impl<P: paragraph::Paragraph> ProgressState<P> {
    pub(super) fn new(initial: f32, mode: Mode) -> Self {
        Self {
            progress: Animated::new(initial.clamp(0.0, 1.0), mode),
            paragraph: paragraph::Plain::default(),
            pending_redraw: false,
        }
    }

    pub(super) fn set_target(&mut self, ratio: f32) {
        let clamped = ratio.clamp(0.0, 1.0);
        if (*self.progress.target() - clamped).abs() > 0.0005 {
            self.progress.set_target(clamped);
            self.pending_redraw = true;
        }
    }

    pub(super) fn tick(&mut self, now: std::time::Instant) -> bool {
        if self.progress.is_animating() {
            self.progress.update(AnimEvent::Tick(now));
        }
        self.progress.is_animating()
    }
}
