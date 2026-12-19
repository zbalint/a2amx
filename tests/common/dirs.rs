use std::path::Path;
use std::process::{Command, Output, Stdio};
use tempfile::TempDir;

pub struct Dirs {
    pub state: TempDir,
    pub project: TempDir,
    pub user_home: TempDir,
    pub runtime: TempDir,
}

impl Dirs {
    pub fn new() -> Self {
        Self::with_state(tempfile::tempdir().expect("state"))
    }

    pub fn with_state(state: TempDir) -> Self {
        Self {
            state,
            project: tempfile::tempdir().expect("project"),
            user_home: tempfile::tempdir().expect("user home"),
            runtime: tempfile::tempdir().expect("runtime"),
        }
    }

    pub fn command(&self, cwd: &Path, args: &[&str]) -> Command {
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

    pub fn run_in(&self, cwd: &Path, args: &[&str]) -> Output {
        self.command(cwd, args)
            .output()
            .unwrap_or_else(|error| panic!("a2amx {args:?}: {error}"))
    }

    pub fn run(&self, args: &[&str]) -> Output {
        self.run_in(self.project.path(), args)
    }
}
