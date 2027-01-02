use super::*;

use a2amx::daemon::Daemon;
use a2amx::wire::MessageInfo;
use tempfile::TempDir;

// Raw input avoids the terminal's canonical line-length limit.
const RAW_INPUT_SCRIPT: &str = "stty raw -echo; printf '\\033[?2004h'; cat > \"$OUT\"";
const EXIT_LOOP_SCRIPT: &str = "while [ ! -f \"$EXIT\" ]; do sleep 0.01; done";

async fn start_with_limits(limits: Limits) -> (TempDir, Daemon, Client) {
    let dir = tempfile::tempdir().unwrap();
    let daemon = common::start_daemon_in(dir.path(), Some("host-a"), limits).await;
    let admin = Client::connect(dir.path()).await.unwrap();
    (dir, daemon, admin)
}

/// A daemon where `sender` and `other` (separate rate windows) can both send to `recipient`,
/// every session holding delivery; only the two limits under test vary.
struct TwoSenders {
    sender: Client,
    other: Client,
    _recipient: Client,
    _admin: Client,
    daemon: Daemon,
    // Declared last so fields drop in order and the temp dir outlives daemon and clients on panic.
    _dir: TempDir,
}

async fn two_senders(rate_per_minute: u32, max_stored_messages: u32) -> TwoSenders {
    let (dir, daemon, mut admin) = start_with_limits(Limits {
        max_pending_per_recipient: 100,
        rate_per_minute,
        max_stored_messages,
        ..Limits::default()
    })
    .await;
    let (_, _, sender) = hold_session(&mut admin, dir.path(), Some("sender")).await;
    let (_, _, other) = hold_session(&mut admin, dir.path(), Some("other")).await;
    let (_, _, _recipient) = hold_session(&mut admin, dir.path(), Some("recipient")).await;
    TwoSenders {
        sender,
        other,
        _recipient,
        _admin: admin,
        daemon,
        _dir: dir,
    }
}

async fn list_messages(
    admin: &mut Client,
    session: Option<String>,
    state: Option<&str>,
) -> Vec<MessageInfo> {
    match admin
        .request(Request::ListMessages {
            session,
            state: state.map(str::to_owned),
        })
        .await
        .unwrap()
    {
        Response::Messages { messages } => messages,
        response => panic!("unexpected response: {response:?}"),
    }
}

async fn send_held(sender: &mut Client, to: &str, subject: &str, id: &str) {
    accepted(
        send(sender, to, subject, "body").await,
        id,
        Some("deliver_hold"),
    );
}

async fn restart_with_one_pending(dir: &Path) -> (Daemon, Client) {
    let daemon = common::start_daemon_in(dir, Some("host-a"), Limits::default()).await;
    let mut admin = Client::connect(dir).await.unwrap();
    let (_, _, mut sender) = hold_session(&mut admin, dir, Some("sender")).await;
    let (_, _, _recipient) = hold_session(&mut admin, dir, Some("recipient")).await;
    send_held(&mut sender, "recipient@host-a", "one", "m_1").await;
    daemon.shutdown().await.unwrap();

    let daemon = common::start_daemon_in(dir, Some("host-a"), Limits::default()).await;
    let new_admin = Client::connect(dir).await.unwrap();
    (daemon, new_admin)
}

#[tokio::test]
async fn pending_limit_and_content_errors() {
    let (dir, daemon, mut admin) = start_with_limits(Limits {
        max_pending_per_recipient: 2,
        rate_per_minute: 100,
        max_stored_messages: 100,
        ..Limits::default()
    })
    .await;
    let (_, _, mut sender) = hold_session(&mut admin, dir.path(), Some("sender")).await;
    let (_, _, _recipient) = hold_session(&mut admin, dir.path(), Some("recipient")).await;

    for to in ["missing@host-a", "recipient@host-b", "sender@host-a"] {
        assert_eq!(
            failed_code(send(&mut sender, to, "subject", "body").await),
            "unknown_recipient"
        );
    }
    assert_eq!(
        failed_code(send(&mut sender, "recipient@host-a", "", "body").await),
        "invalid_content"
    );
    assert_eq!(
        failed_code(send(&mut sender, "recipient@host-a", "subject", "\x1b").await),
        "invalid_content"
    );
    assert_eq!(
        failed_code(send(&mut sender, "recipient@host-a", &"s".repeat(201), "body").await),
        "too_large"
    );
    send_held(&mut sender, "recipient@host-a", "one", "m_1").await;
    send_held(&mut sender, "recipient@host-a", "two", "m_2").await;
    assert_eq!(
        failed_code(send(&mut sender, "recipient@host-a", "three", "body").await),
        "queue_full"
    );
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn limit_edge_exact_body_is_delivered_and_submitted() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let (_, _, mut sender) = hold_session(&mut admin, dir.path(), Some("sender")).await;
    let output = dir.path().join("recipient.input");
    let response = admin
        .request(Request::NewSession(NewSession {
            env: vec![("OUT".into(), output.to_string_lossy().into_owned())],
            deliver: Some(Deliver::Auto),
            ..common::new_session(Some("recipient"), &["sh", "-c", RAW_INPUT_SCRIPT])
        }))
        .await
        .unwrap();
    assert!(matches!(response, Response::Created { .. }));
    let body = format!("0123456789ABCDEF{}FEDCBA9876543210", "x".repeat(32768 - 32));
    assert!(matches!(
        send(&mut sender, "recipient@host-a", "size boundary", &body).await,
        Response::Accepted { id, .. } if id == "m_1"
    ));
    let message = wait_status(&mut sender, "m_1", |message| message.state == "submitted").await;
    assert_eq!(message.state, "submitted");
    let received = common::eventually(|| async {
        let bytes = std::fs::read(&output).ok()?;
        bytes.ends_with(b"\r").then_some(bytes)
    })
    .await;
    let received = std::str::from_utf8(&received).unwrap();
    let (_, received_body) = received.split_once("\n\n").expect("envelope body");
    let received_body = received_body
        .strip_suffix("\n</a2amx-message>\x1b[201~\r")
        .expect("envelope terminator, paste end and submit");
    assert_eq!(received_body.len(), 32768);
    assert_eq!(&received_body[..16], "0123456789ABCDEF");
    assert_eq!(
        &received_body[received_body.len() - 16..],
        "FEDCBA9876543210"
    );
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn limit_edge_oversized_body_is_refused_without_queueing() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let (_, _, mut sender) = hold_session(&mut admin, dir.path(), Some("sender")).await;
    let (recipient_id, _, _recipient) =
        hold_session(&mut admin, dir.path(), Some("recipient")).await;
    assert_eq!(
        failed_code(
            send(
                &mut sender,
                "recipient@host-a",
                "oversized body",
                &"m".repeat(32769),
            )
            .await,
        ),
        "too_large"
    );
    let messages = list_messages(&mut admin, Some(recipient_id), Some("pending")).await;
    assert!(messages.is_empty());
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn limit_edge_default_queue_accepts_fifty_open_messages() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let (_, _, mut sender_a) = hold_session(&mut admin, dir.path(), Some("sender-a")).await;
    let (_, _, mut sender_b) = hold_session(&mut admin, dir.path(), Some("sender-b")).await;
    let (_, _, mut sender_c) = hold_session(&mut admin, dir.path(), Some("sender-c")).await;
    let (recipient_id, _, _recipient) =
        hold_session(&mut admin, dir.path(), Some("recipient")).await;

    // Three senders keep each per-sender burst below 20, so queue_full is the first limit.
    for index in 0..50 {
        let sender = match index % 3 {
            0 => &mut sender_a,
            1 => &mut sender_b,
            _ => &mut sender_c,
        };
        assert!(matches!(
            send(sender, "recipient@host-a", "queued", "body").await,
            Response::Accepted { .. }
        ));
    }
    assert_eq!(
        failed_code(send(&mut sender_a, "recipient@host-a", "overflow", "body").await),
        "queue_full"
    );
    let messages = list_messages(&mut admin, Some(recipient_id), Some("pending")).await;
    assert_eq!(messages.len(), 50);
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn limit_edge_default_rate_accepts_twenty_sends() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let (_, _, mut sender) = hold_session(&mut admin, dir.path(), Some("sender")).await;
    let (recipient_a_id, _, _recipient_a) =
        hold_session(&mut admin, dir.path(), Some("recipient-a")).await;
    let (recipient_b_id, _, _recipient_b) =
        hold_session(&mut admin, dir.path(), Some("recipient-b")).await;

    // Two recipients keep each queue at 10, so queue_full cannot fire before rate_limited.
    for index in 0..20 {
        let recipient = if index % 2 == 0 {
            "recipient-a@host-a"
        } else {
            "recipient-b@host-a"
        };
        assert!(matches!(
            send(&mut sender, recipient, "burst", "body").await,
            Response::Accepted { .. }
        ));
    }
    assert_eq!(
        failed_code(send(&mut sender, "recipient-a@host-a", "overflow", "body").await),
        "rate_limited"
    );
    for recipient_id in [recipient_a_id, recipient_b_id] {
        let messages = list_messages(&mut admin, Some(recipient_id), Some("pending")).await;
        assert_eq!(messages.len(), 10);
    }
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn stored_limit_and_rate_limit_are_independent() {
    let mut rig = two_senders(100, 2).await;

    send_held(&mut rig.sender, "recipient@host-a", "one", "m_1").await;
    send_held(&mut rig.sender, "recipient@host-a", "two", "m_2").await;
    assert_eq!(
        failed_code(send(&mut rig.sender, "recipient@host-a", "three", "body").await),
        "queue_full"
    );
    // The other sender has a separate rate window, but the shared stored limit applies.
    assert_eq!(
        failed_code(send(&mut rig.other, "recipient@host-a", "three", "body").await),
        "queue_full"
    );
    rig.daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn rate_limit_does_not_cross_sender_sessions() {
    let mut rig = two_senders(2, 100).await;
    send_held(&mut rig.sender, "recipient@host-a", "one", "m_1").await;
    send_held(&mut rig.sender, "recipient@host-a", "two", "m_2").await;
    assert_eq!(
        failed_code(send(&mut rig.sender, "recipient@host-a", "three", "body").await),
        "rate_limited"
    );
    send_held(&mut rig.other, "recipient@host-a", "other", "m_3").await;
    rig.daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn cancelling_a_pending_message_twice_fails_and_filters_it_out() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let (_, _, mut sender) = hold_session(&mut admin, dir.path(), Some("sender")).await;
    let (recipient_id, _, _recipient) =
        hold_session(&mut admin, dir.path(), Some("recipient")).await;
    send_held(&mut sender, "recipient@host-a", "one", "m_1").await;
    send_held(&mut sender, "recipient@host-a", "two", "m_2").await;
    assert_eq!(
        admin
            .request(Request::CancelMessage { id: "m_1".into() })
            .await
            .unwrap(),
        Response::Ok
    );
    assert!(
        error_message(
            admin
                .request(Request::CancelMessage { id: "m_1".into() })
                .await
                .unwrap()
        )
        .contains("cancelled")
    );
    let filtered = list_messages(&mut admin, Some(recipient_id), Some("pending")).await;
    assert_eq!(filtered.len(), 1);
    assert_eq!(filtered[0].id, "m_2");
    assert_eq!(filtered[0].to, "recipient@host-a");
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn recipient_exit_makes_pending_undeliverable_and_refuses_sends() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let (_, _, mut sender) = hold_session(&mut admin, dir.path(), Some("sender")).await;
    let exit_marker = dir.path().join("recipient.exit");
    let recipient_response = admin
        .request(Request::NewSession(NewSession {
            env: vec![("EXIT".into(), exit_marker.to_string_lossy().into_owned())],
            ..common::new_session(Some("recipient"), &["sh", "-c", EXIT_LOOP_SCRIPT])
        }))
        .await
        .unwrap();
    assert!(matches!(recipient_response, Response::Created { .. }));
    wait_agents(&mut admin, |agents| {
        agents
            .iter()
            .any(|agent| agent.address == "recipient@host-a" && agent.state == "running")
    })
    .await;
    send_held(&mut sender, "recipient@host-a", "one", "m_1").await;
    send_held(&mut sender, "recipient@host-a", "two", "m_2").await;

    std::fs::write(&exit_marker, b"").unwrap();
    let message = wait_status(&mut admin, "m_2", |message| {
        message.state == "undeliverable" && message.detail.as_deref() == Some("recipient_exited")
    })
    .await;
    assert_eq!(message.detail.as_deref(), Some("recipient_exited"));
    assert_eq!(
        failed_code(send(&mut sender, "recipient@host-a", "three", "body").await),
        "recipient_exited"
    );
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn not_ready_and_queued_hold_reasons() {
    let dir = tempfile::tempdir().unwrap();
    let daemon = common::start_daemon_in(dir.path(), Some("host-a"), Limits::default()).await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let (_, _, mut sender) = hold_session(&mut admin, dir.path(), Some("sender")).await;
    let common::Agent {
        token,
        addr: address,
        ..
    } = common::TeamAgent {
        harness: Harness::Claude,
        deliver: Deliver::Auto,
        ..common::TeamAgent::named("recipient")
    }
    .spawn(&mut admin, dir.path())
    .await;
    let _recipient = Client::connect_addr(address, &token).await.unwrap();
    accepted(
        send(&mut sender, "recipient@host-a", "one", "body").await,
        "m_1",
        None,
    );
    accepted(
        send(&mut sender, "recipient@host-a", "two", "body").await,
        "m_2",
        None,
    );
    let first = wait_status(&mut sender, "m_1", |message| {
        message.hold_reason.as_deref() == Some("not_ready")
    })
    .await;
    assert_eq!(first.state, "pending");
    let second = match status(&mut sender, "m_2").await {
        Response::Status { message } => message,
        response => panic!("unexpected response: {response:?}"),
    };
    assert_eq!(second.hold_reason.as_deref(), Some("queued"));
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn graceful_restart_marks_pending_messages_daemon_stopped() {
    let dir = tempfile::tempdir().unwrap();
    let (daemon, mut new_admin) = restart_with_one_pending(dir.path()).await;
    let stopped = match status(&mut new_admin, "m_1").await {
        Response::Status { message } => message,
        response => panic!("unexpected response: {response:?}"),
    };
    assert_eq!(stopped.state, "undeliverable");
    assert_eq!(stopped.detail.as_deref(), Some("daemon_stopped"));
    let historical = list_messages(&mut new_admin, None, None).await;
    assert!(historical.iter().any(|message| message.id == "m_1"));
    let (_, _, mut new_sender) = hold_session(&mut new_admin, dir.path(), Some("new-sender")).await;
    assert_eq!(
        failed_code(status(&mut new_sender, "m_1").await),
        "unknown_message"
    );
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn message_ids_continue_after_a_graceful_restart() {
    let dir = tempfile::tempdir().unwrap();
    let (daemon, mut new_admin) = restart_with_one_pending(dir.path()).await;
    let (_, _, mut new_sender) = hold_session(&mut new_admin, dir.path(), Some("new-sender")).await;
    let (new_recipient_id, _, _new_recipient) =
        hold_session(&mut new_admin, dir.path(), Some("new-recipient")).await;
    send_held(&mut new_sender, "new-recipient@host-a", "next", "m_2").await;
    let current_boot = list_messages(&mut new_admin, Some(new_recipient_id), None).await;
    assert_eq!(current_boot.len(), 1);
    assert_eq!(current_boot[0].id, "m_2");
    daemon.shutdown().await.unwrap();
}
