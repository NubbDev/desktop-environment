use iced_exwlshell::reexport::NewLayerShellSettings;

use super::MonitorInfo;
use crate::layer::SizingMode;
use crate::store::SharedStore;
use crate::window::ErasedWindow;

/// Whitelist/blacklist filter controlling which monitors receive a duplicated layer surface.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum MonitorFilter {
    /// Spawn on every connected monitor.
    #[default]
    All,
    /// Whitelist: spawn only on monitors whose name is in this list (e.g. `"DP-1"`).
    Only(Vec<String>),
    /// Blacklist: spawn on every monitor except those whose name is in this list.
    Except(Vec<String>),
}

impl MonitorFilter {
    pub fn all() -> Self {
        Self::All
    }

    pub fn only(names: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self::Only(names.into_iter().map(Into::into).collect())
    }

    pub fn except(names: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self::Except(names.into_iter().map(Into::into).collect())
    }

    pub fn matches(&self, monitor: &MonitorInfo) -> bool {
        match self {
            Self::All => true,
            Self::Only(allowed) => allowed.iter().any(|name| name == &monitor.name),
            Self::Except(blocked) => !blocked.iter().any(|name| name == &monitor.name),
        }
    }
}

type PerMonitorFactory<Theme, Renderer> = Box<
    dyn Fn(
        &MonitorInfo,
        &SharedStore,
    ) -> (
        NewLayerShellSettings,
        SizingMode,
        Box<dyn ErasedWindow<Theme, Renderer>>,
    ),
>;

/// Factory for layer surfaces that should be duplicated onto matching connected and
/// newly hot-plugged monitors.
pub struct PerMonitorSpec<Theme, Renderer> {
    filter: MonitorFilter,
    factory: PerMonitorFactory<Theme, Renderer>,
}

impl<Theme, Renderer> PerMonitorSpec<Theme, Renderer> {
    pub fn new(
        factory: impl Fn(
            &MonitorInfo,
            &SharedStore,
        ) -> (
            NewLayerShellSettings,
            SizingMode,
            Box<dyn ErasedWindow<Theme, Renderer>>,
        ) + 'static,
    ) -> Self {
        Self::with_filter(MonitorFilter::All, factory)
    }

    pub fn with_filter(
        filter: MonitorFilter,
        factory: impl Fn(
            &MonitorInfo,
            &SharedStore,
        ) -> (
            NewLayerShellSettings,
            SizingMode,
            Box<dyn ErasedWindow<Theme, Renderer>>,
        ) + 'static,
    ) -> Self {
        Self {
            filter,
            factory: Box::new(factory),
        }
    }

    pub fn matches(&self, monitor: &MonitorInfo) -> bool {
        self.filter.matches(monitor)
    }

    pub(crate) fn instantiate(
        &self,
        monitor: &MonitorInfo,
        store: &SharedStore,
    ) -> (
        NewLayerShellSettings,
        SizingMode,
        Box<dyn ErasedWindow<Theme, Renderer>>,
    ) {
        let (mut settings, sizing, window) = (self.factory)(monitor, store);
        settings.output_option = monitor.output_option();
        (settings, sizing, window)
    }
}
