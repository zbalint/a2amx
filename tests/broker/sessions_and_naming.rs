use super::*;
use a2amx::wire::AgentSummary;

const TOKEN_PROBE_SCRIPT: &str =
    "printf '%s\\n%s\\n' \"$A2AMX_TOKEN\" \"$A2AMX_ADDR\" > \"$OUT\"; sleep 30";
const HOLD_EXPLANATION: &str = "The recipient session only holds messages; a person must deliver by hand or restart it with automatic delivery.";
const READY_RECIPIENT_SCRIPT: &str = "printf '\\033[?2004h'; printf '%s\\n%s\\n' \"$A2AMX_TOKEN\" \"$A2AMX_ADDR\" > \"$OUT\"; sleep 30";
const PROBE_SCRIPT: &str =
    "printf '%s\\n%s\\n' \"${A2AMX_SESSION-unset}\" \"${A2AMX_ROLE-unset}\" > \"$OUT\"; sleep 30";
const CONFINED_SCRIPT: &str =
    "printf '%s\\n%s\\n' \"${A2AMX_SESSION-unset}\" \"${A2AMX_ROLE-unset}\" > probe.out; sleep 30";

fn admin_token(dir: &Path) -> String {
    std::fs::read_to_string(dir.join("run/admin.token"))
        .unwrap()
        .trim()
        .to_owned()
}

fn is_idle_generic(agent: &AgentSummary, address: &str) -> bool {
    agent.address == address
        && agent.state == "running"
        && !agent.attached
        && agent.harness == Harness::Generic
        && agent.cwd.is_none()
}

async fn agents(client: &mut Client) -> Vec<AgentSummary> {
    match client.request(Request::ListAgents).await.unwrap() {
        Response::Agents { agents, .. } => agents,
        response => panic!("unexpected response: {response:?}"),
    }
}

fn env_probe(out_path: &Path) -> NewSession {
    NewSession {
        env: vec![("OUT".into(), out_path.to_string_lossy().into_owned())],
        ..common::new_session(None, &["sh", "-c", PROBE_SCRIPT])
    }
}

fn created_id(response: Response) -> String {
    match response {
        Response::Created { session } => session,
        other => panic!("unexpected response: {other:?}"),
    }
}

async fn probe_output(path: &Path) -> String {
    common::eventually(|| async {
        let content = std::fs::read_to_string(path).ok()?;
        (content.matches('\n').count() >= 2).then_some(content)
    })
    .await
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

#[tokio::test]
async fn named_and_unnamed_sessions_are_listed_with_their_addresses() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let (named_id, _named_token, _named) =
        hold_session(&mut admin, dir.path(), Some("agent-plan")).await;
    let (unnamed_id, _unnamed_token, _unnamed) = hold_session(&mut admin, dir.path(), None).await;
    assert_eq!(named_id, "s1");
    assert_eq!(unnamed_id, "s2");
    let agents = agents(&mut admin).await;
    assert!(
        agents
            .iter()
            .any(|agent| is_idle_generic(agent, "agent-plan@host-a"))
    );
    assert!(
        agents
            .iter()
            .any(|agent| is_idle_generic(agent, "s2@host-a"))
    );
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn invalid_and_duplicate_names_are_refused() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let _named = hold_session(&mut admin, dir.path(), Some("agent-plan")).await;
    for name in ["s12", "Agent", &"a".repeat(64)] {
        let response = admin
            .request(Request::NewSession(common::new_session(
                Some(name),
                &["sh"],
            )))
            .await
            .unwrap();
        assert!(matches!(response, Response::Error { .. }));
    }
    let duplicate = admin
        .request(Request::NewSession(common::new_session(
            Some("agent-plan"),
            &["sh"],
        )))
        .await
        .unwrap();
    assert!(error_message(duplicate).contains("already in use"));
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn killed_session_disappears_and_its_token_stops_working() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let (named_id, named_token, mut named) =
        hold_session(&mut admin, dir.path(), Some("agent-plan")).await;
    assert_eq!(
        admin
            .request(Request::Kill {
                session: named_id,
                now: true,
            })
            .await
            .unwrap(),
        Response::Ok
    );
    wait_agents(&mut admin, |agents| {
        !agents
            .iter()
            .any(|agent| agent.address == "agent-plan@host-a")
    })
    .await;
    assert!(
        Client::connect_addr(daemon.addrs()[0], &named_token)
            .await
            .is_err()
    );
    assert!(matches!(
        named.request(Request::ListAgents).await,
        Err(_) | Ok(Response::Error { .. })
    ));
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn exited_session_stays_listed_and_its_name_stays_taken() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let _named = hold_session(&mut admin, dir.path(), Some("agent-plan")).await;
    let (_unnamed_id, _unnamed_token, mut unnamed) =
        hold_session(&mut admin, dir.path(), None).await;
    let natural = admin
        .request(Request::NewSession(common::new_session(
            Some("natural"),
            &["sh", "-c", "exit 0"],
        )))
        .await
        .unwrap();
    assert!(matches!(natural, Response::Created { .. }));
    wait_agents(&mut admin, |agents| {
        agents
            .iter()
            .any(|agent| agent.address == "natural@host-a" && agent.state == "exited")
    })
    .await;
    let role_agents = agents(&mut unnamed).await;
    assert!(role_agents.iter().any(|agent| {
        agent.address == "natural@host-a"
            && agent.state == "exited"
            && !agent.attached
            && agent.activity.is_none()
    }));
    assert!(role_agents.iter().any(|agent| {
        agent.address == "s2@host-a" && agent.state == "running" && !agent.attached
    }));
    let duplicate_after_natural = admin
        .request(Request::NewSession(common::new_session(
            Some("natural"),
            &["sh"],
        )))
        .await
        .unwrap();
    assert!(error_message(duplicate_after_natural).contains("already in use"));
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn list_agents_reports_harness_and_spawn_directory() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let response = admin
        .request(Request::NewSession(NewSession {
            cwd: Some("/tmp".into()),
            harness: Harness::Omp,
            deliver: Some(Deliver::Auto),
            ..common::new_session(Some("agent-omp"), &["sh", "-c", "cd / && sleep 30"])
        }))
        .await
        .unwrap();
    assert!(matches!(response, Response::Created { .. }));
    let agents = agents(&mut admin).await;
    let agent = agents
        .iter()
        .find(|agent| agent.address == "agent-omp@host-a")
        .expect("OMP agent listed");
    assert_eq!(agent.harness, Harness::Omp);
    assert_eq!(agent.cwd.as_deref(), Some("/tmp"));
    daemon.shutdown().await.unwrap();
}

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
    let prompt = a2amx::messaging::render_envelope(
        "m_1",
        "sender@host-a",
        "subject",
        "body",
        a2amx::messaging::Origin::Agent,
    );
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

#[tokio::test]
async fn session_identity_env_named_with_role() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let out = tempfile::NamedTempFile::new_in(dir.path()).unwrap();
    let response = admin
        .request(Request::NewSession(NewSession {
            name: Some("agent-impl".into()),
            role: Some("developer".into()),
            ..env_probe(out.path())
        }))
        .await
        .unwrap();
    created_id(response);
    let text = probe_output(out.path()).await;
    assert_eq!(text, "agent-impl@host-a\ndeveloper\n");
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn session_identity_env_unnamed_without_role() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let out = tempfile::NamedTempFile::new_in(dir.path()).unwrap();
    let response = admin
        .request(Request::NewSession(env_probe(out.path())))
        .await
        .unwrap();
    let id = created_id(response);
    let text = probe_output(out.path()).await;
    assert_eq!(text, format!("{id}@host-a\n\n"));
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn session_identity_env_overrides_request_env() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let out = tempfile::NamedTempFile::new_in(dir.path()).unwrap();
    let mut probe = env_probe(out.path());
    probe.name = Some("real-name".into());
    probe.env.extend([
        ("A2AMX_SESSION".into(), "leak".into()),
        ("A2AMX_ROLE".into(), "leak".into()),
    ]);
    let response = admin.request(Request::NewSession(probe)).await.unwrap();
    created_id(response);
    let text = probe_output(out.path()).await;
    assert_eq!(text, "real-name@host-a\n\n");
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn session_identity_env_ignores_daemon_ambient_role() {
    let state = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let runtime = tempfile::tempdir().unwrap();
    let _daemon = common::spawn_daemon_process_with_env(
        state.path(),
        home.path(),
        runtime.path(),
        &[("A2AMX_ROLE", "ambient")],
    );
    let mut admin = Client::connect(state.path()).await.unwrap();
    let out = tempfile::tempdir().unwrap();
    let out_file = out.path().join("probe.out");
    let response = admin
        .request(Request::NewSession(NewSession {
            name: Some("unroled".into()),
            ..env_probe(&out_file)
        }))
        .await
        .unwrap();
    created_id(response);
    let text = probe_output(&out_file).await;
    let role_line = text.split('\n').nth(1).expect("role line");
    assert_eq!(role_line, "");
}

#[tokio::test]
async fn session_identity_env_confined_session() {
    let Some((dir, daemon)) = common::start_confined_daemon().await else {
        return;
    };
    let work = tempfile::tempdir().unwrap();
    let out = work.path().join("probe.out");
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let response = admin
        .request(Request::Confine {
            confine: Default::default(),
            request: Box::new(Request::NewSession(NewSession {
                cwd: Some(work.path().to_string_lossy().into_owned()),
                name: Some("confined-impl".into()),
                role: Some("tester".into()),
                ..common::new_session(None, &["sh", "-c", CONFINED_SCRIPT])
            })),
        })
        .await
        .unwrap();
    assert!(matches!(response, Response::Created { .. }));
    let text = probe_output(&out).await;
    assert_eq!(text, "confined-impl@host-a\ntester\n");
    daemon.shutdown().await.unwrap();
}
