use de_core::SharedStore;
use de_services::SystemState;
use de_ui::icons::system::{CpuIcon, GpuIcon, MemoryIcon};
use de_ui::{Icon, Tokens, interactive, measure, snappy};
use iced::alignment::Vertical;
use iced::font::Weight;
use iced::widget::text::{self, Shaping, Wrapping};
use iced::widget::{self, Row};
use iced::{Color, Element, Padding, Theme, color};

use crate::ui::style::{PILL_RADIUS, font_with_weight, pill_box, tokens};

/// Renders the CPU / RAM / GPU status pill; clicking opens the anchored `SystemPanel` popup.
pub(crate) fn system_pill<'a, M: Clone + 'a>(
    store: &'a SharedStore,
    pill_id: widget::Id,
    on_press: M,
) -> Element<'a, M, Theme, iced::Renderer> {
    let t = tokens();
    let sys = store.get::<SystemState>();

    let cpu_pct = sys.map_or(0.0, |s| s.cpu.usage * 100.0);
    let mem_pct = sys.map_or(0.0, |s| s.memory.usage * 100.0);
    let gpu_pct = sys.map_or(0.0, |s| f32::from(s.gpu.usage));

    let stats = Row::new()
        .spacing(6)
        .align_y(Vertical::Center)
        .push(stat_text(CpuIcon, cpu_pct, &t))
        .push(stat_text(MemoryIcon, mem_pct, &t))
        .push(stat_text(GpuIcon, gpu_pct, &t));

    let clickable = interactive(stats)
        .padding(Padding::ZERO)
        .hover_mode(snappy())
        .press_mode(snappy())
        .on_press(on_press)
        .style(move |_theme, interaction| {
            t.palette
                .ghost_surface(interaction, Some(t.palette.text_primary), PILL_RADIUS)
        });

    measure(pill_box(t.palette.text_primary, clickable))
        .id(pill_id)
        .into()
}

fn stat_text<'a, M: 'a>(
    icon: impl Icon,
    pct: f32,
    t: &Tokens,
) -> Element<'a, M, Theme, iced::Renderer> {
    let color = Some(color_for_usage(pct, t));
    text::Text::new(format!("{icon} {pct:.0}%"))
        .font(font_with_weight(Weight::Bold))
        .size(16)
        .wrapping(Wrapping::None)
        .shaping(Shaping::Advanced)
        .style(move |_theme: &Theme| text::Style { color })
        .into()
}

pub(super) fn color_for_usage(pct: f32, t: &Tokens) -> Color {
    if pct >= 90.0 {
        color!(0xbe5046)
    } else if pct >= 80.0 {
        t.palette.danger
    } else if pct >= 70.0 {
        color!(0xd19a66)
    } else if pct >= 50.0 {
        t.palette.warning
    } else {
        t.palette.text_primary
    }
}
