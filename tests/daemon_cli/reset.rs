use super::*;

fn session_diagnostics(home: &Path, session: &str) -> String {
    let explain = run(home, &["explain", session]);
    let screen = run(home, &["screen", session]);
    format!(
        "explain stdout:\n{}\nexplain stderr:\n{}\nscreen stdout:\n{}\nscreen stderr:\n{}",
        stdout(&explain),
        stderr(&explain),
        stdout(&screen),
        stderr(&screen)
    )
}

fn fake_timeout_composer(dir: &Path) -> std::path::PathBuf {
    let path = dir.join("fake-timeout-composer.py");
    std::fs::write(
        &path,
        r#"import sys
sys.stdout.write("\x1b[?2004h")
sys.stdout.flush()
for raw in sys.stdin.buffer:
    line = raw.decode(errors="replace").replace("\x1b[200~", "").replace("\x1b[201~", "").rstrip("\r\n")
    if line == "/clear":
        print("marker:/clear", flush=True)
    elif line == "/second":
        print("got:/second", flush=True)
        sys.stdout.write("\x1b[?2004l")
        sys.stdout.flush()
"#,
    )
    .expect("write fake timeout composer");
    path
}

#[test]
fn reset_uses_default_clear_sequence() {
    let daemon = StartedDaemon::start();
    let fixture = fake_reset_composer(daemon.dir.path());
    daemon.detach_argv(&[
        "--name",
        "worker",
        "--harness",
        "generic",
        "--",
        "python3",
        "-u",
        fixture.to_str().unwrap(),
    ]);
    wait_for_reset_gate(&daemon.home, "worker");
    let reset = run(&daemon.home, &["reset", "worker"]);
    assert!(
        reset.status.success(),
        "stdout: {}\nstderr: {}",
        stdout(&reset),
        stderr(&reset)
    );
    assert_eq!(stdout(&reset), "reset s1: 1 step\n");
    let screen = screen_contains_until(&daemon.home, &["screen", "worker"], "marker:/clear");
    assert!(screen.status.success(), "stderr: {}", stderr(&screen));
    assert!(stdout(&screen).contains("marker:/clear"));
}

#[test]
fn reset_rejects_a_draft_without_typing() {
    let daemon = StartedDaemon::start();
    let fixture = fake_reset_composer(daemon.dir.path());
    daemon.detach_argv(&[
        "--name",
        "worker",
        "--harness",
        "generic",
        "--",
        "python3",
        "-u",
        fixture.to_str().unwrap(),
    ]);
    let args = vec![
        "--home".to_owned(),
        daemon.home.to_string_lossy().into_owned(),
        "attach".to_owned(),
        "worker".to_owned(),
    ];
    let mut terminal = PtyHarness::spawn(&args, &daemon.home).unwrap();
    terminal
        .wait_for_text("worker", Duration::from_secs(10))
        .unwrap();
    terminal.send(b"draft").unwrap();
    std::thread::sleep(Duration::from_millis(200));
    let reset = run(&daemon.home, &["reset", "worker"]);
    assert!(!reset.status.success());
    assert!(
        stderr(&reset).contains("draft_present"),
        "{}",
        stderr(&reset)
    );
    drop(terminal);
}

#[test]
fn reset_reports_not_ready_exited_and_unknown_sessions() {
    let daemon = StartedDaemon::start();

    daemon.detach_argv(&[
        "--name",
        "not-ready",
        "--harness",
        "generic",
        "--",
        "sleep",
        "30",
    ]);
    daemon.detach_argv(&["--name", "exited", "--harness", "generic", "--", "true"]);
    let reset = run(&daemon.home, &["reset", "not-ready"]);
    assert!(!reset.status.success());
    assert!(stderr(&reset).contains("not_ready"), "{}", stderr(&reset));
    assert!(stderr(&reset).contains("step 1 of 1"), "{}", stderr(&reset));

    let reset = run(&daemon.home, &["reset", "exited"]);
    assert!(!reset.status.success());
    assert!(stderr(&reset).contains("exited"), "{}", stderr(&reset));

    let reset = run(&daemon.home, &["reset", "missing"]);
    assert!(!reset.status.success());
    assert!(
        stderr(&reset).contains("unknown_session"),
        "{}",
        stderr(&reset)
    );
}

#[test]
fn reset_times_out_when_second_step_stays_not_ready() {
    let daemon = StartedDaemon::start_with_info_log();
    let fixture = fake_timeout_composer(daemon.dir.path());
    daemon.detach_argv(&[
        "--name",
        "worker",
        "--harness",
        "generic",
        "--reset",
        "/clear",
        "--reset",
        "/second",
        "--",
        "python3",
        "-u",
        fixture.to_str().unwrap(),
    ]);
    wait_for_reset_gate(&daemon.home, "worker");
    let reset = run(&daemon.home, &["reset", "worker"]);
    assert!(
        !reset.status.success(),
        "stdout: {}\n{}",
        stdout(&reset),
        session_diagnostics(&daemon.home, "worker")
    );
    let message = stderr(&reset);
    assert!(
        message.contains("step_timeout: step 2 of 2 did not become ready"),
        "{message}\n{}",
        session_diagnostics(&daemon.home, "worker")
    );
    assert_reset_attempt_logged(&daemon.home, Some("step_timeout"), "Some((2, 2))");
    let screen = screen_contains_until(&daemon.home, &["screen", "worker"], "marker:/clear");
    assert!(
        screen.status.success(),
        "stderr: {}\n{}",
        stderr(&screen),
        session_diagnostics(&daemon.home, "worker")
    );
    let text = stdout(&screen);
    assert!(
        text.contains("marker:/clear"),
        "{text:?}\n{}",
        session_diagnostics(&daemon.home, "worker")
    );
    assert!(
        text.contains("got:/second"),
        "{text:?}\n{}",
        session_diagnostics(&daemon.home, "worker")
    );
    let retry = run(&daemon.home, &["reset", "worker"]);
    assert!(
        !retry.status.success(),
        "{}",
        session_diagnostics(&daemon.home, "worker")
    );
    assert!(
        !stderr(&retry).contains("busy"),
        "{}\n{}",
        stderr(&retry),
        session_diagnostics(&daemon.home, "worker")
    );
    assert!(
        stderr(&retry).contains("not_ready"),
        "{}\n{}",
        stderr(&retry),
        session_diagnostics(&daemon.home, "worker")
    );
}

#[test]
fn reset_runs_configured_steps_in_order() {
    let daemon = StartedDaemon::start();
    let fixture = fake_reset_composer(daemon.dir.path());
    daemon.detach_argv(&[
        "--name",
        "worker",
        "--harness",
        "generic",
        "--reset",
        "/clear",
        "--reset",
        "/prewalk restart",
        "--",
        "python3",
        "-u",
        fixture.to_str().unwrap(),
    ]);
    wait_for_reset_gate(&daemon.home, "worker");
    let reset = run(&daemon.home, &["reset", "worker"]);
    assert!(
        reset.status.success(),
        "stdout: {}\nstderr: {}\n{}",
        stdout(&reset),
        stderr(&reset),
        session_diagnostics(&daemon.home, "worker")
    );
    assert_eq!(
        stdout(&reset),
        "reset s1: 2 steps\n",
        "{}",
        session_diagnostics(&daemon.home, "worker")
    );
    let screen = screen_contains_until(&daemon.home, &["screen", "worker"], "got:/prewalk restart");
    assert!(
        screen.status.success(),
        "stderr: {}\n{}",
        stderr(&screen),
        session_diagnostics(&daemon.home, "worker")
    );
    let text = stdout(&screen);
    assert!(
        text.contains("marker:/clear"),
        "{text:?}\n{}",
        session_diagnostics(&daemon.home, "worker")
    );
    assert!(
        text.contains("got:/prewalk restart"),
        "{text:?}\n{}",
        session_diagnostics(&daemon.home, "worker")
    );
    assert!(
        text.find("marker:/clear") < text.find("got:/prewalk restart"),
        "{text:?}\n{}",
        session_diagnostics(&daemon.home, "worker")
    );
}

#[test]
fn new_rejects_invalid_reset_configuration() {
    let daemon = StartedDaemon::start();

    let cases = [
        (
            vec![
                "new".to_owned(),
                "--detach".to_owned(),
                "--reset".to_owned(),
                "clear".to_owned(),
                "--".to_owned(),
                "true".to_owned(),
            ],
            "must start with '/'",
        ),
        (
            vec![
                "new".to_owned(),
                "--detach".to_owned(),
                "--reset".to_owned(),
                "/bad\ncommand".to_owned(),
                "--".to_owned(),
                "true".to_owned(),
            ],
            "control characters",
        ),
        (
            vec![
                "new".to_owned(),
                "--detach".to_owned(),
                "--reset".to_owned(),
                format!("/{}", "x".repeat(200)),
                "--".to_owned(),
                "true".to_owned(),
            ],
            "at most 200 bytes",
        ),
        (
            vec![
                "new".to_owned(),
                "--detach".to_owned(),
                "--control-from".to_owned(),
                "Bad_Name".to_owned(),
                "--".to_owned(),
                "true".to_owned(),
            ],
            "invalid name",
        ),
    ];
    for (args, expected) in cases {
        let output = run_owned(&daemon.home, &args);
        assert!(!output.status.success(), "{args:?}");
        assert!(
            stderr(&output).contains(expected),
            "{expected}: {}",
            stderr(&output)
        );
    }

    let mut too_many = vec!["new".to_owned(), "--detach".to_owned()];
    for _ in 0..9 {
        too_many.push("--reset".to_owned());
        too_many.push("/clear".to_owned());
    }
    too_many.extend(["--".to_owned(), "true".to_owned()]);
    let output = run_owned(&daemon.home, &too_many);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("at most 8 steps"));
}

#[test]
fn reset_rejects_a_concurrent_request_as_busy() {
    let daemon = StartedDaemon::start();
    let fixture = fake_reset_composer(daemon.dir.path());
    daemon.detach_argv(&[
        "--name",
        "worker",
        "--harness",
        "generic",
        "--reset",
        "/clear",
        "--reset",
        "/second",
        "--",
        "python3",
        "-u",
        fixture.to_str().unwrap(),
    ]);
    wait_for_reset_gate(&daemon.home, "worker");
    let first = a2amx(&daemon.home, &["reset", "worker"])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn first reset");
    std::thread::sleep(Duration::from_millis(200));
    let second = run(&daemon.home, &["reset", "worker"]);
    assert!(
        !second.status.success(),
        "second reset unexpectedly succeeded"
    );
    assert!(stderr(&second).contains("busy"), "{}", stderr(&second));
    let first = first.wait_with_output().expect("wait first reset");
    assert!(first.status.success(), "stderr: {}", stderr(&first));
    assert_eq!(stdout(&first), "reset s1: 2 steps\n");
}
