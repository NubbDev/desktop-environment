use de_ipc::{AudioCommand, AudioReply, AudioStateSnapshot, IpcClient};

/// Fetches the full live snapshot from the running `de-audio daemon`.
pub(crate) async fn fetch_snapshot() -> Result<AudioStateSnapshot, String> {
    let mut client = IpcClient::connect_service("audio")
        .await
        .map_err(|err| format!("daemon offline ({err})"))?;

    let reply: AudioReply = client
        .request(&AudioCommand::GetState)
        .await
        .map_err(|err| format!("IPC error: {err}"))?;

    match reply {
        AudioReply::State { snapshot } => Ok(snapshot),
        AudioReply::Error { message } => Err(message),
        _ => Err("unexpected reply from de-audio daemon".into()),
    }
}

/// Sends a mutation command to the daemon and immediately returns the refreshed snapshot.
pub(crate) async fn send_and_refresh(cmd: AudioCommand) -> Result<AudioStateSnapshot, String> {
    let mut client = IpcClient::connect_service("audio")
        .await
        .map_err(|err| format!("daemon offline ({err})"))?;

    let reply: AudioReply = client
        .request(&cmd)
        .await
        .map_err(|err| format!("IPC error: {err}"))?;

    if let AudioReply::Error { message } = reply {
        return Err(message);
    }

    let state_reply: AudioReply = client
        .request(&AudioCommand::GetState)
        .await
        .map_err(|err| format!("IPC error: {err}"))?;

    match state_reply {
        AudioReply::State { snapshot } => Ok(snapshot),
        AudioReply::Error { message } => Err(message),
        _ => Err("unexpected reply from de-audio daemon".into()),
    }
}
