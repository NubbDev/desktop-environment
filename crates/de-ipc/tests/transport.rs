mod common;

use de_ipc::{
    IpcClient, IpcError, IpcServer, MAX_FRAME_BYTES, ShellCommand, ShellReply, socket_path,
    write_frame,
};

#[tokio::test]
async fn recovers_stale_socket_and_rejects_live_duplicate() {
    let path = common::temp_socket("stale");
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
async fn concurrent_clients_roundtrip_on_single_server() {
    let path = common::temp_socket("concurrent");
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
