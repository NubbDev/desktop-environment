use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use de_ipc::{
    IpcClient, IpcError, IpcServer, MAX_FRAME_BYTES, ShellCommand, ShellReply, WallpaperCommand,
    WallpaperReply, socket_path, write_frame,
};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp_socket(name: &str) -> PathBuf {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!(
        "de-ipc-test-{}-{}-{name}.sock",
        std::process::id(),
        n
    ))
}

#[tokio::test]
async fn request_reply_roundtrip_and_drop_cleanup() {
    let path = temp_socket("roundtrip");
    let server = IpcServer::bind(&path).await.unwrap();
    assert!(path.exists());

    let handle = tokio::spawn(async move {
        let mut conn = server.accept().await.unwrap();
        while let Some(cmd) = conn.recv::<ShellCommand>().await.unwrap() {
            let reply = match cmd {
                ShellCommand::Ping => ShellReply::Pong,
                ShellCommand::ToggleSurface { .. } => ShellReply::Ok,
                _ => ShellReply::Error {
                    message: "unsupported".into(),
                },
            };
            conn.send(&reply).await.unwrap();
        }
        server
    });

    let mut client = IpcClient::connect(&path).await.unwrap();
    let pong: ShellReply = client.request(&ShellCommand::Ping).await.unwrap();
    assert_eq!(pong, ShellReply::Pong);

    let ok: ShellReply = client
        .request(&ShellCommand::ToggleSurface {
            name: "launcher".into(),
        })
        .await
        .unwrap();
    assert_eq!(ok, ShellReply::Ok);

    drop(client);
    let server = handle.await.unwrap();
    drop(server);
    assert!(!path.exists(), "socket file should be removed on server drop");
}

#[tokio::test]
async fn streams_multiple_events_and_returns_none_on_eof() {
    let path = temp_socket("stream");
    let server = IpcServer::bind(&path).await.unwrap();

    let task = tokio::spawn(async move {
        let mut conn = server.accept().await.unwrap();
        conn.send(&ShellCommand::ShowOsd {
            kind: "volume".into(),
            value: 0.5,
        })
        .await
        .unwrap();
        conn.send(&ShellCommand::SetPalette {
            name: "one_dark_pro".into(),
        })
        .await
        .unwrap();
        // Dropping `conn` closes the stream cleanly.
    });

    let mut client = IpcClient::connect(&path).await.unwrap();
    assert_eq!(
        client.recv::<ShellCommand>().await.unwrap(),
        Some(ShellCommand::ShowOsd {
            kind: "volume".into(),
            value: 0.5,
        })
    );
    assert_eq!(
        client.recv::<ShellCommand>().await.unwrap(),
        Some(ShellCommand::SetPalette {
            name: "one_dark_pro".into(),
        })
    );
    assert_eq!(client.recv::<ShellCommand>().await.unwrap(), None);
    task.await.unwrap();
}

#[tokio::test]
async fn recovers_stale_socket_and_rejects_live_duplicate() {
    let path = temp_socket("stale");
    // Simulate a dead leftover socket file.
    std::fs::write(&path, b"").unwrap();

    let server = IpcServer::bind(&path).await.unwrap();

    // A second server binding the same live path must fail with AlreadyRunning.
    let err = IpcServer::bind(&path).await.err().unwrap();
    assert!(matches!(err, IpcError::AlreadyRunning(_)));

    drop(server);
}

#[tokio::test]
async fn rejects_oversized_frame() {
    let oversized = "x".repeat(MAX_FRAME_BYTES + 16);
    let mut sink = Vec::new();
    let err = write_frame(&mut sink, &oversized).await.unwrap_err();
    assert!(matches!(err, IpcError::MessageTooLarge { .. }));
}

#[tokio::test]
async fn wallpaper_command_and_reply_roundtrip() {
    let path = temp_socket("wallpaper");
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

#[tokio::test]
async fn concurrent_clients_roundtrip_on_single_server() {
    let path = temp_socket("concurrent");
    let server = IpcServer::bind(&path).await.unwrap();

    let server_task = tokio::spawn(async move {
        for _ in 0..3 {
            let mut conn = server.accept().await.unwrap();
            tokio::spawn(async move {
                if let Ok(Some(ShellCommand::Ping)) = conn.recv::<ShellCommand>().await {
                    let _ = conn.send(&ShellReply::Pong).await;
                }
            });
        }
    });

    let mut clients = Vec::new();
    for _ in 0..3 {
        let p = path.clone();
        clients.push(tokio::spawn(async move {
            let mut c = IpcClient::connect(&p).await.unwrap();
            c.request::<_, ShellReply>(&ShellCommand::Ping)
                .await
                .unwrap()
        }));
    }

    for h in clients {
        assert_eq!(h.await.unwrap(), ShellReply::Pong);
    }
    server_task.await.unwrap();
}

#[test]
fn socket_path_appends_sock_extension() {
    let p = socket_path("wallpaper").unwrap();
    assert_eq!(p.file_name().and_then(|n| n.to_str()), Some("wallpaper.sock"));
}
