use std::marker::PhantomData;

use iced_core::{Element, window};
use iced_futures::Subscription;
use iced_runtime::Task;

use super::ErasedWindow;
use crate::{
    ErasedMsg, RootMsg, SharedStore,
    context::ShellCtx,
    window::{BootHook, SubHook, TitleHook, UpdateHook, ViewHook},
};

pub struct TypedWindow<S, M, Theme, Renderer> {
    state: S,
    boot_fn: Option<BootHook<S, M, Theme, Renderer>>,
    view_fn: ViewHook<S, M, Theme, Renderer>,
    update_fn: UpdateHook<S, M, Theme, Renderer>,
    sub_fn: Option<SubHook<S, M>>,
    title_fn: Option<TitleHook<S>>,
    _marker: PhantomData<fn() -> (M, Theme, Renderer)>,
}

impl<S, M, Theme, Renderer> TypedWindow<S, M, Theme, Renderer> {
    pub(crate) fn new(
        state: S,
        boot_fn: Option<BootHook<S, M, Theme, Renderer>>,
        view_fn: ViewHook<S, M, Theme, Renderer>,
        update_fn: UpdateHook<S, M, Theme, Renderer>,
        sub_fn: Option<SubHook<S, M>>,
        title_fn: Option<TitleHook<S>>,
    ) -> Self {
        Self {
            state,
            boot_fn,
            view_fn,
            update_fn,
            sub_fn,
            title_fn,
            _marker: PhantomData,
        }
    }
}

impl<S, M, Theme, Renderer> ErasedWindow<Theme, Renderer> for TypedWindow<S, M, Theme, Renderer>
where
    S: 'static,
    M: Send + 'static,
    Theme: 'static,
    Renderer: iced_core::Renderer + 'static,
{
    fn boot(
        &mut self,
        id: window::Id,
        store: &mut SharedStore,
        ctx: &mut ShellCtx<Theme, Renderer>,
    ) -> Task<RootMsg> {
        let Some(boot_fn) = self.boot_fn.take() else {
            return Task::none();
        };
        boot_fn(&mut self.state, store, ctx).map(move |m| RootMsg::window_event(id, m))
    }

    fn view<'a>(
        &'a self,
        id: window::Id,
        store: &'a SharedStore,
    ) -> Element<'a, RootMsg, Theme, Renderer> {
        (self.view_fn)(&self.state, store).map(move |m| RootMsg::window_event(id, m))
    }

    fn update(
        &mut self,
        id: window::Id,
        msg: ErasedMsg,
        store: &mut SharedStore,
        ctx: &mut ShellCtx<Theme, Renderer>,
    ) -> Task<RootMsg> {
        let typed = match msg.downcast::<M>() {
            Ok(typed) => typed,
            Err(erased) => {
                tracing::warn!(
                    window_id = ?id,
                    expected = std::any::type_name::<M>(),
                    actual_type_id = ?erased.type_id(),
                    "dropped message with mismatched type"
                );
                return Task::none();
            }
        };

        (self.update_fn)(&mut self.state, typed, store, ctx)
            .map(move |m| RootMsg::window_event(id, m))
    }

    fn subscription(&self, id: window::Id, store: &SharedStore) -> Subscription<RootMsg> {
        let Some(sub_fn) = &self.sub_fn else {
            return Subscription::none();
        };
        sub_fn(&self.state, store)
            .with(id)
            .map(wrap_window_sub::<M>)
    }

    fn title(&self, store: &SharedStore) -> Option<String> {
        self.title_fn.as_ref().and_then(|f| f(&self.state, store))
    }
}

/// Non-capturing function item for `Subscription::map` without closure identity issues.
fn wrap_window_sub<M: Send + 'static>((id, msg): (window::Id, M)) -> RootMsg {
    RootMsg::window_event(id, msg)
}
