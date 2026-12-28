use super::*;

#[tokio::test]
async fn bot_inbound_rejects_invalid_bot_name_before_other_work() {
    let Some((dir, daemon)) = start_confined_daemon().await else {
        return;
    };
    let mut gateway = common::gateway(dir.path(), daemon.addrs()[0]).await;
    for bad in ["", "-a", "Bot:1", "bot:a", "a b", "a_b", &"a".repeat(33)] {
        let response = bot_inbound(&mut gateway, "unknown@host-a", bad, "hello").await;
        assert_eq!(failed_code(response), code::INVALID_CONTENT, "bot={bad:?}");
    }
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn bot_inbound_requires_active_lease() {
    let Some(mut fx) = RemoteFixture::start(Limits::default(), "no-lease-bot-team").await else {
        return;
    };
    fx.target("no-lease-bot-target", RemoteMode::Both).await;
    let mut gateway = gateway(fx.dir.path(), fx.daemon.addrs()[0]).await;
    let response = bot_inbound(
        &mut gateway,
        "no-lease-bot-target@host-a",
        "assistant",
        "hello",
    )
    .await;
    assert_eq!(failed_code(response), code::NOT_PERMITTED);
    fx.shutdown().await;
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
        ConfinedAgent {
            remote: Some(RemoteMode::Both),
            team: Some(team_scope("expiring-bot-team")),
            deliver: Some(Deliver::Auto),
            ..ConfinedAgent::named("expiring-bot-inbound")
        },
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
async fn bot_inbound_minute_window_refuses_the_third_message_and_isolates_a_second_bot() {
    let limits = Limits {
        bot_inbound_per_minute: 2,
        bot_inbound_per_hour: 10,
        ..Limits::default()
    };
    let Some(mut fx) = RemoteFixture::start(limits, "bot-minute-team").await else {
        return;
    };
    fx.target("bot-minute-target", RemoteMode::Both).await;
    let mut gateway = fx.pair().await;
    let to = "bot-minute-target@host-a";

    for i in 1..=2 {
        accepted_id(bot_inbound(&mut gateway, to, "assistant", &format!("msg {i}")).await);
    }
    let refused = bot_inbound(&mut gateway, to, "assistant", "msg 3").await;
    assert_eq!(failed_code(refused), code::RATE_LIMITED);

    // Second bot has its own windows.
    accepted_id(bot_inbound(&mut gateway, to, "helper", "helper msg").await);
    assert_eq!(message_count(&mut fx.admin).await, 3);
    fx.shutdown().await;
}

#[tokio::test]
async fn bot_hour_window_spans_sessions_and_isolates_bots() {
    let limits = Limits {
        bot_inbound_per_minute: 10,
        bot_inbound_per_hour: 2,
        ..Limits::default()
    };
    let Some(mut fx) = RemoteFixture::start(limits, "hour-iso-team").await else {
        return;
    };
    fx.target("hour-iso-target", RemoteMode::Both).await;
    fx.target("hour-iso-other", RemoteMode::Both).await;
    let mut gateway = fx.pair().await;
    let to = "hour-iso-target@host-a";

    for i in 1..=2 {
        accepted_id(bot_inbound(&mut gateway, to, "assistant", &format!("a {i}")).await);
    }
    let other = "hour-iso-other@host-a";
    let refused = bot_inbound(&mut gateway, other, "assistant", "a 3").await;
    assert_eq!(failed_code(refused), code::RATE_LIMITED);

    // Bot B with the same hour limit is still accepted.
    accepted_id(bot_inbound(&mut gateway, to, "helper", "b 1").await);
    fx.shutdown().await;
}

#[tokio::test]
async fn bot_budget_is_shared_across_sessions() {
    let limits = Limits {
        bot_inbound_per_minute: 1,
        ..Limits::default()
    };
    let Some(mut fx) = RemoteFixture::start(limits, "shared-bot-team").await else {
        return;
    };
    fx.target("shared-one", RemoteMode::Both).await;
    fx.target("shared-two", RemoteMode::Both).await;
    let mut gateway = fx.pair().await;

    accepted_id(bot_inbound(&mut gateway, "shared-one@host-a", "assistant", "to one").await);
    let refused = bot_inbound(&mut gateway, "shared-two@host-a", "assistant", "to two").await;
    assert_eq!(failed_code(refused), code::RATE_LIMITED);
    fx.shutdown().await;
}
