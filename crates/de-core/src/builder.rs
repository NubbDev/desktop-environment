use std::marker::PhantomData;

use iced_core::Element;
use iced_futures::Subscription;
use iced_runtime::Task;

use crate::context::ShellCtx;
use crate::store::SharedStore;
use crate::window::{
    BootHook, ErasedWindow, SubHook, TitleHook, TypedWindow, UpdateHook, ViewHook,
};

/// Fluent builder that constructs a type-erased [`ErasedWindow`] from a private
/// `(State, Message)` pair.
///
/// Prefer [`build_window()`] so Rust can infer `State`, `Message`, `Theme`, and `Renderer`
/// from your closures without turbofish annotations.
///
/// # Example
/// ```rust,ignore
/// use de_core::build_window;
/// use iced::widget::{button, text};
/// use iced::Task;
///
/// #[derive(Default)]
/// struct Counter(u32);
/// enum Msg { Inc }
///
/// let window = build_window(Counter::default())
///     .view(|state, _store| button(text(state.0)).on_press(Msg::Inc).into())
///     .on_update(|state, Msg::Inc, _store, _ctx| {
///         state.0 += 1;
///         Task::none()
///     })
///     .build();
/// ```
pub struct WindowBuilder<S, M, Theme, Renderer> {
    state: S,
    boot_fn: Option<BootHook<S, M, Theme, Renderer>>,
    view_fn: Option<ViewHook<S, M, Theme, Renderer>>,
    update_fn: Option<UpdateHook<S, M, Theme, Renderer>>,
    sub_fn: Option<SubHook<S, M>>,
    title_fn: Option<TitleHook<S>>,
    _marker: PhantomData<fn() -> (M, Theme, Renderer)>,
}

impl<S, M, Theme, Renderer> WindowBuilder<S, M, Theme, Renderer>
where
    S: 'static,
    M: Send + 'static,
    Theme: 'static,
    Renderer: iced_core::Renderer + 'static,
{
    pub fn new(state: S) -> Self {
        Self {
            state,
            boot_fn: None,
            view_fn: None,
            update_fn: None,
            sub_fn: None,
            title_fn: None,
            _marker: PhantomData,
        }
    }

    pub fn on_boot(
        mut self,
        f: impl FnOnce(&mut S, &mut SharedStore, &mut ShellCtx<Theme, Renderer>) -> Task<M> + 'static,
    ) -> Self {
        self.boot_fn = Some(Box::new(f));
        self
    }

    pub fn view(
        mut self,
        f: impl for<'a> Fn(&'a S, &'a SharedStore) -> Element<'a, M, Theme, Renderer> + 'static,
    ) -> Self {
        self.view_fn = Some(Box::new(f));
        self
    }

    pub fn on_update(
        mut self,
        f: impl FnMut(&mut S, M, &mut SharedStore, &mut ShellCtx<Theme, Renderer>) -> Task<M> + 'static,
    ) -> Self {
        self.update_fn = Some(Box::new(f));
        self
    }

    pub fn subscription(
        mut self,
        f: impl Fn(&S, &SharedStore) -> Subscription<M> + 'static,
    ) -> Self {
        self.sub_fn = Some(Box::new(f));
        self
    }

    pub fn title(mut self, f: impl Fn(&S, &SharedStore) -> Option<String> + 'static) -> Self {
        self.title_fn = Some(Box::new(f));
        self
    }

    pub fn build(self) -> Box<dyn ErasedWindow<Theme, Renderer>> {
        let view_fn = self.view_fn.expect("WindowBuilder requires `.view(...)`");
        let update_fn = self
            .update_fn
            .unwrap_or_else(|| Box::new(|_, _, _, _| Task::none()));

        Box::new(TypedWindow::new(
            self.state,
            self.boot_fn,
            view_fn,
            update_fn,
            self.sub_fn,
            self.title_fn,
        ))
    }
}

pub fn build_window<State, Message, Theme, Renderer>(
    state: State,
) -> WindowBuilder<State, Message, Theme, Renderer>
where
    State: 'static,
    Message: Send + 'static,
    Theme: 'static,
    Renderer: iced_core::Renderer + 'static,
{
    WindowBuilder::new(state)
}
