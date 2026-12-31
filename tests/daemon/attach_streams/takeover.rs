use super::*;

#[tokio::test]
async fn a_second_attach_is_refused_and_a_forced_attach_takes_over_the_first() {
    let (dir, daemon) = common::start_daemon().await;
    let mut client = Client::connect(dir.path()).await.unwrap();
    let id = create(&mut client, &["cat"], vec![]).await;
    let mut first = Client::connect(dir.path())
        .await
        .unwrap()
        .attach(
            &id,
            AttachOptions::new(Size { cols: 40, rows: 5 }, AttachMode::Plain),
        )
        .await
        .unwrap();
    assert!(matches!(next(&mut first).await, ServerFrame::Data(_)));
    let error = Client::connect(dir.path())
        .await
        .unwrap()
        .attach(
            &id,
            AttachOptions::new(Size { cols: 40, rows: 5 }, AttachMode::Plain),
        )
        .await
        .err()
        .unwrap()
        .to_string();
    assert_eq!(
        error,
        format!("session {id} is attached elsewhere (use --force to take over)")
    );
    let mut second = Client::connect(dir.path())
        .await
        .unwrap()
        .attach(
            &id,
            AttachOptions {
                force: true,
                ..AttachOptions::new(Size { cols: 60, rows: 8 }, AttachMode::Plain)
            },
        )
        .await
        .unwrap();
    let reason = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            match first.recv().await.unwrap() {
                Some(ServerFrame::Data(_)) => continue,
                Some(ServerFrame::Detached(reason)) => break reason,
                frame => panic!("expected take-over notice, got {frame:?}"),
            }
        }
    })
    .await
    .expect("take-over notice within deadline");
    assert_eq!(reason, "taken over by another attachment");
    assert!(first.recv().await.unwrap().is_none());
    assert!(matches!(next(&mut second).await, ServerFrame::Data(_)));
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn repeated_force_takeovers_close_each_previous_controller_before_registration() {
    let (dir, daemon) = common::start_daemon().await;
    let mut client = Client::connect(dir.path()).await.unwrap();
    let id = create(&mut client, &["cat"], vec![]).await;
    let takeover = |cols, rows| AttachOptions {
        force: true,
        ..AttachOptions::new(Size { cols, rows }, AttachMode::Plain)
    };
    let mut first = Client::connect(dir.path())
        .await
        .unwrap()
        .attach(
            &id,
            AttachOptions::new(Size { cols: 40, rows: 5 }, AttachMode::Plain),
        )
        .await
        .unwrap();
    next(&mut first).await;
    let mut second = Client::connect(dir.path())
        .await
        .unwrap()
        .attach(&id, takeover(60, 8))
        .await
        .unwrap();
    assert_eq!(
        next(&mut first).await,
        ServerFrame::Detached("taken over by another attachment".into())
    );
    assert!(
        tokio::time::timeout(Duration::from_secs(10), first.recv())
            .await
            .unwrap()
            .unwrap()
            .is_none()
    );
    next(&mut second).await;
    let mut third = Client::connect(dir.path())
        .await
        .unwrap()
        .attach(&id, takeover(30, 6))
        .await
        .unwrap();
    assert_eq!(
        next(&mut second).await,
        ServerFrame::Detached("taken over by another attachment".into())
    );
    assert!(
        tokio::time::timeout(Duration::from_secs(10), second.recv())
            .await
            .unwrap()
            .unwrap()
            .is_none()
    );
    next(&mut third).await;
    third
        .send(ClientFrame::Input(b"last-controller\n".to_vec()))
        .await
        .unwrap();
    let mut emulator = Emulator::new(Size { cols: 30, rows: 6 });
    wait_text(&mut third, &mut emulator, "last-controller").await;
    let sessions = list(&mut client).await;
    assert!(sessions[0].attached);
    assert_eq!((sessions[0].cols, sessions[0].rows), (30, 6));
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn takeover_waits_for_received_input_to_enqueue_under_backpressure() {
    let (dir, daemon) = common::start_daemon().await;
    let release = dir.path().join("release-input");
    let mut control = Client::connect(dir.path()).await.unwrap();
    let id = create(
        &mut control,
        &[
            "sh",
            "-c",
            "stty raw -echo; printf ready; while [ ! -f \"$RELEASE\" ]; do :; done; cat >/dev/null",
        ],
        vec![("RELEASE".into(), release.to_str().unwrap().into())],
    )
    .await;
    let mut first = Client::connect(dir.path())
        .await
        .unwrap()
        .attach(
            &id,
            AttachOptions::new(Size { cols: 40, rows: 5 }, AttachMode::Plain),
        )
        .await
        .unwrap();
    let mut screen = Emulator::new(Size { cols: 40, rows: 5 });
    wait_text(&mut first, &mut screen, "ready").await;
    let mut input = Box::pin(first.send(ClientFrame::Input(vec![b'x'; 20_000_000])));
    assert!(
        tokio::time::timeout(Duration::from_millis(200), input.as_mut())
            .await
            .is_err(),
        "input should be backpressured while the child does not read"
    );
    let force_client = Client::connect(dir.path()).await.unwrap();
    let mut forced = Box::pin(force_client.attach(
        &id,
        AttachOptions {
            force: true,
            ..AttachOptions::new(Size { cols: 60, rows: 8 }, AttachMode::Plain)
        },
    ));
    assert!(
        tokio::time::timeout(Duration::from_millis(200), forced.as_mut())
            .await
            .is_err(),
        "takeover must not discard a received input frame waiting for queue space"
    );
    tokio::task::spawn_blocking(move || std::fs::write(release, b"resume"))
        .await
        .unwrap()
        .unwrap();
    let mut second = tokio::time::timeout(Duration::from_secs(10), forced.as_mut())
        .await
        .expect("takeover completes once the child drains input")
        .unwrap();
    drop(input);
    assert!(matches!(next(&mut second).await, ServerFrame::Data(_)));
    assert!(list(&mut control).await[0].attached);
    daemon.shutdown().await.unwrap();
}
