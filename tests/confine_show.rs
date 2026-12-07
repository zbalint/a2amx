#![allow(clippy::expect_used, clippy::unwrap_used)]

mod common;

use std::path::Path;
use std::process::{Command, Output};

fn run_binary(home: &Path, cwd: &Path, user_home: &Path, runtime: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_a2amx"))
        .arg("--home")
        .arg(home)
        .args(args)
        .current_dir(cwd)
        .env("HOME", user_home)
        .env("XDG_RUNTIME_DIR", runtime)
        .output()
        .expect("run a2amx")
}

fn link_real_bwrap(state: &Path) -> bool {
    let output = Command::new("which")
        .arg("bwrap")
        .output()
        .expect("find bwrap");
    if !output.status.success() {
        return false;
    }
    let path = String::from_utf8(output.stdout).expect("bwrap path");
    std::os::unix::fs::symlink(path.trim(), state.join("bwrap-path/bwrap")).expect("link bwrap");
    true
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn show_reports_off_mode_by_name_and_id() {
    let (state, _daemon) = common::start_daemon().await;
    let cwd = tempfile::tempdir().expect("cwd");
    let user_home = tempfile::tempdir().expect("home");
    let runtime = tempfile::tempdir().expect("runtime");
    let created = run_binary(
        state.path(),
        cwd.path(),
        user_home.path(),
        runtime.path(),
        &[
            "new", "--detach", "--name", "worker", "--", "sh", "-c", "sleep 30",
        ],
    );
    assert!(
        created.status.success(),
        "{}",
        String::from_utf8_lossy(&created.stderr)
    );
    assert_eq!(created.stdout, b"s1\n");

    let by_name = run_binary(
        state.path(),
        cwd.path(),
        user_home.path(),
        runtime.path(),
        &["confine", "show", "worker"],
    );
    assert!(
        by_name.status.success(),
        "{}",
        String::from_utf8_lossy(&by_name.stderr)
    );
    let output = String::from_utf8(by_name.stdout).expect("utf8 output");
    assert!(
        output.starts_with("worker s1 generic confine off\n"),
        "{output}"
    );
    assert!(!output.contains("GRANT  SOURCE"));

    let by_id = run_binary(
        state.path(),
        cwd.path(),
        user_home.path(),
        runtime.path(),
        &["confine", "show", "s1"],
    );
    assert!(
        by_id.status.success(),
        "{}",
        String::from_utf8_lossy(&by_id.stderr)
    );
    assert!(
        String::from_utf8(by_id.stdout)
            .expect("utf8 output")
            .starts_with("worker s1 generic confine off\n")
    );

    let killed = run_binary(
        state.path(),
        cwd.path(),
        user_home.path(),
        runtime.path(),
        &["kill", "--now", "--yes", "worker"],
    );
    assert!(
        killed.status.success(),
        "{}",
        String::from_utf8_lossy(&killed.stderr)
    );
}

async fn show_confined_worker_with_writes(write_names: &[&str]) -> Option<(String, Vec<String>)> {
    let (state, _daemon) = common::start_daemon().await;
    if !link_real_bwrap(state.path()) {
        eprintln!("skipping confined show test: bubblewrap unavailable");
        return None;
    }
    let cwd = tempfile::tempdir().expect("cwd");
    let user_home = tempfile::tempdir().expect("home");
    let runtime = tempfile::tempdir().expect("runtime");
    let mut write_paths = Vec::with_capacity(write_names.len());
    for name in write_names {
        let dir = cwd.path().join(name);
        std::fs::create_dir(&dir).expect("writable directory");
        write_paths.push(dir.to_string_lossy().into_owned());
    }
    let mut args = vec![
        "new",
        "--detach",
        "--name",
        "worker",
        "--confine",
        "--confine-grant",
        "cargo",
    ];
    for path in &write_paths {
        args.push("--confine-write");
        args.push(path);
    }
    args.extend(["--", "sh", "-c", "sleep 30"]);
    let created = run_binary(
        state.path(),
        cwd.path(),
        user_home.path(),
        runtime.path(),
        &args,
    );
    assert!(
        created.status.success(),
        "{}",
        String::from_utf8_lossy(&created.stderr)
    );
    let shown = run_binary(
        state.path(),
        cwd.path(),
        user_home.path(),
        runtime.path(),
        &["confine", "show", "worker"],
    );
    assert!(
        shown.status.success(),
        "{}",
        String::from_utf8_lossy(&shown.stderr)
    );
    let output = String::from_utf8(shown.stdout).expect("utf8 output");
    Some((output, write_paths))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn show_reports_manual_grants_and_writes() {
    let Some((output, writes)) = show_confined_worker_with_writes(&["write"]).await else {
        return;
    };
    let writable = &writes[0];
    assert!(
        output.contains("worker s1 generic confine manual"),
        "{output}"
    );
    assert!(output.contains("GRANT  SOURCE\ncargo  set\n"), "{output}");
    assert!(output.contains(&format!("write: {writable}\n")), "{output}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn show_reports_multiple_writes_separated_by_comma_space() {
    let Some((output, writes)) = show_confined_worker_with_writes(&["write-a", "write-b"]).await
    else {
        return;
    };
    assert!(
        output.contains(&format!("write: {}, {}\n", writes[0], writes[1])),
        "{output}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn show_reports_auto_reasons_and_explicit_grants() {
    let (state, _daemon) = common::start_daemon().await;
    if !link_real_bwrap(state.path()) {
        eprintln!("skipping auto confined show test: bubblewrap unavailable");
        return;
    }
    let project = tempfile::tempdir().expect("project");
    let user_home = tempfile::tempdir().expect("home");
    let runtime = tempfile::tempdir().expect("runtime");
    std::fs::create_dir(project.path().join(".git")).expect("git directory");
    std::fs::write(
        project.path().join("Cargo.toml"),
        "[package]\nname = \"demo\"\n",
    )
    .expect("cargo marker");
    std::fs::write(
        project.path().join(".git/config"),
        "[remote \"origin\"]\nurl = git@host-a:team/demo.git\n",
    )
    .expect("git config");
    std::fs::write(
        state.path().join("config/team.toml"),
        "[confine]\nenabled = true\nauto = true\n[[session]]\nname = \"worker\"\ncommand = [\"sh\", \"-c\", \"sleep 30\"]\n[session.confine]\ngrants = [\"cargo\"]\n",
    )
    .expect("team file");
    let started = run_binary(
        state.path(),
        project.path(),
        user_home.path(),
        runtime.path(),
        &["team", "up", "--detach", "--yes"],
    );
    assert!(
        started.status.success(),
        "{}",
        String::from_utf8_lossy(&started.stderr)
    );
    let session_name = String::from_utf8_lossy(&started.stdout)
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .expect("started session name")
        .to_owned();
    let shown = run_binary(
        state.path(),
        project.path(),
        user_home.path(),
        runtime.path(),
        &["confine", "show", session_name.as_str()],
    );
    assert!(
        shown.status.success(),
        "started stdout: {}\nstarted stderr: {}\nshow stderr: {}",
        String::from_utf8_lossy(&started.stdout),
        String::from_utf8_lossy(&started.stderr),
        String::from_utf8_lossy(&shown.stderr)
    );
    let output = String::from_utf8(shown.stdout).expect("utf8 output");
    assert!(
        output.contains(&format!("{session_name} s1 generic confine auto")),
        "{output}"
    );
    assert!(output.contains("cargo  set\n"), "{output}");
    assert!(
        output.contains("cache  auto: always added by auto\n"),
        "{output}"
    );
    assert!(
        output.contains("ssh  auto: git remote uses ssh\n"),
        "{output}"
    );
    assert!(!output.contains("cargo  auto:"), "{output}");
    let _ = run_binary(
        state.path(),
        project.path(),
        user_home.path(),
        runtime.path(),
        &["team", "down", "--now"],
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn show_reports_no_sessions_and_unknown_reference() {
    let (state, _daemon) = common::start_daemon().await;
    let cwd = tempfile::tempdir().expect("cwd");
    let user_home = tempfile::tempdir().expect("home");
    let runtime = tempfile::tempdir().expect("runtime");

    let empty = run_binary(
        state.path(),
        cwd.path(),
        user_home.path(),
        runtime.path(),
        &["confine", "show"],
    );
    assert!(
        empty.status.success(),
        "{}",
        String::from_utf8_lossy(&empty.stderr)
    );
    assert_eq!(empty.stdout, b"no sessions\n");

    let unknown = run_binary(
        state.path(),
        cwd.path(),
        user_home.path(),
        runtime.path(),
        &["confine", "show", "missing"],
    );
    assert!(!unknown.status.success());
    assert!(String::from_utf8_lossy(&unknown.stderr).contains("unknown session missing"));
}
// A blocking spawn kept out of the async test body (Sonar rust:S7487).
fn bwrap_available() -> bool {
    matches!(
        Command::new("bwrap").arg("--version").output(),
        Ok(output) if output.status.success()
    )
}

fn test_dirs() -> (
    tempfile::TempDir,
    tempfile::TempDir,
    tempfile::TempDir,
    tempfile::TempDir,
) {
    (
        tempfile::tempdir().expect("state"),
        tempfile::tempdir().expect("cwd"),
        tempfile::tempdir().expect("home"),
        tempfile::tempdir().expect("runtime"),
    )
}

/// Runs `a2amx new <args> -- sh -c true` against empty directories and no daemon.
fn run_new_without_daemon(args: &[&str]) -> Output {
    let (state, cwd, user_home, runtime) = test_dirs();
    let mut argv = vec!["new"];
    argv.extend_from_slice(args);
    argv.extend(["--", "sh", "-c", "true"]);
    run_binary(
        state.path(),
        cwd.path(),
        user_home.path(),
        runtime.path(),
        &argv,
    )
}

fn assert_confine_error(output: &Output, label: &str) -> String {
    assert!(
        !output.status.success(),
        "{label}: command unexpectedly succeeded"
    );
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    assert!(
        stderr.contains("--confine-* flags require --confine"),
        "{label}: {stderr}"
    );
    assert!(
        !stderr.contains("cannot reach the a2amx daemon"),
        "{label}: {stderr}"
    );
    stderr
}

#[test]
fn old_confine_default_hides_flag_is_rejected() {
    let (state, cwd, user_home, runtime) = test_dirs();
    let output = run_binary(
        state.path(),
        cwd.path(),
        user_home.path(),
        runtime.path(),
        &[
            "new",
            "--confine",
            "--confine-no-default-hides",
            "--",
            "sh",
            "-c",
            "true",
        ],
    );
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .contains("unexpected argument '--confine-no-default-hides'"),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn confine_default_hides_requires_confine() {
    // On old code, this red test fails only because the new flag does not exist.
    let (state, cwd, user_home, runtime) = test_dirs();
    for value in ["false", "true"] {
        let option = format!("--confine-default-hides={value}");
        let output = run_binary(
            state.path(),
            cwd.path(),
            user_home.path(),
            runtime.path(),
            &["new", option.as_str(), "--", "sh", "-c", "true"],
        );
        assert_confine_error(&output, value);
    }
}

#[test]
fn new_rejects_each_path_confine_flag_without_confine() {
    for flag in [
        "--confine-write=/tmp",
        "--confine-hide=/tmp",
        "--confine-unhide=/tmp",
    ] {
        assert_confine_error(&run_new_without_daemon(&[flag]), flag);
    }
}

#[test]
fn new_rejects_an_unknown_confine_grant_before_the_daemon_connection() {
    let output = run_new_without_daemon(&["--confine", "--confine-grant=bogus"]);
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("unknown confinement grant \"bogus\""),
        "{stderr}"
    );
    assert!(
        !stderr.contains("cannot reach the a2amx daemon"),
        "{stderr}"
    );
}

#[test]
fn new_accepts_a_repeated_confine_grant_once() {
    let output = run_new_without_daemon(&[
        "--confine",
        "--confine-grant=cargo",
        "--confine-grant=cargo",
    ]);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!stderr.contains("is repeated"), "{stderr}");
    assert!(stderr.contains("cannot reach the a2amx daemon"), "{stderr}");
}

#[test]
fn new_checks_confine_flags_before_the_remote_mode() {
    let output = run_new_without_daemon(&["--confine-write=/tmp", "--remote=bogus"]);
    let stderr = assert_confine_error(&output, "remote");
    assert!(
        !stderr.contains("invalid remote mode \"bogus\": expected send or both"),
        "{stderr}"
    );
}

#[test]
fn new_help_lists_positive_default_hides_option() {
    let output = Command::new(env!("CARGO_BIN_EXE_a2amx"))
        .args(["new", "--help"])
        .output()
        .expect("run a2amx help");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("--confine-default-hides <BOOL>"),
        "{stdout}"
    );
    assert!(!stdout.contains("--confine-no-default-hides"), "{stdout}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn confine_default_hides_controls_home_visibility() {
    if !bwrap_available() {
        eprintln!("skipping default hide visibility test: bubblewrap unavailable");
        return;
    }
    eprintln!("running default hide visibility test with bubblewrap");

    let state = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("state");
    let cwd = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("cwd");
    let user_home = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("home");
    let runtime = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).expect("runtime");
    std::fs::create_dir_all(user_home.path().join(".ssh")).expect("ssh directory");
    std::fs::write(user_home.path().join(".ssh/marker"), "marker").expect("ssh marker");
    let _daemon = common::spawn_daemon_process(state.path(), user_home.path(), runtime.path());

    let hidden = run_binary(
        state.path(),
        cwd.path(),
        user_home.path(),
        runtime.path(),
        &[
            "new",
            "--detach",
            "--name",
            "hidden",
            "--confine",
            "--",
            "sh",
            "-c",
            "if test -e \"$HOME/.ssh/marker\"; then echo visible > out-hidden; else echo hidden > out-hidden; fi; sleep 30",
        ],
    );
    assert!(
        hidden.status.success(),
        "{}",
        String::from_utf8_lossy(&hidden.stderr)
    );

    let visible = run_binary(
        state.path(),
        cwd.path(),
        user_home.path(),
        runtime.path(),
        &[
            "new",
            "--detach",
            "--name",
            "visible",
            "--confine",
            "--confine-default-hides=false",
            "--",
            "sh",
            "-c",
            "if test -e \"$HOME/.ssh/marker\"; then echo visible > out-visible; else echo hidden > out-visible; fi; sleep 30",
        ],
    );
    assert!(
        visible.status.success(),
        "{}",
        String::from_utf8_lossy(&visible.stderr)
    );

    let hidden_output = cwd.path().join("out-hidden");
    common::eventually(|| {
        let path = hidden_output.clone();
        async move {
            let text = std::fs::read_to_string(path).ok()?;
            (text.trim() == "hidden").then_some(())
        }
    })
    .await;
    let visible_output = cwd.path().join("out-visible");
    common::eventually(|| {
        let path = visible_output.clone();
        async move {
            let text = std::fs::read_to_string(path).ok()?;
            (text.trim() == "visible").then_some(())
        }
    })
    .await;

    for name in ["hidden", "visible"] {
        let killed = run_binary(
            state.path(),
            cwd.path(),
            user_home.path(),
            runtime.path(),
            &["kill", "--now", "--yes", name],
        );
        assert!(
            killed.status.success(),
            "kill {name}: {}",
            String::from_utf8_lossy(&killed.stderr)
        );
    }
}
