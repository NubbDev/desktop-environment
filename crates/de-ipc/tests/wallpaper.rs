mod common;

use de_ipc::{IpcClient, IpcServer, WallpaperCommand, WallpaperReply};

#[tokio::test]
async fn wallpaper_command_and_reply_roundtrip() {
    let path = common::temp_socket("wallpaper");
    let server = IpcServer::bind(&path).await.unwrap();

    let task = tokio::spawn(async move {
        let mut conn = server.accept().await.unwrap();
        let mut seen = Vec::new();
        while let Some(cmd) = conn.recv::<WallpaperCommand>().await.unwrap() {
            let reply = match &cmd {
                WallpaperCommand::Ping => WallpaperReply::Pong,
                _ => WallpaperReply::Ok,
            };
            seen.push(cmd);
            conn.send(&reply).await.unwrap();
        }
        seen
    });

    let mut client = IpcClient::connect(&path).await.unwrap();

    assert_eq!(
        client
            .request::<_, WallpaperReply>(&WallpaperCommand::Ping)
            .await
            .unwrap(),
        WallpaperReply::Pong
    );
    assert_eq!(
        client
            .request::<_, WallpaperReply>(&WallpaperCommand::SetSpanGroup {
                name: "main".into(),
                monitors: vec!["DP-1".into(), "DP-2".into()],
                path: "/tmp/4k.mp4".into(),
                fit: Some("cover".into()),
                fps: Some(30),
                speed: Some(1.25),
                filter: None,
                transition: None,
            })
            .await
            .unwrap(),
        WallpaperReply::Ok
    );
    assert_eq!(
        client
            .request::<_, WallpaperReply>(&WallpaperCommand::SetMonitor {
                monitor: Some("HDMI-A-1".into()),
                path: "/tmp/bg.png".into(),
                fit: None,
                fps: None,
                speed: None,
                filter: None,
                transition: None,
            })
            .await
            .unwrap(),
        WallpaperReply::Ok
    );
    assert_eq!(
        client
            .request::<_, WallpaperReply>(&WallpaperCommand::SetPaused { paused: true })
            .await
            .unwrap(),
        WallpaperReply::Ok
    );

    drop(client);
    let seen = task.await.unwrap();
    assert_eq!(seen.len(), 4);
}
