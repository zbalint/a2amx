use super::*;

#[tokio::test]
async fn interactive_presence_accepts_human_send_with_warning_then_allows_grace() {
    let limits = Limits {
        away_secs: 3,
        ..Limits::default()
    };
    let Some(mut fx) = PresenceFixture::start(limits, "presence-send").await else {
        return;
    };
    let (sender_id, mut sender) = fx.sender("presence-sender", RemoteMode::Both).await;
    let mut gateway = fx.pair().await;

    let attachment = fx.attach(&sender_id, Size { cols: 80, rows: 24 }).await;
    assert_eq!(owner_state(&mut sender).await.as_deref(), Some("present"));
    let present_id = match send_to_owner(&mut sender, "while present", "accepted with warning")
        .await
    {
        Response::Accepted {
            id,
            owner_present: Some(warning),
            ..
        } => {
            assert_eq!(
                warning,
                "the owner is attached to this session in the terminal and may read this there; it was also queued for chat"
            );
            id
        }
        response => panic!("unexpected present send response: {response:?}"),
    };
    drop(attachment);
    tokio::time::sleep(Duration::from_millis(3_500)).await;
    assert_eq!(owner_state(&mut sender).await.as_deref(), Some("away"));
    let accepted_id = match send_to_owner(&mut sender, "while away", "accepted").await {
        Response::Accepted { id, .. } => id,
        response => panic!("unexpected away send response: {response:?}"),
    };
    let attachment = fx.attach(&sender_id, Size { cols: 80, rows: 24 }).await;
    let outbound = gateway.request(Request::HumanOutboundNext).await.unwrap();
    assert_eq!(
        outbound,
        Response::HumanOutbound {
            message: Some(a2amx::wire::HumanOutboundMessage {
                id: present_id.clone(),
                from: "presence-sender@host-a".into(),
                to: "human:owner".into(),
                subject: "while present".into(),
                body: "accepted with warning".into(),
                owner_away: false,
                sender_receives: true,
            }),
        }
    );
    assert_eq!(
        gateway
            .request(Request::HumanOutboundDone {
                id: present_id,
                sent: true,
            })
            .await
            .unwrap(),
        Response::Ok
    );
    let outbound = gateway.request(Request::HumanOutboundNext).await.unwrap();
    assert_eq!(
        outbound,
        Response::HumanOutbound {
            message: Some(a2amx::wire::HumanOutboundMessage {
                id: accepted_id.clone(),
                from: "presence-sender@host-a".into(),
                to: "human:owner".into(),
                subject: "while away".into(),
                body: "accepted".into(),
                owner_away: false,
                sender_receives: true,
            }),
        }
    );
    assert_eq!(
        gateway
            .request(Request::HumanOutboundDone {
                id: accepted_id,
                sent: true,
            })
            .await
            .unwrap(),
        Response::Ok
    );
    drop(attachment);
    fx.shutdown().await;
}
#[tokio::test]
async fn rate_limited_send_during_presence_is_failed_without_warning() {
    let limits = Limits {
        rate_per_minute: 1,
        ..Limits::default()
    };
    let Some(mut fx) = PresenceFixture::start(limits, "presence-rate-limit").await else {
        return;
    };
    let (session_id, mut sender) = fx.sender("presence-rate-limit", RemoteMode::Both).await;
    let _gateway = fx.pair().await;
    let attachment = fx.attach(&session_id, Size { cols: 80, rows: 24 }).await;
    assert_eq!(owner_state(&mut sender).await.as_deref(), Some("present"));
    assert!(matches!(
        send_to_owner(&mut sender, "first", "accepted").await,
        Response::Accepted {
            owner_present: Some(_),
            ..
        }
    ));
    assert!(matches!(
        send_to_owner(&mut sender, "second", "rate limited").await,
        Response::Failed {
            code,
            message: _,
        } if code == code::RATE_LIMITED
    ));
    drop(attachment);
    fx.shutdown().await;
}

#[tokio::test]
async fn attached_owner_presence_is_scoped_to_the_sending_session() {
    let Some(mut fx) = PresenceFixture::start(Limits::default(), "presence-sender-session").await
    else {
        return;
    };
    let (session_a, mut sender_a) = fx.sender("presence-session-a", RemoteMode::Both).await;
    let (_session_b, mut sender_b) = fx.sender("presence-session-b", RemoteMode::Both).await;
    let _gateway = fx.pair().await;
    let attachment = fx.attach(&session_a, Size { cols: 80, rows: 24 }).await;
    assert_eq!(owner_state(&mut sender_a).await.as_deref(), Some("present"));
    assert_eq!(owner_state(&mut sender_b).await.as_deref(), Some("away"));
    assert!(matches!(
        send_to_owner(&mut sender_b, "detached sender", "accepted").await,
        Response::Accepted {
            owner_present: None,
            ..
        }
    ));
    match send_to_owner(&mut sender_a, "attached sender", "accepted with warning").await {
        Response::Accepted {
            owner_present: Some(warning),
            ..
        } => assert_eq!(
            warning,
            "the owner is attached to this session in the terminal and may read this there; it was also queued for chat"
        ),
        response => panic!("unexpected attached send response: {response:?}"),
    }
    drop(attachment);
    fx.shutdown().await;
}

#[tokio::test]
async fn grace_presence_warning_uses_configured_away_window() {
    let limits = Limits {
        away_secs: 5,
        ..Limits::default()
    };
    let Some(mut fx) = PresenceFixture::start(limits, "presence-grace-window").await else {
        return;
    };
    let (session_id, mut sender) = fx.sender("presence-grace-window", RemoteMode::Both).await;
    let _gateway = fx.pair().await;
    let mut attachment = fx.attach(&session_id, Size { cols: 80, rows: 24 }).await;
    attachment
        .send(ClientFrame::Mode { viewer: true })
        .await
        .unwrap();
    attachment.send(ClientFrame::Redraw).await.unwrap();
    receive_data(&mut attachment).await;
    assert_eq!(owner_state(&mut sender).await.as_deref(), Some("present"));
    match send_to_owner(&mut sender, "grace window", "accepted").await {
        Response::Accepted {
            owner_present: Some(warning),
            ..
        } => assert_eq!(
            warning,
            "the owner left this session less than 5 seconds ago and may still be at the terminal; it was also queued for chat"
        ),
        response => panic!("unexpected grace-window response: {response:?}"),
    }
    drop(attachment);
    fx.shutdown().await;
}

#[tokio::test]
async fn grace_presence_is_scoped_and_reports_its_cause() {
    let limits = Limits {
        away_secs: 30,
        ..Limits::default()
    };
    let Some(mut fx) = PresenceFixture::start(limits, "presence-grace").await else {
        return;
    };
    let (session_a, mut sender_a) = fx.sender("presence-grace-a", RemoteMode::Both).await;
    let (_session_b, mut sender_b) = fx.sender("presence-grace-b", RemoteMode::Both).await;
    let _gateway = fx.pair().await;
    let mut attachment = fx.attach(&session_a, Size { cols: 80, rows: 24 }).await;
    attachment
        .send(ClientFrame::Mode { viewer: true })
        .await
        .unwrap();
    attachment.send(ClientFrame::Redraw).await.unwrap();
    receive_data(&mut attachment).await;
    assert_eq!(owner_state(&mut sender_a).await.as_deref(), Some("present"));
    assert_eq!(owner_state(&mut sender_b).await.as_deref(), Some("away"));
    match send_to_owner(&mut sender_a, "grace", "accepted with warning").await {
        Response::Accepted {
            owner_present: Some(warning),
            ..
        } => assert_eq!(
            warning,
            "the owner left this session less than 30 seconds ago and may still be at the terminal; it was also queued for chat"
        ),
        response => panic!("unexpected grace send response: {response:?}"),
    }
    assert!(matches!(
        send_to_owner(&mut sender_b, "grace other session", "accepted").await,
        Response::Accepted {
            owner_present: None,
            ..
        }
    ));
    drop(attachment);
    fx.shutdown().await;
}

#[tokio::test]
async fn viewer_only_remote_session_can_message_owner() {
    let Some(mut fx) = PresenceFixture::start(Limits::default(), "presence-viewer-only").await
    else {
        return;
    };
    let (session, mut sender) = fx.sender("presence-viewer-only", RemoteMode::Both).await;
    let _gateway = fx.pair().await;
    let attachment = Client::connect(fx.dir.path())
        .await
        .unwrap()
        .attach(
            &session,
            false,
            Size { cols: 80, rows: 24 },
            AttachMode::Viewer { top_rows: 0 },
        )
        .await
        .unwrap();
    assert!(matches!(
        send_to_owner(&mut sender, "viewer", "accepted").await,
        Response::Accepted {
            owner_present: None,
            ..
        }
    ));
    drop(attachment);
    fx.shutdown().await;
}

#[tokio::test]
async fn force_takeover_replaces_presence_without_double_counting() {
    let limits = Limits {
        away_secs: 3,
        ..Limits::default()
    };
    let Some(mut fx) = PresenceFixture::start(limits, "presence-force").await else {
        return;
    };
    let (sender_id, mut sender) = fx.sender("force-sender", RemoteMode::Both).await;
    let _gateway = fx.pair().await;
    let first = fx.attach(&sender_id, Size { cols: 40, rows: 10 }).await;
    let second = Client::connect(fx.dir.path())
        .await
        .unwrap()
        .attach(
            &sender_id,
            true,
            Size { cols: 40, rows: 10 },
            AttachMode::Plain,
        )
        .await
        .unwrap();
    assert_eq!(owner_state(&mut sender).await.as_deref(), Some("present"));
    drop(second);
    tokio::time::sleep(Duration::from_millis(3_500)).await;
    assert_eq!(owner_state(&mut sender).await.as_deref(), Some("away"));
    drop(first);
    fx.shutdown().await;
}

#[tokio::test]
async fn exited_session_attach_does_not_make_owner_present() {
    let limits = Limits {
        away_secs: 3,
        ..Limits::default()
    };
    let Some(mut fx) = PresenceFixture::start(limits, "exited-attach").await else {
        return;
    };
    let (_sender_id, mut sender) = fx.sender("exited-attach-owner", RemoteMode::Both).await;
    let _gateway = fx.pair().await;
    assert_eq!(owner_state(&mut sender).await.as_deref(), Some("away"));
    let id = fx.exited_session().await;
    let mut attachment = fx.attach(&id, Size { cols: 40, rows: 10 }).await;
    assert_eq!(owner_state(&mut sender).await.as_deref(), Some("away"));
    recv_exit(&mut attachment).await;
    assert_eq!(owner_state(&mut sender).await.as_deref(), Some("away"));
    tokio::time::sleep(Duration::from_millis(3_500)).await;
    assert_eq!(owner_state(&mut sender).await.as_deref(), Some("away"));
    fx.shutdown().await;
}

#[tokio::test]
async fn exited_attach_does_not_drop_another_interactive_count() {
    let limits = Limits {
        away_secs: 3,
        ..Limits::default()
    };
    let Some(mut fx) = PresenceFixture::start(limits, "count-survivor").await else {
        return;
    };
    let (sender_id, mut sender) = fx.sender("count-survivor", RemoteMode::Both).await;
    let _gateway = fx.pair().await;
    let survivor = fx.attach(&sender_id, Size { cols: 40, rows: 10 }).await;
    assert_eq!(owner_state(&mut sender).await.as_deref(), Some("present"));
    let exited_id = fx.exited_session().await;
    let mut exited = fx.attach(&exited_id, Size { cols: 40, rows: 10 }).await;
    recv_exit(&mut exited).await;
    drop(exited);
    tokio::time::sleep(Duration::from_millis(3_500)).await;
    assert_eq!(owner_state(&mut sender).await.as_deref(), Some("present"));
    drop(survivor);
    tokio::time::sleep(Duration::from_millis(3_500)).await;
    assert_eq!(owner_state(&mut sender).await.as_deref(), Some("away"));
    fx.shutdown().await;
}

#[tokio::test]
async fn human_outbound_next_sets_owner_away_and_sender_receives_and_skips_ineligible() {
    let limits = Limits {
        away_secs: 1,
        ..Limits::default()
    };
    let Some(mut fx) = PresenceFixture::start(limits, "presence-flags").await else {
        return;
    };
    let (both_id, mut both_sender) = fx.sender("both-sender", RemoteMode::Both).await;
    let (_send_only_id, mut send_only_sender) =
        fx.sender("send-only-sender", RemoteMode::Send).await;
    let mut gateway = fx.pair().await;

    // Attached to both_sender -> owner_away is false, sender_receives is true.
    let attachment = fx.attach(&both_id, Size { cols: 80, rows: 24 }).await;
    let Response::Accepted {
        id: attached_msg, ..
    } = send_to_owner(&mut both_sender, "attached", "while attached").await
    else {
        panic!("expected Accepted");
    };
    assert_eq!(
        gateway.request(Request::HumanOutboundNext).await.unwrap(),
        Response::HumanOutbound {
            message: Some(a2amx::wire::HumanOutboundMessage {
                id: attached_msg.clone(),
                from: "both-sender@host-a".into(),
                to: "human:owner".into(),
                subject: "attached".into(),
                body: "while attached".into(),
                owner_away: false,
                sender_receives: true,
            }),
        }
    );
    gateway
        .request(Request::HumanOutboundDone {
            id: attached_msg,
            sent: true,
        })
        .await
        .unwrap();

    // Detach and wait past the 1s away_secs grace -> owner_away becomes true.
    drop(attachment);
    tokio::time::sleep(Duration::from_millis(1_300)).await;
    let Response::Accepted {
        id: detached_msg, ..
    } = send_to_owner(&mut both_sender, "detached", "after detach").await
    else {
        panic!("expected Accepted");
    };
    assert_eq!(
        gateway.request(Request::HumanOutboundNext).await.unwrap(),
        Response::HumanOutbound {
            message: Some(a2amx::wire::HumanOutboundMessage {
                id: detached_msg.clone(),
                from: "both-sender@host-a".into(),
                to: "human:owner".into(),
                subject: "detached".into(),
                body: "after detach".into(),
                owner_away: true,
                sender_receives: true,
            }),
        }
    );
    gateway
        .request(Request::HumanOutboundDone {
            id: detached_msg,
            sent: true,
        })
        .await
        .unwrap();

    // SendOnly sender (never attached) -> owner_away is true, sender_receives is false.
    let Response::Accepted {
        id: send_only_msg, ..
    } = send_to_owner(&mut send_only_sender, "send-only", "from send-only").await
    else {
        panic!("expected Accepted");
    };
    assert_eq!(
        gateway.request(Request::HumanOutboundNext).await.unwrap(),
        Response::HumanOutbound {
            message: Some(a2amx::wire::HumanOutboundMessage {
                id: send_only_msg.clone(),
                from: "send-only-sender@host-a".into(),
                to: "human:owner".into(),
                subject: "send-only".into(),
                body: "from send-only".into(),
                owner_away: true,
                sender_receives: false,
            }),
        }
    );
    gateway
        .request(Request::HumanOutboundDone {
            id: send_only_msg,
            sent: true,
        })
        .await
        .unwrap();

    // Ineligible sender (killed after sending) still gets nothing.
    let Response::Accepted { id: killed_msg, .. } =
        send_to_owner(&mut both_sender, "killed", "should be skipped").await
    else {
        panic!("expected Accepted");
    };
    assert_eq!(
        fx.admin
            .request(Request::Kill {
                session: both_id.clone(),
                now: true,
            })
            .await
            .unwrap(),
        Response::Ok
    );
    assert_eq!(
        gateway.request(Request::HumanOutboundNext).await.unwrap(),
        Response::HumanOutbound { message: None }
    );
    assert!(matches!(
        fx.admin
            .request(Request::MessageStatus { id: killed_msg })
            .await
            .unwrap(),
        Response::Status { message } if message.state == "undeliverable"
    ));

    fx.shutdown().await;
}

#[tokio::test]
async fn human_outbound_next_reads_owner_away_at_fetch_time_after_detach() {
    let limits = Limits {
        away_secs: 1,
        ..Limits::default()
    };
    let Some(mut fx) = PresenceFixture::start(limits, "fetch-presence-team").await else {
        return;
    };
    let (sender_id, mut sender) = fx.sender("fetch-presence-sender", RemoteMode::Both).await;
    let mut gateway = fx.pair().await;

    // Queue while attached (present at accept time).
    let attachment = fx.attach(&sender_id, Size { cols: 80, rows: 24 }).await;
    let Response::Accepted { id, .. } =
        send_to_owner(&mut sender, "queued while present", "fetched after detach").await
    else {
        panic!("expected Accepted");
    };

    // Detach and wait past the 1s away_secs grace before fetching.
    drop(attachment);
    tokio::time::sleep(Duration::from_millis(1_300)).await;
    assert_eq!(
        gateway.request(Request::HumanOutboundNext).await.unwrap(),
        Response::HumanOutbound {
            message: Some(a2amx::wire::HumanOutboundMessage {
                id: id.clone(),
                from: "fetch-presence-sender@host-a".into(),
                to: "human:owner".into(),
                subject: "queued while present".into(),
                body: "fetched after detach".into(),
                owner_away: true,
                sender_receives: true,
            }),
        }
    );
    gateway
        .request(Request::HumanOutboundDone { id, sent: true })
        .await
        .unwrap();

    fx.shutdown().await;
}
