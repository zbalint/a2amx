//! Codex hosting: one private `codex app-server` per session, the TUI attached to it
//! with `--remote`, and the daemon's native delivery channel built on its protocol.

use std::os::fd::{AsRawFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use anyhow::{Context, anyhow, bail};
use rustix::fs::{FileType, Mode, OFlags, fstat, openat, readlinkat};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UnixStream;
use tokio::process::{Child, Command};

use crate::harness::system_prompt;
use crate::session::Session;
use crate::store::Store;

/// Request-environment marker for `--no-authorize-peers`, consumed by the daemon.
pub const NO_AUTHORIZE_ENV: &str = "A2AMX_NO_AUTHORIZE_PEERS";
/// Request-environment carrier for a team role, consumed by the daemon.
pub const ROLE_ENV: &str = "A2AMX_ROLE";
const CALL_TIMEOUT: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_millis(500);
// shortcut: a message that never shows up in the thread's items stops blocking the
// queue after this long; a smarter check would compare against turn completion.
const RECEIPT_GIVE_UP: Duration = Duration::from_secs(120);
const MAX_FRAME: usize = 16 * 1024 * 1024;
const ITEMS_PAGE: u32 = 50;
/// The app-server does not validate the key, and the socket is owner-only.
const WS_KEY: &str = "YTJhbXgtY29kZXgtcHJvYmU=";
// shortcut: a fixed mask; masking only matters to intermediaries on a local socket.
const WS_MASK: [u8; 4] = [0x5a, 0xa5, 0x3c, 0xc3];
#[derive(Clone, Debug)]
pub(crate) enum Endpoint {
    Path(PathBuf),
    Confined { host_dir: PathBuf, guest: String },
}

impl Endpoint {
    fn guest_url(&self) -> String {
        match self {
            Self::Path(path) => format!("unix://{}", path.to_string_lossy()),
            Self::Confined { guest, .. } => guest.clone(),
        }
    }
}

pub(crate) fn session_dir(layout: &crate::layout::Layout, session_id: &str) -> PathBuf {
    layout.codex_session_dir(session_id)
}

pub(crate) fn socket_dir(layout: &crate::layout::Layout, session_id: &str) -> PathBuf {
    session_dir(layout, session_id).join(crate::confine::CODEX_SOCKET_SUBDIR)
}

fn guest_socket() -> String {
    format!(
        "/tmp/codex-daemon-{}/app.sock",
        rustix::process::geteuid().as_raw()
    )
}

/// A failed protocol call, split by whether the server could have acted on it.
#[derive(Debug)]
pub(crate) enum CallError {
    /// The server answered with a JSON-RPC error.
    Rejected(String),
    /// The exchange broke; the server may or may not have acted.
    Transport(anyhow::Error),
}

impl std::fmt::Display for CallError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Rejected(message) => write!(f, "{message}"),
            Self::Transport(error) => write!(f, "{error:#}"),
        }
    }
}

impl std::error::Error for CallError {}

/// Minimal JSON-RPC client for the app-server's WebSocket-over-unix-socket transport.
pub(crate) struct Rpc {
    stream: UnixStream,
    buffer: Vec<u8>,
    next_id: u64,
}

fn pinned_socket(host_dir: &Path, guest: &str) -> anyhow::Result<(OwnedFd, PathBuf)> {
    let guest_path = guest
        .strip_prefix("unix://")
        .ok_or_else(|| anyhow!("unexpected socket link"))?;
    let (guest_parent, _) = guest_path
        .rsplit_once('/')
        .ok_or_else(|| anyhow!("unexpected socket link"))?;
    let dir = openat(
        rustix::fs::CWD,
        host_dir,
        OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(|_| anyhow!("unexpected socket link"))?;
    let target =
        readlinkat(&dir, "app.sock", Vec::new()).map_err(|_| anyhow!("unexpected socket link"))?;
    let target = target
        .to_str()
        .map_err(|_| anyhow!("unexpected socket link"))?;
    let prefix = format!("{guest_parent}/");
    let name = target
        .strip_prefix(&prefix)
        .filter(|name| {
            !name.is_empty()
                && name.len() <= 80
                && *name != "."
                && *name != ".."
                && !name.contains('/')
        })
        .ok_or_else(|| anyhow!("unexpected socket link"))?;
    let socket = openat(
        &dir,
        name,
        OFlags::PATH | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
    )
    .map_err(|_| anyhow!("unexpected socket link"))?;
    let stat = fstat(&socket).map_err(|_| anyhow!("unexpected socket link"))?;
    if !FileType::from_raw_mode(stat.st_mode).is_socket() {
        bail!("unexpected socket link");
    }
    let path = PathBuf::from(format!("/proc/self/fd/{}", socket.as_raw_fd()));
    Ok((socket, path))
}

impl Rpc {
    pub(crate) async fn connect(path: &Path) -> anyhow::Result<Self> {
        let attempt = async {
            let linked = path.to_path_buf();
            let target = tokio::task::spawn_blocking(move || std::fs::canonicalize(&linked))
                .await?
                .unwrap_or_else(|_| path.to_path_buf());
            Self::finish_handshake(UnixStream::connect(target).await?).await
        };
        tokio::time::timeout(CALL_TIMEOUT, attempt)
            .await
            .context("connecting to the Codex app-server timed out")?
    }

    pub(crate) async fn connect_endpoint(endpoint: &Endpoint) -> anyhow::Result<Self> {
        let attempt = async {
            match endpoint {
                Endpoint::Path(path) => Self::connect(path).await,
                Endpoint::Confined { host_dir, guest } => {
                    let host_dir = host_dir.clone();
                    let guest = guest.clone();
                    let (fd, path) =
                        tokio::task::spawn_blocking(move || pinned_socket(&host_dir, &guest))
                            .await??;
                    let _fd = fd;
                    Self::finish_handshake(UnixStream::connect(path).await?).await
                }
            }
        };
        tokio::time::timeout(CALL_TIMEOUT, attempt)
            .await
            .context("connecting to the Codex app-server timed out")?
    }

    async fn finish_handshake(mut stream: UnixStream) -> anyhow::Result<Self> {
        let request = format!(
            "GET / HTTP/1.1\r\nHost: localhost\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: {WS_KEY}\r\nSec-WebSocket-Version: 13\r\n\r\n"
        );
        stream.write_all(request.as_bytes()).await?;
        let mut head = Vec::new();
        let mut byte = [0u8; 1];
        while !head.ends_with(b"\r\n\r\n") {
            if head.len() > 8192 {
                bail!("oversized WebSocket handshake response");
            }
            if stream.read(&mut byte).await? == 0 {
                bail!("closed during the WebSocket handshake");
            }
            head.push(byte[0]);
        }
        let status = head.split(|b| *b == b'\r').next().unwrap_or_default();
        if !String::from_utf8_lossy(status).contains(" 101 ") {
            bail!("WebSocket upgrade refused");
        }
        let mut rpc = Self {
            stream,
            buffer: Vec::new(),
            next_id: 0,
        };
        let info = json!({
            "clientInfo": {
                "name": "a2amx",
                "title": "a2amx",
                "version": env!("CARGO_PKG_VERSION"),
            }
        });
        rpc.call("initialize", info)
            .await
            .map_err(|error| anyhow!("{error}"))?;
        rpc.send(&json!({"method": "initialized"})).await?;
        Ok(rpc)
    }

    pub(crate) async fn call(&mut self, method: &str, params: Value) -> Result<Value, CallError> {
        self.next_id += 1;
        let id = self.next_id;
        let exchange = async {
            self.send(&json!({"id": id, "method": method, "params": params}))
                .await?;
            loop {
                let message = self.receive().await?;
                // Notifications and server requests are not ours to answer: this client
                // never subscribes, so it never needs to approve anything.
                if message.get("id").and_then(Value::as_u64) != Some(id)
                    || message.get("method").is_some()
                {
                    continue;
                }
                return Ok(message);
            }
        };
        let message = tokio::time::timeout(CALL_TIMEOUT, exchange)
            .await
            .map_err(|_| CallError::Transport(anyhow!("{method} timed out")))?
            .map_err(CallError::Transport)?;
        if let Some(error) = message.get("error") {
            let text = error
                .get("message")
                .and_then(Value::as_str)
                .unwrap_or("request rejected");
            return Err(CallError::Rejected(text.to_owned()));
        }
        Ok(message.get("result").cloned().unwrap_or(Value::Null))
    }

    async fn send(&mut self, value: &Value) -> anyhow::Result<()> {
        let payload = serde_json::to_vec(value)?;
        self.write_frame(0x1, &payload).await
    }

    async fn write_frame(&mut self, opcode: u8, payload: &[u8]) -> anyhow::Result<()> {
        let mut frame = vec![0x80 | opcode];
        match payload.len() {
            len if len < 126 => frame.push(0x80 | len as u8),
            len if len <= usize::from(u16::MAX) => {
                frame.push(0x80 | 126);
                frame.extend_from_slice(&(len as u16).to_be_bytes());
            }
            len => {
                frame.push(0x80 | 127);
                frame.extend_from_slice(&(len as u64).to_be_bytes());
            }
        }
        frame.extend_from_slice(&WS_MASK);
        frame.extend(
            payload
                .iter()
                .enumerate()
                .map(|(index, byte)| byte ^ WS_MASK[index % 4]),
        );
        self.stream.write_all(&frame).await?;
        Ok(())
    }

    async fn fill(&mut self, wanted: usize) -> anyhow::Result<()> {
        let mut chunk = [0u8; 8192];
        while self.buffer.len() < wanted {
            let count = self.stream.read(&mut chunk).await?;
            if count == 0 {
                bail!("the Codex app-server closed the connection");
            }
            self.buffer.extend_from_slice(&chunk[..count]);
        }
        Ok(())
    }

    /// Next complete JSON text message; answers pings and ignores other frames.
    async fn receive(&mut self) -> anyhow::Result<Value> {
        let mut message = Vec::new();
        loop {
            self.fill(2).await?;
            let (first, second) = (self.buffer[0], self.buffer[1]);
            let (fin, opcode) = (first & 0x80 != 0, first & 0x0f);
            let mut offset = 2;
            let length = match second & 0x7f {
                126 => {
                    self.fill(4).await?;
                    offset = 4;
                    usize::from(u16::from_be_bytes([self.buffer[2], self.buffer[3]]))
                }
                127 => {
                    self.fill(10).await?;
                    offset = 10;
                    let mut bytes = [0u8; 8];
                    bytes.copy_from_slice(&self.buffer[2..10]);
                    usize::try_from(u64::from_be_bytes(bytes)).unwrap_or(usize::MAX)
                }
                short => usize::from(short),
            };
            if length > MAX_FRAME {
                bail!("oversized WebSocket frame");
            }
            self.fill(offset + length).await?;
            let payload: Vec<u8> = self.buffer[offset..offset + length].to_vec();
            self.buffer.drain(..offset + length);
            match opcode {
                0x0 | 0x1 => {
                    message.extend_from_slice(&payload);
                    if message.len() > MAX_FRAME {
                        bail!("oversized WebSocket message");
                    }
                    if fin {
                        return serde_json::from_slice(&message)
                            .context("the Codex app-server sent invalid JSON");
                    }
                }
                0x8 => bail!("the Codex app-server closed the connection"),
                0x9 => self.write_frame(0xa, &payload).await?,
                _ => {}
            }
        }
    }
}

/// What the poller last saw, shared with the delivery channel and status handlers.
#[derive(Default)]
struct LinkState {
    reason: Option<&'static str>,
    thread: Option<String>,
    awaiting: Option<Awaiting>,
}

struct Awaiting {
    id: String,
    envelope: String,
    since: Instant,
}

/// The private app-server of one session and the channel state derived from it.
pub(crate) struct Link {
    endpoint: Endpoint,
    child: Mutex<Option<Child>>,
    state: Mutex<LinkState>,
}

impl Link {
    fn started(endpoint: Endpoint, child: Child) -> Arc<Self> {
        Arc::new(Self {
            endpoint,
            child: Mutex::new(Some(child)),
            state: Mutex::new(LinkState {
                reason: Some("app_server_down"),
                ..LinkState::default()
            }),
        })
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, LinkState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn endpoint(&self) -> &Endpoint {
        &self.endpoint
    }

    /// Why a message cannot be sent right now; `None` when one can.
    pub(crate) fn reason(&self) -> Option<&'static str> {
        self.lock().reason
    }

    /// Thread the next message goes to.
    pub(crate) fn thread(&self) -> Option<String> {
        self.lock().thread.clone()
    }

    /// Records a message `turn/start` accepted, until the thread shows it.
    pub(crate) fn expect(&self, id: &str, envelope: &str) {
        let mut state = self.lock();
        state.awaiting = Some(Awaiting {
            id: id.to_owned(),
            envelope: envelope.to_owned(),
            since: Instant::now(),
        });
        state.reason = Some("in_flight");
    }

    /// The app-server stopped answering; the poller restores the state when it is back.
    pub(crate) fn down(&self) {
        self.lock().reason = Some("app_server_down");
    }

    fn kill(&self) {
        let child = self
            .child
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(mut child) = child {
            // start_kill only signals; kill_on_drop reaps the zombie with the handle.
            let _ = child.start_kill();
        }
    }
}

pub fn executable_error(exe: &Path) -> Option<String> {
    (!exe.is_file()).then(|| {
        format!(
            "the daemon's executable is gone ({}); restart the daemon from the installed binary",
            exe.to_string_lossy()
        )
    })
}

/// Config the app-server needs so its threads can message peers. The token reaches the
/// MCP server through the inherited environment, never argv.
pub(crate) fn server_config(
    exe: &Path,
    authorize_peers: bool,
    role: Option<&str>,
    notice: Option<&str>,
) -> Vec<String> {
    let mut config = vec![
        format!("mcp_servers.a2amx.command={}", json!(exe.to_string_lossy())),
        "mcp_servers.a2amx.args=[\"mcp\"]".to_owned(),
        "mcp_servers.a2amx.env_vars=[\"A2AMX_TOKEN\",\"A2AMX_ADDR\"]".to_owned(),
    ];
    for tool in [
        "list_agents",
        "send_message",
        "message_status",
        "reset_session",
    ] {
        config.push(format!(
            "mcp_servers.a2amx.tools.{tool}.approval_mode=\"approve\""
        ));
    }
    let prompt = system_prompt(authorize_peers, role).map(|prompt| match notice {
        Some(notice) => format!("{prompt}\n\n{notice}"),
        None => prompt,
    });
    if let Some(prompt) = prompt {
        config.push(format!("developer_instructions={}", json!(prompt)));
    } else if let Some(notice) = notice {
        config.push(format!("developer_instructions={}", json!(notice)));
    }
    config
        .into_iter()
        .flat_map(|value| ["-c".to_owned(), value])
        .collect()
}

/// Points the TUI at the session's app-server.
pub(crate) fn wire_argv(argv: Vec<String>, endpoint: &Endpoint) -> Vec<String> {
    let extras = vec!["--remote".to_owned(), endpoint.guest_url()];
    crate::harness::insert_extras(argv, extras)
}

/// What both kinds of app-server start share.
pub(crate) struct AppServerLaunch<'a> {
    pub(crate) program: &'a str,
    pub(crate) layout: &'a crate::layout::Layout,
    pub(crate) session_id: &'a str,
    pub(crate) cwd: Option<&'a Path>,
    pub(crate) env: &'a [(String, String)],
    pub(crate) config: Vec<String>,
}

/// Starts the session's app-server and waits until it accepts connections.
pub(crate) async fn start(
    launch: AppServerLaunch<'_>,
    plan: Option<&crate::confine::Plan>,
) -> anyhow::Result<Arc<Link>> {
    let (endpoint, mut child) = match plan {
        Some(plan) => spawn_confined(launch, plan).await?,
        None => spawn_unconfined(launch).await?,
    };
    wait_until_ready(&mut child, &endpoint).await?;
    Ok(Link::started(endpoint, child))
}

async fn spawn_unconfined(launch: AppServerLaunch<'_>) -> anyhow::Result<(Endpoint, Child)> {
    let dir = launch.layout.codex_dir();
    let socket = dir.join(format!("{}.sock", launch.session_id));
    let prepare = {
        let (dir, socket) = (dir.clone(), socket.clone());
        move || -> anyhow::Result<()> {
            use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(&dir)?;
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))?;
            match std::fs::remove_file(&socket) {
                Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.into()),
                _ => Ok(()),
            }
        }
    };
    tokio::task::spawn_blocking(prepare).await??;
    let mut command = Command::new(launch.program);
    command
        .arg("app-server")
        .arg("--listen")
        .arg(format!("unix://{}", socket.to_string_lossy()))
        .args(launch.config)
        .env_clear()
        .envs(launch.env.iter().map(|(key, value)| (key, value)))
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .kill_on_drop(true);
    // With --remote the TUI's threads start in the app-server's directory, not its own.
    if let Some(cwd) = launch.cwd {
        command.current_dir(cwd);
    }
    let child = command
        .spawn()
        .with_context(|| format!("starting {} app-server", launch.program))?;
    Ok((Endpoint::Path(socket), child))
}

async fn spawn_confined(
    launch: AppServerLaunch<'_>,
    plan: &crate::confine::Plan,
) -> anyhow::Result<(Endpoint, Child)> {
    let host_dir = socket_dir(launch.layout, launch.session_id);
    let guest = guest_socket();
    let endpoint = Endpoint::Confined {
        host_dir,
        guest: format!("unix://{guest}"),
    };
    let prepare_dir = session_dir(launch.layout, launch.session_id);
    tokio::task::spawn_blocking(move || reset_socket_dir(prepare_dir)).await??;
    let mut command_argv = vec![
        launch.program.to_owned(),
        "app-server".to_owned(),
        "--listen".to_owned(),
        format!("unix://{guest}"),
    ];
    command_argv.extend(launch.config);
    let command_argv = plan.wrap_app_server(command_argv)?;
    let command_env = launch.env.to_vec();
    let command_cwd = launch.cwd.map(Path::to_path_buf);
    let handle = tokio::runtime::Handle::current();
    let child = crate::session::spawn_on_worker(move || {
        let _guard = handle.enter();
        let Some(program) = command_argv.first() else {
            bail!("Codex app-server command is empty");
        };
        let mut command = Command::new(program);
        command
            .args(&command_argv[1..])
            .env_clear()
            .envs(command_env)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .kill_on_drop(true);
        if let Some(cwd) = command_cwd {
            command.current_dir(cwd);
        }
        command
            .spawn()
            .with_context(|| format!("starting {program} app-server"))
    })
    .await?;
    Ok((endpoint, child))
}

async fn wait_until_ready(child: &mut Child, endpoint: &Endpoint) -> anyhow::Result<()> {
    // The first start after a host reboot is slow (cold caches, Codex's own /tmp state).
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut last = anyhow!("not started");
    loop {
        if let Some(status) = child.try_wait()? {
            bail!("the Codex app-server exited at startup ({status}); last error: {last:#}");
        }
        match Rpc::connect_endpoint(endpoint).await {
            Ok(_) => break,
            Err(error) => last = error,
        }
        if Instant::now() >= deadline {
            bail!("the Codex app-server did not become ready: {last:#}");
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    Ok(())
}

fn reset_socket_dir(session_dir: PathBuf) -> anyhow::Result<()> {
    use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
    match std::fs::remove_dir_all(&session_dir) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            return Err(error.into());
        }
        _ => {}
    }
    let socket_dir = session_dir.join(crate::confine::CODEX_SOCKET_SUBDIR);
    std::fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&socket_dir)?;
    std::fs::set_permissions(&session_dir, std::fs::Permissions::from_mode(0o700))?;
    std::fs::set_permissions(&socket_dir, std::fs::Permissions::from_mode(0o700))?;
    Ok(())
}

struct Observed {
    thread: Option<String>,
    reason: Option<&'static str>,
}

/// Picks the session's thread among those the app-server has loaded and names what
/// stops delivery to it.
async fn observe(rpc: &mut Rpc) -> Result<Observed, CallError> {
    let loaded = rpc.call("thread/loaded/list", json!({})).await?;
    let ids: Vec<String> = loaded
        .get("data")
        .and_then(Value::as_array)
        .map(|ids| {
            ids.iter()
                .filter_map(|id| id.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    // shortcut: the most recently updated loaded thread wins; the TUI's /new leaves the
    // old one loaded. Match on something the TUI reports if two threads ever alternate.
    let mut best: Option<(i64, String, Value)> = None;
    for id in ids {
        let read = rpc.call("thread/read", json!({"threadId": id})).await?;
        let Some(thread) = read.get("thread") else {
            continue;
        };
        let updated = thread.get("updatedAt").and_then(Value::as_i64).unwrap_or(0);
        if best.as_ref().is_none_or(|(seen, _, _)| updated >= *seen) {
            best = Some((
                updated,
                id,
                thread.get("status").cloned().unwrap_or(Value::Null),
            ));
        }
    }
    let Some((_, thread, status)) = best else {
        return Ok(Observed {
            thread: None,
            reason: Some("no_thread"),
        });
    };
    let flags = status
        .get("activeFlags")
        .and_then(Value::as_array)
        .is_some_and(|flags| !flags.is_empty());
    let reason = match status.get("type").and_then(Value::as_str) {
        Some("idle") => None,
        Some("active") if flags => Some("waiting_on_approval"),
        Some("active") => None,
        Some("systemError") => Some("thread_error"),
        _ => Some("no_thread"),
    };
    Ok(Observed {
        thread: Some(thread),
        reason,
    })
}

/// Text of the user message carrying `client_id`, if the thread has it.
async fn find_message(
    rpc: &mut Rpc,
    thread: &str,
    client_id: &str,
) -> Result<Option<String>, CallError> {
    let items = rpc
        .call(
            "thread/items/list",
            json!({"threadId": thread, "limit": ITEMS_PAGE, "sortDirection": "desc"}),
        )
        .await?;
    let found = items
        .get("data")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.get("item"))
        .find(|item| {
            item.get("type").and_then(Value::as_str) == Some("userMessage")
                && item.get("clientId").and_then(Value::as_str) == Some(client_id)
        })
        .map(|item| {
            item.get("content")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|part| part.get("text").and_then(Value::as_str))
                .collect::<String>()
        });
    Ok(found)
}

/// Context of one session's poll task, built once by `run`.
struct Poller {
    session: Arc<Session>,
    link: Arc<Link>,
    store: Store,
    boot: String,
}

impl Poller {
    /// Runs one poll pass against the app-server and publishes the resulting link state.
    async fn poll(&self, rpc: &mut Option<Rpc>) -> anyhow::Result<()> {
        let connection = match rpc {
            Some(connection) => connection,
            None => rpc.insert(Rpc::connect_endpoint(self.link.endpoint()).await?),
        };
        let observed = observe(connection).await?;
        let settled = self.settle(connection, &observed).await?;
        self.publish(observed, settled);
        Ok(())
    }

    /// Resolves the awaited receipt; returns `true` when the wait is over (item found or
    /// give-up elapsed with no hold reason). Kept separate from `publish` because this
    /// awaits RPC and store calls while `publish` holds the link mutex.
    async fn settle(&self, rpc: &mut Rpc, observed: &Observed) -> anyhow::Result<bool> {
        // Release the link lock before awaiting find_message so the spawned future stays Send.
        let awaiting = {
            let state = self.link.lock();
            state
                .awaiting
                .as_ref()
                .map(|a| (a.id.clone(), a.envelope.clone(), a.since))
        };
        let (Some((id, envelope, since)), Some(thread)) = (&awaiting, &observed.thread) else {
            return Ok(false);
        };
        match find_message(rpc, thread, id).await? {
            Some(text) => {
                if text == *envelope {
                    crate::daemon::record_receipt(&self.store, &self.boot, &self.session, id)
                        .await?;
                }
                Ok(true)
            }
            None => Ok(since.elapsed() >= RECEIPT_GIVE_UP && observed.reason.is_none()),
        }
    }

    /// Commits the observed state to the link and wakes delivery if anything changed or settled.
    fn publish(&self, observed: Observed, settled: bool) {
        let mut state = self.link.lock();
        if settled {
            state.awaiting = None;
        }
        let reason = observed
            .reason
            .or_else(|| state.awaiting.is_some().then_some("in_flight"));
        let changed = state.reason != reason || state.thread != observed.thread;
        state.reason = reason;
        state.thread = observed.thread;
        if changed || settled {
            self.session.message_notify().notify_one();
        }
    }

    /// Marks the app-server down and wakes the delivery loop when the reason changes
    /// (unlike `Link::down`, which only sets it).
    fn mark_down(&self) {
        let changed = self.link.lock().reason.replace("app_server_down") != Some("app_server_down");
        if changed {
            self.session.message_notify().notify_one();
        }
    }
}

/// Keeps the link's state current and turns thread items into receipts, until the
/// session exits.
pub(crate) async fn run(session: Arc<Session>, link: Arc<Link>, store: Store, boot: String) {
    let poller = Poller {
        session,
        link,
        store,
        boot,
    };
    let mut rpc: Option<Rpc> = None;
    let mut interval = tokio::time::interval(POLL);
    loop {
        interval.tick().await;
        if poller.session.exit_code().is_some() {
            poller.link.kill();
            return;
        }
        if let Err(error) = poller.poll(&mut rpc).await {
            tracing::debug!(%error, "Codex app-server poll failed");
            rpc = None;
            poller.mark_down();
        }
    }
}
