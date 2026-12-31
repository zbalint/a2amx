#![allow(clippy::expect_used, clippy::unwrap_used, dead_code)]

use super::http::{HttpReply, HttpRequest, read_http_request, serve_until_stopped, write_reply};
use a2amx::discord::{DiscordConfig, Token};
use futures_util::stream::{SplitSink, SplitStream};
use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex, mpsc as std_mpsc};
use std::thread;
use std::time::Duration;
use tokio::net::TcpListener as TokioTcpListener;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{WebSocketStream, accept_async};

#[derive(Clone)]
struct FakeChannel {
    id: String,
    kind: u8,
    name: String,
    parent_id: Option<String>,
}

struct FakeState {
    guild_id: String,
    member_count: u64,
    member_count_requests: u64,
    next_channel_id: u64,
    next_message_id: u64,
    fail_channel_creates: bool,
    fail_posts: bool,
    channels: Vec<FakeChannel>,
    posts: HashMap<String, Vec<Value>>,
}

impl FakeState {
    fn list_channels(&self) -> (u16, String) {
        let channels = self
            .channels
            .iter()
            .map(|channel| {
                json!({
                    "id": channel.id,
                    "type": channel.kind,
                    "name": channel.name,
                    "parent_id": channel.parent_id,
                })
            })
            .collect::<Vec<_>>();
        (200, Value::Array(channels).to_string())
    }

    fn member_count(&mut self) -> (u16, String) {
        self.member_count_requests += 1;
        (
            200,
            json!({"approximate_member_count": self.member_count}).to_string(),
        )
    }

    fn create_channel(&mut self, body: &str) -> (u16, String) {
        if self.fail_channel_creates {
            return (500, "{}".into());
        }
        let Ok(value) = serde_json::from_str::<Value>(body) else {
            return (400, "{}".into());
        };
        let kind = value["type"].as_u64().unwrap_or_default() as u8;
        let name = value["name"].as_str().unwrap_or_default().to_owned();
        let parent_id = value["parent_id"].as_str().map(str::to_owned);
        let id = self.next_channel_id.to_string();
        self.next_channel_id += 1;
        self.channels.push(FakeChannel {
            id: id.clone(),
            kind,
            name,
            parent_id,
        });
        (200, json!({"id": id}).to_string())
    }

    fn post_message(&mut self, path: &str, body: &str) -> (u16, String) {
        if self.fail_posts {
            return (404, "{}".into());
        }
        let channel = path
            .strip_prefix("/channels/")
            .and_then(|rest| rest.strip_suffix("/messages"))
            .unwrap_or_default()
            .to_owned();
        let Ok(value) = serde_json::from_str::<Value>(body) else {
            return (400, "{}".into());
        };
        self.posts.entry(channel).or_default().push(value);
        (200, json!({"id":"posted"}).to_string())
    }
}

#[derive(Clone)]
struct GatewaySender {
    generation: u64,
    sender: tokio::sync::mpsc::UnboundedSender<Value>,
}

type GatewayClose = (u64, tokio::sync::mpsc::UnboundedSender<()>);

#[derive(Clone)]
struct GatewaySlots {
    tx: Arc<tokio::sync::Mutex<Option<GatewaySender>>>,
    close: Arc<tokio::sync::Mutex<Option<GatewayClose>>>,
}

impl GatewaySlots {
    fn new() -> Self {
        Self {
            tx: Arc::new(tokio::sync::Mutex::new(None)),
            close: Arc::new(tokio::sync::Mutex::new(None)),
        }
    }

    async fn register(
        &self,
        generation: u64,
        out_tx: tokio::sync::mpsc::UnboundedSender<Value>,
        close_tx: tokio::sync::mpsc::UnboundedSender<()>,
    ) {
        *self.tx.lock().await = Some(GatewaySender {
            generation,
            sender: out_tx,
        });
        *self.close.lock().await = Some((generation, close_tx));
    }

    async fn release(&self, generation: u64) {
        let mut slot = self.tx.lock().await;
        if slot
            .as_ref()
            .is_some_and(|current| current.generation == generation)
        {
            *slot = None;
        }
        drop(slot);
        let mut close = self.close.lock().await;
        if close
            .as_ref()
            .is_some_and(|(current, _)| *current == generation)
        {
            *close = None;
        }
    }
}

pub struct FakeDiscord {
    pub api_base: String,
    pub gateway_url: String,
    state: Arc<Mutex<FakeState>>,
    slots: GatewaySlots,
    gateway_task: tokio::task::JoinHandle<()>,
    http_stop: Option<std_mpsc::Sender<()>>,
    http_join: Option<thread::JoinHandle<()>>,
}

impl FakeDiscord {
    pub async fn new(guild_id: impl Into<String>, member_count: u64) -> Self {
        let guild_id = guild_id.into();
        let state = Arc::new(Mutex::new(FakeState {
            guild_id,
            member_count,
            member_count_requests: 0,
            next_channel_id: 100,
            next_message_id: 1,
            fail_channel_creates: false,
            fail_posts: false,
            channels: Vec::new(),
            posts: HashMap::new(),
        }));
        let (api_base, http_stop, http_join) = serve_guild_http(Arc::clone(&state));
        let listener = TokioTcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let gateway_url = format!("ws://{address}");
        let slots = GatewaySlots::new();
        let task = tokio::spawn(serve_gateway(listener, slots.clone()));
        Self {
            api_base,
            gateway_url,
            state,
            slots,
            gateway_task: task,
            http_stop: Some(http_stop),
            http_join: Some(http_join),
        }
    }

    pub fn discord_config(&self) -> DiscordConfig {
        let guild_id = self.state.lock().unwrap().guild_id.clone();
        let mut config = DiscordConfig::new(Token::new("fake-token".into()), guild_id);
        config.api_base = self.api_base.clone();
        config.gateway_url = self.gateway_url.clone();
        config.request_timeout = Duration::from_secs(1);
        config.reconnect_base = Duration::from_millis(5);
        config.identify_gap = Duration::from_millis(1);
        config.stable_after = Duration::from_secs(30);
        config
    }

    pub async fn set_member_count(&self, count: u64) -> u64 {
        let mut state = self.state.lock().unwrap();
        state.member_count = count;
        state.member_count_requests
    }

    pub fn member_count_requests(&self) -> u64 {
        self.state.lock().unwrap().member_count_requests
    }

    pub async fn set_fail_posts(&self, fail: bool) {
        self.state.lock().unwrap().fail_posts = fail;
    }

    pub async fn set_fail_channel_creates(&self, fail: bool) {
        self.state.lock().unwrap().fail_channel_creates = fail;
    }

    pub fn channels(&self) -> Vec<(String, u8, String, Option<String>)> {
        self.state
            .lock()
            .unwrap()
            .channels
            .iter()
            .map(|channel| {
                (
                    channel.id.clone(),
                    channel.kind,
                    channel.name.clone(),
                    channel.parent_id.clone(),
                )
            })
            .collect()
    }

    pub fn posts(&self, channel: &str) -> Vec<Value> {
        self.state
            .lock()
            .unwrap()
            .posts
            .get(channel)
            .cloned()
            .unwrap_or_default()
    }

    pub async fn push_message(
        &self,
        channel: &str,
        author: &str,
        text: &str,
    ) -> anyhow::Result<u64> {
        let id = {
            let mut state = self.state.lock().unwrap();
            let id = state.next_message_id;
            state.next_message_id += 1;
            id
        };
        let value = json!({
            "op": 0,
            "s": id,
            "t": "MESSAGE_CREATE",
            "d": {
                "guild_id": self.state.lock().unwrap().guild_id.clone(),
                "id": id.to_string(),
                "channel_id": channel,
                "author": {"id": author},
                "content": text,
            }
        });
        let deadline = tokio::time::Instant::now() + Duration::from_secs(10);
        loop {
            let sender = self
                .slots
                .tx
                .lock()
                .await
                .as_ref()
                .map(|value| value.sender.clone());
            if let Some(sender) = sender
                && sender.send(value.clone()).is_ok()
            {
                return Ok(id);
            }
            if tokio::time::Instant::now() >= deadline {
                return Err(anyhow::anyhow!("fake Discord gateway is not connected"));
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }

    pub async fn close_gateway(&self) -> bool {
        let Some((generation, sender)) = self.slots.close.lock().await.take() else {
            return false;
        };
        if sender.send(()).is_err() {
            return false;
        }
        let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
        loop {
            let active = self
                .slots
                .tx
                .lock()
                .await
                .as_ref()
                .map(|value| value.generation);
            if active != Some(generation) {
                return true;
            }
            if tokio::time::Instant::now() >= deadline {
                return false;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }
}

impl Drop for FakeDiscord {
    fn drop(&mut self) {
        self.gateway_task.abort();
        if let Some(stop) = self.http_stop.take() {
            let _ = stop.send(());
        }
        let _ = TcpStream::connect(self.api_base.trim_start_matches("http://"));
        if let Some(join) = self.http_join.take() {
            let _ = join.join();
        }
    }
}

type GatewaySink = SplitSink<WebSocketStream<tokio::net::TcpStream>, Message>;
type GatewaySource = SplitStream<WebSocketStream<tokio::net::TcpStream>>;

async fn handshake(
    socket: WebSocketStream<tokio::net::TcpStream>,
) -> Option<(GatewaySink, GatewaySource)> {
    let (mut sink, mut source) = socket.split();
    // This fake does not replay on resume, so it must not provoke a reconnect by itself.
    let hello = Message::Text(
        json!({"op": 10, "d": {"heartbeat_interval": 45_000}})
            .to_string()
            .into(),
    );
    if sink.send(hello).await.is_err() {
        return None;
    }
    let Some(Ok(Message::Text(_identify))) = source.next().await else {
        return None;
    };
    let ready = Message::Text(
        json!({
            "op": 0,
            "s": 1,
            "t": "READY",
            "d": {"session_id": "fake-session"}
        })
        .to_string()
        .into(),
    );
    if sink.send(ready).await.is_err() {
        return None;
    }
    Some((sink, source))
}

async fn handle_gateway_frame(sink: &mut GatewaySink, message: Message) -> bool {
    match message {
        Message::Text(text) => {
            if let Ok(value) = serde_json::from_str::<Value>(&text)
                && value["op"] == 1
            {
                return sink
                    .send(Message::Text(
                        json!({"op": 11, "d": null}).to_string().into(),
                    ))
                    .await
                    .is_ok();
            }
            true
        }
        Message::Ping(payload) => sink.send(Message::Pong(payload)).await.is_ok(),
        Message::Close(_) => false,
        _ => true,
    }
}

async fn pump(
    mut sink: GatewaySink,
    mut source: GatewaySource,
    mut out_rx: tokio::sync::mpsc::UnboundedReceiver<Value>,
    mut close_rx: tokio::sync::mpsc::UnboundedReceiver<()>,
) {
    loop {
        let keep_pumping = tokio::select! {
            Some(value) = out_rx.recv() => {
                sink.send(Message::Text(value.to_string().into())).await.is_ok()
            }
            Some(()) = close_rx.recv() => {
                let _ = sink.send(Message::Close(None)).await;
                false
            }
            message = source.next() => match message {
                Some(Ok(message)) => handle_gateway_frame(&mut sink, message).await,
                None | Some(Err(_)) => false,
            }
        };
        if !keep_pumping {
            break;
        }
    }
}

async fn serve_gateway(listener: TokioTcpListener, slots: GatewaySlots) {
    let mut generation = 0_u64;
    loop {
        let Ok((stream, _)) = listener.accept().await else {
            return;
        };
        let Ok(socket) = accept_async(stream).await else {
            continue;
        };
        let Some((sink, source)) = handshake(socket).await else {
            continue;
        };
        let (out_tx, out_rx) = tokio::sync::mpsc::unbounded_channel::<Value>();
        let (close_tx, close_rx) = tokio::sync::mpsc::unbounded_channel();
        generation += 1;
        slots.register(generation, out_tx, close_tx).await;
        pump(sink, source, out_rx, close_rx).await;
        slots.release(generation).await;
    }
}

fn serve_guild_http(
    state: Arc<Mutex<FakeState>>,
) -> (String, std_mpsc::Sender<()>, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let address = listener.local_addr().unwrap();
    let base = format!("http://{address}");
    let (stop, stop_rx) = std_mpsc::channel();
    let join = thread::spawn(move || {
        serve_until_stopped(listener, stop_rx, |mut stream| {
            let Some(request) = read_http_request(&mut stream) else {
                return;
            };
            let (status, body) = fake_http_route(&state, &request);
            write_reply(&mut stream, &HttpReply::text(status, body));
        });
    });
    (base, stop, join)
}

fn fake_http_route(state: &Arc<Mutex<FakeState>>, request: &HttpRequest) -> (u16, String) {
    let mut state = state.lock().unwrap();
    let guild_path = format!("/guilds/{}/channels", state.guild_id);
    let member_path = format!("/guilds/{}?with_counts=true", state.guild_id);
    match request.method.as_str() {
        "GET" if request.path == guild_path => state.list_channels(),
        "GET" if request.path == member_path => state.member_count(),
        "POST" if request.path == guild_path => state.create_channel(&request.body),
        "POST" if request.path.starts_with("/channels/") => {
            state.post_message(&request.path, &request.body)
        }
        _ => (404, "{}".into()),
    }
}
