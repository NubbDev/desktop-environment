use iced_core::Size;
use iced_exwlshell::reexport::OutputOption;
use iced_exwlshell::shell::ExWlOutputInfo;

/// Metadata for a connected Wayland output (`wl_output` / `xdg_output`).
#[derive(Debug, Clone)]
pub struct MonitorInfo {
    pub id: u32,
    pub name: String,
    /// Logical dimensions in Wayland surface coordinates.
    pub size: Size<u32>,
    /// Physical pixel dimensions of the current output mode.
    pub physical_size: Size<u32>,
    /// Logical compositor position `(x, y)`.
    pub position: (i32, i32),
    pub scale_factor: i32,
    wl_output: Option<ExWlOutputInfo>,
}

impl MonitorInfo {
    pub fn from_wayland(info: ExWlOutputInfo) -> Self {
        let id = info.id;
        let name = info
            .name
            .clone()
            .unwrap_or_else(|| format!("output-{id}"));
        let scale_factor = info.scale_factor.max(1);

        let physical_size = info
            .modes
            .iter()
            .find(|m| m.current)
            .map(|m| Size::new(m.dimensions.0.max(0) as u32, m.dimensions.1.max(0) as u32))
            .unwrap_or(Size::new(0, 0));

        let size = info
            .logical_size
            .map(|(w, h)| Size::new(w.max(0) as u32, h.max(0) as u32))
            .unwrap_or_else(|| {
                Size::new(
                    physical_size.width / scale_factor as u32,
                    physical_size.height / scale_factor as u32,
                )
            });

        let position = info.logical_position.unwrap_or((0, 0));

        Self {
            id,
            name,
            size,
            physical_size,
            position,
            scale_factor,
            wl_output: Some(info),
        }
    }

    /// Constructs a monitor entry without a live Wayland connection (for headless tests).
    pub fn new_headless(id: u32, name: impl Into<String>, size: Size<u32>) -> Self {
        Self {
            id,
            name: name.into(),
            size,
            physical_size: size,
            position: (0, 0),
            scale_factor: 1,
            wl_output: None,
        }
    }

    pub fn width(&self) -> u32 {
        self.size.width
    }

    pub fn height(&self) -> u32 {
        self.size.height
    }

    /// Returns `OutputOption::Output(wl_output)` when backed by Wayland, or `LastOutput` in tests.
    pub fn output_option(&self) -> OutputOption {
        match &self.wl_output {
            Some(info) => OutputOption::Output(info.wl_output()),
            None => OutputOption::LastOutput,
        }
    }
}
