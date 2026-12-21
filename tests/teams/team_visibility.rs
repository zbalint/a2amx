use super::*;

async fn exit_session(admin: &mut Client, name: &str, team: TeamScope) -> String {
    let response = admin
        .request(Request::NewSession(NewSession {
            argv: vec!["sh".into(), "-c".into(), "exit 0".into()],
            cols: 40,
            rows: 10,
            cwd: None,
            env: Vec::new(),
            reset: Vec::new(),
            control_from: Vec::new(),
            watch: Vec::new(),
            name: Some(name.into()),
            harness: Harness::Generic,
            deliver: Some(Deliver::Hold),
            team: Some(team),
            role: None,
            remote: None,
            heartbeat: None,
            activity: None,
        }))
        .await
        .unwrap();
    let Response::Created { session } = response else {
        panic!("expected created session: {response:?}");
    };
    session
}

async fn listed_addresses(client: &mut Client) -> Vec<String> {
    let Response::Agents { agents, .. } = client.request(Request::ListAgents).await.unwrap() else {
        panic!("expected agent list");
    };
    agents.into_iter().map(|agent| agent.address).collect()
}

async fn send_note(client: &mut Client, to: &str, text: &str) -> Response {
    client
        .request(Request::SendMessage {
            to: to.into(),
            subject: text.into(),
            message: text.into(),
        })
        .await
        .unwrap()
}

async fn assert_unknown_recipient(client: &mut Client, to: &str, text: &str) {
    assert_eq!(
        send_note(client, to, text).await,
        Response::Failed {
            code: "unknown_recipient".into(),
            message: "unknown recipient".into(),
        }
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn private_team_visibility_hides_other_private_teams_but_not_ungrouped() {
    let (dir, _daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let (_a_id, mut a) = session(
        &mut admin,
        dir.path(),
        TeamAgent::in_team("a", scope("a", true, &[])),
    )
    .await;
    let (_b_id, _b) = session(
        &mut admin,
        dir.path(),
        TeamAgent::in_team("b", scope("b", true, &[])),
    )
    .await;
    let (_plain_id, _plain) = session(&mut admin, dir.path(), TeamAgent::named("plain")).await;

    let Response::Agents { agents, .. } = a.request(Request::ListAgents).await.unwrap() else {
        panic!("expected agent list");
    };
    assert!(
        agents
            .iter()
            .any(|agent| agent.address.starts_with("a@") && agent.you)
    );
    assert!(
        agents
            .iter()
            .any(|agent| agent.address.starts_with("plain@"))
    );
    assert!(!agents.iter().any(|agent| agent.address.starts_with("b@")));

    assert_unknown_recipient(&mut a, "b", "hidden").await;
    let Response::Agents { agents, .. } = admin.request(Request::ListAgents).await.unwrap() else {
        panic!("expected admin agent list");
    };
    assert_eq!(agents.len(), 3);
    assert!(agents.iter().all(|agent| !agent.you));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn list_agents_reports_team_and_running_activity() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let (_team_id, _team) = session(
        &mut admin,
        dir.path(),
        TeamAgent::in_team("team-member", scope("alpha", false, &[])),
    )
    .await;
    let (_plain_id, _plain) = session(&mut admin, dir.path(), TeamAgent::named("plain")).await;

    // The helper's shell never enables bracketed paste, so a running Generic
    // session reports Working (screen not ready), not a quiet-window timing result.
    let Response::Agents { agents, .. } = admin.request(Request::ListAgents).await.unwrap() else {
        panic!("expected agent list");
    };
    let team_agent = agents
        .iter()
        .find(|agent| agent.address.starts_with("team-member@"))
        .expect("team member listed");
    assert_eq!(team_agent.team.as_deref(), Some("alpha"));
    assert_eq!(team_agent.activity, Some(a2amx::wire::Activity::Working));

    let plain_agent = agents
        .iter()
        .find(|agent| agent.address.starts_with("plain@"))
        .expect("plain agent listed");
    assert_eq!(plain_agent.team, None);
    assert_eq!(plain_agent.activity, Some(a2amx::wire::Activity::Working));
    daemon.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mutual_allow_lets_private_teams_message_and_see_each_other() {
    let (dir, _daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let (_a_id, mut a) = session(
        &mut admin,
        dir.path(),
        TeamAgent::in_team("a", scope("a", true, &["b"])),
    )
    .await;
    let (_b_id, mut b) = session(
        &mut admin,
        dir.path(),
        TeamAgent::in_team("b", scope("b", true, &["a"])),
    )
    .await;
    let sent = send_note(&mut a, "b", "visible").await;
    assert!(matches!(sent, Response::Accepted { .. }), "{sent:?}");
    let addresses = listed_addresses(&mut b).await;
    assert!(addresses.iter().any(|addr| addr.starts_with("a@")));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn one_sided_allow_hides_the_private_team_and_refuses_messages() {
    let (dir, _daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let (_a_id, mut a) = session(
        &mut admin,
        dir.path(),
        TeamAgent::in_team("a", scope("a", true, &["b"])),
    )
    .await;
    let (_b_id, _b) = session(
        &mut admin,
        dir.path(),
        TeamAgent::in_team("b", scope("b", true, &[])),
    )
    .await;
    assert_unknown_recipient(&mut a, "b", "hidden").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn reset_visibility_fails_before_control_from() {
    let (dir, _daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let (_a_id, mut a) = session(
        &mut admin,
        dir.path(),
        TeamAgent::in_team("a", scope("a", true, &[])),
    )
    .await;
    let (_b_id, _b) = session(
        &mut admin,
        dir.path(),
        TeamAgent {
            control_from: &["a"],
            ..TeamAgent::in_team("b", scope("b", true, &[]))
        },
    )
    .await;
    let response = a
        .request(Request::Reset {
            session: "b".into(),
        })
        .await
        .unwrap();
    assert_eq!(
        response,
        Response::Failed {
            code: "unknown_session".into(),
            message: "unknown session".into()
        }
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn invisible_exit_notifications_are_not_queued() {
    let (dir, _daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let (same_id, _same) = session(
        &mut admin,
        dir.path(),
        TeamAgent {
            watch: &["same-peer"],
            ..TeamAgent::in_team("same", scope("a", true, &[]))
        },
    )
    .await;
    let (other_id, _other) = session(
        &mut admin,
        dir.path(),
        TeamAgent {
            watch: &["other-peer"],
            ..TeamAgent::in_team("other", scope("a", true, &[]))
        },
    )
    .await;
    let same_peer = exit_session(&mut admin, "same-peer", scope("a", true, &[])).await;
    let other_peer = exit_session(&mut admin, "other-peer", scope("b", true, &[])).await;
    let same_message = loop {
        let response = admin
            .request(Request::ListMessages {
                session: Some(same_id.clone()),
                state: Some("pending".into()),
            })
            .await
            .unwrap();
        if let Response::Messages { messages } = response
            && let Some(message) = messages
                .into_iter()
                .find(|message| message.subject.contains("same-peer"))
        {
            break message;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    };
    assert!(same_message.subject.contains("same-peer"));
    let other_messages = admin
        .request(Request::ListMessages {
            session: Some(other_id.clone()),
            state: Some("pending".into()),
        })
        .await
        .unwrap();
    let Response::Messages {
        messages: other_messages,
    } = other_messages
    else {
        panic!("expected messages response");
    };
    assert!(
        !other_messages
            .iter()
            .any(|message| message.subject.contains("other-peer"))
    );
    let _ = (same_peer, other_peer);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mutual_agent_allow_limits_private_team_visibility_and_messaging() {
    let (dir, _daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let (_a_arch_id, mut a_arch) = session(
        &mut admin,
        dir.path(),
        TeamAgent::in_team(
            "a-architect",
            scope_with_agents("a", true, &[], &["b-architect"]),
        ),
    )
    .await;
    let (_a_dev_id, mut a_dev) = session(
        &mut admin,
        dir.path(),
        TeamAgent::in_team("a-developer", scope("a", true, &[])),
    )
    .await;
    let (_b_arch_id, mut b_arch) = session(
        &mut admin,
        dir.path(),
        TeamAgent::in_team(
            "b-architect",
            scope_with_agents("b", true, &[], &["a-architect"]),
        ),
    )
    .await;
    let (_b_dev_id, _b_dev) = session(
        &mut admin,
        dir.path(),
        TeamAgent::in_team("b-developer", scope("b", true, &[])),
    )
    .await;

    let addresses = listed_addresses(&mut a_arch).await;
    assert!(
        addresses
            .iter()
            .any(|addr| addr.starts_with("a-architect@"))
    );
    assert!(
        addresses
            .iter()
            .any(|addr| addr.starts_with("a-developer@"))
    );
    assert!(
        addresses
            .iter()
            .any(|addr| addr.starts_with("b-architect@"))
    );
    assert!(
        !addresses
            .iter()
            .any(|addr| addr.starts_with("b-developer@"))
    );

    let sent = send_note(&mut a_arch, "b-architect", "hello").await;
    assert!(matches!(sent, Response::Accepted { .. }), "{sent:?}");
    let reply = send_note(&mut b_arch, "a-architect", "reply").await;
    assert!(matches!(reply, Response::Accepted { .. }), "{reply:?}");
    assert_unknown_recipient(&mut a_arch, "b-developer", "hidden").await;
    assert_unknown_recipient(&mut a_dev, "b-architect", "hidden").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn one_sided_agent_allow_hides_the_agent_and_refuses_messages() {
    let (dir, _daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let (_a_id, mut a) = session(
        &mut admin,
        dir.path(),
        TeamAgent::in_team(
            "a-architect",
            scope_with_agents("a", true, &[], &["b-architect"]),
        ),
    )
    .await;
    let (_b_id, _b) = session(
        &mut admin,
        dir.path(),
        TeamAgent::in_team("b-architect", scope("b", true, &[])),
    )
    .await;
    let addresses = listed_addresses(&mut a).await;
    assert!(
        addresses
            .iter()
            .any(|addr| addr.starts_with("a-architect@"))
    );
    assert!(
        !addresses
            .iter()
            .any(|addr| addr.starts_with("b-architect@"))
    );
    assert_unknown_recipient(&mut a, "b-architect", "one-sided").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn mutual_agent_allow_controls_exit_notifications() {
    let (dir, _daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let (architect_id, _architect) = session(
        &mut admin,
        dir.path(),
        TeamAgent {
            watch: &["b-architect"],
            ..TeamAgent::in_team(
                "a-architect",
                scope_with_agents("a", true, &[], &["b-architect"]),
            )
        },
    )
    .await;
    let (developer_id, _developer) = session(
        &mut admin,
        dir.path(),
        TeamAgent {
            watch: &["b-architect"],
            ..TeamAgent::in_team("a-developer", scope("a", true, &[]))
        },
    )
    .await;
    let _peer_id = exit_session(
        &mut admin,
        "b-architect",
        scope_with_agents("b", true, &[], &["a-architect"]),
    )
    .await;
    let architect_message = loop {
        let response = admin
            .request(Request::ListMessages {
                session: Some(architect_id.clone()),
                state: Some("pending".into()),
            })
            .await
            .unwrap();
        if let Response::Messages { messages } = response
            && let Some(message) = messages
                .into_iter()
                .find(|message| message.subject.contains("b-architect"))
        {
            break message;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    };
    assert!(architect_message.subject.contains("peer exited"));
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    let Response::Messages { messages } = admin
        .request(Request::ListMessages {
            session: Some(developer_id),
            state: Some("pending".into()),
        })
        .await
        .unwrap()
    else {
        panic!("expected messages response");
    };
    assert!(
        !messages
            .iter()
            .any(|message| message.subject.contains("b-architect"))
    );
}
