use super::*;
use a2amx::client::{AttachMode, AttachOptions, Client};
use a2amx::emulator::Size;
use a2amx::harness::{Deliver, Harness};
use a2amx::wire::{Activity, ClientFrame, MessageInfo, Request, Response};

async fn session_id_and_activity(admin: &mut Client, name: &str) -> (String, Option<Activity>) {
    let Response::Sessions { sessions } = admin.request(Request::List).await.unwrap() else {
        panic!("unexpected list response");
    };
    let session = sessions
        .into_iter()
        .find(|session| session.name.as_deref() == Some(name))
        .unwrap_or_else(|| panic!("session {name} not found"));
    (session.id, session.activity)
}

async fn wait_for_peer_activity(admin: &mut Client, name: &str, expected: Activity) {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let (_, activity) = session_id_and_activity(admin, name).await;
        if activity == Some(expected) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "peer {name} never reached {expected:?}"
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

async fn list_messages(admin: &mut Client, session_id: &str) -> Vec<MessageInfo> {
    let Response::Messages { messages } = admin
        .request(Request::ListMessages {
            session: Some(session_id.to_owned()),
            state: None,
        })
        .await
        .unwrap()
    else {
        panic!("unexpected messages response");
    };
    messages
}

fn assert_ok(output: Output) {
    assert!(output.status.success(), "stderr: {}", stderr(&output));
}

async fn wait_for_activity_notice(admin: &mut Client, watcher_id: &str) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let messages = list_messages(admin, watcher_id).await;
        if messages.iter().any(|m| m.subject == "activity") {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "activity notice never arrived: {messages:?}"
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

async fn setup_activity_watcher(home: &Path) -> (Client, String) {
    start_daemon_with_info_log(home, &[]);
    assert_ok(run(
        home,
        &[
            "new",
            "--detach",
            "--name",
            "p",
            "--harness",
            "generic",
            "--",
            "sh",
            "-c",
            "printf '\\033[?2004h'; sleep 20; while :; do printf x; sleep 1; done",
        ],
    ));
    let mut admin = Client::connect(home).await.unwrap();
    // Wait for `p` to become Idle before starting `w`, so `w`'s tracker settles `Idle` silently.
    wait_for_peer_activity(&mut admin, "p", Activity::Idle).await;
    assert_ok(run(
        home,
        &[
            "new",
            "--detach",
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
            "--",
            "sh",
            "-c",
            "stty -echo; printf '\\033[?2004h'; cat",
        ],
    ));
    let (watcher_id, _) = session_id_and_activity(&mut admin, "w").await;
    // Let `w`'s 1s activity poll + 1s idle_after settle `p` to Idle silently.
    tokio::time::sleep(Duration::from_millis(2_500)).await;
    (admin, watcher_id)
}

#[tokio::test]
async fn refused_activity_post_leaves_tracker_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("state");
    let _cleanup = Cleanup(&home);
    std::fs::create_dir_all(home.join("config")).unwrap();
    std::fs::write(
        home.join("config/daemon.toml"),
        "[limits]\nmax_pending_per_recipient = 2\n",
    )
    .unwrap();
    let (mut admin, watcher_id) = setup_activity_watcher(&home).await;
    let (_, token, address) = common::new_agent(
        &mut admin,
        &home,
        Some("sender"),
        Harness::Generic,
        Deliver::Hold,
    )
    .await;
    let mut sender = Client::connect_addr(address, &token).await.unwrap();
    let Response::Accepted { id: first_id, .. } = sender
        .request(Request::SendMessage {
            to: "w".into(),
            subject: "fill-1".into(),
            message: "first queued message".into(),
        })
        .await
        .unwrap()
    else {
        panic!("expected Accepted for fill-1");
    };
    assert!(matches!(
        sender
            .request(Request::SendMessage {
                to: "w".into(),
                subject: "fill-2".into(),
                message: "second queued message".into(),
            })
            .await
            .unwrap(),
        Response::Accepted { .. }
    ));
    wait_for_peer_activity(&mut admin, "p", Activity::Working).await;
    // Give the 1s activity poll + 1s working_after debounce time to attempt and be refused.
    tokio::time::sleep(Duration::from_millis(2_500)).await;
    let messages = list_messages(&mut admin, &watcher_id).await;
    assert!(
        messages.iter().all(|m| m.subject != "activity"),
        "expected activity post to be refused while queue is full: {messages:?}"
    );
    assert!(matches!(
        admin
            .request(Request::CancelMessage { id: first_id })
            .await
            .unwrap(),
        Response::Ok
    ));
    wait_for_activity_notice(&mut admin, &watcher_id).await;
}

#[tokio::test]
async fn failed_activity_post_leaves_tracker_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("state");
    let _cleanup = Cleanup(&home);
    let (mut admin, watcher_id) = setup_activity_watcher(&home).await;

    let layout = a2amx::layout::Layout::new(home.clone());
    let db_path = layout.messages_db();
    {
        let db = rusqlite::Connection::open(&db_path).unwrap();
        let sql = format!(
            "CREATE TRIGGER fail_system_insert BEFORE INSERT ON messages \
             WHEN NEW.sender_session = '{}' \
             BEGIN SELECT RAISE(ABORT, 'forced insert failure'); END;",
            a2amx::messaging::SYSTEM_SESSION
        );
        db.execute_batch(&sql).unwrap();
    }

    wait_for_peer_activity(&mut admin, "p", Activity::Working).await;

    let log_path = layout.daemon_log();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let log = std::fs::read_to_string(&log_path).unwrap_or_default();
        if log.contains("activity message acceptance failed") {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "daemon.log never recorded activity message acceptance failed:\n{log}"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    let messages = list_messages(&mut admin, &watcher_id).await;
    assert!(
        messages.iter().all(|m| m.subject != "activity"),
        "expected no activity notice while insert trigger is active: {messages:?}"
    );

    {
        let db = rusqlite::Connection::open(&db_path).unwrap();
        db.execute_batch("DROP TRIGGER fail_system_insert;")
            .unwrap();
    }

    wait_for_activity_notice(&mut admin, &watcher_id).await;
}

async fn setup_heartbeat_peers(home: &Path) {
    assert_ok(run(home, &["daemon", "start"]));
    assert_ok(run(
        home,
        &[
            "new",
            "--detach",
            "--name",
            "dev",
            "--harness",
            "generic",
            "--deliver",
            "hold",
            "--",
            "sh",
            "-c",
            "printf '\\033[?2004h'; while :; do printf 'busy\\n'; sleep 1; done",
        ],
    ));
    assert_ok(run(
        home,
        &[
            "new",
            "--detach",
            "--name",
            "peer2",
            "--harness",
            "generic",
            "--",
            "sh",
            "-c",
            "printf '\\033[?2004h'; sleep 60",
        ],
    ));
    let mut admin = Client::connect(home).await.unwrap();
    let (dev_id, _) = session_id_and_activity(&mut admin, "dev").await;
    let mut dev_attachment = Client::connect(home)
        .await
        .unwrap()
        .attach(
            &dev_id,
            AttachOptions::new(Size { cols: 80, rows: 24 }, AttachMode::Plain),
        )
        .await
        .unwrap();
    dev_attachment
        .send(ClientFrame::Input(b"draft".to_vec()))
        .await
        .unwrap();
    let (_, token, address) = common::new_agent(
        &mut admin,
        home,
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
                message: "Check this.".into(),
            })
            .await
            .unwrap(),
        Response::Accepted { .. }
    ));
}

fn squash(text: &str) -> String {
    text.split_whitespace().collect()
}

#[tokio::test]
async fn heartbeat_body_includes_per_peer_fields_in_watch_order() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("state");
    let _cleanup = Cleanup(&home);
    setup_heartbeat_peers(&home).await;
    assert_ok(run(
        &home,
        &[
            "new",
            "--detach",
            "--name",
            "arch",
            "--harness",
            "generic",
            "--deliver",
            "auto",
            "--watch",
            "peer2",
            "--watch",
            "dev",
            "--heartbeat",
            "2s",
            "--",
            "sh",
            "-c",
            "stty -echo; printf '\\033[?2004h'; cat",
        ],
    ));
    let screen = screen_contains_until(
        &home,
        &["screen", "arch"],
        "Run a2amx screen <peer> to look before messaging a busy peer.",
    );
    assert!(screen.status.success(), "stderr: {}", stderr(&screen));
    let text = stdout(&screen);
    let dev_pos = text.find("- dev (dev@").expect(&text);
    let peer2_pos = text.find("- peer2 (peer2@").expect(&text);
    assert!(peer2_pos < dev_pos, "{text}");
    let dev_section = squash(&text[dev_pos..]);
    assert!(dev_section.contains(&squash("busy for")), "{dev_section}");
    assert!(dev_section.contains(&squash(", held: ")), "{dev_section}");
    assert!(
        dev_section.contains(&squash(", last message ")),
        "{dev_section}"
    );
    assert!(
        !dev_section.contains(&squash("last message none")),
        "{dev_section}"
    );
    assert!(dev_section.contains(&squash(", 1 queued")), "{dev_section}");
}
