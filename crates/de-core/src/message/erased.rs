use std::any::{Any, TypeId};
use std::fmt;

/// Type-erased wrapper (`Box<dyn Any + Send>`) for a single window's private message type.
///
/// Created automatically by [`crate::TypedWindow`] when erasing `M` into [`crate::RootMsg`],
/// and downcast back to `M` when routed to that window's `update` hook. Application code
/// rarely needs to construct `ErasedMsg` directly.
pub struct ErasedMsg(Box<dyn Any + Send>);

impl ErasedMsg {
    pub fn new<M: Send + 'static>(msg: M) -> Self {
        Self(Box::new(msg))
    }

    pub fn downcast<M: 'static>(self) -> Result<M, Self> {
        self.0.downcast::<M>().map(|b| *b).map_err(Self)
    }

    pub fn type_id(&self) -> TypeId {
        (*self.0).type_id()
    }
}

impl fmt::Debug for ErasedMsg {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ErasedMsg")
            .field("type_id", &self.type_id())
            .finish()
    }
}
