use super::*;

fn fake_slow_reset_composer(dir: &Path) -> std::path::PathBuf {
    let path = dir.join("fake-slow-reset-composer.py");
    std::fs::write(
        &path,
        r#"import sys, time
sys.stdout.write("\x1b[?2004hboot-ready\n")
sys.stdout.flush()
for raw in sys.stdin.buffer:
    line = raw.decode(errors="replace").replace("\x1b[200~", "").replace("\x1b[201~", "").rstrip("\r\n")
    if line == "/clear":
        sys.stdout.write("\x1b[?2004l")
        sys.stdout.flush()
        for i in range(40):
            time.sleep(0.5)
            print(f"tick:{i}", flush=True)
        sys.stdout.write("\x1b[?2004h\nreset-done\n")
        sys.stdout.flush()
        time.sleep(18)
        for i in range(4):
            time.sleep(1)
            print(f"work:{i}", flush=True)
        time.sleep(60)
"#,
    )
    .expect("write fake slow reset composer");
    path
}

fn spawn_slow_reset_peer(home: &Path, fixture: &Path) {
    let peer = run_owned(
        home,
        &[
            "new".to_owned(),
            "--detach".to_owned(),
            "--name".to_owned(),
            "p".to_owned(),
            "--harness".to_owned(),
            "generic".to_owned(),
            "--".to_owned(),
            "sh".to_owned(),
            "-c".to_owned(),
            "exec python3 -u \"$1\"".to_owned(),
            "fixture".to_owned(),
            fixture.to_str().unwrap().to_owned(),
        ],
    );
    assert!(peer.status.success(), "stderr: {}", stderr(&peer));
}

fn spawn_activity_watcher(home: &Path) {
    let watcher = run(
        home,
        &[
            "new",
            "--detach",
            "--name",
            "w",
            "--harness",
            "generic",
            "--deliver",
            "auto",
            "--watch",
            "p",
            "--activity-working-after",
            "1s",
            "--activity-idle-after",
            "1s",
            "--",
            "sh",
            "-c",
            "stty -echo; printf '\\033[?2004h'; cat",
        ],
    );
    assert!(watcher.status.success(), "stderr: {}", stderr(&watcher));
}

fn wait_for_watcher_p_working(home: &Path) -> String {
    let deadline = Instant::now() + Duration::from_secs(25);
    loop {
        let watcher_screen = run(home, &["screen", "w"]);
        assert!(
            watcher_screen.status.success(),
            "stderr: {}",
            stderr(&watcher_screen)
        );
        let text = stdout(&watcher_screen);
        if text.contains("- p: working") || Instant::now() >= deadline {
            return text;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

#[test]
fn reset_and_settling_tail_send_no_activity_notice() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("state");
    let _cleanup = Cleanup(&home);
    let fixture = fake_slow_reset_composer(dir.path());
    assert!(run(&home, &["daemon", "start"]).status.success());

    spawn_slow_reset_peer(&home, &fixture);
    let ready_screen = screen_contains_until(&home, &["screen", "p"], "boot-ready");
    assert!(
        stdout(&ready_screen).contains("boot-ready"),
        "positive control failed: {}",
        stdout(&ready_screen)
    );

    // Wait >=12s after `p`'s first draw so `p`'s 10s quiet window expires before `w` starts,
    // then start `w` and let its tracker settle `p` idle silently (same pattern as notice_pins.rs:84).
    std::thread::sleep(Duration::from_secs(12));
    spawn_activity_watcher(&home);
    std::thread::sleep(Duration::from_millis(2_500));

    let reset = run(&home, &["reset", "p"]);
    assert!(
        reset.status.success(),
        "reset failed: stdout={} stderr={}",
        stdout(&reset),
        stderr(&reset)
    );

    let done_screen = screen_contains_until(&home, &["screen", "p"], "reset-done");
    assert!(
        stdout(&done_screen).contains("reset-done"),
        "reset-done missing: {}",
        stdout(&done_screen)
    );

    std::thread::sleep(Duration::from_secs(15));

    let screen_text = wait_for_watcher_p_working(&home);
    let p_lines: Vec<&str> = screen_text
        .lines()
        .filter(|line| line.starts_with("- p:"))
        .collect();
    assert!(
        p_lines.len() == 1 && p_lines[0].starts_with("- p: working"),
        "expected `- p: working` as first and only `- p:` line, got {p_lines:?}\nfull screen:\n{screen_text}"
    );
}
