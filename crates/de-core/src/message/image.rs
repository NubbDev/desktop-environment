use super::RootMsg;

/// Async image fetch and cache maintenance events routed under [`RootMsg::Image`].
#[derive(Debug)]
pub enum ImageAction {
    Loaded { url: String, bytes: Vec<u8> },
    Failed { url: String, error: String },
    Prune,
}

impl From<ImageAction> for RootMsg {
    fn from(action: ImageAction) -> Self {
        RootMsg::Image(action)
    }
}
