mod endpoints;
mod ipc;
mod mixer;
mod plugins;
mod state;
mod style;

use std::time::Duration;

use de_ipc::{
    AudioCommand, AudioStateSnapshot, ChannelFormat, ChannelKind, PluginSlot, PortPair,
};
use iced::widget::{button, column, container, row, text, text_input, Space};
use iced::{Alignment, Element, Length, Padding, Size, Subscription, Task, Theme, window};

use plugins::PluginBrowserState;
use state::{ActiveTab, NewChannelForm, NewEndpointForm, UiMessage};

/// Launches the SteelSeries Sonar–style `de-audio` mixer window connected to `de-audio daemon`.
pub(crate) fn run_gui() -> iced::Result {
    iced::application(AudioMixerApp::boot, AudioMixerApp::update, AudioMixerApp::view)
        .title("de-audio — Virtual Audio Router & VST Hub")
        .theme(|_: &AudioMixerApp| Theme::Dark)
        .default_font(style::DEFAULT_FONT)
        .window(window::Settings {
            size: Size::new(1180.0, 740.0),
            min_size: Some(Size::new(760.0, 520.0)),
            ..Default::default()
        })
        .subscription(AudioMixerApp::subscription)
        .run()
}

struct AudioMixerApp {
    snapshot: AudioStateSnapshot,
    connected: bool,
    status_error: Option<String>,
    active_tab: ActiveTab,
    selected_plugin_channel: Option<String>,
    plugin_browser: PluginBrowserState,
    new_channel: NewChannelForm,
    new_endpoint: NewEndpointForm,
}

impl AudioMixerApp {
    fn boot() -> (Self, Task<UiMessage>) {
        let app = Self {
            snapshot: AudioStateSnapshot::default(),
            connected: false,
            status_error: None,
            active_tab: ActiveTab::Mixer,
            selected_plugin_channel: None,
            plugin_browser: PluginBrowserState::default(),
            new_channel: NewChannelForm::default(),
            new_endpoint: NewEndpointForm::default(),
        };
        let task = Task::perform(ipc::fetch_snapshot(), |result| UiMessage::SnapshotLoaded {
            result,
        });
        (app, task)
    }

    fn subscription(&self) -> Subscription<UiMessage> {
        iced::time::every(Duration::from_millis(2500)).map(|_| UiMessage::Refresh)
    }

    fn update(&mut self, msg: UiMessage) -> Task<UiMessage> {
        match msg {
            UiMessage::Refresh => Task::perform(ipc::fetch_snapshot(), |result| {
                UiMessage::SnapshotLoaded { result }
            }),
            UiMessage::SyncPipeWire => send_cmd(AudioCommand::SyncPipeWire),
            UiMessage::SnapshotLoaded { result } => {
                match result {
                    Ok(snapshot) => {
                        self.snapshot = snapshot;
                        self.connected = true;
                        self.status_error = None;
                    }
                    Err(err) => {
                        self.connected = false;
                        self.status_error = Some(err);
                    }
                }
                Task::none()
            }
            UiMessage::SwitchTab { tab } => {
                self.active_tab = tab;
                Task::none()
            }
            UiMessage::ToggleNewChannelForm => {
                self.new_channel.open = !self.new_channel.open;
                Task::none()
            }
            UiMessage::NewChannelNameChanged { value } => {
                self.new_channel.name = value;
                Task::none()
            }
            UiMessage::NewChannelKindSelected { kind } => {
                self.new_channel.kind = kind;
                Task::none()
            }
            UiMessage::NewChannelFormatSelected { format } => {
                self.new_channel.format = format;
                Task::none()
            }
            UiMessage::SubmitNewChannel => {
                let name = self.new_channel.name.trim().to_string();
                if name.is_empty() {
                    return Task::none();
                }
                let kind = self.new_channel.kind;
                let format = self.new_channel.format;
                self.new_channel = NewChannelForm::default();
                send_cmd(AudioCommand::CreateChannel { name, kind, format })
            }
            UiMessage::DeleteChannel { id } => send_cmd(AudioCommand::DeleteChannel { id }),
            UiMessage::MoveChannel { from, to } => {
                send_cmd(AudioCommand::MoveChannel { from, to })
            }
            UiMessage::SetVolumePreview { channel_id, volume } => {
                if let Some(ch) = self.snapshot.channels.iter_mut().find(|c| c.id == channel_id) {
                    ch.volume = volume;
                }
                Task::none()
            }
            UiMessage::CommitVolume { channel_id } => {
                let Some(ch) = self.snapshot.channels.iter().find(|c| c.id == channel_id) else {
                    return Task::none();
                };
                send_cmd(AudioCommand::SetVolume {
                    channel_id,
                    volume: ch.volume,
                })
            }
            UiMessage::ToggleMute { channel_id, muted } => {
                send_cmd(AudioCommand::SetMuted { channel_id, muted })
            }
            UiMessage::SelectChannelEndpoint {
                channel_id,
                endpoint_name,
            } => send_cmd(AudioCommand::SetChannelEndpoint {
                channel_id,
                endpoint_name,
            }),
            UiMessage::RouteClient {
                client_selector,
                channel_id,
            } => send_cmd(AudioCommand::RouteClient {
                client_node: client_selector,
                channel_id,
            }),
            UiMessage::UnrouteClient {
                client_selector,
                channel_id,
            } => send_cmd(AudioCommand::UnrouteClient {
                client_node: client_selector,
                channel_id,
            }),
            UiMessage::SetAppRoute {
                app_name,
                kind,
                channel_id,
            } => send_cmd(AudioCommand::SetAppRoute {
                app_name,
                kind,
                channel_id,
            }),
            UiMessage::RemoveAppRoute { app_name, kind } => {
                send_cmd(AudioCommand::RemoveAppRoute { app_name, kind })
            }
            UiMessage::SelectPluginChannel { channel_id } => {
                self.selected_plugin_channel = Some(channel_id);
                Task::none()
            }
            UiMessage::PluginSearchChanged { value } => {
                self.plugin_browser.search = value;
                Task::none()
            }
            UiMessage::TogglePluginPathsDrawer => {
                self.plugin_browser.paths_open = !self.plugin_browser.paths_open;
                Task::none()
            }
            UiMessage::NewPluginPathChanged { value } => {
                self.plugin_browser.new_path = value;
                Task::none()
            }
            UiMessage::NewPluginPathFormatSelected { format } => {
                self.plugin_browser.new_path_format = format;
                Task::none()
            }
            UiMessage::AddPluginPath => {
                let path = self.plugin_browser.new_path.trim().to_string();
                if path.is_empty() {
                    return Task::none();
                }
                let format = self.plugin_browser.new_path_format;
                self.plugin_browser.new_path.clear();
                send_cmd(AudioCommand::AddPluginPath { format, path })
            }
            UiMessage::RemovePluginPath { format, path } => {
                send_cmd(AudioCommand::RemovePluginPath { format, path })
            }
            UiMessage::RescanPlugins => send_cmd(AudioCommand::RescanPlugins),
            UiMessage::SavePluginStates => send_cmd(AudioCommand::SavePluginStates),
            UiMessage::AddPlugin { channel_id, plugin } => {
                send_cmd(AudioCommand::AddPluginSlot {
                    channel_id,
                    slot: PluginSlot {
                        id: plugin.id,
                        name: plugin.name,
                        format: plugin.format.as_str().to_string(),
                        bundle_path: plugin.bundle_path,
                        state_b64: None,
                        bypassed: false,
                    },
                })
            }
            UiMessage::TogglePluginGui {
                channel_id,
                index,
                currently_open,
            } => {
                if currently_open {
                    send_cmd(AudioCommand::ClosePluginGui { channel_id, index })
                } else {
                    send_cmd(AudioCommand::OpenPluginGui { channel_id, index })
                }
            }
            UiMessage::TogglePluginBypass {
                channel_id,
                index,
                bypassed,
            } => send_cmd(AudioCommand::SetPluginBypass {
                channel_id,
                index,
                bypassed,
            }),
            UiMessage::MovePlugin {
                channel_id,
                from,
                to,
            } => send_cmd(AudioCommand::MovePluginSlot {
                channel_id,
                from,
                to,
            }),
            UiMessage::RemovePlugin { channel_id, index } => {
                send_cmd(AudioCommand::RemovePluginSlot { channel_id, index })
            }
            UiMessage::EndpointNameChanged { value } => {
                self.new_endpoint.name = value;
                Task::none()
            }
            UiMessage::SelectHardwareNode {
                node_name,
                direction,
            } => {
                self.new_endpoint.selected_node = Some(node_name);
                self.new_endpoint.direction = direction;
                self.new_endpoint.selected_ports.clear();
                Task::none()
            }
            UiMessage::ToggleEndpointPort { port } => {
                if let Some(pos) = self.new_endpoint.selected_ports.iter().position(|p| p == &port)
                {
                    self.new_endpoint.selected_ports.remove(pos);
                } else {
                    self.new_endpoint.selected_ports.push(port);
                }
                Task::none()
            }
            UiMessage::SaveEndpoint => {
                let Some(node_name) = self.new_endpoint.selected_node.clone() else {
                    return Task::none();
                };
                let endpoint = PortPair {
                    name: self.new_endpoint.name.trim().to_string(),
                    node_name,
                    direction: self.new_endpoint.direction,
                    ports: self.new_endpoint.selected_ports.clone(),
                };
                self.new_endpoint = NewEndpointForm::default();
                send_cmd(AudioCommand::SaveEndpoint { endpoint })
            }
            UiMessage::DeleteEndpoint { name } => send_cmd(AudioCommand::DeleteEndpoint { name }),
        }
    }

    fn view(&self) -> Element<'_, UiMessage> {
        let header = self.header_view();
        let mut content = column![header].spacing(12).height(Length::Fill);

        if let Some(err) = &self.status_error {
            let p = style::tokens().palette;
            content = content.push(
                container(
                    row![
                        text(format!("Daemon status: {err} — start with `de-audio daemon`"))
                            .size(12)
                            .color(p.danger),
                        Space::new().width(Length::Fill),
                        button(text("Retry").size(11))
                            .padding(Padding::from([4, 10]))
                            .style(style::chip_button(false, p.accent))
                            .on_press(UiMessage::Refresh),
                    ]
                    .align_y(Alignment::Center),
                )
                .padding(Padding::from([8, 14]))
                .width(Length::Fill)
                .style(style::badge_box(p.danger)),
            );
        }

        if self.new_channel.open {
            content = content.push(self.new_channel_bar());
        }

        let body = match self.active_tab {
            ActiveTab::Mixer => mixer::view(&self.snapshot),
            ActiveTab::Plugins => plugins::view(
                &self.snapshot,
                self.selected_plugin_channel.as_deref(),
                &self.plugin_browser,
            ),
            ActiveTab::Endpoints => endpoints::view(&self.snapshot, &self.new_endpoint),
        };

        content = content.push(
            container(body)
                .padding(Padding::from([0, 14]))
                .width(Length::Fill)
                .height(Length::Fill),
        );

        container(content)
            .padding(Padding {
                top: 0.0,
                right: 0.0,
                bottom: 14.0,
                left: 0.0,
            })
            .width(Length::Fill)
            .height(Length::Fill)
            .style(style::app_bg)
            .into()
    }

    fn header_view(&self) -> Element<'_, UiMessage> {
        let p = style::tokens().palette;
        let badge_color = if self.connected { p.success } else { p.danger };
        let badge_label = if self.connected { "DAEMON ONLINE" } else { "OFFLINE" };

        container(
            row![
                text("DE-AUDIO")
                    .size(16)
                    .font(style::bold_font())
                    .color(p.text_primary),
                container(text(badge_label).size(10).font(style::bold_font()))
                    .padding(Padding::from([3, 8]))
                    .style(style::badge_box(badge_color)),
                Space::new().width(12),
                button(text("Mixer").size(12).font(style::bold_font()))
                    .padding(Padding::from([6, 12]))
                    .style(style::chip_button(self.active_tab == ActiveTab::Mixer, p.accent))
                    .on_press(UiMessage::SwitchTab { tab: ActiveTab::Mixer }),
                button(text("Plugins").size(12).font(style::bold_font()))
                    .padding(Padding::from([6, 12]))
                    .style(style::chip_button(
                        self.active_tab == ActiveTab::Plugins,
                        p.accent,
                    ))
                    .on_press(UiMessage::SwitchTab {
                        tab: ActiveTab::Plugins,
                    }),
                button(text("Hardware & Pro Audio").size(12).font(style::bold_font()))
                    .padding(Padding::from([6, 12]))
                    .style(style::chip_button(
                        self.active_tab == ActiveTab::Endpoints,
                        p.accent,
                    ))
                    .on_press(UiMessage::SwitchTab {
                        tab: ActiveTab::Endpoints,
                    }),
                Space::new().width(Length::Fill),
                button(text("+ Channel").size(12).font(style::bold_font()))
                    .padding(Padding::from([6, 12]))
                    .style(style::chip_button(self.new_channel.open, p.success))
                    .on_press(UiMessage::ToggleNewChannelForm),
                button(text("Sync PW").size(12))
                    .padding(Padding::from([6, 10]))
                    .style(style::chip_button(false, p.text_secondary))
                    .on_press(UiMessage::SyncPipeWire),
                button(text("Refresh").size(12))
                    .padding(Padding::from([6, 10]))
                    .style(style::chip_button(false, p.text_secondary))
                    .on_press(UiMessage::Refresh),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .padding(Padding::from([10, 14]))
        .width(Length::Fill)
        .style(style::header_bar)
        .into()
    }

    fn new_channel_bar(&self) -> Element<'_, UiMessage> {
        let p = style::tokens().palette;
        let can_create = !self.new_channel.name.trim().is_empty();
        let mut create_btn = button(text("Create").size(12).font(style::bold_font()))
            .padding(Padding::from([6, 14]))
            .style(style::chip_button(can_create, p.success));
        if can_create {
            create_btn = create_btn.on_press(UiMessage::SubmitNewChannel);
        }

        container(
            row![
                text("NEW CHANNEL")
                    .size(11)
                    .font(style::bold_font())
                    .color(p.text_muted),
                text_input("Name (e.g. Music, Games, Microphone)", &self.new_channel.name)
                    .on_input(|value| UiMessage::NewChannelNameChanged { value })
                    .on_submit(UiMessage::SubmitNewChannel)
                    .padding(7)
                    .size(12)
                    .style(style::dark_input)
                    .width(Length::Fixed(250.0)),
                button(text("Playback").size(11))
                    .padding(Padding::from([6, 10]))
                    .style(style::chip_button(
                        self.new_channel.kind == ChannelKind::Playback,
                        p.accent,
                    ))
                    .on_press(UiMessage::NewChannelKindSelected {
                        kind: ChannelKind::Playback,
                    }),
                button(text("Capture").size(11))
                    .padding(Padding::from([6, 10]))
                    .style(style::chip_button(
                        self.new_channel.kind == ChannelKind::Capture,
                        p.success,
                    ))
                    .on_press(UiMessage::NewChannelKindSelected {
                        kind: ChannelKind::Capture,
                    }),
                Space::new().width(8),
                button(text("Stereo").size(11))
                    .padding(Padding::from([6, 10]))
                    .style(style::chip_button(
                        self.new_channel.format == ChannelFormat::Stereo,
                        p.accent,
                    ))
                    .on_press(UiMessage::NewChannelFormatSelected {
                        format: ChannelFormat::Stereo,
                    }),
                button(text("Mono").size(11))
                    .padding(Padding::from([6, 10]))
                    .style(style::chip_button(
                        self.new_channel.format == ChannelFormat::Mono,
                        p.accent,
                    ))
                    .on_press(UiMessage::NewChannelFormatSelected {
                        format: ChannelFormat::Mono,
                    }),
                Space::new().width(Length::Fill),
                create_btn,
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        )
        .padding(Padding::from([8, 14]))
        .width(Length::Fill)
        .style(style::subtle_card)
        .into()
    }
}

fn send_cmd(cmd: AudioCommand) -> Task<UiMessage> {
    Task::perform(ipc::send_and_refresh(cmd), |result| {
        UiMessage::SnapshotLoaded { result }
    })
}
