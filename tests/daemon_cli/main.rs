#![allow(clippy::expect_used, clippy::unwrap_used)]
#[path = "../common/mod.rs"]
mod common;
use common::pty::PtyHarness;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Child, Command, Output, Stdio};
use std::time::{Duration, Instant};

const BIN: &str = env!("CARGO_BIN_EXE_a2amx");

fn a2amx(home: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(BIN);
    command.arg("--home").arg(home).args(args);
    command
}

fn run(home: &Path, args: &[&str]) -> Output {
    a2amx(home, args)
        .stdin(Stdio::null())
        .output()
        .expect("run a2amx")
}

fn run_owned(home: &Path, args: &[String]) -> Output {
    a2amx(home, &[])
        .args(args)
        .stdin(Stdio::null())
        .output()
        .expect("run a2amx")
}

fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn screen_contains_until(home: &Path, args: &[&str], expected: &str) -> Output {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let output = run(home, args);
        if !output.status.success()
            || stdout(&output).contains(expected)
            || Instant::now() >= deadline
        {
            return output;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn start_daemon_with_info_log(home: &Path) {
    let mut started = a2amx(home, &["daemon", "start"]);
    started.env("RUST_LOG", "info").env("NO_COLOR", "1");
    let started = started.output().unwrap();
    assert!(started.status.success(), "stderr: {}", stderr(&started));
}

fn assert_reset_attempt_logged(home: &Path, outcome: Option<&str>, step: &str) {
    let log = std::fs::read_to_string(home.join("log/daemon.log")).unwrap();
    let expected_step = format!("step={step}");
    let expected_outcome = outcome.map(|value| format!("outcome=\"{value}\""));
    assert!(
        log.lines().any(|line| {
            line.contains("session reset attempt")
                && line.contains(&expected_step)
                && expected_outcome
                    .as_ref()
                    .is_none_or(|expected| line.contains(expected))
        }),
        "daemon.log:\n{log}"
    );
}

/// Ends any daemon left in the state dir, so a failing test leaves no process.
struct Cleanup<'a>(&'a Path);

impl Drop for Cleanup<'_> {
    fn drop(&mut self) {
        let _ = run(self.0, &["daemon", "stop", "--yes"]);
    }
}

mod activity_start_reset;
mod daemon_lifecycle;
mod heartbeat_and_activity;
mod kill_and_down;
mod notice_pins;
mod peer_exit_watch;
mod reset;
mod reset_audit;
mod screen;
mod start_stop_pins;
mod state_layout;
