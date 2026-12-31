use super::*;

#[tokio::test]
async fn output_drains_when_the_attached_client_never_reads() {
    let (dir, daemon) = common::start_daemon().await;
    let mut client = Client::connect(dir.path()).await.unwrap();
    let id = create(
        &mut client,
        &[
            "sh",
            "-c",
            "read line; head -c 20000000 /dev/zero | tr '\\0' x",
        ],
        vec![],
    )
    .await;
    let mut stalled = Client::connect(dir.path())
        .await
        .unwrap()
        .attach(
            &id,
            AttachOptions::new(Size { cols: 40, rows: 5 }, AttachMode::Plain),
        )
        .await
        .unwrap();
    stalled
        .send(ClientFrame::Input(b"start\n".to_vec()))
        .await
        .unwrap();
    let sessions = eventually_sessions(&mut client, |s| s[0].exit_code == Some(0)).await;
    assert_eq!(sessions[0].exit_code, Some(0));
    drop(stalled);
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn input_backpressure_preserves_bytes_and_keeps_control_requests_responsive() {
    let (dir, daemon) = common::start_daemon().await;
    let mut client = Client::connect(dir.path()).await.unwrap();
    let out = dir.path().join("input");
    let start = dir.path().join("start");
    let id = create(&mut client,
        &["sh", "-c", "stty raw -echo; printf ready; while [ ! -e \"$START\" ]; do :; done; head -c 8388608 > \"$OUT\""],
        vec![("OUT".into(), out.to_str().unwrap().into()), ("START".into(), start.to_str().unwrap().into())]).await;
    let mut attached = Client::connect(dir.path())
        .await
        .unwrap()
        .attach(
            &id,
            AttachOptions::new(Size { cols: 40, rows: 5 }, AttachMode::Plain),
        )
        .await
        .unwrap();
    let mut emulator = Emulator::new(Size { cols: 40, rows: 5 });
    wait_text(&mut attached, &mut emulator, "ready").await;
    let sending = tokio::spawn(async move {
        attached
            .send(ClientFrame::Input(vec![0xab; 8 * 1024 * 1024]))
            .await
            .unwrap();
        attached
    });
    let sessions = tokio::time::timeout(Duration::from_secs(30), list(&mut client))
        .await
        .unwrap();
    assert_eq!(sessions[0].exit_code, None);
    std::fs::write(start, b"go").unwrap();
    let mut attached = tokio::time::timeout(Duration::from_secs(10), sending)
        .await
        .unwrap()
        .unwrap();
    loop {
        match next(&mut attached).await {
            ServerFrame::Exit(code) => {
                assert_eq!(code, 0);
                break;
            }
            ServerFrame::Data(_) => {}
            frame => panic!("{frame:?}"),
        }
    }
    let bytes = std::fs::read(out).unwrap();
    assert_eq!(bytes.len(), 8 * 1024 * 1024);
    assert!(bytes.iter().all(|byte| *byte == 0xab));
    daemon.shutdown().await.unwrap();
}
