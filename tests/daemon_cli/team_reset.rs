use super::*;

fn composer_session(name: &str, fixture: &Path) -> String {
    format!(
        "[[session]]\nname = \"{name}\"\ncommand = [\"python3\", \"-u\", \"{}\"]\n",
        fixture.display()
    )
}

fn team_up(daemon: &StartedDaemon, toml: &str) -> String {
    let file = daemon.home.join("config/team.toml");
    std::fs::write(&file, toml).unwrap();
    let file_arg = file.to_string_lossy().into_owned();
    let started = run(
        &daemon.home,
        &["team", "up", "--detach", "--file", &file_arg],
    );
    assert!(started.status.success(), "stderr: {}", stderr(&started));
    file_arg
}

#[test]
fn team_reset_file_resets_sessions_in_file_order() {
    let daemon = StartedDaemon::start();
    let fixture = fake_reset_composer(daemon.dir.path());
    let file = team_up(
        &daemon,
        &format!(
            "{}{}",
            composer_session("alpha", &fixture),
            composer_session("beta", &fixture)
        ),
    );

    wait_for_reset_gate(&daemon.home, "config-alpha");
    wait_for_reset_gate(&daemon.home, "config-beta");
    let reset = run(
        &daemon.home,
        &["team", "reset", "--file", file.as_str(), "--yes"],
    );
    assert!(
        reset.status.success(),
        "stdout: {}\nstderr: {}",
        stdout(&reset),
        stderr(&reset)
    );
    assert_eq!(
        stdout(&reset),
        "reset config-alpha s1: 1 step\nreset config-beta s2: 1 step\n"
    );
    for name in ["config-alpha", "config-beta"] {
        let screen = screen_contains_until(&daemon.home, &["screen", name], "marker:/clear");
        assert!(screen.status.success(), "stderr: {}", stderr(&screen));
    }
}

#[test]
fn team_reset_reports_missing_and_exited_before_resetting_ready() {
    let daemon = StartedDaemon::start();
    let fixture = fake_reset_composer(daemon.dir.path());
    let file = daemon.home.join("config/team.toml");
    std::fs::write(
        &file,
        format!(
            "team = \"config\"\n[[session]]\nname = \"missing\"\ncommand = [\"{}\"]\n\
             [[session]]\nname = \"exited\"\ncommand = [\"true\"]\n\
             [[session]]\nname = \"ready\"\ncommand = [\"{}\"]\n",
            fixture.display(),
            fixture.display()
        ),
    )
    .unwrap();
    let start_file = daemon.home.join("config/start.toml");
    std::fs::write(
        &start_file,
        format!(
            "team = \"config\"\n[[session]]\nname = \"exited\"\ncommand = [\"true\"]\n\
             [[session]]\nname = \"ready\"\ncommand = [\"python3\", \"-u\", \"{}\"]\n",
            fixture.display()
        ),
    )
    .unwrap();
    let start_file_arg = start_file.to_str().unwrap();
    let started = run(
        &daemon.home,
        &["team", "up", "--detach", "--file", start_file_arg],
    );
    assert!(started.status.success(), "stderr: {}", stderr(&started));
    let file_arg = file.to_str().unwrap();
    wait_for_reset_gate(&daemon.home, "config-ready");
    let reset = run(
        &daemon.home,
        &["team", "reset", "--file", file_arg, "--yes"],
    );

    assert!(
        reset.status.success(),
        "stdout: {}\nstderr: {}",
        stdout(&reset),
        stderr(&reset)
    );
    assert_eq!(
        stdout(&reset),
        "no session config-missing\nskipped config-exited s1 (exited)\nreset config-ready s2: 1 step\n"
    );
}

#[test]
fn team_reset_continues_after_a_not_ready_session_and_fails() {
    let daemon = StartedDaemon::start();
    let fixture = fake_reset_composer(daemon.dir.path());
    let file = team_up(
        &daemon,
        &format!(
            "{}[[session]]\nname = \"not-ready\"\ncommand = [\"sleep\", \"30\"]\n{}",
            composer_session("first", &fixture),
            composer_session("last", &fixture)
        ),
    );
    wait_for_reset_gate(&daemon.home, "config-first");
    wait_for_reset_gate(&daemon.home, "config-last");
    let reset = run(
        &daemon.home,
        &["team", "reset", "--file", file.as_str(), "--yes"],
    );

    assert!(!reset.status.success(), "stdout: {}", stdout(&reset));
    assert_eq!(
        stderr(&reset),
        "failed config-not-ready: not_ready: reset gate rejected step 1 of 1: screen not ready\na2amx: one or more team sessions could not be reset\n"
    );
    assert_eq!(
        stdout(&reset),
        "reset config-first s1: 1 step\nreset config-last s3: 1 step\n"
    );
}

#[test]
fn team_reset_except_leaves_the_named_session_untouched() {
    let daemon = StartedDaemon::start();
    let fixture = fake_reset_composer(daemon.dir.path());
    let file = team_up(
        &daemon,
        &format!(
            "{}{}",
            composer_session("keep", &fixture),
            composer_session("reset", &fixture)
        ),
    );
    wait_for_reset_gate(&daemon.home, "config-reset");
    let reset = run(
        &daemon.home,
        &[
            "team",
            "reset",
            "--file",
            file.as_str(),
            "--except",
            "config-keep",
            "--except",
            "not-selected",
            "--yes",
        ],
    );

    assert!(reset.status.success(), "stderr: {}", stderr(&reset));
    assert_eq!(stdout(&reset), "reset config-reset s2: 1 step\n");
    let keep_screen = run(&daemon.home, &["screen", "config-keep"]);
    assert!(
        keep_screen.status.success(),
        "stderr: {}",
        stderr(&keep_screen)
    );
    assert!(!stdout(&keep_screen).contains("marker:/clear"));
}

#[test]
fn team_reset_requires_yes_for_nonterminal_invocation() {
    let daemon = StartedDaemon::start();
    let fixture = fake_reset_composer(daemon.dir.path());
    let file = team_up(
        &daemon,
        &format!(
            "{}{}",
            composer_session("alpha", &fixture),
            composer_session("beta", &fixture)
        ),
    );
    let reset = run(&daemon.home, &["team", "reset", "--file", file.as_str()]);

    assert!(!reset.status.success());
    assert_eq!(stdout(&reset), "config-alpha s1\nconfig-beta s2\n");
    assert_eq!(
        stderr(&reset),
        "a2amx: refusing to reset: 2 running session(s); pass --yes to reset them\n"
    );
    for name in ["config-alpha", "config-beta"] {
        let screen = run(&daemon.home, &["screen", name]);
        assert!(screen.status.success(), "stderr: {}", stderr(&screen));
        assert!(!stdout(&screen).contains("marker:/clear"));
    }
}

#[test]
fn team_reset_accepts_explicit_names_and_rejects_file_name_mix() {
    let daemon = StartedDaemon::start();
    let fixture = fake_reset_composer(daemon.dir.path());
    for name in ["alpha", "beta"] {
        daemon.detach_argv(&[
            "--name",
            name,
            "--harness",
            "generic",
            "--",
            "python3",
            "-u",
            fixture.to_str().unwrap(),
        ]);
    }

    wait_for_reset_gate(&daemon.home, "alpha");
    wait_for_reset_gate(&daemon.home, "beta");
    let reset = run(&daemon.home, &["team", "reset", "alpha", "beta", "--yes"]);
    assert!(
        reset.status.success(),
        "stdout: {}\nstderr: {}",
        stdout(&reset),
        stderr(&reset)
    );
    assert_eq!(
        stdout(&reset),
        "reset alpha s1: 1 step\nreset beta s2: 1 step\n"
    );

    let file = daemon.home.join("config/team.toml");
    std::fs::write(
        &file,
        "[[session]]\nname = \"alpha\"\ncommand = [\"cat\"]\n",
    )
    .unwrap();
    let mixed = run(
        &daemon.home,
        &[
            "team",
            "reset",
            "--file",
            file.to_str().unwrap(),
            "alpha",
            "--yes",
        ],
    );
    assert!(!mixed.status.success());
    assert!(
        stderr(&mixed).contains("cannot be used with"),
        "{}",
        stderr(&mixed)
    );
}

#[test]
fn team_reset_characterizes_attached_skip_and_preview() {
    let daemon = StartedDaemon::start();
    let fixture = fake_reset_composer(daemon.dir.path());
    let file = team_up(
        &daemon,
        &format!("team = \"cfg\"\n{}", composer_session("alpha", &fixture)),
    );

    // Attach to cfg-alpha in a PTY so it is marked attached.
    let mut attached_pty = PtyHarness::spawn(
        &[
            "--home".to_string(),
            daemon.home.to_str().unwrap().to_string(),
            "attach".to_string(),
            "cfg-alpha".to_string(),
        ],
        daemon.dir.path(),
    )
    .unwrap();
    let wait = Duration::from_secs(30);
    attached_pty.wait_for_text("[s1]", wait).ok();

    // Without --include-attached, cfg-alpha is skipped with exact line.
    let skipped = run(
        &daemon.home,
        &["team", "reset", "--file", file.as_str(), "--yes"],
    );
    assert!(skipped.status.success());
    assert_eq!(
        stdout(&skipped),
        "skipped cfg-alpha s1 (attached; use --include-attached or name it)\n"
    );

    // Non-terminal with --include-attached prints preview with ` (attached)` before refusing.
    let nonterm = run(
        &daemon.home,
        &[
            "team",
            "reset",
            "--file",
            file.as_str(),
            "--include-attached",
        ],
    );
    assert!(!nonterm.status.success());
    assert_eq!(stdout(&nonterm), "cfg-alpha s1 (attached)\n");
    assert_eq!(
        stderr(&nonterm),
        "a2amx: refusing to reset: 1 running session(s); pass --yes to reset them\n"
    );

    attached_pty.send(&[2, b'd']).unwrap();
    let _ = attached_pty.wait_exit(wait);
}

#[test]
fn team_reset_answering_no_prints_not_reset_and_exits_zero() {
    let daemon = StartedDaemon::start();
    let fixture = fake_reset_composer(daemon.dir.path());
    let file = team_up(
        &daemon,
        &format!("team = \"cfg\"\n{}", composer_session("alpha", &fixture)),
    );

    let wait = Duration::from_secs(30);
    let mut pty = PtyHarness::spawn(
        &[
            "--home".to_string(),
            daemon.home.to_str().unwrap().to_string(),
            "team".to_string(),
            "reset".to_string(),
            "--file".to_string(),
            file,
        ],
        daemon.dir.path(),
    )
    .unwrap();
    pty.wait_for_text(
        "Reset 1 session(s)? This clears their conversations. [y/N]",
        wait,
    )
    .unwrap();
    pty.send(b"n\r").unwrap();
    pty.wait_for_text("not reset", wait).unwrap();
    let screen = pty.screen_text();
    assert!(
        screen.lines().any(|line| line.trim() == "not reset"),
        "{screen}"
    );
    assert_eq!(pty.wait_exit(wait).unwrap(), 0);
}

#[test]
fn team_reset_exited_only_skips_confirmation_without_yes() {
    let daemon = StartedDaemon::start();
    let file = team_up(
        &daemon,
        "[[session]]\nname = \"alpha\"\ncommand = [\"true\"]\n",
    );

    let mut waited = 0;
    loop {
        let status = run(&daemon.home, &["team", "status", "--file", file.as_str()]);
        if stdout(&status).contains("exited") {
            break;
        }
        assert!(waited < 50);
        waited += 1;
        std::thread::sleep(Duration::from_millis(50));
    }

    let reset = run(&daemon.home, &["team", "reset", "--file", file.as_str()]);
    assert!(reset.status.success(), "stderr: {}", stderr(&reset));
    assert_eq!(stdout(&reset), "skipped config-alpha s1 (exited)\n");
    assert_eq!(stderr(&reset), "");
}
