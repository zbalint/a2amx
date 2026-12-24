use super::sessions_and_naming::created_id;
use super::*;

const HOLD_EXPLANATION: &str = "The recipient session only holds messages; a person must deliver by hand or restart it with automatic delivery.";
const READY_RECIPIENT_SCRIPT: &str = "printf '\\033[?2004h'; printf '%s\\n%s\\n' \"$A2AMX_TOKEN\" \"$A2AMX_ADDR\" > \"$OUT\"; sleep 30";

#[tokio::test]
async fn message_status_visibility_and_hold_reason() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let (_sender_id, _sender_token, mut sender) =
        hold_session(&mut admin, dir.path(), Some("sender")).await;
    let (_other_id, _other_token, mut other) =
        hold_session(&mut admin, dir.path(), Some("other")).await;
    let (_recipient_id, _recipient_token, _recipient) =
        hold_session(&mut admin, dir.path(), Some("recipient")).await;
    accepted(
        send(&mut sender, "recipient@host-a", "subject", "body").await,
        "m_1",
        Some("deliver_hold"),
    );
    let message = match status(&mut sender, "m_1").await {
        Response::Status { message } => message,
        response => panic!("unexpected response: {response:?}"),
    };
    assert_eq!(message.id, "m_1");
    assert_eq!(message.from, "sender@host-a");
    assert_eq!(message.to, "recipient@host-a");
    assert_eq!(message.state, "pending");
    assert_eq!(message.hold_reason.as_deref(), Some("deliver_hold"));
    assert_eq!(message.hold_explanation.as_deref(), Some(HOLD_EXPLANATION));
    let accepted_at = message.accepted_at.expect("accepted_at is present");
    let updated_at = message.updated_at.expect("updated_at is present");
    assert!(accepted_at > 0);
    assert!(updated_at > 0);
    assert!(accepted_at <= updated_at);
    assert_eq!(
        failed_code(status(&mut other, "m_1").await),
        "unknown_message"
    );
    assert!(matches!(
        status(&mut admin, "m_1").await,
        Response::Status { .. }
    ));
    assert_eq!(
        failed_code(status(&mut sender, "malformed").await),
        "unknown_message"
    );
    assert_eq!(
        failed_code(status(&mut sender, "m_99").await),
        "unknown_message"
    );
    assert!(matches!(
        admin
            .request(Request::ListMessages {
                session: None,
                state: Some("not_a_state".into()),
            })
            .await
            .unwrap(),
        Response::Error { .. }
    ));
    daemon.shutdown().await.unwrap();
}

async fn ready_recipient(admin: &mut Client, dir: &Path) -> (String, String, SocketAddr) {
    let out = tempfile::NamedTempFile::new_in(dir).unwrap();
    let response = admin
        .request(Request::NewSession(NewSession {
            env: vec![("OUT".into(), out.path().to_string_lossy().into_owned())],
            deliver: Some(Deliver::Auto),
            ..common::new_session(Some("recipient"), &["sh", "-c", READY_RECIPIENT_SCRIPT])
        }))
        .await
        .unwrap();
    let session = created_id(response);
    let (token, address) = common::eventually(|| async {
        let contents = std::fs::read_to_string(out.path()).ok()?;
        let mut lines = contents.lines();
        let token = lines.next()?.to_owned();
        (token.len() == 64).then_some(())?;
        Some((token, lines.next()?.parse().ok()?))
    })
    .await;
    (session, token, address)
}

#[tokio::test]
async fn observed_evidence_is_submission_observed_for_a_generic_recipient_and_after_restart() {
    let dir = tempfile::tempdir().unwrap();
    let daemon = common::start_daemon_in(dir.path(), Some("host-a"), Limits::default()).await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let (_sender_id, _sender_token, mut sender) =
        hold_session(&mut admin, dir.path(), Some("sender")).await;
    let (_recipient, recipient_token, recipient_addr) =
        ready_recipient(&mut admin, dir.path()).await;
    let mut recipient_client = Client::connect_addr(recipient_addr, &recipient_token)
        .await
        .unwrap();
    accepted(
        send(&mut sender, "recipient@host-a", "subject", "body").await,
        "m_1",
        None,
    );
    wait_status(&mut sender, "m_1", |message| message.state == "submitted").await;
    let prompt = a2amx::messaging::Envelope {
        id: "m_1",
        from: "sender@host-a",
        subject: "subject",
        body: "body",
        origin: a2amx::messaging::Origin::Agent,
    }
    .render();
    let Response::PromptVerdict { verdict, reason } = recipient_client
        .request(Request::ReportPrompt { prompt })
        .await
        .unwrap()
    else {
        panic!("prompt report failed");
    };
    assert_eq!(verdict, "allow");
    assert_eq!(reason, None);
    let Response::Status { message } = status(&mut sender, "m_1").await else {
        panic!("message status unavailable after receipt");
    };
    assert_eq!(message.evidence.as_deref(), Some("submission_observed"));
    daemon.shutdown().await.unwrap();
    let restarted = common::start_daemon_in(dir.path(), Some("host-a"), Limits::default()).await;
    let mut restarted_admin = Client::connect(dir.path()).await.unwrap();
    let Response::Status { message } = status(&mut restarted_admin, "m_1").await else {
        panic!("message status unavailable after restart");
    };
    assert_eq!(message.evidence.as_deref(), Some("submission_observed"));
    restarted.shutdown().await.unwrap();
}
