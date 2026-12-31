// Shared test helpers are not themselves annotated with #[test].
#![allow(clippy::unwrap_used, clippy::expect_used)]

#[path = "../common/mod.rs"]
mod common;

use std::net::SocketAddr;
use std::os::unix::fs::PermissionsExt;

use a2amx::daemon::{Daemon, DaemonConfig};
use std::time::Duration;

use a2amx::client::{AttachMode, AttachOptions, Attachment, Client};
use a2amx::emulator::{Emulator, Scroll, Size};
use a2amx::messaging::TeamScope;
use a2amx::wire::{
    AgentSummary, ClientFrame, NewSession, Request, Response, ServerFrame, SessionSummary,
    encode_frame,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

/// A generic 40x5 session request with no name, cwd, env, reset, watch or team; callers override
/// fields with struct update (`NewSession { cols: 0, ..generic_session(&["cat"]) }`).
fn generic_session(argv: &[&str]) -> NewSession {
    NewSession {
        argv: argv.iter().map(|s| (*s).to_owned()).collect(),
        cols: 40,
        rows: 5,
        cwd: None,
        env: vec![],
        reset: vec![],
        control_from: vec![],
        watch: vec![],
        name: None,
        harness: a2amx::harness::Harness::Generic,
        deliver: None,
        heartbeat: None,
        activity: None,
        team: None,
        role: None,
        remote: None,
    }
}

/// Creates `session` and returns its id; any other response fails the test with it.
async fn create_session(client: &mut Client, session: NewSession) -> String {
    match client.request(Request::NewSession(session)).await.unwrap() {
        Response::Created { session } => session,
        response => panic!("unexpected creation response: {response:?}"),
    }
}

async fn create(client: &mut Client, argv: &[&str], env: Vec<(String, String)>) -> String {
    create_session(
        client,
        NewSession {
            env,
            ..generic_session(argv)
        },
    )
    .await
}

async fn list(client: &mut Client) -> Vec<SessionSummary> {
    match client.request(Request::List).await.unwrap() {
        Response::Sessions { sessions } => sessions,
        response => panic!("unexpected list response: {response:?}"),
    }
}

async fn eventually_sessions(
    client: &mut Client,
    predicate: impl Fn(&[SessionSummary]) -> bool,
) -> Vec<SessionSummary> {
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let sessions = list(client).await;
            if predicate(&sessions) {
                return sessions;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("session condition within deadline")
}
fn text(emulator: &Emulator) -> String {
    emulator.screen().cells.iter().map(|cell| cell.ch).collect()
}

async fn next(attachment: &mut Attachment) -> ServerFrame {
    tokio::time::timeout(Duration::from_secs(10), attachment.recv())
        .await
        .expect("stream deadline")
        .unwrap()
        .expect("stream frame")
}

async fn wait_text(attachment: &mut Attachment, emulator: &mut Emulator, expected: &str) {
    tokio::time::timeout(Duration::from_secs(10), async {
        while !text(emulator).contains(expected) {
            match attachment.recv().await.unwrap().expect("data before close") {
                ServerFrame::Data(bytes) => {
                    emulator.feed(&bytes);
                }
                frame => panic!("expected text before {frame:?}"),
            }
        }
    })
    .await
    .expect("screen text within deadline");
}

async fn raw_response(stream: &mut TcpStream) -> Response {
    let size = stream.read_u32().await.unwrap() as usize;
    let mut bytes = vec![0; size];
    stream.read_exact(&mut bytes).await.unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

/// Sends a JSON-encoded control request frame on a raw daemon socket.
async fn raw_send(stream: &mut TcpStream, request: &Request) {
    stream
        .write_all(&encode_frame(&serde_json::to_vec(request).unwrap()).unwrap())
        .await
        .unwrap();
}

/// Connects to `addr`, authenticates with `token` via `Hello`, and returns the socket.
async fn raw_connect(addr: SocketAddr, token: String) -> TcpStream {
    let mut stream = TcpStream::connect(addr).await.unwrap();
    raw_send(&mut stream, &Request::Hello { token }).await;
    assert_eq!(raw_response(&mut stream).await, Response::Ok);
    stream
}

/// Lists agents registered with the daemon; any other response fails the test with it.
async fn agents(client: &mut Client) -> Vec<AgentSummary> {
    match client.request(Request::ListAgents).await.unwrap() {
        Response::Agents { agents, .. } => agents,
        response => panic!("unexpected response: {response:?}"),
    }
}

mod attach_streams;
mod confine;
mod daemon_lifecycle;
mod own_name_precedence;
mod serve_dispatch_pins;
mod serve_protocol;
mod session_creation;
mod status_reporting;
