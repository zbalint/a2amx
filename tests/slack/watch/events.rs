use a2amx::chat::ChatWatch;
use futures_util::SinkExt;
use tokio_tungstenite::tungstenite::Message;

use super::*;

async fn first_event(envelopes: Vec<Value>) -> (Event, AckingServer, Watch) {
    let server = acking_server(envelopes).await;
    let http = http_fake(vec![auth_ok(), open_ok(server.ws_url())]);
    let slack = slack_for_watch(&http.base);
    let mut watch = slack.watch();
    let event = next_event(&mut watch).await;
    (event, server, watch)
}

#[tokio::test]
async fn watch_forwards_a_channel_message_and_acknowledges_it() {
    let server = acking_server(vec![message_envelope(
        "E1",
        "U12345678",
        "C12345678",
        "hello",
        "1503435956.000247",
    )])
    .await;
    let http = http_fake(vec![auth_ok(), open_ok(server.ws_url())]);
    let slack = slack_for_watch(&http.base);
    let mut watch = slack.watch();
    let event = timeout(Duration::from_secs(2), ChatWatch::recv(&mut watch))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(event.channel, "C12345678");
    assert_eq!(event.author, "U12345678");
    assert_eq!(event.text, "hello");
    server.wait_for_acks(1).await;
    assert_eq!(server.acks().as_slice(), &[json!({"envelope_id": "E1"})]);
}

#[tokio::test]
async fn watch_converts_ts_to_microseconds() {
    let (event, _server, _watch) = first_event(vec![message_envelope(
        "E1",
        "U12345678",
        "C12345678",
        "hi",
        "1503435956.000247",
    )])
    .await;
    assert_eq!(event.message_id, 1503435956000247);
}

#[tokio::test]
async fn ts_parse_rejects_bad_shapes() {
    let bad = [
        "1503435956",
        "1503435956.00024",
        "1503435956.0002470",
        "+1.000000",
        " 1.000000",
        "100000000000.000000",
        "12345678901234.000000",
        "18446744073709.551615",
    ];
    let mut envelopes: Vec<Value> = bad
        .iter()
        .enumerate()
        .map(|(idx, ts)| {
            let id = format!("BAD{idx}");
            message_envelope(&id, "U12345678", "C12345678", "bad", ts)
        })
        .collect();
    envelopes.push(message_envelope(
        "GOOD",
        "U12345678",
        "C12345678",
        "good",
        "1503435956.000247",
    ));
    let (event, server, _watch) = first_event(envelopes).await;
    assert_eq!(event.text, "good");
    server.wait_for_acks(9).await;
    assert_eq!(server.acks().len(), 9);
}

#[tokio::test]
async fn watch_ignores_subtypes_bots_threads_and_own_messages() {
    let (event, server, _watch) = first_event(vec![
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
        message_envelope("E7", "U12345678", "C12345678", "valid", "1503435956.000007"),
    ])
    .await;
    assert_eq!(event.text, "valid");
    server.wait_for_acks(7).await;
    assert_eq!(server.acks().len(), 7);
}

#[tokio::test]
async fn watch_rejects_bad_ids_and_empty_text() {
    let (event, server, _watch) = first_event(vec![
        message_envelope("E1", "U12345678", "D12345678", "hi", "1503435956.000001"),
        message_envelope("E2", "x", "C12345678", "hi", "1503435956.000002"),
        json!({
            "envelope_id": "E3",
            "type": "events_api",
            "payload": {"event": {"type": "message", "channel": "C12345678", "user": "U12345678", "ts": "1503435956.000003"}}
        }),
        message_envelope("E4", "U12345678", "C12345678", "", "1503435956.000004"),
        message_envelope("E5", "U12345678", "C12345678", "ok", "1503435956.000005"),
    ])
    .await;
    assert_eq!(event.text, "ok");
    server.wait_for_acks(5).await;
    assert_eq!(server.acks().len(), 5);
}

#[tokio::test]
async fn watch_unescapes_the_three_entities_once() {
    let (event, _server, _watch) = first_event(vec![message_envelope(
        "E1",
        "U12345678",
        "C12345678",
        "a &amp;lt; &lt;b&gt; &amp;",
        "1503435956.000247",
    )])
    .await;
    assert_eq!(event.text, "a &lt; <b> &");
}

#[tokio::test]
async fn watch_acknowledges_envelopes_of_other_types_and_ignores_them() {
    let (event, server, _watch) = first_event(vec![
        json!({"envelope_id": "CMD1", "type": "slash_commands", "payload": {"command": "/test"}}),
        message_envelope("E2", "U12345678", "C12345678", "after", "1503435956.000247"),
    ])
    .await;
    assert_eq!(event.text, "after");
    server.wait_for_acks(2).await;
    assert_eq!(
        server.acks().as_slice(),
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
    let event = next_event(&mut watch).await;
    assert_eq!(event.text, "ok");
}

#[tokio::test]
async fn watch_ignores_non_message_event_types() {
    let (event, server, _watch) = first_event(vec![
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
        message_envelope("E2", "U12345678", "C12345678", "msg", "1503435956.000002"),
    ])
    .await;
    assert_eq!(event.text, "msg");
    server.wait_for_acks(2).await;
}

#[tokio::test]
async fn watch_accepts_message_without_channel_type() {
    let (event, server, _watch) = first_event(vec![json!({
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
    })])
    .await;
    assert_eq!(event.text, "no_channel_type");
    server.wait_for_acks(1).await;
}

#[tokio::test]
async fn watch_accepts_message_when_thread_ts_equals_ts() {
    let (event, server, _watch) = first_event(vec![json!({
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
    })])
    .await;
    assert_eq!(event.text, "parent_ts");
    server.wait_for_acks(1).await;
}
