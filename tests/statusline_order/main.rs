#![allow(clippy::expect_used, clippy::unwrap_used)]

#[path = "../statusline/support.rs"]
mod support;

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::process::{Command, ExitCode, Stdio};
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

use a2amx::cli::Cli;
use a2amx::wire::{Request, Response};
use clap::Parser;
use serde_json::json;
use support::{now_unix, payload, wired_statusline};

const CHILD_MARKER: &str = "A2AMX_TEST_STATUSLINE_CHILD";
const CHILD_DONE: &str = "statusline_order child: done";
const GUARD_TIMEOUT: Duration = Duration::from_secs(60);

const TESTS: &[(&str, fn())] = &[
    (
        "statusline_reports_quota_before_writing_the_line",
        statusline_reports_quota_before_writing_the_line,
    ),
    (
        "composed_statusline_reports_before_user_output_after_handshake",
        composed_statusline_reports_before_user_output_after_handshake,
    ),
];

fn main() -> ExitCode {
    if std::env::var_os(CHILD_MARKER).is_some_and(|value| value == "1") {
        return run_child();
    }
    run_tests()
}

fn run_child() -> ExitCode {
    match run_command_on_paused_clock() {
        Ok(()) => {
            eprintln!("{CHILD_DONE}");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("statusline_order child: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run_command_on_paused_clock() -> Result<(), String> {
    let cli = child_cli()?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| format!("failed to build runtime: {error}"))?;
    runtime.block_on(run_on_frozen_clock(cli))
}

fn child_cli() -> Result<Cli, String> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let valid_args = args.as_slice() == ["statusline"]
        || (args.len() == 2 && args[0] == "statusline" && args[1] == "--report");
    if !valid_args {
        return Err(format!("unexpected arguments: {args:?}"));
    }
    Cli::try_parse().map_err(|error| format!("invalid arguments: {error}"))
}

async fn run_on_frozen_clock(cli: Cli) -> Result<(), String> {
    tokio::time::pause();
    let (tx, rx) = std::sync::mpsc::channel::<()>();
    let mut guard = tokio::task::spawn_blocking(move || rx.recv_timeout(GUARD_TIMEOUT));
    let run_result = tokio::select! {
        guard_result = &mut guard => {
            return Err(format!("guard ended before command: {guard_result:?}"));
        }
        run_result = a2amx::commands::run(cli) => run_result,
    };
    drop(tx);
    let guard_result = guard.await;
    if !matches!(guard_result, Ok(Err(RecvTimeoutError::Disconnected))) {
        return Err(format!("unexpected guard result: {guard_result:?}"));
    }
    match run_result {
        Ok(code) if code == ExitCode::SUCCESS => Ok(()),
        Ok(code) => Err(format!("command exited with {code:?}")),
        Err(error) => Err(format!("command failed: {error:#}")),
    }
}

fn run_tests() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let exact = args.iter().any(|arg| arg == "--exact");
    let list = args.iter().any(|arg| arg == "--list");
    let filters: Vec<&str> = args
        .iter()
        .filter(|arg| !arg.starts_with('-'))
        .map(String::as_str)
        .collect();

    let selected: Vec<_> = TESTS
        .iter()
        .filter(|(name, _)| {
            filters.is_empty()
                || filters.iter().any(|filter| {
                    if exact {
                        *name == *filter
                    } else {
                        name.contains(filter)
                    }
                })
        })
        .copied()
        .collect();

    if list {
        for (name, _) in selected {
            println!("{name}: test");
        }
        return ExitCode::SUCCESS;
    }

    let mut passed = 0usize;
    for (name, test_fn) in selected {
        test_fn();
        println!("test {name} ... ok");
        passed += 1;
    }
    println!("test result: ok. {passed} passed; 0 failed; 0 ignored");
    ExitCode::SUCCESS
}

fn recv_frame(stream: &mut TcpStream) -> Vec<u8> {
    let mut header = [0; 4];
    stream.read_exact(&mut header).unwrap();
    let length = u32::from_be_bytes(header) as usize;
    let mut payload = vec![0; length];
    stream.read_exact(&mut payload).unwrap();
    payload
}

fn send_frame(stream: &mut TcpStream, payload: &[u8]) {
    let frame = a2amx::wire::encode_frame(payload).unwrap();
    stream.write_all(&frame).unwrap();
}

fn spawn_quota_report_server() -> (
    SocketAddr,
    std::sync::mpsc::Receiver<Instant>,
    std::thread::JoinHandle<()>,
) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let (report_tx, report_rx) = std::sync::mpsc::channel();
    let server = std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let hello: Request = serde_json::from_slice(&recv_frame(&mut stream)).unwrap();
        assert!(matches!(hello, Request::Hello { .. }));
        send_frame(&mut stream, &serde_json::to_vec(&Response::Ok).unwrap());
        let report: Request = serde_json::from_slice(&recv_frame(&mut stream)).unwrap();
        assert!(matches!(report, Request::ReportQuota { .. }));
        report_tx.send(Instant::now()).unwrap();
        send_frame(&mut stream, &serde_json::to_vec(&Response::Ok).unwrap());
    });
    (address, report_rx, server)
}

fn read_first_stdout_byte(
    mut child: std::process::Child,
    input: &[u8],
) -> (std::process::ExitStatus, Instant, Vec<u8>, Vec<u8>) {
    child.stdin.take().unwrap().write_all(input).unwrap();
    let mut stdout = child.stdout.take().unwrap();
    let mut stderr = child.stderr.take().unwrap();
    let stderr_thread = std::thread::spawn(move || {
        let mut output = Vec::new();
        stderr.read_to_end(&mut output).unwrap();
        output
    });
    let stdout_thread = std::thread::spawn(move || {
        let mut first = [0; 1];
        stdout.read_exact(&mut first).unwrap();
        let first_byte = Instant::now();
        let mut output = first.to_vec();
        stdout.read_to_end(&mut output).unwrap();
        (first_byte, output)
    });
    let status = child.wait().unwrap();
    let (first_output, output) = stdout_thread.join().unwrap();
    let stderr_output = stderr_thread.join().unwrap();
    (status, first_output, output, stderr_output)
}

fn assert_child_done(stderr: &[u8]) {
    let expected = format!("{CHILD_DONE}\n");
    assert_eq!(
        stderr,
        expected.as_bytes(),
        "unexpected stderr: {}",
        String::from_utf8_lossy(stderr)
    );
}

fn assert_reports_before_output(mut command: Command, token: &str, expected_stdout: &[u8]) {
    let (address, report_rx, server) = spawn_quota_report_server();
    let child = command
        .env(CHILD_MARKER, "1")
        .env("A2AMX_ADDR", address.to_string())
        .env("A2AMX_TOKEN", token)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let (status, first_output, output, stderr) =
        read_first_stdout_byte(child, &payload(now_unix() + 3600));
    let report_arrival = report_rx.recv_timeout(Duration::from_secs(30)).unwrap();
    server.join().unwrap();
    assert!(status.success());
    assert_child_done(&stderr);
    assert_eq!(output, expected_stdout);
    assert!(report_arrival < first_output);
}

fn statusline_reports_quota_before_writing_the_line() {
    let mut command = Command::new(std::env::current_exe().unwrap());
    command.arg("statusline").env_clear();
    assert_reports_before_output(command, &"a".repeat(64), b"5h 77% left 7d 59% left\n");
}

fn composed_statusline_reports_before_user_output_after_handshake() {
    let exe = std::env::current_exe().unwrap();
    let settings = wired_statusline(
        json!({"statusLine":{"type":"command","command":"sleep 1; echo done"}}),
        &exe,
    );
    let mut command = Command::new("sh");
    command.args(["-c", settings["statusLine"]["command"].as_str().unwrap()]);
    assert_reports_before_output(command, &"c".repeat(64), b"done\n");
}
