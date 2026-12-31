use super::*;
use a2amx::wire::SessionSummary;
use std::path::Path;

async fn create_cat_session(admin: &mut Client) -> String {
    match admin
        .request(new_session_request(None, &["cat"]))
        .await
        .unwrap()
    {
        Response::Created { session } => session,
        response => panic!("session creation failed: {response:?}"),
    }
}

async fn session_summary(admin: &mut Client, id: &str) -> SessionSummary {
    match admin.request(Request::List).await.unwrap() {
        Response::Sessions { sessions } => sessions
            .into_iter()
            .find(|candidate| candidate.id == id)
            .unwrap(),
        response => panic!("unexpected list response: {response:?}"),
    }
}

async fn screen_text(admin: &mut Client, id: &str) -> String {
    match admin
        .request(Request::Screen {
            session: id.to_owned(),
        })
        .await
        .unwrap()
    {
        Response::Screen { lines } => lines.join("\n"),
        response => panic!("screen failed: {response:?}"),
    }
}

async fn viewer_flags(admin: &mut Client, id: &str) -> ((bool, bool), (bool, bool)) {
    let session = session_summary(admin, id).await;
    let agent = match admin.request(Request::ListAgents).await.unwrap() {
        Response::Agents { mut agents, .. } => agents.pop().unwrap(),
        response => panic!("list_agents failed: {response:?}"),
    };
    let session = serde_json::to_value(session).unwrap();
    let agent = serde_json::to_value(agent).unwrap();
    (
        (
            session["attached"].as_bool().unwrap(),
            session["viewer"].as_bool().unwrap_or(false),
        ),
        (
            agent["attached"].as_bool().unwrap(),
            agent["viewer"].as_bool().unwrap_or(false),
        ),
    )
}

async fn attach_viewer(dir: &Path, id: &str, take_over: bool, size: Size) -> Attachment {
    Client::connect(dir)
        .await
        .unwrap()
        .attach(
            id,
            AttachOptions {
                force: take_over,
                ..AttachOptions::new(size, AttachMode::Viewer { top_rows: 0 })
            },
        )
        .await
        .unwrap()
}

#[tokio::test]
async fn viewer_attach_keeps_input_read_only_while_sizing_session() {
    let Some((dir, daemon)) = start_confined_daemon_with_limits(Limits::default()).await else {
        return;
    };
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let id = create_cat_session(&mut admin).await;
    let mut viewer = attach_viewer(dir.path(), &id, false, Size { cols: 80, rows: 20 }).await;
    let session = session_summary(&mut admin, &id).await;
    assert_eq!((session.cols, session.rows), (80, 20));
    let viewer_agent = match admin.request(Request::ListAgents).await.unwrap() {
        Response::Agents { agents, .. } => {
            assert_eq!(agents.len(), 1);
            agents.into_iter().next().unwrap()
        }
        response => panic!("unexpected list_agents response: {response:?}"),
    };
    assert!(viewer_agent.attached);
    viewer
        .send(ClientFrame::Resize {
            cols: 100,
            rows: 30,
        })
        .await
        .unwrap();
    receive_data(&mut viewer).await;
    let session = session_summary(&mut admin, &id).await;
    assert_eq!((session.cols, session.rows), (100, 30));
    viewer
        .send(ClientFrame::Scroll(Scroll::LineUp))
        .await
        .unwrap();
    receive_data(&mut viewer).await;
    viewer.send(ClientFrame::Redraw).await.unwrap();
    receive_data(&mut viewer).await;
    viewer.send(ClientFrame::Release).await.unwrap();
    viewer
        .send(ClientFrame::Input(b"x".to_vec()))
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    let before = screen_text(&mut admin, &id).await;
    assert!(!before.contains('x'));
    viewer
        .send(ClientFrame::Mode { viewer: false })
        .await
        .unwrap();
    viewer
        .send(ClientFrame::Input(b"y".to_vec()))
        .await
        .unwrap();
    let rendered = poll_until(async || screen_text(&mut admin, &id).await.contains('y')).await;
    assert!(rendered, "interactive mode input was not rendered");
    let session = session_summary(&mut admin, &id).await;
    assert_eq!((session.cols, session.rows), (100, 30));
    drop(viewer);
    daemon.shutdown().await.unwrap();
}
#[tokio::test]
async fn viewer_attach_is_marked_in_session_and_agent_lists() {
    let (dir, daemon) = start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let id = create_cat_session(&mut admin).await;
    let mut viewer = attach_viewer(dir.path(), &id, false, Size { cols: 80, rows: 20 }).await;
    receive_data(&mut viewer).await;

    assert_eq!(
        viewer_flags(&mut admin, &id).await,
        ((true, true), (true, true))
    );
    viewer
        .send(ClientFrame::Mode { viewer: false })
        .await
        .unwrap();
    viewer.send(ClientFrame::Redraw).await.unwrap();
    receive_data(&mut viewer).await;
    let false_flags = viewer_flags(&mut admin, &id).await;
    assert_eq!(false_flags, ((true, false), (true, false)));

    viewer
        .send(ClientFrame::Mode { viewer: true })
        .await
        .unwrap();
    viewer.send(ClientFrame::Redraw).await.unwrap();
    receive_data(&mut viewer).await;
    assert_eq!(
        viewer_flags(&mut admin, &id).await,
        ((true, true), (true, true))
    );

    drop(viewer);
    let detached = poll_until(async || {
        viewer_flags(&mut admin, &id).await == ((false, false), (false, false))
    })
    .await;
    assert!(detached, "attachment slot did not clear");
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn release_clears_interactive_hold_but_viewer_release_is_ignored() {
    let Some((dir, daemon)) = start_confined_daemon_with_limits(Limits::default()).await else {
        return;
    };
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let id = create_cat_session(&mut admin).await;
    let mut interactive = Client::connect(dir.path())
        .await
        .unwrap()
        .attach(
            &id,
            AttachOptions::new(Size { cols: 40, rows: 10 }, AttachMode::Plain),
        )
        .await
        .unwrap();
    interactive
        .send(ClientFrame::Input(b"draft".to_vec()))
        .await
        .unwrap();
    let held = poll_until(async || session_summary(&mut admin, &id).await.held).await;
    assert!(held, "interactive input creates a human-draft hold");
    interactive.send(ClientFrame::Release).await.unwrap();
    let released = poll_until(async || !session_summary(&mut admin, &id).await.held).await;
    assert!(released, "interactive Release clears the hold");
    interactive
        .send(ClientFrame::Input(b"draft again".to_vec()))
        .await
        .unwrap();
    let held_again = poll_until(async || session_summary(&mut admin, &id).await.held).await;
    assert!(held_again, "interactive input recreates the hold");
    let mut viewer = attach_viewer(dir.path(), &id, true, Size { cols: 40, rows: 10 }).await;
    viewer.send(ClientFrame::Release).await.unwrap();
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(session_summary(&mut admin, &id).await.held);
    drop(viewer);
    drop(interactive);
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn unchanged_mode_frame_does_not_double_count_presence() {
    let limits = Limits {
        away_secs: 0,
        ..Limits::default()
    };
    let Some((dir, daemon)) = start_confined_daemon_with_limits(limits).await else {
        return;
    };
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let fixture = tempfile::tempdir().unwrap();
    let (session, token) = create_confined_with_token(
        &mut admin,
        fixture.path(),
        ConfinedAgent {
            remote: Some(RemoteMode::Both),
            team: Some(team_scope("mode-unchanged")),
            ..ConfinedAgent::named("mode-unchanged")
        },
    )
    .await;
    let mut gateway = gateway(dir.path(), daemon.addrs()[0]).await;
    issue_and_redeem(&mut admin, &mut gateway, "mode-unchanged").await;
    let mut sender = Client::connect_addr(daemon.addrs()[0], &token)
        .await
        .unwrap();
    let mut attachment = Client::connect(dir.path())
        .await
        .unwrap()
        .attach(
            &session,
            AttachOptions::new(Size { cols: 80, rows: 24 }, AttachMode::Plain),
        )
        .await
        .unwrap();
    receive_data(&mut attachment).await;
    assert_eq!(owner_state(&mut sender).await.as_deref(), Some("present"));
    attachment
        .send(ClientFrame::Mode { viewer: false })
        .await
        .unwrap();
    attachment.send(ClientFrame::Redraw).await.unwrap();
    receive_data(&mut attachment).await;
    attachment.send(ClientFrame::Detach).await.unwrap();
    assert_eq!(attachment.recv().await.unwrap(), None);
    assert_eq!(owner_state(&mut sender).await.as_deref(), Some("away"));
    daemon.shutdown().await.unwrap();
}
