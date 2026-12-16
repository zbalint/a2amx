use super::*;

use std::fs::File;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::Duration;

use tempfile::TempDir;

fn run_statusline_file(args: &[&str], env: &[(&str, &str)], path: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_a2amx"))
        .arg("statusline")
        .args(args)
        .env_clear()
        .envs(env.iter().copied())
        .stdin(File::open(path).unwrap())
        .output()
        .unwrap()
}

fn assert_statusline_modes(
    env: &[(&str, &str)],
    input: Option<&[u8]>,
    expected_stdout: &[u8],
    expected_stderr: &[u8],
) {
    let dir = TempDir::new().unwrap();
    let file_path = dir.path().join("input.json");
    let path = match input {
        Some(bytes) => {
            std::fs::write(&file_path, bytes).unwrap();
            file_path.as_path()
        }
        None => dir.path(),
    };

    let visible = run_statusline_file(&[], env, path);
    assert!(visible.status.success());
    assert_eq!(visible.stdout, expected_stdout);
    assert_eq!(visible.stderr, expected_stderr);

    let report = run_statusline_file(&["--report"], env, path);
    assert!(report.status.success());
    assert!(report.stdout.is_empty());
    assert_eq!(report.stderr, expected_stderr);
}

#[test]
fn statusline_too_large_input_notes_and_prints_an_empty_line() {
    let input = sized_payload(256 * 1024 + 1, now_unix() + 3600);
    assert_statusline_modes(
        &[],
        Some(&input),
        b"\n",
        b"a2amx statusline: status-line input is too large\n",
    );
}

#[test]
fn statusline_invalid_payload_notes_and_prints_an_empty_line() {
    assert_statusline_modes(
        &[],
        Some(b"not json"),
        b"\n",
        b"a2amx statusline: invalid status-line payload\n",
    );
}

#[test]
fn statusline_unreadable_input_notes_and_prints_an_empty_line() {
    assert_statusline_modes(
        &[],
        None,
        b"\n",
        b"a2amx statusline: cannot read status-line input\n",
    );
}

#[test]
fn statusline_without_limits_is_silent() {
    assert_statusline_modes(&[], Some(b"{}"), b"\n", b"");
}

#[test]
fn statusline_without_credentials_still_prints_the_line() {
    let input = payload(now_unix() + 3600);
    assert_statusline_modes(
        &[],
        Some(&input),
        b"5h 77% left 7d 59% left\n",
        b"a2amx statusline: daemon credentials are unavailable\n",
    );
}

#[test]
fn statusline_unreachable_daemon_still_prints_the_line() {
    let input = payload(now_unix() + 3600);
    let token = "a".repeat(64);
    let env = [
        ("A2AMX_ADDR", "127.0.0.1:9"),
        ("A2AMX_TOKEN", token.as_str()),
    ];
    assert_statusline_modes(
        &env,
        Some(&input),
        b"5h 77% left 7d 59% left\n",
        b"a2amx statusline: daemon quota report failed\n",
    );
}

#[test]
fn statusline_reports_quota_before_writing_the_line() {
    let (address, report_rx, server) = spawn_quota_report_server();
    let child = Command::new(env!("CARGO_BIN_EXE_a2amx"))
        .arg("statusline")
        .env_clear()
        .env("A2AMX_ADDR", address.to_string())
        .env("A2AMX_TOKEN", "a".repeat(64))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let (status, first_output, output) = read_first_stdout_byte(child, &payload(now_unix() + 3600));
    let report_arrival = report_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    server.join().unwrap();
    assert!(status.success());
    assert_eq!(output, b"5h 77% left 7d 59% left\n");
    assert!(report_arrival < first_output);
}
