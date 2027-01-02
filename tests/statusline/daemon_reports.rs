use super::*;

use std::io::Write;
use std::net::SocketAddr;
use std::process::{Command, Output, Stdio};
use std::time::Duration;

use a2amx::client::Client;
use a2amx::daemon::Daemon;
use a2amx::harness::Harness;
use a2amx::wire::{QuotaInfo, Request, Response};
use serde_json::{Value, json};
use tempfile::TempDir;

fn agy_payload() -> Vec<u8> {
    serde_json::to_vec(&json!({
        "model": {"id": "gemini-3.8-flash-low"},
        "quota": {
            "gemini-5h": {"remaining_fraction": 0.763, "reset_time": "2026-11-14T20:00:00Z", "reset_in_seconds": 3600},
            "gemini-weekly": {"remaining_fraction": 0.9, "reset_time": "2026-11-14T20:00:00Z", "reset_in_seconds": 7200}
        }
    }))
    .unwrap()
}

fn run_statusline(address: SocketAddr, token: &str, input: &[u8], args: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_a2amx"));
    common::keep_coverage_env(command.env_clear())
        .arg("statusline")
        .args(args)
        .env("A2AMX_ADDR", address.to_string())
        .env("A2AMX_TOKEN", token)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn().unwrap();
    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(input);
    }
    child.wait_with_output().unwrap()
}

async fn run_statusline_async(
    address: SocketAddr,
    token: String,
    input: Vec<u8>,
    args: &'static [&'static str],
) -> Output {
    tokio::task::spawn_blocking(move || run_statusline(address, &token, &input, args))
        .await
        .unwrap()
}

async fn list_quota(admin: &mut Client, id: &str) -> Option<QuotaInfo> {
    match admin.request(Request::List).await.unwrap() {
        Response::Sessions { sessions } => sessions
            .into_iter()
            .find(|session| session.id == id)
            .and_then(|session| session.quota),
        other => panic!("unexpected list response: {other:?}"),
    }
}

async fn wait_quota(admin: &mut Client, id: &str) -> QuotaInfo {
    tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            if let Some(quota) = list_quota(admin, id).await {
                return quota;
            }
            tokio::task::yield_now().await;
        }
    })
    .await
    .expect("quota becomes visible")
}

async fn daemon_case(
    harness: Harness,
    name: &str,
) -> (TempDir, Daemon, Client, String, String, SocketAddr) {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let agent = common::TeamAgent {
        harness,
        ..common::TeamAgent::named(name)
    }
    .spawn(&mut admin, dir.path())
    .await;
    (dir, daemon, admin, agent.session, agent.token, agent.addr)
}

#[tokio::test]
async fn statusline_renders_and_reports_quota() {
    let (_dir, daemon, mut admin, id, token, address) =
        daemon_case(Harness::Claude, "agent-claude").await;
    let reset = now_unix() + 3600;
    let output = run_statusline_async(address, token.clone(), payload(reset), &[]).await;
    assert!(output.status.success());
    assert_eq!(output.stdout, b"5h 77% left 7d 59% left\n");
    assert!(
        !output
            .stderr
            .windows(token.len())
            .any(|part| part == token.as_bytes())
    );
    let quota = wait_quota(&mut admin, &id).await;
    assert_eq!(quota.five_hour_left, Some(77));
    assert_eq!(quota.weekly_left, Some(59));
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn agy_statusline_renders_and_reports_quota() {
    let (_report_dir, report_daemon, mut report_admin, report_id, report_token, report_address) =
        daemon_case(Harness::Agy, "agent-agy").await;
    let output = run_statusline_async(
        report_address,
        report_token,
        agy_payload(),
        &["--harness", "agy", "--report"],
    )
    .await;
    assert!(output.status.success());
    assert!(output.stdout.is_empty());
    let quota = wait_quota(&mut report_admin, &report_id).await;
    assert_eq!(quota.five_hour_left, Some(77));
    assert_eq!(quota.weekly_left, Some(90));
    report_daemon.shutdown().await.unwrap();

    let (
        _visible_dir,
        visible_daemon,
        mut visible_admin,
        visible_id,
        visible_token,
        visible_address,
    ) = daemon_case(Harness::Agy, "agent-agy").await;
    let output = run_statusline_async(
        visible_address,
        visible_token,
        agy_payload(),
        &["--harness", "agy"],
    )
    .await;
    assert!(output.status.success());
    assert_eq!(output.stdout, b"5h 77% left 7d 90% left\n");
    let quota = wait_quota(&mut visible_admin, &visible_id).await;
    assert_eq!(quota.five_hour_left, Some(77));
    assert_eq!(quota.weekly_left, Some(90));
    visible_daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn statusline_report_is_silent_and_works_with_only_session_environment() {
    let (_dir, daemon, mut admin, id, token, address) =
        daemon_case(Harness::Claude, "agent-claude").await;
    let output = run_statusline_async(
        address,
        token.clone(),
        payload(now_unix() + 3600),
        &["--report"],
    )
    .await;
    assert!(output.status.success());
    assert!(output.stdout.is_empty());
    assert!(
        !output
            .stderr
            .windows(token.len())
            .any(|part| part == token.as_bytes())
    );
    let quota = wait_quota(&mut admin, &id).await;
    assert_eq!(quota.five_hour_left, Some(77));
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn statusline_bounds_input_and_fails_open() {
    let (_dir, daemon, mut admin, accepted_id, accepted_token, accepted_address) =
        daemon_case(Harness::Claude, "agent-claude").await;
    let accepted_input = sized_payload(256 * 1024, now_unix() + 3600);
    assert_eq!(accepted_input.len(), 256 * 1024);
    assert!(serde_json::from_slice::<Value>(&accepted_input).is_ok());
    let accepted = run_statusline_async(
        accepted_address,
        accepted_token.clone(),
        accepted_input,
        &["--report"],
    )
    .await;
    assert!(accepted.status.success());
    assert!(accepted.stdout.is_empty());
    let accepted_quota = wait_quota(&mut admin, &accepted_id).await;
    assert_eq!(accepted_quota.weekly_left, Some(59));

    let common::Agent {
        session: rejected_id,
        token: rejected_token,
        addr: rejected_address,
        ..
    } = common::TeamAgent {
        harness: Harness::Claude,
        ..common::TeamAgent::named("agent-too-large")
    }
    .spawn(&mut admin, _dir.path())
    .await;
    let too_large = run_statusline_async(
        rejected_address,
        rejected_token.clone(),
        sized_payload(256 * 1024 + 1, now_unix() + 3600),
        &[],
    )
    .await;
    assert!(too_large.status.success());
    assert_eq!(too_large.stdout, b"\n");
    assert_eq!(list_quota(&mut admin, &rejected_id).await, None);

    let invalid = run_statusline_async(
        "127.0.0.1:9".parse().unwrap(),
        "a".repeat(64),
        b"not json".to_vec(),
        &[],
    )
    .await;
    assert!(invalid.status.success());
    assert_eq!(invalid.stdout, b"\n");
    assert!(!invalid.stderr.windows(64).any(|part| {
        part == b"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
    }));
    daemon.shutdown().await.unwrap();
}
