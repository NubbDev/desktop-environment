use iced_anim::Animated;
use iced_anim::animated::Mode;

/// Private `Widget::Tree` state for [`super::Reveal`].
pub struct State {
    pub(crate) progress: Animated<f32>,
    pub(crate) last_visible: bool,
    pub(crate) pending_hidden: bool,
}

impl State {
    pub(crate) fn new(visible: bool, animate_on_mount: bool, mode: Mode) -> Self {
        let initial = if visible && !animate_on_mount {
            1.0
        } else {
            0.0
        };
        let mut progress = Animated::new(initial, mode);
        if visible && animate_on_mount {
            progress.set_target(1.0);
        }

        Self {
            progress,
            last_visible: visible,
            pending_hidden: false,
        }
    }
}
