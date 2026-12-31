use super::*;

#[tokio::test]
async fn resize_detach_and_disconnect_keep_the_session_running() {
    let (dir, daemon) = common::start_daemon().await;
    let mut client = Client::connect(dir.path()).await.unwrap();
    let id = create(&mut client, &["cat"], vec![]).await;
    let mut attached = Client::connect(dir.path())
        .await
        .unwrap()
        .attach(
            &id,
            AttachOptions::new(Size { cols: 40, rows: 5 }, AttachMode::Plain),
        )
        .await
        .unwrap();
    assert!(matches!(next(&mut attached).await, ServerFrame::Data(_)));
    let mut emu = Emulator::new(Size { cols: 40, rows: 5 });
    attached
        .send(ClientFrame::Input(b"consumer-input\n".to_vec()))
        .await
        .unwrap();
    tokio::time::timeout(Duration::from_secs(10), async {
        while text(&emu).matches("consumer-input").count() < 2 {
            match attached.recv().await.unwrap().expect("data before close") {
                ServerFrame::Data(bytes) => {
                    emu.feed(&bytes);
                }
                frame => panic!("expected text before {frame:?}"),
            }
        }
    })
    .await
    .expect("screen text within deadline");
    attached
        .send(ClientFrame::Resize { cols: 30, rows: 6 })
        .await
        .unwrap();
    let mut resized = Emulator::new(Size { cols: 30, rows: 6 });
    match next(&mut attached).await {
        ServerFrame::Data(bytes) => {
            resized.feed(&bytes);
        }
        f => panic!("{f:?}"),
    }
    assert!(text(&resized).contains("consumer-input"));
    eventually_sessions(&mut client, |s| {
        s[0].cols == 30 && s[0].rows == 6 && s[0].attached
    })
    .await;
    attached.send(ClientFrame::Detach).await.unwrap();
    eventually_sessions(&mut client, |s| !s[0].attached).await;
    let reattached = Client::connect(dir.path())
        .await
        .unwrap()
        .attach(
            &id,
            AttachOptions::new(Size { cols: 40, rows: 5 }, AttachMode::Plain),
        )
        .await
        .unwrap();
    drop(reattached);
    eventually_sessions(&mut client, |s| !s[0].attached && s[0].exit_code.is_none()).await;
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn detached_queries_environment_and_final_output_are_preserved() {
    let (dir, daemon) = common::start_daemon().await;
    let mut client = Client::connect(dir.path()).await.unwrap();
    let out = dir.path().join("reply");
    let id = create(&mut client, &["sh", "-c", "stty raw -echo; printf '\\033[c'; head -c 5 > \"$OUT\"; printf '%s:%s:final' \"$TERM\" \"$COLORTERM\"; exit 7"],
        vec![("OUT".into(), out.to_str().unwrap().into()), ("TERM".into(), "wrong".into()), ("COLORTERM".into(), "wrong".into())]).await;
    let exited = eventually_sessions(&mut client, |s| s[0].exit_code == Some(7)).await;
    assert_eq!(exited[0].id, id);
    assert_eq!(std::fs::read(out).unwrap(), b"\x1b[?6c");
    let mut attachment = Client::connect(dir.path())
        .await
        .unwrap()
        .attach(
            &id,
            AttachOptions::new(Size { cols: 40, rows: 5 }, AttachMode::Plain),
        )
        .await
        .unwrap();
    let mut emu = Emulator::new(Size { cols: 40, rows: 5 });
    match next(&mut attachment).await {
        ServerFrame::Data(bytes) => {
            emu.feed(&bytes);
        }
        frame => panic!("snapshot first, not {frame:?}"),
    }
    assert!(text(&emu).contains("xterm-256color:truecolor:final"));
    assert_eq!(next(&mut attachment).await, ServerFrame::Exit(7));
    assert!(attachment.recv().await.unwrap().is_none());
    assert_eq!(
        client
            .request(Request::Kill {
                session: id,
                now: true,
            })
            .await
            .unwrap(),
        Response::Ok
    );
    assert_eq!(list(&mut client).await, vec![]);
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn live_exit_sends_last_screen_before_status_and_retains_it() {
    let (dir, daemon) = common::start_daemon().await;
    let mut client = Client::connect(dir.path()).await.unwrap();
    let id = create(
        &mut client,
        &["sh", "-c", "read line; printf 'last-screen'; exit 23"],
        vec![],
    )
    .await;
    let mut attachment = Client::connect(dir.path())
        .await
        .unwrap()
        .attach(
            &id,
            AttachOptions::new(Size { cols: 40, rows: 5 }, AttachMode::Plain),
        )
        .await
        .unwrap();
    let mut emu = Emulator::new(Size { cols: 40, rows: 5 });
    assert!(matches!(next(&mut attachment).await, ServerFrame::Data(_)));
    attachment
        .send(ClientFrame::Input(b"go\n".to_vec()))
        .await
        .unwrap();
    loop {
        match next(&mut attachment).await {
            ServerFrame::Data(bytes) => {
                emu.feed(&bytes);
            }
            ServerFrame::Exit(code) => {
                assert_eq!(code, 23);
                assert!(text(&emu).contains("last-screen"));
                break;
            }
            frame => panic!("{frame:?}"),
        }
    }
    assert_eq!(list(&mut client).await[0].exit_code, Some(23));
    let mut late = Client::connect(dir.path())
        .await
        .unwrap()
        .attach(
            &id,
            AttachOptions::new(Size { cols: 40, rows: 5 }, AttachMode::Plain),
        )
        .await
        .unwrap();
    match next(&mut late).await {
        ServerFrame::Data(bytes) => {
            emu.feed(&bytes);
        }
        f => panic!("{f:?}"),
    }
    assert!(text(&emu).contains("last-screen"));
    assert_eq!(next(&mut late).await, ServerFrame::Exit(23));
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn detached_output_snapshot_and_scroll_history_are_model_renders() {
    let (dir, daemon) = common::start_daemon().await;
    let mut client = Client::connect(dir.path()).await.unwrap();
    let id = create(&mut client, &["sh", "-c", "printf hi; read line; i=1; while [ \"$i\" -le 30 ]; do printf '\\r\\nline%02d' \"$i\"; i=$((i + 1)); done; read line"], vec![]).await;
    let mut first = Client::connect(dir.path())
        .await
        .unwrap()
        .attach(
            &id,
            AttachOptions::new(Size { cols: 40, rows: 5 }, AttachMode::Plain),
        )
        .await
        .unwrap();
    let mut emu = Emulator::new(Size { cols: 40, rows: 5 });
    wait_text(&mut first, &mut emu, "hi").await;
    first.send(ClientFrame::Detach).await.unwrap();
    eventually_sessions(&mut client, |s| !s[0].attached).await;
    let mut attached = Client::connect(dir.path())
        .await
        .unwrap()
        .attach(
            &id,
            AttachOptions::new(Size { cols: 40, rows: 5 }, AttachMode::Plain),
        )
        .await
        .unwrap();
    match next(&mut attached).await {
        ServerFrame::Data(bytes) => {
            emu.feed(&bytes);
        }
        f => panic!("{f:?}"),
    }
    assert!(text(&emu).contains("hi"));
    attached
        .send(ClientFrame::Input(b"go\n".to_vec()))
        .await
        .unwrap();
    wait_text(&mut attached, &mut emu, "line30").await;
    attached
        .send(ClientFrame::Scroll(Scroll::Top))
        .await
        .unwrap();
    loop {
        match next(&mut attached).await {
            ServerFrame::Data(bytes) => {
                emu.feed(&bytes);
                if text(&emu).contains("line01") {
                    break;
                }
            }
            f => panic!("{f:?}"),
        }
    }
    assert!(!emu.screen().cursor.visible);
    attached
        .send(ClientFrame::Scroll(Scroll::Bottom))
        .await
        .unwrap();
    wait_text(&mut attached, &mut emu, "line30").await;
    attached.send(ClientFrame::Redraw).await.unwrap();
    assert!(matches!(next(&mut attached).await, ServerFrame::Data(_)));
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn large_final_snapshot_is_split_at_the_data_limit_and_precedes_exit() {
    let (dir, daemon) = common::start_daemon().await;
    let mut client = Client::connect(dir.path()).await.unwrap();
    let Response::Created { session: id } = client
        .request(Request::NewSession(NewSession {
            argv: vec![
                "sh".into(),
                "-c".into(),
                "head -c 131072 /dev/zero | tr '\\0' x".into(),
            ],
            cols: 512,
            rows: 256,
            cwd: None,
            env: vec![],
            reset: vec![],
            control_from: vec![],
            watch: vec![],
            name: None,
            harness: a2amx::harness::Harness::Generic,
            deliver: None,
            heartbeat: None,
            activity: None,
            team: None,
            role: None,
            remote: None,
        }))
        .await
        .unwrap()
    else {
        panic!("created session");
    };
    eventually_sessions(&mut client, |sessions| sessions[0].exit_code == Some(0)).await;
    let size = Size {
        cols: 512,
        rows: 256,
    };
    let mut attached = Client::connect(dir.path())
        .await
        .unwrap()
        .attach(&id, AttachOptions::new(size, AttachMode::Plain))
        .await
        .unwrap();
    let mut emulator = Emulator::new(size);
    let mut total = 0;
    loop {
        match next(&mut attached).await {
            ServerFrame::Data(bytes) => {
                assert!(bytes.len() <= 65536);
                total += bytes.len();
                emulator.feed(&bytes);
            }
            ServerFrame::Exit(code) => {
                assert_eq!(code, 0);
                break;
            }
            frame => panic!("{frame:?}"),
        }
    }
    assert!(total > 65536);
    assert!(emulator.screen().cells.iter().all(|cell| cell.ch == 'x'));
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn scrolled_exited_session_withholds_exit_until_client_frame_and_ignores_resize() {
    let (dir, daemon) = common::start_daemon().await;
    let mut client = Client::connect(dir.path()).await.unwrap();
    let id = create(
        &mut client,
        &[
            "sh",
            "-c",
            "i=1; while [ \"$i\" -le 30 ]; do printf '\\r\\nline%02d' \"$i\"; i=$((i + 1)); done; read l; printf bye; exit 5",
        ],
        vec![],
    )
    .await;
    let mut attached = Client::connect(dir.path())
        .await
        .unwrap()
        .attach(
            &id,
            AttachOptions::new(Size { cols: 40, rows: 5 }, AttachMode::Plain),
        )
        .await
        .unwrap();
    let mut emu = Emulator::new(Size { cols: 40, rows: 5 });
    wait_text(&mut attached, &mut emu, "line30").await;
    attached
        .send(ClientFrame::Scroll(Scroll::Top))
        .await
        .unwrap();
    wait_text(&mut attached, &mut emu, "line01").await;
    attached
        .send(ClientFrame::Input(b"go\n".to_vec()))
        .await
        .unwrap();
    eventually_sessions(&mut client, |sessions| sessions[0].exit_code == Some(5)).await;
    let deadline = tokio::time::Instant::now() + Duration::from_millis(300);
    while let Ok(frame) = tokio::time::timeout_at(deadline, attached.recv()).await {
        match frame.unwrap() {
            Some(ServerFrame::Data(_)) => {}
            other => panic!("unexpected frame while scrolled back: {other:?}"),
        }
    }
    attached
        .send(ClientFrame::Resize { cols: 50, rows: 7 })
        .await
        .unwrap();
    assert!(matches!(next(&mut attached).await, ServerFrame::Data(_)));
    assert_eq!(next(&mut attached).await, ServerFrame::Exit(5));
    let session = &list(&mut client).await[0];
    assert_eq!((session.cols, session.rows), (40, 5));
    daemon.shutdown().await.unwrap();
}
