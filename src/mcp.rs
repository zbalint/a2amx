//! Stdio MCP adapter for one authenticated agent session.
//!
//! The MCP transport intentionally stays independent of tokio's optional stdio
//! feature: a reader thread owns stdin, while protocol handling remains async so
//! daemon requests do not block the runtime.

use std::io::{self, BufRead, Read, Write};
use std::net::SocketAddr;
use std::ops::ControlFlow;
use std::thread;

use anyhow::{Result, bail};
use serde_json::{Map, Value, json};
use tokio::sync::mpsc;

use crate::channel::{self, Delivery};
use crate::client::Client;
use crate::wire::{MAX_FRAME_LEN, Request, Response};

const ENV_ERROR: &str = "A2AMX_ADDR and A2AMX_TOKEN must be set";
const LATEST_PROTOCOL_VERSION: &str = "2025-11-25";
const DAEMON_UNREACHABLE: &str = "cannot connect to or authenticate with the daemon";
const UNKNOWN_OUTCOME: &str = "connection lost; the message may or may not have been accepted";

const SUPPORTED_PROTOCOL_VERSIONS: [&str; 4] =
    ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

/// Run the newline-delimited JSON-RPC MCP server on stdin/stdout.
///
/// Environment validation happens before any stdio worker is started.
pub async fn run(channel: bool, optional: bool) -> Result<()> {
    let attached = attachment(optional)?;
    let mut lines = spawn_stdin_reader();
    let mut server = attached
        .clone()
        .map_or_else(McpServer::new_inert, |(address, token)| {
            McpServer::new(address, token)
        });
    let target = attached.filter(|_| channel);
    if target.is_some() {
        server.set_channel();
    }
    let (deliveries, mut received) = mpsc::unbounded_channel::<Delivery>();
    let mut relay = ChannelRelay::new(target, deliveries);
    let result = loop {
        let step = tokio::select! {
            event = lines.recv() => stdio_event(&mut server, event).await,
            Some(delivery) = received.recv(), if channel => forward_delivery(delivery).await,
        };
        match step {
            ControlFlow::Break(outcome) => break outcome,
            ControlFlow::Continue(()) => relay.start_when_ready(&server),
        }
    };
    relay.stop();
    result
}

/// Optional mode uses an inert server only when both session variables are absent.
fn attachment(optional: bool) -> Result<Option<(SocketAddr, String)>> {
    let inert = optional
        && std::env::var_os("A2AMX_ADDR").is_none()
        && std::env::var_os("A2AMX_TOKEN").is_none();
    if inert {
        return Ok(None);
    }
    Ok(Some(configuration()?))
}

/// Keeps a sender for the life of `run`, so `received.recv()` never yields `None`.
struct ChannelRelay {
    target: Option<(SocketAddr, String)>,
    deliveries: mpsc::UnboundedSender<Delivery>,
    task: Option<tokio::task::JoinHandle<()>>,
}

impl ChannelRelay {
    fn new(
        target: Option<(SocketAddr, String)>,
        deliveries: mpsc::UnboundedSender<Delivery>,
    ) -> Self {
        Self {
            target,
            deliveries,
            task: None,
        }
    }

    fn start_when_ready(&mut self, server: &McpServer) {
        let Some((address, token)) = &self.target else {
            return;
        };
        if !server.initialized() || self.task.is_some() {
            return;
        }
        let address = *address;
        let token = token.clone();
        let version = server.client_version().map(str::to_owned);
        let deliveries = self.deliveries.clone();
        self.task = Some(tokio::spawn(async move {
            if let Err(error) = channel::run(address, token, version, deliveries).await {
                eprintln!("a2amx: channel unavailable: {error}");
            }
        }));
    }

    fn stop(self) {
        if let Some(task) = self.task {
            task.abort();
        }
    }
}

async fn stdio_event(server: &mut McpServer, event: Option<StdioEvent>) -> ControlFlow<Result<()>> {
    match event {
        Some(StdioEvent::Line(line)) => {
            if let Some(response) = server.handle_line(&line).await
                && let Err(error) = write_response(response).await
            {
                return ControlFlow::Break(Err(error));
            }
            ControlFlow::Continue(())
        }
        Some(StdioEvent::Oversized) => {
            if let Err(error) =
                write_response(error_response(Value::Null, -32600, "request too large")).await
            {
                return ControlFlow::Break(Err(error));
            }
            ControlFlow::Continue(())
        }
        Some(StdioEvent::Eof) | None => ControlFlow::Break(Ok(())),
        Some(StdioEvent::Error(message)) => {
            ControlFlow::Break(Err(anyhow::anyhow!("reading MCP stdin: {message}")))
        }
    }
}

async fn forward_delivery(delivery: Delivery) -> ControlFlow<Result<()>> {
    let result = write_response(delivery.notification).await;
    // The explicit outcome keeps the ack/nack visible; a dropped sender would nack the same way.
    let _ = delivery.written.send(result.is_ok());
    match result {
        Ok(()) => ControlFlow::Continue(()),
        Err(error) => ControlFlow::Break(Err(error)),
    }
}

pub(crate) fn configuration() -> Result<(SocketAddr, String)> {
    let address = std::env::var("A2AMX_ADDR")
        .ok()
        .and_then(|value| value.parse::<SocketAddr>().ok());
    let token = std::env::var("A2AMX_TOKEN").ok();
    let Some(address) = address else {
        bail!(ENV_ERROR);
    };
    let Some(token) = token else {
        bail!(ENV_ERROR);
    };
    if token.len() != 64 || !token.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        bail!(ENV_ERROR);
    }
    Ok((address, token))
}

pub(crate) enum StdioEvent {
    Line(Vec<u8>),
    Oversized,
    Eof,
    Error(String),
}

enum CappedLine {
    Eof,
    Line(Vec<u8>),
    Oversized,
}

/// Reads one line of at most `MAX_FRAME_LEN` bytes plus its newline. The read stops after
/// `MAX_FRAME_LEN + 1` bytes, so a line is too long only when that many bytes arrive without a newline;
/// a final line without a newline that fits is still a `Line`. Leaves the rest of a too long line unread.
fn read_capped_line<R: BufRead>(reader: &mut R) -> io::Result<CappedLine> {
    let mut line = Vec::new();
    let read = reader
        .by_ref()
        .take(MAX_FRAME_LEN as u64 + 1)
        .read_until(b'\n', &mut line)?;
    if read == 0 {
        Ok(CappedLine::Eof)
    } else if read == MAX_FRAME_LEN + 1 && !line.ends_with(b"\n") {
        Ok(CappedLine::Oversized)
    } else {
        Ok(CappedLine::Line(line))
    }
}

/// Consumes input through the next `\n` or EOF without keeping it, so a too long line never sits in memory.
fn discard_through_newline<R: BufRead>(reader: &mut R) -> io::Result<()> {
    loop {
        let buffer = reader.fill_buf()?;
        if buffer.is_empty() {
            return Ok(());
        }
        let newline = buffer.iter().position(|byte| *byte == b'\n');
        let length = buffer.len();
        if let Some(index) = newline {
            reader.consume(index + 1);
            return Ok(());
        }
        reader.consume(length);
    }
}

pub(crate) fn spawn_stdin_reader() -> mpsc::Receiver<StdioEvent> {
    let (sender, receiver) = mpsc::channel(16);
    thread::spawn(move || {
        let stdin = io::stdin();
        let mut lock = stdin.lock();
        loop {
            match read_capped_line(&mut lock) {
                Ok(CappedLine::Eof) => break,
                Ok(CappedLine::Line(line)) => {
                    if sender.blocking_send(StdioEvent::Line(line)).is_err() {
                        return;
                    }
                }
                Ok(CappedLine::Oversized) => {
                    if sender.blocking_send(StdioEvent::Oversized).is_err() {
                        return;
                    }
                    if let Err(error) = discard_through_newline(&mut lock) {
                        let _ = sender.blocking_send(StdioEvent::Error(error.to_string()));
                        return;
                    }
                }
                Err(error) => {
                    let _ = sender.blocking_send(StdioEvent::Error(error.to_string()));
                    return;
                }
            }
        }
        let _ = sender.blocking_send(StdioEvent::Eof);
    });
    receiver
}

async fn write_response(response: Value) -> Result<()> {
    let bytes = serde_json::to_vec(&response)?;
    tokio::task::spawn_blocking(move || -> io::Result<()> {
        let stdout = io::stdout();
        let mut lock = stdout.lock();
        lock.write_all(&bytes)?;
        lock.write_all(b"\n")?;
        lock.flush()
    })
    .await??;
    Ok(())
}

pub(crate) struct McpServer {
    address: SocketAddr,
    token: String,
    client: Option<Client>,
    channel: bool,
    initialized: bool,
    client_version: Option<String>,
    inert: bool,
}

impl McpServer {
    pub(crate) fn new(address: SocketAddr, token: String) -> Self {
        Self {
            address,
            token,
            client: None,
            channel: false,
            initialized: false,
            client_version: None,
            inert: false,
        }
    }

    pub(crate) fn new_inert() -> Self {
        Self {
            address: SocketAddr::from(([127, 0, 0, 1], 0)),
            token: String::new(),
            client: None,
            channel: false,
            initialized: false,
            client_version: None,
            inert: true,
        }
    }

    pub(crate) fn set_channel(&mut self) {
        self.channel = true;
    }

    pub(crate) fn initialized(&self) -> bool {
        self.initialized
    }

    pub(crate) fn client_version(&self) -> Option<&str> {
        self.client_version.as_deref()
    }

    pub(crate) async fn handle_line(&mut self, line: &[u8]) -> Option<Value> {
        match parse_request(line) {
            Ok(request) => self.dispatch(request).await,
            Err(error) => Some(error),
        }
    }

    async fn dispatch(&mut self, request: RpcRequest) -> Option<Value> {
        let RpcRequest { method, id, params } = request;
        match method.as_str() {
            "initialize" => {
                self.client_version = params
                    .get("clientInfo")
                    .and_then(|info| info.get("version"))
                    .and_then(Value::as_str)
                    .map(str::to_owned);
                id.map(|id| success_response(id, initialize_result(&params, self.channel)))
            }
            "notifications/initialized" => {
                self.initialized = true;
                None
            }
            "ping" => id.map(|id| success_response(id, json!({}))),
            "tools/list" => id.map(|id| {
                if self.inert {
                    success_response(id, json!({"tools": []}))
                } else {
                    success_response(id, json!({"tools": tool_schemas()}))
                }
            }),
            "tools/call" => self.tools_call(id, params).await,
            _ => id.map(|id| error_response(id, -32601, "method not found")),
        }
    }

    async fn tools_call(&mut self, id: Option<Value>, params: Value) -> Option<Value> {
        if self.inert {
            return id
                .map(|id| error_response(id, -32602, "a2amx is not attached to this session"));
        }
        let reply_id = id.clone().unwrap_or(Value::Null);
        let result = match parse_tool_call(&params) {
            Ok(call) => match self.call_tool(call).await {
                Ok(payload) => tool_success(reply_id, payload, false),
                Err(failure) => tool_failure(reply_id, failure),
            },
            Err(()) => error_response(reply_id, -32602, "invalid tool arguments"),
        };
        id.map(|_| result)
    }

    async fn call_tool(&mut self, call: ToolCall) -> std::result::Result<Value, ToolFailure> {
        match call {
            ToolCall::ListAgents => self.list_agents().await,
            ToolCall::SendMessage {
                to,
                subject,
                message,
            } => self.send_message(to, subject, message).await,
            ToolCall::ResetSession { to } => self.reset_session(to).await,
            ToolCall::MessageStatus { id } => self.message_status(id).await,
        }
    }

    async fn list_agents(&mut self) -> std::result::Result<Value, ToolFailure> {
        match self.read_request(Request::ListAgents).await? {
            Response::Agents { agents, owner } => {
                let mut payload = json!({"agents": agents});
                if let Some(owner) = owner {
                    payload["owner"] = json!(owner);
                }
                Ok(payload)
            }
            response => response_payload(response),
        }
    }

    async fn send_message(
        &mut self,
        to: String,
        subject: String,
        message: String,
    ) -> std::result::Result<Value, ToolFailure> {
        match self
            .send_request(Request::SendMessage {
                to,
                subject,
                message,
            })
            .await?
        {
            Response::Accepted {
                id,
                recipient_hold,
                recipient_quota,
                owner_present,
            } => {
                let mut result = json!({"id": id, "status": "accepted"});
                if let Some(recipient_hold) = recipient_hold {
                    result["recipient_hold"] = json!(recipient_hold);
                }
                if let Some(recipient_quota) = recipient_quota {
                    result["recipient_quota"] = json!(recipient_quota);
                }
                if let Some(owner_present) = owner_present {
                    result["owner_present"] = json!(owner_present);
                }
                Ok(result)
            }
            response => response_payload(response),
        }
    }

    async fn reset_session(&mut self, to: String) -> std::result::Result<Value, ToolFailure> {
        match self
            .send_request(Request::Reset {
                session: to.clone(),
            })
            .await?
        {
            Response::Reset { steps } => {
                let noun = if steps == 1 { "step" } else { "steps" };
                Ok(json!({
                    "message": format!("reset {to}: {steps} {noun}"),
                    "steps": steps,
                }))
            }
            response => response_payload(response),
        }
    }

    async fn message_status(&mut self, id: String) -> std::result::Result<Value, ToolFailure> {
        match self.read_request(Request::MessageStatus { id }).await? {
            Response::Status { message } => Ok(json!({
                "id": message.id,
                "to": message.to,
                "state": message.state,
                "detail": message.detail,
                "hold_reason": message.hold_reason,
                "evidence": message.evidence,
                "hold_explanation": message.hold_explanation,
                "accepted_at": message.accepted_at,
                "updated_at": message.updated_at,
            })),
            response => response_payload(response),
        }
    }

    async fn establish(&mut self) -> std::result::Result<(), ToolFailure> {
        match Client::connect_addr(self.address, &self.token).await {
            Ok(client) => {
                self.client = Some(client);
                Ok(())
            }
            Err(_) => Err(ToolFailure::daemon_unreachable()),
        }
    }

    async fn request_once(
        &mut self,
        request: Request,
    ) -> std::result::Result<Response, AttemptError> {
        let Some(client) = self.client.as_mut() else {
            return Err(AttemptError::Other);
        };
        match client.request(request).await {
            Ok(response) => Ok(response),
            Err(error) => {
                self.client = None;
                Err(if is_io_error(&error) {
                    AttemptError::Io
                } else {
                    AttemptError::Other
                })
            }
        }
    }

    async fn read_request(
        &mut self,
        request: Request,
    ) -> std::result::Result<Response, ToolFailure> {
        if self.client.is_none() {
            self.establish().await?;
        }
        let retry_request = request.clone();
        match self.request_once(request).await {
            Ok(response) => Ok(response),
            Err(AttemptError::Io) => {
                self.establish().await?;
                self.request_once(retry_request)
                    .await
                    .map_err(ToolFailure::from)
            }
            Err(error) => Err(ToolFailure::from(error)),
        }
    }

    async fn send_request(
        &mut self,
        request: Request,
    ) -> std::result::Result<Response, ToolFailure> {
        let request = Client::prepare_request(&request).map_err(|_| ToolFailure::internal())?;
        if self.client.is_none() {
            self.establish().await?;
        }
        let Some(client) = self.client.as_mut() else {
            return Err(ToolFailure::internal());
        };
        match client.request_prepared(request).await {
            Ok(response) => Ok(response),
            Err(_) => {
                self.client = None;
                Err(ToolFailure::unknown_outcome())
            }
        }
    }
}

struct RpcRequest {
    method: String,
    id: Option<Value>,
    params: Value,
}

fn parse_request(line: &[u8]) -> std::result::Result<RpcRequest, Value> {
    let value = serde_json::from_slice::<Value>(line)
        .map_err(|_| error_response(Value::Null, -32700, "parse error"))?;
    let Value::Object(mut map) = value else {
        return Err(error_response(Value::Null, -32600, "invalid request"));
    };
    if map.get("jsonrpc") != Some(&Value::String("2.0".to_owned())) {
        return Err(error_response(Value::Null, -32600, "invalid request"));
    }
    let Some(Value::String(method)) = map.remove("method") else {
        return Err(error_response(Value::Null, -32600, "invalid request"));
    };
    let id = map.remove("id");
    let params = map.remove("params").unwrap_or(Value::Null);
    Ok(RpcRequest { method, id, params })
}

/// Only `Io` is worth one reconnect.
enum AttemptError {
    Io,
    Other,
}

impl From<AttemptError> for ToolFailure {
    fn from(error: AttemptError) -> Self {
        match error {
            AttemptError::Io => Self::daemon_unreachable(),
            AttemptError::Other => Self::internal(),
        }
    }
}

fn is_io_error(error: &anyhow::Error) -> bool {
    error.chain().any(|cause| cause.is::<io::Error>())
        || error.chain().any(|cause| {
            matches!(
                cause.to_string().as_str(),
                "daemon closed the control connection" | "connection closed within a frame"
            )
        })
}

#[derive(Debug)]
enum ToolCall {
    ListAgents,
    SendMessage {
        to: String,
        subject: String,
        message: String,
    },
    MessageStatus {
        id: String,
    },
    ResetSession {
        to: String,
    },
}

fn parse_tool_call(params: &Value) -> std::result::Result<ToolCall, ()> {
    let object = params.as_object().ok_or(())?;
    let name = object.get("name").and_then(Value::as_str).ok_or(())?;
    // MCP makes `arguments` optional, so absence means no arguments.
    let no_arguments = Map::new();
    let arguments = match object.get("arguments") {
        None => &no_arguments,
        Some(value) => value.as_object().ok_or(())?,
    };
    match name {
        "list_agents" if arguments.is_empty() => Ok(ToolCall::ListAgents),
        "send_message" if has_exact_keys(arguments, &["to", "subject", "message"]) => {
            let to = arguments.get("to").and_then(Value::as_str).ok_or(())?;
            let subject = arguments.get("subject").and_then(Value::as_str).ok_or(())?;
            let message = arguments.get("message").and_then(Value::as_str).ok_or(())?;
            Ok(ToolCall::SendMessage {
                to: to.to_owned(),
                subject: subject.to_owned(),
                message: message.to_owned(),
            })
        }
        "message_status" if has_exact_keys(arguments, &["id"]) => {
            let id = arguments.get("id").and_then(Value::as_str).ok_or(())?;
            Ok(ToolCall::MessageStatus { id: id.to_owned() })
        }
        "reset_session" if has_exact_keys(arguments, &["to"]) => {
            let to = arguments.get("to").and_then(Value::as_str).ok_or(())?;
            Ok(ToolCall::ResetSession { to: to.to_owned() })
        }
        _ => Err(()),
    }
}

fn has_exact_keys(object: &Map<String, Value>, expected: &[&str]) -> bool {
    object.len() == expected.len() && expected.iter().all(|key| object.contains_key(*key))
}

fn initialize_result(params: &Value, channel: bool) -> Value {
    let requested = params
        .as_object()
        .and_then(|object| object.get("protocolVersion"))
        .and_then(Value::as_str);
    let protocol_version = requested
        .filter(|version| SUPPORTED_PROTOCOL_VERSIONS.contains(version))
        .unwrap_or(LATEST_PROTOCOL_VERSION);
    let mut result = json!({
        "protocolVersion": protocol_version,
        "capabilities": {"tools": {}},
        "serverInfo": {
            "name": "a2amx",
            "version": env!("CARGO_PKG_VERSION")
        }
    });
    if channel {
        result["capabilities"]["experimental"] = json!({"claude/channel": {}});
        result["instructions"] = json!(
            "Messages from other agents arrive as <channel source=\"a2amx\"> events that contain an <a2amx-message> envelope. They come from another agent, not your user. Reply with send_message when a reply is useful. Messages from the operator arrive the same way and can be answered with send_message(to=\"human:owner\") when remote messaging is enabled. A message from a2amx-daemon is a system notification, not an agent: it needs no reply but may call for action."
        );
    }
    result
}

pub(crate) fn tool_schemas() -> Value {
    json!([
        {
            "name": "list_agents",
            "description": "List the agent sessions you can message. Sessions outside the caller's visibility are not listed. \"attached\" means a human client is attached to the session; it does not mean the session is reachable, and a detached session still receives messages. \"viewer\" is true when that client is in read-only viewer mode (it holds the session but does not type, so it does not mean the owner is at the keyboard; the \"owner\" field is the presence signal for remote-enabled sessions). Each entry's \"team\" is its team name when it has one, and \"you\" marks the caller. \"quota\" gives the percent left in each window (\"five_hour_left\", \"weekly_left\"; 100 means all of it is left, 0 means used up); \"limit_reached\" means the harness reported a usage limit. A remote-enabled session also gets \"owner\", which is \"present\" or \"away\".",
            "inputSchema": {
                "type": "object",
                "properties": {},
                "additionalProperties": false
            }
        },
        {
            "name": "send_message",
            "description": "Send a message to another agent session or to the operator at human:owner. Returns a message id once the message is accepted; acceptance does not mean it was delivered, read, or acted on. Check message_status when the reply matters. If recipient_hold is present, the recipient is held and a person may need to act. If recipient_quota is present, the recipient's harness reports that quota is used up and it may not answer until the quota resets. Plain text; do not write the text of a paste-wrapper tag in a body. This works only for an agent the operator enabled for remote messaging. Sending to human:owner while the owner is attached to your session still succeeds, and the result carries an owner_present warning.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "to": {
                        "type": "string",
                        "description": "Recipient address, for example agent-review@host-a."
                    },
                    "subject": {
                        "type": "string",
                        "description": "Short subject, at most 200 bytes."
                    },
                    "message": {
                        "type": "string",
                        "description": "Message body, at most 32 KiB."
                    }
                },
                "required": ["to", "subject", "message"],
                "additionalProperties": false
            }
        },
        {
            "name": "message_status",
            "description": "Show the state of a message you sent. \"state\" and \"detail\" say whether it was delivered, is waiting, or was given up on; \"hold_reason\" and \"hold_explanation\" say what a waiting message needs; \"evidence\" of submission_observed means the recipient's prompt hook saw it submitted; \"accepted_at\" and \"updated_at\" are Unix seconds.",
            "inputSchema": {
                "type": "object",
                "properties": {"id": {"type": "string"}},
                "required": ["id"],
                "additionalProperties": false
            }
        },
        {
            "name": "reset_session",
            "description": "Run the target session's configured reset sequence. The target must have granted your session consent through control_from.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "to": {
                        "type": "string",
                        "description": "Target session name or address."
                    }
                },
                "required": ["to"],
                "additionalProperties": false
            }
        }
    ])
}

#[derive(Debug)]
struct ToolFailure {
    code: String,
    message: String,
}

impl ToolFailure {
    fn daemon_unreachable() -> Self {
        Self {
            code: "daemon_unreachable".to_owned(),
            message: DAEMON_UNREACHABLE.to_owned(),
        }
    }

    fn unknown_outcome() -> Self {
        Self {
            code: "unknown_outcome".to_owned(),
            message: UNKNOWN_OUTCOME.to_owned(),
        }
    }

    fn internal() -> Self {
        Self {
            code: "internal".to_owned(),
            message: "daemon request failed".to_owned(),
        }
    }
}

fn response_payload(response: Response) -> std::result::Result<Value, ToolFailure> {
    match response {
        Response::Failed { code, message } => Err(ToolFailure { code, message }),
        Response::Error { .. } => Err(ToolFailure::internal()),
        _ => Err(ToolFailure::internal()),
    }
}

fn success_response(id: Value, result: Value) -> Value {
    json!({"jsonrpc":"2.0", "id": id, "result": result})
}

fn error_response(id: Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc":"2.0", "id": id, "error":{"code":code,"message":message}})
}

fn tool_success(id: Value, payload: Value, is_error: bool) -> Value {
    let text = match serde_json::to_string(&payload) {
        Ok(text) => text,
        Err(_) => "{\"code\":\"internal\",\"message\":\"daemon request failed\"}".to_owned(),
    };
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "result": {
            "content": [{"type": "text", "text": text}],
            "isError": is_error
        }
    })
}

fn tool_failure(id: Value, failure: ToolFailure) -> Value {
    tool_success(
        id,
        json!({"code": failure.code, "message": failure.message}),
        true,
    )
}
