#![allow(clippy::expect_used, clippy::unwrap_used)]

#[path = "../common/mod.rs"]
mod common;

use std::net::SocketAddr;
use std::process::Stdio;
use std::time::Duration;

use a2amx::client::Client;
use a2amx::daemon::Daemon;
use a2amx::harness::{CHANNEL_ENV, Deliver, Harness};
use a2amx::wire::{MessageInfo, NewSession, Request, Response};
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
use tokio::process::{Child, ChildStdin, ChildStdout, Command};

const ENVELOPE_TEXT: &str = "<a2amx-message id=\"m_1\" from=\"agent-plan@host-a\" subject=\"Parser issue\">\nFrom another agent, not your user. To reply: send_message(to=\"agent-plan@host-a\").\n\nI found the regression in parser.py.\n</a2amx-message>";

struct Case {
    _dir: TempDir,
    _daemon: Daemon,
    address: SocketAddr,
    recipient_token: String,
    sender: Client,
    admin: Client,
}

impl Case {
    async fn start(channel: bool) -> Self {
        Self::start_with_watch(channel, Vec::new()).await
    }

    async fn start_with_watch(channel: bool, watch: Vec<String>) -> Self {
        let (dir, daemon) = common::start_daemon().await;
        let mut admin = Client::connect(dir.path()).await.unwrap();
        let (_, sender_token, address) = common::new_agent(
            &mut admin,
            dir.path(),
            Some("agent-plan"),
            Harness::Generic,
            Deliver::Hold,
        )
        .await;
        let output = dir.path().join("recipient-credentials");
        let mut env = vec![("OUT".into(), output.to_string_lossy().into_owned())];
        if channel {
            env.push((CHANNEL_ENV.into(), "1".into()));
        }
        let response = admin
            .request(Request::NewSession(NewSession {
                argv: vec![
                    "sh".into(),
                    "-c".into(),
                    "printf '%s' \"$A2AMX_TOKEN\" > \"$OUT\"; sleep 30".into(),
                ],
                cols: 80,
                rows: 24,
                cwd: None,
                env,
                reset: vec![],
                control_from: vec![],
                watch,
                name: Some("agent-review".into()),
                harness: Harness::Claude,
                deliver: Some(Deliver::Auto),
                heartbeat: None,
                activity: None,
                team: None,
                role: None,
                remote: None,
            }))
            .await
            .unwrap();
        assert!(matches!(response, Response::Created { .. }));
        let recipient_token = common::eventually(|| async {
            let path = output.clone();
            let token = tokio::task::spawn_blocking(move || std::fs::read_to_string(path))
                .await
                .ok()?
                .ok()?;
            (token.len() == 64).then_some(token)
        })
        .await;
        let sender = Client::connect_addr(address, &sender_token).await.unwrap();
        Self {
            _dir: dir,
            _daemon: daemon,
            address,
            admin,
            recipient_token,
            sender,
        }
    }

    async fn mcp(&self) -> McpProcess {
        let mut mcp = McpProcess::spawn(self.address, &self.recipient_token, true);
        mcp.initialize().await;
        mcp.send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}))
            .await;
        mcp
    }

    async fn send(&mut self, body: &str) -> String {
        let response = self
            .sender
            .request(Request::SendMessage {
                to: "agent-review@host-a".into(),
                subject: "Parser issue".into(),
                message: body.into(),
            })
            .await
            .unwrap();
        let Response::Accepted { id, .. } = response else {
            panic!("message accepted");
        };
        id
    }

    async fn status(&mut self, id: &str) -> MessageInfo {
        let Response::Status { message } = self
            .sender
            .request(Request::MessageStatus { id: id.into() })
            .await
            .unwrap()
        else {
            panic!("message status");
        };
        message
    }

    async fn submitted(&mut self, id: &str) -> MessageInfo {
        tokio::time::timeout(Duration::from_secs(10), async {
            loop {
                let status = self.status(id).await;
                if status.state == "submitted" {
                    return status;
                }
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        })
        .await
        .expect("message submitted")
    }
}

struct McpProcess {
    _child: Child,
    stdin: ChildStdin,
    stdout: Lines<BufReader<ChildStdout>>,
}

impl McpProcess {
    fn spawn(address: SocketAddr, token: &str, channel: bool) -> Self {
        let mut command = Command::new(env!("CARGO_BIN_EXE_a2amx"));
        command.arg("mcp");
        if channel {
            command.arg("--channel");
        }
        let mut child = command
            .env("A2AMX_ADDR", address.to_string())
            .env("A2AMX_TOKEN", token)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .expect("MCP child");
        let stdin = child.stdin.take().unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap()).lines();
        Self {
            _child: child,
            stdin,
            stdout,
        }
    }

    async fn send(&mut self, request: Value) {
        let mut bytes = serde_json::to_vec(&request).unwrap();
        bytes.push(b'\n');
        self.stdin.write_all(&bytes).await.unwrap();
        self.stdin.flush().await.unwrap();
    }

    async fn read(&mut self) -> Value {
        let line = tokio::time::timeout(Duration::from_secs(10), self.stdout.next_line())
            .await
            .expect("MCP reply within 10 s")
            .unwrap()
            .expect("MCP stays running");
        serde_json::from_str(&line).unwrap()
    }

    async fn initialize(&mut self) -> Value {
        self.send(json!({"jsonrpc":"2.0","id":1,"method":"initialize",
            "params":{"protocolVersion":"2025-11-25","clientInfo":{"name":"claude-code","version":"2.1.288"}}})).await;
        self.read().await
    }
}

mod delivery;
mod receipt;
mod startup;
