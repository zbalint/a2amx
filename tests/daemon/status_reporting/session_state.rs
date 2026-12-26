use super::*;

async fn create_claude(client: &mut Client, command: &str, team: Option<TeamScope>) -> String {
    match client
        .request(Request::NewSession(NewSession {
            argv: vec!["sh".into(), "-c".into(), command.into()],
            cols: 40,
            rows: 5,
            cwd: None,
            env: vec![],
            reset: vec![],
            control_from: vec![],
            watch: vec![],
            name: None,
            harness: a2amx::harness::Harness::Claude,
            deliver: Some(a2amx::harness::Deliver::Auto),
            heartbeat: None,
            activity: None,
            team,
            role: None,
            remote: None,
        }))
        .await
        .unwrap()
    {
        Response::Created { session } => session,
        response => panic!("unexpected creation response: {response:?}"),
    }
}

#[tokio::test]
async fn list_activity_reports_working_then_idle_and_non_ready_working() {
    let (dir, daemon) = common::start_daemon().await;
    let mut client = Client::connect(dir.path()).await.unwrap();
    let prompt_id = create(
        &mut client,
        &["sh", "-i", "-c", "printf '\\033[?2004h'; read x"],
        vec![],
    )
    .await;
    let sleeping_id = create(&mut client, &["sleep", "30"], vec![]).await;

    let sessions = list(&mut client).await;
    assert_eq!(
        sessions
            .iter()
            .find(|session| session.id == prompt_id)
            .and_then(|session| session.activity),
        Some(a2amx::wire::Activity::Working)
    );
    assert_eq!(
        sessions
            .iter()
            .find(|session| session.id == sleeping_id)
            .and_then(|session| session.activity),
        Some(a2amx::wire::Activity::Working)
    );

    tokio::time::sleep(Duration::from_millis(10_200)).await;
    let sessions = list(&mut client).await;
    assert_eq!(
        sessions
            .iter()
            .find(|session| session.id == prompt_id)
            .and_then(|session| session.activity),
        Some(a2amx::wire::Activity::Idle)
    );
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn attach_status_reports_claude_starting_latch_then_held() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let team = team_scope("activity");
    let claude = create_claude(
        &mut admin,
        r#"sleep 2; printf '\033[2J\033[?2004h\033[2;1H'; i=0; while [ "$i" -lt 40 ]; do printf '─'; i=$((i+1)); done; printf '\033[3;1H❯ \033[4;1H'; i=0; while [ "$i" -lt 40 ]; do printf '─'; i=$((i+1)); done; printf '\033[3;3H\033[?25h'; sleep 3; printf '\033[2J\033[HEnter to confirm · Esc to cancel'; sleep 30"#,
        Some(team),
    )
    .await;
    let (mut attachment, initial) =
        attach_status(dir.path(), &claude, false, Size { cols: 40, rows: 5 }).await;
    assert!(initial.starting);

    let mut saw_ready = false;
    while !saw_ready {
        match next(&mut attachment).await {
            ServerFrame::Status(info) => {
                if !info.starting {
                    saw_ready = true;
                }
            }
            ServerFrame::Data(_) => {}
            frame => panic!("unexpected frame while observing status: {frame:?}"),
        }
    }
    tokio::time::sleep(Duration::from_millis(14_500)).await;
    let (_held_attachment, held_status) =
        attach_status(dir.path(), &claude, true, Size { cols: 40, rows: 5 }).await;
    assert!(held_status.hold.is_some());
    assert!(!held_status.starting);
    assert!(
        held_status
            .members
            .iter()
            .any(|member| member.id == claude && member.held)
    );
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn generic_session_attach_status_is_never_starting() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let generic = create(&mut admin, &["sh", "-c", "sleep 30"], vec![]).await;
    let (_attachment, status) =
        attach_status(dir.path(), &generic, false, Size { cols: 40, rows: 5 }).await;
    assert!(!status.starting);
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn agy_never_reports_starting_before_ready() {
    use a2amx::harness::{Deliver, Harness};

    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let team = team_scope("agy-starting");
    let agy = common::new_team_agent(
        &mut admin,
        dir.path(),
        TeamAgent {
            harness: Harness::Agy,
            deliver: Deliver::Auto,
            ..TeamAgent::in_team("agy", team)
        },
    )
    .await
    .0;
    let (_attachment, status) =
        attach_status(dir.path(), &agy, false, Size { cols: 40, rows: 5 }).await;
    assert!(!status.starting);
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn exited_never_ready_team_member_is_not_starting() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let team = team_scope("exited-starting");
    let exited = create_claude(&mut admin, "sleep 0.2", Some(team.clone())).await;
    eventually_session(&mut admin, &exited, |session| session.exit_code.is_some()).await;
    let live = generic_team_agent(&mut admin, dir.path(), "live", team).await;

    let (_attachment, status) =
        attach_status(dir.path(), &live, false, Size { cols: 40, rows: 5 }).await;
    let member = status
        .members
        .iter()
        .find(|member| member.id == exited)
        .expect("exited Claude member in team status");
    assert!(member.exited);
    assert!(!member.starting);
    assert!(!member.held);
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn claude_needs_input_label_reaches_list_and_attach_status() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let id = create_claude(
        &mut admin,
        r#"printf '\033[2J\033[H Enter to confirm · Esc to cancel'; sleep 30"#,
        None,
    )
    .await;
    let initial = list(&mut admin).await;
    let summary = initial.iter().find(|session| session.id == id).unwrap();
    assert_eq!(summary.hold_reason, None);
    assert!(!summary.held);

    tokio::time::sleep(Duration::from_millis(10_200)).await;
    let address = eventually_session(&mut admin, &id, |session| {
        session.hold_reason.as_deref() == Some("input?") && session.held
    })
    .await
    .address;

    let (mut attachment, info) =
        attach_status(dir.path(), &id, false, Size { cols: 40, rows: 5 }).await;
    assert_eq!(info.hold.as_deref(), Some("input?"));
    let rendered = String::from_utf8(a2amx::status::render(
        &a2amx::status::StatusBar::new(&id, Some(&info), 2),
        80,
        24,
    ))
    .unwrap();
    assert!(rendered.contains("HELD input?"));
    assert!(!rendered.contains("^B r"));

    attachment
        .send(ClientFrame::Input(b"x".to_vec()))
        .await
        .unwrap();
    eventually_session(&mut admin, &id, |session| {
        session.hold_reason.as_deref() == Some("human_draft")
    })
    .await;

    let (_, token, sender_addr) = common::new_agent(
        &mut admin,
        dir.path(),
        Some("agent-plan"),
        a2amx::harness::Harness::Generic,
        a2amx::harness::Deliver::Hold,
    )
    .await;
    let mut sender = Client::connect_addr(sender_addr, &token).await.unwrap();
    let Response::Accepted { recipient_hold, .. } = sender
        .request(Request::SendMessage {
            to: address,
            subject: "Needs input status".into(),
            message: "hello".into(),
        })
        .await
        .unwrap()
    else {
        panic!("message was not accepted");
    };
    assert_eq!(recipient_hold.as_deref(), Some("human_draft"));
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn claude_needs_input_clears_when_dialog_marker_disappears() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let id = create_claude(
        &mut admin,
        r#"printf '\033[2J\033[H Enter to confirm · Esc to cancel'; sleep 12; printf '\033[2J\033[Hready'; sleep 30"#,
        None,
    )
    .await;
    tokio::time::sleep(Duration::from_millis(10_200)).await;
    eventually_session(&mut admin, &id, |session| {
        session.hold_reason.as_deref() == Some("input?")
    })
    .await;
    eventually_session(&mut admin, &id, |session| {
        session.hold_reason.is_none() && !session.held
    })
    .await;
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn exited_claude_session_never_reports_needs_input() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let release = dir.path().join("release");
    let command = format!(
        "printf '\\033[2J\\033[H Enter to confirm · Esc to cancel'; while [ ! -e {} ]; do sleep 0.05; done",
        release.display()
    );
    let id = create_claude(&mut admin, &command, None).await;
    tokio::time::sleep(Duration::from_millis(10_200)).await;
    eventually_session(&mut admin, &id, |session| {
        session.hold_reason.as_deref() == Some("input?")
    })
    .await;
    std::fs::write(&release, []).unwrap();
    eventually_session(&mut admin, &id, |session| {
        session.exit_code.is_some() && session.hold_reason.is_none()
    })
    .await;
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn list_reports_session_durations_until_natural_exit() {
    let (dir, daemon) = common::start_daemon().await;
    let mut client = Client::connect(dir.path()).await.unwrap();
    let id = create(&mut client, &["sh", "-c", "sleep 5"], vec![]).await;

    let sessions = list(&mut client).await;
    let summary = sessions.iter().find(|session| session.id == id).unwrap();
    assert!(summary.uptime_secs.is_some_and(|seconds| seconds <= 1));
    assert!(summary.activity_secs.is_some_and(|seconds| seconds <= 1));

    tokio::time::sleep(Duration::from_millis(2_200)).await;
    let sessions = list(&mut client).await;
    let summary = sessions.iter().find(|session| session.id == id).unwrap();
    assert!(
        summary
            .uptime_secs
            .is_some_and(|seconds| (2..=5).contains(&seconds))
    );
    assert!(
        summary
            .activity_secs
            .is_some_and(|seconds| (2..=5).contains(&seconds))
    );

    let summary = eventually_session(&mut client, &id, |session| session.exit_code.is_some()).await;
    assert_eq!(summary.uptime_secs, None);
    assert_eq!(summary.activity_secs, None);
    daemon.shutdown().await.unwrap();
}
