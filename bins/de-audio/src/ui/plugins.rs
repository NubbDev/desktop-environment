use de_ipc::{AudioStateSnapshot, ChannelFormat, ChannelKind, ChannelSpec, PluginSlot};
use iced::widget::{button, column, container, pick_list, row, scrollable, text, Space};
use iced::{Alignment, Element, Length, Padding};

use super::state::UiMessage;
use super::style;

/// Renders the dedicated linear Plugin Chain editor page with a channel selector dropdown.
pub(crate) fn view<'a>(
    snapshot: &'a AudioStateSnapshot,
    selected_channel_id: Option<&'a str>,
) -> Element<'a, UiMessage> {
    let p = style::tokens().palette;

    if snapshot.channels.is_empty() {
        return container(
            column![
                text("No virtual channels available")
                    .size(16)
                    .font(style::bold_font())
                    .color(p.text_primary),
                text("Create a channel with `+ Channel` first to build its linear plugin chain.")
                    .size(12)
                    .color(p.text_secondary),
            ]
            .spacing(6)
            .align_x(Alignment::Center),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .into();
    }

    let active_ch = selected_channel_id
        .and_then(|id| snapshot.channels.iter().find(|c| c.id == id))
        .unwrap_or(&snapshot.channels[0]);

    let accent = match active_ch.kind {
        ChannelKind::Playback => p.accent,
        ChannelKind::Capture => p.success,
    };

    let options: Vec<String> = snapshot.channels.iter().map(channel_option_label).collect();
    let selected_label = channel_option_label(active_ch);
    let id_by_label: Vec<(String, String)> = snapshot
        .channels
        .iter()
        .map(|c| (channel_option_label(c), c.id.clone()))
        .collect();

    let channel_picker = pick_list(options, Some(selected_label), move |choice| {
        let id = id_by_label
            .iter()
            .find(|(lbl, _)| lbl == &choice)
            .map(|(_, id)| id.clone())
            .unwrap_or_default();
        UiMessage::SelectPluginChannel { channel_id: id }
    })
    .width(Length::Fixed(300.0))
    .text_size(13)
    .style(style::endpoint_pick_list);

    let format_note = match active_ch.format {
        ChannelFormat::Mono => "Strict Mono bus — only mono-compatible plugins allowed",
        ChannelFormat::Stereo => "Strict Stereo bus — only stereo-compatible plugins allowed",
    };

    let add_btn = button(text("+ Add Plugin Slot").size(12).font(style::bold_font()))
        .padding(Padding::from([6, 14]))
        .style(style::chip_button(true, accent))
        .on_press(UiMessage::AddPlaceholderPlugin {
            channel_id: active_ch.id.clone(),
        });

    let toolbar = container(
        row![
            text("CHANNEL")
                .size(11)
                .font(style::bold_font())
                .color(p.text_muted),
            channel_picker,
            text(format_note).size(11).color(p.text_secondary),
            Space::new().width(Length::Fill),
            add_btn,
        ]
        .spacing(12)
        .align_y(Alignment::Center),
    )
    .padding(12)
    .width(Length::Fill)
    .style(style::subtle_card);

    let mut slots_col = column![].spacing(8);
    if active_ch.plugins.is_empty() {
        slots_col = slots_col.push(
            container(
                column![
                    text(format!("{} has no plugins yet", active_ch.name))
                        .size(14)
                        .font(style::bold_font())
                        .color(p.text_primary),
                    text("Audio passes cleanly through in order: Slot 0 → Slot 1 → Slot 2. Click `+ Add Plugin Slot` to test ordering (Phase 3 wires in CLAP/VST3 scanning & native plugin GUIs).")
                        .size(12)
                        .color(p.text_muted),
                ]
                .spacing(6),
            )
            .padding(20)
            .width(Length::Fill)
            .style(style::subtle_card),
        );
    } else {
        let total = active_ch.plugins.len();
        for (idx, slot) in active_ch.plugins.iter().enumerate() {
            slots_col = slots_col.push(plugin_slot_row(active_ch, idx, total, slot, accent));
        }
    }

    container(
        column![
            toolbar,
            text(format!(
                "LINEAR DSP CHAIN — {} ({} slots)",
                active_ch.name.to_uppercase(),
                active_ch.plugins.len()
            ))
            .size(11)
            .font(style::bold_font())
            .color(p.text_secondary),
            scrollable(slots_col).height(Length::Fill),
        ]
        .spacing(12)
        .height(Length::Fill),
    )
    .padding(14)
    .width(Length::Fill)
    .height(Length::Fill)
    .style(style::strip_card(accent))
    .into()
}

fn channel_option_label(ch: &ChannelSpec) -> String {
    let kind = match ch.kind {
        ChannelKind::Playback => "Playback",
        ChannelKind::Capture => "Capture",
    };
    let fmt = match ch.format {
        ChannelFormat::Mono => "Mono",
        ChannelFormat::Stereo => "Stereo",
    };
    format!("{}  ({kind} • {fmt})", ch.name)
}

fn plugin_slot_row<'a>(
    ch: &'a ChannelSpec,
    idx: usize,
    total: usize,
    slot: &'a PluginSlot,
    accent: iced::Color,
) -> Element<'a, UiMessage> {
    let p = style::tokens().palette;

    let bypass_btn = button(
        text(if slot.bypassed { "BYPASSED" } else { "ACTIVE" })
            .size(11)
            .font(style::bold_font()),
    )
    .padding(Padding::from([4, 10]))
    .style(style::chip_button(!slot.bypassed, accent))
    .on_press(UiMessage::TogglePluginBypass {
        channel_id: ch.id.clone(),
        index: idx,
        bypassed: !slot.bypassed,
    });

    let mut up_btn = button(text("▲").size(11))
        .padding(Padding::from([4, 8]))
        .style(style::chip_button(false, p.text_secondary));
    if idx > 0 {
        up_btn = up_btn.on_press(UiMessage::MovePlugin {
            channel_id: ch.id.clone(),
            from: idx,
            to: idx - 1,
        });
    }

    let mut down_btn = button(text("▼").size(11))
        .padding(Padding::from([4, 8]))
        .style(style::chip_button(false, p.text_secondary));
    if idx + 1 < total {
        down_btn = down_btn.on_press(UiMessage::MovePlugin {
            channel_id: ch.id.clone(),
            from: idx,
            to: idx + 1,
        });
    }

    let rm_btn = button(text("Remove").size(11))
        .padding(Padding::from([4, 10]))
        .style(style::danger_button)
        .on_press(UiMessage::RemovePlugin {
            channel_id: ch.id.clone(),
            index: idx,
        });

    container(
        row![
            container(text(format!("SLOT {idx}")).size(10).font(style::bold_font()))
                .padding(Padding::from([4, 8]))
                .style(style::badge_box(if slot.bypassed {
                    p.text_muted
                } else {
                    accent
                })),
            column![
                text(&slot.name)
                    .size(14)
                    .font(style::bold_font())
                    .color(if slot.bypassed {
                        p.text_muted
                    } else {
                        p.text_primary
                    }),
                text(format!("{} • {}", slot.format.to_uppercase(), slot.id))
                    .size(10)
                    .color(p.text_muted),
            ]
            .spacing(2)
            .width(Length::Fill),
            bypass_btn,
            up_btn,
            down_btn,
            rm_btn,
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    )
    .padding(12)
    .width(Length::Fill)
    .style(style::strip_card(if slot.bypassed {
        p.border_subtle
    } else {
        accent
    }))
    .into()
}
