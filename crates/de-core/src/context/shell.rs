use iced_core::Rectangle;
use iced_core::window::Id as WindowId;
use iced_exwlshell::actions::{IcedNewPopupSettings, RegionActionCB};
use iced_exwlshell::reexport::{
    Anchor, KeyboardInteractivity, Layer, LayerSize, Margin, NewLayerShellSettings, PixelSize,
    Position,
};

use super::WindowCmd;
use crate::ErasedWindow;
use crate::layer::SizingMode;
use crate::message::ShellAction;
use crate::monitor::{MonitorFilter, MonitorInfo, PerMonitorSpec};
use crate::store::SharedStore;

/// Per-window command buffer passed into `on_boot` and `on_update` hooks.
///
/// Commands pushed onto `ShellCtx` are drained and applied by [`crate::ShellApp`] immediately
/// after the hook returns (including recursively draining commands emitted by newly opened
/// windows' `on_boot` hooks).
///
/// # Example
/// ```rust,ignore
/// // Inside `on_update(|state, msg, store, ctx| ...)`:
/// ctx.fetch_image("https://example.com/album.jpg");
/// ctx.open_on_monitors(MonitorFilter::except(["HDMI-A-1"]), |monitor, _store| {
///     (settings, SizingMode::Fixed, build_bar(monitor.name.clone()))
/// });
/// ctx.mark_store_changed();
/// ```
pub struct ShellCtx<Theme, Renderer> {
    current: WindowId,
    cmds: Vec<WindowCmd<Theme, Renderer>>,
}

impl<Theme, Renderer> ShellCtx<Theme, Renderer> {
    pub fn new(current: WindowId) -> Self {
        Self {
            current,
            cmds: Vec::new(),
        }
    }

    pub fn id(&self) -> WindowId {
        self.current
    }

    pub fn close_self(&mut self) {
        self.cmds.push(WindowCmd::Close(self.current));
    }

    pub fn close(&mut self, id: WindowId) {
        self.cmds.push(WindowCmd::Close(id));
    }

    pub fn redraw_self(&mut self) {
        self.cmds.push(WindowCmd::Redraw(self.current));
    }

    pub fn redraw(&mut self, id: WindowId) {
        self.cmds.push(WindowCmd::Redraw(id));
    }

    pub fn open_layer(
        &mut self,
        settings: NewLayerShellSettings,
        sizing: SizingMode,
        window: Box<dyn ErasedWindow<Theme, Renderer>>,
    ) -> WindowId {
        let id = WindowId::unique();
        self.cmds.push(WindowCmd::OpenLayer {
            id,
            window,
            settings,
            sizing,
        });
        id
    }

    /// Opens a layer surface pinned to a single specific monitor.
    pub fn open_layer_on(
        &mut self,
        monitor: &MonitorInfo,
        mut settings: NewLayerShellSettings,
        sizing: SizingMode,
        window: Box<dyn ErasedWindow<Theme, Renderer>>,
    ) -> WindowId {
        settings.output_option = monitor.output_option();
        self.open_layer(settings, sizing, window)
    }

    /// Registers a layer surface factory that duplicates onto every connected monitor
    /// and automatically spawns on any newly hot-plugged monitor.
    pub fn open_on_all_monitors(
        &mut self,
        factory: impl Fn(
            &MonitorInfo,
            &SharedStore,
        ) -> (
            NewLayerShellSettings,
            SizingMode,
            Box<dyn ErasedWindow<Theme, Renderer>>,
        ) + 'static,
    ) {
        self.open_on_monitors(MonitorFilter::All, factory);
    }

    /// Registers a layer surface factory that duplicates onto every connected and
    /// hot-plugged monitor matching `filter` (`MonitorFilter::only` / `MonitorFilter::except`).
    pub fn open_on_monitors(
        &mut self,
        filter: MonitorFilter,
        factory: impl Fn(
            &MonitorInfo,
            &SharedStore,
        ) -> (
            NewLayerShellSettings,
            SizingMode,
            Box<dyn ErasedWindow<Theme, Renderer>>,
        ) + 'static,
    ) {
        self.cmds
            .push(WindowCmd::RegisterPerMonitor(PerMonitorSpec::with_filter(
                filter, factory,
            )));
    }

    /// Opens an `xdg_popup` using explicit `IcedNewPopupSettings`.
    pub fn open_popup(
        &mut self,
        settings: IcedNewPopupSettings,
        sizing: SizingMode,
        window: Box<dyn ErasedWindow<Theme, Renderer>>,
    ) -> WindowId {
        let id = WindowId::unique();
        self.cmds.push(WindowCmd::OpenPopup {
            id,
            window,
            settings,
            sizing,
        });
        id
    }

    /// Opens an `xdg_popup` anchored directly to `anchor_rect` on the current surface.
    pub fn open_popup_anchored(
        &mut self,
        anchor_rect: Rectangle,
        size: PixelSize,
        sizing: SizingMode,
        window: Box<dyn ErasedWindow<Theme, Renderer>>,
    ) -> WindowId {
        let anchor_pos = Position::new(anchor_rect.x.floor() as i32, anchor_rect.y.floor() as i32);
        let anchor_size = PixelSize::px(
            anchor_rect.width.ceil().max(1.0) as u32,
            anchor_rect.height.ceil().max(1.0) as u32,
        );
        let settings = IcedNewPopupSettings::new(self.current, size, anchor_pos, anchor_size);
        self.open_popup(settings, sizing, window)
    }

    /// Repositions or resizes an already-mapped `xdg_popup`.
    pub fn reposition_popup(&mut self, id: WindowId, settings: IcedNewPopupSettings) {
        self.cmds.push(WindowCmd::RepositionPopup { id, settings });
    }

    pub fn set_layout(&mut self, id: WindowId, anchor: Anchor, size: LayerSize) {
        self.cmds.push(WindowCmd::LayoutChange { id, anchor, size });
    }

    pub fn set_margin(&mut self, id: WindowId, margin: Margin) {
        self.cmds.push(WindowCmd::MarginChange { id, margin });
    }

    pub fn set_layer(&mut self, id: WindowId, layer: Layer) {
        self.cmds.push(WindowCmd::LayerChange { id, layer });
    }

    pub fn set_exclusive_zone(&mut self, id: WindowId, zone_size: i32) {
        self.cmds
            .push(WindowCmd::ExclusiveZoneChange { id, zone_size });
    }

    pub fn set_keyboard_interactivity(
        &mut self,
        id: WindowId,
        interactivity: KeyboardInteractivity,
    ) {
        self.cmds.push(WindowCmd::KeyboardInteractivityChange {
            id,
            interactivity,
        });
    }

    pub fn set_input_region(&mut self, id: WindowId, callback: RegionActionCB) {
        self.cmds.push(WindowCmd::SetInputRegion { id, callback });
    }

    pub fn send_shell_action(&mut self, action: ShellAction) {
        self.cmds.push(WindowCmd::Shell(action));
    }

    /// Requests a deduplicated image fetch into [`crate::ImageCache`] (RAM -> hashed disk -> HTTP).
    pub fn fetch_image(&mut self, url: impl Into<String>) {
        self.cmds.push(WindowCmd::FetchImage { url: url.into() });
    }

    /// Triggers an immediate TTL + LRU sweep of [`crate::ImageCache`].
    pub fn prune_images(&mut self) {
        self.cmds.push(WindowCmd::PruneImages);
    }

    pub fn mark_store_changed(&mut self) {
        self.cmds.push(WindowCmd::NotifyStoreChanged);
    }

    pub fn push(&mut self, cmd: WindowCmd<Theme, Renderer>) {
        self.cmds.push(cmd);
    }

    pub fn take_cmds(&mut self) -> Vec<WindowCmd<Theme, Renderer>> {
        std::mem::take(&mut self.cmds)
    }
}
