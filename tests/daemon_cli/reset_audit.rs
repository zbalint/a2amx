use super::*;

#[test]
fn reset_audit_logs_step_one_of_one_on_gate_rejection() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("state");
    let _cleanup = Cleanup(&home);
    let mut started = a2amx(&home, &["daemon", "start"]);
    started.env("RUST_LOG", "info").env("NO_COLOR", "1");
    let started = started.output().unwrap();
    assert!(started.status.success(), "stderr: {}", stderr(&started));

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

    let log = std::fs::read_to_string(home.join("log/daemon.log")).unwrap();
    assert!(
        log.lines().any(
            |line| line.contains("session reset attempt") && line.contains("step=Some((1, 1))")
        ),
        "daemon.log:\n{log}"
    );
}
