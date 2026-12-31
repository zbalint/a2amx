mod credentials;
mod events;
mod reconnect;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use a2amx::gateway::Event;
use a2amx::slack::{AppToken, BotToken, Slack, SlackConfig, Watch};
use serde_json::{Value, json};
use tokio::time::timeout;

use crate::common::fake_discord::{
    HttpFake, HttpReply, WsFake, http_fake, next_json, send_json, ws_fake,
};

fn base_config(api_base: &str) -> SlackConfig {
    let mut config = SlackConfig::new(
        BotToken::new("xoxb-test-token".into()),
        AppToken::new("xapp-test-token".into()),
        "T12345678".into(),
    );
    config.api_base = api_base.to_owned();
    config
}

fn secret_config() -> SlackConfig {
    SlackConfig::new(
        BotToken::new("xoxb-secret-bot".into()),
        AppToken::new("xapp-secret-app".into()),
        "T12345678".into(),
    )
}

pub(super) fn watch_config(api_base: &str) -> SlackConfig {
    let mut config = base_config(api_base);
    config.reconnect_base = Duration::from_millis(10);
    config.reconnect_max = Duration::from_millis(40);
    config.stable_after = Duration::from_secs(30);
    config.ping_every = Duration::from_secs(30);
    config.request_timeout = Duration::from_secs(1);
    config
}

pub(super) fn slack_for_watch(api_base: &str) -> Slack {
    Slack::new(watch_config(api_base))
}

pub(super) async fn next_event(watch: &mut Watch) -> Event {
    timeout(Duration::from_secs(2), watch.recv())
        .await
        .unwrap()
        .unwrap()
}

async fn next_error(watch: &mut Watch) -> String {
    timeout(Duration::from_secs(30), watch.recv())
        .await
        .unwrap()
        .unwrap_err()
        .to_string()
}

pub(super) fn connections_opened(http: &HttpFake) -> usize {
    http.requests
        .lock()
        .unwrap()
        .iter()
        .filter(|req| req.path == "/apps.connections.open")
        .count()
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

/// Ordinary channel message from `U12345678` in `C12345678`.
pub(super) fn message_envelope(envelope_id: &str, text: &str, ts: &str) -> Value {
    json!({
        "envelope_id": envelope_id,
        "type": "events_api",
        "accepts_response_payload": false,
        "payload": {
            "type": "event_callback",
            "event": {
                "type": "message",
                "channel": "C12345678",
                "user": "U12345678",
                "text": text,
                "ts": ts,
                "channel_type": "channel"
            }
        }
    })
}

pub(super) struct AckingServer {
    ws: WsFake,
    acks: Arc<Mutex<Vec<Value>>>,
}

impl AckingServer {
    pub(super) fn ws_url(&self) -> &str {
        &self.ws.url
    }

    pub(super) async fn wait_for_acks(&self, count: usize) {
        timeout(Duration::from_secs(30), async {
            while self.acks.lock().unwrap().len() < count {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
        })
        .await
        .unwrap();
    }

    pub(super) fn acks(&self) -> Vec<Value> {
        self.acks.lock().unwrap().clone()
    }
}

pub(super) async fn acking_server(envelopes: Vec<Value>) -> AckingServer {
    let acks = Arc::new(Mutex::new(Vec::new()));
    let ack_slot = Arc::clone(&acks);
    let ws = ws_fake(1, move |_, mut socket| {
        let ack_slot = Arc::clone(&ack_slot);
        let envelopes = envelopes.clone();
        async move {
            send_json(&mut socket, json!({"type": "hello"})).await;
            for envelope in envelopes {
                send_json(&mut socket, envelope).await;
                if let Some(ack) = next_json(&mut socket).await {
                    ack_slot.lock().unwrap().push(ack);
                }
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    })
    .await;
    AckingServer { ws, acks }
}
