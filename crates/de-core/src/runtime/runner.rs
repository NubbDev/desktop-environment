use std::cell::RefCell;

use iced_core::theme::{Base as DefaultStyle, Style as Appearance};
use iced_core::window;
use iced_exwlshell::settings::{ExWlSettings, LayerShellSettings, StartMode};
use iced_runtime::Task;

use super::ShellApp;
use crate::context::ShellCtx;
use crate::store::SharedStore;

type BootInitFn<Theme, Renderer> =
    Box<dyn FnOnce(&mut SharedStore, &mut ShellCtx<Theme, Renderer>)>;
type ThemeResolver<Theme, Renderer> =
    Box<dyn Fn(&ShellApp<Theme, Renderer>, window::Id) -> Option<Theme>>;
type StyleResolver<Theme, Renderer> =
    Box<dyn Fn(&ShellApp<Theme, Renderer>, &Theme) -> Appearance>;

/// Builder wiring [`ShellApp`] onto `iced_exwlshell::daemon` with `StartMode::Background`
/// and `keep_compositor_alive = true`.
pub struct ShellRunner<Theme, Renderer> {
    namespace: String,
    init: BootInitFn<Theme, Renderer>,
    theme_fn: Option<ThemeResolver<Theme, Renderer>>,
    style_fn: Option<StyleResolver<Theme, Renderer>>,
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
