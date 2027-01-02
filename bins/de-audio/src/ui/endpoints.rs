use de_ipc::{AudioStateSnapshot, EndpointDirection, HardwareNodeInfo, PortPair};
use iced::widget::{button, column, container, row, scrollable, text, text_input, Space};
use iced::{Alignment, Element, Length, Padding};

use super::state::{NewEndpointForm, UiMessage};
use super::style;

/// Renders the Pro Audio hardware inspector and saved port-pair endpoint preset manager.
pub(crate) fn view<'a>(
    snapshot: &'a AudioStateSnapshot,
    form: &'a NewEndpointForm,
) -> Element<'a, UiMessage> {
    let left = saved_endpoints_pane(&snapshot.endpoints);
    let right = hardware_inspector_pane(&snapshot.hardware_nodes, form);

    row![left, right]
        .spacing(16)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn saved_endpoints_pane<'a>(endpoints: &'a [PortPair]) -> Element<'a, UiMessage> {
    let p = style::tokens().palette;

    let mut list = column![].spacing(8);
    if endpoints.is_empty() {
        list = list.push(
            text("No saved hardware endpoints yet. Pick a device & its working ports on the right.")
                .size(12)
                .color(p.text_muted),
        );
    } else {
        for ep in endpoints {
            let accent = match ep.direction {
                EndpointDirection::Output => p.accent,
                EndpointDirection::Input => p.success,
            };
            let dir_label = match ep.direction {
                EndpointDirection::Output => "OUTPUT",
                EndpointDirection::Input => "INPUT",
            };

            let del_btn = button(text("Delete").size(11))
                .padding(Padding::from([4, 10]))
                .style(style::danger_button)
                .on_press(UiMessage::DeleteEndpoint {
                    name: ep.name.clone(),
                });

            list = list.push(
                container(
                    column![
                        row![
                            text(&ep.name)
                                .size(14)
                                .font(style::bold_font())
                                .color(p.text_primary),
                            container(text(dir_label).size(10).font(style::bold_font()))
                                .padding(Padding::from([2, 6]))
                                .style(style::badge_box(accent)),
                            Space::new().width(Length::Fill),
                            del_btn,
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                        text(&ep.node_name).size(11).color(p.text_muted),
                        text(format!("Ports: {}", ep.ports.join(", ")))
                            .size(12)
                            .color(p.text_secondary),
                    ]
                    .spacing(4),
                )
                .padding(10)
                .width(Length::Fill)
                .style(style::subtle_card),
            );
        }
    }

    container(
        column![
            text(format!("SAVED ENDPOINTS ({})", endpoints.len()))
                .size(12)
                .font(style::bold_font())
                .color(p.text_secondary),
            scrollable(list).height(Length::Fill),
        ]
        .spacing(10),
    )
    .width(Length::FillPortion(2))
    .height(Length::Fill)
    .padding(14)
    .style(style::strip_card(p.border_subtle))
    .into()
}

fn hardware_inspector_pane<'a>(
    hardware: &'a [HardwareNodeInfo],
    form: &'a NewEndpointForm,
) -> Element<'a, UiMessage> {
    let p = style::tokens().palette;

    let mut nodes_col = column![].spacing(6);
    for hw in hardware {
        let is_selected = form.selected_node.as_deref() == Some(hw.node_name.as_str());
        let is_source = hw.media_class.contains("Source");
        let dir = if is_source {
            EndpointDirection::Input
        } else {
            EndpointDirection::Output
        };
        let accent = if is_source { p.success } else { p.accent };
        let port_count = if is_source {
            hw.output_ports.len()
        } else {
            hw.input_ports.len()
        };

        let btn = button(
            column![
                row![
                    text(&hw.description)
                        .size(13)
                        .font(style::bold_font())
                        .color(p.text_primary),
                    Space::new().width(Length::Fill),
                    text(format!("{port_count} ports"))
                        .size(11)
                        .color(accent),
                ]
                .align_y(Alignment::Center),
                text(&hw.node_name).size(10).color(p.text_muted),
            ]
            .spacing(2),
        )
        .width(Length::Fill)
        .padding(8)
        .style(style::chip_button(is_selected, accent))
        .on_press(UiMessage::SelectHardwareNode {
            node_name: hw.node_name.clone(),
            direction: dir,
        });

        nodes_col = nodes_col.push(btn);
    }

    let selected_hw = form
        .selected_node
        .as_deref()
        .and_then(|name| hardware.iter().find(|h| h.node_name == name));

    let port_editor: Element<'a, UiMessage> = if let Some(hw) = selected_hw {
        let available_ports = match form.direction {
            EndpointDirection::Output => &hw.input_ports,
            EndpointDirection::Input => &hw.output_ports,
        };
        let accent = match form.direction {
            EndpointDirection::Output => p.accent,
            EndpointDirection::Input => p.success,
        };

        let mut port_row = row![].spacing(6);
        for port in available_ports {
            let active = form.selected_ports.contains(port);
            port_row = port_row.push(
                button(text(port).size(11))
                    .padding(Padding::from([4, 10]))
                    .style(style::chip_button(active, accent))
                    .on_press(UiMessage::ToggleEndpointPort { port: port.clone() }),
            );
        }
        let port_row = port_row.wrap();

        let can_save = !form.name.trim().is_empty() && !form.selected_ports.is_empty();
        let mut save_btn = button(text("Save Endpoint").size(12).font(style::bold_font()))
            .padding(Padding::from([6, 14]))
            .style(style::chip_button(can_save, accent));
        if can_save {
            save_btn = save_btn.on_press(UiMessage::SaveEndpoint);
        }

        container(
            column![
                text("SELECT EXACT WORKING PORTS (1 FOR MONO, 2 FOR STEREO)")
                    .size(10)
                    .font(style::bold_font())
                    .color(p.text_muted),
                port_row,
                row![
                    text_input("Preset name (e.g. Monitors, Headset, DeskMic)", &form.name)
                        .on_input(|value| UiMessage::EndpointNameChanged { value })
                        .padding(8)
                        .size(12)
                        .style(style::dark_input)
                        .width(Length::Fill),
                    save_btn,
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            ]
            .spacing(10),
        )
        .padding(12)
        .width(Length::Fill)
        .style(style::subtle_card)
        .into()
    } else {
        container(
            text("Click any physical hardware device above to inspect its Pro Audio ports.")
                .size(12)
                .color(p.text_muted),
        )
        .padding(12)
        .width(Length::Fill)
        .style(style::subtle_card)
        .into()
    };

    container(
        column![
            text(format!("PHYSICAL HARDWARE NODES ({})", hardware.len()))
                .size(12)
                .font(style::bold_font())
                .color(p.text_secondary),
            scrollable(nodes_col).height(Length::Fill),
            port_editor,
        ]
        .spacing(10),
    )
    .width(Length::FillPortion(3))
    .height(Length::Fill)
    .padding(14)
    .style(style::strip_card(p.border_subtle))
    .into()
}
