use super::*;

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
    tokio::time::timeout(Duration::from_secs(30), async {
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
    .expect("changed status within thirty seconds");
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
            AttachOptions::new(Size { cols: 40, rows: 10 }, AttachMode::Plain),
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
    generic_team_agent(&mut admin, dir.path(), "other", other_team).await;
    create(&mut admin, &["sh", "-c", "sleep 30"], vec![]).await;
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
            .map(|member| (member.name.as_str(), member.id.as_str(), member.exited))
            .collect::<Vec<_>>(),
        [
            ("alpha", second.as_str(), false),
            ("dead", exited.as_str(), true),
            ("zeta", first.as_str(), false),
        ]
    );
    assert!(
        info.members
            .iter()
            .all(|member| member.activity.is_some() || member.exited)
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
            AttachOptions::new(
                Size { cols: 40, rows: 5 },
                AttachMode::Viewer { top_rows: 0 },
            ),
        )
        .await
        .unwrap();
    assert!(matches!(next(&mut viewer).await, ServerFrame::Data(_)));
    let ServerFrame::Status(_) = next(&mut viewer).await else {
        panic!("expected initial status frame for viewer attach");
    };
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn attach_status_reports_the_quota_a_session_reported() {
    use a2amx::harness::{Deliver, Harness};
    use a2amx::wire::{QuotaInfo, QuotaWindow};

    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let (id, token, addr) = common::new_agent(
        &mut admin,
        dir.path(),
        Some("agent-review"),
        Harness::Claude,
        Deliver::Hold,
    )
    .await;
    let mut reporter = Client::connect_addr(addr, &token).await.unwrap();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let response = reporter
        .request(Request::ReportQuota {
            five_hour: Some(QuotaWindow {
                left: 77,
                resets_at: now + 3600,
            }),
            weekly: None,
        })
        .await
        .unwrap();
    assert!(
        matches!(response, Response::Ok),
        "expected Ok response, got {response:?}"
    );

    let (_attachment, info) =
        attach_status(dir.path(), &id, false, Size { cols: 40, rows: 10 }).await;
    assert_eq!(
        info.quota,
        Some(QuotaInfo {
            five_hour_left: Some(77),
            weekly_left: None,
            limit_reached: false,
        })
    );
    daemon.shutdown().await.unwrap();
}
