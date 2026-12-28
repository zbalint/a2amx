use super::*;

#[test]
fn idle_watcher_receives_heartbeat_for_busy_peer() {
    let daemon = StartedDaemon::start();
    daemon.detach(
        &[
            "--name",
            "arch",
            "--harness",
            "generic",
            "--watch",
            "dev",
            "--heartbeat",
            "2s",
        ],
        "printf '\\033[?2004h'; sleep 60",
    );
    daemon.detach(
        &["--name", "dev", "--harness", "generic"],
        "printf '\\033[?2004h'; while :; do printf 'peer output\\n'; sleep 1; done",
    );
    let messages = screen_contains_until(
        &daemon.home,
        &["messages", "--session", "arch"],
        "heartbeat",
    );
    assert!(messages.status.success(), "stderr: {}", stderr(&messages));
    assert!(
        stdout(&messages).contains("a2amx-daemon@"),
        "{}",
        stdout(&messages)
    );
}

#[test]
fn heartbeat_names_the_configured_interval() {
    let daemon = StartedDaemon::start();
    daemon.detach(
        &["--name", "dev", "--harness", "generic"],
        "printf '\\033[?2004h'; while :; do printf 'peer output\\n'; sleep 1; done",
    );
    daemon.detach(
        &[
            "--name",
            "arch",
            "--harness",
            "generic",
            "--deliver",
            "auto",
            "--watch",
            "dev",
            "--heartbeat",
            "2s",
        ],
        "stty -echo; printf '\\033[?2004h'; cat",
    );
    let expected = "Heartbeat: you have been idle for 2s.";
    let screen = screen_contains_until(&daemon.home, &["screen", "arch"], expected);
    assert!(screen.status.success(), "stderr: {}", stderr(&screen));
    assert!(stdout(&screen).contains(expected), "{}", stdout(&screen));
}

#[test]
fn idle_watcher_skips_heartbeat_for_ready_peer() {
    let daemon = StartedDaemon::start();
    daemon.detach(
        &["--name", "dev", "--harness", "generic"],
        "printf '\\033[?2004h'; sleep 60",
    );
    std::thread::sleep(Duration::from_millis(10_500));
    daemon.detach(
        &[
            "--name",
            "arch",
            "--harness",
            "generic",
            "--watch",
            "dev",
            "--heartbeat",
            "2s",
        ],
        "printf '\\033[?2004h'; sleep 60",
    );
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        let messages = run(&daemon.home, &["messages", "--session", "arch"]);
        assert!(
            !stdout(&messages).contains("heartbeat"),
            "{}",
            stdout(&messages)
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[tokio::test]
async fn idle_watcher_receives_heartbeat_for_queued_idle_peer() {
    use a2amx::client::Client;
    use a2amx::harness::{Deliver, Harness};
    use a2amx::wire::{Request, Response};

    let daemon = StartedDaemon::start();
    daemon.detach(
        &["--name", "dev", "--harness", "generic", "--deliver", "hold"],
        "printf '\\033[?2004h'; sleep 60",
    );
    tokio::time::sleep(Duration::from_millis(10_500)).await;
    let mut admin = Client::connect(&daemon.home).await.unwrap();
    let (_, token, address) = common::new_agent(
        &mut admin,
        &daemon.home,
        Some("sender"),
        Harness::Generic,
        Deliver::Hold,
    )
    .await;
    let mut sender = Client::connect_addr(address, &token).await.unwrap();
    assert!(matches!(
        sender
            .request(Request::SendMessage {
                to: "dev".into(),
                subject: "Queued work".into(),
                message: "Review this when ready.".into(),
            })
            .await
            .unwrap(),
        Response::Accepted { .. }
    ));
    let queued = run(
        &daemon.home,
        &["messages", "--session", "dev", "--state", "pending"],
    );
    assert!(queued.status.success(), "stderr: {}", stderr(&queued));
    assert!(
        stdout(&queued).contains("Queued work"),
        "{}",
        stdout(&queued)
    );
    daemon.detach(
        &[
            "--name",
            "arch",
            "--harness",
            "generic",
            "--watch",
            "dev",
            "--heartbeat",
            "2s",
        ],
        "printf '\\033[?2004h'; sleep 60",
    );
    let messages = screen_contains_until(
        &daemon.home,
        &["messages", "--session", "arch"],
        "heartbeat",
    );
    assert!(messages.status.success(), "stderr: {}", stderr(&messages));
    assert!(
        stdout(&messages).contains("a2amx-daemon@"),
        "{}",
        stdout(&messages)
    );
}

#[test]
fn held_delivery_keeps_at_most_one_heartbeat_open() {
    let daemon = StartedDaemon::start();
    daemon.detach(
        &[
            "--name",
            "arch",
            "--harness",
            "generic",
            "--deliver",
            "hold",
            "--watch",
            "dev",
            "--heartbeat",
            "2s",
        ],
        "printf '\\033[?2004h'; sleep 60",
    );
    daemon.detach(&["--name", "dev", "--harness", "generic"], "sleep 60");
    let messages = screen_contains_until(
        &daemon.home,
        &["messages", "--session", "arch"],
        "heartbeat",
    );
    assert!(messages.status.success(), "stderr: {}", stderr(&messages));
    assert_one_open_message(&daemon.home, "arch", |line| line.contains("heartbeat"));
}

#[test]
fn new_heartbeat_validates_interval_and_requires_watch() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("state");
    let missing_watch = rejected_new_stderr(&home, &["--heartbeat", "30m"]);
    assert!(
        missing_watch.contains("heartbeat needs a non-empty watch"),
        "{missing_watch}"
    );
    for value in ["0s", "25h"] {
        let invalid = rejected_new_stderr(&home, &["--heartbeat", value, "--watch", "dev"]);
        assert!(invalid.contains("invalid heartbeat"), "{value}: {invalid}");
    }
}

#[test]
fn not_ready_watcher_does_not_receive_heartbeat() {
    let daemon = StartedDaemon::start();
    daemon.detach(
        &[
            "--name",
            "arch",
            "--harness",
            "generic",
            "--watch",
            "dev",
            "--heartbeat",
            "2s",
        ],
        "sleep 60",
    );
    daemon.detach(&["--name", "dev", "--harness", "generic"], "sleep 60");
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        let messages = run(&daemon.home, &["messages", "--session", "arch"]);
        assert!(
            !stdout(&messages).contains("heartbeat"),
            "{}",
            stdout(&messages)
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}
