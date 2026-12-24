#![allow(clippy::expect_used, clippy::unwrap_used)]

#[path = "../common/mod.rs"]
mod common;

use a2amx::discord::Discord;
use a2amx::messaging::RemoteMode;
use a2amx::relay::{Io, pair_only, run};
use a2amx::relay_files::{self, Loaded};
use a2amx::wire::{NewSession, Request, Response};
use common::eventually;
use common::fake_discord::FakeDiscord;
use common::start_daemon;
use std::fs;
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::process::{Command as ProcessCommand, Stdio};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use tempfile::tempdir;

fn capture_stderr(stderr: std::process::ChildStderr) -> Arc<std::sync::Mutex<String>> {
    let stderr_text = Arc::new(std::sync::Mutex::new(String::new()));
    let copy = Arc::clone(&stderr_text);
    std::thread::spawn(move || {
        let mut reader = std::io::BufReader::new(stderr);
        let mut buffer = [0_u8; 1024];
        while let Ok(count) = reader.read(&mut buffer) {
            if count == 0 {
                break;
            }
            copy.lock()
                .unwrap()
                .push_str(&String::from_utf8_lossy(&buffer[..count]));
        }
    });
    stderr_text
}

// A relay mutation can leave the run task in a state where it never settles; awaiting
// it directly would hang instead of failing. Every direct await of the relay task is
// wrapped in this helper so the suite reports a failure in bounded time.
async fn settled(task: tokio::task::JoinHandle<anyhow::Result<()>>) -> anyhow::Result<()> {
    let result = tokio::time::timeout(std::time::Duration::from_secs(15), task)
        .await
        .expect("relay task must settle");
    result.expect("relay task finished without panic")
}
async fn kill_and_wait(child: std::process::Child) -> std::process::Output {
    tokio::task::spawn_blocking(move || {
        let mut child = child;
        child.kill().unwrap();
        child.wait_with_output().unwrap()
    })
    .await
    .unwrap()
}

fn write_file(path: &std::path::Path, text: &str, mode: u32) {
    fs::write(path, text).unwrap();
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

fn valid_gateway(home: &std::path::Path) {
    let layout = a2amx::layout::Layout::new(home.to_owned());
    layout.ensure().unwrap();
    write_file(&layout.discord_token(), "bot-token\n", 0o600);
    write_file(&layout.gateway_config(), "guild_id = \"123\"\n", 0o600);
}

fn write_paired_gateway(home: &std::path::Path, config_toml: &str) {
    valid_gateway(home);
    write_file(&home.join("config/gateway.toml"), config_toml, 0o600);
    write_file(
        &home.join("state/gateway/pairing.json"),
        r#"{"guild_id":"123","user_id":"456"}"#,
        0o600,
    );
}

async fn channel_named(discord: &FakeDiscord, name: &str) -> String {
    eventually(|| async {
        discord
            .channels()
            .into_iter()
            .find(|(_, kind, channel_name, _)| *kind == 0 && channel_name == name)
            .map(|(id, _, _, _)| id)
    })
    .await
}

async fn wait_for_member_checks(discord: &FakeDiscord, baseline: u64) {
    eventually(|| async { (discord.member_count_requests() >= baseline + 2).then_some(()) }).await;
}

async fn fatal_close_ws() -> common::fake_discord::WsFake {
    use common::fake_discord::{hello, next_json, send_json, ws_fake};
    use futures_util::SinkExt;
    use serde_json::json;
    use tokio_tungstenite::tungstenite::{
        Message,
        protocol::{CloseFrame, frame::coding::CloseCode},
    };

    ws_fake(1, |_index, mut socket| async move {
        hello(&mut socket, 100).await;
        let identify = next_json(&mut socket).await.unwrap();
        assert_eq!(identify["op"], 2);
        send_json(
            &mut socket,
            json!({"op":0,"s":1,"t":"READY","d":{"session_id":"session"}}),
        )
        .await;
        let _ = socket
            .send(Message::Close(Some(CloseFrame {
                code: CloseCode::from(4004_u16),
                reason: "auth".into(),
            })))
            .await;
    })
    .await
}

fn spawn_relay_with<P: a2amx::chat::ChatProvider>(
    home: &std::path::Path,
    chat: P,
) -> (
    tokio::sync::oneshot::Sender<()>,
    tokio::task::JoinHandle<anyhow::Result<()>>,
) {
    let (stop_tx, stop_rx) = tokio::sync::oneshot::channel();
    let loaded = relay_files::load(home).unwrap();
    let task = tokio::spawn(run(
        loaded,
        chat,
        Io {
            stop: Box::pin(async move {
                let _ = stop_rx.await;
            }),
            pair: None,
        },
    ));
    (stop_tx, task)
}

fn spawn_relay(
    home: &std::path::Path,
    discord: &FakeDiscord,
) -> (
    tokio::sync::oneshot::Sender<()>,
    tokio::task::JoinHandle<anyhow::Result<()>>,
) {
    spawn_relay_with(home, Discord::new(discord.discord_config()))
}

// A relay that spins (a mutant that drops the watch-error bail busy-loops on the sticky
// fatal close) would starve a timeout on the test's own runtime; its own thread and runtime
// keep the bound in `settled_rx` firing so the test fails in seconds instead of hanging.
fn spawn_relay_on_thread(
    loaded: Loaded,
    discord_config: a2amx::discord::DiscordConfig,
    stop: std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send>>,
) -> tokio::sync::oneshot::Receiver<anyhow::Result<()>> {
    let (done_tx, done_rx) = tokio::sync::oneshot::channel();
    std::thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("relay test runtime");
        let result = runtime.block_on(run(
            loaded,
            Discord::new(discord_config),
            Io { stop, pair: None },
        ));
        let _ = done_tx.send(result);
    });
    done_rx
}

async fn settled_rx(rx: tokio::sync::oneshot::Receiver<anyhow::Result<()>>) -> anyhow::Result<()> {
    tokio::time::timeout(std::time::Duration::from_secs(15), rx)
        .await
        .expect("relay task must settle")
        .expect("relay thread finished without panic")
}

struct LeasedAgent {
    home: tempfile::TempDir,
    fixture: tempfile::TempDir,
    daemon: a2amx::daemon::Daemon,
    admin: a2amx::client::Client,
    gateway: a2amx::client::Client,
    token: String,
}

async fn start_leased_agent(
    team: &str,
    agent_name: &str,
    limits: a2amx::messaging::Limits,
) -> Option<LeasedAgent> {
    let (home, daemon) = common::start_confined_daemon_with_limits(limits).await?;
    let mut admin = a2amx::client::Client::connect(home.path()).await.unwrap();
    let fixture = tempdir().unwrap();
    let (_session, token) = common::create_confined_with_token(
        &mut admin,
        fixture.path(),
        common::ConfinedAgent {
            remote: Some(RemoteMode::Both),
            team: Some(common::team_scope(team)),
            ..common::ConfinedAgent::named(agent_name)
        },
    )
    .await;
    let mut gateway = common::gateway(home.path(), daemon.addrs()[0]).await;
    common::issue_and_redeem(&mut admin, &mut gateway, team).await;
    Some(LeasedAgent {
        home,
        fixture,
        daemon,
        admin,
        gateway,
        token,
    })
}

async fn send_accepted(
    client: &mut a2amx::client::Client,
    to: &str,
    subject: &str,
    message: &str,
) -> String {
    match client
        .request(Request::SendMessage {
            to: to.into(),
            subject: subject.into(),
            message: message.into(),
        })
        .await
        .unwrap()
    {
        Response::Accepted { id, .. } => id,
        other => panic!("unexpected send response: {other:?}"),
    }
}

async fn wait_for_message_state(
    client: &mut a2amx::client::Client,
    id: &str,
    state: &str,
    detail: Option<&str>,
) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(10);
    loop {
        if let Response::Status { message } = client
            .request(Request::MessageStatus { id: id.to_owned() })
            .await
            .unwrap()
            && message.state == state
            && detail.is_none_or(|text| message.detail.as_deref() == Some(text))
        {
            return;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "timed out waiting for message {id} to reach state {state}"
        );
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
}

mod bot_reply;
mod config_loading;
mod file_writes;
mod gateway_token_and_client;
mod inbound_failures;
mod outbound_and_reconnect;
mod pairing;
mod pairing_guards;
mod provider_seam;
mod startup_failures;
mod sync_and_members;
