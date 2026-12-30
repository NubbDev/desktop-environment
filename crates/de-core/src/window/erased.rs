use iced_core::{Element, window};
use iced_futures::Subscription;
use iced_runtime::Task;

use crate::{ErasedMsg, RootMsg, SharedStore, context::ShellCtx};

pub trait ErasedWindow<Theme, Renderer> {
    fn boot(
        &mut self,
        _id: window::Id,
        _store: &mut SharedStore,
        _ctx: &mut ShellCtx<Theme, Renderer>,
    ) -> Task<RootMsg> {
        Task::none()
    }

    fn view<'a>(
        &'a self,
        id: window::Id,
        store: &'a SharedStore,
    ) -> Element<'a, RootMsg, Theme, Renderer>;

    fn update(
        &mut self,
        id: window::Id,
        msg: ErasedMsg,
        store: &mut SharedStore,
        ctx: &mut ShellCtx<Theme, Renderer>,
    ) -> Task<RootMsg>;

    fn subscription(&self, _id: window::Id, _store: &SharedStore) -> Subscription<RootMsg> {
        Subscription::none()
    }

    fn title(&self, _store: &SharedStore) -> Option<String> {
        None
    }
}
