use super::*;

#[tokio::test]
async fn bot_inbound_rejects_invalid_bot_name_before_other_work() {
    let Some((dir, daemon)) = start_confined_daemon().await else {
        return;
    };
    let mut gateway = common::gateway(dir.path(), daemon.addrs()[0]).await;
    for bad in ["", "-a", "Bot:1", "bot:a", "a b", "a_b", &"a".repeat(33)] {
        let response = gateway
            .request(Request::BotInbound {
                to: "unknown@host-a".into(),
                bot: bad.into(),
                body: "hello".into(),
            })
            .await
            .unwrap();
        assert_eq!(failed_code(response), code::INVALID_CONTENT, "bot={bad:?}");
    }
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn bot_inbound_requires_active_lease() {
    let Some((dir, daemon)) = start_confined_daemon().await else {
        return;
    };
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let fixture = tempfile::tempdir().unwrap();
    create_confined_with_team(
        &mut admin,
        fixture.path(),
        "no-lease-bot-target",
        Some(RemoteMode::Both),
        Some(team_scope("no-lease-bot-team")),
    )
    .await;
    let mut gateway = common::gateway(dir.path(), daemon.addrs()[0]).await;
    let response = gateway
        .request(Request::BotInbound {
            to: "no-lease-bot-target@host-a".into(),
            bot: "assistant".into(),
            body: "hello".into(),
        })
        .await
        .unwrap();
    assert_eq!(failed_code(response), code::NOT_PERMITTED);
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn queued_bot_message_rechecks_recipient_eligibility_before_delivery() {
    let Some((dir, daemon)) = start_confined_daemon_with_limits(limits_with(1, 10)).await else {
        return;
    };
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let fixture = tempfile::tempdir().unwrap();
    let (_session, _token) = create_confined_with_token(
        &mut admin,
        fixture.path(),
        "expiring-bot-inbound",
        Some(RemoteMode::Both),
        Some(team_scope("expiring-bot-team")),
        Harness::Generic,
        Some(Deliver::Auto),
    )
    .await;
    let mut gateway = common::gateway(dir.path(), daemon.addrs()[0]).await;
    issue_and_redeem(&mut admin, &mut gateway, "expiring-bot-team").await;
    let id = match gateway
        .request(Request::BotInbound {
            to: "expiring-bot-inbound@host-a".into(),
            bot: "assistant".into(),
            body: "Wait for the lease.".into(),
        })
        .await
        .unwrap()
    {
        Response::Accepted { id, .. } => id,
        response => panic!("unexpected inbound response: {response:?}"),
    };
    tokio::time::sleep(Duration::from_millis(1100)).await;
    let deadline = Instant::now() + Duration::from_secs(10);
    let message = loop {
        let Response::Messages { messages } = admin
            .request(Request::ListMessages {
                session: None,
                state: None,
            })
            .await
            .unwrap()
        else {
            panic!("expected message listing");
        };
        if let Some(message) = messages
            .into_iter()
            .find(|message| message.id == id && message.state == "undeliverable")
        {
            break message;
        }
        assert!(
            Instant::now() < deadline,
            "message did not fail after lease expiry"
        );
        tokio::time::sleep(Duration::from_millis(20)).await;
    };
    assert_eq!(
        message.detail.as_deref(),
        Some("remote messaging is not active for this team; start it at the computer")
    );
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn bot_inbound_minute_and_hour_windows_refuse_independently_and_isolate_bots() {
    let limits = Limits {
        bot_inbound_per_minute: 2,
        bot_inbound_per_hour: 10,
        ..Limits::default()
    };
    let Some((dir, daemon)) = start_confined_daemon_with_limits(limits).await else {
        return;
    };
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let fixture = tempfile::tempdir().unwrap();
    create_confined_with_team(
        &mut admin,
        fixture.path(),
        "bot-minute-target",
        Some(RemoteMode::Both),
        Some(team_scope("bot-minute-team")),
    )
    .await;
    let mut gateway = common::gateway(dir.path(), daemon.addrs()[0]).await;
    issue_and_redeem(&mut admin, &mut gateway, "bot-minute-team").await;

    for i in 1..=2 {
        assert!(matches!(
            gateway
                .request(Request::BotInbound {
                    to: "bot-minute-target@host-a".into(),
                    bot: "assistant".into(),
                    body: format!("msg {i}"),
                })
                .await
                .unwrap(),
            Response::Accepted { .. }
        ));
    }
    let refused = gateway
        .request(Request::BotInbound {
            to: "bot-minute-target@host-a".into(),
            bot: "assistant".into(),
            body: "msg 3".into(),
        })
        .await
        .unwrap();
    assert_eq!(failed_code(refused), code::RATE_LIMITED);

    // Second bot has its own windows.
    assert!(matches!(
        gateway
            .request(Request::BotInbound {
                to: "bot-minute-target@host-a".into(),
                bot: "helper".into(),
                body: "helper msg".into(),
            })
            .await
            .unwrap(),
        Response::Accepted { .. }
    ));

    let Response::Messages { messages } = admin
        .request(Request::ListMessages {
            session: None,
            state: None,
        })
        .await
        .unwrap()
    else {
        panic!("expected messages");
    };
    assert_eq!(messages.len(), 3);
    daemon.shutdown().await.unwrap();

    // Hour window refuses on its own even when minute limit is higher.
    let hour_limits = Limits {
        bot_inbound_per_minute: 10,
        bot_inbound_per_hour: 2,
        ..Limits::default()
    };
    let Some((dir, daemon)) = start_confined_daemon_with_limits(hour_limits).await else {
        return;
    };
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let fixture = tempfile::tempdir().unwrap();
    create_confined_with_team(
        &mut admin,
        fixture.path(),
        "bot-hour-target",
        Some(RemoteMode::Both),
        Some(team_scope("bot-hour-team")),
    )
    .await;
    let mut gateway = common::gateway(dir.path(), daemon.addrs()[0]).await;
    issue_and_redeem(&mut admin, &mut gateway, "bot-hour-team").await;

    for i in 1..=2 {
        assert!(matches!(
            gateway
                .request(Request::BotInbound {
                    to: "bot-hour-target@host-a".into(),
                    bot: "assistant".into(),
                    body: format!("hour {i}"),
                })
                .await
                .unwrap(),
            Response::Accepted { .. }
        ));
    }
    let refused = gateway
        .request(Request::BotInbound {
            to: "bot-hour-target@host-a".into(),
            bot: "assistant".into(),
            body: "hour 3".into(),
        })
        .await
        .unwrap();
    assert_eq!(failed_code(refused), code::RATE_LIMITED);

    let Response::Messages { messages } = admin
        .request(Request::ListMessages {
            session: None,
            state: None,
        })
        .await
        .unwrap()
    else {
        panic!("expected messages");
    };
    assert_eq!(messages.len(), 2);
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn bot_hour_window_isolates_bots() {
    let limits = Limits {
        bot_inbound_per_minute: 10,
        bot_inbound_per_hour: 2,
        ..Limits::default()
    };
    let Some((dir, daemon)) = start_confined_daemon_with_limits(limits).await else {
        return;
    };
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let fixture = tempfile::tempdir().unwrap();
    create_confined_with_team(
        &mut admin,
        fixture.path(),
        "hour-iso-target",
        Some(RemoteMode::Both),
        Some(team_scope("hour-iso-team")),
    )
    .await;
    let mut gateway = common::gateway(dir.path(), daemon.addrs()[0]).await;
    issue_and_redeem(&mut admin, &mut gateway, "hour-iso-team").await;

    for i in 1..=2 {
        assert!(matches!(
            gateway
                .request(Request::BotInbound {
                    to: "hour-iso-target@host-a".into(),
                    bot: "assistant".into(),
                    body: format!("a {i}"),
                })
                .await
                .unwrap(),
            Response::Accepted { .. }
        ));
    }
    let refused = gateway
        .request(Request::BotInbound {
            to: "hour-iso-target@host-a".into(),
            bot: "assistant".into(),
            body: "a 3".into(),
        })
        .await
        .unwrap();
    assert_eq!(failed_code(refused), code::RATE_LIMITED);

    // Bot B with the same hour limit is still accepted.
    assert!(matches!(
        gateway
            .request(Request::BotInbound {
                to: "hour-iso-target@host-a".into(),
                bot: "helper".into(),
                body: "b 1".into(),
            })
            .await
            .unwrap(),
        Response::Accepted { .. }
    ));
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn bot_budget_is_shared_across_sessions() {
    let limits = Limits {
        bot_inbound_per_minute: 1,
        ..Limits::default()
    };
    let Some((dir, daemon)) = start_confined_daemon_with_limits(limits).await else {
        return;
    };
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let fixture = tempfile::tempdir().unwrap();
    create_confined_with_team(
        &mut admin,
        fixture.path(),
        "shared-one",
        Some(RemoteMode::Both),
        Some(team_scope("shared-bot-team")),
    )
    .await;
    create_confined_with_team(
        &mut admin,
        fixture.path(),
        "shared-two",
        Some(RemoteMode::Both),
        Some(team_scope("shared-bot-team")),
    )
    .await;
    let mut gateway = common::gateway(dir.path(), daemon.addrs()[0]).await;
    issue_and_redeem(&mut admin, &mut gateway, "shared-bot-team").await;

    assert!(matches!(
        gateway
            .request(Request::BotInbound {
                to: "shared-one@host-a".into(),
                bot: "assistant".into(),
                body: "to one".into(),
            })
            .await
            .unwrap(),
        Response::Accepted { .. }
    ));
    let refused = gateway
        .request(Request::BotInbound {
            to: "shared-two@host-a".into(),
            bot: "assistant".into(),
            body: "to two".into(),
        })
        .await
        .unwrap();
    assert_eq!(failed_code(refused), code::RATE_LIMITED);
    daemon.shutdown().await.unwrap();
}
