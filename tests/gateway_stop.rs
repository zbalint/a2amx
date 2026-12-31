#![allow(clippy::expect_used, clippy::unwrap_used)]

use a2amx::gateway_proc;
use std::fs;
use std::path::Path;
use std::process::{Child, Command};
use tempfile::{TempDir, tempdir};

/// `stop` reads at most this many command-line bytes before refusing (`src/gateway_proc.rs`).
const CMDLINE_BOUND: usize = 64 * 1024;

/// A child whose command line is `sh -c <script> sh --home <home> gateway run [pad]`, padded so
/// the whole `/proc/<pid>/cmdline` is `total` bytes when `total` is given.
fn fake_gateway(home: &Path, total: Option<usize>) -> Child {
    let home = home.to_str().unwrap();
    let mut args = vec!["-c", "sleep 30; :", "sh", "--home", home, "gateway", "run"];
    let pad;
    if let Some(total) = total {
        let base: usize = ["sh"].iter().chain(&args).map(|arg| arg.len() + 1).sum();
        pad = "x".repeat(total - base - 1);
        args.push(&pad);
    }
    let child = Command::new("sh").args(&args).spawn().unwrap();
    let expected = format!("--home\0{home}\0gateway\0run\0");
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while !fs::read(format!("/proc/{}/cmdline", child.id()))
        .map(|cmdline| {
            cmdline
                .windows(expected.len())
                .any(|window| window == expected.as_bytes())
        })
        .unwrap_or(false)
    {
        assert!(
            std::time::Instant::now() < deadline,
            "child command line never appeared"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    child
}

/// Holds the gateway lock of a fresh home, starts a fake gateway whose command line names
/// `arg_home` (the home itself when `None`), and returns the home, the child and what `stop` said.
fn stop_fake_gateway(arg_home: Option<&Path>, total: Option<usize>) -> (TempDir, Child, String) {
    let home = tempdir().unwrap();
    let _lock = gateway_proc::acquire(home.path()).unwrap();
    let canonical = fs::canonicalize(home.path()).unwrap();
    let child = fake_gateway(arg_home.unwrap_or(&canonical), total);
    gateway_proc::write_pid(home.path(), child.id()).unwrap();
    let error = gateway_proc::stop(home.path()).unwrap_err().to_string();
    (home, child, error)
}

fn end(mut child: Child) {
    let _ = child.kill();
    child.wait().unwrap();
}

#[test]
fn stop_refuses_a_gateway_of_another_home() {
    let other = tempdir().unwrap();
    let other_home = fs::canonicalize(other.path()).unwrap();
    let (home, mut child, error) = stop_fake_gateway(Some(&other_home), None);
    assert!(error.contains("refusing to signal"), "stop error: {error}");
    assert!(child.try_wait().unwrap().is_none());
    assert!(home.path().join("run/gateway.pid").exists());
    end(child);
}

#[test]
fn stop_refuses_a_command_line_over_the_bound() {
    let (_home, mut child, error) = stop_fake_gateway(None, Some(CMDLINE_BOUND + 1));
    assert!(error.contains("refusing to signal"), "stop error: {error}");
    assert!(child.try_wait().unwrap().is_none());
    end(child);
}

#[test]
fn stop_accepts_a_command_line_of_exactly_the_bound() {
    let (_home, child, error) = stop_fake_gateway(None, Some(CMDLINE_BOUND));
    assert!(
        error.contains("did not stop within 5s"),
        "stop error: {error}"
    );
    end(child);
}

#[test]
fn a_gateway_that_does_not_stop_keeps_its_pid_file() {
    let (home, child, error) = stop_fake_gateway(None, None);
    assert!(
        error.contains("did not stop within 5s"),
        "stop error: {error}"
    );
    assert!(home.path().join("run/gateway.pid").exists());
    end(child);
}

#[test]
fn stop_refuses_a_zombie_with_an_empty_command_line() {
    let home = tempdir().unwrap();
    let _lock = gateway_proc::acquire(home.path()).unwrap();
    let mut child = Command::new("true").spawn().unwrap();
    // An unreaped child is a zombie: its /proc cmdline is empty but its pid still exists.
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while !fs::read_to_string(format!("/proc/{}/stat", child.id()))
        .map(|stat| stat.rsplit_once(") Z").is_some())
        .unwrap_or(false)
    {
        assert!(
            std::time::Instant::now() < deadline,
            "child never became a zombie"
        );
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    gateway_proc::write_pid(home.path(), child.id()).unwrap();
    let error = gateway_proc::stop(home.path()).unwrap_err().to_string();
    assert!(error.contains("refusing to signal"), "stop error: {error}");
    child.wait().unwrap();
}
