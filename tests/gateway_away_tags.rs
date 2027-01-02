#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use a2amx::client::{AttachMode, AttachOptions, Client};
use a2amx::emulator::Size;
use a2amx::gateway::{Gateway, MAX_CHAT_CHARS, Next, Outbound};
use a2amx::messaging::{HUMAN_SESSION, HUMAN_SUBJECT, RemoteMode};
use a2amx::wire::{Request, Response};
use common::gateway_stack::Stack;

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

struct AwayFixture {
    session: String,
    sender: Client,
    daemon: Client,
    gateway: Gateway,
    channel: &'static str,
}

impl AwayFixture {
    async fn expect_relayed(&mut self, to: &str, message: &str, tags: &[&str]) {
        let id = send_to_human(&mut self.sender, to, message).await;
        assert_eq!(
            self.gateway.outbound(&mut self.daemon).await.unwrap(),
            Next::Send(Outbound {
                id: id.clone(),
                channel: self.channel.into(),
                pieces: vec![message.into()],
                tags: tags.iter().map(|tag| (*tag).to_owned()).collect(),
            })
        );
        self.gateway
            .outbound_done(&mut self.daemon, &id, true)
            .await
            .unwrap();
    }
}

async fn away_fixture(
    stack: &mut Stack,
    mode: RemoteMode,
    channel: &'static str,
    mut gateway: Gateway,
) -> AwayFixture {
    let (session, sender) = stack.agent("gw-away-agent", mode, "gw-away-team").await;
    let daemon = stack.pair("gw-away-team").await;
    gateway
        .bind_channel(channel.into(), "gw-away-agent@host-a".into())
        .unwrap();
    AwayFixture {
        session,
        sender,
        daemon,
        gateway,
        channel,
    }
}

fn two_bot_gateway(stack: &Stack) -> Gateway {
    stack
        .gateway()
        .with_allowed_bots([
            ("majel".into(), "UBOT1".into()),
            ("other".into(), "UBOT2".into()),
        ])
        .with_away_tags(true, ["UBOT2".into(), "UBOT1".into()])
}

fn one_bot_gateway(stack: &Stack) -> Gateway {
    stack
        .gateway()
        .with_allowed_bots([("majel".into(), "UBOT1".into())])
        .with_away_tags(true, ["UBOT1".into()])
}

#[tokio::test]
async fn gateway_outbound_tags_owner_then_away_bots_in_config_order_while_away() {
    let Some(mut stack) = Stack::start().await else {
        return;
    };
    let gateway = two_bot_gateway(&stack);
    let mut fx = away_fixture(&mut stack, RemoteMode::Both, "CCHAN1", gateway).await;

    fx.expect_relayed(HUMAN_SESSION, "while away", &["UOWNER", "UBOT2", "UBOT1"])
        .await;

    stack.shutdown().await;
}

#[tokio::test]
async fn gateway_outbound_has_no_tags_while_the_agent_is_attached() {
    let Some(mut stack) = Stack::start().await else {
        return;
    };
    let gateway = two_bot_gateway(&stack);
    let mut fx = away_fixture(&mut stack, RemoteMode::Both, "CCHAN1", gateway).await;

    let attachment = Client::connect(stack.dir.path())
        .await
        .unwrap()
        .attach(
            &fx.session,
            AttachOptions::new(Size { cols: 80, rows: 24 }, AttachMode::Plain),
        )
        .await
        .unwrap();
    fx.expect_relayed(HUMAN_SESSION, "while present", &[]).await;
    drop(attachment);

    stack.shutdown().await;
}

#[tokio::test]
async fn gateway_outbound_has_no_tags_when_the_feature_is_off() {
    let Some(mut stack) = Stack::start().await else {
        return;
    };
    let gateway = stack.gateway().with_away_tags(false, ["UBOT1".into()]);
    let mut fx = away_fixture(&mut stack, RemoteMode::Both, "CCHAN2", gateway).await;

    fx.expect_relayed(HUMAN_SESSION, "feature off", &[]).await;

    stack.shutdown().await;
}

#[tokio::test]
async fn gateway_outbound_send_only_sender_gets_owner_tag_and_no_bot_tag() {
    let Some(mut stack) = Stack::start().await else {
        return;
    };
    let gateway = one_bot_gateway(&stack);
    let mut fx = away_fixture(&mut stack, RemoteMode::Send, "CCHAN1", gateway).await;

    fx.expect_relayed(HUMAN_SESSION, "from send-only", &["UOWNER"])
        .await;

    stack.shutdown().await;
}

#[tokio::test]
async fn gateway_outbound_bot_reply_gets_no_away_tags() {
    let Some(mut stack) = Stack::start().await else {
        return;
    };
    let gateway = stack
        .gateway()
        .with_allowed_bots([
            ("majel".into(), "UBOT1".into()),
            ("other".into(), "UBOT2".into()),
        ])
        .with_away_tags(true, ["UBOT2".into()]);
    let mut fx = away_fixture(&mut stack, RemoteMode::Both, "CCHAN1", gateway).await;

    fx.expect_relayed("bot:majel", "for majel only", &["UBOT1"])
        .await;

    stack.shutdown().await;
}

#[tokio::test]
async fn gateway_outbound_long_owner_message_carries_away_tags_on_every_piece() {
    let Some(mut stack) = Stack::start().await else {
        return;
    };
    let gateway = one_bot_gateway(&stack);
    let mut fx = away_fixture(&mut stack, RemoteMode::Both, "CCHAN1", gateway).await;

    let long_body = format!("{} {}", "alpha ".repeat(400), "omega ".repeat(400));
    let id = send_to_human(&mut fx.sender, HUMAN_SESSION, &long_body).await;
    let Next::Send(outbound) = fx.gateway.outbound(&mut fx.daemon).await.unwrap() else {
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
