use std::collections::VecDeque;
use std::ops::ControlFlow;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::chat_ws;
use crate::gateway::Event;
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::sync::mpsc;
use tokio_tungstenite::WebSocketStream;
use tokio_tungstenite::tungstenite::{Message, protocol::CloseFrame};

use super::{DiscordConfig, Fatal};

const INTENTS: u64 = 1 | 512 | 32_768;

pub struct Watch {
    receiver: mpsc::Receiver<Event>,
    state: Arc<WatchState>,
    handle: Option<tokio::task::JoinHandle<()>>,
    terminal: Option<Fatal>,
}

impl Watch {
    pub(super) fn start(config: Arc<DiscordConfig>) -> Self {
        let capacity = config.queue.max(1);
        let (sender, receiver) = mpsc::channel(capacity);
        let state = Arc::new(WatchState {
            fatal: Mutex::new(None),
        });
        let task_state = Arc::clone(&state);
        let handle = tokio::spawn(async move {
            run_watch(config, sender, task_state).await;
        });
        Watch {
            receiver,
            state,
            handle: Some(handle),
            terminal: None,
        }
    }

    pub async fn recv(&mut self) -> Result<crate::gateway::Event, Fatal> {
        if let Some(error) = &self.terminal {
            return Err(error.clone());
        }
        match self.receiver.recv().await {
            Some(event) => Ok(event),
            None => {
                let error = self
                    .state
                    .fatal
                    .lock()
                    .ok()
                    .and_then(|value| value.clone())
                    .unwrap_or_else(|| Fatal("gateway task ended".into()));
                self.terminal = Some(error.clone());
                Err(error)
            }
        }
    }
}

impl crate::chat::ChatWatch for Watch {
    async fn recv(&mut self) -> anyhow::Result<Event> {
        Ok(Watch::recv(self).await?)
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
    fatal: Mutex<Option<Fatal>>,
}

#[derive(Debug)]
enum Outcome {
    Fatal(String),
    Resume,
    Reidentify,
    Transient,
    TransientFresh,
}

#[derive(Clone)]
struct Session {
    id: String,
    resume_url: Option<String>,
    resume_seq: Option<u64>,
}

struct ConnectionState {
    session: Option<Session>,
    last_seq: Option<u64>,
    last_identify: Option<Instant>,
    backoff: u32,
}

impl ConnectionState {
    fn hand_off(&mut self, sequence: u64) {
        if let Some(session) = self.session.as_mut() {
            session.resume_seq = Some(sequence);
        }
    }

    fn follow_last_seq(&mut self) {
        if let Some(session) = self.session.as_mut() {
            session.resume_seq = self.last_seq;
        }
    }
}

async fn run_watch(
    config: Arc<DiscordConfig>,
    sender: mpsc::Sender<Event>,
    state: Arc<WatchState>,
) {
    let mut connection = ConnectionState {
        session: None,
        last_seq: None,
        last_identify: None,
        backoff: 0,
    };
    loop {
        let started = Instant::now();
        let outcome = run_connection(&config, &sender, &mut connection).await;
        let stable = started.elapsed() >= config.stable_after;
        let wait_exponent = match outcome {
            Outcome::Fatal(message) => {
                set_fatal(&state, Fatal(message));
                return;
            }
            Outcome::Reidentify => {
                connection.session = None;
                connection.last_seq = None;
                let exponent = connection.backoff;
                connection.backoff = if stable {
                    0
                } else {
                    exponent.saturating_add(1)
                };
                if stable { 0 } else { exponent }
            }
            Outcome::TransientFresh => {
                connection.session = None;
                connection.last_seq = None;
                let exponent = connection.backoff;
                connection.backoff = exponent.saturating_add(1);
                exponent
            }
            Outcome::Resume | Outcome::Transient => {
                let exponent = connection.backoff;
                if stable {
                    connection.backoff = 0;
                    0
                } else {
                    connection.backoff = exponent.saturating_add(1);
                    exponent
                }
            }
        };
        let wait =
            chat_ws::backoff_duration(config.reconnect_base, wait_exponent, config.reconnect_max);
        tokio::time::sleep(wait).await;
    }
}

fn set_fatal(state: &WatchState, fatal: Fatal) {
    if let Ok(mut slot) = state.fatal.lock() {
        *slot = Some(fatal);
    }
}

async fn run_connection(
    config: &DiscordConfig,
    sender: &mpsc::Sender<Event>,
    connection: &mut ConnectionState,
) -> Outcome {
    let target = connection
        .session
        .as_ref()
        .and_then(|session| session.resume_url.as_deref())
        .filter(|url| valid_resume_url(config.gateway_url.as_str(), url))
        .unwrap_or(config.gateway_url.as_str());
    let target = gateway_url(target);
    let attempt = tokio::time::timeout(config.request_timeout, connect_and_hello(&target)).await;
    let (mut socket, interval) = match attempt {
        Ok(Ok(value)) => value,
        Ok(Err(outcome)) => return outcome,
        Err(_) => return Outcome::Transient,
    };
    if let Err(outcome) = identify_or_resume(config, &mut socket, connection).await {
        return outcome;
    }
    Link {
        config,
        sender,
        connection,
        socket: &mut socket,
        heartbeat: Heartbeat::start(interval, config.first_heartbeat_delay),
        backlog: Backlog::new(config.queue.max(1)),
    }
    .run()
    .await
}

async fn connect_and_hello(target: &str) -> Result<(chat_ws::Socket, Duration), Outcome> {
    let mut socket = chat_ws::connect(target)
        .await
        .map_err(|_| Outcome::Transient)?;
    let interval = receive_hello(&mut socket).await?;
    Ok((socket, interval))
}

async fn receive_hello<S>(socket: &mut WebSocketStream<S>) -> Result<Duration, Outcome>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    while let Some(message) = socket.next().await {
        match message {
            Ok(Message::Text(text)) => {
                let Ok(value) = serde_json::from_str::<Value>(&text) else {
                    continue;
                };
                if value.get("op").and_then(Value::as_u64) != Some(10) {
                    continue;
                }
                let Some(interval) = value
                    .get("d")
                    .and_then(|data| data.get("heartbeat_interval"))
                    .and_then(Value::as_u64)
                else {
                    return Err(Outcome::Transient);
                };
                return Ok(Duration::from_millis(interval.max(1)));
            }
            Ok(Message::Close(frame)) => {
                return Err(classify_close(frame.as_ref().map(close_code)));
            }
            Ok(_) => {}
            Err(_) => return Err(Outcome::Transient),
        }
    }
    Err(Outcome::Transient)
}

async fn identify_or_resume<S>(
    config: &DiscordConfig,
    socket: &mut WebSocketStream<S>,
    connection: &mut ConnectionState,
) -> Result<(), Outcome>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    if let Some(session) = connection.session.as_ref() {
        let payload = json!({
            "op": 6,
            "d": {"token": config.token.expose(), "session_id": session.id, "seq": session.resume_seq}
        });
        socket
            .send(Message::Text(payload.to_string().into()))
            .await
            .map_err(|_| Outcome::Transient)?;
        return Ok(());
    }
    if let Some(last) = connection.last_identify {
        let elapsed = last.elapsed();
        if elapsed < config.identify_gap {
            tokio::time::sleep(config.identify_gap - elapsed).await;
        }
    }
    let payload = json!({
        "op": 2,
        "d": {
            "token": config.token.expose(),
            "intents": INTENTS,
            "properties": {"os": "linux", "browser": "a2amx", "device": "a2amx"}
        }
    });
    socket
        .send(Message::Text(payload.to_string().into()))
        .await
        .map_err(|_| Outcome::Transient)?;
    connection.last_identify = Some(Instant::now());
    Ok(())
}

enum Offer {
    Delivered,
    Queued,
    Overflow,
    ConsumerGone,
}

struct Backlog {
    entries: VecDeque<(u64, Event)>,
    limit: usize,
}

impl Backlog {
    fn new(limit: usize) -> Backlog {
        Backlog {
            entries: VecDeque::new(),
            limit,
        }
    }

    fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    fn offer(&mut self, sender: &mpsc::Sender<Event>, sequence: u64, event: Event) -> Offer {
        if self.entries.is_empty() {
            match sender.try_send(event) {
                Ok(()) => Offer::Delivered,
                Err(mpsc::error::TrySendError::Full(event)) => {
                    self.entries.push_back((sequence, event));
                    Offer::Queued
                }
                Err(mpsc::error::TrySendError::Closed(_)) => Offer::ConsumerGone,
            }
        } else if self.entries.len() >= self.limit {
            self.entries.clear();
            Offer::Overflow
        } else {
            self.entries.push_back((sequence, event));
            Offer::Queued
        }
    }

    fn pop(&mut self) -> Option<(u64, Event)> {
        self.entries.pop_front()
    }
}

struct Heartbeat {
    interval: Duration,
    timer: Pin<Box<tokio::time::Sleep>>,
    acknowledged: bool,
}

impl Heartbeat {
    fn start(interval: Duration, first_delay: Option<Duration>) -> Heartbeat {
        let delay = first_delay.unwrap_or_else(|| {
            let jitter = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|duration| (duration.subsec_nanos() as f64) / 1_000_000_000.0)
                .unwrap_or(0.0);
            interval.mul_f64(jitter)
        });
        Heartbeat {
            interval,
            timer: Box::pin(tokio::time::sleep(delay)),
            acknowledged: true,
        }
    }

    async fn elapsed(&mut self) {
        (&mut self.timer).await;
    }

    fn acknowledged(&self) -> bool {
        self.acknowledged
    }

    fn acknowledge(&mut self) {
        self.acknowledged = true;
    }

    fn sent(&mut self, rearm: bool) {
        self.acknowledged = false;
        if rearm {
            self.timer
                .as_mut()
                .reset(tokio::time::Instant::now() + self.interval);
        }
    }
}

struct Link<'a, S> {
    config: &'a DiscordConfig,
    sender: &'a mpsc::Sender<Event>,
    connection: &'a mut ConnectionState,
    socket: &'a mut WebSocketStream<S>,
    heartbeat: Heartbeat,
    backlog: Backlog,
}

impl<'a, S> Link<'a, S>
where
    S: tokio::io::AsyncRead + tokio::io::AsyncWrite + Unpin,
{
    async fn run(mut self) -> Outcome {
        loop {
            let step = tokio::select! {
                permit = self.sender.reserve(), if !self.backlog.is_empty() => {
                    let Ok(permit) = permit else { return Outcome::Transient; };
                    self.forward(permit);
                    ControlFlow::Continue(())
                }
                _ = self.heartbeat.elapsed() => self.on_heartbeat_timer().await,
                message = self.socket.next() => self.on_message(message).await,
            };
            if let ControlFlow::Break(outcome) = step {
                return outcome;
            }
        }
    }

    fn forward(&mut self, permit: mpsc::Permit<'_, Event>) {
        if let Some((sequence, event)) = self.backlog.pop() {
            permit.send(event);
            self.connection.hand_off(sequence);
        }
    }

    async fn on_heartbeat_timer(&mut self) -> ControlFlow<Outcome> {
        if !self.heartbeat.acknowledged() {
            return ControlFlow::Break(self.close_for_resume("heartbeat not acknowledged").await);
        }
        if let Err(outcome) = self.send_heartbeat().await {
            return ControlFlow::Break(outcome);
        }
        self.heartbeat.sent(true);
        ControlFlow::Continue(())
    }

    async fn on_message(
        &mut self,
        message: Option<Result<Message, tokio_tungstenite::tungstenite::Error>>,
    ) -> ControlFlow<Outcome> {
        match message {
            Some(Ok(Message::Text(text))) => self.on_text(&text).await,
            Some(Ok(Message::Close(frame))) => {
                ControlFlow::Break(classify_close(frame.as_ref().map(close_code)))
            }
            Some(Ok(_)) => ControlFlow::Continue(()),
            Some(Err(_)) | None => ControlFlow::Break(Outcome::Transient),
        }
    }

    async fn on_text(&mut self, text: &str) -> ControlFlow<Outcome> {
        let Ok(value) = serde_json::from_str::<Value>(text) else {
            return ControlFlow::Continue(());
        };
        match decode_op(self.config, &value) {
            OpAction::Dispatch { sequence, action } => self.on_dispatch(sequence, action).await,
            OpAction::Heartbeat => match self.send_heartbeat().await {
                Ok(()) => {
                    self.heartbeat.sent(false);
                    ControlFlow::Continue(())
                }
                Err(outcome) => ControlFlow::Break(outcome),
            },
            OpAction::Reconnect | OpAction::InvalidSession(true) => {
                ControlFlow::Break(Outcome::Resume)
            }
            OpAction::InvalidSession(false) => ControlFlow::Break(Outcome::Reidentify),
            OpAction::Ack => {
                self.heartbeat.acknowledge();
                ControlFlow::Continue(())
            }
            OpAction::Ignore | OpAction::Hello => ControlFlow::Continue(()),
        }
    }

    async fn on_dispatch(
        &mut self,
        sequence: Option<u64>,
        action: DispatchAction,
    ) -> ControlFlow<Outcome> {
        if let Some(sequence) = sequence {
            self.connection.last_seq = Some(sequence);
        }
        match action {
            DispatchAction::Ready {
                session_id,
                resume_url,
            } => {
                if let Some(session_id) = session_id {
                    self.connection.session = Some(Session {
                        id: session_id,
                        resume_url,
                        resume_seq: self.connection.last_seq,
                    });
                }
            }
            DispatchAction::Message(Some(event)) => {
                return self.deliver(sequence.unwrap_or_default(), event).await;
            }
            DispatchAction::Message(None) | DispatchAction::Other => {}
        }
        if self.backlog.is_empty() {
            self.connection.follow_last_seq();
        }
        ControlFlow::Continue(())
    }

    async fn deliver(&mut self, sequence: u64, event: Event) -> ControlFlow<Outcome> {
        match self.backlog.offer(self.sender, sequence, event) {
            Offer::Delivered => {
                self.connection.hand_off(sequence);
                ControlFlow::Continue(())
            }
            Offer::Queued => ControlFlow::Continue(()),
            Offer::Overflow => ControlFlow::Break(self.close_for_resume("event queue full").await),
            Offer::ConsumerGone => ControlFlow::Break(Outcome::Transient),
        }
    }

    async fn send_heartbeat(&mut self) -> Result<(), Outcome> {
        self.socket
            .send(Message::Text(
                heartbeat_payload(self.connection.last_seq).into(),
            ))
            .await
            .map_err(|_| Outcome::Transient)
    }

    async fn close_for_resume(&mut self, reason: &'static str) -> Outcome {
        let _ = self
            .socket
            .send(Message::Close(Some(CloseFrame {
                code: tungstenite_close_code(4000),
                reason: reason.into(),
            })))
            .await;
        Outcome::Resume
    }
}

#[derive(Debug)]
enum OpAction {
    Hello,
    Dispatch {
        sequence: Option<u64>,
        action: DispatchAction,
    },
    Heartbeat,
    Reconnect,
    InvalidSession(bool),
    Ack,
    Ignore,
}

#[derive(Debug)]
enum DispatchAction {
    Ready {
        session_id: Option<String>,
        resume_url: Option<String>,
    },
    Message(Option<crate::gateway::Event>),
    Other,
}

fn decode_op(config: &DiscordConfig, value: &Value) -> OpAction {
    let sequence = value.get("s").and_then(Value::as_u64);
    match value.get("op").and_then(Value::as_u64) {
        Some(0) => OpAction::Dispatch {
            sequence,
            action: decode_dispatch(config, value),
        },
        Some(1) => OpAction::Heartbeat,
        Some(7) => OpAction::Reconnect,
        Some(9) => {
            OpAction::InvalidSession(value.get("d").and_then(Value::as_bool).unwrap_or(false))
        }
        Some(10) => OpAction::Hello,
        Some(11) => OpAction::Ack,
        _ => OpAction::Ignore,
    }
}

fn decode_dispatch(config: &DiscordConfig, value: &Value) -> DispatchAction {
    let event = value.get("t").and_then(Value::as_str);
    match event {
        Some("READY") => DispatchAction::Ready {
            session_id: value
                .get("d")
                .and_then(|data| data.get("session_id"))
                .and_then(Value::as_str)
                .map(str::to_owned),
            resume_url: value
                .get("d")
                .and_then(|data| data.get("resume_gateway_url"))
                .and_then(Value::as_str)
                .map(str::to_owned),
        },
        Some("MESSAGE_CREATE") => {
            DispatchAction::Message(parse_message_event(config, value.get("d")))
        }
        _ => DispatchAction::Other,
    }
}

fn parse_message_event(
    config: &DiscordConfig,
    value: Option<&Value>,
) -> Option<crate::gateway::Event> {
    let value = value?.as_object()?;
    let guild_id = value.get("guild_id")?.as_str()?;
    if guild_id != config.guild_id {
        return None;
    }
    let channel = value.get("channel_id")?.as_str()?.to_owned();
    let message_id = value.get("id")?.as_str()?.parse::<u64>().ok()?;
    let author = value.get("author")?.get("id")?.as_str()?.to_owned();
    let text = value.get("content")?.as_str()?.to_owned();
    Some(crate::gateway::Event {
        channel,
        message_id,
        author,
        text,
        bot: None,
    })
}

fn heartbeat_payload(sequence: Option<u64>) -> String {
    json!({"op": 1, "d": sequence}).to_string()
}

fn close_code(frame: &CloseFrame) -> u16 {
    u16::from(frame.code)
}

fn classify_close(code: Option<u16>) -> Outcome {
    match code {
        Some(4004) => Outcome::Fatal("gateway close 4004: authentication failed".into()),
        Some(4010) => Outcome::Fatal("gateway close 4010: invalid shard".into()),
        Some(4011) => Outcome::Fatal("gateway close 4011: sharding required".into()),
        Some(4012) => Outcome::Fatal("gateway close 4012: invalid API version".into()),
        Some(4013) => Outcome::Fatal("gateway close 4013: invalid intents".into()),
        Some(4014) => Outcome::Fatal("gateway close 4014: disallowed intents".into()),
        Some(4007 | 4009) => Outcome::TransientFresh,
        _ => Outcome::Transient,
    }
}

fn gateway_url(base: &str) -> String {
    if base.contains('?') {
        format!("{base}&v=10&encoding=json")
    } else if base.ends_with('/') {
        format!("{base}?v=10&encoding=json")
    } else {
        format!("{base}/?v=10&encoding=json")
    }
}

fn valid_resume_url(base: &str, candidate: &str) -> bool {
    let Some((base_scheme, base_host)) = chat_ws::url_parts(base) else {
        return false;
    };
    let Some((candidate_scheme, candidate_host)) = chat_ws::url_parts(candidate) else {
        return false;
    };
    candidate_scheme == base_scheme
        && (candidate_host == base_host || candidate_host.ends_with(".discord.gg"))
}

fn tungstenite_close_code(
    code: u16,
) -> tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode {
    tokio_tungstenite::tungstenite::protocol::frame::coding::CloseCode::from(code)
}
