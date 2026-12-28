use super::*;

fn start_daemon_with_unready_worker(home: &Path) {
    start_daemon_with_info_log(home, &["--host-name", "host-a"]);

    // Fixture never enables bracketed paste so the step-1 gate rejects as not_ready.
    let created = run(
        home,
        &[
            "new",
            "--detach",
            "--name",
            "worker",
            "--harness",
            "generic",
            "--no-channel",
            "--",
            "sh",
            "-c",
            "exec cat >/dev/null",
        ],
    );
    assert!(created.status.success(), "stderr: {}", stderr(&created));
}

#[test]
fn reset_audit_logs_step_one_of_one_on_gate_rejection() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("state");
    let _cleanup = Cleanup(&home);
    start_daemon_with_unready_worker(&home);

    let reset = run(&home, &["reset", "worker"]);
    assert!(!reset.status.success());
    let message = stderr(&reset);
    assert!(
        message.contains("not_ready: reset gate rejected step 1 of 1: screen not ready"),
        "stderr:\n{message}"
    );

    assert_reset_attempt_logged(&home, None, "Some((1, 1))");
}

#[test]
fn reset_audit_names_the_sender_and_the_target() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("state");
    let _cleanup = Cleanup(&home);
    start_daemon_with_unready_worker(&home);

    let reset = run(&home, &["reset", "worker"]);
    assert!(!reset.status.success());

    let log = std::fs::read_to_string(home.join("log/daemon.log")).unwrap();
    assert!(
        log.lines().any(|line| line.contains(
            "session reset attempt sender=\"admin\" target=\"worker@host-a\" outcome=\"not_ready\" step=Some((1, 1))"
        )),
        "daemon.log:\n{log}"
    );
}

#[tokio::test]
async fn reset_audit_names_an_unknown_reference_as_it_was_given() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("state");
    let _cleanup = Cleanup(&home);
    start_daemon_with_info_log(&home, &["--host-name", "host-a"]);

    let mut admin = a2amx::client::Client::connect(&home).await.unwrap();
    assert!(admin.reset("nobody").await.is_err());

    let log = std::fs::read_to_string(home.join("log/daemon.log")).unwrap();
    assert!(
        log.lines().any(|line| line.contains(
            "session reset attempt sender=\"admin\" target=\"nobody\" outcome=\"unknown_session\" step=None"
        )),
        "daemon.log:\n{log}"
    );
}

#[test]
fn reset_audit_logs_the_step_of_a_session_that_exits() {
    let daemon = StartedDaemon::new_root();
    start_daemon_with_info_log(&daemon.home, &["--host-name", "host-a"]);
    daemon.detach(
        &["--name", "worker", "--harness", "generic", "--no-channel"],
        r"printf '\033[?2004hREADY\n'; IFS= read -r _",
    );
    screen_contains_until(&daemon.home, &["screen", "worker"], "READY");

    let reset = run(&daemon.home, &["reset", "worker"]);
    assert!(!reset.status.success());
    let message = stderr(&reset);
    assert!(
        message.contains("exited: session exited during step 1 of 1"),
        "stderr:\n{message}"
    );

    assert_reset_attempt_logged(&daemon.home, Some("exited"), "Some((1, 1))");
}
