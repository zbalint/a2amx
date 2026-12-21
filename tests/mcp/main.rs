#![allow(clippy::expect_used, clippy::unwrap_used)]

#[path = "../common/mod.rs"]
mod common;

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::mpsc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use a2amx::client::Client;
use a2amx::harness::{Deliver, Harness};
use a2amx::wire::{BridgeUp, MAX_FRAME_LEN, MessageInfo, Request, Response, encode_frame};
use serde_json::{Value, json};

struct McpProcess {
    child: Child,
    stdin: Option<ChildStdin>,
    stdout: Option<BufReader<ChildStdout>>,
}

fn spawn_scripted_server<F>(script: F) -> (SocketAddr, JoinHandle<()>)
where
    F: FnOnce(TcpListener) + Send + 'static,
{
    let listener = TcpListener::bind("127.0.0.1:0").expect("scripted daemon listener");
    let address = listener.local_addr().expect("scripted daemon address");
    let thread = thread::spawn(move || script(listener));
    (address, thread)
}

fn read_frame(stream: &mut TcpStream) -> Vec<u8> {
    let mut header = [0; 4];
    stream
        .read_exact(&mut header)
        .expect("read daemon frame header");
    let length = u32::from_be_bytes(header) as usize;
    let mut payload = vec![0; length];
    stream
        .read_exact(&mut payload)
        .expect("read daemon frame body");
    payload
}

fn read_request(stream: &mut TcpStream) -> Request {
    serde_json::from_slice(&read_frame(stream)).expect("decode daemon request")
}

fn write_raw_frame(stream: &mut TcpStream, payload: &[u8]) {
    let frame = encode_frame(payload).expect("frame daemon response");
    stream.write_all(&frame).expect("write daemon response");
    stream.flush().expect("flush daemon response");
}

fn write_response(stream: &mut TcpStream, response: &Response) {
    let payload = serde_json::to_vec(response).expect("encode daemon response");
    write_raw_frame(stream, &payload);
}

fn expect_hello(stream: &mut TcpStream) {
    let request = read_request(stream);
    assert!(matches!(request, Request::Hello { .. }));
    write_response(stream, &Response::Ok);
}

fn expect_bridge_hello(stream: &mut TcpStream) -> BridgeUp {
    expect_hello(stream);
    let attach = read_request(stream);
    assert!(matches!(attach, Request::BridgeAttach));
    write_response(stream, &Response::Attached);
    serde_json::from_slice(&read_frame(stream)).expect("decode bridge hello")
}

fn accept_within(listener: &TcpListener, timeout: Duration) -> Option<TcpStream> {
    listener
        .set_nonblocking(true)
        .expect("set listener nonblocking");
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        match listener.accept() {
            Ok((stream, _)) => {
                stream
                    .set_nonblocking(false)
                    .expect("restore blocking stream");
                return Some(stream);
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(5));
            }
            Err(error) => panic!("accept connection: {error}"),
        }
    }
    None
}

impl McpProcess {
    fn spawn_with(extra_args: &[&str], env: Option<(SocketAddr, &str)>) -> Self {
        let mut command = Command::new(env!("CARGO_BIN_EXE_a2amx"));
        command.arg("mcp").args(extra_args);
        match env {
            Some((addr, token)) => {
                command
                    .env("A2AMX_ADDR", addr.to_string())
                    .env("A2AMX_TOKEN", token);
            }
            None => {
                command.env_remove("A2AMX_ADDR").env_remove("A2AMX_TOKEN");
            }
        }
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("spawn mcp");
        let stdin = child.stdin.take().expect("mcp stdin");
        let stdout = BufReader::new(child.stdout.take().expect("mcp stdout"));
        Self {
            child,
            stdin: Some(stdin),
            stdout: Some(stdout),
        }
    }

    fn spawn(addr: SocketAddr, token: &str) -> Self {
        Self::spawn_with(&[], Some((addr, token)))
    }

    fn send(&mut self, request: Value) -> Value {
        self.send_raw(&serde_json::to_string(&request).expect("json request"));
        self.read()
    }

    fn send_raw(&mut self, line: &str) {
        let stdin = self.stdin.as_mut().expect("mcp stdin open");
        writeln!(stdin, "{line}").expect("write mcp request");
        stdin.flush().expect("flush mcp request");
    }

    fn send_bytes(&mut self, bytes: &[u8]) {
        let stdin = self.stdin.as_mut().expect("mcp stdin open");
        stdin.write_all(bytes).expect("write mcp bytes");
        stdin.flush().expect("flush mcp bytes");
    }

    fn close_stdin(&mut self) {
        self.stdin.take();
    }

    fn read(&mut self) -> Value {
        let mut stdout = self.stdout.take().expect("mcp stdout open");
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            let mut line = String::new();
            let result = stdout.read_line(&mut line);
            let _ = tx.send((result, line, stdout));
        });
        let (result, line, stdout) = rx
            .recv_timeout(Duration::from_secs(15))
            .expect("timed out waiting for mcp response");
        self.stdout = Some(stdout);
        result.expect("read mcp response");
        assert!(!line.is_empty(), "mcp exited before replying");
        serde_json::from_str(line.trim_end()).expect("mcp response is json")
    }

    fn read_to_eof(&mut self) -> String {
        let mut stdout = self.stdout.take().expect("mcp stdout open");
        let mut out = String::new();
        stdout
            .read_to_string(&mut out)
            .expect("read MCP stdout to EOF");
        self.stdout = Some(stdout);
        out
    }
}

impl Drop for McpProcess {
    fn drop(&mut self) {
        // End of input lets `a2amx mcp` exit through main, so an instrumented build writes its
        // coverage profile; a killed child writes none and its code would count as uncovered.
        drop(self.stdin.take());
        let deadline = Instant::now() + Duration::from_secs(2);
        while matches!(self.child.try_wait(), Ok(None)) {
            if Instant::now() >= deadline {
                let _ = self.child.kill();
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        let _ = self.child.wait();
    }
}

fn rpc(id: impl Into<Value>, method: &str, params: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id.into(), "method": method, "params": params})
}

fn call_tool(id: impl Into<Value>, name: &str, arguments: Value) -> Value {
    rpc(
        id,
        "tools/call",
        json!({"name": name, "arguments": arguments}),
    )
}

fn tool_result(response: &Value) -> Value {
    assert_eq!(response["jsonrpc"], "2.0");
    assert_eq!(response["result"]["isError"], false);
    serde_json::from_str(
        response["result"]["content"][0]["text"]
            .as_str()
            .expect("tool result text"),
    )
    .expect("tool result text is compact json")
}

fn failed_tool_result(response: &Value) -> Value {
    assert_eq!(response["jsonrpc"], "2.0");
    assert_eq!(response["result"]["isError"], true);
    serde_json::from_str(
        response["result"]["content"][0]["text"]
            .as_str()
            .expect("failed tool result text"),
    )
    .expect("failed tool result text is compact json")
}

async fn mcp_scenario(agents: &[&str], scenario: impl FnOnce(McpProcess) + Send + 'static) {
    let (dir, _daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.expect("admin client");
    let mut first = None;
    for name in agents {
        let (_, token, addr) = common::new_agent(
            &mut admin,
            dir.path(),
            Some(name),
            Harness::Generic,
            Deliver::Hold,
        )
        .await;
        if first.is_none() {
            first = Some((addr, token));
        }
    }
    let (addr, token) = first.expect("at least one agent");
    tokio::task::spawn_blocking(move || {
        scenario(McpProcess::spawn(addr, &token));
    })
    .await
    .expect("MCP scenario");
}

mod channel;
mod envelope;
mod line_limits;
mod process_environment;
mod tools_and_messages;
mod transport_retry;
