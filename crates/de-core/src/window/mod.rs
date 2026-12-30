mod erased;
mod typed;

use iced_core::Element;
use iced_futures::Subscription;
use iced_runtime::Task;

use crate::context::ShellCtx;
use crate::store::SharedStore;

pub use erased::ErasedWindow;
pub use typed::TypedWindow;

pub(crate) type BootHook<S, M, Theme, Renderer> =
    Box<dyn FnOnce(&mut S, &mut SharedStore, &mut ShellCtx<Theme, Renderer>) -> Task<M>>;
pub(crate) type ViewHook<S, M, Theme, Renderer> =
    Box<dyn for<'a> Fn(&'a S, &'a SharedStore) -> Element<'a, M, Theme, Renderer>>;
pub(crate) type UpdateHook<S, M, Theme, Renderer> =
    Box<dyn FnMut(&mut S, M, &mut SharedStore, &mut ShellCtx<Theme, Renderer>) -> Task<M>>;
pub(crate) type SubHook<S, M> = Box<dyn Fn(&S, &SharedStore) -> Subscription<M>>;
pub(crate) type TitleHook<S> = Box<dyn Fn(&S, &SharedStore) -> Option<String>>;
