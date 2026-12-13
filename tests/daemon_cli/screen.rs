use super::*;

#[track_caller]
fn assert_screen(home: &Path, args: &[&str], expected: &str) {
    let deadline = Instant::now() + Duration::from_secs(10);
    let output = loop {
        let output = run(home, args);
        if !output.status.success() || stdout(&output) == expected || Instant::now() >= deadline {
            break output;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(stdout(&output), expected);
}

/// An executable named `claude` that only sleeps, so no real harness starts.
fn fake_claude(dir: &Path) -> std::path::PathBuf {
    let path = dir.join("claude");
    std::fs::write(&path, "#!/bin/sh\nexec sleep 30\n").unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[test]
fn harness_is_inferred_from_the_command() {
    let fixture = StartedDaemon::start();
    let claude = fake_claude(fixture.dir.path());

    let created = run(
        &fixture.home,
        &["new", "--detach", "--", claude.to_str().unwrap()],
    );

    assert!(created.status.success(), "stderr: {}", stderr(&created));
    assert!(stdout(&run(&fixture.home, &["list", "--details"])).contains("--mcp-config"));
}
#[test]
fn explicit_generic_harness_wins_over_inference() {
    let fixture = StartedDaemon::start();
    let claude = fake_claude(fixture.dir.path());

    let created = run(
        &fixture.home,
        &[
            "new",
            "--detach",
            "--harness",
            "generic",
            "--",
            claude.to_str().unwrap(),
        ],
    );

    assert!(created.status.success(), "stderr: {}", stderr(&created));
    assert!(!stdout(&run(&fixture.home, &["list", "--details"])).contains("--mcp-config"));
}

#[test]
fn screen_prints_trimmed_visible_rows() {
    let fixture = StartedDaemon::start();
    fixture.detach(
        &["--harness", "generic"],
        "printf 'first  \\n\\nthird   \\n\\n'; sleep 30",
    );

    assert_screen(&fixture.home, &["screen", "s1"], "first\n\nthird\n");
}

#[test]
fn screen_resolves_session_name() {
    let fixture = StartedDaemon::start();
    fixture.detach(
        &["--name", "worker", "--harness", "generic"],
        "printf 'named\\n'; sleep 30",
    );

    assert_screen(&fixture.home, &["screen", "worker"], "named\n");
}

#[test]
fn screen_rows_keeps_only_the_last_lines() {
    let fixture = StartedDaemon::start();
    fixture.detach(
        &["--harness", "generic"],
        "printf 'one\\ntwo\\nthree\\n'; sleep 30",
    );

    assert_screen(
        &fixture.home,
        &["screen", "s1", "--rows", "2"],
        "two\nthree\n",
    );
}

#[test]
fn screen_reads_the_active_alternate_screen() {
    let fixture = StartedDaemon::start();
    fixture.detach(
        &["--harness", "generic"],
        "printf '\\033[?1049hALT\\n'; sleep 30",
    );

    assert_screen(&fixture.home, &["screen", "s1"], "ALT\n");
}

#[test]
fn screen_does_not_resize_or_detach_an_attached_session() {
    let fixture = StartedDaemon::start();
    fixture.detach(&["--harness", "generic"], "printf 'attached\\n'; sleep 30");

    let attach_args = vec!["attach".to_owned(), "s1".to_owned()];
    let mut attached = common::pty::PtyHarness::spawn(&attach_args, &fixture.home).unwrap();
    attached
        .wait_for_text("attached", Duration::from_secs(10))
        .unwrap();
    let before = stdout(&run(&fixture.home, &["list"]));
    let before_cells = common::list_cells(&before, "s1");
    let before_size = before_cells[12].to_owned();

    assert_screen(&fixture.home, &["screen", "s1"], "attached\n");

    let after = stdout(&run(&fixture.home, &["list"]));
    let after_cells = common::list_cells(&after, "s1");
    assert_eq!(after_cells[8], "yes");
    assert_eq!(after_cells[12], before_size);
}

#[test]
fn screen_unknown_session_matches_kill_error() {
    let fixture = StartedDaemon::start();

    let kill = run(&fixture.home, &["kill", "missing"]);
    let screen = run(&fixture.home, &["screen", "missing"]);
    assert!(!kill.status.success());
    assert!(!screen.status.success());
    assert_eq!(stderr(&screen), stderr(&kill));
}

#[test]
fn screen_reads_the_last_screen_after_exit() {
    let fixture = StartedDaemon::start();
    fixture.detach(&["--harness", "generic"], "printf 'exited\\n'; exit 7");

    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let listed = stdout(&run(&fixture.home, &["list"]));
        if listed
            .lines()
            .find(|line| line.starts_with("s1 "))
            .is_some_and(|line| {
                line.split_whitespace()
                    .nth(4)
                    .is_some_and(|state| state.starts_with("exited("))
            })
        {
            break;
        }
        assert!(Instant::now() < deadline, "session did not exit: {listed}");
        std::thread::sleep(Duration::from_millis(20));
    }

    assert_screen(&fixture.home, &["screen", "s1"], "exited\n");
}

#[test]
fn screen_wide_character_is_not_duplicated() {
    let fixture = StartedDaemon::start();
    fixture.detach(&["--harness", "generic"], "printf 'A界B\\n'; sleep 30");

    assert_screen(&fixture.home, &["screen", "s1"], "A界B\n");
}
