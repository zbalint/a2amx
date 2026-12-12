use std::time::Duration;

use a2amx::config::AllowedBot;
use a2amx::gateway::Event;
use a2amx::slack::{Slack, SlackConfig};
use serde_json::{Value, json};
use tokio::time::timeout;

use crate::common::fake_discord::{HttpReply, http_fake, next_json, send_json, ws_fake};
use crate::{field, form_fields, slack_for_http};

fn slack_with_bots(api_base: &str, allowed_bots: Vec<AllowedBot>) -> Slack {
    let mut config = SlackConfig::new(
        "xoxb-test-token".into(),
        "xapp-test-token".into(),
        "T12345678".into(),
    );
    config.api_base = api_base.to_owned();
    config.reconnect_base = Duration::from_millis(10);
    config.reconnect_max = Duration::from_millis(40);
    config.stable_after = Duration::from_secs(30);
    config.ping_every = Duration::from_secs(30);
    config.request_timeout = Duration::from_secs(1);
    config.allowed_bots = allowed_bots;
    Slack::new(config)
}

fn auth_ok() -> HttpReply {
    HttpReply::json(
        200,
        json!({"ok": true, "team_id": "T12345678", "user_id": "UBOT12345"}),
    )
}

fn open_ok(ws_url: &str) -> HttpReply {
    HttpReply::json(200, json!({"ok": true, "url": ws_url}))
}

fn message_envelope(
    envelope_id: &str,
    user: &str,
    channel: &str,
    text: &str,
    ts: &str,
    bot_id: Option<&str>,
) -> Value {
    let mut event = json!({
        "type": "message",
        "channel": channel,
        "user": user,
        "text": text,
        "ts": ts,
        "channel_type": "channel"
    });
    if let Some(bot_id) = bot_id {
        event["bot_id"] = json!(bot_id);
    }
    json!({
        "envelope_id": envelope_id,
        "type": "events_api",
        "accepts_response_payload": false,
        "payload": {
            "type": "event_callback",
            "event": event
        }
    })
}

#[tokio::test]
async fn mention_rule_drops_messages_tagging_only_others() {
    let fake_ws = ws_fake(1, |_, mut socket| async move {
        send_json(&mut socket, json!({"type": "hello"})).await;
        let cases = [
            ("e1", "<@UASSIST99> hey", "1700000000.000001"),
            ("e2", "<@UBOT12345> <@UASSIST99> hey", "1700000000.000002"),
            ("e3", "hey <@UBOT12345>", "1700000000.000003"),
            ("e4", "no mention", "1700000000.000004"),
            ("e5", "<!channel> hi", "1700000000.000005"),
            ("e6", "<#C12345678|chan> hi", "1700000000.000006"),
            ("e7", "<@UBOT12345|a2amx> x", "1700000000.000007"),
        ];
        for (id, text, ts) in cases {
            send_json(
                &mut socket,
                message_envelope(id, "UHUMAN123", "C12345678", text, ts, None),
            )
            .await;
            let ack = next_json(&mut socket).await.unwrap();
            assert_eq!(ack["envelope_id"], id);
        }
    })
    .await;
    let fake_http = http_fake(vec![auth_ok(), open_ok(&fake_ws.url)]);
    let slack = slack_with_bots(&fake_http.base, Vec::new());
    let mut watch = slack.watch();

    let expected = [
        "<@UBOT12345> <@UASSIST99> hey",
        "hey <@UBOT12345>",
        "no mention",
        "<!channel> hi",
        "<#C12345678|chan> hi",
        "<@UBOT12345|a2amx> x",
    ];
    for text in expected {
        let event = timeout(Duration::from_secs(2), watch.recv())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(event.text, text);
        assert_eq!(event.bot, None);
    }
}

#[tokio::test]
async fn unlisted_bot_is_dropped_and_empty_allowlist_drops_all_bots() {
    let fake_ws = ws_fake(1, |_, mut socket| async move {
        send_json(&mut socket, json!({"type": "hello"})).await;
        send_json(
            &mut socket,
            message_envelope(
                "e1",
                "UOTHER999",
                "C12345678",
                "from unlisted bot",
                "1700000001.000001",
                Some("B999"),
            ),
        )
        .await;
        assert_eq!(next_json(&mut socket).await.unwrap()["envelope_id"], "e1");
        send_json(
            &mut socket,
            message_envelope(
                "e2",
                "UHUMAN123",
                "C12345678",
                "sentinel",
                "1700000001.000002",
                None,
            ),
        )
        .await;
        assert_eq!(next_json(&mut socket).await.unwrap()["envelope_id"], "e2");
    })
    .await;
    let fake_http = http_fake(vec![auth_ok(), open_ok(&fake_ws.url)]);
    let slack = slack_with_bots(
        &fake_http.base,
        vec![AllowedBot {
            name: "assistant".into(),
            user_id: "UASSIST99".into(),
        }],
    );
    let mut watch = slack.watch();
    let event = timeout(Duration::from_secs(2), watch.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(event.text, "sentinel");
    assert_eq!(event.bot, None);
}

#[tokio::test]
async fn allowlisted_bot_sets_bot_name_and_human_event_stays_human() {
    let fake_ws = ws_fake(1, |_, mut socket| async move {
        send_json(&mut socket, json!({"type": "hello"})).await;
        send_json(
            &mut socket,
            message_envelope(
                "e1",
                "UASSIST99",
                "C12345678",
                "hello session",
                "1700000002.000001",
                Some("BASSIST99"),
            ),
        )
        .await;
        assert_eq!(next_json(&mut socket).await.unwrap()["envelope_id"], "e1");
        send_json(
            &mut socket,
            message_envelope(
                "e2",
                "UASSIST99",
                "C12345678",
                "without bot_id",
                "1700000002.000002",
                None,
            ),
        )
        .await;
        assert_eq!(next_json(&mut socket).await.unwrap()["envelope_id"], "e2");
    })
    .await;
    let fake_http = http_fake(vec![auth_ok(), open_ok(&fake_ws.url)]);
    let slack = slack_with_bots(
        &fake_http.base,
        vec![AllowedBot {
            name: "assistant".into(),
            user_id: "UASSIST99".into(),
        }],
    );
    let mut watch = slack.watch();

    let bot_event = timeout(Duration::from_secs(2), watch.recv())
        .await
        .unwrap()
        .unwrap();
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

    let human_event = timeout(Duration::from_secs(2), watch.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(human_event.bot, None);
}

#[tokio::test]
async fn own_user_id_is_dropped_even_when_listed_in_allowed_bots() {
    let fake_ws = ws_fake(1, |_, mut socket| async move {
        send_json(&mut socket, json!({"type": "hello"})).await;
        send_json(
            &mut socket,
            message_envelope(
                "e1",
                "UBOT12345",
                "C12345678",
                "self echo",
                "1700000003.000001",
                Some("BSELF123"),
            ),
        )
        .await;
        assert_eq!(next_json(&mut socket).await.unwrap()["envelope_id"], "e1");
        send_json(
            &mut socket,
            message_envelope(
                "e2",
                "UHUMAN123",
                "C12345678",
                "sentinel",
                "1700000003.000002",
                None,
            ),
        )
        .await;
        assert_eq!(next_json(&mut socket).await.unwrap()["envelope_id"], "e2");
    })
    .await;
    let fake_http = http_fake(vec![auth_ok(), open_ok(&fake_ws.url)]);
    let slack = slack_with_bots(
        &fake_http.base,
        vec![AllowedBot {
            name: "self-bot".into(),
            user_id: "UBOT12345".into(),
        }],
    );
    let mut watch = slack.watch();
    let event = timeout(Duration::from_secs(2), watch.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(event.text, "sentinel");
}

#[tokio::test]
async fn send_tagged_prepends_mention_and_escapes_body_and_rejects_invalid_user_id() {
    let fake_http = http_fake(vec![HttpReply::json(200, json!({"ok": true}))]);
    let slack = slack_for_http(&fake_http);

    assert_eq!(
        slack
            .send_tagged("C12345678", &["bad-id".into()], "hello")
            .await,
        Err(a2amx::slack::SlackError::Invalid("user_id"))
    );
    assert!(fake_http.requests.lock().unwrap().is_empty());

    a2amx::chat::ChatProvider::send_tagged(
        &slack,
        "C12345678",
        &["UASSIST99".into()],
        "hi <@UOTHER111> <!channel> & more",
    )
    .await
    .unwrap();
    let requests = fake_http.requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    let fields = form_fields(&requests[0].body);
    assert_eq!(field(&fields, "channel"), Some("C12345678"));
    assert_eq!(
        field(&fields, "text"),
        Some("<@UASSIST99> hi &lt;@UOTHER111&gt; &lt;!channel&gt; &amp; more")
    );
}

#[tokio::test]
async fn send_tagged_formats_multiple_tags_in_order_and_rejects_empty_or_invalid_id() {
    let fake_http = http_fake(vec![HttpReply::json(200, json!({"ok": true}))]);
    let slack = slack_for_http(&fake_http);

    assert_eq!(
        slack.send_tagged("C12345678", &[], "hello").await,
        Err(a2amx::slack::SlackError::Invalid("user_id"))
    );
    assert_eq!(
        slack
            .send_tagged("C12345678", &["UOWNER123".into(), "bad-id".into()], "hello")
            .await,
        Err(a2amx::slack::SlackError::Invalid("user_id"))
    );
    assert!(fake_http.requests.lock().unwrap().is_empty());

    a2amx::chat::ChatProvider::send_tagged(
        &slack,
        "C12345678",
        &["UOWNER123".into(), "UASSIST99".into()],
        "hi <@UOTHER111> & more",
    )
    .await
    .unwrap();
    let requests = fake_http.requests.lock().unwrap();
    assert_eq!(requests.len(), 1);
    let fields = form_fields(&requests[0].body);
    assert_eq!(field(&fields, "channel"), Some("C12345678"));
    assert_eq!(
        field(&fields, "text"),
        Some("<@UOWNER123> <@UASSIST99> hi &lt;@UOTHER111&gt; &amp; more")
    );
}

#[tokio::test]
async fn human_escaped_mention_is_delivered_with_unescaped_text() {
    let fake_ws = ws_fake(1, |_, mut socket| async move {
        send_json(&mut socket, json!({"type": "hello"})).await;
        send_json(
            &mut socket,
            message_envelope(
                "e1",
                "UHUMAN123",
                "C12345678",
                "&lt;@UASSIST99&gt; hello",
                "1700000004.000001",
                None,
            ),
        )
        .await;
        assert_eq!(next_json(&mut socket).await.unwrap()["envelope_id"], "e1");
    })
    .await;
    let fake_http = http_fake(vec![auth_ok(), open_ok(&fake_ws.url)]);
    let slack = slack_with_bots(&fake_http.base, Vec::new());
    let mut watch = slack.watch();
    let event = timeout(Duration::from_secs(2), watch.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(event.text, "<@UASSIST99> hello");
    assert_eq!(event.bot, None);
}

#[tokio::test]
async fn bot_raw_mention_of_other_user_is_dropped() {
    let fake_ws = ws_fake(1, |_, mut socket| async move {
        send_json(&mut socket, json!({"type": "hello"})).await;
        send_json(
            &mut socket,
            message_envelope(
                "e1",
                "UASSIST99",
                "C12345678",
                "<@UOTHER111> hello",
                "1700000005.000001",
                Some("BASSIST99"),
            ),
        )
        .await;
        assert_eq!(next_json(&mut socket).await.unwrap()["envelope_id"], "e1");
        send_json(
            &mut socket,
            message_envelope(
                "e2",
                "UASSIST99",
                "C12345678",
                "for everyone",
                "1700000005.000002",
                Some("BASSIST99"),
            ),
        )
        .await;
        assert_eq!(next_json(&mut socket).await.unwrap()["envelope_id"], "e2");
    })
    .await;
    let fake_http = http_fake(vec![auth_ok(), open_ok(&fake_ws.url)]);
    let slack = slack_with_bots(
        &fake_http.base,
        vec![AllowedBot {
            name: "assistant".into(),
            user_id: "UASSIST99".into(),
        }],
    );
    let mut watch = slack.watch();
    let event = timeout(Duration::from_secs(2), watch.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(event.text, "for everyone");
    assert_eq!(event.bot.as_deref(), Some("assistant"));
}
