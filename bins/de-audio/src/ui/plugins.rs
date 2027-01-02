use de_ipc::{
    AudioStateSnapshot, ChannelFormat, ChannelKind, ChannelSpec, PluginDescriptor, PluginFormat,
    PluginSlot,
};
use iced::widget::{button, column, container, pick_list, row, scrollable, text, text_input, Space};
use iced::{Alignment, Element, Length, Padding};

use super::state::UiMessage;
use super::style;

/// Local UI state for the Plugins tab (search filter & Carla-style custom folder drawer).
#[derive(Debug, Default, Clone)]
pub(crate) struct PluginBrowserState {
    pub search: String,
    pub paths_open: bool,
    pub new_path: String,
    pub new_path_format: PluginFormat,
}

/// Renders the dedicated linear Plugin Chain editor, strict Mono/Stereo plugin picker,
/// and Carla-style custom plugin folder manager.
pub(crate) fn view<'a>(
    snapshot: &'a AudioStateSnapshot,
    selected_channel_id: Option<&'a str>,
    browser: &'a PluginBrowserState,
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

    let mut root = column![toolbar_view(snapshot, active_ch, browser, accent)]
        .spacing(12)
        .height(Length::Fill);

    if browser.paths_open {
        root = root.push(plugin_paths_drawer(snapshot, browser, accent));
    }

    let workspace = row![
        chain_pane(active_ch, &snapshot.open_guis, accent),
        catalog_pane(active_ch, &snapshot.available_plugins, browser, accent),
    ]
    .spacing(14)
    .width(Length::Fill)
    .height(Length::Fill);

    root = root.push(workspace);

    container(root)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn toolbar_view<'a>(
    snapshot: &'a AudioStateSnapshot,
    active_ch: &'a ChannelSpec,
    browser: &'a PluginBrowserState,
    accent: iced::Color,
) -> Element<'a, UiMessage> {
    let p = style::tokens().palette;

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
    .width(Length::Fixed(290.0))
    .text_size(13)
    .style(style::endpoint_pick_list);

    let format_note = match active_ch.format {
        ChannelFormat::Mono => "Mono-only filter",
        ChannelFormat::Stereo => "Stereo-only filter",
    };

    container(
        row![
            text("CHANNEL")
                .size(11)
                .font(style::bold_font())
                .color(p.text_muted),
            channel_picker,
            container(text(format_note).size(10).font(style::bold_font()))
                .padding(Padding::from([3, 8]))
                .style(style::badge_box(accent)),
            Space::new().width(Length::Fill),
            button(text("Plugin Folders").size(12).font(style::bold_font()))
                .padding(Padding::from([6, 12]))
                .style(style::chip_button(browser.paths_open, p.accent))
                .on_press(UiMessage::TogglePluginPathsDrawer),
            button(text("Save States").size(12).font(style::bold_font()))
                .padding(Padding::from([6, 12]))
                .style(style::chip_button(false, p.success))
                .on_press(UiMessage::SavePluginStates),
            button(text("Rescan").size(12))
                .padding(Padding::from([6, 12]))
                .style(style::chip_button(false, p.text_secondary))
                .on_press(UiMessage::RescanPlugins),
        ]
        .spacing(10)
        .align_y(Alignment::Center),
    )
    .padding(10)
    .width(Length::Fill)
    .style(style::subtle_card)
    .into()
}

fn plugin_paths_drawer<'a>(
    snapshot: &'a AudioStateSnapshot,
    browser: &'a PluginBrowserState,
    accent: iced::Color,
) -> Element<'a, UiMessage> {
    let p = style::tokens().palette;
    let can_add = !browser.new_path.trim().is_empty();

    let mut add_btn = button(text("+ Add Folder").size(11).font(style::bold_font()))
        .padding(Padding::from([6, 12]))
        .style(style::chip_button(can_add, accent));
    if can_add {
        add_btn = add_btn.on_press(UiMessage::AddPluginPath);
    }

    let mut custom_list = column![].spacing(4);
    let clap_dirs = &snapshot.plugin_paths.extra_clap_dirs;
    let vst2_dirs = &snapshot.plugin_paths.extra_vst2_dirs;
    let vst3_dirs = &snapshot.plugin_paths.extra_vst3_dirs;

    if clap_dirs.is_empty() && vst2_dirs.is_empty() && vst3_dirs.is_empty() {
        custom_list = custom_list.push(
            text("No custom folders added yet. Default NixOS & Linux paths (~/.clap, ~/.vst, ~/.vst3, /run/current-system/sw/lib/{clap,vst,vst3}, $CLAP_PATH, $VST_PATH, $VST3_PATH) are always scanned.")
                .size(11)
                .color(p.text_muted),
        );
    } else {
        for dir in clap_dirs {
            custom_list = custom_list.push(path_chip_row(PluginFormat::Clap, dir));
        }
        for dir in vst2_dirs {
            custom_list = custom_list.push(path_chip_row(PluginFormat::Vst2, dir));
        }
        for dir in vst3_dirs {
            custom_list = custom_list.push(path_chip_row(PluginFormat::Vst3, dir));
        }
    }

    container(
        column![
            row![
                text("EXTRA PLUGIN FOLDERS")
                    .size(10)
                    .font(style::bold_font())
                    .color(p.text_muted),
                Space::new().width(Length::Fill),
                text(format!("{} plugins discovered", snapshot.available_plugins.len()))
                    .size(11)
                    .color(p.text_secondary),
            ]
            .align_y(Alignment::Center),
            row![
                button(text("CLAP").size(11))
                    .padding(Padding::from([6, 10]))
                    .style(style::chip_button(
                        browser.new_path_format == PluginFormat::Clap,
                        p.accent,
                    ))
                    .on_press(UiMessage::NewPluginPathFormatSelected {
                        format: PluginFormat::Clap,
                    }),
                button(text("VST2").size(11))
                    .padding(Padding::from([6, 10]))
                    .style(style::chip_button(
                        browser.new_path_format == PluginFormat::Vst2,
                        p.warning,
                    ))
                    .on_press(UiMessage::NewPluginPathFormatSelected {
                        format: PluginFormat::Vst2,
                    }),
                button(text("VST3").size(11))
                    .padding(Padding::from([6, 10]))
                    .style(style::chip_button(
                        browser.new_path_format == PluginFormat::Vst3,
                        p.success,
                    ))
                    .on_press(UiMessage::NewPluginPathFormatSelected {
                        format: PluginFormat::Vst3,
                    }),
                text_input("/nix/store/.../lib/clap or ~/my-plugins", &browser.new_path)
                    .on_input(|value| UiMessage::NewPluginPathChanged { value })
                    .on_submit(UiMessage::AddPluginPath)
                    .padding(7)
                    .size(12)
                    .style(style::dark_input)
                    .width(Length::Fill),
                add_btn,
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            custom_list,
        ]
        .spacing(8),
    )
    .padding(12)
    .width(Length::Fill)
    .style(style::strip_card(p.border_subtle))
    .into()
}

fn path_chip_row<'a>(format: PluginFormat, path: &'a str) -> Element<'a, UiMessage> {
    let p = style::tokens().palette;
    let badge_color = match format {
        PluginFormat::Clap => p.accent,
        PluginFormat::Vst2 => p.warning,
        PluginFormat::Vst3 => p.success,
    };

    row![
        container(text(format.as_str().to_uppercase()).size(9).font(style::bold_font()))
            .padding(Padding::from([2, 6]))
            .style(style::badge_box(badge_color)),
        text(path).size(11).color(p.text_primary).width(Length::Fill),
        button(text("×").size(11))
            .padding(Padding::from([2, 8]))
            .style(style::danger_button)
            .on_press(UiMessage::RemovePluginPath {
                format,
                path: path.to_string(),
            }),
    ]
    .spacing(8)
    .align_y(Alignment::Center)
    .into()
}

fn chain_pane<'a>(
    active_ch: &'a ChannelSpec,
    open_guis: &'a [(String, usize)],
    accent: iced::Color,
) -> Element<'a, UiMessage> {
    let p = style::tokens().palette;

    let mut slots_col = column![].spacing(8);
    if active_ch.plugins.is_empty() {
        slots_col = slots_col.push(
            container(
                column![
                    text(format!("{} has no plugins yet", active_ch.name))
                        .size(14)
                        .font(style::bold_font())
                        .color(p.text_primary),
                    text("Add compatible plugins from the right pane to build your linear chain (Slot 0 → Slot 1 → Slot 2).")
                        .size(12)
                        .color(p.text_muted),
                ]
                .spacing(6),
            )
            .padding(16)
            .width(Length::Fill)
            .style(style::subtle_card),
        );
    } else {
        let total = active_ch.plugins.len();
        for (idx, slot) in active_ch.plugins.iter().enumerate() {
            let gui_open = open_guis
                .iter()
                .any(|(ch_id, i)| ch_id == &active_ch.id && *i == idx);
            slots_col = slots_col.push(plugin_slot_row(active_ch, idx, total, slot, gui_open, accent));
        }
    }

    container(
        column![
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
        .spacing(10)
        .height(Length::Fill),
    )
    .padding(14)
    .width(Length::FillPortion(3))
    .height(Length::Fill)
    .style(style::strip_card(accent))
    .into()
}

fn catalog_pane<'a>(
    active_ch: &'a ChannelSpec,
    available: &'a [PluginDescriptor],
    browser: &'a PluginBrowserState,
    accent: iced::Color,
) -> Element<'a, UiMessage> {
    let p = style::tokens().palette;
    let query = browser.search.trim().to_ascii_lowercase();

    let compatible: Vec<&PluginDescriptor> = available
        .iter()
        .filter(|plug| plug.supports_format(active_ch.format))
        .filter(|plug| {
            query.is_empty()
                || plug.name.to_ascii_lowercase().contains(&query)
                || plug.vendor.to_ascii_lowercase().contains(&query)
                || plug.format.as_str().contains(&query)
        })
        .collect();

    let mut list = column![].spacing(6);
    if compatible.is_empty() {
        list = list.push(
            text("No matching plugins found. Try adjusting search or adding a folder in `Plugin Folders`.")
                .size(12)
                .color(p.text_muted),
        );
    } else {
        for plug in &compatible {
            let fmt_color = match plug.format {
                PluginFormat::Clap => p.accent,
                PluginFormat::Vst2 => p.warning,
                PluginFormat::Vst3 => p.success,
            };

            let add_btn = button(text("+ Add").size(11).font(style::bold_font()))
                .padding(Padding::from([4, 10]))
                .style(style::chip_button(false, accent))
                .on_press(UiMessage::AddPlugin {
                    channel_id: active_ch.id.clone(),
                    plugin: (*plug).clone(),
                });

            list = list.push(
                container(
                    row![
                        column![
                            row![
                                text(&plug.name)
                                    .size(12)
                                    .font(style::bold_font())
                                    .color(p.text_primary),
                                container(
                                    text(plug.format.as_str().to_uppercase())
                                        .size(9)
                                        .font(style::bold_font())
                                )
                                .padding(Padding::from([1, 5]))
                                .style(style::badge_box(fmt_color)),
                            ]
                            .spacing(6)
                            .align_y(Alignment::Center),
                            text(if plug.vendor.is_empty() {
                                &plug.bundle_path
                            } else {
                                &plug.vendor
                            })
                            .size(10)
                            .color(p.text_muted),
                        ]
                        .spacing(2)
                        .width(Length::Fill),
                        add_btn,
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                )
                .padding(8)
                .width(Length::Fill)
                .style(style::subtle_card),
            );
        }
    }

    container(
        column![
            text(format!("COMPATIBLE PLUGINS ({})", compatible.len()))
                .size(11)
                .font(style::bold_font())
                .color(p.text_secondary),
            text_input("Search CLAP / VST2 / VST3 plugins...", &browser.search)
                .on_input(|value| UiMessage::PluginSearchChanged { value })
                .padding(7)
                .size(12)
                .style(style::dark_input)
                .width(Length::Fill),
            scrollable(list).height(Length::Fill),
        ]
        .spacing(8)
        .height(Length::Fill),
    )
    .padding(14)
    .width(Length::FillPortion(2))
    .height(Length::Fill)
    .style(style::strip_card(p.border_subtle))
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
    gui_open: bool,
    accent: iced::Color,
) -> Element<'a, UiMessage> {
    let p = style::tokens().palette;

    let gui_btn = button(
        text(if gui_open { "Close UI" } else { "UI" })
            .size(11)
            .font(style::bold_font()),
    )
    .padding(Padding::from([4, 10]))
    .style(style::chip_button(gui_open, p.accent))
    .on_press(UiMessage::TogglePluginGui {
        channel_id: ch.id.clone(),
        index: idx,
        currently_open: gui_open,
    });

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
        .padding(Padding::from([4, 7]))
        .style(style::chip_button(false, p.text_secondary));
    if idx > 0 {
        up_btn = up_btn.on_press(UiMessage::MovePlugin {
            channel_id: ch.id.clone(),
            from: idx,
            to: idx - 1,
        });
    }

    let mut down_btn = button(text("▼").size(11))
        .padding(Padding::from([4, 7]))
        .style(style::chip_button(false, p.text_secondary));
    if idx + 1 < total {
        down_btn = down_btn.on_press(UiMessage::MovePlugin {
            channel_id: ch.id.clone(),
            from: idx,
            to: idx + 1,
        });
    }

    let rm_btn = button(text("×").size(12).font(style::bold_font()))
        .padding(Padding::from([4, 8]))
        .style(style::danger_button)
        .on_press(UiMessage::RemovePlugin {
            channel_id: ch.id.clone(),
            index: idx,
        });

    container(
        row![
            container(text(format!("{idx}")).size(10).font(style::bold_font()))
                .padding(Padding::from([4, 8]))
                .style(style::badge_box(if slot.bypassed {
                    p.text_muted
                } else {
                    accent
                })),
            column![
                text(&slot.name)
                    .size(13)
                    .font(style::bold_font())
                    .color(if slot.bypassed {
                        p.text_muted
                    } else {
                        p.text_primary
                    }),
                text(slot.format.to_uppercase())
                    .size(9)
                    .color(p.text_muted),
            ]
            .spacing(2)
            .width(Length::Fill),
            gui_btn,
            bypass_btn,
            up_btn,
            down_btn,
            rm_btn,
        ]
        .spacing(6)
        .align_y(Alignment::Center),
    )
    .padding(10)
    .width(Length::Fill)
    .style(style::strip_card(if slot.bypassed {
        p.border_subtle
    } else {
        accent
    }))
    .into()
}
