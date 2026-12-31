//! A fake Codex app-server: the WebSocket-over-unix-socket JSON-RPC subset the daemon
//! uses, with state the test can read and change.

use std::path::Path;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{UnixListener, UnixStream};

const MAX_FRAME: usize = 16 * 1024 * 1024;

#[derive(Clone, Copy)]
pub enum Oversize {
    Frame,
    Fragments,
    JustUnder,
    HeaderOnly,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HeaderDrop {
    Closed,
    StillOpen,
    Unexpected(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct TurnStart {
    pub thread: String,
    pub client_id: String,
    pub text: String,
}

struct Thread {
    id: String,
    status: Value,
    updated_at: i64,
}

struct FakeTurn {
    thread: String,
    items: Vec<Value>,
}

#[derive(Default)]
struct State {
    threads: Vec<Thread>,
    turns: Vec<FakeTurn>,
    turn_starts: Vec<TurnStart>,
    auto_enter: bool,
    reject_turns: Option<String>,
    reject_turns_list: Option<String>,
    close_on_turns_list: bool,
    turns_lookups: usize,
    requests_after_close: usize,
    connections: usize,
    oversize: Option<Oversize>,
    header_drop: Option<HeaderDrop>,
    served: Vec<tokio::task::JoinHandle<()>>,
}

impl State {
    fn close_turns_list_if_requested(&mut self) -> bool {
        if self.close_on_turns_list {
            self.turns_lookups += 1;
            true
        } else {
            false
        }
    }

    fn list_loaded_threads(&self) -> Value {
        json!({
            "data": self.threads.iter().map(|t| t.id.clone()).collect::<Vec<_>>(),
            "nextCursor": null,
        })
    }

    fn read_thread(&self, params: &Value) -> Result<Value, String> {
        let wanted = params["threadId"].as_str().unwrap_or_default();
        let thread = self
            .threads
            .iter()
            .find(|t| t.id == wanted)
            .ok_or("no such thread")?;
        Ok(json!({"thread": {
            "id": thread.id,
            "status": thread.status,
            "updatedAt": thread.updated_at,
        }}))
    }

    fn list_turns(&mut self, params: &Value) -> Result<Value, String> {
        self.turns_lookups += 1;
        if let Some(message) = &self.reject_turns_list {
            return Err(message.clone());
        }
        let wanted = params["threadId"].as_str().unwrap_or_default();
        let full = params["itemsView"].as_str() == Some("full");
        let limit = params["limit"]
            .as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .unwrap_or(usize::MAX);
        let data: Vec<Value> = self
            .turns
            .iter()
            .enumerate()
            .rev()
            .filter(|(_, turn)| turn.thread == wanted)
            .take(limit)
            .map(|(index, turn)| {
                let items = if full { turn.items.clone() } else { Vec::new() };
                json!({
                    "id": format!("turn-{}", index + 1),
                    "items": items,
                    "status": "completed",
                })
            })
            .collect();
        Ok(json!({"data": data, "nextCursor": null, "backwardsCursor": null}))
    }

    fn start_turn(&mut self, params: &Value) -> Result<Value, String> {
        if let Some(message) = &self.reject_turns {
            return Err(message.clone());
        }
        let thread = params["threadId"].as_str().unwrap_or_default().to_owned();
        let client_id = params["clientUserMessageId"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        let text = params["input"][0]["text"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        self.turn_starts.push(TurnStart {
            thread: thread.clone(),
            client_id: client_id.clone(),
            text: text.clone(),
        });
        if self.auto_enter {
            self.turns.push(FakeTurn {
                thread,
                items: vec![user_message(&client_id, &text)],
            });
        }
        Ok(json!({"turn": {"id": "turn-1", "items": [], "status": "inProgress"}}))
    }
}

pub struct FakeCodex {
    state: Arc<Mutex<State>>,
    task: tokio::task::JoinHandle<()>,
}

impl Drop for FakeCodex {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl FakeCodex {
    pub fn bind(path: &Path) -> Self {
        let listener = UnixListener::bind(path).expect("bind fake app-server socket");
        let state = Arc::new(Mutex::new(State::default()));
        let shared = state.clone();
        let task = tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let handle = tokio::spawn(serve(stream, shared.clone()));
                let mut state = shared.lock().unwrap();
                state.connections += 1;
                state.served.push(handle);
            }
        });
        Self { state, task }
    }

    /// Replaces the loaded threads; later entries are more recently updated.
    pub fn set_threads(&self, threads: &[(&str, Value)]) {
        self.state.lock().unwrap().threads = threads
            .iter()
            .enumerate()
            .map(|(index, (id, status))| Thread {
                id: (*id).to_owned(),
                status: status.clone(),
                updated_at: index as i64 + 1,
            })
            .collect();
    }

    pub fn set_status(&self, thread: &str, status: Value) {
        for known in &mut self.state.lock().unwrap().threads {
            if known.id == thread {
                known.status = status.clone();
            }
        }
    }

    /// Whether `turn/start` makes the message appear in the thread at once.
    pub fn auto_enter(&self, on: bool) {
        self.state.lock().unwrap().auto_enter = on;
    }

    /// Makes `turn/start` fail with this JSON-RPC error message.
    pub fn reject_turns(&self, message: &str) {
        self.state.lock().unwrap().reject_turns = Some(message.to_owned());
    }

    /// Makes `thread/turns/list` fail with this JSON-RPC error message, or restores it.
    pub fn reject_turns_list(&self, message: Option<&str>) {
        self.state.lock().unwrap().reject_turns_list = message.map(str::to_owned);
    }

    /// Makes `thread/turns/list` close the connection without answering.
    pub fn close_on_turns_list(&self, on: bool) {
        self.state.lock().unwrap().close_on_turns_list = on;
    }

    pub fn turns_lookups(&self) -> usize {
        self.state.lock().unwrap().turns_lookups
    }

    pub fn requests_after_close(&self) -> usize {
        self.state.lock().unwrap().requests_after_close
    }

    /// Puts a user message into the thread as the harness would after accepting it.
    pub fn enter(&self, thread: &str, client_id: &str, text: &str) {
        self.state.lock().unwrap().turns.push(FakeTurn {
            thread: thread.to_owned(),
            items: vec![user_message(client_id, text)],
        });
    }

    /// Puts a user message after another item, followed by two newer turns, under one lock.
    pub fn enter_in_third_newest_turn(&self, thread: &str, client_id: &str, text: &str) {
        let mut state = self.state.lock().unwrap();
        state.turns.push(FakeTurn {
            thread: thread.to_owned(),
            items: vec![
                json!({
                    "type": "agentMessage",
                    "id": format!("item-before-{client_id}"),
                    "text": "earlier output",
                }),
                user_message(client_id, text),
            ],
        });
        for index in 1..=2 {
            state.turns.push(FakeTurn {
                thread: thread.to_owned(),
                items: vec![user_message(
                    &format!("other-{index}"),
                    &format!("newer turn {index}"),
                )],
            });
        }
    }

    pub fn turn_starts(&self) -> Vec<TurnStart> {
        self.state.lock().unwrap().turn_starts.clone()
    }

    /// Drops every connection and refuses new ones, as a crashed app-server would.
    pub fn stop(&self) {
        self.task.abort();
        for handle in self.state.lock().unwrap().served.drain(..) {
            handle.abort();
        }
    }

    pub fn connections(&self) -> usize {
        self.state.lock().unwrap().connections
    }

    pub fn oversize_replies(&self, shape: Oversize) {
        self.state.lock().unwrap().oversize = Some(shape);
    }

    pub fn header_drop(&self) -> Option<HeaderDrop> {
        self.state.lock().unwrap().header_drop.clone()
    }
}

fn user_message(client_id: &str, text: &str) -> Value {
    json!({
        "type": "userMessage",
        "id": format!("item-{client_id}"),
        "clientId": client_id,
        "content": [{"type": "text", "text": text, "text_elements": []}],
    })
}

async fn upgrade_websocket(stream: &mut UnixStream) -> bool {
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        match stream.read(&mut byte).await {
            Ok(1) => head.push(byte[0]),
            _ => return false,
        }
    }
    let reply = "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: unchecked\r\n\r\n";
    stream.write_all(reply.as_bytes()).await.is_ok()
}

async fn serve(mut stream: UnixStream, state: Arc<Mutex<State>>) {
    if !upgrade_websocket(&mut stream).await {
        return;
    }
    while let Some(request) = read_message(&mut stream).await {
        let Some(id) = request.get("id").cloned() else {
            continue;
        };
        let method = request["method"].as_str().unwrap_or_default().to_owned();
        if method == "thread/turns/list" && state.lock().unwrap().close_turns_list_if_requested() {
            close_and_count_requests(stream, &state).await;
            return;
        }
        let response = answer(&state, id, &request);
        // A notification first proves the client skips what it did not ask for.
        let noise = json!({"method": "thread/status/changed", "params": {}});
        if write_message(&mut stream, &noise).await.is_err() {
            return;
        }
        if write_response(&mut stream, &state, &method, &response)
            .await
            .is_err()
        {
            return;
        }
    }
}

async fn close_and_count_requests(mut stream: UnixStream, state: &Mutex<State>) {
    let _ = stream.shutdown().await;
    while read_message(&mut stream).await.is_some() {
        state.lock().unwrap().requests_after_close += 1;
    }
}

fn answer(state: &Mutex<State>, id: Value, request: &Value) -> Value {
    let method = request["method"].as_str().unwrap_or_default();
    let params = &request["params"];
    let mut state = state.lock().unwrap();
    let result = match method {
        "initialize" => Ok(json!({"userAgent": "fake", "codexHome": "/nowhere"})),
        "thread/loaded/list" => Ok(state.list_loaded_threads()),
        "thread/read" => state.read_thread(params),
        "thread/turns/list" => state.list_turns(params),
        "turn/start" => state.start_turn(params),
        other => Err(format!("unsupported method {other}")),
    };
    match result {
        Ok(result) => json!({"id": id, "result": result}),
        Err(message) => json!({"id": id, "error": {"code": -32600, "message": message}}),
    }
}

async fn read_message(stream: &mut UnixStream) -> Option<Value> {
    let mut header = [0u8; 2];
    stream.read_exact(&mut header).await.ok()?;
    let masked = header[1] & 0x80 != 0;
    let mut length = usize::from(header[1] & 0x7f);
    if length == 126 {
        let mut bytes = [0u8; 2];
        stream.read_exact(&mut bytes).await.ok()?;
        length = usize::from(u16::from_be_bytes(bytes));
    } else if length == 127 {
        let mut bytes = [0u8; 8];
        stream.read_exact(&mut bytes).await.ok()?;
        length = usize::try_from(u64::from_be_bytes(bytes)).ok()?;
    }
    let mut mask = [0u8; 4];
    if masked {
        stream.read_exact(&mut mask).await.ok()?;
    }
    let mut payload = vec![0u8; length];
    stream.read_exact(&mut payload).await.ok()?;
    if masked {
        for (index, byte) in payload.iter_mut().enumerate() {
            *byte ^= mask[index % 4];
        }
    }
    if header[0] & 0x0f == 0x8 {
        return None;
    }
    serde_json::from_slice(&payload).ok()
}

async fn write_response(
    stream: &mut UnixStream,
    state: &Mutex<State>,
    method: &str,
    response: &Value,
) -> std::io::Result<()> {
    let oversize = (method == "thread/loaded/list")
        .then(|| state.lock().unwrap().oversize)
        .flatten();
    match oversize {
        None => write_message(stream, response).await,
        Some(Oversize::Frame) => {
            let blob = vec![b'x'; MAX_FRAME + 1];
            write_frame(stream, 0x82, &blob).await?;
            write_message(stream, response).await
        }
        Some(Oversize::Fragments) => {
            let mut payload = serde_json::to_vec(response)?;
            payload.resize(MAX_FRAME + 1, b' ');
            let split = MAX_FRAME - 1;
            write_frame(stream, 0x01, &payload[..split]).await?;
            write_frame(stream, 0x80, &payload[split..]).await
        }
        Some(Oversize::JustUnder) => {
            let mut payload = serde_json::to_vec(response)?;
            payload.resize(MAX_FRAME, b' ');
            write_frame(stream, 0x81, &payload).await
        }
        Some(Oversize::HeaderOnly) => {
            let mut header = vec![0x82, 127];
            header.extend_from_slice(&((MAX_FRAME + 1) as u64).to_be_bytes());
            stream.write_all(&header).await?;
            let mut byte = [0u8; 1];
            let outcome = match tokio::time::timeout(
                std::time::Duration::from_secs(3),
                stream.read(&mut byte),
            )
            .await
            {
                Ok(Ok(0)) => HeaderDrop::Closed,
                Ok(Ok(n)) => HeaderDrop::Unexpected(format!("daemon sent {n} bytes")),
                Ok(Err(error)) => HeaderDrop::Unexpected(error.to_string()),
                Err(_) => HeaderDrop::StillOpen,
            };
            let mut state = state.lock().unwrap();
            if state.header_drop.is_none() {
                state.header_drop = Some(outcome);
            }
            Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "header-only oversize frame complete",
            ))
        }
    }
}

async fn write_message(stream: &mut UnixStream, value: &Value) -> std::io::Result<()> {
    let payload = serde_json::to_vec(value)?;
    write_frame(stream, 0x81, &payload).await
}

async fn write_frame(
    stream: &mut UnixStream,
    first_byte: u8,
    payload: &[u8],
) -> std::io::Result<()> {
    let mut frame = vec![first_byte];
    if payload.len() < 126 {
        frame.push(payload.len() as u8);
    } else if payload.len() <= usize::from(u16::MAX) {
        frame.push(126);
        frame.extend_from_slice(&(payload.len() as u16).to_be_bytes());
    } else {
        frame.push(127);
        frame.extend_from_slice(&(payload.len() as u64).to_be_bytes());
    }
    frame.extend_from_slice(payload);
    stream.write_all(&frame).await
}
