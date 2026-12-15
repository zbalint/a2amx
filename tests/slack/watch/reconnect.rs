use std::time::Instant;

use futures_util::SinkExt;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::protocol::CloseFrame;
use tokio_tungstenite::tungstenite::protocol::frame::Frame;
use tokio_tungstenite::tungstenite::protocol::frame::coding::{CloseCode, Data as OpData, OpCode};

use crate::common::fake_discord::next_raw_frame;

use super::*;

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
    let event = next_event(&mut watch).await;
    assert_eq!(event.text, "second");
    assert_eq!(connections_opened(&http), 2);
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
    let event = next_event(&mut watch).await;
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
    let mut config = base_config(&http.base);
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
    let mut config = base_config(&http.base);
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
    let err = next_error(&mut watch).await;
    assert_eq!(err, "Slack Socket Mode is disabled for this app");
    tokio::time::sleep(Duration::from_millis(50)).await;
    assert_eq!(connections_opened(&http), 1);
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
    let mut config = base_config(&http.base);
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

    let e1 = next_event(&mut watch).await;
    let e2 = next_event(&mut watch).await;
    let e3 = next_event(&mut watch).await;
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
    assert_eq!(connections_opened(&http), 2);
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
    let mut config = base_config(&http.base);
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
    let mut config = base_config(&http.base);
    config.reconnect_base = Duration::from_millis(10);
    config.request_timeout = Duration::from_millis(60);
    config.ping_every = Duration::from_secs(30);
    let mut watch = Slack::new(config).watch();
    let event = timeout(Duration::from_millis(700), watch.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(event.text, "after_timeout");
    assert_eq!(connections_opened(&http), 2);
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
    let event = next_event(&mut watch).await;
    assert_eq!(event.text, "after_oversized");
    assert_eq!(connections_opened(&http), 2);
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
    let event = next_event(&mut watch).await;
    assert_eq!(event.text, "after_fragmented");
    assert_eq!(connections_opened(&http), 2);
}
