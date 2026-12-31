use iced_core::Size;
use iced_exwlshell::actions::IcedNewPopupSettings;
use iced_exwlshell::reexport::{Anchor, Extent, LayerSize, NewLayerShellSettings, PixelSize};

/// Sizing strategy for a Wayland layer-shell or popup surface.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum SizingMode {
    /// Static surface size controlled by initial settings or explicit `LayoutChange`/`RepositionPopup`.
    #[default]
    Fixed,
    /// Wraps the window's view in `de_ui::measure` and sends deduplicated `LayoutChange`
    /// (for layer surfaces) or `PopupReposition` (for popups) whenever the ceil-rounded
    /// logical content size changes.
    AutoResize { max_size: Option<Size> },
    /// Allocates the surface at `max_size` up front so 60–144 Hz animated floating shells
    /// never spam Wayland `LayoutChange`; pointer hit-testing is controlled via `SetInputRegion`.
    MaxBoundsInputRegion { max_size: Size },
}

/// Per-surface Wayland layout metadata tracked by the runtime.
#[derive(Debug, Clone, PartialEq)]
pub struct LayerMeta {
    pub anchor: Anchor,
    pub sizing: SizingMode,
    pub last_size: Option<Size<u32>>,
    popup: Option<IcedNewPopupSettings>,
}

impl LayerMeta {
    pub fn from_settings(settings: &NewLayerShellSettings, sizing: SizingMode) -> Self {
        Self {
            anchor: settings.anchor,
            sizing,
            last_size: exact_size(settings.size),
            popup: None,
        }
    }

    pub fn from_popup(settings: &IcedNewPopupSettings, sizing: SizingMode) -> Self {
        let (w, h) = settings.size.to_set();
        Self {
            anchor: Anchor::empty(),
            sizing,
            last_size: Some(Size::new(w, h)),
            popup: Some(settings.clone()),
        }
    }

    pub fn is_popup(&self) -> bool {
        self.popup.is_some()
    }

    /// Updates cached `anchor` and `last_size` when an explicit `LayoutChange` is issued.
    pub fn record_layout(&mut self, anchor: Anchor, size: LayerSize) {
        self.anchor = anchor;
        self.last_size = exact_size(size);
    }

    /// Updates cached popup settings and `last_size` when an explicit `RepositionPopup` is issued.
    pub fn record_popup_reposition(&mut self, settings: &IcedNewPopupSettings) {
        let (w, h) = settings.size.to_set();
        self.last_size = Some(Size::new(w, h));
        self.popup = Some(settings.clone());
    }

    /// Records a newly measured logical size for `AutoResize` layer surfaces.
    ///
    /// Returns `Some(LayerSize)` only when both dimensions are non-zero and differ from
    /// `self.last_size`, avoiding redundant Wayland `LayoutChange` requests.
    pub fn record_resize(&mut self, size: Size<u32>) -> Option<LayerSize> {
        let width = Extent::try_px(size.width)?;
        let height = Extent::try_px(size.height)?;

        if self.last_size == Some(size) {
            return None;
        }

        self.last_size = Some(size);
        Some(LayerSize { width, height })
    }

    /// Records a newly measured logical size for `AutoResize` popup surfaces.
    ///
    /// Returns updated `IcedNewPopupSettings` only when both dimensions are non-zero and
    /// differ from `self.last_size`.
    pub fn record_popup_resize(&mut self, size: Size<u32>) -> Option<IcedNewPopupSettings> {
        let pixel_size = PixelSize::try_px(size.width, size.height)?;
        if self.last_size == Some(size) {
            return None;
        }
        let popup = self.popup.as_mut()?;
        popup.size = pixel_size;
        self.last_size = Some(size);
        Some(popup.clone())
    }
}

fn exact_size(size: LayerSize) -> Option<Size<u32>> {
    match (size.width, size.height) {
        (Extent::Exact(w), Extent::Exact(h)) => Some(Size::new(w.get(), h.get())),
        _ => None,
    }
}
