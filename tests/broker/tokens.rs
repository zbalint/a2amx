use super::*;

const TOKEN_PROBE_SCRIPT: &str =
    "printf '%s\\n%s\\n' \"$A2AMX_TOKEN\" \"$A2AMX_ADDR\" > \"$OUT\"; sleep 30";

fn admin_token(dir: &Path) -> String {
    std::fs::read_to_string(dir.join("run/admin.token"))
        .unwrap()
        .trim()
        .to_owned()
}

#[tokio::test]
async fn session_tokens_are_distinct_and_a_supplied_token_is_replaced() {
    let (dir, daemon) = common::start_daemon().await;
    let admin_token = admin_token(dir.path());
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let (sender_id, sender_token, _sender) =
        hold_session(&mut admin, dir.path(), Some("agent-plan")).await;
    let (recipient_id, recipient_token, _recipient) =
        hold_session(&mut admin, dir.path(), Some("agent-review")).await;
    assert!(sender_token != recipient_token);
    assert!(sender_token != admin_token);
    assert!(recipient_token != admin_token);
    assert_eq!(sender_token.len(), 64);
    assert_eq!(recipient_token.len(), 64);
    assert_eq!(sender_id, "s1");
    assert_eq!(recipient_id, "s2");

    let override_output = tempfile::NamedTempFile::new_in(dir.path()).unwrap();
    let supplied_token = "client-supplied-token";
    let override_response = admin
        .request(Request::NewSession(NewSession {
            env: vec![
                (
                    "OUT".into(),
                    override_output.path().to_string_lossy().into_owned(),
                ),
                ("A2AMX_TOKEN".into(), supplied_token.into()),
            ],
            ..common::new_session(Some("override"), &["sh", "-c", TOKEN_PROBE_SCRIPT])
        }))
        .await
        .unwrap();
    assert!(matches!(override_response, Response::Created { .. }));
    let child_token = common::eventually(|| async {
        let text = std::fs::read_to_string(override_output.path()).ok()?;
        text.lines()
            .next()
            .filter(|token| token.len() == 64)
            .map(str::to_owned)
    })
    .await;
    assert!(child_token != supplied_token);
    assert!(child_token != sender_token);
    assert!(child_token != recipient_token);
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn session_token_is_refused_for_admin_and_session_requests() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let (sender_id, sender_token, mut sender) =
        hold_session(&mut admin, dir.path(), Some("agent-plan")).await;

    let unknown = Client::connect_addr(daemon.addrs()[0], &"0".repeat(64)).await;
    assert!(unknown.is_err());

    for request in [
        Request::Confine {
            confine: a2amx::wire::ConfineRequest::default(),
            request: Box::new(Request::List),
        },
        Request::Version,
        Request::Hello {
            token: sender_token.clone(),
        },
        Request::Shutdown { now: true },
        Request::List,
        Request::NewSession(common::new_session(None, &["sh"])),
        Request::Attach {
            session: sender_id.clone(),
            force: false,
            cols: 40,
            rows: 10,
            status: false,
            top_rows: 0,
            viewer: false,
        },
        Request::Kill {
            session: sender_id.clone(),
            now: true,
        },
        Request::Screen {
            session: sender_id.clone(),
        },
        Request::ListMessages {
            session: None,
            state: None,
        },
        Request::CancelMessage { id: "m_1".into() },
    ] {
        assert_eq!(
            error_message(sender.request(request).await.unwrap()),
            "not permitted for a session token"
        );
    }
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn admin_token_is_refused_for_send_message_and_report_quota() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    assert_eq!(
        error_message(
            admin
                .request(Request::SendMessage {
                    to: "agent-review@host-a".into(),
                    subject: "subject".into(),
                    message: "message".into(),
                })
                .await
                .unwrap()
        ),
        "send_message needs a session token"
    );
    assert_eq!(
        error_message(
            admin
                .request(Request::ReportQuota {
                    five_hour: None,
                    weekly: None,
                })
                .await
                .unwrap()
        ),
        "report_quota needs a session token"
    );
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn message_status_does_not_echo_any_token() {
    let (dir, daemon) = common::start_daemon().await;
    let admin_token = admin_token(dir.path());
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let (_sender_id, sender_token, mut sender) =
        hold_session(&mut admin, dir.path(), Some("agent-plan")).await;
    let (_recipient_id, recipient_token, recipient) =
        hold_session(&mut admin, dir.path(), Some("agent-review")).await;
    accepted(
        send(&mut sender, "agent-review@host-a", "subject", "message").await,
        "m_1",
        Some("deliver_hold"),
    );
    let response_text = serde_json::to_string(&status(&mut sender, "m_1").await).unwrap();
    assert!(!response_text.contains(&admin_token));
    assert!(!response_text.contains(&sender_token));
    assert!(!response_text.contains(&recipient_token));
    drop(recipient);
    daemon.shutdown().await.unwrap();
}
