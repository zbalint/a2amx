#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use a2amx::client::Client;
use a2amx::gateway::{Gateway, MAX_CHAT_CHARS, Next, Outbound};
use a2amx::harness::Harness;
use a2amx::messaging::{HUMAN_SESSION, HUMAN_SUBJECT, RemoteMode};
use a2amx::wire::{self, HumanOutboundMessage, Request, Response};
use common::{
    create_confined_with_token, gateway as gateway_client, issue_and_redeem, start_confined_daemon,
    team_scope,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
#[tokio::test]
async fn gateway_outbound_tags_allowlisted_bot_reply_and_leaves_human_untagged() {
    let Some((dir, daemon)) = start_confined_daemon().await else {
        return;
    };
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let fixture = tempfile::tempdir().unwrap();
    let (_session_id, token) = create_confined_with_token(
        &mut admin,
        fixture.path(),
        "gw-bot-agent",
        Some(RemoteMode::Both),
        Some(team_scope("gw-bot-team")),
        Harness::Generic,
        None,
    )
    .await;
    let mut daemon_gateway = gateway_client(dir.path(), daemon.addrs()[0]).await;
    issue_and_redeem(&mut admin, &mut daemon_gateway, "gw-bot-team").await;
    let mut sender = Client::connect_addr(daemon.addrs()[0], token.trim())
        .await
        .unwrap();

    let mut gateway = Gateway::new(
        dir.path().join("gateway-seen.json"),
        "UOWNER".into(),
        "CCTRL".into(),
    )
    .unwrap()
    .with_allowed_bots([("majel".into(), "UBOT1".into())]);
    gateway
        .bind_channel("CCHAN1".into(), "gw-bot-agent@host-a".into())
        .unwrap();

    let bot_msg_id = match sender
        .request(Request::SendMessage {
            to: "bot:majel".into(),
            subject: "reply".into(),
            message: "for majel".into(),
        })
        .await
        .unwrap()
    {
        Response::Accepted { id, .. } => id,
        other => panic!("unexpected send response: {other:?}"),
    };
    assert_eq!(
        gateway.outbound(&mut daemon_gateway).await.unwrap(),
        Next::Send(Outbound {
            id: bot_msg_id.clone(),
            channel: "CCHAN1".into(),
            pieces: vec!["**reply**\nfor majel".into()],
            tags: vec!["UBOT1".into()],
        })
    );
    gateway
        .outbound_done(&mut daemon_gateway, &bot_msg_id, true)
        .await
        .unwrap();

    let human_msg_id = match sender
        .request(Request::SendMessage {
            to: HUMAN_SESSION.into(),
            subject: HUMAN_SUBJECT.into(),
            message: "for owner".into(),
        })
        .await
        .unwrap()
    {
        Response::Accepted { id, .. } => id,
        other => panic!("unexpected send response: {other:?}"),
    };
    assert_eq!(
        gateway.outbound(&mut daemon_gateway).await.unwrap(),
        Next::Send(Outbound {
            id: human_msg_id.clone(),
            channel: "CCHAN1".into(),
            pieces: vec!["for owner".into()],
            tags: Vec::new(),
        })
    );
    gateway
        .outbound_done(&mut daemon_gateway, &human_msg_id, true)
        .await
        .unwrap();

    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn gateway_outbound_drops_unknown_bot_with_sent_false() {
    let Some((dir, daemon)) = start_confined_daemon().await else {
        return;
    };
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let fixture = tempfile::tempdir().unwrap();
    let (_session_id, token) = create_confined_with_token(
        &mut admin,
        fixture.path(),
        "gw-unknown-bot-agent",
        Some(RemoteMode::Both),
        Some(team_scope("gw-unknown-bot-team")),
        Harness::Generic,
        None,
    )
    .await;
    let mut daemon_gateway = gateway_client(dir.path(), daemon.addrs()[0]).await;
    issue_and_redeem(&mut admin, &mut daemon_gateway, "gw-unknown-bot-team").await;
    let mut sender = Client::connect_addr(daemon.addrs()[0], token.trim())
        .await
        .unwrap();

    // No channel bound yet: unknown bot must be dropped with sent = false without NeedChannel.
    let mut gateway = Gateway::new(
        dir.path().join("gateway-seen.json"),
        "UOWNER".into(),
        "CCTRL".into(),
    )
    .unwrap()
    .with_allowed_bots([("majel".into(), "UBOT1".into())]);

    let id = match sender
        .request(Request::SendMessage {
            to: "bot:other".into(),
            subject: "reply".into(),
            message: "who?".into(),
        })
        .await
        .unwrap()
    {
        Response::Accepted { id, .. } => id,
        other => panic!("unexpected send response: {other:?}"),
    };
    assert_eq!(
        gateway.outbound(&mut daemon_gateway).await.unwrap(),
        Next::Idle
    );
    assert!(matches!(
        sender.request(Request::MessageStatus { id }).await.unwrap(),
        Response::Status { message }
            if message.state == "undeliverable"
                && message.detail.as_deref() == Some("the gateway could not send it")
    ));

    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn gateway_outbound_splits_long_bot_reply_within_chat_limit_with_tag() {
    let Some((dir, daemon)) = start_confined_daemon().await else {
        return;
    };
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let fixture = tempfile::tempdir().unwrap();
    let (_session_id, token) = create_confined_with_token(
        &mut admin,
        fixture.path(),
        "gw-long-bot-agent",
        Some(RemoteMode::Both),
        Some(team_scope("gw-long-bot-team")),
        Harness::Generic,
        None,
    )
    .await;
    let mut daemon_gateway = gateway_client(dir.path(), daemon.addrs()[0]).await;
    issue_and_redeem(&mut admin, &mut daemon_gateway, "gw-long-bot-team").await;
    let mut sender = Client::connect_addr(daemon.addrs()[0], token.trim())
        .await
        .unwrap();

    let mut gateway = Gateway::new(
        dir.path().join("gateway-seen.json"),
        "UOWNER".into(),
        "CCTRL".into(),
    )
    .unwrap()
    .with_allowed_bots([("majel".into(), "UBOT1".into())]);
    gateway
        .bind_channel("CCHAN1".into(), "gw-long-bot-agent@host-a".into())
        .unwrap();

    let long_body = format!("{} {}", "alpha ".repeat(400), "omega ".repeat(400));
    let id = match sender
        .request(Request::SendMessage {
            to: "bot:majel".into(),
            subject: HUMAN_SUBJECT.into(),
            message: long_body,
        })
        .await
        .unwrap()
    {
        Response::Accepted { id, .. } => id,
        other => panic!("unexpected send response: {other:?}"),
    };
    let Next::Send(outbound) = gateway.outbound(&mut daemon_gateway).await.unwrap() else {
        panic!("expected Next::Send");
    };
    assert_eq!(outbound.id, id);
    assert_eq!(outbound.tags, vec!["UBOT1"]);
    assert!(outbound.pieces.len() >= 2);
    for piece in &outbound.pieces {
        assert!(piece.chars().count() <= MAX_CHAT_CHARS);
        // With "<@UBOT1> " prefix (9 chars), every piece stays well under Slack's 4000-char limit.
        assert!(piece.chars().count() + "<@UBOT1> ".len() <= 4000);
    }

    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn gateway_outbound_tags_each_allowlisted_bot_with_its_own_user_id() {
    let Some((dir, daemon)) = start_confined_daemon().await else {
        return;
    };
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let fixture = tempfile::tempdir().unwrap();
    let (_session_id, token) = create_confined_with_token(
        &mut admin,
        fixture.path(),
        "gw-multi-bot-agent",
        Some(RemoteMode::Both),
        Some(team_scope("gw-multi-bot-team")),
        Harness::Generic,
        None,
    )
    .await;
    let mut daemon_gateway = gateway_client(dir.path(), daemon.addrs()[0]).await;
    issue_and_redeem(&mut admin, &mut daemon_gateway, "gw-multi-bot-team").await;
    let mut sender = Client::connect_addr(daemon.addrs()[0], token.trim())
        .await
        .unwrap();

    let mut gateway = Gateway::new(
        dir.path().join("gateway-seen.json"),
        "UOWNER".into(),
        "CCTRL".into(),
    )
    .unwrap()
    .with_allowed_bots([
        ("majel".into(), "UBOT1".into()),
        ("other".into(), "UBOT2".into()),
    ]);
    gateway
        .bind_channel("CCHAN1".into(), "gw-multi-bot-agent@host-a".into())
        .unwrap();

    for (to, body, expected_tag) in [
        ("bot:other", "for other", "UBOT2"),
        ("bot:majel", "for majel", "UBOT1"),
    ] {
        let msg_id = match sender
            .request(Request::SendMessage {
                to: to.into(),
                subject: HUMAN_SUBJECT.into(),
                message: body.into(),
            })
            .await
            .unwrap()
        {
            Response::Accepted { id, .. } => id,
            other => panic!("unexpected send response: {other:?}"),
        };
        assert_eq!(
            gateway.outbound(&mut daemon_gateway).await.unwrap(),
            Next::Send(Outbound {
                id: msg_id.clone(),
                channel: "CCHAN1".into(),
                pieces: vec![body.into()],
                tags: vec![expected_tag.into()],
            })
        );
        gateway
            .outbound_done(&mut daemon_gateway, &msg_id, true)
            .await
            .unwrap();
    }

    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn gateway_outbound_drops_a_non_human_address_that_is_not_a_bot_address() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let mut next_count = 0;
        loop {
            let mut len = [0u8; 4];
            stream.read_exact(&mut len).await.unwrap();
            let mut payload = vec![0u8; u32::from_be_bytes(len) as usize];
            stream.read_exact(&mut payload).await.unwrap();
            let request: Request = serde_json::from_slice(&payload).unwrap();
            let response = match request {
                Request::Hello { .. } => Response::Ok,
                Request::HumanOutboundNext => {
                    next_count += 1;
                    let message = (next_count == 1).then(|| HumanOutboundMessage {
                        id: "message-1".into(),
                        from: "human:owner".into(),
                        to: "majel".into(),
                        subject: "subject".into(),
                        body: "body".into(),
                        owner_away: false,
                        sender_receives: false,
                    });
                    Response::HumanOutbound { message }
                }
                Request::HumanOutboundDone { id, sent } => {
                    assert_eq!(id, "message-1");
                    assert!(!sent);
                    Response::Ok
                }
                other => panic!("unexpected request: {other:?}"),
            };
            let frame = wire::encode_frame(&serde_json::to_vec(&response).unwrap()).unwrap();
            stream.write_all(&frame).await.unwrap();
            if next_count == 2 {
                break;
            }
        }
    });
    let mut client = Client::connect_addr(addr, "gateway-token").await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    let mut gateway = Gateway::new(
        dir.path().join("gateway-seen.json"),
        "UOWNER".into(),
        "CCTRL".into(),
    )
    .unwrap()
    .with_allowed_bots([("majel".into(), "UBOT1".into())]);

    assert_eq!(gateway.outbound(&mut client).await.unwrap(), Next::Idle);
    server.await.unwrap();
}
