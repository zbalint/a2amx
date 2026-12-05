#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use a2amx::client::{AttachMode, Client};
use a2amx::emulator::Size;
use a2amx::gateway::{Gateway, MAX_CHAT_CHARS, Next, Outbound};
use a2amx::harness::Harness;
use a2amx::messaging::{HUMAN_SESSION, HUMAN_SUBJECT, RemoteMode};
use a2amx::wire::{Request, Response};
use common::{
    create_confined_with_token, gateway as gateway_client, issue_and_redeem, start_confined_daemon,
    team_scope,
};

#[tokio::test]
async fn gateway_outbound_tags_owner_and_bots_in_order_while_away_and_empty_when_present_or_off() {
    let Some((dir, daemon)) = start_confined_daemon().await else {
        return;
    };
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let fixture = tempfile::tempdir().unwrap();
    let fixture2 = tempfile::tempdir().unwrap();
    let (session_id, token) = create_confined_with_token(
        &mut admin,
        fixture.path(),
        "gw-away-agent",
        Some(RemoteMode::Both),
        Some(team_scope("gw-away-team")),
        Harness::Generic,
        None,
    )
    .await;
    let (_s2, token2) = create_confined_with_token(
        &mut admin,
        fixture2.path(),
        "gw-off-agent",
        Some(RemoteMode::Both),
        Some(team_scope("gw-away-team")),
        Harness::Generic,
        None,
    )
    .await;
    let mut daemon_gateway = gateway_client(dir.path(), daemon.addrs()[0]).await;
    issue_and_redeem(&mut admin, &mut daemon_gateway, "gw-away-team").await;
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
    ])
    .with_away_tags(true, ["UBOT2".into(), "UBOT1".into()]);
    gateway
        .bind_channel("CCHAN1".into(), "gw-away-agent@host-a".into())
        .unwrap();

    // Never attached -> away: tags owner then away_tag_bots in config order.
    let Response::Accepted { id: away_id, .. } = sender
        .request(Request::SendMessage {
            to: HUMAN_SESSION.into(),
            subject: HUMAN_SUBJECT.into(),
            message: "while away".into(),
        })
        .await
        .unwrap()
    else {
        panic!("expected Accepted");
    };
    assert_eq!(
        gateway.outbound(&mut daemon_gateway).await.unwrap(),
        Next::Send(Outbound {
            id: away_id.clone(),
            channel: "CCHAN1".into(),
            pieces: vec!["while away".into()],
            tags: vec!["UOWNER".into(), "UBOT2".into(), "UBOT1".into()],
        })
    );
    gateway
        .outbound_done(&mut daemon_gateway, &away_id, true)
        .await
        .unwrap();

    // Attached -> present: no tags.
    let attachment = Client::connect(dir.path())
        .await
        .unwrap()
        .attach(
            &session_id,
            false,
            Size { cols: 80, rows: 24 },
            AttachMode::Plain,
        )
        .await
        .unwrap();
    let Response::Accepted { id: present_id, .. } = sender
        .request(Request::SendMessage {
            to: HUMAN_SESSION.into(),
            subject: HUMAN_SUBJECT.into(),
            message: "while present".into(),
        })
        .await
        .unwrap()
    else {
        panic!("expected Accepted");
    };
    assert_eq!(
        gateway.outbound(&mut daemon_gateway).await.unwrap(),
        Next::Send(Outbound {
            id: present_id.clone(),
            channel: "CCHAN1".into(),
            pieces: vec!["while present".into()],
            tags: Vec::new(),
        })
    );
    gateway
        .outbound_done(&mut daemon_gateway, &present_id, true)
        .await
        .unwrap();
    drop(attachment);

    // Feature off -> no tags even when away.
    let mut off_gateway = Gateway::new(
        dir.path().join("gateway-off-seen.json"),
        "UOWNER".into(),
        "CCTRL".into(),
    )
    .unwrap()
    .with_away_tags(false, ["UBOT1".into()]);
    off_gateway
        .bind_channel("CCHAN1".into(), "gw-away-agent@host-a".into())
        .unwrap();
    off_gateway
        .bind_channel("CCHAN2".into(), "gw-off-agent@host-a".into())
        .unwrap();
    let mut sender2 = Client::connect_addr(daemon.addrs()[0], token2.trim())
        .await
        .unwrap();
    let Response::Accepted { id: off_id, .. } = sender2
        .request(Request::SendMessage {
            to: HUMAN_SESSION.into(),
            subject: HUMAN_SUBJECT.into(),
            message: "feature off".into(),
        })
        .await
        .unwrap()
    else {
        panic!("expected Accepted");
    };
    assert_eq!(
        off_gateway.outbound(&mut daemon_gateway).await.unwrap(),
        Next::Send(Outbound {
            id: off_id.clone(),
            channel: "CCHAN2".into(),
            pieces: vec!["feature off".into()],
            tags: Vec::new(),
        })
    );
    off_gateway
        .outbound_done(&mut daemon_gateway, &off_id, true)
        .await
        .unwrap();

    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn gateway_outbound_send_only_sender_gets_owner_tag_and_no_bot_tag() {
    let Some((dir, daemon)) = start_confined_daemon().await else {
        return;
    };
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let fixture = tempfile::tempdir().unwrap();
    let (_session_id, token) = create_confined_with_token(
        &mut admin,
        fixture.path(),
        "gw-sendonly-agent",
        Some(RemoteMode::Send),
        Some(team_scope("gw-sendonly-team")),
        Harness::Generic,
        None,
    )
    .await;
    let mut daemon_gateway = gateway_client(dir.path(), daemon.addrs()[0]).await;
    issue_and_redeem(&mut admin, &mut daemon_gateway, "gw-sendonly-team").await;
    let mut sender = Client::connect_addr(daemon.addrs()[0], token.trim())
        .await
        .unwrap();

    let mut gateway = Gateway::new(
        dir.path().join("gateway-seen.json"),
        "UOWNER".into(),
        "CCTRL".into(),
    )
    .unwrap()
    .with_allowed_bots([("majel".into(), "UBOT1".into())])
    .with_away_tags(true, ["UBOT1".into()]);
    gateway
        .bind_channel("CCHAN1".into(), "gw-sendonly-agent@host-a".into())
        .unwrap();

    let Response::Accepted { id, .. } = sender
        .request(Request::SendMessage {
            to: HUMAN_SESSION.into(),
            subject: HUMAN_SUBJECT.into(),
            message: "from send-only".into(),
        })
        .await
        .unwrap()
    else {
        panic!("expected Accepted");
    };
    assert_eq!(
        gateway.outbound(&mut daemon_gateway).await.unwrap(),
        Next::Send(Outbound {
            id: id.clone(),
            channel: "CCHAN1".into(),
            pieces: vec!["from send-only".into()],
            tags: vec!["UOWNER".into()],
        })
    );
    gateway
        .outbound_done(&mut daemon_gateway, &id, true)
        .await
        .unwrap();

    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn gateway_outbound_bot_reply_gets_no_away_tags() {
    let Some((dir, daemon)) = start_confined_daemon().await else {
        return;
    };
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let fixture = tempfile::tempdir().unwrap();
    let (_session_id, token) = create_confined_with_token(
        &mut admin,
        fixture.path(),
        "gw-bot-noaway-agent",
        Some(RemoteMode::Both),
        Some(team_scope("gw-bot-noaway-team")),
        Harness::Generic,
        None,
    )
    .await;
    let mut daemon_gateway = gateway_client(dir.path(), daemon.addrs()[0]).await;
    issue_and_redeem(&mut admin, &mut daemon_gateway, "gw-bot-noaway-team").await;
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
    ])
    .with_away_tags(true, ["UBOT2".into()]);
    gateway
        .bind_channel("CCHAN1".into(), "gw-bot-noaway-agent@host-a".into())
        .unwrap();

    let Response::Accepted { id, .. } = sender
        .request(Request::SendMessage {
            to: "bot:majel".into(),
            subject: HUMAN_SUBJECT.into(),
            message: "for majel only".into(),
        })
        .await
        .unwrap()
    else {
        panic!("expected Accepted");
    };
    assert_eq!(
        gateway.outbound(&mut daemon_gateway).await.unwrap(),
        Next::Send(Outbound {
            id: id.clone(),
            channel: "CCHAN1".into(),
            pieces: vec!["for majel only".into()],
            tags: vec!["UBOT1".into()],
        })
    );
    gateway
        .outbound_done(&mut daemon_gateway, &id, true)
        .await
        .unwrap();

    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn gateway_outbound_long_owner_message_carries_away_tags_on_every_piece() {
    let Some((dir, daemon)) = start_confined_daemon().await else {
        return;
    };
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let fixture = tempfile::tempdir().unwrap();
    let (_session_id, token) = create_confined_with_token(
        &mut admin,
        fixture.path(),
        "gw-long-away-agent",
        Some(RemoteMode::Both),
        Some(team_scope("gw-long-away-team")),
        Harness::Generic,
        None,
    )
    .await;
    let mut daemon_gateway = gateway_client(dir.path(), daemon.addrs()[0]).await;
    issue_and_redeem(&mut admin, &mut daemon_gateway, "gw-long-away-team").await;
    let mut sender = Client::connect_addr(daemon.addrs()[0], token.trim())
        .await
        .unwrap();

    let mut gateway = Gateway::new(
        dir.path().join("gateway-seen.json"),
        "UOWNER".into(),
        "CCTRL".into(),
    )
    .unwrap()
    .with_allowed_bots([("majel".into(), "UBOT1".into())])
    .with_away_tags(true, ["UBOT1".into()]);
    gateway
        .bind_channel("CCHAN1".into(), "gw-long-away-agent@host-a".into())
        .unwrap();

    let long_body = format!("{} {}", "alpha ".repeat(400), "omega ".repeat(400));
    let Response::Accepted { id, .. } = sender
        .request(Request::SendMessage {
            to: HUMAN_SESSION.into(),
            subject: HUMAN_SUBJECT.into(),
            message: long_body,
        })
        .await
        .unwrap()
    else {
        panic!("expected Accepted");
    };
    let Next::Send(outbound) = gateway.outbound(&mut daemon_gateway).await.unwrap() else {
        panic!("expected Next::Send");
    };
    assert_eq!(outbound.id, id);
    assert_eq!(outbound.tags, vec!["UOWNER".to_owned(), "UBOT1".to_owned()]);
    assert!(outbound.pieces.len() >= 2);
    for piece in &outbound.pieces {
        assert!(piece.chars().count() <= MAX_CHAT_CHARS);
    }

    daemon.shutdown().await.unwrap();
}
