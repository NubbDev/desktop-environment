use de_core::SharedStore;
use de_services::ClockState;
use iced::font::Weight;
use iced::widget::text::{self, Wrapping};
use iced::{Element, Theme};

use crate::ui::style::{font_with_weight, pill_box, tokens};

/// Renders the `HH:MM AM/PM` time pill in One Dark Pro accent blue.
pub(crate) fn time_pill<'a, M: 'a>(
    store: &'a SharedStore,
) -> Element<'a, M, Theme, iced::Renderer> {
    let t = tokens();
    let label = store
        .get::<ClockState>()
        .map(|clock| clock.time_12h.as_str())
        .unwrap_or("--:-- --");

    let text_el = text::Text::new(label)
        .font(font_with_weight(Weight::Bold))
        .size(16)
        .wrapping(Wrapping::None)
        .style(move |_theme: &Theme| text::Style {
            color: Some(t.palette.accent),
        });

    pill_box(t.palette.accent, text_el)
}
