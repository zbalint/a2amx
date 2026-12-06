use std::sync::{Arc, Mutex};
use std::time::Duration;

use a2amx::slack::{Slack, SlackConfig};
use serde_json::{Value, json};
use tokio::sync::Notify;
use tokio::time::timeout;

use crate::common::fake_discord::{HttpReply, http_fake, next_json, send_json, ws_fake};

fn slack_for_watch(api_base: &str) -> Slack {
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

fn auth_ok() -> HttpReply {
    HttpReply::json(
        200,
        json!({"ok": true, "team_id": "T12345678", "user_id": "UBOT12345"}),
    )
}

fn open_ok(ws_url: &str) -> HttpReply {
    HttpReply::json(200, json!({"ok": true, "url": ws_url}))
}

fn message_envelope(envelope_id: &str, text: &str) -> Value {
    json!({
        "envelope_id": envelope_id,
        "type": "events_api",
        "payload": {
            "type": "event_callback",
            "event": {
                "type": "message",
                "channel": "C12345678",
                "user": "U12345678",
                "text": text,
                "ts": "1503435956.000247",
                "channel_type": "channel"
            }
        }
    })
}

#[tokio::test]
async fn events_api_envelope_without_envelope_id_is_not_forwarded() {
    let acks = Arc::new(Mutex::new(Vec::new()));
    let ack_slot = Arc::clone(&acks);
    let ws = ws_fake(1, move |_, mut socket| {
        let ack_slot = Arc::clone(&ack_slot);
        async move {
            send_json(&mut socket, json!({"type": "hello"})).await;
            let mut missing_id = message_envelope("ignored", "ignored");
            missing_id.as_object_mut().unwrap().remove("envelope_id");
            send_json(&mut socket, missing_id).await;
            send_json(&mut socket, message_envelope("E2", "forwarded")).await;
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
    assert_eq!(event.text, "forwarded");
    tokio::time::sleep(Duration::from_millis(20)).await;
    assert_eq!(
        acks.lock().unwrap().as_slice(),
        &[json!({"envelope_id": "E2"})]
    );
}

fn required_part_cases() -> [Value; 5] {
    let mut wrong_type = message_envelope("M1", "wrong type");
    wrong_type["type"] = json!("other");

    let mut top_level_event = message_envelope("M2", "top level");
    let event = top_level_event["payload"]["event"].take();
    top_level_event.as_object_mut().unwrap().remove("payload");
    top_level_event["event"] = event;

    let mut no_ts = message_envelope("M3", "no ts");
    no_ts["payload"]["event"]
        .as_object_mut()
        .unwrap()
        .remove("ts");

    let mut no_user = message_envelope("M4", "no user");
    no_user["payload"]["event"]
        .as_object_mut()
        .unwrap()
        .remove("user");

    let mut no_channel = message_envelope("M5", "no channel");
    no_channel["payload"]["event"]
        .as_object_mut()
        .unwrap()
        .remove("channel");

    [wrong_type, top_level_event, no_ts, no_user, no_channel]
}

#[tokio::test]
async fn envelope_missing_a_required_part_is_acknowledged_and_not_forwarded() {
    let acks = Arc::new(Mutex::new(Vec::new()));
    let done = Arc::new(Notify::new());
    let ack_slot = Arc::clone(&acks);
    let done_slot = Arc::clone(&done);
    let ws = ws_fake(1, move |_, mut socket| {
        let ack_slot = Arc::clone(&ack_slot);
        let done_slot = Arc::clone(&done_slot);
        async move {
            send_json(&mut socket, json!({"type": "hello"})).await;

            for envelope in required_part_cases()
                .into_iter()
                .chain([message_envelope("GOOD", "valid")])
            {
                send_json(&mut socket, envelope).await;
            }

            for _ in 0..6 {
                let ack = next_json(&mut socket).await.unwrap();
                ack_slot.lock().unwrap().push(ack);
            }
            done_slot.notify_one();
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
    timeout(Duration::from_secs(2), done.notified())
        .await
        .unwrap();
    assert_eq!(
        acks.lock().unwrap().as_slice(),
        &[
            json!({"envelope_id": "M1"}),
            json!({"envelope_id": "M2"}),
            json!({"envelope_id": "M3"}),
            json!({"envelope_id": "M4"}),
            json!({"envelope_id": "M5"}),
            json!({"envelope_id": "GOOD"}),
        ]
    );
}

#[tokio::test]
async fn non_object_json_frame_keeps_the_connection() {
    let second_reached = Arc::new(Mutex::new(false));
    let second_slot = Arc::clone(&second_reached);
    let ws = ws_fake(2, move |index, mut socket| {
        let second_slot = Arc::clone(&second_slot);
        async move {
            if index == 1 {
                *second_slot.lock().unwrap() = true;
                send_json(&mut socket, json!({"type": "hello"})).await;
                send_json(&mut socket, message_envelope("E2", "after")).await;
                let _ = next_json(&mut socket).await;
                tokio::time::sleep(Duration::from_millis(100)).await;
                return;
            }
            send_json(&mut socket, json!({"type": "hello"})).await;
            send_json(&mut socket, json!([1])).await;
            send_json(&mut socket, message_envelope("E1", "after")).await;
            let _ = next_json(&mut socket).await;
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
    assert!(!*second_reached.lock().unwrap());
}
