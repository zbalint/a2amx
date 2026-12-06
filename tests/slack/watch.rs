use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use a2amx::chat::ChatWatch;
use a2amx::slack::{Slack, SlackConfig, valid_socket_url};
use futures_util::SinkExt;
use serde_json::{Value, json};
use tokio::time::timeout;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::CloseFrame;
use tokio_tungstenite::tungstenite::protocol::frame::Frame;
use tokio_tungstenite::tungstenite::protocol::frame::coding::{CloseCode, Data as OpData, OpCode};

use crate::common::fake_discord::{
    HttpReply, http_fake, next_json, next_raw_frame, send_json, ws_fake,
};

pub(super) fn slack_for_watch(api_base: &str) -> Slack {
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
    Slack::new(config)
}

pub(super) fn auth_ok() -> HttpReply {
    HttpReply::json(
        200,
        json!({"ok": true, "team_id": "T12345678", "user_id": "UBOT12345"}),
    )
}

pub(super) fn open_ok(ws_url: &str) -> HttpReply {
    HttpReply::json(200, json!({"ok": true, "url": ws_url}))
}

fn message_envelope(envelope_id: &str, user: &str, channel: &str, text: &str, ts: &str) -> Value {
    json!({
        "envelope_id": envelope_id,
        "type": "events_api",
        "accepts_response_payload": false,
        "payload": {
            "type": "event_callback",
            "event": {
                "type": "message",
                "channel": channel,
                "user": user,
                "text": text,
                "ts": ts,
                "channel_type": "channel"
            }
        }
    })
}

async fn wait_for_acks(acks: &Arc<Mutex<Vec<Value>>>, count: usize) {
    timeout(Duration::from_secs(2), async {
        while acks.lock().unwrap().len() < count {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn watch_forwards_a_channel_message_and_acknowledges_it() {
    let acks = Arc::new(Mutex::new(Vec::new()));
    let ack_slot = Arc::clone(&acks);
    let ws = ws_fake(1, move |_, mut socket| {
        let ack_slot = Arc::clone(&ack_slot);
        async move {
            send_json(&mut socket, json!({"type": "hello"})).await;
            send_json(
                &mut socket,
                message_envelope("E1", "U12345678", "C12345678", "hello", "1503435956.000247"),
            )
            .await;
            if let Some(ack) = next_json(&mut socket).await {
                ack_slot.lock().unwrap().push(ack);
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await;
    let http = http_fake(vec![auth_ok(), open_ok(&ws.url)]);
    let slack = slack_for_watch(&http.base);
    let mut watch = slack.watch();
    let event = timeout(Duration::from_secs(2), ChatWatch::recv(&mut watch))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(event.channel, "C12345678");
    assert_eq!(event.author, "U12345678");
    assert_eq!(event.text, "hello");
    wait_for_acks(&acks, 1).await;
    assert_eq!(
        acks.lock().unwrap().as_slice(),
        &[json!({"envelope_id": "E1"})]
    );
}

#[tokio::test]
async fn watch_converts_ts_to_microseconds() {
    let ws = ws_fake(1, |_, mut socket| async move {
        send_json(&mut socket, json!({"type": "hello"})).await;
        send_json(
            &mut socket,
            message_envelope("E1", "U12345678", "C12345678", "hi", "1503435956.000247"),
        )
        .await;
        let _ = next_json(&mut socket).await;
        tokio::time::sleep(Duration::from_millis(50)).await;
    })
    .await;
    let http = http_fake(vec![auth_ok(), open_ok(&ws.url)]);
    let slack = slack_for_watch(&http.base);
    let mut watch = slack.watch();
    let event = timeout(Duration::from_secs(2), watch.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(event.message_id, 1503435956000247);
}

#[tokio::test]
async fn ts_parse_rejects_bad_shapes() {
    let acks = Arc::new(Mutex::new(Vec::new()));
    let ack_slot = Arc::clone(&acks);
    let ws = ws_fake(1, move |_, mut socket| {
        let ack_slot = Arc::clone(&ack_slot);
        async move {
            send_json(&mut socket, json!({"type": "hello"})).await;
            let bad = [
                "1503435956",
                "1503435956.00024",
                "1503435956.0002470",
                "+1.000000",
                " 1.000000",
                "12345678901234.000000",
                "18446744073709.551615",
            ];
            for (idx, ts) in bad.iter().enumerate() {
                let id = format!("BAD{idx}");
                send_json(
                    &mut socket,
                    message_envelope(&id, "U12345678", "C12345678", "bad", ts),
                )
                .await;
                if let Some(ack) = next_json(&mut socket).await {
                    ack_slot.lock().unwrap().push(ack);
                }
            }
            send_json(
                &mut socket,
                message_envelope(
                    "GOOD",
                    "U12345678",
                    "C12345678",
                    "good",
                    "1503435956.000247",
                ),
            )
            .await;
            if let Some(ack) = next_json(&mut socket).await {
                ack_slot.lock().unwrap().push(ack);
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await;
    let http = http_fake(vec![auth_ok(), open_ok(&ws.url)]);
    let slack = slack_for_watch(&http.base);
    let mut watch = slack.watch();
    let event = timeout(Duration::from_secs(2), watch.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(event.text, "good");
    wait_for_acks(&acks, 8).await;
    assert_eq!(acks.lock().unwrap().len(), 8);
}

#[tokio::test]
async fn watch_ignores_subtypes_bots_threads_and_own_messages() {
    let acks = Arc::new(Mutex::new(Vec::new()));
    let ack_slot = Arc::clone(&acks);
    let ws = ws_fake(1, move |_, mut socket| {
        let ack_slot = Arc::clone(&ack_slot);
        async move {
            send_json(&mut socket, json!({"type": "hello"})).await;
            let ignored = [
                json!({
                    "envelope_id": "E1",
                    "type": "events_api",
                    "payload": {"event": {"type": "message", "subtype": "message_changed", "channel": "C12345678", "user": "U12345678", "text": "a", "ts": "1503435956.000001"}}
                }),
                json!({
                    "envelope_id": "E2",
                    "type": "events_api",
                    "payload": {"event": {"type": "message", "subtype": "bot_message", "channel": "C12345678", "user": "U12345678", "text": "b", "ts": "1503435956.000002"}}
                }),
                json!({
                    "envelope_id": "E3",
                    "type": "events_api",
                    "payload": {"event": {"type": "message", "bot_id": "B12345678", "channel": "C12345678", "user": "U12345678", "text": "c", "ts": "1503435956.000003"}}
                }),
                json!({
                    "envelope_id": "E4",
                    "type": "events_api",
                    "payload": {"event": {"type": "message", "channel": "C12345678", "user": "U12345678", "text": "d", "ts": "1503435956.000004", "thread_ts": "1503435956.000001"}}
                }),
                json!({
                    "envelope_id": "E5",
                    "type": "events_api",
                    "payload": {"event": {"type": "message", "channel": "C12345678", "user": "UBOT12345", "text": "e", "ts": "1503435956.000005"}}
                }),
                json!({
                    "envelope_id": "E6",
                    "type": "events_api",
                    "payload": {"event": {"type": "message", "channel": "C12345678", "user": "U12345678", "text": "f", "ts": "1503435956.000006", "channel_type": "im"}}
                }),
            ];
            for env in ignored {
                send_json(&mut socket, env).await;
                if let Some(ack) = next_json(&mut socket).await {
                    ack_slot.lock().unwrap().push(ack);
                }
            }
            send_json(
                &mut socket,
                message_envelope("E7", "U12345678", "C12345678", "valid", "1503435956.000007"),
            )
            .await;
            if let Some(ack) = next_json(&mut socket).await {
                ack_slot.lock().unwrap().push(ack);
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await;
    let http = http_fake(vec![auth_ok(), open_ok(&ws.url)]);
    let slack = slack_for_watch(&http.base);
    let mut watch = slack.watch();
    let event = timeout(Duration::from_secs(2), watch.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(event.text, "valid");
    wait_for_acks(&acks, 7).await;
    assert_eq!(acks.lock().unwrap().len(), 7);
}

#[tokio::test]
async fn watch_rejects_bad_ids_and_empty_text() {
    let acks = Arc::new(Mutex::new(Vec::new()));
    let ack_slot = Arc::clone(&acks);
    let ws = ws_fake(1, move |_, mut socket| {
        let ack_slot = Arc::clone(&ack_slot);
        async move {
            send_json(&mut socket, json!({"type": "hello"})).await;
            let bad = [
                message_envelope("E1", "U12345678", "D12345678", "hi", "1503435956.000001"),
                message_envelope("E2", "x", "C12345678", "hi", "1503435956.000002"),
                json!({
                    "envelope_id": "E3",
                    "type": "events_api",
                    "payload": {"event": {"type": "message", "channel": "C12345678", "user": "U12345678", "ts": "1503435956.000003"}}
                }),
                message_envelope("E4", "U12345678", "C12345678", "", "1503435956.000004"),
            ];
            for env in bad {
                send_json(&mut socket, env).await;
                if let Some(ack) = next_json(&mut socket).await {
                    ack_slot.lock().unwrap().push(ack);
                }
            }
            send_json(
                &mut socket,
                message_envelope("E5", "U12345678", "C12345678", "ok", "1503435956.000005"),
            )
            .await;
            if let Some(ack) = next_json(&mut socket).await {
                ack_slot.lock().unwrap().push(ack);
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await;
    let http = http_fake(vec![auth_ok(), open_ok(&ws.url)]);
    let slack = slack_for_watch(&http.base);
    let mut watch = slack.watch();
    let event = timeout(Duration::from_secs(2), watch.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(event.text, "ok");
    wait_for_acks(&acks, 5).await;
    assert_eq!(acks.lock().unwrap().len(), 5);
}

#[tokio::test]
async fn watch_unescapes_the_three_entities_once() {
    let ws = ws_fake(1, |_, mut socket| async move {
        send_json(&mut socket, json!({"type": "hello"})).await;
        send_json(
            &mut socket,
            message_envelope(
                "E1",
                "U12345678",
                "C12345678",
                "a &amp;lt; &lt;b&gt; &amp;",
                "1503435956.000247",
            ),
        )
        .await;
        let _ = next_json(&mut socket).await;
        tokio::time::sleep(Duration::from_millis(50)).await;
    })
    .await;
    let http = http_fake(vec![auth_ok(), open_ok(&ws.url)]);
    let slack = slack_for_watch(&http.base);
    let mut watch = slack.watch();
    let event = timeout(Duration::from_secs(2), watch.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(event.text, "a &lt; <b> &");
}

#[tokio::test]
async fn watch_acknowledges_envelopes_of_other_types_and_ignores_them() {
    let acks = Arc::new(Mutex::new(Vec::new()));
    let ack_slot = Arc::clone(&acks);
    let ws = ws_fake(1, move |_, mut socket| {
        let ack_slot = Arc::clone(&ack_slot);
        async move {
            send_json(&mut socket, json!({"type": "hello"})).await;
            send_json(
                &mut socket,
                json!({"envelope_id": "CMD1", "type": "slash_commands", "payload": {"command": "/test"}}),
            )
            .await;
            if let Some(ack) = next_json(&mut socket).await {
                ack_slot.lock().unwrap().push(ack);
            }
            send_json(
                &mut socket,
                message_envelope("E2", "U12345678", "C12345678", "after", "1503435956.000247"),
            )
            .await;
            if let Some(ack) = next_json(&mut socket).await {
                ack_slot.lock().unwrap().push(ack);
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await;
    let http = http_fake(vec![auth_ok(), open_ok(&ws.url)]);
    let slack = slack_for_watch(&http.base);
    let mut watch = slack.watch();
    let event = timeout(Duration::from_secs(2), watch.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(event.text, "after");
    wait_for_acks(&acks, 2).await;
    assert_eq!(
        acks.lock().unwrap().as_slice(),
        &[json!({"envelope_id": "CMD1"}), json!({"envelope_id": "E2"})]
    );
}

#[tokio::test]
async fn watch_ignores_non_json_and_envelope_less_frames() {
    let ws = ws_fake(1, |_, mut socket| async move {
        send_json(&mut socket, json!({"type": "hello"})).await;
        socket.send(Message::Text("not json".into())).await.unwrap();
        send_json(&mut socket, json!({"type": "hello", "num_connections": 1})).await;
        socket
            .send(Message::Binary(vec![1, 2, 3].into()))
            .await
            .unwrap();
        send_json(
            &mut socket,
            message_envelope("E1", "U12345678", "C12345678", "ok", "1503435956.000247"),
        )
        .await;
        let _ = next_json(&mut socket).await;
        tokio::time::sleep(Duration::from_millis(50)).await;
    })
    .await;
    let http = http_fake(vec![auth_ok(), open_ok(&ws.url)]);
    let slack = slack_for_watch(&http.base);
    let mut watch = slack.watch();
    let event = timeout(Duration::from_secs(2), watch.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(event.text, "ok");
}

#[tokio::test]
async fn watch_reconnects_after_a_disconnect_envelope_with_a_new_url() {
    let ws = ws_fake(2, |index, mut socket| async move {
        send_json(&mut socket, json!({"type": "hello"})).await;
        if index == 0 {
            send_json(
                &mut socket,
                json!({"type": "disconnect", "reason": "warning"}),
            )
            .await;
            tokio::time::sleep(Duration::from_secs(2)).await;
            return;
        }
        send_json(
            &mut socket,
            message_envelope(
                "E2",
                "U12345678",
                "C12345678",
                "second",
                "1503435956.000247",
            ),
        )
        .await;
        let _ = next_json(&mut socket).await;
        tokio::time::sleep(Duration::from_millis(50)).await;
    })
    .await;
    let http = http_fake(vec![auth_ok(), open_ok(&ws.url), open_ok(&ws.url)]);
    let slack = slack_for_watch(&http.base);
    let mut watch = slack.watch();
    let event = timeout(Duration::from_secs(2), watch.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(event.text, "second");
    let open_calls = http
        .requests
        .lock()
        .unwrap()
        .iter()
        .filter(|req| req.path == "/apps.connections.open")
        .count();
    assert_eq!(open_calls, 2);
}

#[tokio::test]
async fn watch_reconnects_after_a_close_frame_and_after_a_dropped_connection() {
    let ws = ws_fake(3, |index, mut socket| async move {
        send_json(&mut socket, json!({"type": "hello"})).await;
        match index {
            0 => {
                let _ = socket
                    .send(Message::Close(Some(CloseFrame {
                        code: CloseCode::Normal,
                        reason: "bye".into(),
                    })))
                    .await;
            }
            1 => {
                drop(socket);
            }
            _ => {
                send_json(
                    &mut socket,
                    message_envelope("E3", "U12345678", "C12345678", "third", "1503435956.000247"),
                )
                .await;
                let _ = next_json(&mut socket).await;
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }
    })
    .await;
    let http = http_fake(vec![
        auth_ok(),
        open_ok(&ws.url),
        open_ok(&ws.url),
        open_ok(&ws.url),
    ]);
    let slack = slack_for_watch(&http.base);
    let mut watch = slack.watch();
    let event = timeout(Duration::from_secs(2), watch.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(event.text, "third");
}

#[tokio::test]
async fn watch_backoff_grows_after_short_connections_and_resets_after_a_stable_one() {
    let times = Arc::new(Mutex::new(Vec::new()));
    let time_slot = Arc::clone(&times);
    let ws = ws_fake(4, move |index, mut socket| {
        let time_slot = Arc::clone(&time_slot);
        async move {
            time_slot.lock().unwrap().push(Instant::now());
            send_json(&mut socket, json!({"type": "hello"})).await;
            if index == 2 {
                tokio::time::sleep(Duration::from_millis(160)).await;
            }
            if index < 3 {
                let _ = socket
                    .send(Message::Close(Some(CloseFrame {
                        code: CloseCode::Normal,
                        reason: "close".into(),
                    })))
                    .await;
            } else {
                send_json(
                    &mut socket,
                    json!({"type": "disconnect", "reason": "link_disabled"}),
                )
                .await;
            }
        }
    })
    .await;
    let http = http_fake(vec![
        auth_ok(),
        open_ok(&ws.url),
        open_ok(&ws.url),
        open_ok(&ws.url),
        open_ok(&ws.url),
    ]);
    let mut config = SlackConfig::new(
        "xoxb-test-token".into(),
        "xapp-test-token".into(),
        "T12345678".into(),
    );
    config.api_base = http.base.clone();
    config.reconnect_base = Duration::from_millis(60);
    config.reconnect_max = Duration::from_millis(240);
    config.stable_after = Duration::from_millis(120);
    config.ping_every = Duration::from_secs(30);
    config.request_timeout = Duration::from_secs(1);
    let mut watch = Slack::new(config).watch();
    let _ = timeout(Duration::from_secs(3), watch.recv())
        .await
        .unwrap()
        .unwrap_err();
    let times = times.lock().unwrap();
    assert_eq!(times.len(), 4);
    let gap1 = times[1].duration_since(times[0]);
    let gap2 = times[2].duration_since(times[1]);
    let gap3 = times[3].duration_since(times[2]) - Duration::from_millis(160);
    assert!(gap1 >= Duration::from_millis(50), "gap1={gap1:?}");
    assert!(gap2 >= Duration::from_millis(110), "gap2={gap2:?}");
    assert!(gap2 > gap1, "gap2={gap2:?} gap1={gap1:?}");
    assert!(gap3 < gap2, "gap3={gap3:?} gap2={gap2:?}");
}

#[tokio::test]
async fn watch_backs_off_after_repeated_immediate_disconnects() {
    let times = Arc::new(Mutex::new(Vec::new()));
    let time_slot = Arc::clone(&times);
    let ws = ws_fake(3, move |index, mut socket| {
        let time_slot = Arc::clone(&time_slot);
        async move {
            time_slot.lock().unwrap().push(Instant::now());
            send_json(&mut socket, json!({"type": "hello"})).await;
            let reason = if index < 2 {
                "refresh_requested"
            } else {
                "link_disabled"
            };
            send_json(&mut socket, json!({"type": "disconnect", "reason": reason})).await;
        }
    })
    .await;
    let http = http_fake(vec![
        auth_ok(),
        open_ok(&ws.url),
        open_ok(&ws.url),
        open_ok(&ws.url),
    ]);
    let mut config = SlackConfig::new(
        "xoxb-test-token".into(),
        "xapp-test-token".into(),
        "T12345678".into(),
    );
    config.api_base = http.base.clone();
    config.reconnect_base = Duration::from_millis(60);
    config.reconnect_max = Duration::from_millis(240);
    config.stable_after = Duration::from_secs(30);
    config.ping_every = Duration::from_secs(30);
    config.request_timeout = Duration::from_secs(1);
    let mut watch = Slack::new(config).watch();
    let _ = timeout(Duration::from_secs(2), watch.recv())
        .await
        .unwrap()
        .unwrap_err();
    let times = times.lock().unwrap();
    let gap1 = times[1].duration_since(times[0]);
    let gap2 = times[2].duration_since(times[1]);
    assert!(gap1 >= Duration::from_millis(50), "gap1={gap1:?}");
    assert!(gap2 >= Duration::from_millis(110), "gap2={gap2:?}");
    assert!(gap2 > gap1, "gap2={gap2:?} gap1={gap1:?}");
}

#[tokio::test]
async fn watch_is_fatal_when_socket_mode_is_disabled() {
    let ws = ws_fake(1, |_, mut socket| async move {
        send_json(&mut socket, json!({"type": "hello"})).await;
        send_json(
            &mut socket,
            json!({"type": "disconnect", "reason": "link_disabled"}),
        )
        .await;
    })
    .await;
    let http = http_fake(vec![auth_ok(), open_ok(&ws.url), open_ok(&ws.url)]);
    let slack = slack_for_watch(&http.base);
    let mut watch = slack.watch();
    let err = timeout(Duration::from_secs(2), watch.recv())
        .await
        .unwrap()
        .unwrap_err();
    assert_eq!(
        err.to_string(),
        "Slack Socket Mode is disabled for this app"
    );
    tokio::time::sleep(Duration::from_millis(50)).await;
    let open_calls = http
        .requests
        .lock()
        .unwrap()
        .iter()
        .filter(|req| req.path == "/apps.connections.open")
        .count();
    assert_eq!(open_calls, 1);
}

#[tokio::test]
async fn watch_applies_backpressure_when_the_queue_is_full_and_loses_nothing() {
    let acks = Arc::new(Mutex::new(Vec::new()));
    let ack_slot = Arc::clone(&acks);
    let ws = ws_fake(1, move |_, mut socket| {
        let ack_slot = Arc::clone(&ack_slot);
        async move {
            send_json(&mut socket, json!({"type": "hello"})).await;
            for (id, text, ts) in [
                ("E1", "one", "1503435956.000001"),
                ("E2", "two", "1503435956.000002"),
                ("E3", "three", "1503435956.000003"),
            ] {
                send_json(
                    &mut socket,
                    message_envelope(id, "U12345678", "C12345678", text, ts),
                )
                .await;
            }
            while let Some(ack) = next_json(&mut socket).await {
                ack_slot
                    .lock()
                    .unwrap()
                    .push(ack["envelope_id"].as_str().unwrap().to_owned());
            }
        }
    })
    .await;
    let http = http_fake(vec![auth_ok(), open_ok(&ws.url)]);
    let mut config = SlackConfig::new(
        "xoxb-test-token".into(),
        "xapp-test-token".into(),
        "T12345678".into(),
    );
    config.api_base = http.base.clone();
    config.queue = 1;
    config.ping_every = Duration::from_secs(30);
    config.request_timeout = Duration::from_secs(1);
    let mut watch = Slack::new(config).watch();

    timeout(Duration::from_secs(2), async {
        while acks.lock().unwrap().is_empty() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    tokio::time::sleep(Duration::from_millis(80)).await;
    assert_eq!(acks.lock().unwrap().as_slice(), &["E1"]);

    let e1 = timeout(Duration::from_secs(2), watch.recv())
        .await
        .unwrap()
        .unwrap();
    let e2 = timeout(Duration::from_secs(2), watch.recv())
        .await
        .unwrap()
        .unwrap();
    let e3 = timeout(Duration::from_secs(2), watch.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(e1.text, "one");
    assert_eq!(e2.text, "two");
    assert_eq!(e3.text, "three");
    timeout(Duration::from_secs(2), async {
        while acks.lock().unwrap().len() < 3 {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(acks.lock().unwrap().as_slice(), &["E1", "E2", "E3"]);
}

#[tokio::test]
async fn watch_requires_hello_first() {
    let acks = Arc::new(Mutex::new(Vec::new()));
    let ack_slot = Arc::clone(&acks);
    let ws = ws_fake(2, move |index, mut socket| {
        let ack_slot = Arc::clone(&ack_slot);
        async move {
            if index == 0 {
                send_json(
                    &mut socket,
                    message_envelope("E0", "U12345678", "C12345678", "early", "1503435956.000001"),
                )
                .await;
                let ack_wait = timeout(Duration::from_secs(2), next_json(&mut socket)).await;
                if let Ok(Some(ack)) = ack_wait {
                    ack_slot.lock().unwrap().push(ack);
                }
                return;
            }
            send_json(&mut socket, json!({"type": "hello"})).await;
            send_json(
                &mut socket,
                message_envelope(
                    "E1",
                    "U12345678",
                    "C12345678",
                    "after_hello",
                    "1503435956.000002",
                ),
            )
            .await;
            let _ = next_json(&mut socket).await;
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await;
    let http = http_fake(vec![auth_ok(), open_ok(&ws.url), open_ok(&ws.url)]);
    let slack = slack_for_watch(&http.base);
    let mut watch = slack.watch();
    let event = timeout(Duration::from_secs(1), watch.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(event.text, "after_hello");
    assert!(acks.lock().unwrap().is_empty());
    let open_calls = http
        .requests
        .lock()
        .unwrap()
        .iter()
        .filter(|req| req.path == "/apps.connections.open")
        .count();
    assert_eq!(open_calls, 2);
}

#[tokio::test]
async fn watch_sends_pings_and_reconnects_when_the_server_goes_silent() {
    let saw_ping = Arc::new(Mutex::new(false));
    let ping_slot = Arc::clone(&saw_ping);
    let ws = ws_fake(2, move |index, mut socket| {
        let ping_slot = Arc::clone(&ping_slot);
        async move {
            send_json(&mut socket, json!({"type": "hello"})).await;
            if index == 0 {
                while let Some(frame) = next_raw_frame(&mut socket).await {
                    if matches!(frame, Message::Ping(_)) {
                        *ping_slot.lock().unwrap() = true;
                        break;
                    }
                }
                tokio::time::sleep(Duration::from_secs(3)).await;
                return;
            }
            send_json(
                &mut socket,
                message_envelope(
                    "E2",
                    "U12345678",
                    "C12345678",
                    "recovered",
                    "1503435956.000247",
                ),
            )
            .await;
            let _ = next_json(&mut socket).await;
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await;
    let http = http_fake(vec![auth_ok(), open_ok(&ws.url), open_ok(&ws.url)]);
    let mut config = SlackConfig::new(
        "xoxb-test-token".into(),
        "xapp-test-token".into(),
        "T12345678".into(),
    );
    config.api_base = http.base.clone();
    config.reconnect_base = Duration::from_millis(10);
    config.reconnect_max = Duration::from_millis(20);
    config.ping_every = Duration::from_millis(200);
    config.request_timeout = Duration::from_secs(1);
    let started = Instant::now();
    let mut watch = Slack::new(config).watch();
    let event = timeout(Duration::from_millis(750), watch.recv())
        .await
        .unwrap()
        .unwrap();
    let elapsed = started.elapsed();
    assert_eq!(event.text, "recovered");
    assert!(*saw_ping.lock().unwrap());
    assert!(elapsed < Duration::from_millis(750), "elapsed={elapsed:?}");
}

#[tokio::test]
async fn watch_is_fatal_for_a_rejected_app_token() {
    let http = http_fake(vec![
        auth_ok(),
        HttpReply::json(200, json!({"ok": false, "error": "invalid_auth"})),
        open_ok("ws://127.0.0.1:9"),
    ]);
    let mut config = SlackConfig::new(
        "xoxb-secret-bot".into(),
        "xapp-secret-app".into(),
        "T12345678".into(),
    );
    config.api_base = http.base.clone();
    config.reconnect_base = Duration::from_millis(10);
    let mut watch = Slack::new(config).watch();
    let err = timeout(Duration::from_secs(2), watch.recv())
        .await
        .unwrap()
        .unwrap_err();
    let text = err.to_string();
    assert!(text.contains("invalid_auth"), "err={text}");
    assert!(!text.contains("xapp-secret-app"));
    assert!(!text.contains("xoxb-secret-bot"));
    tokio::time::sleep(Duration::from_millis(50)).await;
    let open_calls = http
        .requests
        .lock()
        .unwrap()
        .iter()
        .filter(|req| req.path == "/apps.connections.open")
        .count();
    assert_eq!(open_calls, 1);
}

#[tokio::test]
async fn watch_is_fatal_for_a_rejected_bot_token_at_auth_test() {
    let http = http_fake(vec![
        HttpReply::json(200, json!({"ok": false, "error": "token_revoked"})),
        auth_ok(),
    ]);
    let mut config = SlackConfig::new(
        "xoxb-secret-bot".into(),
        "xapp-secret-app".into(),
        "T12345678".into(),
    );
    config.api_base = http.base.clone();
    config.reconnect_base = Duration::from_millis(10);
    let mut watch = Slack::new(config).watch();
    let err = timeout(Duration::from_secs(2), watch.recv())
        .await
        .unwrap()
        .unwrap_err();
    let text = err.to_string();
    assert!(text.contains("token_revoked"), "err={text}");
    assert!(!text.contains("xoxb-secret-bot"));
    assert!(!text.contains("xapp-secret-app"));
    let open_calls = http
        .requests
        .lock()
        .unwrap()
        .iter()
        .filter(|req| req.path == "/apps.connections.open")
        .count();
    assert_eq!(open_calls, 0);
}

#[tokio::test]
async fn watch_treats_ratelimited_and_server_errors_as_transient() {
    let ws = ws_fake(1, |_, mut socket| async move {
        send_json(&mut socket, json!({"type": "hello"})).await;
        send_json(
            &mut socket,
            message_envelope(
                "E1",
                "U12345678",
                "C12345678",
                "after_outage",
                "1503435956.000247",
            ),
        )
        .await;
        let _ = next_json(&mut socket).await;
        tokio::time::sleep(Duration::from_millis(50)).await;
    })
    .await;
    let http = http_fake(vec![
        HttpReply::text(500, "err"),
        HttpReply::json(200, json!({"ok": false, "error": "ratelimited"})),
        auth_ok(),
        HttpReply::json(200, json!({"ok": false, "error": "ratelimited"})),
        HttpReply::text(500, "err"),
        open_ok(&ws.url),
    ]);
    let slack = slack_for_watch(&http.base);
    let mut watch = slack.watch();
    let event = timeout(Duration::from_secs(2), watch.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(event.text, "after_outage");
}

#[test]
fn valid_socket_url_table() {
    assert!(valid_socket_url(
        "wss://wss-primary.slack.com/link/?ticket=x",
        "https://slack.com/api"
    ));
    assert!(valid_socket_url(
        "wss://slack.com/x",
        "https://slack.com/api"
    ));
    assert!(valid_socket_url("ws://127.0.0.1:9/x", "http://127.0.0.1:1"));
    assert!(valid_socket_url(
        "wss://a.slack.com:443/x",
        "https://slack.com/api"
    ));

    assert!(!valid_socket_url(
        "wss://slack.com:443:evil/x",
        "https://slack.com/api"
    ));
    assert!(!valid_socket_url(
        "wss://slack.com:443@evil.example/x",
        "https://slack.com/api"
    ));

    assert!(!valid_socket_url(
        "wss://evilslack.com/x",
        "https://slack.com/api"
    ));
    assert!(!valid_socket_url(
        "wss://slack.com.evil.example/x",
        "https://slack.com/api"
    ));
    assert!(!valid_socket_url(
        "wss://slack.com@evil.example/x",
        "https://slack.com/api"
    ));
    assert!(!valid_socket_url(
        r"wss://evil.example\@a.slack.com/x",
        "https://slack.com/api"
    ));
    assert!(!valid_socket_url(
        "wss://A.SLACK.COM/x",
        "https://slack.com/api"
    ));
    assert!(!valid_socket_url(
        "ws://slack.com/x",
        "https://slack.com/api"
    ));
    assert!(!valid_socket_url(
        "ws://127.0.0.1:9/x",
        "https://127.0.0.1:1"
    ));
    assert!(!valid_socket_url(
        "ws://127.0.0.2:9/x",
        "http://127.0.0.1:1"
    ));
    assert!(!valid_socket_url(
        "https://a.slack.com/x",
        "https://slack.com/api"
    ));
    assert!(!valid_socket_url("", "https://slack.com/api"));
}

#[tokio::test]
async fn watch_does_not_connect_to_a_url_outside_the_allowlist() {
    let rejected_hits = Arc::new(Mutex::new(0usize));
    let rejected_slot = Arc::clone(&rejected_hits);
    let rejected_ws = ws_fake(1, move |_, mut socket| {
        let rejected_slot = Arc::clone(&rejected_slot);
        async move {
            *rejected_slot.lock().unwrap() += 1;
            send_json(&mut socket, json!({"type": "hello"})).await;
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await;
    let ws = ws_fake(1, |_, mut socket| async move {
        send_json(&mut socket, json!({"type": "hello"})).await;
        send_json(
            &mut socket,
            message_envelope(
                "E1",
                "U12345678",
                "C12345678",
                "allowed",
                "1503435956.000247",
            ),
        )
        .await;
        let _ = next_json(&mut socket).await;
        tokio::time::sleep(Duration::from_millis(50)).await;
    })
    .await;
    let bad_url = rejected_ws.url.replace("127.0.0.1", "localhost");
    let http = http_fake(vec![auth_ok(), open_ok(&bad_url), open_ok(&ws.url)]);
    let slack = slack_for_watch(&http.base);
    let mut watch = slack.watch();
    let event = timeout(Duration::from_secs(2), watch.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(event.text, "allowed");
    assert_eq!(*rejected_hits.lock().unwrap(), 0);
    let open_calls = http
        .requests
        .lock()
        .unwrap()
        .iter()
        .filter(|req| req.path == "/apps.connections.open")
        .count();
    assert_eq!(open_calls, 2);
}

#[tokio::test]
async fn open_connection_uses_the_app_token_and_no_form_fields() {
    let ws = ws_fake(1, |_, mut socket| async move {
        send_json(&mut socket, json!({"type": "hello"})).await;
        send_json(
            &mut socket,
            message_envelope("E1", "U12345678", "C12345678", "ok", "1503435956.000247"),
        )
        .await;
        let _ = next_json(&mut socket).await;
        tokio::time::sleep(Duration::from_millis(50)).await;
    })
    .await;
    let http = http_fake(vec![auth_ok(), open_ok(&ws.url)]);
    let slack = slack_for_watch(&http.base);
    let mut watch = slack.watch();
    let _ = timeout(Duration::from_secs(2), watch.recv())
        .await
        .unwrap()
        .unwrap();
    let requests = http.requests.lock().unwrap();
    let open_req = requests
        .iter()
        .find(|req| req.path == "/apps.connections.open")
        .unwrap();
    assert_eq!(
        open_req.headers.get("authorization").map(String::as_str),
        Some("Bearer xapp-test-token")
    );
    assert!(open_req.body.is_empty(), "body={:?}", open_req.body);
}

#[tokio::test]
async fn rest_calls_still_use_the_bot_token() {
    let http = http_fake(vec![auth_ok()]);
    let slack = slack_for_watch(&http.base);
    slack.auth_test().await.unwrap();
    let requests = http.requests.lock().unwrap();
    assert_eq!(
        requests[0].headers.get("authorization").map(String::as_str),
        Some("Bearer xoxb-test-token")
    );
}

#[tokio::test]
async fn dropping_the_watch_stops_the_task() {
    let closed = Arc::new(Mutex::new(false));
    let closed_slot = Arc::clone(&closed);
    let ws = ws_fake(1, move |_, mut socket| {
        let closed_slot = Arc::clone(&closed_slot);
        async move {
            send_json(&mut socket, json!({"type": "hello"})).await;
            while next_raw_frame(&mut socket).await.is_some() {}
            *closed_slot.lock().unwrap() = true;
        }
    })
    .await;
    let http = http_fake(vec![auth_ok(), open_ok(&ws.url)]);
    let slack = slack_for_watch(&http.base);
    let watch = slack.watch();
    tokio::time::sleep(Duration::from_millis(100)).await;
    drop(watch);
    timeout(Duration::from_secs(2), async {
        while !*closed.lock().unwrap() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
}

#[test]
fn debug_output_redacts_both_tokens() {
    let config = SlackConfig::new(
        "xoxb-secret-bot".into(),
        "xapp-secret-app".into(),
        "T12345678".into(),
    );
    let debug = format!("{config:?}");
    assert!(!debug.contains("xoxb-secret-bot"));
    assert!(!debug.contains("xapp-secret-app"));
    assert!(debug.contains("<redacted>"));
}

#[tokio::test]
async fn watch_is_fatal_for_all_nine_fatal_codes_and_retries_non_fatal() {
    let fatal_codes = [
        "invalid_auth",
        "not_authed",
        "account_inactive",
        "token_revoked",
        "token_expired",
        "missing_scope",
        "not_allowed_token_type",
        "invalid_app_token",
        "no_permission",
    ];
    for code in fatal_codes {
        let http = http_fake(vec![
            HttpReply::json(200, json!({"ok": false, "error": code})),
            auth_ok(),
        ]);
        let slack = slack_for_watch(&http.base);
        let mut watch = slack.watch();
        let err = timeout(Duration::from_secs(2), watch.recv())
            .await
            .unwrap()
            .unwrap_err();
        assert_eq!(err.to_string(), format!("Slack rejected the token: {code}"));
        let open_calls = http
            .requests
            .lock()
            .unwrap()
            .iter()
            .filter(|req| req.path == "/apps.connections.open")
            .count();
        assert_eq!(open_calls, 0, "code={code}");
    }
    for code in fatal_codes {
        let http = http_fake(vec![
            auth_ok(),
            HttpReply::json(200, json!({"ok": false, "error": code})),
            open_ok("ws://127.0.0.1:9"),
        ]);
        let slack = slack_for_watch(&http.base);
        let mut watch = slack.watch();
        let err = timeout(Duration::from_secs(2), watch.recv())
            .await
            .unwrap()
            .unwrap_err();
        assert_eq!(err.to_string(), format!("Slack rejected the token: {code}"));
        let open_calls = http
            .requests
            .lock()
            .unwrap()
            .iter()
            .filter(|req| req.path == "/apps.connections.open")
            .count();
        assert_eq!(open_calls, 1, "code={code}");
    }

    let ws = ws_fake(1, |_, mut socket| async move {
        send_json(&mut socket, json!({"type": "hello"})).await;
        send_json(
            &mut socket,
            message_envelope(
                "E1",
                "U12345678",
                "C12345678",
                "retried",
                "1503435956.000247",
            ),
        )
        .await;
        let _ = next_json(&mut socket).await;
        tokio::time::sleep(Duration::from_millis(50)).await;
    })
    .await;
    let http = http_fake(vec![
        HttpReply::json(200, json!({"ok": false, "error": "internal_error"})),
        auth_ok(),
        HttpReply::json(200, json!({"ok": false, "error": "internal_error"})),
        open_ok(&ws.url),
    ]);
    let slack = slack_for_watch(&http.base);
    let mut watch = slack.watch();
    let event = timeout(Duration::from_secs(2), watch.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(event.text, "retried");
}

#[tokio::test]
async fn watch_times_out_connect_plus_hello() {
    let ws = ws_fake(2, |index, mut socket| async move {
        if index == 0 {
            tokio::time::sleep(Duration::from_secs(2)).await;
            return;
        }
        send_json(&mut socket, json!({"type": "hello"})).await;
        send_json(
            &mut socket,
            message_envelope(
                "E1",
                "U12345678",
                "C12345678",
                "after_timeout",
                "1503435956.000247",
            ),
        )
        .await;
        let _ = next_json(&mut socket).await;
        tokio::time::sleep(Duration::from_millis(50)).await;
    })
    .await;
    let http = http_fake(vec![auth_ok(), open_ok(&ws.url), open_ok(&ws.url)]);
    let mut config = SlackConfig::new(
        "xoxb-test-token".into(),
        "xapp-test-token".into(),
        "T12345678".into(),
    );
    config.api_base = http.base.clone();
    config.reconnect_base = Duration::from_millis(10);
    config.request_timeout = Duration::from_millis(60);
    config.ping_every = Duration::from_secs(30);
    let mut watch = Slack::new(config).watch();
    let event = timeout(Duration::from_millis(700), watch.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(event.text, "after_timeout");
    let open_calls = http
        .requests
        .lock()
        .unwrap()
        .iter()
        .filter(|req| req.path == "/apps.connections.open")
        .count();
    assert_eq!(open_calls, 2);
}

#[tokio::test]
async fn watch_ignores_non_message_event_types() {
    let acks = Arc::new(Mutex::new(Vec::new()));
    let ack_slot = Arc::clone(&acks);
    let ws = ws_fake(1, move |_, mut socket| {
        let ack_slot = Arc::clone(&ack_slot);
        async move {
            send_json(&mut socket, json!({"type": "hello"})).await;
            send_json(
                &mut socket,
                json!({
                    "envelope_id": "E1",
                    "type": "events_api",
                    "payload": {
                        "event": {
                            "type": "app_mention",
                            "channel": "C12345678",
                            "user": "U12345678",
                            "text": "mention",
                            "ts": "1503435956.000001",
                            "channel_type": "channel"
                        }
                    }
                }),
            )
            .await;
            if let Some(ack) = next_json(&mut socket).await {
                ack_slot.lock().unwrap().push(ack);
            }
            send_json(
                &mut socket,
                message_envelope("E2", "U12345678", "C12345678", "msg", "1503435956.000002"),
            )
            .await;
            if let Some(ack) = next_json(&mut socket).await {
                ack_slot.lock().unwrap().push(ack);
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await;
    let http = http_fake(vec![auth_ok(), open_ok(&ws.url)]);
    let slack = slack_for_watch(&http.base);
    let mut watch = slack.watch();
    let event = timeout(Duration::from_secs(2), watch.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(event.text, "msg");
    wait_for_acks(&acks, 2).await;
}

#[tokio::test]
async fn watch_accepts_message_without_channel_type() {
    let acks = Arc::new(Mutex::new(Vec::new()));
    let ack_slot = Arc::clone(&acks);
    let ws = ws_fake(1, move |_, mut socket| {
        let ack_slot = Arc::clone(&ack_slot);
        async move {
            send_json(&mut socket, json!({"type": "hello"})).await;
            send_json(
                &mut socket,
                json!({
                    "envelope_id": "E1",
                    "type": "events_api",
                    "payload": {
                        "event": {
                            "type": "message",
                            "channel": "C12345678",
                            "user": "U12345678",
                            "text": "no_channel_type",
                            "ts": "1503435956.000247"
                        }
                    }
                }),
            )
            .await;
            if let Some(ack) = next_json(&mut socket).await {
                ack_slot.lock().unwrap().push(ack);
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await;
    let http = http_fake(vec![auth_ok(), open_ok(&ws.url)]);
    let slack = slack_for_watch(&http.base);
    let mut watch = slack.watch();
    let event = timeout(Duration::from_secs(2), watch.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(event.text, "no_channel_type");
    wait_for_acks(&acks, 1).await;
}

#[tokio::test]
async fn watch_accepts_message_when_thread_ts_equals_ts() {
    let acks = Arc::new(Mutex::new(Vec::new()));
    let ack_slot = Arc::clone(&acks);
    let ws = ws_fake(1, move |_, mut socket| {
        let ack_slot = Arc::clone(&ack_slot);
        async move {
            send_json(&mut socket, json!({"type": "hello"})).await;
            send_json(
                &mut socket,
                json!({
                    "envelope_id": "E1",
                    "type": "events_api",
                    "payload": {
                        "event": {
                            "type": "message",
                            "channel": "C12345678",
                            "user": "U12345678",
                            "text": "parent_ts",
                            "ts": "1503435956.000247",
                            "thread_ts": "1503435956.000247"
                        }
                    }
                }),
            )
            .await;
            if let Some(ack) = next_json(&mut socket).await {
                ack_slot.lock().unwrap().push(ack);
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await;
    let http = http_fake(vec![auth_ok(), open_ok(&ws.url)]);
    let slack = slack_for_watch(&http.base);
    let mut watch = slack.watch();
    let event = timeout(Duration::from_secs(2), watch.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(event.text, "parent_ts");
    wait_for_acks(&acks, 1).await;
}

#[tokio::test]
async fn watch_reconnects_on_oversized_frame() {
    let ws = ws_fake(2, |index, mut socket| async move {
        send_json(&mut socket, json!({"type": "hello"})).await;
        if index == 0 {
            let huge = "a".repeat(1024 * 1024 + 1024);
            send_json(
                &mut socket,
                message_envelope("E0", "U12345678", "C12345678", &huge, "1503435956.000001"),
            )
            .await;
            tokio::time::sleep(Duration::from_secs(1)).await;
            return;
        }
        send_json(
            &mut socket,
            message_envelope(
                "E1",
                "U12345678",
                "C12345678",
                "after_oversized",
                "1503435956.000002",
            ),
        )
        .await;
        let _ = next_json(&mut socket).await;
        tokio::time::sleep(Duration::from_millis(50)).await;
    })
    .await;
    let http = http_fake(vec![auth_ok(), open_ok(&ws.url), open_ok(&ws.url)]);
    let slack = slack_for_watch(&http.base);
    let mut watch = slack.watch();
    let event = timeout(Duration::from_secs(2), watch.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(event.text, "after_oversized");
    let open_calls = http
        .requests
        .lock()
        .unwrap()
        .iter()
        .filter(|req| req.path == "/apps.connections.open")
        .count();
    assert_eq!(open_calls, 2);
}

#[tokio::test]
async fn watch_reconnects_on_an_oversized_fragmented_message() {
    let ws = ws_fake(2, |index, mut socket| async move {
        send_json(&mut socket, json!({"type": "hello"})).await;
        if index == 0 {
            let huge = "a".repeat(1024 * 1024 + 1024);
            let payload =
                message_envelope("E0", "U12345678", "C12345678", &huge, "1503435956.000001")
                    .to_string();
            let bytes = payload.into_bytes();
            let mid = bytes.len() / 2;
            let first = bytes[..mid].to_vec();
            let second = bytes[mid..].to_vec();
            let _ = socket
                .send(Message::Frame(Frame::message(
                    first,
                    OpCode::Data(OpData::Text),
                    false,
                )))
                .await;
            let _ = socket
                .send(Message::Frame(Frame::message(
                    second,
                    OpCode::Data(OpData::Continue),
                    true,
                )))
                .await;
            tokio::time::sleep(Duration::from_secs(1)).await;
            return;
        }
        send_json(
            &mut socket,
            message_envelope(
                "E1",
                "U12345678",
                "C12345678",
                "after_fragmented",
                "1503435956.000002",
            ),
        )
        .await;
        let _ = next_json(&mut socket).await;
        tokio::time::sleep(Duration::from_millis(50)).await;
    })
    .await;
    let http = http_fake(vec![auth_ok(), open_ok(&ws.url), open_ok(&ws.url)]);
    let slack = slack_for_watch(&http.base);
    let mut watch = slack.watch();
    let event = timeout(Duration::from_secs(2), watch.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(event.text, "after_fragmented");
    let open_calls = http
        .requests
        .lock()
        .unwrap()
        .iter()
        .filter(|req| req.path == "/apps.connections.open")
        .count();
    assert_eq!(open_calls, 2);
}
