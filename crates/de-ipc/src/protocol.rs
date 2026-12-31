use serde::{Deserialize, Serialize};

/// Commands sent from `de-settings`, CLI keybinds, or companion daemons to `de-shell`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ShellCommand {
    Ping,
    ToggleSurface { name: String },
    ShowOsd { kind: String, value: f32 },
    SetPalette { name: String },
}

/// Replies returned by `de-shell` for one-shot [`ShellCommand`] requests.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ShellReply {
    Ok,
    Pong,
    Error { message: String },
}
