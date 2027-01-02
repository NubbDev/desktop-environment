mod indicator;
mod item;
mod menu;
mod preview;
mod state;

use std::collections::HashMap;
use std::time::Duration;

use de_core::wayland::{
    Anchor, Extent, IcedNewPopupSettings, KeyboardInteractivity, Layer, LayerSize,
    NewLayerShellSettings, PixelSize, PopupAnchor, PopupGravity, Position,
};
use de_core::{ErasedWindow, SizingMode, build_window};
use de_ipc::ShellCommand;
use de_services::{WindowThumbnail, Windows};
use de_ui::{FindBounds, measure};
use iced::alignment::Vertical;
use iced::widget::{self, Row, container, rule};
use iced::{Length, Padding, Rectangle, Task, Theme};

use crate::services::{self, ServiceEnvelope, ServiceEvent};
use crate::ui::launcher::{self, LauncherWindowSlot};
use crate::ui::style::{pill_box, tokens};
use item::{DockSlot, collect_slots, dock_button};
use state::DockHoverState;

const HOVER_OPEN_DELAY: Duration = Duration::from_millis(850);
const EXIT_GRACE_DELAY: Duration = Duration::from_millis(320);

enum PendingDockPopup {
    Preview {
        slot: DockSlot,
        thumbs: HashMap<String, WindowThumbnail>,
    },
    Menu {
        slot: DockSlot,
    },
}

struct DockState {
    dock_pill_id: widget::Id,
    hover_seq: u64,
    preloaded_thumbs: HashMap<String, HashMap<String, WindowThumbnail>>,
    pending_popup: Option<PendingDockPopup>,
}

#[derive(Debug, Clone)]
enum DockMsg {
    Service {
        envelope: ServiceEnvelope,
    },
    LeftClick {
        key: String,
    },
    RightClick {
        key: String,
    },
    HoverEnter {
        key: String,
    },
    HoverExit {
        key: String,
    },
    PreloadFinished {
        key: String,
        thumbs: HashMap<String, WindowThumbnail>,
    },
    HoverDelayElapsed {
        key: String,
        seq: u64,
    },
    CheckHoverDismiss,
    AnchorFound {
        bounds: Rectangle,
    },
    Done,
}

/// Builds the centered bottom Windows-style App Dock for a single monitor.
///
/// - Left-click launches or focuses/cycles the app's windows (never opens a preview).
/// - Hovering a running app for ~850ms pre-captures thumbnails during the delay and opens
///   a horizontal window preview strip above the dock that stays open while moving into it.
/// - Right-click opens the app's context menu (`.desktop` actions, Pin/Unpin, Minimize, Kill).
pub(crate) fn build_dock() -> Box<dyn ErasedWindow<Theme, iced::Renderer>> {
    build_window(DockState {
        dock_pill_id: widget::Id::unique(),
        hover_seq: 0,
        preloaded_thumbs: HashMap::new(),
        pending_popup: None,
    })
    .view(|state, store| {
        let t = tokens();
        let slots = collect_slots(store);
        if slots.is_empty() {
            return container("")
                .width(Length::Fill)
                .height(Length::Fill)
                .into();
        }

        let mut row = Row::new().spacing(4).align_y(Vertical::Center);
        let mut saw_pinned = false;
        let mut added_divider = false;

        for slot in &slots {
            if slot.is_pinned {
                saw_pinned = true;
            } else if saw_pinned && !added_divider {
                row = row.push(
                    container(rule::vertical(1))
                        .height(Length::Fixed(28.0))
                        .padding(Padding::from([0, 4])),
                );
                added_divider = true;
            }

            row = row.push(dock_button(
                slot,
                store,
                DockMsg::LeftClick {
                    key: slot.key.clone(),
                },
                DockMsg::RightClick {
                    key: slot.key.clone(),
                },
                DockMsg::HoverEnter {
                    key: slot.key.clone(),
                },
                DockMsg::HoverExit {
                    key: slot.key.clone(),
                },
            ));
        }

        let dock_pill = measure(pill_box(t.palette.accent, row)).id(state.dock_pill_id.clone());

        container(dock_pill)
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .align_y(Vertical::Bottom)
            .padding(Padding {
                top: 8.0,
                right: 6.0,
                bottom: 4.0,
                left: 6.0,
            })
            .into()
    })
    .on_update(|state, msg, store, ctx| match msg {
        DockMsg::Service { envelope } => {
            if !services::claim_event(envelope.seq) {
                return Task::none();
            }

            match envelope.event {
                ServiceEvent::Window { event } => {
                    store.get_or_default::<Windows>().apply(event);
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
                                    namespace: Some("de-dock-launcher".into()),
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
        DockMsg::LeftClick { key } => {
            close_preview(store, ctx);
            let slots = collect_slots(store);
            let Some(slot) = slots.into_iter().find(|s| s.key == key) else {
                return Task::none();
            };

            if slot.windows.is_empty() {
                if let Some(entry) = slot.entry.as_ref()
                    && let Err(err) = entry.launch()
                {
                    tracing::warn!(app = %entry.id, error = %err, "failed to launch dock app");
                }
                return Task::none();
            }

            // Pick the next window in the app's group if one is already active, else the first.
            let target = slot
                .windows
                .iter()
                .position(|w| w.is_active)
                .map(|idx| &slot.windows[(idx + 1) % slot.windows.len()])
                .unwrap_or(&slot.windows[0]);

            let address = target.address.clone();
            let is_minimized = target.is_minimized;
            Task::perform(
                async move {
                    if let Err(err) =
                        de_services::hyprland::focus_window(&address, is_minimized).await
                    {
                        tracing::warn!(address = %address, error = %err, "failed to focus window");
                    }
                },
                |()| DockMsg::Done,
            )
        }
        DockMsg::RightClick { key } => {
            close_preview(store, ctx);
            let slots = collect_slots(store);
            let Some(slot) = slots.into_iter().find(|s| s.key == key) else {
                return Task::none();
            };
            state.pending_popup = Some(PendingDockPopup::Menu { slot });
            operate_bounds(state.dock_pill_id.clone())
        }
        DockMsg::HoverEnter { key } => {
            state.hover_seq = state.hover_seq.wrapping_add(1);
            let seq = state.hover_seq;

            let hover = store.get_or_default::<DockHoverState>();
            hover.hovered_dock_key = Some(key.clone());
            let has_open_preview = hover.preview_popup_id.is_some();

            let slots = collect_slots(store);
            let Some(slot) = slots.into_iter().find(|s| s.key == key) else {
                return Task::none();
            };
            if !slot.is_running() {
                return Task::none();
            }

            // Immediately start capturing thumbnails in the background during the hover delay
            // so the preview strip renders with instant images when it opens.
            let windows = slot.windows.clone();
            let key_for_preload = key.clone();
            let preload_task = Task::perform(
                de_services::window::capture_thumbnails(windows, 380, 220),
                move |thumbs| DockMsg::PreloadFinished {
                    key: key_for_preload,
                    thumbs,
                },
            );

            // If a preview popup is already open for another app, switch right after a short beat;
            // otherwise wait the full Windows-style ~850ms hover delay.
            let delay = if has_open_preview {
                Duration::from_millis(160)
            } else {
                HOVER_OPEN_DELAY
            };
            let timer_task = Task::perform(tokio::time::sleep(delay), move |()| {
                DockMsg::HoverDelayElapsed { key, seq }
            });

            Task::batch([preload_task, timer_task])
        }
        DockMsg::HoverExit { key } => {
            let hover = store.get_or_default::<DockHoverState>();
            if hover.hovered_dock_key.as_deref() == Some(key.as_str()) {
                hover.hovered_dock_key = None;
            }
            if hover.preview_popup_id.is_some() {
                return Task::perform(tokio::time::sleep(EXIT_GRACE_DELAY), |()| {
                    DockMsg::CheckHoverDismiss
                });
            }
            Task::none()
        }
        DockMsg::PreloadFinished { key, thumbs } => {
            state.preloaded_thumbs.insert(key, thumbs);
            Task::none()
        }
        DockMsg::HoverDelayElapsed { key, seq } => {
            if seq != state.hover_seq {
                return Task::none();
            }
            let hover = store.get_or_default::<DockHoverState>();
            if hover.hovered_dock_key.as_deref() != Some(key.as_str()) {
                return Task::none();
            }
            if hover.preview_key.as_deref() == Some(key.as_str())
                && hover.preview_popup_id.is_some()
            {
                return Task::none();
            }

            let slots = collect_slots(store);
            let Some(slot) = slots.into_iter().find(|s| s.key == key && s.is_running()) else {
                return Task::none();
            };

            let thumbs = state.preloaded_thumbs.remove(&key).unwrap_or_default();
            state.pending_popup = Some(PendingDockPopup::Preview { slot, thumbs });
            operate_bounds(state.dock_pill_id.clone())
        }
        DockMsg::CheckHoverDismiss => {
            let hover = store.get_or_default::<DockHoverState>();
            if !hover.is_pointer_anywhere() {
                close_preview(store, ctx);
            }
            Task::none()
        }
        DockMsg::AnchorFound { bounds } => {
            let Some(pending) = state.pending_popup.take() else {
                return Task::none();
            };
            let anchor_pos = Position::new(bounds.x.floor() as i32, bounds.y.floor() as i32 - 6);
            let anchor_size = PixelSize::px(
                bounds.width.ceil().max(1.0) as u32,
                bounds.height.ceil().max(1.0) as u32,
            );

            match pending {
                PendingDockPopup::Preview { slot, thumbs } => {
                    close_preview(store, ctx);
                    let key = slot.key.clone();
                    let width = preview::preview_width(&slot, &thumbs);
                    let settings = IcedNewPopupSettings::new(
                        ctx.id(),
                        PixelSize::px(width, preview::PREVIEW_HEIGHT),
                        anchor_pos,
                        anchor_size,
                    )
                    .anchor(PopupAnchor::Top)
                    .gravity(PopupGravity::Top);

                    let id = ctx.open_popup(
                        settings,
                        SizingMode::Fixed,
                        preview::build_preview_popup(slot, thumbs),
                    );
                    let hover = store.get_or_default::<DockHoverState>();
                    hover.preview_popup_id = Some(id);
                    hover.preview_key = Some(key);
                }
                PendingDockPopup::Menu { slot } => {
                    let height = menu::menu_height(&slot);
                    let settings = IcedNewPopupSettings::new(
                        ctx.id(),
                        PixelSize::px(menu::MENU_WIDTH, height),
                        anchor_pos,
                        anchor_size,
                    )
                    .anchor(PopupAnchor::Top)
                    .gravity(PopupGravity::Top);

                    ctx.open_popup(settings, SizingMode::Fixed, menu::build_dock_menu(slot));
                }
            }
            Task::none()
        }
        DockMsg::Done => Task::none(),
    })
    .subscription(|_state, _store| {
        services::subscription().map(|envelope| DockMsg::Service { envelope })
    })
    .build()
}

fn close_preview(
    store: &mut de_core::SharedStore,
    ctx: &mut de_core::ShellCtx<Theme, iced::Renderer>,
) {
    let hover = store.get_or_default::<DockHoverState>();
    if let Some(id) = hover.preview_popup_id.take() {
        ctx.close(id);
    }
    hover.preview_key = None;
    hover.hovered_popup = false;
}

fn operate_bounds(id: widget::Id) -> Task<DockMsg> {
    iced::advanced::widget::operate(FindBounds::new(id))
        .map(|bounds| DockMsg::AnchorFound { bounds })
}
