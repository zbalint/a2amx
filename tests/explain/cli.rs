use super::*;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::time::{Duration, Instant};

struct LaunchOptions<'a> {
    name: &'a str,
    harness: Option<&'a str>,
    deliver: Option<&'a str>,
}

fn start_command(home: &Path, options: LaunchOptions<'_>, command: &[&str]) {
    let mut args = vec!["new", "--detach", "--name", options.name];
    if let Some(harness) = options.harness {
        args.extend(["--harness", harness]);
    }
    if let Some(deliver) = options.deliver {
        args.extend(["--deliver", deliver]);
    }
    args.push("--");
    args.extend(command.iter().copied());
    let output = run_binary(home, &args).expect("start session");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

fn start_session(home: &Path, options: LaunchOptions<'_>, command: &str) {
    start_command(home, options, &["sh", "-c", command]);
}

fn start_generic(home: &Path, name: &str, deliver: Option<&str>, command: &str) {
    start_session(
        home,
        LaunchOptions {
            name,
            harness: Some("generic"),
            deliver,
        },
        command,
    );
}

fn start_inferred_claude(home: &Path, name: &str) -> PathBuf {
    let command = home.join("claude");
    std::fs::write(&command, "#!/bin/sh\nexec sleep 30\n").expect("write Claude stub");
    let mut permissions = std::fs::metadata(&command)
        .expect("Claude stub metadata")
        .permissions();
    permissions.set_mode(0o755);
    std::fs::set_permissions(&command, permissions).expect("make Claude stub executable");
    let command_arg = command.to_string_lossy().into_owned();
    start_command(
        home,
        LaunchOptions {
            name,
            harness: None,
            deliver: None,
        },
        &[&command_arg],
    );
    command
}

fn explain_until_named<F>(home: &Path, name: &str, mut ready: F) -> String
where
    F: FnMut(&str) -> bool,
{
    // Above the daemon's ten second NEEDS_INPUT_AFTER delay: the `input?` label only appears after
    // the dialog signal has lasted that long, so a ten second deadline raced it.
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        let output = run_binary(home, &["explain", name]).expect("run explain");
        let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
        if output.status.success() && ready(&stdout) {
            return stdout;
        }
        assert!(
            Instant::now() < deadline,
            "explain did not reach the expected state: {}{}",
            stdout,
            String::from_utf8_lossy(&output.stderr)
        );
        std::thread::sleep(Duration::from_millis(25));
    }
}

fn explain_until<F>(home: &Path, ready: F) -> String
where
    F: FnMut(&str) -> bool,
{
    explain_until_named(home, "ready", ready)
}

fn bracketed_cat() -> &'static str {
    r"printf '\033[?2004h'; exec cat"
}

#[test]
fn ready_generic_explain_reports_state_and_open_reset_gate() {
    let (state, _user_home, _runtime, _daemon) = start_process_daemon();
    start_generic(state.path(), "ready", Some("auto"), bracketed_cat());

    let output = explain_until(state.path(), |text| {
        text.contains("ready: yes\n") && text.contains("reset: gate open\n")
    });
    assert!(output.lines().any(|line| line.starts_with("activity: ")));
    assert!(output.contains("needs input: no\n"));
    assert!(output.contains("hold: none\n"));
    assert!(output.contains("queued: 0\n"));
}

#[test]
fn deliver_hold_explain_reports_hold_explanation_without_gating_reset() {
    let (state, _user_home, _runtime, _daemon) = start_process_daemon();
    start_generic(state.path(), "ready", Some("hold"), bracketed_cat());

    let output = explain_until(state.path(), |text| text.contains("ready: yes\n"));
    assert!(output.contains(
        "hold: deliver_hold - The recipient session only holds messages; a person must deliver by hand or restart it with automatic delivery.\n"
    ));
    assert!(output.contains("reset: gate open\n"));
}

#[test]
fn non_ready_generic_explain_reports_screen_readiness_gate() {
    let (state, _user_home, _runtime, _daemon) = start_process_daemon();
    start_generic(state.path(), "ready", None, "exec cat");

    let output = explain_until(state.path(), |text| {
        text.contains("ready: no\n")
            && text.contains("reset: refused (not_ready): screen not ready\n")
    });
    assert!(output.contains("activity: working (screen not ready)\n"));
}

#[test]
fn non_ready_claude_explain_reports_starting_latch() {
    let (state, _user_home, _runtime, _daemon) = start_process_daemon();
    let _command = start_inferred_claude(state.path(), "starting");

    let output = explain_until_named(state.path(), "starting", |text| {
        text.contains("ready: no (starting)\n")
    });
    assert!(output.contains("starting@"));
}

#[test]
fn claude_explain_reports_needs_input_reason() {
    let (state, _user_home, _runtime, _daemon) = start_process_daemon();
    start_session(
        state.path(),
        LaunchOptions {
            name: "input",
            harness: Some("claude"),
            deliver: Some("auto"),
        },
        r#"printf '\033[2J\033[H Enter to confirm · Esc to cancel'; exec sleep 30"#,
    );

    let output = explain_until_named(state.path(), "input", |text| {
        text.contains("needs input: input?\n")
    });
    assert!(output.contains("needs input: input?\n"));
}

#[test]
fn exited_explain_reports_only_the_exited_state_line() {
    let (state, _user_home, _runtime, _daemon) = start_process_daemon();
    start_generic(state.path(), "ready", None, "exit 0");

    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let output = run_binary(state.path(), &["explain", "ready"]).expect("run explain");
        let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
        if output.status.success() && stdout.contains("generic, exited (code 0)") {
            assert_eq!(stdout.lines().count(), 1, "{stdout}");
            break;
        }
        assert!(Instant::now() < deadline, "{stdout}");
        std::thread::sleep(Duration::from_millis(25));
    }
}

#[test]
fn unknown_explain_reference_is_rejected_by_the_daemon() {
    let (state, _user_home, _runtime, _daemon) = start_process_daemon();
    let output = run_binary(state.path(), &["explain", "nobody"]).expect("run explain");
    assert!(!output.status.success());
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("unknown session nobody"),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn explain_does_not_change_stable_list_state() {
    let (state, _user_home, _runtime, _daemon) = start_process_daemon();
    start_generic(state.path(), "ready", Some("auto"), bracketed_cat());
    let _ = explain_until(state.path(), |text| text.contains("ready: yes\n"));

    let before = run_binary(state.path(), &["list"]).expect("list before");
    let _ = run_binary(state.path(), &["explain", "ready"]).expect("explain");
    let after = run_binary(state.path(), &["list"]).expect("list after");
    assert!(before.status.success());
    assert!(after.status.success());
    let before_text = String::from_utf8(before.stdout).unwrap();
    let after_text = String::from_utf8(after.stdout).unwrap();
    let before = common::list_cells(&before_text, "s1");
    let after = common::list_cells(&after_text, "s1");
    for index in [4, 9, 10] {
        assert_eq!(before[index], after[index], "list column {index}");
    }
}
