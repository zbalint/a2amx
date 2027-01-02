//! Team formats and lifecycle through the public module and real daemon.

#[path = "../common/mod.rs"]
mod common;

use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::time::Duration;

use common::pty::PtyHarness;

use a2amx::client::Client;
use a2amx::harness::{Deliver, Harness};
use a2amx::messaging::RemoteMode;
use a2amx::team::{self, TeamSession};
use a2amx::wire::{NewSession, Request, Response, SessionSummary};

/// The `a2amx` binary against the root `home`, run from `cwd` with no stdin; callers add the
/// environment they need before `.output()`.
fn a2amx_command(home: &Path, cwd: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_a2amx"));
    command
        .arg("--home")
        .arg(home)
        .args(args)
        .current_dir(cwd)
        .stdin(Stdio::null());
    command
}

fn run_binary_in(home: &Path, cwd: &Path, args: &[&str]) -> std::io::Result<Output> {
    a2amx_command(home, cwd, args).output()
}

fn run_binary(home: &Path, args: &[&str]) -> std::io::Result<Output> {
    run_binary_in(home, home, args)
}

fn parse_error(text: &str, dir: &str) -> String {
    let Err(error) = team::parse(text, Path::new(dir), false) else {
        panic!("expected parse error for {dir}: {text}");
    };
    error.to_string()
}

mod activity_config;
mod confine_config;
mod confine_lists;
mod dry_run;
mod dry_run_confinement;
mod flag_sessions;
mod global_guard;
mod lifecycle;
mod parse_and_guards;
mod parse_sessions;
mod plan;
mod reset_and_validation;
mod status;
mod team_file_lookup;
mod validation_errors;
