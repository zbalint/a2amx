#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use a2amx::client::Client;
use a2amx::daemon::Daemon;
use a2amx::gateway::{Event, Gateway, Tagged, UNREACHABLE_LINE};
use a2amx::messaging::{Limits, RemoteMode};
use a2amx::wire::{self, Request, Response};
use common::{
    create_confined_with_team, gateway as gateway_client, issue_and_redeem, issue_code,
    start_confined_daemon_with_limits, team_scope,
};
use tempfile::TempDir;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

const NOT_LINKED: &str = "that channel is not linked to a running agent";
const LIMIT_REACHED: &str = "not delivered: bot message limit reached, wait before sending more";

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

fn tagged(user_id: &str, text: &str) -> Option<Tagged> {
    Some(Tagged {
        user_id: user_id.into(),
        text: text.into(),
    })
}

struct Stack {
    fixture: TempDir,
    admin: Client,
    daemon: Daemon,
    dir: TempDir,
}

impl Stack {
    async fn start(limits: Limits) -> Option<Self> {
        let (dir, daemon) = start_confined_daemon_with_limits(limits).await?;
        let admin = Client::connect(dir.path()).await.unwrap();
        let fixture = tempfile::tempdir().unwrap();
        Some(Self {
            fixture,
            admin,
            daemon,
            dir,
        })
    }

    async fn agent(&mut self, name: &str, team: &str) {
        create_confined_with_team(
            &mut self.admin,
            self.fixture.path(),
            name,
            Some(RemoteMode::Both),
            Some(team_scope(team)),
        )
        .await;
    }

    async fn client(&self) -> Client {
        gateway_client(self.dir.path(), self.daemon.addrs()[0]).await
    }

    async fn pair(&mut self, team: &str) -> Client {
        let mut client = self.client().await;
        issue_and_redeem(&mut self.admin, &mut client, team).await;
        client
    }

    fn gateway(&self) -> Gateway {
        Gateway::new(
            gateway_state(self.dir.path()),
            "UOWNER".into(),
            "CCTRL".into(),
        )
        .unwrap()
    }

    async fn shutdown(self) {
        self.daemon.shutdown().await.unwrap();
    }
}

struct Conversation {
    gateway: Gateway,
    daemon: Client,
}

impl Conversation {
    async fn say_bot(&mut self, event: Event) -> Option<Tagged> {
        self.gateway
            .inbound_bot(&mut self.daemon, event)
            .await
            .unwrap()
    }

    async fn say(&mut self, event: Event) -> Option<String> {
        self.gateway.inbound(&mut self.daemon, event).await.unwrap()
    }
}

async fn paired_conversation(
    stack: &mut Stack,
    name: &str,
    team: &str,
    notice: Option<Duration>,
) -> Conversation {
    stack.agent(name, team).await;
    let daemon = stack.pair(team).await;
    let mut gateway = stack.gateway();
    if let Some(interval) = notice {
        gateway = gateway.with_notice_interval(interval);
    }
    gateway
        .bind_channel("CCHAN1".into(), format!("{name}@host-a"))
        .unwrap();
    Conversation { gateway, daemon }
}

#[tokio::test]
async fn bot_event_in_control_channel_is_dropped_and_does_not_redeem_code_or_notify() {
    let Some(mut stack) = Stack::start(Limits::default()).await else {
        return;
    };
    stack.agent("ctrl-bot-agent", "ctrl-bot-team").await;
    let code = issue_code(&mut stack.admin, "ctrl-bot-team").await;
    let mut convo = Conversation {
        gateway: stack.gateway(),
        daemon: stack.client().await,
    };

    let ev = bot_event("CCTRL", 10, "UASSIST99", "assistant", &code);
    let now = Instant::now();
    assert_eq!(convo.gateway.bot_notice(&ev, UNREACHABLE_LINE, now), None);
    assert_eq!(
        convo
            .gateway
            .bot_notice(&human_event("CCHAN1", 11, "UOWNER", "hi"), "ignored", now),
        None
    );
    assert_eq!(convo.say_bot(ev).await, None);

    // Code was not redeemed by the bot, so the paired owner can still redeem it.
    assert_eq!(
        convo
            .say(human_event("CCTRL", 12, "UOWNER", &code))
            .await
            .as_deref(),
        Some("remote messaging is on")
    );
    stack.shutdown().await;
}

#[tokio::test]
async fn inbound_ignores_bot_events_without_consuming_id_and_redelivery_does_not_spend_window() {
    let limits = Limits {
        bot_inbound_per_minute: 1,
        ..Limits::default()
    };
    let Some(mut stack) = Stack::start(limits).await else {
        return;
    };
    let mut convo =
        paired_conversation(&mut stack, "dedup-bot-agent", "dedup-bot-team", None).await;

    let ev = bot_event("CCHAN1", 100, "UASSIST99", "assistant", "first");
    // Misrouted Gateway::inbound ignores bot event without recording message_id 100.
    assert_eq!(convo.say(ev.clone()).await, None);
    // Real inbound_bot delivers message_id 100 once.
    assert_eq!(convo.say_bot(ev.clone()).await, None);
    // Redelivered message_id 100 is dropped before hitting daemon rate limit.
    assert_eq!(convo.say_bot(ev).await, None);

    // Human event still works via Gateway::inbound.
    assert_eq!(
        convo
            .say(human_event("CCHAN1", 101, "UOWNER", "from human"))
            .await,
        None
    );

    let Response::Messages { messages } = stack
        .admin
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
    stack.shutdown().await;
}

#[tokio::test]
async fn bot_unbound_channel_lines_are_tagged_per_channel() {
    let Some(stack) = Stack::start(Limits::default()).await else {
        return;
    };
    let mut convo = Conversation {
        gateway: stack
            .gateway()
            .with_notice_interval(Duration::from_millis(500)),
        daemon: stack.client().await,
    };

    assert_eq!(
        convo
            .say_bot(bot_event("CUNBOUND", 1, "UASSIST99", "assistant", "hello"))
            .await,
        tagged("UASSIST99", NOT_LINKED)
    );
    assert_eq!(
        convo
            .say_bot(bot_event(
                "CUNBOUND2",
                7,
                "UASSIST99",
                "assistant",
                "elsewhere"
            ))
            .await,
        tagged("UASSIST99", NOT_LINKED)
    );
    stack.shutdown().await;
}

#[tokio::test]
async fn bot_rate_refusals_are_tagged_once_per_interval_per_bot() {
    let limits = Limits {
        bot_inbound_per_minute: 1,
        ..Limits::default()
    };
    let Some(mut stack) = Stack::start(limits).await else {
        return;
    };
    let mut convo = paired_conversation(
        &mut stack,
        "limit-bot-agent",
        "limit-bot-team",
        Some(Duration::from_millis(500)),
    )
    .await;

    // Bound channel: first accepted, second refused & tagged, third suppressed by interval.
    assert_eq!(
        convo
            .say_bot(bot_event("CCHAN1", 2, "UASSIST99", "assistant", "one"))
            .await,
        None
    );
    assert_eq!(
        convo
            .say_bot(bot_event("CCHAN1", 3, "UASSIST99", "assistant", "two"))
            .await,
        tagged("UASSIST99", LIMIT_REACHED)
    );
    assert_eq!(
        convo
            .say_bot(bot_event("CCHAN1", 4, "UASSIST99", "assistant", "three"))
            .await,
        None
    );

    // Another bot in CCHAN1 gets its own notice window.
    assert_eq!(
        convo
            .say_bot(bot_event("CCHAN1", 5, "UOTHER111", "other", "from other"))
            .await,
        None
    );
    assert_eq!(
        convo
            .say_bot(bot_event("CCHAN1", 6, "UOTHER111", "other", "other 2"))
            .await,
        tagged("UOTHER111", LIMIT_REACHED)
    );

    // After the notice interval, CCHAN1 posts again for assistant.
    tokio::time::sleep(Duration::from_millis(520)).await;
    assert_eq!(
        convo
            .say_bot(bot_event("CCHAN1", 8, "UASSIST99", "assistant", "four"))
            .await,
        tagged("UASSIST99", LIMIT_REACHED)
    );

    // Gateway itself does not filter mentions, so a Discord-wired gateway still delivers them.
    assert_eq!(
        convo
            .say(human_event("CCHAN1", 9, "UOWNER", "<@999999999> hey"))
            .await,
        None
    );
    stack.shutdown().await;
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
        tagged("UASSIST99", "first")
    );
    assert_eq!(
        gateway.bot_notice(&ev, "at 599s", t0 + Duration::from_secs(599)),
        None
    );
    assert_eq!(
        gateway.bot_notice(&ev, "at 601s", t0 + Duration::from_secs(601)),
        tagged("UASSIST99", "at 601s")
    );
}

#[tokio::test]
async fn bot_non_rate_refusals_use_exact_lines() {
    let Some(mut stack) = Stack::start(Limits::default()).await else {
        return;
    };
    stack.agent("no-lease-bot", "no-lease-bot-team").await;
    let mut gateway = stack.gateway().with_notice_interval(Duration::ZERO);
    gateway
        .bind_channel("CMISSING".into(), "missing-agent@host-a".into())
        .unwrap();
    gateway
        .bind_channel("CNOLEASE".into(), "no-lease-bot@host-a".into())
        .unwrap();
    let mut convo = Conversation {
        gateway,
        daemon: stack.client().await,
    };

    assert_eq!(
        convo
            .say_bot(bot_event("CMISSING", 1, "UASSIST99", "assistant", "hello"))
            .await,
        tagged("UASSIST99", "that agent is not running")
    );
    assert_eq!(
        convo
            .say_bot(bot_event("CNOLEASE", 2, "UASSIST99", "assistant", "hello"))
            .await,
        tagged("UASSIST99", "that agent is not taking messages from you")
    );
    stack.shutdown().await;
}

#[tokio::test]
async fn bot_unexpected_response_uses_the_fallback_line() {
    let dir = tempfile::tempdir().unwrap();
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
    let fake_client = Client::connect_addr(addr, "gateway-token").await.unwrap();
    let mut gateway =
        Gateway::new(gateway_state(dir.path()), "UOWNER".into(), "CCTRL".into()).unwrap();
    gateway
        .bind_channel("CCHAN1".into(), "any@host-a".into())
        .unwrap();
    let mut convo = Conversation {
        gateway,
        daemon: fake_client,
    };
    assert_eq!(
        convo
            .say_bot(bot_event("CCHAN1", 3, "UASSIST99", "assistant", "hello"))
            .await,
        tagged("UASSIST99", "the message could not be delivered")
    );
    server.await.unwrap();
}
