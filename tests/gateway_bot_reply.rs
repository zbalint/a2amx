#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use a2amx::client::Client;
use a2amx::gateway::{Gateway, MAX_CHAT_CHARS, Next, Outbound};
use a2amx::messaging::{HUMAN_SESSION, HUMAN_SUBJECT, RemoteMode};
use a2amx::wire::{self, HumanOutboundMessage, Request, Response};
use common::gateway_stack::Stack;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

struct BotReply {
    daemon: Client,
    gateway: Gateway,
    sender: Client,
}

async fn bot_reply(stack: &mut Stack, allowed: &[(&str, &str)]) -> BotReply {
    let (_session, sender) = stack
        .agent("gw-bot-agent", RemoteMode::Both, "gw-bot-team")
        .await;
    let daemon = stack.pair("gw-bot-team").await;
    let gateway = stack.gateway().with_allowed_bots(
        allowed
            .iter()
            .map(|(bot, id)| ((*bot).into(), (*id).into())),
    );
    BotReply {
        daemon,
        gateway,
        sender,
    }
}

impl BotReply {
    fn bind(&mut self) {
        self.gateway
            .bind_channel("CCHAN1".into(), "gw-bot-agent@host-a".into())
            .unwrap();
    }

    async fn send(&mut self, to: &str, subject: &str, message: &str) -> String {
        match self
            .sender
            .request(Request::SendMessage {
                to: to.into(),
                subject: subject.into(),
                message: message.into(),
            })
            .await
            .unwrap()
        {
            Response::Accepted { id, .. } => id,
            other => panic!("unexpected send response: {other:?}"),
        }
    }

    async fn expect_sent(&mut self, expected: &Outbound) {
        assert_eq!(
            self.gateway.outbound(&mut self.daemon).await.unwrap(),
            Next::Send(expected.clone())
        );
        self.gateway
            .outbound_done(&mut self.daemon, &expected.id, true)
            .await
            .unwrap();
    }
}

#[tokio::test]
async fn gateway_outbound_tags_allowlisted_bot_reply_and_leaves_human_untagged() {
    let Some(mut stack) = Stack::start().await else {
        return;
    };
    let mut fx = bot_reply(&mut stack, &[("majel", "UBOT1")]).await;
    fx.bind();

    let bot_msg_id = fx.send("bot:majel", "reply", "for majel").await;
    fx.expect_sent(&Outbound {
        id: bot_msg_id,
        channel: "CCHAN1".into(),
        pieces: vec!["**reply**\nfor majel".into()],
        tags: vec!["UBOT1".into()],
    })
    .await;

    let human_msg_id = fx.send(HUMAN_SESSION, HUMAN_SUBJECT, "for owner").await;
    fx.expect_sent(&Outbound {
        id: human_msg_id,
        channel: "CCHAN1".into(),
        pieces: vec!["for owner".into()],
        tags: Vec::new(),
    })
    .await;

    stack.shutdown().await;
}

#[tokio::test]
async fn gateway_outbound_drops_unknown_bot_with_sent_false() {
    let Some(mut stack) = Stack::start().await else {
        return;
    };
    // No channel bound yet: unknown bot must be dropped with sent = false without NeedChannel.
    let mut fx = bot_reply(&mut stack, &[("majel", "UBOT1")]).await;

    let id = fx.send("bot:other", "reply", "who?").await;
    assert_eq!(
        fx.gateway.outbound(&mut fx.daemon).await.unwrap(),
        Next::Idle
    );
    assert!(matches!(
        fx.sender.request(Request::MessageStatus { id }).await.unwrap(),
        Response::Status { message }
            if message.state == "undeliverable"
                && message.detail.as_deref() == Some("the gateway could not send it")
    ));

    stack.shutdown().await;
}

#[tokio::test]
async fn gateway_outbound_splits_long_bot_reply_within_chat_limit_with_tag() {
    let Some(mut stack) = Stack::start().await else {
        return;
    };
    let mut fx = bot_reply(&mut stack, &[("majel", "UBOT1")]).await;
    fx.bind();

    let long_body = format!("{} {}", "alpha ".repeat(400), "omega ".repeat(400));
    let id = fx.send("bot:majel", HUMAN_SUBJECT, &long_body).await;
    let Next::Send(outbound) = fx.gateway.outbound(&mut fx.daemon).await.unwrap() else {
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

    stack.shutdown().await;
}

#[tokio::test]
async fn gateway_outbound_tags_each_allowlisted_bot_with_its_own_user_id() {
    let Some(mut stack) = Stack::start().await else {
        return;
    };
    let mut fx = bot_reply(&mut stack, &[("majel", "UBOT1"), ("other", "UBOT2")]).await;
    fx.bind();

    for (to, body, expected_tag) in [
        ("bot:other", "for other", "UBOT2"),
        ("bot:majel", "for majel", "UBOT1"),
    ] {
        let msg_id = fx.send(to, HUMAN_SUBJECT, body).await;
        fx.expect_sent(&Outbound {
            id: msg_id,
            channel: "CCHAN1".into(),
            pieces: vec![body.into()],
            tags: vec![expected_tag.into()],
        })
        .await;
    }

    stack.shutdown().await;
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
