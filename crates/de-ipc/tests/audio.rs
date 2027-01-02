mod common;

use de_ipc::{
    AudioCommand, AudioReply, ChannelFormat, ChannelKind, EndpointDirection, IpcClient, IpcServer,
    PluginSlot, PortPair,
};

#[tokio::test]
async fn audio_command_and_reply_roundtrip() {
    let path = common::temp_socket("audio");
    let server = IpcServer::bind(&path).await.unwrap();

    let task = tokio::spawn(async move {
        let mut conn = server.accept().await.unwrap();
        let mut seen = Vec::new();
        while let Some(cmd) = conn.recv::<AudioCommand>().await.unwrap() {
            let reply = match &cmd {
                AudioCommand::Ping => AudioReply::Pong,
                _ => AudioReply::Ok,
            };
            seen.push(cmd);
            conn.send(&reply).await.unwrap();
        }
        seen
    });

    let mut client = IpcClient::connect(&path).await.unwrap();

    assert_eq!(
        client
            .request::<_, AudioReply>(&AudioCommand::Ping)
            .await
            .unwrap(),
        AudioReply::Pong
    );
    assert_eq!(
        client
            .request::<_, AudioReply>(&AudioCommand::CreateChannel {
                name: "Music".into(),
                kind: ChannelKind::Playback,
                format: ChannelFormat::Stereo,
            })
            .await
            .unwrap(),
        AudioReply::Ok
    );
    assert_eq!(
        client
            .request::<_, AudioReply>(&AudioCommand::SaveEndpoint {
                endpoint: PortPair {
                    name: "Monitors".into(),
                    node_name: "alsa_output.pci-0000_01_00.1.pro-output-3".into(),
                    direction: EndpointDirection::Output,
                    ports: vec!["playback_AUX0".into(), "playback_AUX1".into()],
                },
            })
            .await
            .unwrap(),
        AudioReply::Ok
    );
    assert_eq!(
        client
            .request::<_, AudioReply>(&AudioCommand::AddPluginSlot {
                channel_id: "music".into(),
                slot: PluginSlot {
                    id: "com.example.eq".into(),
                    name: "Parametric EQ".into(),
                    format: "clap".into(),
                    bundle_path: "/usr/lib/clap/eq.clap".into(),
                    state_b64: None,
                    bypassed: false,
                },
            })
            .await
            .unwrap(),
        AudioReply::Ok
    );

    drop(client);
    let seen = task.await.unwrap();
    assert_eq!(seen.len(), 4);
}
