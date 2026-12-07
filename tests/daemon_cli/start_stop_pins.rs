use super::*;

#[test]
fn stop_of_an_idle_daemon_needs_no_confirmation() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("state");
    let _cleanup = Cleanup(&home);
    assert!(run(&home, &["daemon", "start"]).status.success());

    let stop = run(&home, &["daemon", "stop"]);

    assert!(stop.status.success(), "stderr: {}", stderr(&stop));
    assert_eq!(stdout(&stop), "stopped\n");
}

#[test]
fn background_refusal_names_the_first_listening_address() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("state");
    let _cleanup = Cleanup(&home);
    let first = run(
        &home,
        &[
            "daemon",
            "start",
            "--listen",
            "127.0.0.1:0",
            "--listen",
            "127.0.0.1:0",
        ],
    );
    assert!(first.status.success(), "stderr: {}", stderr(&first));
    let started = stdout(&first);
    let addresses: Vec<&str> = started.lines().collect();
    assert_eq!(addresses.len(), 2, "stdout: {started}");

    let second = run(&home, &["daemon", "start"]);

    assert_eq!(
        stderr(&second),
        format!(
            "a2amx: a2amx daemon is already running (listening on {})\n",
            addresses[0].strip_prefix("listening on ").unwrap()
        )
    );
}
