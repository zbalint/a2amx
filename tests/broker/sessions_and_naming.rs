use super::*;
use a2amx::wire::AgentSummary;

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

pub(super) fn created_id(response: Response) -> String {
    match response {
        Response::Created { session } => session,
        other => panic!("unexpected response: {other:?}"),
    }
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
