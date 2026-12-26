#![allow(clippy::expect_used, clippy::unwrap_used)]

#[path = "../common/mod.rs"]
mod common;

use std::path::Path;
use std::process::{Command, Output, Stdio};
use tempfile::TempDir;

fn run_binary(home: &Path, args: &[&str]) -> std::io::Result<Output> {
    Command::new(env!("CARGO_BIN_EXE_a2amx"))
        .arg("--home")
        .arg(home)
        .args(args)
        .current_dir(home)
        .stdin(Stdio::null())
        .output()
}

fn start_process_daemon() -> (TempDir, TempDir, TempDir, common::DaemonProcess) {
    let state = tempfile::tempdir().expect("state directory");
    let user_home = tempfile::tempdir().expect("user home");
    let runtime = tempfile::tempdir().expect("runtime directory");
    let daemon = common::spawn_daemon_process(state.path(), user_home.path(), runtime.path());
    (state, user_home, runtime, daemon)
}

mod cli;
mod confined;
mod control;
