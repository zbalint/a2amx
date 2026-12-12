use std::time::Duration;

use a2amx::gateway::{Event, UNREACHABLE_LINE};
use a2amx::wire::{Request, Response};

use super::bot_reply::BotReplyFixture;
use super::provider_seam::{Call, StubProvider};
use super::{eventually, settled};

const BOT_TOML_FAST_MEMBER_CHECK: &str = "provider = \"slack\"\nworkspace_id = \"T12345678\"\nsync = \"1h\"\nidle = \"1h\"\nmember_check = \"20ms\"\nreconnect = \"50ms\"\n\n[[allowed_bots]]\nname = \"majel\"\nuser_id = \"UBOT12345\"\n";

const BOT_TOML_LONG_TICKS: &str = "provider = \"slack\"\nworkspace_id = \"T12345678\"\nsync = \"1h\"\nidle = \"1h\"\nmember_check = \"1h\"\nreconnect = \"50ms\"\n\n[[allowed_bots]]\nname = \"majel\"\nuser_id = \"UBOT12345\"\n";

// Tokio's interval yields its first tick immediately when `serve` starts, so a
// 1h period only delays the second tick. Settle >= 300 ms while the daemon is
// healthy so both first ticks finish before shutdown and the inbound event is
// the first thing to hit the dead daemon.
const FIRST_TICK_SETTLE: Duration = Duration::from_millis(350);

fn bot_event(channel: &str, message_id: u64) -> Event {
    Event {
        channel: channel.to_owned(),
        message_id,
        author: "UBOT12345".to_owned(),
        text: format!("bot {message_id}"),
        bot: Some("majel".to_owned()),
    }
}

fn human_event(channel: &str, message_id: u64) -> Event {
    Event {
        channel: channel.to_owned(),
        message_id,
        author: "UOWNER123".to_owned(),
        text: format!("human {message_id}"),
        bot: None,
    }
}

async fn wait_for_member_checks(stub: &StubProvider, at_least: usize) {
    eventually(|| async { (stub.member_count_checks() >= at_least).then_some(()) }).await;
}

async fn wait_for_call(stub: &StubProvider, predicate: impl Fn(&Call) -> bool) {
    eventually(|| async { stub.calls().iter().any(&predicate).then_some(()) }).await;
}

async fn wait_for_unreachable_send(stub: &StubProvider, expected_channel: &str) {
    wait_for_call(stub, |call| {
        matches!(
            call,
            Call::Send { channel, text }
                if channel == expected_channel && text == UNREACHABLE_LINE
        )
    })
    .await;
}

async fn wait_for_unreachable_tagged(stub: &StubProvider, expected_channel: &str) {
    wait_for_call(stub, |call| {
        matches!(
            call,
            Call::SendTagged {
                channel,
                user_ids,
                text,
            } if channel == expected_channel
                && *user_ids == ["UBOT12345"]
                && text == UNREACHABLE_LINE
        )
    })
    .await;
}

async fn settle_then_shutdown(daemon: a2amx::daemon::Daemon) {
    tokio::time::sleep(FIRST_TICK_SETTLE).await;
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn a_bot_event_while_paused_is_ignored() {
    let Some(fixture) = BotReplyFixture::start_with_config(
        "paused-bot-team",
        "paused-bot-agent",
        None,
        BOT_TOML_FAST_MEMBER_CHECK,
    )
    .await
    else {
        return;
    };

    let checks_before_pause = fixture.stub.member_count_checks();
    fixture.stub.set_member_count(3);
    wait_for_member_checks(&fixture.stub, checks_before_pause + 2).await;

    let msg = bot_event(&fixture.channel, 1);
    fixture.tx.send(Ok(msg)).await.unwrap();

    let checks_after_event = fixture.stub.member_count_checks();
    wait_for_member_checks(&fixture.stub, checks_after_event + 2).await;

    let reply_calls: Vec<_> = fixture
        .stub
        .calls()
        .into_iter()
        .filter(|call| matches!(call, Call::Send { .. } | Call::SendTagged { .. }))
        .collect();
    assert!(
        reply_calls.is_empty(),
        "paused relay must not post replies: {reply_calls:?}"
    );

    let mut admin = a2amx::client::Client::connect(fixture._home.path())
        .await
        .unwrap();
    let Response::Messages { messages } = admin
        .request(Request::ListMessages {
            session: None,
            state: None,
        })
        .await
        .unwrap()
    else {
        panic!("unexpected response to ListMessages");
    };
    assert!(
        messages.is_empty(),
        "paused relay must not deliver bot event to agent: {messages:?}"
    );

    fixture.stop().await;
}

#[tokio::test]
async fn a_failed_daemon_request_answers_the_paired_human_once() {
    let Some(fixture) = BotReplyFixture::start_with_config(
        "human-fail-team",
        "human-fail-agent",
        None,
        BOT_TOML_LONG_TICKS,
    )
    .await
    else {
        return;
    };

    settle_then_shutdown(fixture.daemon).await;

    let msg = human_event(&fixture.channel, 1);
    fixture.tx.send(Ok(msg)).await.unwrap();
    wait_for_unreachable_send(&fixture.stub, &fixture.channel).await;

    let calls = fixture.stub.calls();
    let send_count = calls
        .iter()
        .filter(|call| matches!(call, Call::Send { .. }))
        .count();
    let tagged_count = calls
        .iter()
        .filter(|call| matches!(call, Call::SendTagged { .. }))
        .count();
    assert_eq!(send_count, 1, "calls: {calls:?}");
    assert_eq!(tagged_count, 0, "calls: {calls:?}");

    let _ = fixture.stop_tx.send(());
    let _ = settled(fixture.task).await;
}

#[tokio::test]
async fn a_failed_daemon_request_posts_one_tagged_notice_to_a_bot() {
    let Some(fixture) = BotReplyFixture::start_with_config(
        "bot-fail-team",
        "bot-fail-agent",
        None,
        BOT_TOML_LONG_TICKS,
    )
    .await
    else {
        return;
    };

    settle_then_shutdown(fixture.daemon).await;

    fixture
        .tx
        .send(Ok(bot_event(&fixture.channel, 1)))
        .await
        .unwrap();
    wait_for_unreachable_tagged(&fixture.stub, &fixture.channel).await;

    // Distinct, higher message_id on the same channel inside the limiter window
    // must be suppressed by the rate limiter rather than dedup.
    fixture
        .tx
        .send(Ok(bot_event(&fixture.channel, 2)))
        .await
        .unwrap();
    // Follow with a paired-human event so observing its reply proves message_id 2
    // was already processed by the watch loop.
    fixture
        .tx
        .send(Ok(human_event(&fixture.channel, 3)))
        .await
        .unwrap();
    wait_for_unreachable_send(&fixture.stub, &fixture.channel).await;

    let calls = fixture.stub.calls();
    let tagged_count = calls
        .iter()
        .filter(|call| matches!(call, Call::SendTagged { .. }))
        .count();
    assert_eq!(tagged_count, 1, "calls: {calls:?}");

    let _ = fixture.stop_tx.send(());
    let _ = settled(fixture.task).await;
}
