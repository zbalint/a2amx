use a2amx::chat::ChatProvider;
use a2amx::config::AllowedBot;
use a2amx::gateway::Event;
use a2amx::slack::{Slack, SlackError};
use serde_json::{Value, json};

use super::watch::{
    AckingServer, acking_server, auth_ok, message_envelope, next_event, open_ok, watch_config,
};
use crate::common::fake_discord::{HttpFake, HttpReply, http_fake};
use crate::{field, single_request_fields, slack_for_http};

fn slack_with_bots(api_base: &str, allowed: &[(&str, &str)]) -> Slack {
    let mut config = watch_config(api_base);
    config.allowed_bots = allowed
        .iter()
        .map(|&(name, user_id)| AllowedBot {
            name: name.into(),
            user_id: user_id.into(),
        })
        .collect();
    Slack::new(config)
}

struct Actor {
    user_id: &'static str,
    bot_id: Option<&'static str>,
}

impl Actor {
    const fn human(user_id: &'static str) -> Self {
        Self {
            user_id,
            bot_id: None,
        }
    }

    const fn bot(user_id: &'static str, bot_id: &'static str) -> Self {
        Self {
            user_id,
            bot_id: Some(bot_id),
        }
    }

    fn say(&self, id: &str, text: &str, ts: &str) -> Value {
        let mut envelope = message_envelope(id, text, ts);
        envelope["payload"]["event"]["user"] = json!(self.user_id);
        if let Some(bot_id) = self.bot_id {
            envelope["payload"]["event"]["bot_id"] = json!(bot_id);
        }
        envelope
    }
}

/// Keeps the fake HTTP and Socket Mode servers alive for as long as the watch runs.
///
/// Fields are declared in drop order: the watch stops first, then the HTTP fake, then the server.
struct BotWatch {
    watch: a2amx::slack::Watch,
    _http: HttpFake,
    server: AckingServer,
}

async fn bot_watch(envelopes: Vec<Value>, allowed: &[(&str, &str)]) -> BotWatch {
    let server = acking_server(envelopes).await;
    let http = http_fake(vec![auth_ok(), open_ok(server.ws_url())]);
    let watch = slack_with_bots(&http.base, allowed).watch();
    BotWatch {
        watch,
        _http: http,
        server,
    }
}

async fn assert_acked(server: &AckingServer, ids: &[&str]) {
    server.wait_for_acks(ids.len()).await;
    let expected: Vec<Value> = ids.iter().map(|id| json!({"envelope_id": id})).collect();
    assert_eq!(server.acks(), expected);
}

// The dropped envelope must carry id "e1"; the sentinel uses "e2".
async fn assert_dropped_before_sentinel(
    dropped: Value,
    sentinel_ts: &str,
    allowed: &[(&str, &str)],
) {
    let human = Actor::human("UHUMAN123");
    let mut fx = bot_watch(
        vec![dropped, human.say("e2", "sentinel", sentinel_ts)],
        allowed,
    )
    .await;
    let event = next_event(&mut fx.watch).await;
    assert_eq!(event.text, "sentinel");
    assert_eq!(event.bot, None);
    assert_acked(&fx.server, &["e1", "e2"]).await;
}

#[tokio::test]
async fn mention_rule_drops_messages_tagging_only_others() {
    let human = Actor::human("UHUMAN123");
    let cases = [
        ("e1", "<@UASSIST99> hey", "1700000000.000001"),
        ("e2", "<@UBOT12345> <@UASSIST99> hey", "1700000000.000002"),
        ("e3", "hey <@UBOT12345>", "1700000000.000003"),
        ("e4", "no mention", "1700000000.000004"),
        ("e5", "<!channel> hi", "1700000000.000005"),
        ("e6", "<#C12345678|chan> hi", "1700000000.000006"),
        ("e7", "<@UBOT12345|a2amx> x", "1700000000.000007"),
    ];
    let envelopes = cases
        .iter()
        .map(|&(id, text, ts)| human.say(id, text, ts))
        .collect();
    let mut fx = bot_watch(envelopes, &[]).await;

    let expected = [
        "<@UBOT12345> <@UASSIST99> hey",
        "hey <@UBOT12345>",
        "no mention",
        "<!channel> hi",
        "<#C12345678|chan> hi",
        "<@UBOT12345|a2amx> x",
    ];
    for text in expected {
        let event = next_event(&mut fx.watch).await;
        assert_eq!(event.text, text);
        assert_eq!(event.bot, None);
    }
    assert_acked(&fx.server, &["e1", "e2", "e3", "e4", "e5", "e6", "e7"]).await;
}

#[tokio::test]
async fn unlisted_bot_is_dropped_when_only_another_bot_is_allowed() {
    let unlisted = Actor::bot("UOTHER999", "B999");
    assert_dropped_before_sentinel(
        unlisted.say("e1", "from unlisted bot", "1700000001.000001"),
        "1700000001.000002",
        &[("assistant", "UASSIST99")],
    )
    .await;
}

#[tokio::test]
async fn allowlisted_bot_sets_bot_name_and_human_event_stays_human() {
    let assistant = Actor::bot("UASSIST99", "BASSIST99");
    let without_bot_id = Actor::human("UASSIST99");
    let mut fx = bot_watch(
        vec![
            assistant.say("e1", "hello session", "1700000002.000001"),
            without_bot_id.say("e2", "without bot_id", "1700000002.000002"),
        ],
        &[("assistant", "UASSIST99")],
    )
    .await;

    let bot_event = next_event(&mut fx.watch).await;
    assert_eq!(
        bot_event,
        Event {
            channel: "C12345678".into(),
            message_id: 1_700_000_002_000_001,
            author: "UASSIST99".into(),
            text: "hello session".into(),
            bot: Some("assistant".into()),
        }
    );

    let human_event = next_event(&mut fx.watch).await;
    assert_eq!(human_event.bot, None);
    assert_acked(&fx.server, &["e1", "e2"]).await;
}

#[tokio::test]
async fn own_user_id_is_dropped_even_when_listed_in_allowed_bots() {
    let self_bot = Actor::bot("UBOT12345", "BSELF123");
    assert_dropped_before_sentinel(
        self_bot.say("e1", "self echo", "1700000003.000001"),
        "1700000003.000002",
        &[("self-bot", "UBOT12345")],
    )
    .await;
}

#[tokio::test]
async fn send_tagged_rejects_empty_and_invalid_user_ids() {
    let fake_http = http_fake(vec![]);
    let slack = slack_for_http(&fake_http);

    for recipients in [
        vec!["bad-id".into()],
        vec![],
        vec!["UOWNER123".into(), "bad-id".into()],
    ] {
        assert_eq!(
            slack.send_tagged("C12345678", &recipients, "hello").await,
            Err(SlackError::Invalid("user_id"))
        );
    }
    assert!(fake_http.requests.lock().unwrap().is_empty());
}

#[tokio::test]
async fn send_tagged_formats_mentions_in_order_and_escapes_body() {
    let cases: [(&[&str], &str, &str); 2] = [
        (
            &["UASSIST99"],
            "hi <@UOTHER111> <!channel> & more",
            "<@UASSIST99> hi &lt;@UOTHER111&gt; &lt;!channel&gt; &amp; more",
        ),
        (
            &["UOWNER123", "UASSIST99"],
            "hi <@UOTHER111> & more",
            "<@UOWNER123> <@UASSIST99> hi &lt;@UOTHER111&gt; &amp; more",
        ),
    ];
    for (recipients, body, expected_text) in cases {
        let fake_http = http_fake(vec![HttpReply::json(200, json!({"ok": true}))]);
        let slack = slack_for_http(&fake_http);
        let ids: Vec<String> = recipients.iter().map(|&id| id.into()).collect();
        ChatProvider::send_tagged(&slack, &"C12345678".into(), &ids, body)
            .await
            .unwrap();
        let fields = single_request_fields(&fake_http);
        assert_eq!(field(&fields, "channel"), Some("C12345678"));
        assert_eq!(field(&fields, "text"), Some(expected_text));
    }
}

#[tokio::test]
async fn human_escaped_mention_is_delivered_with_unescaped_text() {
    let human = Actor::human("UHUMAN123");
    let mut fx = bot_watch(
        vec![human.say("e1", "&lt;@UASSIST99&gt; hello", "1700000004.000001")],
        &[],
    )
    .await;
    let event = next_event(&mut fx.watch).await;
    assert_eq!(event.text, "<@UASSIST99> hello");
    assert_eq!(event.bot, None);
    assert_acked(&fx.server, &["e1"]).await;
}

#[tokio::test]
async fn bot_raw_mention_of_other_user_is_dropped() {
    let assistant = Actor::bot("UASSIST99", "BASSIST99");
    let mut fx = bot_watch(
        vec![
            assistant.say("e1", "<@UOTHER111> hello", "1700000005.000001"),
            assistant.say("e2", "for everyone", "1700000005.000002"),
        ],
        &[("assistant", "UASSIST99")],
    )
    .await;
    let event = next_event(&mut fx.watch).await;
    assert_eq!(event.text, "for everyone");
    assert_eq!(event.bot.as_deref(), Some("assistant"));
    assert_acked(&fx.server, &["e1", "e2"]).await;
}
