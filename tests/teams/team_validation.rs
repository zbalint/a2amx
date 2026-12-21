use super::*;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn live_team_settings_are_consistent_until_the_first_member_exits() {
    let (dir, _daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let (first_id, _first) = session(
        &mut admin,
        dir.path(),
        "first",
        Some(scope("a", true, &[])),
        &[],
        &[],
    )
    .await;
    assert_new_session_refused(
        &mut admin,
        "second",
        scope("a", false, &[]),
        "team a is already running with different settings",
    )
    .await;
    let same_id = create_team_session(&mut admin, "second", scope("a", true, &[])).await;
    for session in [first_id, same_id] {
        assert_eq!(
            admin
                .request(Request::Kill { session, now: true })
                .await
                .unwrap(),
            Response::Ok
        );
    }
    create_team_session(&mut admin, "third", scope("a", false, &[])).await;
}

fn new_session_request(name: &str, team: TeamScope) -> Request {
    Request::NewSession(NewSession {
        argv: vec!["sh".into(), "-c".into(), "sleep 30".into()],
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
    })
}

fn other_agents(count: usize) -> Vec<String> {
    (0..count).map(|index| format!("other-{index}")).collect()
}

async fn create_team_session(admin: &mut Client, name: &str, team: TeamScope) -> String {
    match admin
        .request(new_session_request(name, team))
        .await
        .unwrap()
    {
        Response::Created { session } => session,
        other => panic!("expected created session {name}, got {other:?}"),
    }
}

async fn assert_new_session_refused(
    admin: &mut Client,
    name: &str,
    team: TeamScope,
    expected: &str,
) {
    assert_eq!(
        admin
            .request(new_session_request(name, team))
            .await
            .unwrap(),
        Response::Error {
            message: expected.into()
        },
        "{name}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn daemon_validates_agent_allow_without_affecting_team_scope_consistency() {
    let (dir, _daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let (_first_id, _first) = session(
        &mut admin,
        dir.path(),
        "a-one",
        Some(scope("a", true, &[])),
        &[],
        &[],
    )
    .await;
    for (name, team, expected) in [
        (
            "self",
            scope_with_agents("a", true, &[], &["self"]),
            "must not name itself",
        ),
        (
            "repeat",
            scope_with_agents("a", true, &[], &["other", "other"]),
            "is repeated",
        ),
        (
            "public",
            scope_with_agents("a", false, &[], &["other"]),
            "allow needs a private team",
        ),
    ] {
        let response = admin
            .request(new_session_request(name, team))
            .await
            .unwrap();
        let Response::Error { message } = response else {
            panic!("expected validation error");
        };
        assert!(message.contains(expected), "{message}");
    }
    let too_many = other_agents(17);
    let response = admin
        .request(new_session_request(
            "too-many",
            TeamScope {
                name: "a".into(),
                private: true,
                allow: Vec::new(),
                agents: too_many,
            },
        ))
        .await
        .unwrap();
    let Response::Error { message } = response else {
        panic!("expected validation error");
    };
    assert!(message.contains("at most 16"), "{message}");

    let accepted = admin
        .request(new_session_request(
            "a-two",
            scope_with_agents("a", true, &[], &["other"]),
        ))
        .await
        .unwrap();
    assert!(matches!(accepted, Response::Created { .. }), "{accepted:?}");
}

#[tokio::test]
async fn new_session_team_validation_messages_and_precedence() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    for (team, role, expected) in [
        (
            scope("Bad_Name", true, &[]),
            None,
            "team: invalid name \"Bad_Name\": expected [a-z0-9][a-z0-9-]{0,62}",
        ),
        (scope("a-", true, &[]), None, "team must not end in '-'"),
        (
            scope("a", false, &["Bad_Name"]),
            None,
            "allow needs a private team",
        ),
        (
            scope("a", true, &["Bad_Name"]),
            None,
            "team allow entry \"Bad_Name\": invalid name \"Bad_Name\": expected [a-z0-9][a-z0-9-]{0,62}",
        ),
        (
            scope("a", true, &["a"]),
            None,
            "team allow entry must not be the team itself",
        ),
        (
            scope("a", true, &["b", "b"]),
            None,
            "team allow entry \"b\" is repeated",
        ),
        (
            scope_with_agents("a", true, &[], &["Bad_Name"]),
            None,
            "session allow entry \"Bad_Name\": invalid name \"Bad_Name\": expected [a-z0-9][a-z0-9-]{0,62}",
        ),
        (
            scope("Bad_Name", true, &[]),
            Some(""),
            "team: invalid name \"Bad_Name\": expected [a-z0-9][a-z0-9-]{0,62}",
        ),
    ] {
        let mut request = new_session_request("worker", team);
        if let Request::NewSession(NewSession { role: value, .. }) = &mut request {
            *value = role.map(str::to_owned);
        }
        assert_eq!(
            admin.request(request).await.unwrap(),
            Response::Error {
                message: expected.into()
            }
        );
    }
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn team_settings_conflict_is_reported_before_the_name_in_use() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    create_team_session(&mut admin, "worker", scope("a", true, &[])).await;
    assert_new_session_refused(
        &mut admin,
        "worker",
        scope("a", false, &[]),
        "team a is already running with different settings",
    )
    .await;
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn new_session_session_allow_rules_are_refused_with_their_messages() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    for (name, team, expected) in [
        (
            "self",
            scope_with_agents("b", true, &[], &["self"]),
            "session allow entry must not name itself",
        ),
        (
            "repeat",
            scope_with_agents("b", true, &[], &["other", "other"]),
            "session allow entry \"other\" is repeated",
        ),
        (
            "public",
            scope_with_agents("b", false, &[], &["other"]),
            "allow needs a private team",
        ),
        (
            "cap",
            TeamScope {
                name: "b".into(),
                private: true,
                allow: Vec::new(),
                agents: other_agents(17),
            },
            "session allow has at most 16 entries",
        ),
        (
            "valid-owner",
            scope_with_agents("c", true, &[], &["Bad_Name"]),
            "session allow entry \"Bad_Name\": invalid name \"Bad_Name\": expected [a-z0-9][a-z0-9-]{0,62}",
        ),
    ] {
        assert_new_session_refused(&mut admin, name, team, expected).await;
    }
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn new_session_validation_rules_are_checked_in_a_fixed_order() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    for (name, team, expected) in [
        (
            "repeat-over-cap",
            TeamScope {
                name: "b".into(),
                private: true,
                allow: vec!["x".into(), "x".into()],
                agents: other_agents(17),
            },
            "team allow entry \"x\" is repeated",
        ),
        (
            "allow-self-over-bad-agent",
            scope_with_agents("b", true, &["b"], &["Bad_Agent"]),
            "team allow entry must not be the team itself",
        ),
        (
            "team-validity-before-trailing-dash",
            scope("Bad-", true, &[]),
            "team: invalid name \"Bad-\": expected [a-z0-9][a-z0-9-]{0,62}",
        ),
        (
            "trailing-dash-before-allow-private",
            scope("a-", false, &["b"]),
            "team must not end in '-'",
        ),
        (
            "cap-before-bad-agent-entry",
            TeamScope {
                name: "b".into(),
                private: true,
                allow: Vec::new(),
                agents: other_agents(16)
                    .into_iter()
                    .chain(std::iter::once("Bad_Name".into()))
                    .collect(),
            },
            "session allow has at most 16 entries",
        ),
    ] {
        assert_new_session_refused(&mut admin, name, team, expected).await;
    }
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn a_natural_member_exit_clears_the_team_settings_conflict() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    // Natural exit of a team member clears team_settings_conflict without explicit kill.
    let mut short_req = new_session_request("short", scope("exited-team", true, &[]));
    if let Request::NewSession(NewSession { argv, .. }) = &mut short_req {
        *argv = vec!["true".into()];
    }
    assert!(matches!(
        admin.request(short_req).await.unwrap(),
        Response::Created { .. }
    ));
    common::eventually(|| async {
        let mut probe = Client::connect(dir.path()).await.ok()?;
        let Response::Sessions { sessions } = probe.request(Request::List).await.ok()? else {
            return None;
        };
        sessions
            .into_iter()
            .find(|s| s.name.as_deref() == Some("short") && s.exit_code.is_some())
    })
    .await;
    create_team_session(&mut admin, "next", scope("exited-team", false, &[])).await;
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn differing_team_allow_lists_conflict_and_identical_lists_are_accepted() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    // Differing team allow lists conflict, while identical allow lists succeed.
    create_team_session(&mut admin, "allow-one", scope("allow-team", true, &["b"])).await;
    assert_new_session_refused(
        &mut admin,
        "allow-two",
        scope("allow-team", true, &["c"]),
        "team allow-team is already running with different settings",
    )
    .await;
    create_team_session(&mut admin, "allow-two", scope("allow-team", true, &["b"])).await;
    daemon.shutdown().await.unwrap();
}
