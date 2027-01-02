mod common;

use de_ipc::{IpcClient, IpcServer, ShellCommand, ShellReply};

#[tokio::test]
async fn request_reply_roundtrip_and_drop_cleanup() {
    let path = common::temp_socket("shell-roundtrip");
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
    let path = common::temp_socket("shell-stream");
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
