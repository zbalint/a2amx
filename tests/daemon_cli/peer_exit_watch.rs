use super::*;

fn wait_for_list_line(home: &Path, session: &str, state: &str, failure: &str) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while !stdout(&run(home, &["list"]))
        .lines()
        .any(|line| line.contains(session) && line.contains(state))
    {
        assert!(Instant::now() < deadline, "{failure}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn assert_no_peer_exit_message(home: &Path, session: &str) {
    for _ in 0..20 {
        let messages = run(home, &["messages", "--session", session]);
        assert!(
            !stdout(&messages).contains("peer exited: peer"),
            "{}",
            stdout(&messages)
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn watching_session_receives_a_peer_exit_message() {
    let daemon = StartedDaemon::start();

    daemon.detach(
        &[
            "--name",
            "watcher",
            "--harness",
            "generic",
            "--watch",
            "peer",
        ],
        "sleep 30",
    );
    daemon.detach(&["--name", "peer", "--harness", "generic"], "exit 3");

    let messages = screen_contains_until(
        &daemon.home,
        &["messages", "--session", "watcher"],
        "peer exited: peer (code 3)",
    );
    assert!(messages.status.success(), "stderr: {}", stderr(&messages));
    assert!(
        stdout(&messages).contains("a2amx-daemon@"),
        "{}",
        stdout(&messages)
    );
}

#[test]
fn two_watchers_each_receive_one_peer_exit_message() {
    let daemon = StartedDaemon::start();
    for watcher in ["watcher-a", "watcher-b"] {
        daemon.detach(
            &["--name", watcher, "--harness", "generic", "--watch", "peer"],
            "sleep 30",
        );
    }
    daemon.detach(&["--name", "peer", "--harness", "generic"], "exit 7");
    for watcher in ["watcher-a", "watcher-b"] {
        let messages = screen_contains_until(
            &daemon.home,
            &["messages", "--session", watcher],
            "peer exited: peer (code 7)",
        );
        assert!(messages.status.success(), "stderr: {}", stderr(&messages));
        assert_eq!(
            stdout(&messages)
                .lines()
                .filter(|line| line.contains("peer exited: peer (code 7)"))
                .count(),
            1,
            "{}",
            stdout(&messages)
        );
    }
}

#[test]
fn daemon_ended_peer_does_not_trigger_an_exit_message() {
    let daemon = StartedDaemon::start();
    daemon.detach(
        &[
            "--name",
            "watcher",
            "--harness",
            "generic",
            "--watch",
            "peer",
        ],
        "sleep 30",
    );
    daemon.detach_argv(&[
        "--name",
        "peer",
        "--harness",
        "generic",
        "--",
        "sleep",
        "30",
    ]);
    wait_for_list_line(
        &daemon.home,
        "peer",
        "running",
        "peer did not become running",
    );
    let killed = run(&daemon.home, &["kill", "peer", "--yes", "--now"]);
    assert!(killed.status.success(), "stderr: {}", stderr(&killed));
    assert_no_peer_exit_message(&daemon.home, "watcher");
}

#[test]
fn exited_watcher_does_not_receive_a_peer_exit_message() {
    let daemon = StartedDaemon::start();
    daemon.detach(
        &[
            "--name",
            "watcher",
            "--harness",
            "generic",
            "--watch",
            "peer",
        ],
        "exit 0",
    );
    wait_for_list_line(&daemon.home, "watcher", "exited(0)", "watcher did not exit");
    daemon.detach(&["--name", "peer", "--harness", "generic"], "exit 4");
    wait_for_list_line(&daemon.home, "peer", "exited(4)", "peer did not exit");
    assert_no_peer_exit_message(&daemon.home, "watcher");
}

#[test]
fn team_up_forwards_watch_entries() {
    let daemon = StartedDaemon::start();
    let team = daemon.home.join("config/team.toml");
    std::fs::write(
        &team,
        r#"
[[session]]
name = "watcher"
command = ["sh", "-c", "sleep 30"]
watch = ["peer"]

[[session]]
name = "peer"
command = ["sh", "-c", "exit 5"]
"#,
    )
    .unwrap();
    let file = team.to_string_lossy().into_owned();
    let up = run_owned(
        &daemon.home,
        &[
            "team".to_owned(),
            "up".to_owned(),
            "--detach".to_owned(),
            "--file".to_owned(),
            file,
        ],
    );
    assert!(up.status.success(), "stderr: {}", stderr(&up));
    let messages = screen_contains_until(
        &daemon.home,
        &["messages", "--session", "watcher"],
        "peer exited: peer (code 5)",
    );
    assert!(messages.status.success(), "stderr: {}", stderr(&messages));
}

#[test]
fn non_watching_session_stays_silent_when_peer_exits() {
    let daemon = StartedDaemon::start();
    daemon.detach_argv(&[
        "--name",
        "silent",
        "--harness",
        "generic",
        "--",
        "sleep",
        "30",
    ]);
    daemon.detach(&["--name", "peer", "--harness", "generic"], "exit 4");
    wait_for_list_line(&daemon.home, "peer", "exited(4)", "peer did not exit");
    assert_no_peer_exit_message(&daemon.home, "silent");
}

#[test]
fn team_down_peer_does_not_trigger_an_exit_message() {
    let daemon = StartedDaemon::start();
    daemon.detach_argv(&[
        "--name",
        "watcher",
        "--harness",
        "generic",
        "--watch",
        "peer",
        "--",
        "sleep",
        "30",
    ]);
    daemon.detach_argv(&[
        "--name",
        "peer",
        "--harness",
        "generic",
        "--",
        "sleep",
        "30",
    ]);
    wait_for_list_line(
        &daemon.home,
        "peer",
        "running",
        "peer did not become running",
    );
    let down = run(&daemon.home, &["team", "down", "--now", "peer"]);
    assert!(down.status.success(), "stderr: {}", stderr(&down));
    assert_no_peer_exit_message(&daemon.home, "watcher");
}
