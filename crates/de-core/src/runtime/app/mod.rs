mod image;
mod monitor;
mod shell;
mod window;

use std::collections::{HashMap, VecDeque};

use iced_core::{Element, window::Id as WindowId};
use iced_exwlshell::redraw::Scope;
use iced_exwlshell::shell::ShellReceiver;
use iced_futures::Subscription;
use iced_runtime::Task;

use super::empty::Empty;
use crate::context::{ShellCtx, WindowCmd};
use crate::image_cache::ImageCache;
use crate::layer::{LayerMeta, SizingMode};
use crate::message::{RootMsg, ShellAction, WindowAction};
use crate::monitor::{MonitorInfo, Monitors, PerMonitorSpec};
use crate::store::SharedStore;
use crate::window::ErasedWindow;

struct WindowEntry<Theme, Renderer> {
    window: Box<dyn ErasedWindow<Theme, Renderer>>,
    meta: LayerMeta,
}

/// Headlessly testable multi-window runtime state holding dynamic surfaces and [`SharedStore`].
pub struct ShellApp<Theme, Renderer> {
    windows: HashMap<WindowId, WindowEntry<Theme, Renderer>>,
    store: SharedStore,
    shell_receiver: Option<ShellReceiver>,
    per_monitor: Vec<PerMonitorSpec<Theme, Renderer>>,
    monitor_windows: HashMap<u32, Vec<WindowId>>,
}

impl<Theme, Renderer> Default for ShellApp<Theme, Renderer> {
    fn default() -> Self {
        Self::new()
    }
}

impl<Theme, Renderer> ShellApp<Theme, Renderer> {
    pub fn new() -> Self {
        let mut store = SharedStore::new();
        store.insert(Monitors::new());
        store.insert(ImageCache::default());
        Self {
            windows: HashMap::new(),
            store,
            shell_receiver: None,
            per_monitor: Vec::new(),
            monitor_windows: HashMap::new(),
        }
    }

    pub(crate) fn with_shell_receiver(mut self, receiver: ShellReceiver) -> Self {
        self.shell_receiver = Some(receiver);
        self
    }

    pub fn store(&self) -> &SharedStore {
        &self.store
    }

    pub fn store_mut(&mut self) -> &mut SharedStore {
        &mut self.store
    }

    pub fn monitors(&self) -> &Monitors {
        self.store
            .get::<Monitors>()
            .expect("Monitors is always seeded in SharedStore")
    }

    pub fn images(&self) -> &ImageCache {
        self.store
            .get::<ImageCache>()
            .expect("ImageCache is always seeded in SharedStore")
    }

    pub fn window_count(&self) -> usize {
        self.windows.len()
    }

    pub fn contains_window(&self, id: WindowId) -> bool {
        self.windows.contains_key(&id)
    }

    pub fn layer_meta(&self, id: WindowId) -> Option<&LayerMeta> {
        self.windows.get(&id).map(|entry| &entry.meta)
    }

    /// Maps each [`RootMsg`] to its `iced_exwlshell` redraw [`Scope`].
    ///
    /// Note: in `iced_exwlshell` 0.21.4, any non-empty message batch calls `extract_all()`
    /// and rebuilds *every* open window's widget tree, resetting `last_status: Option<Status>`
    /// to `None` on standard `iced_widget`s (`pick_list`, `button`, `checkbox`, etc.). Those
    /// widgets only request redraws when `last_status.is_some_and(...)`, so rebuilt windows
    /// must receive a `RedrawRequested` (`Scope::All`) to repopulate `last_status`.
    /// High-frequency `Widget::Tree` animations emit zero `RootMsg`s and stay single-window.
    pub fn redraw_scope(msg: &RootMsg) -> Scope {
        match msg {
            RootMsg::Window(_)
            | RootMsg::Monitor(_)
            | RootMsg::Image(_)
            | RootMsg::StoreChanged => Scope::All,
            RootMsg::Shell(ShellAction::RedrawWindow { id }) => Scope::Window(*id),
            RootMsg::Shell(_) => Scope::None,
        }
    }

    fn forget_window_tracking(&mut self, id: WindowId) {
        if let Some(monitors) = self.store.get_mut::<Monitors>() {
            monitors.forget_window(id);
        }
        for ids in self.monitor_windows.values_mut() {
            ids.retain(|w| *w != id);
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
        let mut root_ctx = ShellCtx::new(WindowId::unique());
        init(&mut app.store, &mut root_ctx);
        let task = app.apply_cmds(root_ctx.take_cmds());
        (app, task)
    }

    /// Applies a list of buffered [`WindowCmd`]s, recursively draining any commands produced
    /// by newly opened windows' `boot` hooks.
    pub fn apply_cmds(&mut self, cmds: Vec<WindowCmd<Theme, Renderer>>) -> Task<RootMsg> {
        let mut tasks = Vec::new();
        let mut queue = VecDeque::from(cmds);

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
                WindowCmd::OpenPopup {
                    id,
                    mut window,
                    settings,
                    sizing,
                } => {
                    let meta = LayerMeta::from_popup(&settings, sizing);
                    let mut child_ctx = ShellCtx::new(id);
                    let boot_task = window.boot(id, &mut self.store, &mut child_ctx);

                    self.windows.insert(id, WindowEntry { window, meta });
                    tasks.push(Task::done(ShellAction::NewPopup { id, settings }.into()));
                    tasks.push(boot_task);

                    for nested in child_ctx.take_cmds() {
                        queue.push_back(nested);
                    }
                }
                WindowCmd::RepositionPopup { id, settings } => {
                    if let Some(entry) = self.windows.get_mut(&id) {
                        entry.meta.record_popup_reposition(&settings);
                    }
                    tasks.push(Task::done(
                        ShellAction::PopupReposition { id, settings }.into(),
                    ));
                }
                WindowCmd::RegisterPerMonitor(spec) => {
                    let existing: Vec<MonitorInfo> = self.monitors().all().cloned().collect();
                    for monitor in &existing {
                        if !spec.matches(monitor) {
                            continue;
                        }
                        let id = WindowId::unique();
                        let (settings, sizing, window) = spec.instantiate(monitor, &self.store);
                        self.monitor_windows.entry(monitor.id).or_default().push(id);
                        queue.push_back(WindowCmd::OpenLayer {
                            id,
                            window,
                            settings,
                            sizing,
                        });
                    }
                    self.per_monitor.push(spec);
                }
                WindowCmd::Close(id) => {
                    self.windows.remove(&id);
                    self.forget_window_tracking(id);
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
                WindowCmd::FetchImage { url } => {
                    let cache = self.store.get_or_default::<ImageCache>();
                    if cache.begin_fetch(url.clone()) {
                        let config = cache.config().clone();
                        tasks.push(image::spawn_fetch(url, &config));
                    }
                }
                WindowCmd::PruneImages => {
                    tasks.push(Task::done(crate::ImageAction::Prune.into()));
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
            RootMsg::Window(window_event) => window::update(self, window_event),
            RootMsg::Monitor(monitor_event) => monitor::update(self, monitor_event),
            RootMsg::Image(image_event) => image::update(self, image_event),
            RootMsg::StoreChanged | RootMsg::Shell(_) => Task::none(),
        }
    }

    pub fn view(&self, window_id: WindowId) -> Element<'_, RootMsg, Theme, Renderer> {
        let Some(entry) = self.windows.get(&window_id) else {
            return Empty.into();
        };

        let content = entry.window.view(window_id, &self.store);

        match entry.meta.sizing {
            SizingMode::AutoResize { max_size } => {
                let mut measured = de_ui::measure(content)
                    .on_resize(move |size| WindowAction::Resized { window_id, size }.into());
                if let Some(max) = max_size {
                    measured = measured.max_size(max);
                }
                measured.into()
            }
            SizingMode::Fixed | SizingMode::MaxBoundsInputRegion { .. } => content,
        }
    }

    pub fn subscription(&self) -> Subscription<RootMsg> {
        let mut subs = Vec::with_capacity(self.windows.len() + 3);
        subs.push(iced_runtime::window::close_events().map(wrap_window_closed));
        subs.push(image::prune_subscription(
            self.images().config().prune_interval,
        ));

        if let Some(receiver) = &self.shell_receiver {
            subs.push(receiver.listen().filter_map(shell::map_event));
        }

        for (&id, entry) in &self.windows {
            subs.push(entry.window.subscription(id, &self.store));
        }

        Subscription::batch(subs)
    }

    pub fn title(&self, id: WindowId) -> Option<String> {
        self.windows
            .get(&id)
            .and_then(|entry| entry.window.title(&self.store))
    }
}

/// Non-capturing function item for `Subscription::map` zero-sized closure enforcement.
fn wrap_window_closed(window_id: WindowId) -> RootMsg {
    WindowAction::Closed { window_id }.into()
}
