use super::*;

use std::io::Write;
use std::net::TcpListener;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use a2amx::harness::{ClaudeArgvOptions, wire_claude_argv};
use serde_json::{Value, json};
use tempfile::TempDir;

fn wired_statusline(settings: Value, exe: &Path) -> Value {
    let cwd = TempDir::new().unwrap();
    let config_dir = TempDir::new().unwrap();
    let argv = wire_claude_argv(ClaudeArgvOptions {
        argv: vec!["claude".into(), "--settings".into(), settings.to_string()],
        exe,
        cwd: cwd.path(),
        config_dir: config_dir.path(),
        authorize_peers: false,
        role: None,
        channel: false,
    })
    .unwrap();
    let settings_index = argv.iter().position(|arg| arg == "--settings").unwrap();
    serde_json::from_str(&argv[settings_index + 1]).unwrap()
}

#[test]
fn composed_statusline_preserves_input_and_user_shell_behavior() {
    let exe = Path::new(env!("CARGO_BIN_EXE_a2amx"));
    let settings = wired_statusline(
        json!({"statusLine":{"type":"command","command":"cat","padding":2,"refreshInterval":4}}),
        exe,
    );
    let command = settings["statusLine"]["command"].as_str().unwrap();
    assert_eq!(settings["statusLine"]["padding"], 2);
    assert_eq!(settings["statusLine"]["refreshInterval"], 4);

    let input = b"status payload\n\n";
    let mut child = Command::new("sh")
        .args(["-c", command])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    assert_eq!(output.stdout, input);

    for (user_command, expected_status, expected_stdout) in [
        ("exit 3", 3, Vec::new()),
        ("echo ok # trailing comment", 0, b"ok\n".to_vec()),
        ("printf '%s\\n' 'quoted'", 0, b"quoted\n".to_vec()),
    ] {
        let settings = wired_statusline(
            json!({"statusLine":{"type":"command","command":user_command}}),
            exe,
        );
        let command = settings["statusLine"]["command"].as_str().unwrap();
        let output = Command::new("sh").args(["-c", command]).output().unwrap();
        assert_eq!(output.status.code(), Some(expected_status));
        assert_eq!(output.stdout, expected_stdout);
    }
}

#[test]
fn claude_statusline_chain_contract_is_byte_exact() {
    let settings = wired_statusline(
        json!({"statusLine":{"type":"command","command":"cat"}}),
        Path::new("/x/a2amx"),
    );
    assert_eq!(
        settings["statusLine"]["command"],
        "i=$(cat; echo x); i=${i%x}; printf '%s' \"$i\" | '/x/a2amx' statusline --report; printf '%s' \"$i\" | (cat\n)"
    );
}

#[test]
fn composed_statusline_reports_before_user_output_after_handshake() {
    let (address, report_rx, server) = spawn_quota_report_server();
    let settings = wired_statusline(
        json!({"statusLine":{"type":"command","command":"sleep 1; echo done"}}),
        Path::new(env!("CARGO_BIN_EXE_a2amx")),
    );
    let command = settings["statusLine"]["command"].as_str().unwrap();
    let child = Command::new("sh")
        .args(["-c", command])
        .env("A2AMX_ADDR", address.to_string())
        .env("A2AMX_TOKEN", "c".repeat(64))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let (status, first_output, output) = read_first_stdout_byte(child, &payload(now_unix() + 3600));
    let report_arrival = report_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    server.join().unwrap();
    assert!(status.success());
    assert_eq!(output, b"done\n");
    assert!(report_arrival < first_output);
}

#[test]
fn composed_statusline_reports_before_slow_user_command_even_when_daemon_hangs() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let thread = std::thread::spawn(move || {
        let _ = listener.accept();
        std::thread::sleep(Duration::from_secs(2));
    });
    let settings = wired_statusline(
        json!({"statusLine":{"type":"command","command":"sleep 1; echo done"}}),
        Path::new(env!("CARGO_BIN_EXE_a2amx")),
    );
    let command = settings["statusLine"]["command"].as_str().unwrap();
    let started = Instant::now();
    let mut child = Command::new("sh")
        .args(["-c", command])
        .env("A2AMX_ADDR", address.to_string())
        .env("A2AMX_TOKEN", "b".repeat(64))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(&payload(now_unix() + 3600))
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    assert_eq!(output.stdout, b"done\n");
    assert!(started.elapsed() < Duration::from_secs(2));
    thread.join().unwrap();
}
