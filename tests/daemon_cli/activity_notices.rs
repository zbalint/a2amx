use super::*;

const IDLE_A: &str = "- a: idle (was working";
const IDLE_P: &str = "- p: idle (was working";
const WORKING_A: &str = "- a: working (was idle";
const WORKING_P: &str = "- p: working (was idle";

fn activity_notices(screen_text: &str) -> Vec<&str> {
    screen_text.split("peer activity:").skip(1).collect()
}

/// Starts watcher `w` (generic harness, auto delivery) that watches `watch` and reports activity after `working_after` and `idle_after`.
fn detach_activity_watcher(
    daemon: &StartedDaemon,
    watch: &[&str],
    working_after: Duration,
    idle_after: Duration,
) {
    let working = format!("{}s", working_after.as_secs());
    let idle = format!("{}s", idle_after.as_secs());
    let mut flags = vec!["--name", "w", "--harness", "generic", "--deliver", "auto"];
    for peer in watch {
        flags.extend_from_slice(&["--watch", peer]);
    }
    flags.extend_from_slice(&[
        "--activity-working-after",
        &working,
        "--activity-idle-after",
        &idle,
    ]);
    daemon.detach(&flags, "stty -echo; printf '\\033[?2004h'; cat");
}

/// Asserts each of the four transition lines occurs once, idle before working per peer, a before p inside one notice, and `third` never.
fn assert_peer_transitions_once_in_order(text: &str) {
    let needles = [IDLE_A, IDLE_P, WORKING_A, WORKING_P];
    let messages = activity_notices(text);
    for needle in needles {
        assert_eq!(
            messages
                .iter()
                .map(|message| message.matches(needle).count())
                .sum::<usize>(),
            1,
            "{text}"
        );
    }
    let message_text = messages.join("peer activity:");
    let idle_a_position = message_text.find(IDLE_A).expect(text);
    let idle_p_position = message_text.find(IDLE_P).expect(text);
    let working_a_position = message_text.find(WORKING_A).expect(text);
    let working_p_position = message_text.find(WORKING_P).expect(text);
    assert!(idle_a_position < working_a_position, "{text}");
    assert!(idle_p_position < working_p_position, "{text}");
    for message in &messages {
        if let (Some(a), Some(p)) = (message.find("- a: idle"), message.find("- p: idle")) {
            assert!(a < p, "{message}");
        }
        if let (Some(a), Some(p)) = (message.find("- a: working"), message.find("- p: working")) {
            assert!(a < p, "{message}");
        }
    }
    assert!(!text.contains("third:"), "{text}");
}

const CLAUDE_FIXTURE_SCRIPT: &str = r#"import os, sys, time

delay = int(sys.argv[1])
active = sys.argv[2] == "active"
time.sleep(delay)
cols = os.get_terminal_size(0).columns
sys.stdout.write(
    "\x1b[?2004h\x1b[?25h\x1b[2J\x1b[1;1Hfixture-ready"
    + "\x1b[3;1H" + "─" * cols
    + "\x1b[5;1H" + "─" * cols
    + "\x1b[4;1H❯\u00a0"
)
sys.stdout.flush()
if active:
    for _ in range(18):
        time.sleep(1)
        sys.stdout.write("\x1b7\x1b[1;20Hx\x1b8")
        sys.stdout.flush()
time.sleep(60)
"#;

#[test]
fn activity_notices_report_peer_transitions_once_in_order() {
    let daemon = StartedDaemon::start();
    detach_activity_watcher(
        &daemon,
        &["p", "a"],
        Duration::from_secs(1),
        Duration::from_secs(1),
    );
    daemon.detach(
        &["--name", "p", "--harness", "generic"],
        "printf '\\033[?2004h'; sleep 15; while :; do printf x; sleep 1; done",
    );
    daemon.detach(
        &["--name", "a", "--harness", "generic"],
        "printf '\\033[?2004h'; sleep 15; while :; do printf x; sleep 1; done",
    );
    daemon.detach(
        &["--name", "third", "--harness", "generic"],
        "printf '\\033[?2004h'; sleep 30",
    );
    let needles = [IDLE_A, IDLE_P, WORKING_A, WORKING_P];
    let messages = poll_until(
        &daemon.home,
        &["screen", "w"],
        Duration::from_secs(30),
        |text| {
            let complete_messages = activity_notices(text);
            needles.iter().all(|needle| {
                complete_messages
                    .iter()
                    .any(|message| message.contains(needle))
            })
        },
    );
    assert!(messages.status.success(), "stderr: {}", stderr(&messages));
    assert_peer_transitions_once_in_order(&stdout(&messages));
}

#[test]
fn starting_peers_send_no_activity_notice_until_they_work() {
    let daemon = StartedDaemon::start();
    detach_activity_watcher(
        &daemon,
        &["a", "b"],
        Duration::from_secs(15),
        Duration::from_secs(1),
    );

    let script = daemon.dir.path().join("claude-fixture.py");
    std::fs::write(&script, CLAUDE_FIXTURE_SCRIPT).unwrap();
    let script = script.to_str().unwrap();

    for (name, delay, mode) in [("a", "10", "quiet"), ("b", "3", "active")] {
        let peer = run(
            &daemon.home,
            &[
                "new",
                "--detach",
                "--name",
                name,
                "--harness",
                "claude",
                "--no-channel",
                "--",
                "sh",
                "-c",
                "exec python3 -u \"$1\" \"$2\" \"$3\"",
                "fixture",
                script,
                delay,
                mode,
            ],
        );
        assert!(peer.status.success(), "{name}: stderr: {}", stderr(&peer));
    }

    let screen = poll_until(
        &daemon.home,
        &["screen", "w"],
        Duration::from_secs(60),
        |text| {
            activity_notices(text)
                .into_iter()
                .any(|notice| notice.contains("- b: idle (was working"))
        },
    );
    assert!(screen.status.success(), "stderr: {}", stderr(&screen));
    let text = stdout(&screen);
    assert!(text.contains("- b: idle (was working"), "{text}");
    assert!(!text.contains("- a:"), "{text}");
    assert!(!text.contains("- b: working (was idle"), "{text}");
    let peer_screen = run(&daemon.home, &["screen", "a"]);
    assert!(
        peer_screen.status.success(),
        "stderr: {}",
        stderr(&peer_screen)
    );
    assert!(
        stdout(&peer_screen).contains("fixture-ready"),
        "{}",
        stdout(&peer_screen)
    );
}

#[test]
fn held_activity_delivery_keeps_at_most_one_open_message() {
    let daemon = StartedDaemon::start();
    daemon.detach(
        &[
            "--name",
            "w",
            "--harness",
            "generic",
            "--deliver",
            "hold",
            "--watch",
            "p",
            "--activity-working-after",
            "1s",
            "--activity-idle-after",
            "1s",
        ],
        "printf '\\033[?2004h'; sleep 60",
    );
    daemon.detach(
        &["--name", "p", "--harness", "generic"],
        "printf '\\033[?2004h'; sleep 2; for i in 1 2 3; do printf x; sleep 1; done; sleep 13; printf x; sleep 60",
    );
    let messages = poll_until(
        &daemon.home,
        &["messages", "--session", "w"],
        Duration::from_secs(30),
        |text| text.contains("activity"),
    );
    assert!(messages.status.success(), "stderr: {}", stderr(&messages));
    assert_one_open_message(&daemon.home, "w", |line| {
        line.trim_end().ends_with("activity")
    });
}

#[test]
fn new_activity_validates_interval_and_requires_watch() {
    let daemon = StartedDaemon::start();
    let missing_watch = rejected_new_stderr(&daemon.home, &["--activity-working-after", "2m"]);
    assert!(
        missing_watch.contains("activity needs a non-empty watch"),
        "{missing_watch}"
    );
    for value in ["0s", "25h"] {
        let invalid = rejected_new_stderr(
            &daemon.home,
            &["--activity-idle-after", value, "--watch", "dev"],
        );
        assert!(
            invalid.contains("invalid activity idle_after"),
            "{value}: {invalid}"
        );
    }
}

#[tokio::test]
async fn daemon_new_session_activity_validation_rejects_invalid_requests() {
    use a2amx::harness::Harness;
    use a2amx::wire::{ActivityWatch, NewSession, Request, Response};

    let (dir, daemon) = common::start_daemon().await;
    let mut client = a2amx::client::Client::connect(dir.path()).await.unwrap();
    let cases = [
        (
            "invalid-none",
            vec!["peer".to_owned()],
            ActivityWatch {
                working_after: None,
                idle_after: None,
            },
            "session invalid-none: activity needs at least one duration",
        ),
        (
            "invalid-range",
            vec!["peer".to_owned()],
            ActivityWatch {
                working_after: Some(86_401),
                idle_after: None,
            },
            "session invalid-range: invalid activity working_after \"86401s\": expected a number followed by s, m or h, from 1s to 24h",
        ),
        (
            "invalid-watch",
            Vec::new(),
            ActivityWatch {
                working_after: Some(1),
                idle_after: None,
            },
            "session invalid-watch: activity needs a non-empty watch",
        ),
    ];
    for (name, watch, activity, expected) in cases {
        let response = client
            .request(Request::NewSession(NewSession {
                argv: vec!["sleep".into(), "1".into()],
                cols: 40,
                rows: 5,
                cwd: None,
                env: Vec::new(),
                reset: Vec::new(),
                control_from: Vec::new(),
                watch,
                activity: Some(activity),
                heartbeat: None,
                name: Some(name.into()),
                harness: Harness::Generic,
                deliver: None,
                team: None,
                role: None,
                remote: None,
            }))
            .await
            .unwrap();
        assert_eq!(
            response,
            Response::Error {
                message: expected.into(),
            }
        );
        let sessions = client.request(Request::List).await.unwrap();
        assert_eq!(
            sessions,
            Response::Sessions {
                sessions: Vec::new()
            }
        );
    }
    daemon.shutdown().await.unwrap();
}

#[test]
fn new_activity_validates_before_connecting_to_daemon() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("state");
    let output = rejected_new_stderr(&home, &["--activity-working-after", "2m"]);
    assert!(
        output.contains("activity needs a non-empty watch"),
        "{output}"
    );
}
