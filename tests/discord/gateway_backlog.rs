use super::*;
use common::fake_discord::{next_raw_frame, ws_config};

async fn wait_for_slot<T: Clone>(slot: &Mutex<Option<T>>, deadline: Duration) -> T {
    timeout(deadline, async {
        loop {
            if let Some(value) = slot.lock().unwrap().clone() {
                break value;
            }
            tokio::time::sleep(Duration::from_millis(2)).await;
        }
    })
    .await
    .unwrap()
}

fn message_create(sequence: u64) -> Value {
    json!({
        "op": 0,
        "s": sequence,
        "t": "MESSAGE_CREATE",
        "d": {
            "guild_id": "123",
            "id": sequence.to_string(),
            "channel_id": "1",
            "author": {"id": "a"},
            "content": sequence.to_string()
        }
    })
}

async fn read_close_frame<S>(socket: &mut WebSocketStream<S>) -> (u16, String)
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    while let Some(frame) = next_raw_frame(socket).await {
        if let Message::Close(Some(frame)) = frame {
            return (u16::from(frame.code), frame.reason.to_string());
        }
    }
    panic!("expected close frame");
}

#[tokio::test]
async fn queue_overflow_closes_with_code_4000_and_reason_event_queue_full() {
    let closed = Arc::new(Mutex::new(None));
    let closed_slot = Arc::clone(&closed);
    let fake = ws_fake(1, move |_index, mut socket| {
        let closed_slot = Arc::clone(&closed_slot);
        async move {
            hello(&mut socket, 1000).await;
            let identify = next_json(&mut socket).await.unwrap();
            assert_eq!(identify["op"], 2);
            send_json(
                &mut socket,
                json!({"op":0,"s":1,"t":"READY","d":{"session_id":"session"}}),
            )
            .await;
            for sequence in 2..=6 {
                send_json(&mut socket, message_create(sequence)).await;
            }
            *closed_slot.lock().unwrap() = Some(read_close_frame(&mut socket).await);
        }
    })
    .await;
    let mut config = DiscordConfig::new(Token::new("token".into()), "123".into());
    config.gateway_url = fake.url.clone();
    config.queue = 2;
    config.reconnect_base = Duration::from_millis(1);
    config.identify_gap = Duration::from_millis(1);
    config.stable_after = Duration::from_secs(30);
    let discord = Discord::new(config);
    let _watch = discord.watch();
    let (code, reason) = wait_for_slot(&closed, Duration::from_secs(30)).await;
    assert_eq!(code, 4000);
    assert_eq!(reason, "event queue full");
}

async fn run_ignored_dispatch_behind_backlog(ignored_dispatch: Value) -> Value {
    let resume = Arc::new(Mutex::new(None));
    let resume_slot = Arc::clone(&resume);
    let fake = ws_fake(2, move |index, mut socket| {
        let resume_slot = Arc::clone(&resume_slot);
        let ignored_dispatch = ignored_dispatch.clone();
        async move {
            hello(&mut socket, 1000).await;
            let handshake = next_json(&mut socket).await.unwrap();
            if index == 0 {
                assert_eq!(handshake["op"], 2);
                send_json(
                    &mut socket,
                    json!({"op":0,"s":1,"t":"READY","d":{"session_id":"session"}}),
                )
                .await;
                for sequence in 2..=3 {
                    send_json(&mut socket, message_create(sequence)).await;
                }
                send_json(&mut socket, ignored_dispatch).await;
                let _ = socket.send(Message::Close(None)).await;
            } else {
                *resume_slot.lock().unwrap() = Some(handshake);
                let _ = socket
                    .send(Message::Close(Some(CloseFrame {
                        code: tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode::from(4004_u16),
                        reason: "auth".into(),
                    })))
                    .await;
            }
        }
    })
    .await;
    let mut config = DiscordConfig::new(Token::new("token".into()), "123".into());
    config.gateway_url = fake.url.clone();
    config.queue = 1;
    config.reconnect_base = Duration::from_millis(1);
    config.identify_gap = Duration::from_millis(1);
    config.stable_after = Duration::from_secs(30);
    let discord = Discord::new(config);
    let _watch = discord.watch();
    wait_for_slot(&resume, Duration::from_secs(30)).await
}

#[tokio::test]
async fn ignored_dispatch_behind_a_waiting_event_does_not_advance_resume() {
    let resume =
        run_ignored_dispatch_behind_backlog(json!({"op":0,"s":4,"t":"CHANNEL_CREATE","d":{}}))
            .await;
    assert_eq!(resume["op"], 6);
    assert_eq!(resume["d"]["seq"], 2);
}

#[tokio::test]
async fn ignored_dispatch_behind_a_waiting_event_does_not_advance_resume_filtered_message() {
    let resume = run_ignored_dispatch_behind_backlog(json!({
        "op": 0,
        "s": 4,
        "t": "MESSAGE_CREATE",
        "d": {
            "guild_id": "other",
            "id": "4",
            "channel_id": "1",
            "author": {"id": "a"},
            "content": "other"
        }
    }))
    .await;
    assert_eq!(resume["op"], 6);
    assert_eq!(resume["d"]["seq"], 2);
}

#[tokio::test]
async fn invalid_session_resumable_resumes_the_same_session() {
    let resume = Arc::new(Mutex::new(None));
    let resume_slot = Arc::clone(&resume);
    let fake = ws_fake(2, move |index, mut socket| {
        let resume_slot = Arc::clone(&resume_slot);
        async move {
            hello(&mut socket, 1000).await;
            let handshake = next_json(&mut socket).await.unwrap();
            if index == 0 {
                assert_eq!(handshake["op"], 2);
                send_json(
                    &mut socket,
                    json!({"op":0,"s":1,"t":"READY","d":{"session_id":"S"}}),
                )
                .await;
                send_json(&mut socket, json!({"op":9,"d":true})).await;
            } else {
                *resume_slot.lock().unwrap() = Some(handshake);
                let _ = socket
                    .send(Message::Close(Some(CloseFrame {
                        code: tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode::from(4004_u16),
                        reason: "auth".into(),
                    })))
                    .await;
            }
        }
    })
    .await;
    let discord = discord_for_ws(&fake.url, "123");
    let _watch = discord.watch();
    let resume = wait_for_slot(&resume, Duration::from_secs(30)).await;
    assert_eq!(resume["op"], 6);
    assert_eq!(resume["d"]["session_id"], "S");
}

#[tokio::test]
async fn heartbeat_close_carries_reason_heartbeat_not_acknowledged() {
    let closed = Arc::new(Mutex::new(None));
    let closed_slot = Arc::clone(&closed);
    let fake = ws_fake(1, move |_index, mut socket| {
        let closed_slot = Arc::clone(&closed_slot);
        async move {
            hello(&mut socket, 5).await;
            let _ = next_json(&mut socket).await.unwrap();
            send_json(
                &mut socket,
                json!({"op":0,"s":1,"t":"READY","d":{"session_id":"session"}}),
            )
            .await;
            *closed_slot.lock().unwrap() = Some(read_close_frame(&mut socket).await);
        }
    })
    .await;
    let discord = discord_for_ws(&fake.url, "123");
    let _watch = discord.watch();
    let (code, reason) = wait_for_slot(&closed, Duration::from_secs(30)).await;
    assert_eq!(code, 4000);
    assert_eq!(reason, "heartbeat not acknowledged");
}

#[tokio::test]
async fn server_heartbeat_request_without_ack_ends_in_zombie_close() {
    let closed = Arc::new(Mutex::new(None));
    let closed_slot = Arc::clone(&closed);
    let fake = ws_fake(1, move |_index, mut socket| {
        let closed_slot = Arc::clone(&closed_slot);
        async move {
            hello(&mut socket, 500).await;
            let identify = next_json(&mut socket).await.unwrap();
            assert_eq!(identify["op"], 2);
            send_json(
                &mut socket,
                json!({"op":0,"s":1,"t":"READY","d":{"session_id":"session"}}),
            )
            .await;
            send_json(&mut socket, json!({"op":1,"d":null})).await;
            let first = next_raw_frame(&mut socket).await.unwrap();
            let Message::Text(text) = first else {
                panic!("expected heartbeat text frame, got {first:?}");
            };
            let value: Value = serde_json::from_str(&text).unwrap();
            assert_eq!(value["op"], 1);
            let second = next_raw_frame(&mut socket).await.unwrap();
            if let Message::Close(Some(frame)) = second {
                *closed_slot.lock().unwrap() = Some(u16::from(frame.code));
            } else {
                panic!("expected close 4000 after unacknowledged op 1, got {second:?}");
            }
        }
    })
    .await;
    let mut config = ws_config(&fake.url, "123");
    config.first_heartbeat_delay = Some(Duration::from_millis(250));
    let discord = Discord::new(config);
    let _watch = discord.watch();
    let code = wait_for_slot(&closed, Duration::from_secs(30)).await;
    assert_eq!(code, 4000);
}

#[tokio::test]
async fn first_heartbeat_waits_the_configured_delay() {
    let elapsed = Arc::new(Mutex::new(None));
    let elapsed_slot = Arc::clone(&elapsed);
    let fake = ws_fake(1, move |_index, mut socket| {
        let elapsed_slot = Arc::clone(&elapsed_slot);
        async move {
            hello(&mut socket, 800).await;
            let identify = next_raw_frame(&mut socket).await.unwrap();
            let identified_at = Instant::now();
            let Message::Text(text) = identify else {
                panic!("expected identify text frame");
            };
            let identify: Value = serde_json::from_str(&text).unwrap();
            assert_eq!(identify["op"], 2);
            send_json(
                &mut socket,
                json!({"op":0,"s":1,"t":"READY","d":{"session_id":"session"}}),
            )
            .await;
            let first = next_raw_frame(&mut socket).await.unwrap();
            *elapsed_slot.lock().unwrap() = Some((identified_at.elapsed(), first));
        }
    })
    .await;
    let mut config = ws_config(&fake.url, "123");
    config.first_heartbeat_delay = Some(Duration::from_millis(300));
    let _watch = Discord::new(config).watch();
    let (elapsed, first) = wait_for_slot(&elapsed, Duration::from_secs(1)).await;
    assert!(elapsed >= Duration::from_millis(250));
    assert!(elapsed <= Duration::from_millis(550));
    let Message::Text(text) = first else {
        panic!("expected heartbeat text frame, got {first:?}");
    };
    let value: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(value["op"], 1);
}

#[tokio::test]
async fn heartbeat_after_the_first_repeats_every_interval() {
    let gap = Arc::new(Mutex::new(None));
    let gap_slot = Arc::clone(&gap);
    let fake = ws_fake(1, move |_index, mut socket| {
        let gap_slot = Arc::clone(&gap_slot);
        async move {
            hello(&mut socket, 200).await;
            let identify = next_raw_frame(&mut socket).await.unwrap();
            let Message::Text(text) = identify else {
                panic!("expected identify text frame");
            };
            let identify: Value = serde_json::from_str(&text).unwrap();
            assert_eq!(identify["op"], 2);
            send_json(
                &mut socket,
                json!({"op":0,"s":1,"t":"READY","d":{"session_id":"session"}}),
            )
            .await;
            let first = next_raw_frame(&mut socket).await.unwrap();
            let first_received = Instant::now();
            send_json(&mut socket, json!({"op":11,"d":null})).await;
            let second = next_raw_frame(&mut socket).await.unwrap();
            let second_received = Instant::now();
            *gap_slot.lock().unwrap() = Some((
                second_received.duration_since(first_received),
                first,
                second,
            ));
        }
    })
    .await;
    let mut config = ws_config(&fake.url, "123");
    config.first_heartbeat_delay = Some(Duration::from_millis(50));
    let _watch = Discord::new(config).watch();
    let (gap, first, second) = wait_for_slot(&gap, Duration::from_secs(1)).await;
    assert!(gap >= Duration::from_millis(150));
    assert!(gap <= Duration::from_millis(450));
    for frame in [first, second] {
        let Message::Text(text) = frame else {
            panic!("expected heartbeat text frame, got {frame:?}");
        };
        let value: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(value["op"], 1);
    }
}

async fn serve_backlog_first_connection(
    socket: &mut WebSocketStream<tokio::net::TcpStream>,
    ready_to_recv: Arc<tokio::sync::Notify>,
    drained: Arc<tokio::sync::Notify>,
) {
    hello(socket, 1000).await;
    let identify = next_json(socket).await.unwrap();
    assert_eq!(identify["op"], 2);
    send_json(
        socket,
        json!({"op":0,"s":1,"t":"READY","d":{"session_id":"session"}}),
    )
    .await;
    for sequence in 2..=5 {
        send_json(socket, message_create(sequence)).await;
    }
    send_json(socket, json!({"op":1,"d":null})).await;
    while let Some(value) = next_json(socket).await {
        if value["op"] == 1 {
            break;
        }
    }
    ready_to_recv.notify_one();
    drained.notified().await;
    let _ = socket.send(Message::Close(None)).await;
}

async fn serve_backlog_replayed_connection(
    socket: &mut WebSocketStream<tokio::net::TcpStream>,
    resume: Arc<Mutex<Option<Value>>>,
) {
    hello(socket, 1000).await;
    let handshake = next_json(socket).await.unwrap();
    *resume.lock().unwrap() = Some(handshake);
    let _ = socket
        .send(Message::Close(Some(CloseFrame {
            code: tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode::from(
                4004_u16,
            ),
            reason: "auth".into(),
        })))
        .await;
}

#[tokio::test]
async fn backlog_drains_in_arrival_order() {
    let resume = Arc::new(Mutex::new(None));
    let resume_slot = Arc::clone(&resume);
    let ready_to_recv = Arc::new(tokio::sync::Notify::new());
    let ready_slot = Arc::clone(&ready_to_recv);
    let drained = Arc::new(tokio::sync::Notify::new());
    let drained_slot = Arc::clone(&drained);
    let fake = ws_fake(2, move |index, mut socket| {
        let resume_slot = Arc::clone(&resume_slot);
        let ready_slot = Arc::clone(&ready_slot);
        let drained_slot = Arc::clone(&drained_slot);
        async move {
            if index == 0 {
                serve_backlog_first_connection(&mut socket, ready_slot, drained_slot).await;
            } else {
                serve_backlog_replayed_connection(&mut socket, resume_slot).await;
            }
        }
    })
    .await;
    let mut config = DiscordConfig::new(Token::new("token".into()), "123".into());
    config.gateway_url = fake.url.clone();
    config.queue = 2;
    config.reconnect_base = Duration::from_millis(1);
    config.identify_gap = Duration::from_millis(1);
    config.stable_after = Duration::from_secs(30);
    config.first_heartbeat_delay = Some(Duration::from_secs(30));
    let discord = Discord::new(config);
    let mut watch = discord.watch();
    timeout(Duration::from_secs(30), ready_to_recv.notified())
        .await
        .unwrap();
    let mut ids = Vec::new();
    for _ in 0..4 {
        let event = timeout(Duration::from_secs(30), watch.recv())
            .await
            .unwrap()
            .unwrap();
        ids.push(event.message_id);
    }
    assert_eq!(ids, vec![2, 3, 4, 5]);
    drained.notify_one();
    let resume = wait_for_slot(&resume, Duration::from_secs(30)).await;
    assert_eq!(resume["op"], 6);
    assert_eq!(resume["d"]["seq"], 5);
}

#[tokio::test]
async fn non_json_text_frame_is_ignored_on_the_same_connection() {
    let connections = Arc::new(AtomicUsize::new(0));
    let connections_slot = Arc::clone(&connections);
    let fake = ws_fake(1, move |index, mut socket| {
        let connections_slot = Arc::clone(&connections_slot);
        async move {
            assert_eq!(index, 0);
            connections_slot.fetch_add(1, Ordering::SeqCst);
            hello(&mut socket, 1000).await;
            let identify = next_json(&mut socket).await.unwrap();
            assert_eq!(identify["op"], 2);
            send_json(
                &mut socket,
                json!({"op":0,"s":1,"t":"READY","d":{"session_id":"session"}}),
            )
            .await;
            socket.send(Message::Text("not json".into())).await.unwrap();
            send_json(
                &mut socket,
                json!({
                    "op": 0,
                    "s": 2,
                    "t": "MESSAGE_CREATE",
                    "d": {
                        "guild_id": "123",
                        "id": "99",
                        "channel_id": "1",
                        "author": {"id": "a"},
                        "content": "still-here"
                    }
                }),
            )
            .await;
            let _ = next_raw_frame(&mut socket).await;
        }
    })
    .await;
    let discord = discord_for_ws(&fake.url, "123");
    let mut watch = discord.watch();
    let event = timeout(Duration::from_secs(30), watch.recv())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(event.message_id, 99);
    assert_eq!(event.text, "still-here");
    assert_eq!(connections.load(Ordering::SeqCst), 1);
}
