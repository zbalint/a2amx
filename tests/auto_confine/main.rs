#![allow(clippy::expect_used, clippy::unwrap_used)]
//! Automatic grant detection through the public team and CLI seams.

#[path = "../common/mod.rs"]
mod common;

use common::pty::PtyHarness;
use common::start_daemon;
use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::sync::mpsc as std_mpsc;
use std::time::Duration;
use tempfile::TempDir;
use tokio::process::Command as AsyncCommand;

struct Dirs {
    state: TempDir,
    project: TempDir,
    user_home: TempDir,
    runtime: TempDir,
}

impl Dirs {
    fn new() -> Self {
        Self::with_state(tempfile::tempdir().expect("state"))
    }

    fn with_state(state: TempDir) -> Self {
        Self {
            state,
            project: tempfile::tempdir().expect("project"),
            user_home: tempfile::tempdir().expect("user home"),
            runtime: tempfile::tempdir().expect("runtime"),
        }
    }

    fn command(&self, cwd: &Path, args: &[&str]) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_a2amx"));
        cmd.arg("--home")
            .arg(self.state.path())
            .args(args)
            .current_dir(cwd)
            .env("HOME", self.user_home.path())
            .env("XDG_RUNTIME_DIR", self.runtime.path())
            .stdin(Stdio::null());
        cmd
    }

    fn run_in(&self, cwd: &Path, args: &[&str]) -> Output {
        self.command(cwd, args)
            .output()
            .unwrap_or_else(|error| panic!("a2amx {args:?}: {error}"))
    }

    fn run(&self, args: &[&str]) -> Output {
        self.run_in(self.project.path(), args)
    }
}

const SSH_REMOTE_CONFIG: &str = "[remote \"origin\"]\nurl = git@host-a:team/demo.git\n";

fn global_auto_file(state: &Path) {
    std::fs::write(
        state.join("config/team.toml"),
        "[confine]\nenabled = true\nauto = true\n[[session]]\nname = \"worker\"\ncommand = [\"cat\"]\n",
    )
    .unwrap();
}

async fn global_auto_dirs() -> (Dirs, a2amx::daemon::Daemon) {
    let (state, daemon) = start_daemon().await;
    let dirs = Dirs::with_state(state);
    global_auto_file(dirs.state.path());
    (dirs, daemon)
}

fn init_git_dir(dir: &Path, config: &str) {
    std::fs::create_dir_all(dir.join(".git")).expect("git directory");
    std::fs::write(dir.join(".git/config"), config).expect("git config");
}

fn init_gitdir_target(project: &Path, relative_dir: &str) -> std::path::PathBuf {
    let target = project.join(relative_dir);
    std::fs::create_dir_all(&target).expect("gitdir metadata");
    std::fs::write(target.join("HEAD"), "ref: refs/heads/main\n").expect("gitdir HEAD");
    std::fs::create_dir(target.join("objects")).expect("gitdir objects");
    std::fs::write(project.join(".git"), format!("gitdir: {relative_dir}\n"))
        .expect("worktree git file");
    target
}
mod consent_prompts;
mod daemon_use;
mod dry_run_reports;
mod git_config_limits;
mod git_detection;
