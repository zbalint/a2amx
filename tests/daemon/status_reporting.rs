use super::*;
use common::TeamAgent;

use std::path::Path;

use a2amx::wire::StatusInfo;

#[test]
fn activity_age_preserves_same_state_and_resets_on_transition() {
    use a2amx::session::observe_activity;
    use a2amx::wire::Activity::{Idle, Working};
    use std::time::Instant;

    let t0 = Instant::now();
    let mut slot = None;
    assert_eq!(observe_activity(&mut slot, Idle, t0), Duration::ZERO);
    assert_eq!(slot, Some((Idle, t0)));
    assert_eq!(
        observe_activity(&mut slot, Idle, t0 + Duration::from_secs(5)),
        Duration::from_secs(5)
    );
    assert_eq!(slot, Some((Idle, t0)));
    let changed = t0 + Duration::from_secs(7);
    assert_eq!(
        observe_activity(&mut slot, Working, changed),
        Duration::ZERO
    );
    assert_eq!(slot, Some((Working, changed)));
    assert_eq!(
        observe_activity(&mut slot, Working, t0 + Duration::from_secs(9)),
        Duration::from_secs(2)
    );
    assert_eq!(observe_activity(&mut slot, Working, t0), Duration::ZERO);
    assert_eq!(slot, Some((Working, changed)));
}

#[test]
fn duration_display_floors_at_unit_boundaries() {
    for (seconds, expected) in [
        (0, "1s"),
        (1, "1s"),
        (59, "59s"),
        (60, "1m"),
        (3599, "59m"),
        (3600, "1h"),
        (90000, "25h"),
    ] {
        assert_eq!(
            a2amx::messaging::display_duration(Duration::from_secs(seconds)),
            expected
        );
    }
}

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
        .attach(id, force, size, AttachMode::Status { top_rows: 0 })
        .await
        .unwrap();
    assert!(matches!(next(&mut attachment).await, ServerFrame::Data(_)));
    let info = match next(&mut attachment).await {
        ServerFrame::Status(info) => info,
        frame => panic!("{id}: expected a status frame, got {frame:?}"),
    };
    (attachment, info)
}

async fn start_status_session(admin: &mut Client) -> (String, String) {
    use a2amx::harness::Deliver;

    let id = create_session(
        admin,
        NewSession {
            rows: 10,
            name: Some("agent-review".into()),
            deliver: Some(Deliver::Auto),
            ..generic_session(&["sh", "-c", "stty raw -echo; cat"])
        },
    )
    .await;
    let address = list(admin)
        .await
        .into_iter()
        .find(|s| s.id == id)
        .unwrap()
        .address;
    (id, address)
}

fn assert_status(info: &StatusInfo, address: &str, pending: u32, hold: Option<&str>) {
    use a2amx::harness::Harness;

    assert_eq!(info.address, address);
    assert_eq!(info.pending, pending);
    assert_eq!(info.hold.as_deref(), hold);
    assert_eq!(info.harness, Some(Harness::Generic));
    assert!(info.activity.is_some());
    assert_eq!(info.quota, None);
}

async fn assert_no_status_frames(attachment: &mut Attachment) {
    tokio::time::timeout(Duration::from_millis(2500), async {
        loop {
            assert!(!matches!(
                attachment.recv().await.unwrap(),
                Some(ServerFrame::Status(_))
            ));
        }
    })
    .await
    .expect_err("observation ends at deadline");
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

#[tokio::test]
async fn attach_status_reports_the_session_fields_on_attach() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let (id, address) = start_status_session(&mut admin).await;
    let (_attachment, info) =
        attach_status(dir.path(), &id, false, Size { cols: 40, rows: 10 }).await;
    assert_status(&info, &address, 0, None);
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn a_queued_message_changes_the_status_once_and_a_stable_attachment_stays_quiet() {
    use a2amx::harness::{Deliver, Harness};
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let (id, address) = start_status_session(&mut admin).await;
    let (mut attachment, _) =
        attach_status(dir.path(), &id, false, Size { cols: 40, rows: 10 }).await;
    attachment
        .send(ClientFrame::Input(b"x".to_vec()))
        .await
        .unwrap();
    eventually_session(&mut admin, &id, |s| {
        s.hold_reason.as_deref() == Some("human_draft")
    })
    .await;
    let (_, token, addr) = common::new_agent(
        &mut admin,
        dir.path(),
        Some("agent-plan"),
        Harness::Generic,
        Deliver::Hold,
    )
    .await;
    let mut sender = Client::connect_addr(addr, &token).await.unwrap();
    assert!(matches!(
        sender
            .request(Request::SendMessage {
                to: address.clone(),
                subject: "Status test".into(),
                message: "hello".into(),
            })
            .await
            .unwrap(),
        Response::Accepted { .. }
    ));
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if let Some(ServerFrame::Status(info)) = attachment.recv().await.unwrap()
                && info.pending == 1
            {
                assert_status(&info, &address, 1, Some("human_draft"));
                break;
            }
        }
    })
    .await
    .expect("changed status within five seconds");
    // A stable attachment sends no repeated status.
    assert_no_status_frames(&mut attachment).await;
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn legacy_attachment_receives_no_status_frames() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let other = create(&mut admin, &["sh", "-c", "sleep 30"], vec![]).await;
    let mut legacy = Client::connect(dir.path())
        .await
        .unwrap()
        .attach(
            &other,
            false,
            Size { cols: 40, rows: 10 },
            AttachMode::Plain,
        )
        .await
        .unwrap();
    assert_no_status_frames(&mut legacy).await;
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn team_attachment_status_lists_sorted_members_and_exited_state() {
    use a2amx::harness::Deliver;
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let team = team_scope("demo");
    let first = generic_team_agent(&mut admin, dir.path(), "zeta", team.clone()).await;
    let second = generic_team_agent(&mut admin, dir.path(), "alpha", team.clone()).await;
    let other_team = team_scope("other");
    let other = generic_team_agent(&mut admin, dir.path(), "other", other_team).await;
    let ungrouped = create(&mut admin, &["sh", "-c", "sleep 30"], vec![]).await;
    let exited = create_session(
        &mut admin,
        NewSession {
            rows: 10,
            name: Some("dead".into()),
            deliver: Some(Deliver::Auto),
            team: Some(team),
            ..generic_session(&["sh", "-c", "exit 0"])
        },
    )
    .await;
    eventually_session(&mut admin, &exited, |session| session.exit_code.is_some()).await;

    let (_attachment, info) =
        attach_status(dir.path(), &first, false, Size { cols: 40, rows: 8 }).await;
    assert_eq!(
        info.members
            .iter()
            .map(|member| member.name.as_str())
            .collect::<Vec<_>>(),
        ["alpha", "dead", "zeta"]
    );
    assert!(
        info.members
            .iter()
            .all(|member| member.activity.is_some() || member.exited)
    );
    assert!(
        info.members
            .iter()
            .any(|member| member.id == exited && member.exited)
    );
    assert!(
        info.members
            .iter()
            .any(|member| member.id == second && !member.exited)
    );

    assert!(
        !info
            .members
            .iter()
            .any(|member| member.id == other || member.id == ungrouped)
    );
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn ungrouped_session_attach_status_has_no_members() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    generic_team_agent(&mut admin, dir.path(), "other", team_scope("other")).await;
    let ungrouped = create(&mut admin, &["sh", "-c", "sleep 30"], vec![]).await;
    let (_attachment, info) =
        attach_status(dir.path(), &ungrouped, false, Size { cols: 40, rows: 8 }).await;
    assert!(info.members.is_empty());
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn viewer_attach_receives_initial_status_frame() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let id = create(&mut admin, &["cat"], vec![]).await;
    let mut viewer = Client::connect(dir.path())
        .await
        .unwrap()
        .attach(
            &id,
            false,
            Size { cols: 40, rows: 5 },
            AttachMode::Viewer { top_rows: 0 },
        )
        .await
        .unwrap();
    assert!(matches!(next(&mut viewer).await, ServerFrame::Data(_)));
    let ServerFrame::Status(_) = next(&mut viewer).await else {
        panic!("expected initial status frame for viewer attach");
    };
    daemon.shutdown().await.unwrap();
}
