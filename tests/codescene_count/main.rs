#![allow(clippy::expect_used, clippy::unwrap_used, dead_code)]

use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use tempfile::TempDir;

const PINNED_CS: &str = "cs version 1.0.58 (b2580d71be8fbfd6a496d7a007062c0c81cd2b60)";

pub struct Fixture {
    pub temp: TempDir,
    pub root: PathBuf,
    pub fake_bin: PathBuf,
    pub script: PathBuf,
}

impl Default for Fixture {
    fn default() -> Self {
        Self::new()
    }
}

impl Fixture {
    pub fn new() -> Self {
        let temp = tempfile::tempdir().expect("fixture tempdir");
        let root = temp.path().join("fixture");
        let fake_bin = temp.path().join("bin");
        fs::create_dir_all(root.join("scripts")).expect("scripts directory");
        fs::create_dir_all(&fake_bin).expect("fake bin directory");
        let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/codescene-count.sh");
        let script = root.join("scripts/codescene-count.sh");
        fs::copy(source, &script).expect("copy script");
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).expect("script mode");
        write_fake_cs(&fake_bin.join("cs"));
        git(&root, &["init", "-q"]);
        Self {
            temp,
            root,
            fake_bin,
            script,
        }
    }

    pub fn add_file(&self, path: &str, body: &str) {
        let full = self.root.join(path);
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent).expect("file parent");
        }
        fs::write(full, body).expect("fixture file");
    }

    pub fn commit(&self, message: &str) -> String {
        git(&self.root, &["add", "-A"]);
        git(
            &self.root,
            &["reset", "-q", "--", "scripts/codescene-count.sh"],
        );
        git_with_env(
            &self.root,
            &["commit", "-q", "-m", message],
            &[
                ("GIT_AUTHOR_DATE", "2000-01-02T03:04:05Z"),
                ("GIT_COMMITTER_DATE", "2000-01-02T03:04:05Z"),
            ],
        );
        git_output(&self.root, &["rev-parse", "HEAD"])
    }

    pub fn tree(&self, rev: &str) -> String {
        git_output(&self.root, &["rev-parse", &format!("{rev}^{{tree}}")])
    }

    pub fn run(&self, args: &[&str]) -> Output {
        self.run_with_env(args, &[])
    }

    pub fn run_with_env(&self, args: &[&str], vars: &[(&str, &str)]) -> Output {
        let mut path = OsString::from(self.fake_bin.as_os_str());
        path.push(":");
        path.push(std::env::var_os("PATH").expect("PATH"));
        let mut command = Command::new(&self.script);
        command.args(args).current_dir(&self.root).env("PATH", path);
        for (key, value) in vars {
            command.env(key, value);
        }
        command.output().expect("run fixture script")
    }
}

pub fn git(root: &Path, args: &[&str]) {
    let _ = git_with_env(root, args, &[]);
}

fn git_with_env(root: &Path, args: &[&str], vars: &[(&str, &str)]) -> Output {
    let mut command = Command::new("git");
    let mut git_args = Vec::with_capacity(args.len() + 4);
    if args.first() == Some(&"commit") {
        git_args.extend([
            "-c",
            "user.name=fixture-user",
            "-c",
            "user.email=fixture@example.invalid",
        ]);
    }
    git_args.extend(args.iter().copied());
    command
        .args(&git_args)
        .current_dir(root)
        .env("GIT_CONFIG_NOSYSTEM", "1");
    for (key, value) in vars {
        command.env(key, value);
    }
    let output = command.output().expect("git command");
    assert!(
        output.status.success(),
        "git {:?}: {}",
        args,
        String::from_utf8_lossy(&output.stderr)
    );
    output
}

pub fn git_output(root: &Path, args: &[&str]) -> String {
    String::from_utf8(git_with_env(root, args, &[]).stdout)
        .expect("git utf8")
        .trim()
        .to_owned()
}

pub fn stdout(output: &Output) -> String {
    String::from_utf8_lossy(&output.stdout).into_owned()
}
pub fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}
pub fn assert_failure(output: &Output, code: i32, needle: &str) {
    assert_eq!(
        output.status.code(),
        Some(code),
        "stdout={} stderr={}",
        stdout(output),
        stderr(output)
    );
    assert!(
        stderr(output).contains(needle),
        "stderr={} missing {needle}",
        stderr(output)
    );
}
pub fn assert_no_scratch(fixture: &Fixture) {
    let scratch = fixture.root.join("target/scratch");
    if scratch.exists() {
        let entries = fs::read_dir(scratch)
            .expect("scratch directory")
            .collect::<Result<Vec<_>, _>>()
            .expect("scratch entries");
        assert!(
            entries.is_empty(),
            "scratch remains: {:?}",
            entries
                .iter()
                .map(|entry| entry.file_name())
                .collect::<Vec<_>>()
        );
    }
}
pub fn report_dir(output: &Output) -> PathBuf {
    PathBuf::from(stdout(output).trim())
}
pub fn read_report(output: &Output, name: &str) -> String {
    fs::read_to_string(report_dir(output).join(name)).expect("report file")
}
pub fn pinned() -> &'static str {
    PINNED_CS
}

fn write_fake_cs(path: &Path) {
    let script = include_str!("fake_cs.sh");
    fs::write(path, script).expect("fake cs");
    fs::set_permissions(path, fs::Permissions::from_mode(0o755)).expect("fake cs mode");
}

mod compare;
mod scan;
