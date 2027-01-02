mod date;
mod spotify;
mod spotify_panel;
mod system;
mod system_panel;
mod time;

use de_core::wayland::{
    Anchor, Extent, IcedNewPopupSettings, KeyboardInteractivity, Layer, LayerSize,
    NewLayerShellSettings, PixelSize, PopupAnchor, PopupGravity, Position,
};
use de_core::{ErasedWindow, SizingMode, build_window};
use de_ipc::ShellCommand;
use de_services::{
    SpotifyCommand, SpotifyEvent, SpotifyState, TrayEvent, TrayIconData, TrayState, Windows,
    Workspaces,
};
use de_ui::FindBounds;
use iced::advanced::widget::operate;
use iced::alignment::Vertical;
use iced::widget::{self, Row, container, row, space, stack};
use iced::{Length, Padding, Rectangle, Task, Theme};

use crate::services::{self, ServiceEnvelope, ServiceEvent};
use crate::ui::launcher::{self, LauncherWindowSlot};

struct BarState {
    _monitor_name: String,
    spotify_pill_id: widget::Id,
    system_pill_id: widget::Id,
}

#[derive(Debug, Clone)]
enum BarMsg {
    Service { envelope: ServiceEnvelope },
    SpotifyCommand { command: SpotifyCommand },
    ToggleSpotifyPanel,
    SpotifyAnchorFound { bounds: Rectangle },
    ToggleSystemPanel,
    SystemAnchorFound { bounds: Rectangle },
    CommandDone,
}

/// Builds the top status bar surface for a single monitor.
pub(crate) fn build_bar(monitor_name: String) -> Box<dyn ErasedWindow<Theme, iced::Renderer>> {
    build_window(BarState {
        _monitor_name: monitor_name,
        spotify_pill_id: widget::Id::unique(),
        system_pill_id: widget::Id::unique(),
    })
    .view(|state, store| {
        let mut left = Row::new().spacing(4).align_y(Vertical::Center);
        if let Some(pill) = spotify::spotify_pill(
            store,
            state.spotify_pill_id.clone(),
            BarMsg::ToggleSpotifyPanel,
            |command| BarMsg::SpotifyCommand { command },
        ) {
            left = left.push(pill);
        }

        let center = row![time::time_pill(store), date::date_pill(store)]
            .spacing(4)
            .align_y(Vertical::Center);

        let right = row![system::system_pill(
            store,
            state.system_pill_id.clone(),
            BarMsg::ToggleSystemPanel,
        )]
        .spacing(4)
        .align_y(Vertical::Center);

        let left_right = row![left, space::horizontal(), right]
            .width(Length::Fill)
            .align_y(Vertical::Center);

        let centered = container(center)
            .center_x(Length::Fill)
            .align_y(Vertical::Center);

        container(stack![left_right, centered])
            .padding(Padding {
                top: 4.0,
                right: 6.0,
                bottom: 8.0,
                left: 6.0,
            })
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    })
    .on_update(|state, msg, store, ctx| match msg {
        BarMsg::Service { envelope } => {
            if !services::claim_event(envelope.seq) {
                return Task::none();
            }

            match envelope.event {
                ServiceEvent::Clock { state } => {
                    store.insert(state);
                }
                ServiceEvent::Workspace { event } => {
                    store.get_or_default::<Workspaces>().apply(event);
                }
                ServiceEvent::Window { event } => {
                    store.get_or_default::<Windows>().apply(event);
                }
                ServiceEvent::Spotify { event } => match event {
                    SpotifyEvent::Updated { state } => {
                        if let Some(url) = state.art_url.clone() {
                            ctx.fetch_image(url);
                        }
                        store.insert(Some(state));
                    }
                    SpotifyEvent::Closed => {
                        store.insert(Option::<SpotifyState>::None);
                    }
                },
                ServiceEvent::System { state } => {
                    store.insert(state);
                }
                ServiceEvent::Tray {
                    event: TrayEvent::Updated { items },
                } => {
                    for item in &items {
                        if let TrayIconData::FilePath { path } = &item.icon
                            && path.extension().and_then(|e| e.to_str()) != Some("svg")
                        {
                            ctx.fetch_image(format!("file://{}", path.display()));
                        }
                    }
                    store.insert(TrayState { items });
                }
                ServiceEvent::Ipc { command } => match command {
                    ShellCommand::ToggleSurface { name } if name == "launcher" => {
                        let slot = store.get_or_default::<LauncherWindowSlot>();
                        if let Some(existing_id) = slot.id.take() {
                            ctx.close(existing_id);
                        } else {
                            let id = ctx.open_layer(
                                NewLayerShellSettings {
                                    size: LayerSize {
                                        width: Extent::Fill,
                                        height: Extent::Fill,
                                    },
                                    layer: Layer::Overlay,
                                    anchor: Anchor::Top
                                        | Anchor::Bottom
                                        | Anchor::Left
                                        | Anchor::Right,
                                    exclusive_zone: Some(-1),
                                    keyboard_interactivity: KeyboardInteractivity::Exclusive,
                                    namespace: Some("de-shell-launcher".into()),
                                    ..Default::default()
                                },
                                SizingMode::Fixed,
                                launcher::build_launcher(),
                            );
                            store.get_or_default::<LauncherWindowSlot>().id = Some(id);
                        }
                    }
                    _ => {}
                },
            }

            ctx.mark_store_changed();
            Task::none()
        }
        BarMsg::SpotifyCommand { command } => Task::perform(
            async move {
                if let Err(err) = de_services::spotify::send_command(command).await {
                    tracing::warn!(error = %err, "failed to send Spotify command");
                }
            },
            |()| BarMsg::CommandDone,
        ),
        BarMsg::ToggleSpotifyPanel => {
            operate(FindBounds::new(state.spotify_pill_id.clone()))
                .map(|bounds| BarMsg::SpotifyAnchorFound { bounds })
        }
        BarMsg::SpotifyAnchorFound { bounds } => {
            let settings = popup_settings(
                ctx.id(),
                bounds,
                PixelSize::px(spotify_panel::PANEL_WIDTH, spotify_panel::PANEL_HEIGHT),
                PopupAnchor::BottomLeft,
                PopupGravity::BottomRight,
            );
            ctx.open_popup(
                settings,
                SizingMode::Fixed,
                spotify_panel::build_spotify_panel(),
            );
            Task::none()
        }
        BarMsg::ToggleSystemPanel => {
            operate(FindBounds::new(state.system_pill_id.clone()))
                .map(|bounds| BarMsg::SystemAnchorFound { bounds })
        }
        BarMsg::SystemAnchorFound { bounds } => {
            let settings = popup_settings(
                ctx.id(),
                bounds,
                PixelSize::px(system_panel::PANEL_WIDTH, system_panel::PANEL_HEIGHT),
                PopupAnchor::BottomRight,
                PopupGravity::BottomLeft,
            );
            ctx.open_popup(
                settings,
                SizingMode::Fixed,
                system_panel::build_system_panel(),
            );
            Task::none()
        }
        BarMsg::CommandDone => Task::none(),
    })
    .subscription(|_state, _store| {
        services::subscription().map(|envelope| BarMsg::Service { envelope })
    })
    .build()
}

fn popup_settings(
    parent_id: iced::window::Id,
    bounds: Rectangle,
    popup_size: PixelSize,
    anchor: PopupAnchor,
    gravity: PopupGravity,
) -> IcedNewPopupSettings {
    let anchor_pos = Position::new(bounds.x.floor() as i32, bounds.y.floor() as i32 + 4);
    let anchor_size = PixelSize::px(
        bounds.width.ceil().max(1.0) as u32,
        bounds.height.ceil().max(1.0) as u32,
    );
    IcedNewPopupSettings::new(parent_id, popup_size, anchor_pos, anchor_size)
        .anchor(anchor)
        .gravity(gravity)
}
