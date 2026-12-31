use a2amx::client::{AttachMode, AttachOptions};
use a2amx::emulator::Size;

use super::*;

#[tokio::test]
async fn bot_reply_from_both_session_queues_with_bot_to_and_no_owner_present() {
    let Some(mut fx) = RemoteFixture::start(Limits::default(), "bot-reply-team").await else {
        return;
    };
    let (sender_id, mut sender) = fx.sender("bot-reply-sender", RemoteMode::Both).await;
    let mut gateway = fx.pair().await;

    // Attach interactively so owner is present; bot replies must still carry owner_present: None.
    let _attachment = Client::connect(fx.dir.path())
        .await
        .unwrap()
        .attach(
            &sender_id,
            AttachOptions::new(Size { cols: 80, rows: 24 }, AttachMode::Plain),
        )
        .await
        .unwrap();

    let id = match send_to(&mut sender, "bot:majel", "status", "check passed").await {
        Response::Accepted {
            id,
            recipient_hold: None,
            recipient_quota: None,
            owner_present: None,
        } => id,
        response => panic!("unexpected bot reply send response: {response:?}"),
    };

    take_outbound(
        &mut gateway,
        a2amx::wire::HumanOutboundMessage {
            id: id.clone(),
            from: "bot-reply-sender@host-a".into(),
            to: "bot:majel".into(),
            subject: "status".into(),
            body: "check passed".into(),
            owner_away: false,
            sender_receives: true,
        },
    )
    .await;
    assert!(matches!(
        sender
            .request(Request::MessageStatus { id })
            .await
            .unwrap(),
        Response::Status { message } if message.state == "submitted" && message.to == "bot:majel"
    ));
    fx.shutdown().await;
}

#[tokio::test]
async fn bot_reply_rejects_invalid_bot_names_with_unknown_recipient() {
    let Some(mut fx) = RemoteFixture::start(Limits::default(), "invalid-bot-team").await else {
        return;
    };
    let (_sender_id, mut sender) = fx.sender("invalid-bot-sender", RemoteMode::Both).await;
    let mut gateway = fx.pair().await;

    for bad in [
        "bot:",
        "bot:-a",
        "bot:Majel",
        "bot:a_b",
        "bot:a b",
        &format!("bot:{}", "a".repeat(33)),
    ] {
        let response = send_to(&mut sender, bad, "status", "hello").await;
        assert_eq!(failed_code(response), code::UNKNOWN_RECIPIENT, "to={bad:?}");
    }
    assert_eq!(
        gateway.request(Request::HumanOutboundNext).await.unwrap(),
        Response::HumanOutbound { message: None }
    );
    fx.shutdown().await;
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
        ConfinedAgent {
            team: Some(team_scope("bot-perm-team")),
            deliver: None,
            ..ConfinedAgent::named("none-remote-sender")
        },
    )
    .await;
    let send_fixture = tempfile::tempdir().unwrap();
    let (_send_id, send_token) = create_confined_with_token(
        &mut admin,
        send_fixture.path(),
        ConfinedAgent {
            remote: Some(RemoteMode::Send),
            team: Some(team_scope("bot-perm-team")),
            deliver: None,
            ..ConfinedAgent::named("send-only-sender")
        },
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
async fn bot_reply_without_a_team_is_refused_with_not_permitted() {
    let Some((dir, daemon)) = start_confined_daemon().await else {
        return;
    };
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let no_team_fixture = tempfile::tempdir().unwrap();
    let (_no_team_id, no_team_token) = create_confined_with_token(
        &mut admin,
        no_team_fixture.path(),
        ConfinedAgent {
            remote: Some(RemoteMode::Both),
            deliver: None,
            ..ConfinedAgent::named("no-team-bot-sender")
        },
    )
    .await;
    let mut no_team_sender = Client::connect_addr(daemon.addrs()[0], no_team_token.trim())
        .await
        .unwrap();
    assert_refused(
        send_to(&mut no_team_sender, "bot:majel", "status", "no team").await,
        code::NOT_PERMITTED,
        "remote messaging is not active for this team; start it at the computer",
    );
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn bot_reply_without_an_active_lease_is_refused_until_the_lease_is_issued() {
    let Some(mut fx) = RemoteFixture::start(Limits::default(), "no-lease-bot-team").await else {
        return;
    };
    let (_no_lease_id, mut no_lease_sender) =
        fx.sender("no-lease-bot-sender", RemoteMode::Both).await;
    assert_refused(
        send_to(&mut no_lease_sender, "bot:majel", "status", "no lease").await,
        code::NOT_PERMITTED,
        "remote messaging is not active for this team; start it at the computer",
    );

    let _gateway = fx.pair().await;
    accepted_id(send_to(&mut no_lease_sender, "bot:majel", "status", "with lease").await);
    fx.shutdown().await;
}

struct SendWindow {
    team: &'static str,
    rate_per_minute: u32,
    human_outbound_per_minute: u32,
    reason: &'static str,
}

#[tokio::test]
async fn a_bot_reply_fills_the_same_send_windows_as_an_owner_message() {
    let cases = [
        SendWindow {
            team: "rate-bot-team",
            rate_per_minute: 5,
            human_outbound_per_minute: 2,
            reason: "human outbound rate limit reached",
        },
        SendWindow {
            team: "shared-rate-team",
            rate_per_minute: 2,
            human_outbound_per_minute: 10,
            reason: "sender rate limit reached",
        },
    ];
    for case in cases {
        let limits = Limits {
            rate_per_minute: case.rate_per_minute,
            human_outbound_per_minute: case.human_outbound_per_minute,
            ..Limits::default()
        };
        let Some(mut fx) = RemoteFixture::start(limits, case.team).await else {
            continue;
        };
        let (_sender_id, mut sender) = fx.sender("rate-sender", RemoteMode::Both).await;
        let _gateway = fx.pair().await;

        accepted_id(send_to_owner(&mut sender, "ok", "within limit").await);
        accepted_id(send_to(&mut sender, "bot:majel", "ok", "within limit").await);
        assert_refused(
            send_to(&mut sender, "bot:majel", "over", "over limit").await,
            code::RATE_LIMITED,
            case.reason,
        );
        fx.shutdown().await;
    }
}
