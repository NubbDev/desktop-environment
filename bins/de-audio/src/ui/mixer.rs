use de_ipc::{
    AppRouteRule, AudioStateSnapshot, ChannelFormat, ChannelKind, ChannelSpec, ClientStreamInfo,
    EndpointDirection, PortPair, RecentAppInfo,
};
use iced::widget::{button, column, container, pick_list, row, scrollable, slider, text, Space};
use iced::{Alignment, Element, Length, Padding};

use super::state::UiMessage;
use super::style;

const UNCONNECTED_LABEL: &str = "(Unconnected)";
const MAX_COLUMNS: usize = 3;

/// Renders the compact 3-column wrapping channel mixer grid (Output/Input, Gain, Apps & Auto-Route).
pub(crate) fn view<'a>(snapshot: &'a AudioStateSnapshot) -> Element<'a, UiMessage> {
    let p = style::tokens().palette;

    if snapshot.channels.is_empty() {
        return container(
            column![
                text("No virtual audio channels yet")
                    .size(16)
                    .font(style::bold_font())
                    .color(p.text_primary),
                text("Click `+ Channel` in the top bar to create Music, Games, or Microphone.")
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

    let total = snapshot.channels.len();
    let mut grid = column![].spacing(14).padding(Padding::from([4, 4]));

    for (row_idx, chunk) in snapshot.channels.chunks(MAX_COLUMNS).enumerate() {
        let mut grid_row = row![].spacing(14).width(Length::Fill);
        for (col_idx, ch) in chunk.iter().enumerate() {
            let idx = row_idx * MAX_COLUMNS + col_idx;
            grid_row = grid_row.push(channel_strip(
                ch,
                idx,
                total,
                &snapshot.endpoints,
                &snapshot.client_streams,
                &snapshot.app_routes,
                &snapshot.recent_apps,
            ));
        }
        // Pad incomplete rows with invisible equal-portion spacers so cards align cleanly in 3 columns.
        for _ in chunk.len()..MAX_COLUMNS {
            grid_row = grid_row.push(Space::new().width(Length::FillPortion(1)));
        }
        grid = grid.push(grid_row);
    }

    scrollable(grid)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn channel_strip<'a>(
    ch: &'a ChannelSpec,
    idx: usize,
    total: usize,
    endpoints: &'a [PortPair],
    streams: &'a [ClientStreamInfo],
    app_routes: &'a [AppRouteRule],
    recent_apps: &'a [RecentAppInfo],
) -> Element<'a, UiMessage> {
    let p = style::tokens().palette;
    let accent = match ch.kind {
        ChannelKind::Playback => p.accent,
        ChannelKind::Capture => p.success,
    };

    let header = strip_header(ch, idx, total, accent);
    let io_section = endpoint_switcher(ch, endpoints);
    let gain_section = volume_controls(ch, accent);
    let apps_section = client_router(ch, streams, app_routes, recent_apps, accent);

    container(
        column![header, io_section, gain_section, apps_section]
            .spacing(10)
            .width(Length::Fill),
    )
    .width(Length::FillPortion(1))
    .padding(12)
    .style(style::strip_card(accent))
    .into()
}

fn strip_header<'a>(
    ch: &'a ChannelSpec,
    idx: usize,
    total: usize,
    accent: iced::Color,
) -> Element<'a, UiMessage> {
    let p = style::tokens().palette;
    let kind_label = match ch.kind {
        ChannelKind::Playback => "PLAYBACK",
        ChannelKind::Capture => "CAPTURE",
    };
    let fmt_label = match ch.format {
        ChannelFormat::Mono => "MONO",
        ChannelFormat::Stereo => "STEREO",
    };

    let badges = row![
        container(text(kind_label).size(10).font(style::bold_font()))
            .padding(Padding::from([2, 6]))
            .style(style::badge_box(accent)),
        container(text(fmt_label).size(10).font(style::bold_font()))
            .padding(Padding::from([2, 6]))
            .style(style::badge_box(p.text_secondary)),
    ]
    .spacing(6);

    let mut left_btn = button(text("◀").size(10))
        .padding(Padding::from([2, 6]))
        .style(style::chip_button(false, p.text_secondary));
    if idx > 0 {
        left_btn = left_btn.on_press(UiMessage::MoveChannel {
            from: idx,
            to: idx - 1,
        });
    }

    let mut right_btn = button(text("▶").size(10))
        .padding(Padding::from([2, 6]))
        .style(style::chip_button(false, p.text_secondary));
    if idx + 1 < total {
        right_btn = right_btn.on_press(UiMessage::MoveChannel {
            from: idx,
            to: idx + 1,
        });
    }

    let del_btn = button(text("×").size(14).font(style::bold_font()))
        .padding(Padding::from([2, 8]))
        .style(style::danger_button)
        .on_press(UiMessage::DeleteChannel { id: ch.id.clone() });

    column![
        row![
            text(&ch.name)
                .size(15)
                .font(style::bold_font())
                .color(p.text_primary),
            Space::new().width(Length::Fill),
            left_btn,
            right_btn,
            del_btn,
        ]
        .spacing(4)
        .align_y(Alignment::Center),
        badges,
    ]
    .spacing(4)
    .into()
}

fn endpoint_switcher<'a>(ch: &'a ChannelSpec, endpoints: &'a [PortPair]) -> Element<'a, UiMessage> {
    let p = style::tokens().palette;
    let want_dir = match ch.kind {
        ChannelKind::Playback => EndpointDirection::Output,
        ChannelKind::Capture => EndpointDirection::Input,
    };
    let label = match ch.kind {
        ChannelKind::Playback => "OUTPUT DESTINATION",
        ChannelKind::Capture => "INPUT SOURCE",
    };

    let mut options: Vec<String> = vec![UNCONNECTED_LABEL.to_string()];
    for ep in endpoints {
        if ep.direction == want_dir {
            options.push(ep.name.clone());
        }
    }

    let selected = ch
        .target_endpoint
        .clone()
        .unwrap_or_else(|| UNCONNECTED_LABEL.to_string());
    let channel_id = ch.id.clone();

    let picker = pick_list(options, Some(selected), move |choice| {
        let endpoint_name = if choice == UNCONNECTED_LABEL {
            None
        } else {
            Some(choice)
        };
        UiMessage::SelectChannelEndpoint {
            channel_id: channel_id.clone(),
            endpoint_name,
        }
    })
    .width(Length::Fill)
    .text_size(12)
    .style(style::endpoint_pick_list);

    column![
        text(label).size(10).font(style::bold_font()).color(p.text_muted),
        picker,
    ]
    .spacing(4)
    .into()
}

fn volume_controls<'a>(ch: &'a ChannelSpec, accent: iced::Color) -> Element<'a, UiMessage> {
    let p = style::tokens().palette;
    let pct = (ch.volume * 100.0).round() as u32;
    let ch_id_change = ch.id.clone();
    let ch_id_release = ch.id.clone();

    let fader = slider(0.0..=1.5, ch.volume, move |v| UiMessage::SetVolumePreview {
        channel_id: ch_id_change.clone(),
        volume: v,
    })
    .step(0.01_f32)
    .on_release(UiMessage::CommitVolume {
        channel_id: ch_id_release,
    })
    .style(style::volume_slider(if ch.muted { p.danger } else { accent }));

    let mute_btn = button(
        text(if ch.muted { "MUTED" } else { "MUTE" })
            .size(10)
            .font(style::bold_font()),
    )
    .padding(Padding::from([3, 8]))
    .style(style::chip_button(ch.muted, p.danger))
    .on_press(UiMessage::ToggleMute {
        channel_id: ch.id.clone(),
        muted: !ch.muted,
    });

    container(
        column![
            row![
                text("GAIN").size(10).font(style::bold_font()).color(p.text_muted),
                Space::new().width(Length::Fill),
                text(format!("{pct}%"))
                    .size(12)
                    .font(style::bold_font())
                    .color(if ch.muted { p.danger } else { p.text_primary }),
                mute_btn,
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            fader,
        ]
        .spacing(6),
    )
    .padding(9)
    .style(style::subtle_card)
    .into()
}

fn client_router<'a>(
    ch: &'a ChannelSpec,
    streams: &'a [ClientStreamInfo],
    app_routes: &'a [AppRouteRule],
    recent_apps: &'a [RecentAppInfo],
    accent: iced::Color,
) -> Element<'a, UiMessage> {
    let p = style::tokens().palette;
    let want_class = match ch.kind {
        ChannelKind::Playback => "Stream/Output/Audio",
        ChannelKind::Capture => "Stream/Input/Audio",
    };

    let mut list = column![].spacing(4);
    let mut shown_names: Vec<String> = Vec::new();

    // 1. Live active PipeWire streams matching this channel's direction.
    for s in streams.iter().filter(|s| s.media_class == want_class) {
        shown_names.push(s.app_name.to_ascii_lowercase());
        let has_rule_here = app_routes.iter().any(|r| {
            r.kind == ch.kind
                && r.channel_id == ch.id
                && (r.app_name.eq_ignore_ascii_case(&s.app_name)
                    || r.app_name.eq_ignore_ascii_case(&s.node_name))
        });
        let is_routed_here =
            s.routed_channel.as_deref() == Some(ch.id.as_str()) || has_rule_here;

        let btn_label = if is_routed_here { "Routed ✓" } else { "Route" };
        let msg = if is_routed_here {
            UiMessage::UnrouteClient {
                client_selector: s.id.to_string(),
                channel_id: ch.id.clone(),
            }
        } else {
            UiMessage::RouteClient {
                client_selector: s.id.to_string(),
                channel_id: ch.id.clone(),
            }
        };

        let route_btn = button(text(btn_label).size(11).font(style::bold_font()))
            .padding(Padding::from([2, 8]))
            .style(style::chip_button(is_routed_here, accent))
            .on_press(msg);

        list = list.push(
            row![
                text(&s.app_name)
                    .size(12)
                    .color(p.text_primary)
                    .width(Length::Fill),
                route_btn,
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
    }

    // 2. Saved auto-route rules for this channel whose app is currently idle/silent.
    for rule in app_routes
        .iter()
        .filter(|r| r.kind == ch.kind && r.channel_id == ch.id)
    {
        let key = rule.app_name.to_ascii_lowercase();
        if shown_names.contains(&key) {
            continue;
        }
        shown_names.push(key);

        let route_btn = button(text("Routed ✓").size(11).font(style::bold_font()))
            .padding(Padding::from([2, 8]))
            .style(style::chip_button(true, accent))
            .on_press(UiMessage::RemoveAppRoute {
                app_name: rule.app_name.clone(),
                kind: ch.kind,
            });

        list = list.push(
            row![
                text(format!("{} (idle)", rule.app_name))
                    .size(11)
                    .color(p.text_secondary)
                    .width(Length::Fill),
                route_btn,
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
    }

    // 3. Recently seen apps (catches 1-2s notification pings like equibop!) not yet routed here.
    for recent in recent_apps.iter().filter(|r| r.kind == ch.kind) {
        let key = recent.app_name.to_ascii_lowercase();
        if shown_names.contains(&key) {
            continue;
        }
        shown_names.push(key);

        let route_btn = button(text("Route").size(11).font(style::bold_font()))
            .padding(Padding::from([2, 8]))
            .style(style::chip_button(false, accent))
            .on_press(UiMessage::SetAppRoute {
                app_name: recent.app_name.clone(),
                kind: ch.kind,
                channel_id: ch.id.clone(),
            });

        list = list.push(
            row![
                text(format!("{} (recent)", recent.app_name))
                    .size(11)
                    .color(p.text_muted)
                    .width(Length::Fill),
                route_btn,
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
    }

    if shown_names.is_empty() {
        list = list.push(
            text("No active or recent apps yet")
                .size(11)
                .color(p.text_muted),
        );
    }

    container(
        column![
            text("APPS & AUTO-ROUTE")
                .size(10)
                .font(style::bold_font())
                .color(p.text_muted),
            scrollable(list).height(Length::Fixed(104.0)),
        ]
        .spacing(6),
    )
    .padding(9)
    .style(style::subtle_card)
    .into()
}
