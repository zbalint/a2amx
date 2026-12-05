use a2amx::client::AttachMode;
use a2amx::emulator::Size;

use super::*;

#[tokio::test]
async fn bot_reply_from_both_session_queues_with_bot_to_and_no_owner_present() {
    let Some((dir, daemon)) = start_confined_daemon().await else {
        return;
    };
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let fixture = tempfile::tempdir().unwrap();
    let (sender_id, sender_token) = create_confined_with_token(
        &mut admin,
        fixture.path(),
        "bot-reply-sender",
        Some(RemoteMode::Both),
        Some(team_scope("bot-reply-team")),
        Harness::Generic,
        None,
    )
    .await;
    let mut gateway = common::gateway(dir.path(), daemon.addrs()[0]).await;
    issue_and_redeem(&mut admin, &mut gateway, "bot-reply-team").await;
    let mut sender = Client::connect_addr(daemon.addrs()[0], sender_token.trim())
        .await
        .unwrap();

    // Attach interactively so owner is present; bot replies must still carry owner_present: None.
    let _attachment = Client::connect(dir.path())
        .await
        .unwrap()
        .attach(
            &sender_id,
            false,
            Size { cols: 80, rows: 24 },
            AttachMode::Plain,
        )
        .await
        .unwrap();

    let id = match sender
        .request(Request::SendMessage {
            to: "bot:majel".into(),
            subject: "status".into(),
            message: "check passed".into(),
        })
        .await
        .unwrap()
    {
        Response::Accepted {
            id,
            recipient_hold: None,
            recipient_quota: None,
            owner_present: None,
        } => id,
        response => panic!("unexpected bot reply send response: {response:?}"),
    };

    assert_eq!(
        gateway.request(Request::HumanOutboundNext).await.unwrap(),
        Response::HumanOutbound {
            message: Some(a2amx::wire::HumanOutboundMessage {
                id: id.clone(),
                from: "bot-reply-sender@host-a".into(),
                to: "bot:majel".into(),
                subject: "status".into(),
                body: "check passed".into(),
                owner_away: false,
                sender_receives: true,
            }),
        }
    );
    assert_eq!(
        gateway
            .request(Request::HumanOutboundDone {
                id: id.clone(),
                sent: true,
            })
            .await
            .unwrap(),
        Response::Ok
    );
    assert!(matches!(
        sender
            .request(Request::MessageStatus { id })
            .await
            .unwrap(),
        Response::Status { message } if message.state == "submitted" && message.to == "bot:majel"
    ));
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn bot_reply_rejects_invalid_bot_names_with_unknown_recipient() {
    let Some((dir, daemon)) = start_confined_daemon().await else {
        return;
    };
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let fixture = tempfile::tempdir().unwrap();
    let (_sender_id, sender_token) = create_confined_with_token(
        &mut admin,
        fixture.path(),
        "invalid-bot-sender",
        Some(RemoteMode::Both),
        Some(team_scope("invalid-bot-team")),
        Harness::Generic,
        None,
    )
    .await;
    let mut gateway = common::gateway(dir.path(), daemon.addrs()[0]).await;
    issue_and_redeem(&mut admin, &mut gateway, "invalid-bot-team").await;
    let mut sender = Client::connect_addr(daemon.addrs()[0], sender_token.trim())
        .await
        .unwrap();

    for bad in [
        "bot:",
        "bot:-a",
        "bot:Majel",
        "bot:a_b",
        "bot:a b",
        &format!("bot:{}", "a".repeat(33)),
    ] {
        let response = sender
            .request(Request::SendMessage {
                to: bad.into(),
                subject: "status".into(),
                message: "hello".into(),
            })
            .await
            .unwrap();
        assert_eq!(failed_code(response), code::UNKNOWN_RECIPIENT, "to={bad:?}");
    }
    assert_eq!(
        gateway.request(Request::HumanOutboundNext).await.unwrap(),
        Response::HumanOutbound { message: None }
    );
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn bot_reply_refuses_non_remote_and_send_only_sessions_with_not_permitted() {
    let Some((dir, daemon)) = start_confined_daemon().await else {
        return;
    };
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let none_fixture = tempfile::tempdir().unwrap();
    let (_none_id, none_token) = create_confined_with_token(
        &mut admin,
        none_fixture.path(),
        "none-remote-sender",
        None,
        Some(team_scope("bot-perm-team")),
        Harness::Generic,
        None,
    )
    .await;
    let send_fixture = tempfile::tempdir().unwrap();
    let (_send_id, send_token) = create_confined_with_token(
        &mut admin,
        send_fixture.path(),
        "send-only-sender",
        Some(RemoteMode::Send),
        Some(team_scope("bot-perm-team")),
        Harness::Generic,
        None,
    )
    .await;
    let mut gateway = common::gateway(dir.path(), daemon.addrs()[0]).await;
    issue_and_redeem(&mut admin, &mut gateway, "bot-perm-team").await;

    let mut none_sender = Client::connect_addr(daemon.addrs()[0], none_token.trim())
        .await
        .unwrap();
    let none_response = none_sender
        .request(Request::SendMessage {
            to: "bot:majel".into(),
            subject: "status".into(),
            message: "hello".into(),
        })
        .await
        .unwrap();
    assert_eq!(failed_code(none_response), code::NOT_PERMITTED);

    let mut send_sender = Client::connect_addr(daemon.addrs()[0], send_token.trim())
        .await
        .unwrap();
    let send_response = send_sender
        .request(Request::SendMessage {
            to: "bot:majel".into(),
            subject: "status".into(),
            message: "hello".into(),
        })
        .await
        .unwrap();
    assert_eq!(failed_code(send_response.clone()), code::NOT_PERMITTED);
    assert_eq!(
        failed_message(send_response),
        "remote messaging to a bot needs a session that can receive remote messages"
    );

    assert_eq!(
        gateway.request(Request::HumanOutboundNext).await.unwrap(),
        Response::HumanOutbound { message: None }
    );
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn bot_reply_counts_against_sender_and_human_outbound_rate_windows() {
    let limits = Limits {
        rate_per_minute: 5,
        human_outbound_per_minute: 2,
        ..Limits::default()
    };
    let Some((dir, daemon)) = start_confined_daemon_with_limits(limits).await else {
        return;
    };
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let fixture = tempfile::tempdir().unwrap();
    let (_sender_id, sender_token) = create_confined_with_token(
        &mut admin,
        fixture.path(),
        "rate-bot-sender",
        Some(RemoteMode::Both),
        Some(team_scope("rate-bot-team")),
        Harness::Generic,
        None,
    )
    .await;
    let mut gateway = common::gateway(dir.path(), daemon.addrs()[0]).await;
    issue_and_redeem(&mut admin, &mut gateway, "rate-bot-team").await;
    let mut sender = Client::connect_addr(daemon.addrs()[0], sender_token.trim())
        .await
        .unwrap();

    for to in [HUMAN_SESSION, "bot:majel"] {
        assert!(matches!(
            sender
                .request(Request::SendMessage {
                    to: to.into(),
                    subject: "ok".into(),
                    message: "within limit".into(),
                })
                .await
                .unwrap(),
            Response::Accepted { .. }
        ));
    }
    let over_human = sender
        .request(Request::SendMessage {
            to: "bot:majel".into(),
            subject: "over".into(),
            message: "over human outbound window".into(),
        })
        .await
        .unwrap();
    assert_eq!(failed_code(over_human.clone()), code::RATE_LIMITED);
    assert_eq!(
        failed_message(over_human),
        "human outbound rate limit reached"
    );
    daemon.shutdown().await.unwrap();

    // Also verify the per-sender window counts bot replies.
    let sender_limits = Limits {
        rate_per_minute: 2,
        human_outbound_per_minute: 10,
        ..Limits::default()
    };
    let Some((dir, daemon)) = start_confined_daemon_with_limits(sender_limits).await else {
        return;
    };
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let fixture = tempfile::tempdir().unwrap();
    let (_sender_id, sender_token) = create_confined_with_token(
        &mut admin,
        fixture.path(),
        "rate-sender-only",
        Some(RemoteMode::Both),
        Some(team_scope("rate-sender-team")),
        Harness::Generic,
        None,
    )
    .await;
    let mut gateway = common::gateway(dir.path(), daemon.addrs()[0]).await;
    issue_and_redeem(&mut admin, &mut gateway, "rate-sender-team").await;
    let mut sender = Client::connect_addr(daemon.addrs()[0], sender_token.trim())
        .await
        .unwrap();

    for _ in 0..2 {
        assert!(matches!(
            sender
                .request(Request::SendMessage {
                    to: "bot:majel".into(),
                    subject: "ok".into(),
                    message: "within sender limit".into(),
                })
                .await
                .unwrap(),
            Response::Accepted { .. }
        ));
    }
    let over_sender = sender
        .request(Request::SendMessage {
            to: "bot:majel".into(),
            subject: "over".into(),
            message: "over sender window".into(),
        })
        .await
        .unwrap();
    assert_eq!(failed_code(over_sender.clone()), code::RATE_LIMITED);
    assert_eq!(failed_message(over_sender), "sender rate limit reached");
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn bot_reply_without_a_team_or_active_lease_is_refused_with_not_permitted() {
    let Some((dir, daemon)) = start_confined_daemon().await else {
        return;
    };
    let mut admin = Client::connect(dir.path()).await.unwrap();

    let no_team_fixture = tempfile::tempdir().unwrap();
    let (_no_team_id, no_team_token) = create_confined_with_token(
        &mut admin,
        no_team_fixture.path(),
        "no-team-bot-sender",
        Some(RemoteMode::Both),
        None,
        Harness::Generic,
        None,
    )
    .await;
    let mut no_team_sender = Client::connect_addr(daemon.addrs()[0], no_team_token.trim())
        .await
        .unwrap();
    let no_team_response = no_team_sender
        .request(Request::SendMessage {
            to: "bot:majel".into(),
            subject: "status".into(),
            message: "no team".into(),
        })
        .await
        .unwrap();
    assert_eq!(failed_code(no_team_response.clone()), code::NOT_PERMITTED);
    assert_eq!(
        failed_message(no_team_response),
        "remote messaging is not active for this team; start it at the computer"
    );

    let no_lease_fixture = tempfile::tempdir().unwrap();
    let (_no_lease_id, no_lease_token) = create_confined_with_token(
        &mut admin,
        no_lease_fixture.path(),
        "no-lease-bot-sender",
        Some(RemoteMode::Both),
        Some(team_scope("no-lease-bot-team")),
        Harness::Generic,
        None,
    )
    .await;
    let mut no_lease_sender = Client::connect_addr(daemon.addrs()[0], no_lease_token.trim())
        .await
        .unwrap();
    let no_lease_response = no_lease_sender
        .request(Request::SendMessage {
            to: "bot:majel".into(),
            subject: "status".into(),
            message: "no lease".into(),
        })
        .await
        .unwrap();
    assert_eq!(failed_code(no_lease_response.clone()), code::NOT_PERMITTED);
    assert_eq!(
        failed_message(no_lease_response),
        "remote messaging is not active for this team; start it at the computer"
    );

    let mut gateway = common::gateway(dir.path(), daemon.addrs()[0]).await;
    issue_and_redeem(&mut admin, &mut gateway, "no-lease-bot-team").await;
    assert!(matches!(
        no_lease_sender
            .request(Request::SendMessage {
                to: "bot:majel".into(),
                subject: "status".into(),
                message: "with lease".into(),
            })
            .await
            .unwrap(),
        Response::Accepted { .. }
    ));

    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn bot_reply_shares_sender_rate_window_with_human_outbound() {
    let limits = Limits {
        rate_per_minute: 2,
        human_outbound_per_minute: 10,
        ..Limits::default()
    };
    let Some((dir, daemon)) = start_confined_daemon_with_limits(limits).await else {
        return;
    };
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let fixture = tempfile::tempdir().unwrap();
    let (_sender_id, sender_token) = create_confined_with_token(
        &mut admin,
        fixture.path(),
        "shared-rate-sender",
        Some(RemoteMode::Both),
        Some(team_scope("shared-rate-team")),
        Harness::Generic,
        None,
    )
    .await;
    let mut gateway = common::gateway(dir.path(), daemon.addrs()[0]).await;
    issue_and_redeem(&mut admin, &mut gateway, "shared-rate-team").await;
    let mut sender = Client::connect_addr(daemon.addrs()[0], sender_token.trim())
        .await
        .unwrap();

    for to in [HUMAN_SESSION, "bot:majel"] {
        assert!(matches!(
            sender
                .request(Request::SendMessage {
                    to: to.into(),
                    subject: "ok".into(),
                    message: "within shared sender limit".into(),
                })
                .await
                .unwrap(),
            Response::Accepted { .. }
        ));
    }
    let over_sender = sender
        .request(Request::SendMessage {
            to: "bot:majel".into(),
            subject: "over".into(),
            message: "third send hits shared sender window".into(),
        })
        .await
        .unwrap();
    assert_eq!(failed_code(over_sender.clone()), code::RATE_LIMITED);
    assert_eq!(failed_message(over_sender), "sender rate limit reached");
    daemon.shutdown().await.unwrap();
}
