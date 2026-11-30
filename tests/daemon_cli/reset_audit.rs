use super::*;

#[test]
fn reset_audit_logs_step_one_of_one_on_gate_rejection() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("state");
    let _cleanup = Cleanup(&home);
    start_daemon_with_info_log(&home);

    // Fixture never enables bracketed paste so the step-1 gate rejects as not_ready.
    let created = run(
        &home,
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

    let reset = run(&home, &["reset", "worker"]);
    assert!(!reset.status.success());
    let message = stderr(&reset);
    assert!(
        message.contains("not_ready: reset gate rejected step 1 of 1: screen not ready"),
        "stderr:\n{message}"
    );

    assert_reset_attempt_logged(&home, None, "Some((1, 1))");
}
