mod tile;

use de_core::{ErasedWindow, SharedStore, build_window, pill_region};
use de_services::{AppCatalog, AppCategory, AppEntry};
use de_ui::{bouncy, interactive, reveal, snappy};
use iced::alignment::Vertical;
use iced::font::Weight;
use iced::keyboard::{self, Key, key::Named};
use iced::widget::operation::focus;
use iced::widget::text::{self, Wrapping};
use iced::widget::{
    Column, MouseArea, Row, container, rule, scrollable, space, stack, text_input,
};
use iced::{Border, Color, Element, Length, Padding, Task, Theme, Vector, window};

use crate::ui::style::{PILL_RADIUS, font_with_weight, panel_box, tokens};

const CARD_WIDTH: f32 = 760.0;
const CARD_HEIGHT: f32 = 540.0;
const GRID_COLS: usize = 5;

/// Tracks the currently open App Launcher overlay window ID in `SharedStore`.
#[derive(Debug, Default)]
pub(crate) struct LauncherWindowSlot {
    pub(crate) id: Option<window::Id>,
}

struct LauncherState {
    search_id: iced::widget::Id,
    visible: bool,
    query: String,
    category: AppCategory,
    open_folder: Option<String>,
    selected_app_id: Option<String>,
    new_folder_name: String,
}

#[derive(Debug, Clone)]
enum LauncherMsg {
    QueryChanged { query: String },
    SubmitSearch,
    SelectCategory { category: AppCategory },
    LaunchApp { id: String },
    SelectAppForActions { id: String },
    ClearSelection,
    TogglePin { id: String },
    ToggleDockPin { id: String },
    OpenFolder { name: String },
    CloseFolder,
    NewFolderInput { name: String },
    CreateFolder,
    DeleteFolder { name: String },
    AddToFolder { folder: String, app_id: String },
    RemoveFromFolder { folder: String, app_id: String },
    Dismiss,
    CloseNow,
    Noop,
}

/// Builds the fullscreen `Layer::Overlay` App Launcher window (renders above fullscreen games).
pub(crate) fn build_launcher() -> Box<dyn ErasedWindow<Theme, iced::Renderer>> {
    let search_id = iced::widget::Id::unique();
    let initial_focus_id = search_id.clone();

    build_window(LauncherState {
        search_id,
        visible: true,
        query: String::new(),
        category: AppCategory::Pinned,
        open_folder: None,
        selected_app_id: None,
        new_folder_name: String::new(),
    })
    .on_boot(move |_state, _store, _ctx| focus(initial_focus_id))
    .view(|state, store| {
        let t = tokens();
        let catalog = store.get::<AppCatalog>();

        let search_bar = text_input("Filter apps… (Enter to launch, Esc to close)", &state.query)
            .id(state.search_id.clone())
            .on_input(|query| LauncherMsg::QueryChanged { query })
            .on_submit(LauncherMsg::SubmitSearch)
            .padding(Padding::from([8, 12]))
            .size(14);

        let mut tabs = Row::new().spacing(4).align_y(Vertical::Center);
        for &cat in AppCategory::ALL_TABS {
            let active = state.query.is_empty() && state.open_folder.is_none() && state.category == cat;
            tabs = tabs.push(tile::category_tab(
                cat,
                active,
                LauncherMsg::SelectCategory { category: cat },
            ));
        }

        let mut body = Column::new()
            .spacing(10)
            .width(Length::Fill)
            .height(Length::Fill)
            .push(search_bar)
            .push(tabs)
            .push(rule::horizontal(1));

        if let Some(catalog) = catalog {
            if let Some(folder_name) = state.open_folder.as_deref() {
                body = body.push(folder_header(folder_name));
                body = body.push(scrollable(folder_grid(state, catalog, store, folder_name)).height(Length::Fill));
            } else {
                if state.category == AppCategory::Pinned && state.query.is_empty() {
                    body = body.push(new_folder_row(&state.new_folder_name));
                }
                body = body.push(scrollable(main_grid(state, catalog, store)).height(Length::Fill));
            }

            if let Some(selected_id) = state.selected_app_id.as_deref()
                && let Some(entry) = catalog.get(selected_id)
            {
                body = body.push(rule::horizontal(1));
                body = body.push(action_bar(entry, catalog, state.open_folder.as_deref()));
            }
        }

        let card = MouseArea::new(
            container(panel_box(t.palette.accent, body))
                .width(Length::Fixed(CARD_WIDTH))
                .height(Length::Fixed(CARD_HEIGHT)),
        )
        .on_press(LauncherMsg::Noop);

        // Dimmed fullscreen backdrop: `pill_region` registers both click-to-dismiss input
        // and Wayland `ext-background-effect-v1` blur over the entire screen behind the launcher.
        let backdrop = pill_region(
            MouseArea::new(
                container("")
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .style(|_: &Theme| container::Style {
                        background: Some(Color::from_rgba(0.0, 0.0, 0.0, 0.35).into()),
                        ..Default::default()
                    }),
            )
            .on_press(LauncherMsg::Dismiss),
        );

        let animated_card = reveal(state.visible, card)
            .mode(bouncy())
            .slide(Vector::new(0.0, 320.0))
            .animate_on_mount(true)
            .on_hidden(LauncherMsg::CloseNow);

        let centered_card = container(animated_card)
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill);

        stack![backdrop, centered_card].into()
    })
    .on_update(|state, msg, store, ctx| match msg {
        LauncherMsg::QueryChanged { query } => {
            state.query = query;
            state.open_folder = None;
            state.selected_app_id = None;
            Task::none()
        }
        LauncherMsg::SubmitSearch => {
            let first = store
                .get::<AppCatalog>()
                .and_then(|cat| cat.filtered(state.category, &state.query).first().copied().cloned());
            if let Some(entry) = first {
                launch_app(&entry);
                state.visible = false;
            }
            Task::none()
        }
        LauncherMsg::SelectCategory { category } => {
            state.category = category;
            state.open_folder = None;
            state.selected_app_id = None;
            Task::none()
        }
        LauncherMsg::LaunchApp { id } => {
            if let Some(entry) = store.get::<AppCatalog>().and_then(|c| c.get(&id)).cloned() {
                launch_app(&entry);
                state.visible = false;
            }
            Task::none()
        }
        LauncherMsg::SelectAppForActions { id } => {
            if state.selected_app_id.as_deref() == Some(id.as_str()) {
                state.selected_app_id = None;
            } else {
                state.selected_app_id = Some(id);
            }
            Task::none()
        }
        LauncherMsg::ClearSelection => {
            state.selected_app_id = None;
            Task::none()
        }
        LauncherMsg::TogglePin { id } => {
            if let Some(catalog) = store.get_mut::<AppCatalog>() {
                catalog.config.toggle_pin(&id);
                if let Err(err) = catalog.config.save() {
                    tracing::warn!(error = %err, "failed to save launcher config");
                }
            }
            state.selected_app_id = None;
            ctx.mark_store_changed();
            Task::none()
        }
        LauncherMsg::ToggleDockPin { id } => {
            if let Some(catalog) = store.get_mut::<AppCatalog>() {
                catalog.config.toggle_dock_pin(&id);
                if let Err(err) = catalog.config.save() {
                    tracing::warn!(error = %err, "failed to save dock pin config");
                }
            }
            state.selected_app_id = None;
            ctx.mark_store_changed();
            Task::none()
        }
        LauncherMsg::OpenFolder { name } => {
            state.open_folder = Some(name);
            state.selected_app_id = None;
            Task::none()
        }
        LauncherMsg::CloseFolder => {
            state.open_folder = None;
            state.selected_app_id = None;
            Task::none()
        }
        LauncherMsg::NewFolderInput { name } => {
            state.new_folder_name = name;
            Task::none()
        }
        LauncherMsg::CreateFolder => {
            if let Some(catalog) = store.get_mut::<AppCatalog>()
                && catalog.config.create_folder(state.new_folder_name.clone())
            {
                state.new_folder_name.clear();
                let _ = catalog.config.save();
                ctx.mark_store_changed();
            }
            Task::none()
        }
        LauncherMsg::DeleteFolder { name } => {
            if let Some(catalog) = store.get_mut::<AppCatalog>() {
                catalog.config.delete_folder(&name);
                let _ = catalog.config.save();
                ctx.mark_store_changed();
            }
            if state.open_folder.as_deref() == Some(name.as_str()) {
                state.open_folder = None;
            }
            Task::none()
        }
        LauncherMsg::AddToFolder { folder, app_id } => {
            if let Some(catalog) = store.get_mut::<AppCatalog>() {
                catalog.config.add_to_folder(&folder, &app_id);
                let _ = catalog.config.save();
                ctx.mark_store_changed();
            }
            state.selected_app_id = None;
            Task::none()
        }
        LauncherMsg::RemoveFromFolder { folder, app_id } => {
            if let Some(catalog) = store.get_mut::<AppCatalog>() {
                catalog.config.remove_from_folder(&folder, &app_id);
                let _ = catalog.config.save();
                ctx.mark_store_changed();
            }
            state.selected_app_id = None;
            Task::none()
        }
        LauncherMsg::Dismiss => {
            state.visible = false;
            Task::none()
        }
        LauncherMsg::CloseNow => {
            store.get_or_default::<LauncherWindowSlot>().id = None;
            ctx.close_self();
            Task::none()
        }
        LauncherMsg::Noop => Task::none(),
    })
    .subscription(|_state, _store| {
        keyboard::listen().filter_map(|event| match event {
            keyboard::Event::KeyPressed {
                key: Key::Named(Named::Escape),
                ..
            } => Some(LauncherMsg::Dismiss),
            _ => None,
        })
    })
    .build()
}

fn launch_app(entry: &AppEntry) {
    if let Err(err) = entry.launch() {
        tracing::warn!(app = %entry.id, error = %err, "failed to launch app");
    }
}

fn main_grid<'a>(
    state: &'a LauncherState,
    catalog: &'a AppCatalog,
    store: &'a SharedStore,
) -> Element<'a, LauncherMsg, Theme, iced::Renderer> {
    let mut tiles: Vec<Element<'a, LauncherMsg, Theme, iced::Renderer>> = Vec::new();

    if state.category == AppCategory::Pinned && state.query.is_empty() {
        for folder in &catalog.config.folders {
            tiles.push(tile::folder_tile(
                folder,
                LauncherMsg::OpenFolder {
                    name: folder.name.clone(),
                },
                LauncherMsg::DeleteFolder {
                    name: folder.name.clone(),
                },
            ));
        }
    }

    let apps = catalog.filtered(state.category, &state.query);
    if tiles.is_empty() && apps.is_empty() {
        let t = tokens();
        let hint = if state.category == AppCategory::Pinned && state.query.is_empty() {
            "No pinned apps yet. Switch to All and right-click any app to pin or add to a folder."
        } else {
            "No matching applications found."
        };
        return container(
            text::Text::new(hint)
                .size(13)
                .style(move |_: &Theme| text::Style {
                    color: Some(t.palette.text_muted),
                }),
        )
        .padding(Padding::from([24, 12]))
        .into();
    }

    for entry in apps {
        let is_selected = state.selected_app_id.as_deref() == Some(entry.id.as_str());
        tiles.push(tile::app_tile(
            entry,
            store,
            is_selected,
            LauncherMsg::LaunchApp {
                id: entry.id.clone(),
            },
            LauncherMsg::SelectAppForActions {
                id: entry.id.clone(),
            },
        ));
    }

    pack_grid(tiles)
}

fn folder_grid<'a>(
    state: &'a LauncherState,
    catalog: &'a AppCatalog,
    store: &'a SharedStore,
    folder_name: &str,
) -> Element<'a, LauncherMsg, Theme, iced::Renderer> {
    let Some(folder) = catalog.config.folders.iter().find(|f| f.name == folder_name) else {
        return container("").into();
    };

    let tiles: Vec<Element<'a, LauncherMsg, Theme, iced::Renderer>> = folder
        .apps
        .iter()
        .filter_map(|id| catalog.get(id))
        .map(|entry| {
            let is_selected = state.selected_app_id.as_deref() == Some(entry.id.as_str());
            tile::app_tile(
                entry,
                store,
                is_selected,
                LauncherMsg::LaunchApp {
                    id: entry.id.clone(),
                },
                LauncherMsg::SelectAppForActions {
                    id: entry.id.clone(),
                },
            )
        })
        .collect();

    if tiles.is_empty() {
        let t = tokens();
        return container(
            text::Text::new("Empty folder. Right-click any app in All to add it here.")
                .size(13)
                .style(move |_: &Theme| text::Style {
                    color: Some(t.palette.text_muted),
                }),
        )
        .padding(Padding::from([24, 12]))
        .into();
    }

    pack_grid(tiles)
}

fn pack_grid<'a>(
    tiles: Vec<Element<'a, LauncherMsg, Theme, iced::Renderer>>,
) -> Element<'a, LauncherMsg, Theme, iced::Renderer> {
    let mut rows = Column::new().spacing(8);
    let mut current_row = Row::new().spacing(8);
    let mut count = 0usize;

    for tile in tiles {
        current_row = current_row.push(tile);
        count += 1;
        if count == GRID_COLS {
            rows = rows.push(current_row);
            current_row = Row::new().spacing(8);
            count = 0;
        }
    }

    if count > 0 {
        rows = rows.push(current_row);
    }

    rows.into()
}

fn folder_header<'a>(name: &str) -> Element<'a, LauncherMsg, Theme, iced::Renderer> {
    let t = tokens();
    let back = action_pill("← Back", t.palette.accent, LauncherMsg::CloseFolder);
    let title = text::Text::new(name.to_string())
        .font(font_with_weight(Weight::Bold))
        .size(14)
        .style(move |_: &Theme| text::Style {
            color: Some(t.palette.warning),
        });
    let delete = action_pill(
        "Delete Folder",
        t.palette.danger,
        LauncherMsg::DeleteFolder {
            name: name.to_string(),
        },
    );

    Row::new()
        .spacing(10)
        .align_y(Vertical::Center)
        .push(back)
        .push(title)
        .push(space::horizontal())
        .push(delete)
        .into()
}

fn new_folder_row<'a>(draft: &str) -> Element<'a, LauncherMsg, Theme, iced::Renderer> {
    let t = tokens();
    let input = text_input("New folder name…", draft)
        .on_input(|name| LauncherMsg::NewFolderInput { name })
        .on_submit(LauncherMsg::CreateFolder)
        .padding(Padding::from([5, 8]))
        .size(12)
        .width(Length::Fixed(220.0));

    let btn = action_pill("+ Folder", t.palette.warning, LauncherMsg::CreateFolder);

    Row::new()
        .spacing(6)
        .align_y(Vertical::Center)
        .push(input)
        .push(btn)
        .push(space::horizontal())
        .push(
            text::Text::new("Right-click app to pin / organize · Right-click folder to delete")
                .size(11)
                .style(move |_: &Theme| text::Style {
                    color: Some(t.palette.text_muted),
                }),
        )
        .into()
}

fn action_bar<'a>(
    entry: &'a AppEntry,
    catalog: &'a AppCatalog,
    open_folder: Option<&str>,
) -> Element<'a, LauncherMsg, Theme, iced::Renderer> {
    let t = tokens();
    let pin_label = if catalog.config.is_pinned(&entry.id) {
        "Unpin"
    } else {
        "Pin"
    };
    let dock_label = if catalog.config.is_dock_pinned(&entry.id) {
        "Unpin from Dock"
    } else {
        "Pin to Dock"
    };

    let mut row = Row::new()
        .spacing(6)
        .align_y(Vertical::Center)
        .push(
            text::Text::new(entry.name.as_str())
                .font(font_with_weight(Weight::Bold))
                .size(12)
                .wrapping(Wrapping::None)
                .style(move |_: &Theme| text::Style {
                    color: Some(t.palette.warning),
                }),
        )
        .push(action_pill(
            pin_label,
            t.palette.accent,
            LauncherMsg::TogglePin {
                id: entry.id.clone(),
            },
        ))
        .push(action_pill(
            dock_label,
            t.palette.warning,
            LauncherMsg::ToggleDockPin {
                id: entry.id.clone(),
            },
        ));

    if let Some(folder) = open_folder {
        row = row.push(action_pill(
            "Remove from Folder",
            t.palette.danger,
            LauncherMsg::RemoveFromFolder {
                folder: folder.to_string(),
                app_id: entry.id.clone(),
            },
        ));
    } else {
        for folder in &catalog.config.folders {
            row = row.push(action_pill(
                format!("+ {}", folder.name),
                t.palette.success,
                LauncherMsg::AddToFolder {
                    folder: folder.name.clone(),
                    app_id: entry.id.clone(),
                },
            ));
        }
    }

    row = row
        .push(space::horizontal())
        .push(action_pill("✕", t.palette.text_muted, LauncherMsg::ClearSelection));

    row.into()
}

fn action_pill<'a>(
    label: impl Into<String>,
    color: Color,
    msg: LauncherMsg,
) -> Element<'a, LauncherMsg, Theme, iced::Renderer> {
    let t = tokens();
    let text_el = text::Text::new(label.into())
        .font(font_with_weight(Weight::Bold))
        .size(12)
        .wrapping(Wrapping::None)
        .style(move |_: &Theme| text::Style { color: Some(color) });

    interactive(text_el)
        .padding(Padding::from([4.0, 8.0]))
        .hover_mode(snappy())
        .press_mode(snappy())
        .on_press(msg)
        .style(move |_theme, state| {
            let mut s = t.palette.ghost_surface(state, Some(color), PILL_RADIUS);
            s.border = Border {
                color: Color { a: 0.45, ..color },
                width: 1.0,
                radius: PILL_RADIUS.into(),
            };
            s
        })
        .into()
}
