#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use a2amx::client::Client;
use a2amx::gateway::{Event, Gateway, Tagged, UNREACHABLE_LINE};
use a2amx::harness::Deliver;
use a2amx::messaging::{Limits, RemoteMode};
use a2amx::wire::{self, Request, Response};
use common::{
    create_confined_with_team, gateway as gateway_client, issue_and_redeem, issue_code,
    start_confined_daemon_with_limits, team_scope,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

fn gateway_state(dir: &std::path::Path) -> PathBuf {
    dir.join("gateway-seen.json")
}

fn bot_event(channel: &str, message_id: u64, author: &str, bot: &str, text: &str) -> Event {
    Event {
        channel: channel.into(),
        message_id,
        author: author.into(),
        text: text.into(),
        bot: Some(bot.into()),
    }
}

fn human_event(channel: &str, message_id: u64, author: &str, text: &str) -> Event {
    Event {
        channel: channel.into(),
        message_id,
        author: author.into(),
        text: text.into(),
        bot: None,
    }
}

#[tokio::test]
async fn bot_event_in_control_channel_is_dropped_and_does_not_redeem_code_or_notify() {
    let Some((dir, daemon)) = start_confined_daemon_with_limits(Limits::default()).await else {
        return;
    };
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let fixture = tempfile::tempdir().unwrap();
    create_confined_with_team(
        &mut admin,
        fixture.path(),
        "ctrl-bot-agent",
        Some(RemoteMode::Both),
        Some(team_scope("ctrl-bot-team")),
    )
    .await;
    let code = issue_code(&mut admin, "ctrl-bot-team").await;
    let mut daemon_gateway = gateway_client(dir.path(), daemon.addrs()[0]).await;
    let mut gateway =
        Gateway::new(gateway_state(dir.path()), "UOWNER".into(), "CCTRL".into()).unwrap();

    let ev = bot_event("CCTRL", 10, "UASSIST99", "assistant", &code);
    let now = Instant::now();
    assert_eq!(gateway.bot_notice(&ev, UNREACHABLE_LINE, now), None);
    assert_eq!(
        gateway.bot_notice(&human_event("CCHAN1", 11, "UOWNER", "hi"), "ignored", now),
        None
    );
    assert_eq!(
        gateway.inbound_bot(&mut daemon_gateway, ev).await.unwrap(),
        None
    );

    // Code was not redeemed by the bot, so the paired owner can still redeem it.
    assert_eq!(
        gateway
            .inbound(
                &mut daemon_gateway,
                human_event("CCTRL", 12, "UOWNER", &code)
            )
            .await
            .unwrap()
            .as_deref(),
        Some("remote messaging is on")
    );
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn inbound_ignores_bot_events_without_consuming_id_and_redelivery_does_not_spend_window() {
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
        "dedup-bot-agent",
        Some(RemoteMode::Both),
        Some(team_scope("dedup-bot-team")),
    )
    .await;
    let mut daemon_gateway = gateway_client(dir.path(), daemon.addrs()[0]).await;
    issue_and_redeem(&mut admin, &mut daemon_gateway, "dedup-bot-team").await;

    let mut gateway =
        Gateway::new(gateway_state(dir.path()), "UOWNER".into(), "CCTRL".into()).unwrap();
    gateway
        .bind_channel("CCHAN1".into(), "dedup-bot-agent@host-a".into())
        .unwrap();

    let ev = bot_event("CCHAN1", 100, "UASSIST99", "assistant", "first");
    // Misrouted Gateway::inbound ignores bot event without recording message_id 100.
    assert_eq!(
        gateway
            .inbound(&mut daemon_gateway, ev.clone())
            .await
            .unwrap(),
        None
    );
    // Real inbound_bot delivers message_id 100 once.
    assert_eq!(
        gateway
            .inbound_bot(&mut daemon_gateway, ev.clone())
            .await
            .unwrap(),
        None
    );
    // Redelivered message_id 100 is dropped before hitting daemon rate limit.
    assert_eq!(
        gateway.inbound_bot(&mut daemon_gateway, ev).await.unwrap(),
        None
    );

    // Human event still works via Gateway::inbound.
    assert_eq!(
        gateway
            .inbound(
                &mut daemon_gateway,
                human_event("CCHAN1", 101, "UOWNER", "from human"),
            )
            .await
            .unwrap(),
        None
    );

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
    assert_eq!(messages[0].from, "bot:assistant");
    assert_eq!(messages[1].from, "human:owner");
    let _ = Deliver::Hold;
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn bot_refusals_and_unbound_lines_are_tagged_and_rate_limited_per_bot_and_channel() {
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
        "limit-bot-agent",
        Some(RemoteMode::Both),
        Some(team_scope("limit-bot-team")),
    )
    .await;
    let mut daemon_gateway = gateway_client(dir.path(), daemon.addrs()[0]).await;
    issue_and_redeem(&mut admin, &mut daemon_gateway, "limit-bot-team").await;

    let mut gateway = Gateway::new(gateway_state(dir.path()), "UOWNER".into(), "CCTRL".into())
        .unwrap()
        .with_notice_interval(Duration::from_millis(500));
    gateway
        .bind_channel("CCHAN1".into(), "limit-bot-agent@host-a".into())
        .unwrap();

    // Unbound channel gets tagged not-linked line.
    assert_eq!(
        gateway
            .inbound_bot(
                &mut daemon_gateway,
                bot_event("CUNBOUND", 1, "UASSIST99", "assistant", "hello"),
            )
            .await
            .unwrap(),
        Some(Tagged {
            user_id: "UASSIST99".into(),
            text: "that channel is not linked to a running agent".into(),
        })
    );

    // Bound channel: first accepted, second refused & tagged, third suppressed by interval.
    assert_eq!(
        gateway
            .inbound_bot(
                &mut daemon_gateway,
                bot_event("CCHAN1", 2, "UASSIST99", "assistant", "one"),
            )
            .await
            .unwrap(),
        None
    );
    assert_eq!(
        gateway
            .inbound_bot(
                &mut daemon_gateway,
                bot_event("CCHAN1", 3, "UASSIST99", "assistant", "two"),
            )
            .await
            .unwrap(),
        Some(Tagged {
            user_id: "UASSIST99".into(),
            text: "not delivered: bot message limit reached, wait before sending more".into(),
        })
    );
    assert_eq!(
        gateway
            .inbound_bot(
                &mut daemon_gateway,
                bot_event("CCHAN1", 4, "UASSIST99", "assistant", "three"),
            )
            .await
            .unwrap(),
        None
    );

    // Another bot in CCHAN1 gets its own notice window.
    assert_eq!(
        gateway
            .inbound_bot(
                &mut daemon_gateway,
                bot_event("CCHAN1", 5, "UOTHER111", "other", "from other"),
            )
            .await
            .unwrap(),
        None
    );
    assert_eq!(
        gateway
            .inbound_bot(
                &mut daemon_gateway,
                bot_event("CCHAN1", 6, "UOTHER111", "other", "other 2"),
            )
            .await
            .unwrap(),
        Some(Tagged {
            user_id: "UOTHER111".into(),
            text: "not delivered: bot message limit reached, wait before sending more".into(),
        })
    );

    // Same bot in another channel gets its own notice window.
    assert_eq!(
        gateway
            .inbound_bot(
                &mut daemon_gateway,
                bot_event("CUNBOUND2", 7, "UASSIST99", "assistant", "elsewhere"),
            )
            .await
            .unwrap(),
        Some(Tagged {
            user_id: "UASSIST99".into(),
            text: "that channel is not linked to a running agent".into(),
        })
    );

    // After the notice interval, CCHAN1 posts again for assistant.
    tokio::time::sleep(Duration::from_millis(520)).await;
    assert_eq!(
        gateway
            .inbound_bot(
                &mut daemon_gateway,
                bot_event("CCHAN1", 8, "UASSIST99", "assistant", "four"),
            )
            .await
            .unwrap(),
        Some(Tagged {
            user_id: "UASSIST99".into(),
            text: "not delivered: bot message limit reached, wait before sending more".into(),
        })
    );

    // Gateway itself does not filter mentions, so a Discord-wired gateway still delivers them.
    assert_eq!(
        gateway
            .inbound(
                &mut daemon_gateway,
                human_event("CCHAN1", 9, "UOWNER", "<@999999999> hey"),
            )
            .await
            .unwrap(),
        None
    );
    daemon.shutdown().await.unwrap();
}

#[test]
fn default_notice_interval_suppresses_at_599s_and_allows_at_601s() {
    let dir = tempfile::tempdir().unwrap();
    let mut gateway =
        Gateway::new(gateway_state(dir.path()), "UOWNER".into(), "CCTRL".into()).unwrap();
    let ev = bot_event("CCHAN1", 1, "UASSIST99", "assistant", "hi");
    let t0 = Instant::now();
    assert_eq!(
        gateway.bot_notice(&ev, "first", t0),
        Some(Tagged {
            user_id: "UASSIST99".into(),
            text: "first".into(),
        })
    );
    assert_eq!(
        gateway.bot_notice(&ev, "at 599s", t0 + Duration::from_secs(599)),
        None
    );
    assert_eq!(
        gateway.bot_notice(&ev, "at 601s", t0 + Duration::from_secs(601)),
        Some(Tagged {
            user_id: "UASSIST99".into(),
            text: "at 601s".into(),
        })
    );
}

#[tokio::test]
async fn bot_non_rate_refusals_and_unexpected_response_fallback_use_exact_lines() {
    let Some((dir, daemon)) = start_confined_daemon_with_limits(Limits::default()).await else {
        return;
    };
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let fixture = tempfile::tempdir().unwrap();
    create_confined_with_team(
        &mut admin,
        fixture.path(),
        "no-lease-bot",
        Some(RemoteMode::Both),
        Some(team_scope("no-lease-bot-team")),
    )
    .await;
    let mut daemon_gateway = gateway_client(dir.path(), daemon.addrs()[0]).await;
    let mut gateway = Gateway::new(gateway_state(dir.path()), "UOWNER".into(), "CCTRL".into())
        .unwrap()
        .with_notice_interval(Duration::ZERO);
    gateway
        .bind_channel("CMISSING".into(), "missing-agent@host-a".into())
        .unwrap();
    gateway
        .bind_channel("CNOLEASE".into(), "no-lease-bot@host-a".into())
        .unwrap();

    assert_eq!(
        gateway
            .inbound_bot(
                &mut daemon_gateway,
                bot_event("CMISSING", 1, "UASSIST99", "assistant", "hello"),
            )
            .await
            .unwrap(),
        Some(Tagged {
            user_id: "UASSIST99".into(),
            text: "that agent is not running".into(),
        })
    );
    assert_eq!(
        gateway
            .inbound_bot(
                &mut daemon_gateway,
                bot_event("CNOLEASE", 2, "UASSIST99", "assistant", "hello"),
            )
            .await
            .unwrap(),
        Some(Tagged {
            user_id: "UASSIST99".into(),
            text: "that agent is not taking messages from you".into(),
        })
    );
    daemon.shutdown().await.unwrap();

    // Unexpected response fallback ("the message could not be delivered") from a fake daemon.
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let server = tokio::spawn(async move {
        let (mut stream, _) = listener.accept().await.unwrap();
        let ok = wire::encode_frame(&serde_json::to_vec(&Response::Ok).unwrap()).unwrap();
        for _ in 0..2 {
            let mut len = [0u8; 4];
            stream.read_exact(&mut len).await.unwrap();
            let mut payload = vec![0u8; u32::from_be_bytes(len) as usize];
            stream.read_exact(&mut payload).await.unwrap();
            stream.write_all(&ok).await.unwrap();
        }
    });
    let mut fake_client = Client::connect_addr(addr, "gateway-token").await.unwrap();
    let mut gateway =
        Gateway::new(gateway_state(dir.path()), "UOWNER".into(), "CCTRL".into()).unwrap();
    gateway
        .bind_channel("CCHAN1".into(), "any@host-a".into())
        .unwrap();
    assert_eq!(
        gateway
            .inbound_bot(
                &mut fake_client,
                bot_event("CCHAN1", 3, "UASSIST99", "assistant", "hello"),
            )
            .await
            .unwrap(),
        Some(Tagged {
            user_id: "UASSIST99".into(),
            text: "the message could not be delivered".into(),
        })
    );
    server.await.unwrap();
}
