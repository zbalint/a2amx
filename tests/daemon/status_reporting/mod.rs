use super::*;
use common::TeamAgent;

use std::path::Path;

use a2amx::wire::StatusInfo;

fn team_scope(name: &str) -> TeamScope {
    TeamScope {
        name: name.into(),
        private: false,
        allow: Vec::new(),
        agents: Vec::new(),
    }
}

async fn attach_status(dir: &Path, id: &str, force: bool, size: Size) -> (Attachment, StatusInfo) {
    let mut attachment = Client::connect(dir)
        .await
        .unwrap()
        .attach(
            id,
            AttachOptions {
                force,
                ..AttachOptions::new(size, AttachMode::Status { top_rows: 0 })
            },
        )
        .await
        .unwrap();
    assert!(matches!(next(&mut attachment).await, ServerFrame::Data(_)));
    let info = match next(&mut attachment).await {
        ServerFrame::Status(info) => info,
        frame => panic!("{id}: expected a status frame, got {frame:?}"),
    };
    (attachment, info)
}

async fn generic_team_agent(admin: &mut Client, dir: &Path, name: &str, team: TeamScope) -> String {
    use a2amx::harness::Deliver;

    common::new_team_agent(
        admin,
        dir,
        TeamAgent {
            deliver: Deliver::Auto,
            ..TeamAgent::in_team(name, team)
        },
    )
    .await
    .0
}

async fn eventually_session(
    client: &mut Client,
    id: &str,
    predicate: impl Fn(&SessionSummary) -> bool,
) -> SessionSummary {
    let sessions = eventually_sessions(client, |sessions| {
        sessions
            .iter()
            .find(|session| session.id == id)
            .is_some_and(&predicate)
    })
    .await;
    sessions
        .into_iter()
        .find(|session| session.id == id)
        .unwrap()
}

mod attach_frames;
mod session_state;
mod timing;
