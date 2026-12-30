use std::collections::HashMap;

use iced_core::{Element, window};
use iced_exwlshell::redraw::Scope;
use iced_futures::Subscription;
use iced_runtime::Task;

use super::empty::Empty;
use crate::context::{ShellCtx, WindowCmd};
use crate::layer::{LayerMeta, SizingMode};
use crate::message::{RootMsg, ShellAction, WindowAction};
use crate::store::SharedStore;
use crate::window::ErasedWindow;

struct WindowEntry<Theme, Renderer> {
    window: Box<dyn ErasedWindow<Theme, Renderer>>,
    meta: LayerMeta,
}

/// Headlessly testable multi-window runtime state holding dynamic surfaces and [`SharedStore`].
pub struct ShellApp<Theme, Renderer> {
    windows: HashMap<window::Id, WindowEntry<Theme, Renderer>>,
    store: SharedStore,
}

impl<Theme, Renderer> Default for ShellApp<Theme, Renderer> {
    fn default() -> Self {
        Self::new()
    }
}

impl<Theme, Renderer> ShellApp<Theme, Renderer> {
    pub fn new() -> Self {
        Self {
            windows: HashMap::new(),
            store: SharedStore::new(),
        }
    }

    pub fn store(&self) -> &SharedStore {
        &self.store
    }

    pub fn store_mut(&mut self) -> &mut SharedStore {
        &mut self.store
    }

    pub fn window_count(&self) -> usize {
        self.windows.len()
    }

    pub fn contains_window(&self, id: window::Id) -> bool {
        self.windows.contains_key(&id)
    }

    pub fn layer_meta(&self, id: window::Id) -> Option<&LayerMeta> {
        self.windows.get(&id).map(|entry| &entry.meta)
    }

    /// Maps each [`RootMsg`] to its `iced_exwlshell` redraw [`Scope`].
    pub fn redraw_scope(msg: &RootMsg) -> Scope {
        match msg {
            RootMsg::Window(WindowAction::Message(id, _)) => Scope::Window(*id),
            RootMsg::Window(WindowAction::Resized(_, _) | WindowAction::Closed(_)) => Scope::None,
            RootMsg::StoreChanged => Scope::All,
            RootMsg::Shell(ShellAction::RedrawWindow { id }) => Scope::Window(*id),
            RootMsg::Shell(_) => Scope::None,
        }
    }
}

impl<Theme, Renderer> ShellApp<Theme, Renderer>
where
    Theme: 'static,
    Renderer: iced_core::Renderer + 'static,
{
    /// Seeds `SharedStore` and initial surfaces via `init`, returning the runtime state
    /// and batched `NewLayer` + `boot` tasks.
    pub fn boot(
        init: impl FnOnce(&mut SharedStore, &mut ShellCtx<Theme, Renderer>),
    ) -> (Self, Task<RootMsg>) {
        let mut app = Self::new();
        let mut root_ctx = ShellCtx::new(window::Id::unique());
        init(&mut app.store, &mut root_ctx);
        let task = app.apply_cmds(root_ctx.take_cmds());
        (app, task)
    }

    /// Applies a list of buffered [`WindowCmd`]s, recursively draining any commands produced
    /// by newly opened windows' `boot` hooks.
    pub fn apply_cmds(&mut self, cmds: Vec<WindowCmd<Theme, Renderer>>) -> Task<RootMsg> {
        let mut tasks = Vec::new();
        let mut queue = std::collections::VecDeque::from(cmds);

        while let Some(cmd) = queue.pop_front() {
            match cmd {
                WindowCmd::OpenLayer {
                    id,
                    mut window,
                    settings,
                    sizing,
                } => {
                    let meta = LayerMeta::from_settings(&settings, sizing);
                    let mut child_ctx = ShellCtx::new(id);
                    let boot_task = window.boot(id, &mut self.store, &mut child_ctx);

                    self.windows.insert(id, WindowEntry { window, meta });
                    tasks.push(Task::done(ShellAction::NewLayer { id, settings }.into()));
                    tasks.push(boot_task);

                    for nested in child_ctx.take_cmds() {
                        queue.push_back(nested);
                    }
                }
                WindowCmd::Close(id) => {
                    self.windows.remove(&id);
                    tasks.push(Task::done(ShellAction::RemoveWindow { id }.into()));
                }
                WindowCmd::Redraw(id) => {
                    tasks.push(Task::done(ShellAction::RedrawWindow { id }.into()));
                }
                WindowCmd::LayoutChange { id, anchor, size } => {
                    if let Some(entry) = self.windows.get_mut(&id) {
                        entry.meta.record_layout(anchor, size);
                    }
                    tasks.push(Task::done(
                        ShellAction::LayoutChange { id, anchor, size }.into(),
                    ));
                }
                WindowCmd::MarginChange { id, margin } => {
                    tasks.push(Task::done(ShellAction::MarginChange { id, margin }.into()));
                }
                WindowCmd::LayerChange { id, layer } => {
                    tasks.push(Task::done(ShellAction::LayerChange { id, layer }.into()));
                }
                WindowCmd::ExclusiveZoneChange { id, zone_size } => {
                    tasks.push(Task::done(
                        ShellAction::ExclusiveZoneChange { id, zone_size }.into(),
                    ));
                }
                WindowCmd::KeyboardInteractivityChange { id, interactivity } => {
                    tasks.push(Task::done(
                        ShellAction::KeyboardInteractivityChange { id, interactivity }.into(),
                    ));
                }
                WindowCmd::SetInputRegion { id, callback } => {
                    tasks.push(Task::done(
                        ShellAction::SetInputRegion { id, callback }.into(),
                    ));
                }
                WindowCmd::Shell(action) => {
                    tasks.push(Task::done(action.into()));
                }
                WindowCmd::NotifyStoreChanged => {
                    tasks.push(Task::done(RootMsg::StoreChanged));
                }
            }
        }

        Task::batch(tasks)
    }

    pub fn update(&mut self, msg: RootMsg) -> Task<RootMsg> {
        match msg {
            RootMsg::Window(WindowAction::Message(id, erased)) => {
                let mut ctx = ShellCtx::new(id);
                let Some(entry) = self.windows.get_mut(&id) else {
                    tracing::debug!(window_id = ?id, "dropped message for unknown window");
                    return Task::none();
                };

                let window_task = entry.window.update(id, erased, &mut self.store, &mut ctx);
                let cmd_task = self.apply_cmds(ctx.take_cmds());
                Task::batch([window_task, cmd_task])
            }
            RootMsg::Window(WindowAction::Resized(id, size)) => {
                let Some(entry) = self.windows.get_mut(&id) else {
                    return Task::none();
                };

                let Some(layer_size) = entry.meta.record_resize(size) else {
                    return Task::none();
                };

                Task::done(
                    ShellAction::LayoutChange {
                        id,
                        anchor: entry.meta.anchor,
                        size: layer_size,
                    }
                    .into(),
                )
            }
            RootMsg::Window(WindowAction::Closed(id)) => {
                self.windows.remove(&id);
                Task::none()
            }
            RootMsg::StoreChanged | RootMsg::Shell(_) => Task::none(),
        }
    }

    pub fn view(&self, id: window::Id) -> Element<'_, RootMsg, Theme, Renderer> {
        let Some(entry) = self.windows.get(&id) else {
            return Empty.into();
        };

        let content = entry.window.view(id, &self.store);

        match entry.meta.sizing {
            SizingMode::AutoResize { max_size } => {
                let mut measured = de_ui::measure(content)
                    .on_resize(move |size| WindowAction::Resized(id, size).into());
                if let Some(max) = max_size {
                    measured = measured.max_size(max);
                }
                measured.into()
            }
            SizingMode::Fixed | SizingMode::MaxBoundsInputRegion { .. } => content,
        }
    }

    pub fn subscription(&self) -> Subscription<RootMsg> {
        let mut subs = Vec::with_capacity(self.windows.len() + 1);
        subs.push(iced_runtime::window::close_events().map(wrap_window_closed));

        for (&id, entry) in &self.windows {
            subs.push(entry.window.subscription(id, &self.store));
        }

        Subscription::batch(subs)
    }

    pub fn title(&self, id: window::Id) -> Option<String> {
        self.windows
            .get(&id)
            .and_then(|entry| entry.window.title(&self.store))
    }
}

/// Non-capturing function item for `Subscription::map` zero-sized closure enforcement.
fn wrap_window_closed(id: window::Id) -> RootMsg {
    WindowAction::Closed(id).into()
}
