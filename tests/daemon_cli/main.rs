#![allow(clippy::expect_used, clippy::unwrap_used)]
#[path = "../common/mod.rs"]
mod common;
use common::pty::PtyHarness;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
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

/// Runs `new --detach --harness generic <flags> -- sleep 60`, asserts it fails, and returns its stderr.
fn rejected_new_stderr(home: &Path, flags: &[&str]) -> String {
    let mut args = vec!["new", "--detach", "--harness", "generic"];
    args.extend_from_slice(flags);
    args.extend_from_slice(&["--", "sleep", "60"]);
    let output = run(home, &args);
    assert!(!output.status.success());
    stderr(&output)
}

/// Lets a held session's queue settle for 5 s, then asserts `session` holds exactly one message line for which `is_notice` is true.
fn assert_one_open_message(home: &Path, session: &str, is_notice: impl Fn(&str) -> bool) {
    std::thread::sleep(Duration::from_secs(5));
    let messages = run(home, &["messages", "--session", session]);
    let count = stdout(&messages)
        .lines()
        .filter(|line| is_notice(line))
        .count();
    assert_eq!(count, 1, "{}", stdout(&messages));
}

#[track_caller]
fn screen_contains_until(home: &Path, args: &[&str], expected: &str) -> Output {
    let output = poll_until(home, args, Duration::from_secs(10), |output| {
        !output.status.success() || stdout(output).contains(expected)
    });
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(
        stdout(&output).contains(expected),
        "{args:?} did not contain {expected:?}:\n{}",
        stdout(&output)
    );
    output
}

fn poll_until(
    home: &Path,
    args: &[&str],
    timeout: Duration,
    done: impl Fn(&Output) -> bool,
) -> Output {
    let deadline = Instant::now() + timeout;
    loop {
        let output = run(home, args);
        if done(&output) || Instant::now() >= deadline {
            return output;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn start_daemon_with_info_log(home: &Path, extra_args: &[&str]) {
    let mut started = a2amx(home, &["daemon", "start"]);
    started
        .args(extra_args)
        .env("RUST_LOG", "info")
        .env("NO_COLOR", "1");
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

/// A reset sent before the composer turned bracketed paste on is refused as `not_ready`.
fn wait_for_reset_gate(home: &Path, session: &str) {
    screen_contains_until(home, &["explain", session], "reset: gate open");
}

fn fake_reset_composer(dir: &Path) -> PathBuf {
    let path = dir.join("fake-reset-composer.py");
    std::fs::write(
        &path,
        r#"import sys
sys.stdout.write("\x1b[?2004h")
sys.stdout.flush()
for raw in sys.stdin.buffer:
    line = raw.decode(errors="replace").replace("\x1b[200~", "").replace("\x1b[201~", "").rstrip("\r\n")
    if line == "/clear":
        print("marker:/clear", flush=True)
    else:
        print("got:" + line, flush=True)
"#,
    )
    .expect("write fake reset composer");
    path
}

/// Ends any daemon left in the state dir, so a failing test leaves no process.
struct Cleanup<'a>(&'a Path);

impl Drop for Cleanup<'_> {
    fn drop(&mut self) {
        let _ = run(self.0, &["daemon", "stop", "--yes"]);
    }
}

/// A temp a2amx root with its daemon started. Dropping it stops the daemon first; the temp dir is removed after,
/// because a `Drop` impl runs before its fields drop.
struct StartedDaemon {
    dir: tempfile::TempDir,
    home: PathBuf,
}

impl StartedDaemon {
    fn new_root() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().join("state");
        Self { dir, home }
    }

    fn start() -> Self {
        let started = Self::new_root();
        let output = run(&started.home, &["daemon", "start"]);
        assert!(output.status.success(), "stderr: {}", stderr(&output));
        started
    }

    fn start_with_info_log() -> Self {
        let started = Self::new_root();
        start_daemon_with_info_log(&started.home, &[]);
        started
    }

    fn detach(&self, flags: &[&str], command: &str) -> String {
        let mut rest = flags.to_vec();
        rest.extend_from_slice(&["--", "sh", "-c", command]);
        self.detach_argv(&rest)
    }

    fn detach_argv(&self, rest: &[&str]) -> String {
        let mut args = vec!["new", "--detach"];
        args.extend_from_slice(rest);
        let created = run(&self.home, &args);
        assert!(created.status.success(), "stderr: {}", stderr(&created));
        stdout(&created).trim().to_owned()
    }
}

impl Drop for StartedDaemon {
    fn drop(&mut self) {
        let _ = run(&self.home, &["daemon", "stop", "--yes"]);
    }
}

mod activity_notices;
mod activity_start_reset;
mod daemon_lifecycle;
mod delivering_state;
mod heartbeat;
mod kill_and_down;
mod notice_pins;
mod peer_exit_watch;
mod reset;
mod reset_audit;
mod screen;
mod start_stop_pins;
mod state_layout;
mod team_reset;
