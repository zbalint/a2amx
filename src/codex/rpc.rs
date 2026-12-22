//! The JSON-RPC client over the app-server's WebSocket.

use std::os::fd::{AsRawFd, OwnedFd};
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{Context, anyhow, bail};
use rustix::fs::{FileType, Mode, OFlags, fstat, openat, readlinkat};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::UnixStream;

use super::Endpoint;

const CALL_TIMEOUT: Duration = Duration::from_secs(10);
const MAX_FRAME: usize = 16 * 1024 * 1024;
/// The app-server does not validate the key, and the socket is owner-only.
const WS_KEY: &str = "YTJhbXgtY29kZXgtcHJvYmU=";
// shortcut: a fixed mask; masking only matters to intermediaries on a local socket.
const WS_MASK: [u8; 4] = [0x5a, 0xa5, 0x3c, 0xc3];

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

    async fn read_frame(&mut self) -> anyhow::Result<(bool, u8, Vec<u8>)> {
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
        let payload = self.buffer[offset..offset + length].to_vec();
        self.buffer.drain(..offset + length);
        Ok((fin, opcode, payload))
    }

    /// Next complete JSON text message; answers pings and ignores other frames.
    async fn receive(&mut self) -> anyhow::Result<Value> {
        let mut message = Vec::new();
        loop {
            let (fin, opcode, payload) = self.read_frame().await?;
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
