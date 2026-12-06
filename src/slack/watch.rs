use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message;

use crate::chat_ws;
use crate::config::AllowedBot;
use crate::gateway::Event;

use super::{Slack, SlackError, valid_channel_id, valid_id};

pub struct Watch {
    receiver: mpsc::Receiver<Event>,
    state: Arc<WatchState>,
    handle: Option<tokio::task::JoinHandle<()>>,
    terminal: Option<String>,
}

impl Watch {
    pub(super) fn start(slack: Slack) -> Self {
        let capacity = slack.config.queue.max(1);
        let (sender, receiver) = mpsc::channel(capacity);
        let state = Arc::new(WatchState {
            fatal: Mutex::new(None),
        });
        let task_state = Arc::clone(&state);
        let handle = tokio::spawn(async move {
            run_watch(slack, sender, task_state).await;
        });
        Self {
            receiver,
            state,
            handle: Some(handle),
            terminal: None,
        }
    }

    pub async fn recv(&mut self) -> anyhow::Result<Event> {
        if let Some(message) = &self.terminal {
            return Err(anyhow::anyhow!("{message}"));
        }
        match self.receiver.recv().await {
            Some(event) => Ok(event),
            None => {
                let message = self
                    .state
                    .fatal
                    .lock()
                    .ok()
                    .and_then(|value| value.clone())
                    .unwrap_or_else(|| "Slack gateway task ended".into());
                self.terminal = Some(message.clone());
                Err(anyhow::anyhow!("{message}"))
            }
        }
    }
}

impl crate::chat::ChatWatch for Watch {
    async fn recv(&mut self) -> anyhow::Result<Event> {
        Watch::recv(self).await
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        if let Some(handle) = self.handle.take() {
            handle.abort();
        }
    }
}

struct WatchState {
    fatal: Mutex<Option<String>>,
}

enum Outcome {
    Fatal(String),
    Transient,
    Closed,
}

impl From<SlackError> for Outcome {
    fn from(error: SlackError) -> Self {
        match error {
            SlackError::Api(code) if is_fatal_api_code(&code) => {
                Self::Fatal(format!("Slack rejected the token: {code}"))
            }
            _ => Self::Transient,
        }
    }
}

pub fn valid_socket_url(url: &str, api_base: &str) -> bool {
    let Some((scheme, _)) = chat_ws::url_parts(url) else {
        return false;
    };
    let Some((host, _)) = chat_ws::url_host_port(url) else {
        return false;
    };
    match scheme {
        "wss" => host == "slack.com" || host.ends_with(".slack.com"),
        "ws" => {
            api_base.starts_with("http://")
                && chat_ws::url_parts(api_base).is_some_and(|(base_scheme, base_host)| {
                    base_scheme == "http" && host == base_host
                })
        }
        _ => false,
    }
}

async fn run_watch(slack: Slack, sender: mpsc::Sender<Event>, state: Arc<WatchState>) {
    let mut bot_user_id: Option<String> = None;
    let mut backoff: u32 = 0;
    loop {
        let started = Instant::now();
        match run_pass(&slack, &sender, &mut bot_user_id).await {
            Outcome::Fatal(message) => {
                set_fatal(&state, message);
                return;
            }
            Outcome::Closed => return,
            Outcome::Transient => {
                let stable = started.elapsed() >= slack.config.stable_after;
                let exponent = if stable {
                    backoff = 0;
                    0
                } else {
                    let current = backoff;
                    backoff = current.saturating_add(1);
                    current
                };
                let wait = chat_ws::backoff_duration(
                    slack.config.reconnect_base,
                    exponent,
                    slack.config.reconnect_max,
                );
                tokio::time::sleep(wait).await;
            }
        }
    }
}

fn set_fatal(state: &WatchState, message: String) {
    if let Ok(mut slot) = state.fatal.lock() {
        *slot = Some(message);
    }
}

async fn run_pass(
    slack: &Slack,
    sender: &mpsc::Sender<Event>,
    bot_user_id: &mut Option<String>,
) -> Outcome {
    if bot_user_id.is_none() {
        let identity = match slack.auth_test().await.map_err(Outcome::from) {
            Ok(identity) => identity,
            Err(outcome) => return outcome,
        };
        *bot_user_id = Some(identity.user_id);
    }
    let Some(own_user_id) = bot_user_id.as_deref() else {
        return Outcome::Transient;
    };
    let url = match slack.open_connection().await.map_err(Outcome::from) {
        Ok(url) => url,
        Err(outcome) => return outcome,
    };
    let socket =
        match tokio::time::timeout(slack.config.request_timeout, connect_and_hello(&url)).await {
            Ok(Ok(socket)) => socket,
            Ok(Err(outcome)) => return outcome,
            Err(_) => return Outcome::Transient,
        };
    let mut connection = Connection {
        sender,
        own_user_id,
        allowed_bots: &slack.config.allowed_bots,
        socket,
    };
    connection
        .run(slack.config.ping_every.max(Duration::from_millis(1)))
        .await
}

async fn connect_and_hello(url: &str) -> Result<chat_ws::Socket, Outcome> {
    let mut socket = chat_ws::connect(url)
        .await
        .map_err(|_| Outcome::Transient)?;
    while let Some(message) = socket.next().await {
        match message {
            Ok(Message::Text(text)) => {
                let Ok(value) = serde_json::from_str::<Value>(&text) else {
                    return Err(Outcome::Transient);
                };
                if value.is_object() && value.get("type").and_then(Value::as_str) == Some("hello") {
                    return Ok(socket);
                }
                return Err(Outcome::Transient);
            }
            Ok(Message::Ping(_) | Message::Pong(_)) => {}
            Ok(_) | Err(_) => return Err(Outcome::Transient),
        }
    }
    Err(Outcome::Transient)
}

struct Connection<'a> {
    sender: &'a mpsc::Sender<Event>,
    own_user_id: &'a str,
    allowed_bots: &'a [AllowedBot],
    socket: chat_ws::Socket,
}

impl Connection<'_> {
    async fn run(&mut self, ping_every: Duration) -> Outcome {
        let stale_limit = ping_every.saturating_mul(3);
        let mut last_activity = tokio::time::Instant::now();
        let mut ping_interval =
            tokio::time::interval_at(tokio::time::Instant::now() + ping_every, ping_every);
        ping_interval.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

        loop {
            let stale_sleep = tokio::time::sleep_until(last_activity + stale_limit);
            let step = tokio::select! {
                _ = stale_sleep => Some(Outcome::Transient),
                _ = ping_interval.tick() => {
                    if self.socket.send(Message::Ping(Vec::new().into())).await.is_err() {
                        Some(Outcome::Transient)
                    } else {
                        None
                    }
                }
                message = self.socket.next() => {
                    match message {
                        Some(Ok(frame)) => {
                            last_activity = tokio::time::Instant::now();
                            self.on_frame(frame).await
                        }
                        Some(Err(_)) | None => Some(Outcome::Transient),
                    }
                }
            };
            if let Some(outcome) = step {
                return outcome;
            }
        }
    }

    async fn on_frame(&mut self, frame: Message) -> Option<Outcome> {
        match frame {
            Message::Text(text) => self.on_text(&text).await,
            Message::Close(_) => Some(Outcome::Transient),
            _ => None,
        }
    }

    async fn on_text(&mut self, text: &str) -> Option<Outcome> {
        let Ok(value) = serde_json::from_str::<Value>(text) else {
            return None;
        };
        if !value.is_object() {
            return None;
        }
        if let Some(outcome) = disconnect_outcome(&value) {
            return Some(outcome);
        }
        let envelope_id = value.get("envelope_id").and_then(Value::as_str)?;
        self.forward_envelope(&value, envelope_id).await
    }

    async fn forward_envelope(&mut self, value: &Value, envelope_id: &str) -> Option<Outcome> {
        if let Some(event) = decode_envelope(value, self.own_user_id, self.allowed_bots) {
            // shortcut: G19 — gateway dedup keeps only the last id per channel, so out-of-order redelivery after reconnect or queued events at stop can drop; upgrade if lossless redelivery is needed.
            if self.sender.send(event).await.is_err() {
                return Some(Outcome::Closed);
            }
        }
        let ack = json!({"envelope_id": envelope_id}).to_string();
        if self.socket.send(Message::Text(ack.into())).await.is_err() {
            return Some(Outcome::Transient);
        }
        None
    }
}

fn disconnect_outcome(value: &Value) -> Option<Outcome> {
    if value.get("type").and_then(Value::as_str) != Some("disconnect") {
        return None;
    }
    if value.get("reason").and_then(Value::as_str) == Some("link_disabled") {
        Some(Outcome::Fatal(
            "Slack Socket Mode is disabled for this app".into(),
        ))
    } else {
        Some(Outcome::Transient)
    }
}

fn is_fatal_api_code(code: &str) -> bool {
    matches!(
        code,
        "invalid_auth"
            | "not_authed"
            | "account_inactive"
            | "token_revoked"
            | "token_expired"
            | "missing_scope"
            | "not_allowed_token_type"
            | "invalid_app_token"
            | "no_permission"
    )
}

fn channel_message(value: &Value) -> Option<(&serde_json::Map<String, Value>, &str)> {
    if value.get("type").and_then(Value::as_str) != Some("events_api") {
        return None;
    }
    let event = value.get("payload")?.get("event")?.as_object()?;
    if event.get("type").and_then(Value::as_str) != Some("message") {
        return None;
    }
    if event.contains_key("subtype") {
        return None;
    }
    if let Some(channel_type) = event.get("channel_type")
        && channel_type.as_str() != Some("channel")
    {
        return None;
    }
    let ts_raw = event.get("ts").and_then(Value::as_str)?;
    if let Some(thread_ts) = event.get("thread_ts")
        && thread_ts.as_str() != Some(ts_raw)
    {
        return None;
    }
    Some((event, ts_raw))
}

fn decode_envelope(value: &Value, own_user_id: &str, allowed_bots: &[AllowedBot]) -> Option<Event> {
    let (event, ts_raw) = channel_message(value)?;
    let user = event.get("user").and_then(Value::as_str)?;
    // Own-user check runs first for every event so the gateway cannot answer itself even if listed.
    if !valid_id(user) || user == own_user_id {
        return None;
    }
    let bot = if event.contains_key("bot_id") {
        let entry = allowed_bots.iter().find(|bot| bot.user_id == user)?;
        Some(entry.name.clone())
    } else {
        None
    };
    let channel = event.get("channel").and_then(Value::as_str)?;
    if !valid_channel_id(channel) {
        return None;
    }
    let text = event
        .get("text")
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())?;
    let message_id = parse_ts(ts_raw)?;
    if mentions_only_others(text, own_user_id) {
        return None;
    }
    Some(Event {
        channel: channel.to_owned(),
        message_id,
        author: user.to_owned(),
        text: unescape(text),
        bot,
    })
}

pub(crate) fn mentions_only_others(text: &str, own_user_id: &str) -> bool {
    let mut saw_own = false;
    let mut saw_other = false;
    let mut rest = text;
    while let Some(start) = rest.find("<@") {
        let after = &rest[start + 2..];
        let Some(end) = after.find('>') else {
            break;
        };
        let token = &after[..end];
        let id = token.split('|').next().unwrap_or("");
        if !id.is_empty() && !id.chars().any(char::is_whitespace) {
            if id == own_user_id {
                saw_own = true;
            } else {
                saw_other = true;
            }
        }
        rest = &after[end + 1..];
    }
    saw_other && !saw_own
}

fn parse_ts(raw: &str) -> Option<u64> {
    let (secs_str, micros_str) = raw.split_once('.')?;
    let all_digits =
        |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    if secs_str.len() > 11 || !all_digits(secs_str) {
        return None;
    }
    if micros_str.len() != 6 || !all_digits(micros_str) {
        return None;
    }
    let secs = secs_str.parse::<u64>().ok()?;
    let micros = micros_str.parse::<u64>().ok()?;
    secs.checked_mul(1_000_000)?.checked_add(micros)
}

fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp..];
        if let Some(stripped) = after.strip_prefix("&lt;") {
            out.push('<');
            rest = stripped;
        } else if let Some(stripped) = after.strip_prefix("&gt;") {
            out.push('>');
            rest = stripped;
        } else if let Some(stripped) = after.strip_prefix("&amp;") {
            out.push('&');
            rest = stripped;
        } else {
            out.push('&');
            rest = &after[1..];
        }
    }
    out.push_str(rest);
    out
}
