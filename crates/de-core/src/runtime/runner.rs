use std::cell::RefCell;

use iced_core::theme::{Base as DefaultStyle, Style as Appearance};
use iced_core::{Font, window};
use iced_exwlshell::settings::{ExWlSettings, LayerShellSettings, StartMode};
use iced_runtime::Task;

use super::ShellApp;
use crate::context::ShellCtx;
use crate::store::SharedStore;

type BootInitFn<Theme, Renderer> =
    Box<dyn FnOnce(&mut SharedStore, &mut ShellCtx<Theme, Renderer>)>;
type ThemeResolver<Theme, Renderer> =
    Box<dyn Fn(&ShellApp<Theme, Renderer>, window::Id) -> Option<Theme>>;
type StyleResolver<Theme, Renderer> = Box<dyn Fn(&ShellApp<Theme, Renderer>, &Theme) -> Appearance>;

/// Builder wiring [`ShellApp`] onto `iced_exwlshell::daemon` with `StartMode::Background`,
/// `keep_compositor_alive = true`, multi-monitor `shell_broadcast`, and `redraw_scope`.
///
/// # Example
/// ```rust,ignore
/// use de_core::{ShellRunner, SizingMode};
/// use iced::{Color, Theme};
///
/// ShellRunner::<Theme, iced::Renderer>::new("my-shell", |store, ctx| {
///     ctx.open_on_all_monitors(|monitor, _store| (settings, SizingMode::Fixed, build_bar()));
/// })
/// .theme(|_, _| Some(Theme::Dark))
/// .style(|_, _| iced::theme::Style {
///     background_color: Color::TRANSPARENT,
///     text_color: Color::WHITE,
/// })
/// .antialiasing(true)
/// .run()?;
/// ```
pub struct ShellRunner<Theme, Renderer> {
    namespace: String,
    init: BootInitFn<Theme, Renderer>,
    theme_fn: Option<ThemeResolver<Theme, Renderer>>,
    style_fn: Option<StyleResolver<Theme, Renderer>>,
    default_font: Font,
    antialiasing: bool,
}

impl<Theme, Renderer> ShellRunner<Theme, Renderer>
where
    Theme: DefaultStyle + 'static,
    Renderer: iced_program::Renderer + 'static,
{
    pub fn new(
        namespace: impl Into<String>,
        init: impl FnOnce(&mut SharedStore, &mut ShellCtx<Theme, Renderer>) + 'static,
    ) -> Self {
        Self {
            namespace: namespace.into(),
            init: Box::new(init),
            theme_fn: None,
            style_fn: None,
            default_font: Font::DEFAULT,
            antialiasing: false,
        }
    }

    pub fn theme(
        mut self,
        f: impl Fn(&ShellApp<Theme, Renderer>, window::Id) -> Option<Theme> + 'static,
    ) -> Self {
        self.theme_fn = Some(Box::new(f));
        self
    }

    pub fn style(
        mut self,
        f: impl Fn(&ShellApp<Theme, Renderer>, &Theme) -> Appearance + 'static,
    ) -> Self {
        self.style_fn = Some(Box::new(f));
        self
    }

    pub fn default_font(mut self, font: Font) -> Self {
        self.default_font = font;
        self
    }

    pub fn antialiasing(mut self, antialiasing: bool) -> Self {
        self.antialiasing = antialiasing;
        self
    }

    pub fn run(self) -> iced_exwlshell::Result {
        let init_cell = RefCell::new(Some(self.init));
        let namespace = self.namespace;
        let theme_fn = self.theme_fn;
        let style_fn = self.style_fn;
        let (shell_broadcast, shell_receiver) = iced_exwlshell::shell::channel();

        let daemon = iced_exwlshell::daemon(
            move || {
                let (app, task) = if let Some(init) = init_cell.borrow_mut().take() {
                    ShellApp::boot(init)
                } else {
                    (ShellApp::new(), Task::none())
                };
                (app.with_shell_receiver(shell_receiver.clone()), task)
            },
            move || namespace.clone(),
            ShellApp::update,
            ShellApp::view,
        )
        .title(ShellApp::title)
        .subscription(ShellApp::subscription)
        .redraw_scope(ShellApp::<Theme, Renderer>::redraw_scope)
        .default_font(self.default_font)
        .antialiasing(self.antialiasing)
        .wl_settings(ExWlSettings {
            keep_compositor_alive: true,
            shell_broadcast,
            layer_settings: LayerShellSettings {
                start_mode: StartMode::Background,
                ..Default::default()
            },
            ..Default::default()
        });

        match (theme_fn, style_fn) {
            (Some(theme_fn), Some(style_fn)) => daemon
                .theme(move |app: &ShellApp<Theme, Renderer>, id: window::Id| theme_fn(app, id))
                .style(move |app: &ShellApp<Theme, Renderer>, theme: &Theme| style_fn(app, theme))
                .run(),
            (Some(theme_fn), None) => daemon
                .theme(move |app: &ShellApp<Theme, Renderer>, id: window::Id| theme_fn(app, id))
                .run(),
            (None, Some(style_fn)) => daemon
                .style(move |app: &ShellApp<Theme, Renderer>, theme: &Theme| style_fn(app, theme))
                .run(),
            (None, None) => daemon.run(),
        }
    }
}
