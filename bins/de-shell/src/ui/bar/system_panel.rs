use de_core::{ErasedWindow, build_window};
use de_services::SystemState;
use de_ui::{Tokens, animated_progress_bar, marquee};
use iced::alignment::Vertical;
use iced::font::Weight;
use iced::widget::text::{self, Wrapping};
use iced::widget::{Column, row, space};
use iced::{Border, Color, Element, Length, Theme};

use crate::ui::bar::system::color_for_usage;
use crate::ui::style::{PILL_RADIUS, font_with_weight, panel_box, tokens};

pub(super) const PANEL_WIDTH: u32 = 330;
pub(super) const PANEL_HEIGHT: u32 = 290;

const BAR_HEIGHT: f32 = 20.0;

struct SystemPanelState;

/// Builds the anchored `xdg_popup` displaying detailed CPU, Memory, GPU, and Network metrics
/// with `SplitText` contrast-inverting progress bars.
pub(super) fn build_system_panel() -> Box<dyn ErasedWindow<Theme, iced::Renderer>> {
    let t = tokens();
    build_window(SystemPanelState)
        .view(move |_state, store| {
            let sys = store.get::<SystemState>().cloned().unwrap_or_default();

            let cpu_pct = sys.cpu.usage * 100.0;
            let mem_pct = sys.memory.usage * 100.0;
            let gpu_pct = f32::from(sys.gpu.usage);

            let cpu_title = if sys.cpu.name.is_empty() {
                "CPU"
            } else {
                &sys.cpu.name
            };
            let gpu_title = if sys.gpu.name.is_empty() {
                "GPU"
            } else {
                &sys.gpu.name
            };

            let body = Column::new()
                .spacing(10)
                .push(header_row("System Monitor", &sys.network.interface, t))
                .push(metric_section(
                    "CPU",
                    cpu_title,
                    format!("{cpu_pct:.0}%  ·  {}", sys.cpu.speed_formatted()),
                    cpu_pct,
                    t,
                ))
                .push(metric_section(
                    "Memory",
                    "System RAM",
                    format!(
                        "{} / {}  ({mem_pct:.0}%)",
                        sys.memory.used_formatted(),
                        sys.memory.total_formatted()
                    ),
                    mem_pct,
                    t,
                ))
                .push(metric_section(
                    "GPU",
                    gpu_title,
                    format!(
                        "{gpu_pct:.0}%  ·  {} / {}",
                        sys.gpu.vram_used_formatted(),
                        sys.gpu.vram_total_formatted()
                    ),
                    gpu_pct,
                    t,
                ))
                .push(network_section(&sys, t));

            panel_box(t.palette.text_primary, body)
        })
        .build()
}

fn header_row<'a>(
    title: &'a str,
    iface: &str,
    t: Tokens,
) -> Element<'a, (), Theme, iced::Renderer> {
    row![
        text::Text::new(title)
            .font(font_with_weight(Weight::Bold))
            .size(15)
            .style(move |_: &Theme| text::Style {
                color: Some(t.palette.text_primary),
            }),
        space::horizontal(),
        text::Text::new(iface.to_string())
            .size(12)
            .style(move |_: &Theme| text::Style {
                color: Some(t.palette.text_muted),
            }),
    ]
    .align_y(Vertical::Center)
    .into()
}

fn metric_section<'a>(
    label: &'a str,
    subtitle: &str,
    bar_label: String,
    pct: f32,
    t: Tokens,
) -> Element<'a, (), Theme, iced::Renderer> {
    let bar_color = color_for_usage(pct, &t);
    let ratio = (pct / 100.0).clamp(0.0, 1.0);

    let title_row = row![
        text::Text::new(label)
            .font(font_with_weight(Weight::Bold))
            .size(13)
            .style(move |_: &Theme| text::Style {
                color: Some(t.palette.text_primary),
            }),
        space::horizontal(),
        marquee(
            text::Text::new(subtitle.to_string())
                .size(11)
                .wrapping(Wrapping::None)
                .style(move |_: &Theme| text::Style {
                    color: Some(t.palette.text_secondary),
                }),
        )
        .max_width(210.0),
    ]
    .align_y(Vertical::Center);

    let bar = animated_progress_bar(ratio)
        .width(Length::Fill)
        .height(Length::Fixed(BAR_HEIGHT))
        .background(Color::TRANSPARENT)
        .fill(bar_color)
        .border(Border {
            color: bar_color,
            width: 1.0,
            radius: PILL_RADIUS.into(),
        })
        .label(bar_label)
        .text_size(12)
        .font(font_with_weight(Weight::Bold))
        .text_before(t.palette.surface_overlay)
        .text_after(bar_color);

    Column::new().spacing(4).push(title_row).push(bar).into()
}

fn network_section(sys: &SystemState, t: Tokens) -> Element<'static, (), Theme, iced::Renderer> {
    let rates = row![
        text::Text::new("Network")
            .font(font_with_weight(Weight::Bold))
            .size(13)
            .style(move |_: &Theme| text::Style {
                color: Some(t.palette.text_primary),
            }),
        space::horizontal(),
        text::Text::new(format!("↓ {}", sys.network.rx_rate_formatted()))
            .font(font_with_weight(Weight::Bold))
            .size(12)
            .wrapping(Wrapping::None)
            .style(move |_: &Theme| text::Style {
                color: Some(t.palette.success),
            }),
        text::Text::new("  ").size(12),
        text::Text::new(format!("↑ {}", sys.network.tx_rate_formatted()))
            .font(font_with_weight(Weight::Bold))
            .size(12)
            .wrapping(Wrapping::None)
            .style(move |_: &Theme| text::Style {
                color: Some(t.palette.accent),
            }),
    ]
    .align_y(Vertical::Center);

    let totals = text::Text::new(format!(
        "Total: ↓ {}  ·  ↑ {}",
        sys.network.rx_total_formatted(),
        sys.network.tx_total_formatted()
    ))
    .size(11)
    .style(move |_: &Theme| text::Style {
        color: Some(t.palette.text_secondary),
    });

    Column::new().spacing(3).push(rates).push(totals).into()
}
