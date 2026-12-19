#![allow(clippy::expect_used, clippy::unwrap_used)]
//! Automatic grant detection through the public team and CLI seams.

#[path = "../common/mod.rs"]
mod common;

use common::dirs::Dirs;
use common::pty::PtyHarness;
use common::start_daemon;
use std::os::unix::ffi::OsStringExt;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Output;
use std::sync::mpsc as std_mpsc;
use std::time::Duration;
use tokio::process::Command as AsyncCommand;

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
