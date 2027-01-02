use super::*;

fn confine_new_session_request() -> Request {
    Request::Confine {
        confine: a2amx::confine::ConfineRequest::default(),
        request: Box::new(Request::NewSession(NewSession {
            argv: vec!["true".into()],
            cols: 40,
            rows: 5,
            cwd: Some(
                std::env::current_dir()
                    .expect("current directory")
                    .to_string_lossy()
                    .into_owned(),
            ),
            env: vec![],
            reset: vec![],
            control_from: vec![],
            watch: vec![],
            name: None,
            harness: a2amx::harness::Harness::Generic,
            deliver: None,
            heartbeat: None,
            activity: None,
            team: None,
            role: None,
            remote: None,
        })),
    }
}
fn confined_reset_request() -> Request {
    Request::Confine {
        confine: a2amx::confine::ConfineRequest {
            auto: true,
            reasons: vec![a2amx::wire::GrantReason {
                grant: "cache".into(),
                reason: "always added by auto".into(),
            }],
            ..a2amx::confine::ConfineRequest::default()
        },
        request: Box::new(Request::NewSession(NewSession {
            argv: vec![
                "sh".into(),
                "-c".into(),
                "printf '\\033[?2004h'; cat >/dev/null".into(),
            ],
            cols: 40,
            rows: 5,
            cwd: Some(
                std::env::current_dir()
                    .expect("current directory")
                    .to_string_lossy()
                    .into_owned(),
            ),
            env: vec![],
            reset: vec!["/clear".into()],
            control_from: vec!["sender".into()],
            watch: vec![],
            name: Some("target".into()),
            harness: a2amx::harness::Harness::Generic,
            deliver: Some(a2amx::harness::Deliver::Auto),
            heartbeat: None,
            activity: None,
            team: None,
            role: None,
            remote: None,
        })),
    }
}

#[tokio::test]
async fn nested_confine_is_rejected_without_closing_daemon_connection() {
    let (dir, daemon) = common::start_daemon().await;
    let mut client = Client::connect(dir.path()).await.unwrap();
    let nested = Request::Confine {
        confine: a2amx::confine::ConfineRequest::default(),
        request: Box::new(Request::Confine {
            confine: a2amx::confine::ConfineRequest::default(),
            request: Box::new(Request::NewSession(NewSession {
                argv: vec!["true".into()],
                cols: 40,
                rows: 5,
                cwd: None,
                env: vec![],
                reset: vec![],
                control_from: vec![],
                watch: vec![],
                activity: None,
                heartbeat: None,
                name: None,
                harness: a2amx::harness::Harness::Generic,
                deliver: None,
                team: None,
                role: None,
                remote: None,
            })),
        }),
    };
    let response = client.request(nested).await.unwrap();
    assert!(matches!(
        response,
        Response::Error { message } if message.contains("nested confinement")
    ));
    let id = create(&mut client, &["true"], vec![]).await;
    assert!(!id.is_empty());
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn session_token_cannot_confine_a_new_session() {
    use a2amx::harness::{Deliver, Harness};

    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let (_, token, addr) = common::new_agent(
        &mut admin,
        dir.path(),
        Some("sender"),
        Harness::Generic,
        Deliver::Hold,
    )
    .await;
    let before = list(&mut admin).await;
    let mut socket = raw_connect(addr, token).await;
    raw_send(&mut socket, &confine_new_session_request()).await;
    assert_eq!(
        raw_response(&mut socket).await,
        Response::Error {
            message: "not permitted for a session token".into()
        }
    );
    assert_eq!(list(&mut admin).await, before);
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn reset_through_a_session_token_keeps_the_confinement_of_the_target() {
    use a2amx::harness::{Deliver, Harness};

    let Some((dir, daemon)) = common::start_confined_daemon().await else {
        return;
    };
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let (_, token, addr) = common::new_agent(
        &mut admin,
        dir.path(),
        Some("sender"),
        Harness::Generic,
        Deliver::Hold,
    )
    .await;
    let mut socket = raw_connect(addr, token).await;
    let Response::Created { session: target_id } =
        admin.request(confined_reset_request()).await.unwrap()
    else {
        panic!("admin confined reset session creation failed");
    };
    let before_agents = agents(&mut admin).await;
    let sender_before = before_agents
        .iter()
        .find(|agent| agent.address == "sender@host-a")
        .expect("sender in list_agents");
    let target_before = before_agents
        .iter()
        .find(|agent| agent.address == "target@host-a")
        .expect("target in list_agents");
    assert_eq!(sender_before.confine, None);
    let target_confine = target_before
        .confine
        .clone()
        .expect("target confinement in list_agents");
    common::ready::wait_until_session_ready(dir.path(), &target_id).await;
    raw_send(
        &mut socket,
        &Request::Reset {
            session: "target@host-a".into(),
        },
    )
    .await;
    let reset = raw_response(&mut socket).await;
    assert!(
        matches!(reset, Response::Reset { steps: 1 }),
        "unexpected reset response: {reset:?}"
    );
    let after_agents = agents(&mut admin).await;
    let target_after = after_agents
        .iter()
        .find(|agent| agent.address == "target@host-a")
        .expect("target in list_agents after reset");
    assert_eq!(target_after.confine, Some(target_confine));
    let confine = target_after.confine.as_ref().expect("reset confine");
    assert!(confine.auto);
    assert_eq!(
        confine.reasons,
        vec![a2amx::wire::GrantReason {
            grant: "cache".into(),
            reason: "always added by auto".into(),
        }]
    );
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn admin_confine_creates_a_session_and_refuses_nested_and_non_new_session_requests() {
    let Some((dir, daemon)) = common::start_confined_daemon().await else {
        return;
    };
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let created = admin.request(confine_new_session_request()).await.unwrap();
    let Response::Created { .. } = created else {
        panic!("admin confined creation failed: {created:?}");
    };
    let nested = Request::Confine {
        confine: a2amx::confine::ConfineRequest::default(),
        request: Box::new(confine_new_session_request()),
    };
    assert_eq!(
        admin.request(nested).await.unwrap(),
        Response::Error {
            message: "nested confinement requests are not allowed".into()
        }
    );
    assert_eq!(
        admin
            .request(Request::Confine {
                confine: a2amx::confine::ConfineRequest::default(),
                request: Box::new(Request::List),
            })
            .await
            .unwrap(),
        Response::Error {
            message: "expected new_session".into()
        }
    );
    daemon.shutdown().await.unwrap();
}
