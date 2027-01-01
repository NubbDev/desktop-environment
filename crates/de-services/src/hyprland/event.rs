use std::str::FromStr;

/// Parsed Hyprland `.socket2.sock` event (skips unhandled high-frequency events before allocating).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RawEvent {
    WorkspaceSwitched { id: i32 },
    MonitorFocused { name: String, workspace_id: i32 },
    WorkspaceCreated { id: i32 },
    WorkspaceRemoved { id: i32 },
    WorkspaceMoved { id: Option<i32>, monitor: String },
    WorkspaceRenamed { id: i32, name: String },
    Ignored,
}

impl FromStr for RawEvent {
    type Err = String;

    fn from_str(line: &str) -> Result<Self, Self::Err> {
        let line = line.trim_end_matches(['\n', '\r']);
        let Some((name, data)) = line.split_once(">>") else {
            return Err(format!("invalid Hyprland event format: {line}"));
        };

        let event = match name {
            "workspacev2" => {
                let id = data
                    .split(',')
                    .next()
                    .ok_or("missing workspace ID")?
                    .parse::<i32>()
                    .map_err(|e| format!("invalid workspace ID: {e}"))?;
                Self::WorkspaceSwitched { id }
            }
            "focusedmonv2" => {
                let mut parts = data.split(',');
                let name = parts.next().ok_or("missing monitor name")?.to_string();
                let workspace_id = parts
                    .next()
                    .ok_or("missing workspace ID")?
                    .parse::<i32>()
                    .map_err(|e| format!("invalid workspace ID: {e}"))?;
                Self::MonitorFocused { name, workspace_id }
            }
            "createworkspacev2" => {
                let id = data
                    .split(',')
                    .next()
                    .ok_or("missing workspace ID")?
                    .parse::<i32>()
                    .map_err(|e| format!("invalid workspace ID: {e}"))?;
                Self::WorkspaceCreated { id }
            }
            "destroyworkspacev2" => {
                let id = data
                    .split(',')
                    .next()
                    .ok_or("missing workspace ID")?
                    .parse::<i32>()
                    .map_err(|e| format!("invalid workspace ID: {e}"))?;
                Self::WorkspaceRemoved { id }
            }
            "moveworkspacev2" => {
                let mut parts = data.split(',');
                let id = parts.next().and_then(|s| s.parse::<i32>().ok());
                let _name = parts.next().ok_or("missing workspace name")?;
                let monitor = parts.next().ok_or("missing monitor name")?.to_string();
                Self::WorkspaceMoved { id, monitor }
            }
            "renameworkspace" => {
                let mut parts = data.split(',');
                let id = parts
                    .next()
                    .ok_or("missing workspace ID")?
                    .parse::<i32>()
                    .map_err(|e| format!("invalid workspace ID: {e}"))?;
                let name = parts.next().ok_or("missing workspace name")?.to_string();
                Self::WorkspaceRenamed { id, name }
            }
            _ => Self::Ignored,
        };

        Ok(event)
    }
}
