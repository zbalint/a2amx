#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use a2amx::client::{AttachMode, Client};
use a2amx::daemon::Daemon;
use a2amx::emulator::Size;
use a2amx::gateway::{Gateway, MAX_CHAT_CHARS, Next, Outbound};
use a2amx::harness::Harness;
use a2amx::messaging::{HUMAN_SESSION, HUMAN_SUBJECT, RemoteMode};
use a2amx::wire::{Request, Response};
use common::{
    create_confined_with_token, gateway as gateway_client, issue_and_redeem, start_confined_daemon,
    team_scope,
};
use tempfile::TempDir;

struct Stack {
    fixture: TempDir,
    admin: Client,
    daemon: Daemon,
    dir: TempDir,
}

impl Stack {
    async fn start() -> Option<Self> {
        let (dir, daemon) = start_confined_daemon().await?;
        let admin = Client::connect(dir.path()).await.unwrap();
        let fixture = tempfile::tempdir().unwrap();
        Some(Self {
            fixture,
            admin,
            daemon,
            dir,
        })
    }

    async fn agent(&mut self, name: &str, mode: RemoteMode, team: &str) -> (String, Client) {
        let (session_id, token) = create_confined_with_token(
            &mut self.admin,
            self.fixture.path(),
            name,
            Some(mode),
            Some(team_scope(team)),
            Harness::Generic,
            None,
        )
        .await;
        let sender = Client::connect_addr(self.daemon.addrs()[0], token.trim())
            .await
            .unwrap();
        (session_id, sender)
    }

    async fn pair(&mut self, team: &str) -> Client {
        let mut daemon_gateway = gateway_client(self.dir.path(), self.daemon.addrs()[0]).await;
        issue_and_redeem(&mut self.admin, &mut daemon_gateway, team).await;
        daemon_gateway
    }

    fn gateway(&self) -> Gateway {
        Gateway::new(
            self.dir.path().join("gateway-seen.json"),
            "UOWNER".into(),
            "CCTRL".into(),
        )
        .unwrap()
    }

    async fn shutdown(self) {
        self.daemon.shutdown().await.unwrap();
    }
}

async fn send_to_human(sender: &mut Client, to: &str, message: &str) -> String {
    let Response::Accepted { id, .. } = sender
        .request(Request::SendMessage {
            to: to.into(),
            subject: HUMAN_SUBJECT.into(),
            message: message.into(),
        })
        .await
        .unwrap()
    else {
        panic!("expected Accepted");
    };
    id
}

async fn expect_sent(gateway: &mut Gateway, daemon: &mut Client, expected: &Outbound) {
    assert_eq!(
        gateway.outbound(daemon).await.unwrap(),
        Next::Send(expected.clone())
    );
    gateway
        .outbound_done(daemon, &expected.id, true)
        .await
        .unwrap();
}

struct AwayFixture {
    session: String,
    sender: Client,
    daemon: Client,
    gateway: Gateway,
}

async fn away_fixture(stack: &mut Stack) -> AwayFixture {
    let (session, sender) = stack
        .agent("gw-away-agent", RemoteMode::Both, "gw-away-team")
        .await;
    let daemon = stack.pair("gw-away-team").await;
    let mut gateway = stack
        .gateway()
        .with_allowed_bots([
            ("majel".into(), "UBOT1".into()),
            ("other".into(), "UBOT2".into()),
        ])
        .with_away_tags(true, ["UBOT2".into(), "UBOT1".into()]);
    gateway
        .bind_channel("CCHAN1".into(), "gw-away-agent@host-a".into())
        .unwrap();
    AwayFixture {
        session,
        sender,
        daemon,
        gateway,
    }
}

#[tokio::test]
async fn gateway_outbound_tags_owner_then_away_bots_in_config_order_while_away() {
    let Some(mut stack) = Stack::start().await else {
        return;
    };
    let mut fx = away_fixture(&mut stack).await;

    let id = send_to_human(&mut fx.sender, HUMAN_SESSION, "while away").await;
    expect_sent(
        &mut fx.gateway,
        &mut fx.daemon,
        &Outbound {
            id,
            channel: "CCHAN1".into(),
            pieces: vec!["while away".into()],
            tags: vec!["UOWNER".into(), "UBOT2".into(), "UBOT1".into()],
        },
    )
    .await;

    stack.shutdown().await;
}

#[tokio::test]
async fn gateway_outbound_has_no_tags_while_the_agent_is_attached() {
    let Some(mut stack) = Stack::start().await else {
        return;
    };
    let mut fx = away_fixture(&mut stack).await;

    let attachment = Client::connect(stack.dir.path())
        .await
        .unwrap()
        .attach(
            &fx.session,
            false,
            Size { cols: 80, rows: 24 },
            AttachMode::Plain,
        )
        .await
        .unwrap();
    let id = send_to_human(&mut fx.sender, HUMAN_SESSION, "while present").await;
    expect_sent(
        &mut fx.gateway,
        &mut fx.daemon,
        &Outbound {
            id,
            channel: "CCHAN1".into(),
            pieces: vec!["while present".into()],
            tags: Vec::new(),
        },
    )
    .await;
    drop(attachment);

    stack.shutdown().await;
}

#[tokio::test]
async fn gateway_outbound_has_no_tags_when_the_feature_is_off() {
    let Some(mut stack) = Stack::start().await else {
        return;
    };
    let (_session, mut sender) = stack
        .agent("gw-off-agent", RemoteMode::Both, "gw-away-team")
        .await;
    let mut daemon = stack.pair("gw-away-team").await;
    let mut gateway = stack.gateway().with_away_tags(false, ["UBOT1".into()]);
    gateway
        .bind_channel("CCHAN2".into(), "gw-off-agent@host-a".into())
        .unwrap();

    let id = send_to_human(&mut sender, HUMAN_SESSION, "feature off").await;
    expect_sent(
        &mut gateway,
        &mut daemon,
        &Outbound {
            id,
            channel: "CCHAN2".into(),
            pieces: vec!["feature off".into()],
            tags: Vec::new(),
        },
    )
    .await;

    stack.shutdown().await;
}

#[tokio::test]
async fn gateway_outbound_send_only_sender_gets_owner_tag_and_no_bot_tag() {
    let Some(mut stack) = Stack::start().await else {
        return;
    };
    let (_session, mut sender) = stack
        .agent("gw-sendonly-agent", RemoteMode::Send, "gw-sendonly-team")
        .await;
    let mut daemon = stack.pair("gw-sendonly-team").await;
    let mut gateway = stack
        .gateway()
        .with_allowed_bots([("majel".into(), "UBOT1".into())])
        .with_away_tags(true, ["UBOT1".into()]);
    gateway
        .bind_channel("CCHAN1".into(), "gw-sendonly-agent@host-a".into())
        .unwrap();

    let id = send_to_human(&mut sender, HUMAN_SESSION, "from send-only").await;
    expect_sent(
        &mut gateway,
        &mut daemon,
        &Outbound {
            id,
            channel: "CCHAN1".into(),
            pieces: vec!["from send-only".into()],
            tags: vec!["UOWNER".into()],
        },
    )
    .await;

    stack.shutdown().await;
}

#[tokio::test]
async fn gateway_outbound_bot_reply_gets_no_away_tags() {
    let Some(mut stack) = Stack::start().await else {
        return;
    };
    let (_session, mut sender) = stack
        .agent(
            "gw-bot-noaway-agent",
            RemoteMode::Both,
            "gw-bot-noaway-team",
        )
        .await;
    let mut daemon = stack.pair("gw-bot-noaway-team").await;
    let mut gateway = stack
        .gateway()
        .with_allowed_bots([
            ("majel".into(), "UBOT1".into()),
            ("other".into(), "UBOT2".into()),
        ])
        .with_away_tags(true, ["UBOT2".into()]);
    gateway
        .bind_channel("CCHAN1".into(), "gw-bot-noaway-agent@host-a".into())
        .unwrap();

    let id = send_to_human(&mut sender, "bot:majel", "for majel only").await;
    expect_sent(
        &mut gateway,
        &mut daemon,
        &Outbound {
            id,
            channel: "CCHAN1".into(),
            pieces: vec!["for majel only".into()],
            tags: vec!["UBOT1".into()],
        },
    )
    .await;

    stack.shutdown().await;
}

#[tokio::test]
async fn gateway_outbound_long_owner_message_carries_away_tags_on_every_piece() {
    let Some(mut stack) = Stack::start().await else {
        return;
    };
    let (_session, mut sender) = stack
        .agent("gw-long-away-agent", RemoteMode::Both, "gw-long-away-team")
        .await;
    let mut daemon = stack.pair("gw-long-away-team").await;
    let mut gateway = stack
        .gateway()
        .with_allowed_bots([("majel".into(), "UBOT1".into())])
        .with_away_tags(true, ["UBOT1".into()]);
    gateway
        .bind_channel("CCHAN1".into(), "gw-long-away-agent@host-a".into())
        .unwrap();

    let long_body = format!("{} {}", "alpha ".repeat(400), "omega ".repeat(400));
    let id = send_to_human(&mut sender, HUMAN_SESSION, &long_body).await;
    let Next::Send(outbound) = gateway.outbound(&mut daemon).await.unwrap() else {
        panic!("expected Next::Send");
    };
    assert_eq!(outbound.id, id);
    assert_eq!(outbound.tags, vec!["UOWNER".to_owned(), "UBOT1".to_owned()]);
    assert!(outbound.pieces.len() >= 2);
    for piece in &outbound.pieces {
        assert!(piece.chars().count() <= MAX_CHAT_CHARS);
    }

    stack.shutdown().await;
}
