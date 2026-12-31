#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;
use std::env;

use std::fs;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

const BIN: &str = env!("CARGO_BIN_EXE_a2amx");
const REFUSAL: &str = "refusing to run as root";
const CHILD_TIMEOUT: Duration = Duration::from_secs(10);

static USERNS_AVAILABLE: OnceLock<bool> = OnceLock::new();

fn path_env() -> Option<std::ffi::OsString> {
    env::var_os("PATH")
}

fn userns_available() -> bool {
    *USERNS_AVAILABLE.get_or_init(|| {
        let output = run_command("unshare", &["-Ur", "true"]);
        match output {
            Ok(output) if output.status.success() => true,
            Ok(output) => {
                if env::var_os("A2AMX_REQUIRE_USERNS").as_deref() == Some("1".as_ref()) {
                    panic!("unshare -Ur true exited with {}", output.status);
                }
                eprintln!(
                    "privilege tests: skipped user-namespace cases (unshare -Ur true exited with {})",
                    output.status
                );
                false
            }
            Err(error) => {
                if env::var_os("A2AMX_REQUIRE_USERNS").as_deref() == Some("1".as_ref()) {
                    panic!("unshare -Ur true could not run: {error}");
                }
                eprintln!(
                    "privilege tests: skipped user-namespace cases (unshare -Ur true failed: {error})"
                );
                false
            }
        }
    })
}
fn run_command(binary: &str, args: &[&str]) -> std::io::Result<Output> {
    let mut command = Command::new(binary);
    command.args(args).env_clear();
    common::keep_coverage_env(&mut command)
        .envs(path_env().into_iter().map(|path| ("PATH", path)))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn()?;
    let deadline = Instant::now() + CHILD_TIMEOUT;
    loop {
        if let Some(status) = child.try_wait().expect("poll child") {
            let output = child.wait_with_output().expect("collect command output");
            assert_eq!(output.status, status);
            return Ok(output);
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("command timed out after {CHILD_TIMEOUT:?}: {binary} {args:?}");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn run_root(home: &Path, args: &[&str]) -> Output {
    let home = home.to_string_lossy();
    let mut unshare_args = vec!["-Ur", BIN, "--home", &home];
    unshare_args.extend(args);
    run_command("unshare", &unshare_args).expect("run root command")
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

struct RootRefusal {
    args: &'static [&'static str],
    home_stays_empty: bool,
    /// A daemon that was not refused is left running and has to be stopped.
    starts_daemon: bool,
}

fn check_root_refusal(case: &RootRefusal) -> Vec<String> {
    let name = case.args.join(" ");
    let mut failures = Vec::new();
    let directory = tempfile::tempdir().expect("temporary home");
    let output = run_root(directory.path(), case.args);
    if case.starts_daemon && output.status.success() {
        let cleanup = run_root(directory.path(), &["daemon", "stop", "--yes"]);
        if !cleanup.status.success() {
            failures.push(format!("{name} cleanup failed: {}", stderr(&cleanup)));
        }
    }
    if output.status.code() != Some(1) {
        failures.push(format!(
            "{name}: expected exit 1, got {:?}",
            output.status.code()
        ));
    }
    if !stderr(&output).contains(REFUSAL) {
        failures.push(format!("{name}: stderr was {:?}", stderr(&output)));
    }
    if case.home_stays_empty {
        let entries = fs::read_dir(directory.path())
            .expect("read temporary home")
            .collect::<Result<Vec<_>, _>>()
            .expect("read temporary home entries");
        if !entries.is_empty() {
            failures.push(format!("{name}: home was not empty: {entries:?}"));
        }
    }
    failures
}

#[test]
fn root_commands_are_refused() {
    if !userns_available() {
        return;
    }

    let cases = [
        RootRefusal {
            args: &["list"],
            home_stays_empty: true,
            starts_daemon: false,
        },
        RootRefusal {
            args: &["daemon", "status"],
            home_stays_empty: true,
            starts_daemon: false,
        },
        RootRefusal {
            args: &["daemon", "start"],
            home_stays_empty: true,
            starts_daemon: true,
        },
        RootRefusal {
            args: &["mcp"],
            home_stays_empty: false,
            starts_daemon: false,
        },
        RootRefusal {
            args: &["hook"],
            home_stays_empty: false,
            starts_daemon: false,
        },
    ];
    let failures: Vec<String> = cases.iter().flat_map(check_root_refusal).collect();
    assert!(failures.is_empty(), "root refusal failures: {failures:#?}");
}

#[test]
fn root_version_remains_available() {
    if !userns_available() {
        return;
    }
    let directory = tempfile::tempdir().expect("temporary home");
    let output = run_root(directory.path(), &["--version"]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert!(!output.stdout.is_empty());
}

#[test]
fn ordinary_user_list_reports_unreachable_daemon_without_root_refusal() {
    let directory = tempfile::tempdir().expect("temporary home");
    let output = run_command(
        BIN,
        &[
            "--home",
            directory.path().to_str().expect("temporary home path"),
            "list",
        ],
    )
    .expect("run ordinary-user command");
    let error = stderr(&output);
    assert!(!output.status.success());
    assert!(
        error.contains("cannot reach the a2amx daemon"),
        "stderr: {error}"
    );
    assert!(!error.contains(REFUSAL), "stderr: {error}");
}

#[test]
fn effective_uid_zero_is_rejected() {
    let error = a2amx::privilege::ensure_not_root_for(0).expect_err("root must be refused");
    assert!(error.to_string().contains(REFUSAL));
    assert!(a2amx::privilege::ensure_not_root_for(1000).is_ok());
    assert!(a2amx::privilege::ensure_not_root_for(1).is_ok());
}
