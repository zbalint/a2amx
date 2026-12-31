use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Result, bail};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::{Mutex, oneshot};
use tokio::task::{JoinError, JoinHandle, JoinSet};

const MODEL_ENTRY: &str = "      - id: fake-1\n        name: fake-1\n        contextWindow: 1000000\n        maxTokens: 4096\n";

#[derive(Clone, Debug)]
pub(crate) struct RequestRecord {
    first_user: Option<String>,
    pub(crate) last_user: Option<String>,
    pub(crate) last_role: Option<String>,
    pub(crate) tools: Vec<String>,
    pub(crate) tool_messages: Vec<String>,
    pub(crate) request: Arc<Value>,
}

pub(crate) struct FakeServer {
    addr: SocketAddr,
    records: Arc<Mutex<Vec<RequestRecord>>>,
    errors: Arc<Mutex<Vec<String>>>,
    stop: Option<oneshot::Sender<()>>,
    task: Option<JoinHandle<()>>,
}

impl FakeServer {
    pub(crate) async fn start() -> Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let addr = listener.local_addr()?;
        let records = Arc::new(Mutex::new(Vec::new()));
        let errors = Arc::new(Mutex::new(Vec::new()));
        let (stop, stop_signal) = oneshot::channel();
        let task_records = Arc::clone(&records);
        let task_errors = Arc::clone(&errors);
        let task = tokio::spawn(async move {
            run_server(listener, task_records, task_errors, stop_signal).await;
        });
        Ok(Self {
            addr,
            records,
            errors,
            stop: Some(stop),
            task: Some(task),
        })
    }

    pub(crate) fn port(&self) -> u16 {
        self.addr.port()
    }

    pub(crate) async fn snapshot(&self) -> Vec<RequestRecord> {
        self.records.lock().await.clone()
    }

    pub(crate) async fn with_request_dump(&self, outcome: Result<()>) -> Result<()> {
        match outcome {
            Ok(()) => Ok(()),
            Err(error) => {
                let records = self.records.lock().await;
                let dump = records
                    .iter()
                    .enumerate()
                    .map(|(index, record)| format!("request {index}:\n{:#}", record.request))
                    .collect::<Vec<_>>()
                    .join("\n");
                bail!(
                    "{error:#}\nmodel entry written:\n{MODEL_ENTRY}\nfake-server full request dump:\n{dump}"
                )
            }
        }
    }

    pub(crate) async fn ensure_healthy(&self) -> Result<()> {
        let errors = self.errors.lock().await.clone();
        if errors.is_empty() {
            return Ok(());
        }
        bail!("fake server errors: {}", errors.join("; "));
    }

    pub(crate) async fn shutdown(mut self) -> Result<()> {
        if let Some(stop) = self.stop.take() {
            drop(stop);
        }
        if let Some(task) = self.task.take() {
            task.await?;
        }
        self.ensure_healthy().await
    }
}

pub(crate) fn write_models(scratch: &Path, port: u16) -> Result<()> {
    let models = format!(
        "providers:\n  fake:\n    api: openai-completions\n    baseUrl: http://127.0.0.1:{port}/v1\n    apiKey: fake-key\n    models:\n{MODEL_ENTRY}"
    );
    std::fs::write(scratch.join("models.yml"), models)?;
    Ok(())
}

async fn record_server_error(errors: &Arc<Mutex<Vec<String>>>, error: impl ToString) {
    errors.lock().await.push(error.to_string());
}

fn connection_failure(result: Result<Result<()>, JoinError>) -> Option<String> {
    match result {
        Ok(Ok(())) => None,
        Ok(Err(error)) => Some(format!("connection: {error}")),
        Err(error) if !error.is_cancelled() => Some(format!("connection task: {error}")),
        Err(_) => None,
    }
}

async fn record_connection_result(
    errors: &Arc<Mutex<Vec<String>>>,
    result: Result<Result<()>, JoinError>,
) {
    if let Some(message) = connection_failure(result) {
        record_server_error(errors, message).await;
    }
}

async fn run_server(
    listener: TcpListener,
    records: Arc<Mutex<Vec<RequestRecord>>>,
    errors: Arc<Mutex<Vec<String>>>,
    mut stop: oneshot::Receiver<()>,
) {
    let mut clients = JoinSet::new();
    loop {
        tokio::select! {
            _ = &mut stop => break,
            accepted = listener.accept() => {
                match accepted {
                    Ok((stream, _)) => {
                        let records = Arc::clone(&records);
                        clients.spawn(async move {
                            handle_connection(stream, records).await
                        });
                    }
                    Err(error) => {
                        record_server_error(&errors, format!("accept: {error}")).await;
                        break;
                    }
                }
            }
            Some(result) = clients.join_next(), if !clients.is_empty() => {
                record_connection_result(&errors, result).await;
            }
        }
    }
    clients.abort_all();
    while let Some(result) = clients.join_next().await {
        record_connection_result(&errors, result).await;
    }
}

async fn handle_connection(
    mut stream: TcpStream,
    records: Arc<Mutex<Vec<RequestRecord>>>,
) -> Result<()> {
    let Some((method, path, body)) = read_http_request(&mut stream).await? else {
        return Ok(());
    };
    if method != "POST" || !path.ends_with("/chat/completions") {
        stream
            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await?;
        return Ok(());
    }
    let request = match serde_json::from_slice::<Value>(&body) {
        Ok(request) => request,
        Err(error) => {
            stream
                .write_all(
                    b"HTTP/1.1 400 Bad Request\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
                )
                .await?;
            bail!("invalid completion JSON: {error}");
        }
    };
    let record = record_request(request);
    records.lock().await.push(record.clone());
    write_completion(&mut stream, &record).await?;
    Ok(())
}

async fn read_http_request(
    stream: &mut TcpStream,
) -> std::io::Result<Option<(String, String, Vec<u8>)>> {
    const MAX_REQUEST: usize = 16 * 1024 * 1024;
    let mut bytes = Vec::new();
    let mut chunk = [0_u8; 8192];
    loop {
        let count = stream.read(&mut chunk).await?;
        if count == 0 {
            return Ok(None);
        }
        bytes.extend_from_slice(&chunk[..count]);
        if bytes.len() > MAX_REQUEST {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "HTTP request exceeds fake-server limit",
            ));
        }
        let Some(header_end) = find_bytes(&bytes, b"\r\n\r\n") else {
            continue;
        };
        let body_start = header_end + 4;
        let headers = String::from_utf8_lossy(&bytes[..header_end]);
        let content_length = headers
            .lines()
            .find_map(|line| {
                let (name, value) = line.split_once(':')?;
                name.eq_ignore_ascii_case("content-length")
                    .then(|| value.trim().parse::<usize>().ok())
                    .flatten()
            })
            .unwrap_or(0);
        let Some(end) = body_start.checked_add(content_length) else {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                "HTTP content length overflows fake-server limit",
            ));
        };
        if bytes.len() < end {
            continue;
        }
        let request_line = headers.lines().next().unwrap_or_default();
        let mut request_parts = request_line.split_whitespace();
        let method = request_parts.next().unwrap_or_default().to_owned();
        let path = request_parts.next().unwrap_or_default().to_owned();
        return Ok(Some((method, path, bytes[body_start..end].to_vec())));
    }
}

fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

fn record_request(request: Value) -> RequestRecord {
    let messages = request
        .get("messages")
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .unwrap_or_default();
    let first_user = messages
        .iter()
        .find(|message| message.get("role").and_then(Value::as_str) == Some("user"))
        .map(|message| content_text(message.get("content").unwrap_or(&Value::Null)));
    let last_role = messages
        .last()
        .and_then(|message| message.get("role"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    let last_user = messages
        .iter()
        .rev()
        .find(|message| message.get("role").and_then(Value::as_str) == Some("user"))
        .map(|message| content_text(message.get("content").unwrap_or(&Value::Null)));
    let tool_messages = messages
        .iter()
        .filter(|message| message.get("role").and_then(Value::as_str) == Some("tool"))
        .map(|message| content_text(message.get("content").unwrap_or(&Value::Null)))
        .collect();
    let tools = request
        .get("tools")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|tool| {
            tool.get("function")
                .and_then(|function| function.get("name"))
                .and_then(Value::as_str)
                .or_else(|| tool.get("name").and_then(Value::as_str))
                .map(str::to_owned)
        })
        .collect();
    RequestRecord {
        first_user,
        last_user,
        last_role,
        tools,
        tool_messages,
        request: Arc::new(request),
    }
}

pub(crate) fn content_text(content: &Value) -> String {
    match content {
        Value::String(text) => text.clone(),
        Value::Array(parts) => parts
            .iter()
            .map(|part| match part {
                Value::String(text) => text.clone(),
                Value::Object(_) => part
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                _ => String::new(),
            })
            .collect(),
        Value::Object(object) => object
            .get("text")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .unwrap_or_else(|| content.to_string()),
        Value::Null => String::new(),
        _ => content.to_string(),
    }
}

enum Reply {
    Slow,
    ToolCall {
        name: String,
        args: Value,
        id: &'static str,
    },
    Ok,
}

fn asks_for_slow(record: &RequestRecord) -> bool {
    record
        .last_user
        .as_deref()
        .is_some_and(|text| text.contains("SLOW"))
}

fn is_spawn_tool_followup(record: &RequestRecord) -> bool {
    record
        .first_user
        .as_deref()
        .is_some_and(|text| text.contains("SPAWN"))
        && record.last_role.as_deref() == Some("tool")
}

fn requested_spawn_task(record: &RequestRecord) -> Option<&str> {
    if record.last_role.as_deref() != Some("user") {
        return None;
    }
    let (_, task) = record.last_user.as_deref()?.split_once("SPAWN ")?;
    Some(task.trim())
}

fn requested_call(record: &RequestRecord) -> Option<(String, Value)> {
    if record.last_role.as_deref() != Some("user") {
        return None;
    }
    let text = record.last_user.as_deref()?;
    let (_, raw_call) = text.split_once("CALL ")?;
    let call = serde_json::from_str::<Value>(raw_call.trim()).ok()?;
    let name = call.get("name").and_then(Value::as_str)?.to_owned();
    let args = call.get("args").cloned().unwrap_or_else(|| json!({}));
    Some((name, args))
}

fn reply_for(record: &RequestRecord) -> Reply {
    if asks_for_slow(record) || is_spawn_tool_followup(record) {
        return Reply::Slow;
    }
    if let Some(task) = requested_spawn_task(record) {
        return Reply::ToolCall {
            name: "task".to_owned(),
            args: json!({
                "i": "Spawning probe",
                "context": "probe context",
                "tasks": [{"task": task, "solutionSpace": "none"}]
            }),
            id: "fake-task",
        };
    }
    if let Some((name, args)) = requested_call(record) {
        return Reply::ToolCall {
            name,
            args,
            id: "fake-call",
        };
    }
    Reply::Ok
}

async fn write_completion(stream: &mut TcpStream, record: &RequestRecord) -> std::io::Result<()> {
    stream
        .write_all(
            b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-cache\r\nConnection: close\r\n\r\n",
        )
        .await?;
    match reply_for(record) {
        Reply::Slow => send_slow(stream).await,
        Reply::ToolCall { name, args, id } => send_tool_call(stream, &name, &args, id).await,
        Reply::Ok => send_ok(stream).await,
    }
}

async fn send_slow(stream: &mut TcpStream) -> std::io::Result<()> {
    for index in 0..8 {
        if index != 0 {
            tokio::time::sleep(Duration::from_secs(1)).await;
        }
        send_chunk(
            stream,
            json!({
                "id": "fake-slow",
                "object": "chat.completion.chunk",
                "created": 0,
                "model": "fake-1",
                "choices": [{
                    "index": 0,
                    "delta": {"role": "assistant", "content": format!("chunk-{index}")},
                    "finish_reason": Value::Null
                }]
            }),
        )
        .await?;
    }
    send_finish(stream, "stop").await?;
    send_done(stream).await
}

async fn send_ok(stream: &mut TcpStream) -> std::io::Result<()> {
    send_chunk(
        stream,
        json!({
            "id": "fake-ok",
            "object": "chat.completion.chunk",
            "created": 0,
            "model": "fake-1",
            "choices": [{
                "index": 0,
                "delta": {"role": "assistant", "content": "ok"},
                "finish_reason": Value::Null
            }]
        }),
    )
    .await?;
    send_finish(stream, "stop").await?;
    send_done(stream).await
}

async fn send_tool_call(
    stream: &mut TcpStream,
    name: &str,
    args: &Value,
    id: &str,
) -> std::io::Result<()> {
    let arguments = serde_json::to_string(args).map_err(std::io::Error::other)?;
    send_chunk(
        stream,
        json!({
            "id": id,
            "object": "chat.completion.chunk",
            "created": 0,
            "model": "fake-1",
            "choices": [{
                "index": 0,
                "delta": {
                    "role": "assistant",
                    "tool_calls": [{
                        "index": 0,
                        "id": id,
                        "type": "function",
                        "function": {"name": name, "arguments": arguments}
                    }]
                },
                "finish_reason": Value::Null
            }]
        }),
    )
    .await?;
    send_finish(stream, "tool_calls").await?;
    send_done(stream).await
}

async fn send_finish(stream: &mut TcpStream, reason: &str) -> std::io::Result<()> {
    send_chunk(
        stream,
        json!({
            "id": "fake-finish",
            "object": "chat.completion.chunk",
            "created": 0,
            "model": "fake-1",
            "choices": [{"index": 0, "delta": {}, "finish_reason": reason}]
        }),
    )
    .await
}

async fn send_chunk(stream: &mut TcpStream, chunk: Value) -> std::io::Result<()> {
    let text = serde_json::to_string(&chunk).map_err(std::io::Error::other)?;
    stream.write_all(b"data: ").await?;
    stream.write_all(text.as_bytes()).await?;
    stream.write_all(b"\n\n").await?;
    stream.flush().await
}

async fn send_done(stream: &mut TcpStream) -> std::io::Result<()> {
    stream.write_all(b"data: [DONE]\n\n").await?;
    stream.flush().await
}
