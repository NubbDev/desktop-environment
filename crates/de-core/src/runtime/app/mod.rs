mod monitor;
mod shell;
mod window;

use std::collections::{HashMap, VecDeque};

use iced_core::{Element, window::Id as WindowId};
use iced_exwlshell::redraw::Scope;
use iced_exwlshell::shell::{ShellEvent, ShellReceiver};
use iced_futures::Subscription;
use iced_runtime::Task;

use super::empty::Empty;
use crate::context::{ShellCtx, WindowCmd};
use crate::layer::{LayerMeta, SizingMode};
use crate::message::{MonitorAction, RootMsg, ShellAction, WindowAction};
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
            RootMsg::Window(WindowAction::Message(_, _))
            | RootMsg::Monitor(_)
            | RootMsg::StoreChanged => Scope::All,
            RootMsg::Window(WindowAction::Resized(_, _) | WindowAction::Closed(_)) => Scope::None,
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
                self.forget_window_tracking(id);
                Task::none()
            }
            RootMsg::Monitor(MonitorAction::Added(info)) => {
                let output_id = info.id;
                let is_new = self.store.get_or_default::<Monitors>().upsert(info.clone());
                if !is_new || self.per_monitor.is_empty() {
                    return Task::none();
                }

                let mut cmds = Vec::with_capacity(self.per_monitor.len());
                for spec in &self.per_monitor {
                    if !spec.matches(&info) {
                        continue;
                    }
                    let id = WindowId::unique();
                    let (settings, sizing, window) = spec.instantiate(&info, &self.store);
                    self.monitor_windows.entry(output_id).or_default().push(id);
                    cmds.push(WindowCmd::OpenLayer {
                        id,
                        window,
                        settings,
                        sizing,
                    });
                }
                self.apply_cmds(cmds)
            }
            RootMsg::Monitor(MonitorAction::Updated(info)) => {
                self.store.get_or_default::<Monitors>().upsert(info);
                Task::none()
            }
            RootMsg::Monitor(MonitorAction::Removed(output_id)) => {
                if let Some(monitors) = self.store.get_mut::<Monitors>() {
                    monitors.remove(output_id);
                }

                let Some(ids) = self.monitor_windows.remove(&output_id) else {
                    return Task::none();
                };

                let mut cmds = Vec::new();
                for id in ids {
                    if self.windows.contains_key(&id) {
                        cmds.push(WindowCmd::Close(id));
                    }
                }
                self.apply_cmds(cmds)
            }
            RootMsg::Monitor(MonitorAction::WindowOutputChanged { window, output_id }) => {
                self.store
                    .get_or_default::<Monitors>()
                    .set_window_output(window, output_id);
                Task::none()
            }
            RootMsg::StoreChanged | RootMsg::Shell(_) => Task::none(),
        }
    }

    pub fn view(&self, id: WindowId) -> Element<'_, RootMsg, Theme, Renderer> {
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
        let mut subs = Vec::with_capacity(self.windows.len() + 2);
        subs.push(iced_runtime::window::close_events().map(wrap_window_closed));

        if let Some(receiver) = &self.shell_receiver {
            subs.push(receiver.listen().filter_map(map_shell_event));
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
fn wrap_window_closed(id: WindowId) -> RootMsg {
    WindowAction::Closed(id).into()
}

/// Non-capturing function item mapping `iced_exwlshell::shell::ShellEvent` into [`RootMsg`].
fn map_shell_event(event: ShellEvent) -> Option<RootMsg> {
    match event {
        ShellEvent::OutputAdded(info) => {
            Some(MonitorAction::Added(MonitorInfo::from_wayland(info)).into())
        }
        ShellEvent::OutputUpdated(info) => {
            Some(MonitorAction::Updated(MonitorInfo::from_wayland(info)).into())
        }
        ShellEvent::OutputRemoved(info) => Some(MonitorAction::Removed(info.id).into()),
        ShellEvent::WindowOutputChanged { window, output } => Some(
            MonitorAction::WindowOutputChanged {
                window,
                output_id: output.map(|o| o.id),
            }
            .into(),
        ),
        _ => None,
    }
}
