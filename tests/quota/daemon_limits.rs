use super::*;

const EXHAUSTED_SCRIPT: &str = "printf '\\033[24;1H5h 0%% left 7d 80%% left'; exec sleep 30";
const HEALTHY_SCRIPT: &str = "printf '\\033[24;1H5h 30%% left'; exec sleep 30";
const OMP_EXHAUSTED_SCRIPT: &str =
    "printf '\\033[41;1H  Error: Codex error event: x (code=usage_limit_reached)'; exec sleep 30";
const OMP_HEALTHY_SCRIPT: &str = "printf '\\033[41;1H ready'; exec sleep 30";

/// Screen the OMP fixtures are drawn for (their scripts paint row 41).
const OMP_SCREEN: Size = Size {
    cols: 169,
    rows: 51,
};

async fn status_line_session(
    admin: &mut Client,
    name: &str,
    harness: Harness,
    script: &str,
) -> String {
    status_line_session_sized(admin, name, harness, script, Size { cols: 80, rows: 24 }).await
}

async fn status_line_session_sized(
    admin: &mut Client,
    name: &str,
    harness: Harness,
    script: &str,
    size: Size,
) -> String {
    let response = admin
        .request(Request::NewSession(NewSession {
            argv: vec!["sh".into(), "-c".into(), script.into()],
            cols: size.cols,
            rows: size.rows,
            cwd: None,
            env: vec![],
            reset: vec![],
            control_from: vec![],
            watch: vec![],
            name: Some(name.to_owned()),
            harness,
            deliver: Some(Deliver::Hold),
            heartbeat: None,
            activity: None,
            team: None,
            role: None,
            remote: None,
        }))
        .await
        .unwrap();
    let Response::Created { session } = response else {
        panic!("session creation failed: {response:?}");
    };
    session
}

/// Sends one message and returns what the daemon's acceptance says about the recipient:
/// its hold reason and its quota notice.
async fn send_to(sender: &mut Client, to: &str) -> (Option<String>, Option<String>) {
    let response = sender
        .request(Request::SendMessage {
            to: to.into(),
            subject: "s".into(),
            message: "m".into(),
        })
        .await
        .unwrap();
    let Response::Accepted {
        recipient_hold,
        recipient_quota,
        ..
    } = response
    else {
        panic!("expected accepted, got {response:?}");
    };
    (recipient_hold, recipient_quota)
}

#[tokio::test]
async fn list_and_list_agents_report_a_claude_session_quota() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let id = status_line_session(
        &mut admin,
        "agent-claude",
        Harness::Claude,
        EXHAUSTED_SCRIPT,
    )
    .await;

    let quota = quota_of(&mut admin, &id).await;

    assert_eq!(
        quota,
        QuotaInfo {
            five_hour_left: Some(0),
            weekly_left: Some(80),
            ..Default::default()
        }
    );
    let Response::Agents { agents, .. } = admin.request(Request::ListAgents).await.unwrap() else {
        panic!("list_agents failed");
    };
    let agent = agents
        .iter()
        .find(|a| a.address.starts_with("agent-claude@"))
        .unwrap();
    assert_eq!(agent.quota, Some(quota));
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn list_and_list_agents_report_an_omp_limit() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let omp = status_line_session_sized(
        &mut admin,
        "agent-omp",
        Harness::Omp,
        OMP_EXHAUSTED_SCRIPT,
        OMP_SCREEN,
    )
    .await;
    let generic = status_line_session_sized(
        &mut admin,
        "agent-plain-omp",
        Harness::Generic,
        OMP_EXHAUSTED_SCRIPT,
        OMP_SCREEN,
    )
    .await;

    let omp_summary = summary(&mut admin, &omp).await;
    assert_eq!((omp_summary.cols, omp_summary.rows), (169, 51));

    let quota = quota_of(&mut admin, &omp).await;
    assert_eq!(
        quota,
        QuotaInfo {
            limit_reached: true,
            ..Default::default()
        }
    );
    let Response::Agents { agents, .. } = admin.request(Request::ListAgents).await.unwrap() else {
        panic!("list_agents failed");
    };
    let agent = agents
        .iter()
        .find(|a| a.address.starts_with("agent-omp@"))
        .unwrap();
    assert_eq!(agent.quota, Some(quota));
    assert_eq!(agent.harness, Harness::Omp);
    assert_eq!(agent.cwd, None);
    assert_eq!(summary(&mut admin, &generic).await.quota, None);
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn generic_sessions_report_no_quota() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let claude = status_line_session(
        &mut admin,
        "agent-claude",
        Harness::Claude,
        EXHAUSTED_SCRIPT,
    )
    .await;
    let generic = status_line_session(
        &mut admin,
        "agent-plain",
        Harness::Generic,
        EXHAUSTED_SCRIPT,
    )
    .await;
    // The Claude session drawing its line proves the generic one had time to draw too.
    quota_of(&mut admin, &claude).await;

    assert_eq!(summary(&mut admin, &generic).await.quota, None);
    daemon.shutdown().await.unwrap();
}

/// Sends one message to an exhausted recipient and one to a healthy peer from a
/// fresh holding sender, checks that the healthy peer has no notice and that
/// acceptance and session holds match, and returns the exhausted peer's notice.
async fn notice_without_hold_change(
    admin: &mut Client,
    root: &Path,
    exhausted: (&str, &str),
    healthy: (&str, &str),
) -> Option<String> {
    let (exhausted_id, exhausted_address) = exhausted;
    let (healthy_id, healthy_address) = healthy;
    let (_, token, address) = common::new_agent(
        admin,
        root,
        Some("agent-sender"),
        Harness::Generic,
        Deliver::Hold,
    )
    .await;
    let mut sender = Client::connect_addr(address, &token).await.unwrap();

    let (exhausted_hold, exhausted_quota) = send_to(&mut sender, exhausted_address).await;
    let (healthy_hold, healthy_quota) = send_to(&mut sender, healthy_address).await;

    assert_eq!(healthy_quota, None);
    assert_eq!(exhausted_hold, healthy_hold);
    assert_eq!(
        summary(admin, exhausted_id).await.hold_reason,
        summary(admin, healthy_id).await.hold_reason
    );
    exhausted_quota
}

#[tokio::test]
async fn send_message_reports_an_exhausted_recipient_and_delivery_is_unchanged() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let exhausted =
        status_line_session(&mut admin, "agent-out", Harness::Claude, EXHAUSTED_SCRIPT).await;
    let healthy =
        status_line_session(&mut admin, "agent-ok", Harness::Claude, HEALTHY_SCRIPT).await;
    quota_of(&mut admin, &exhausted).await;
    quota_of(&mut admin, &healthy).await;

    let notice = notice_without_hold_change(
        &mut admin,
        dir.path(),
        (&exhausted, "agent-out@host-a"),
        (&healthy, "agent-ok@host-a"),
    )
    .await;

    assert_eq!(notice.as_deref(), Some("5h quota exhausted"));
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn send_message_reports_omp_limit_without_changing_delivery() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let exhausted = status_line_session_sized(
        &mut admin,
        "agent-omp-out",
        Harness::Omp,
        OMP_EXHAUSTED_SCRIPT,
        OMP_SCREEN,
    )
    .await;
    let healthy = status_line_session_sized(
        &mut admin,
        "agent-omp-ok",
        Harness::Omp,
        OMP_HEALTHY_SCRIPT,
        OMP_SCREEN,
    )
    .await;
    quota_of(&mut admin, &exhausted).await;

    let notice = notice_without_hold_change(
        &mut admin,
        dir.path(),
        (&exhausted, "agent-omp-out@host-a"),
        (&healthy, "agent-omp-ok@host-a"),
    )
    .await;

    assert_eq!(notice.as_deref(), Some("usage quota exhausted"));
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn send_message_reports_an_exhausted_recipient_with_automatic_delivery_without_a_hold() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let response = admin
        .request(Request::NewSession(NewSession {
            cols: 80,
            rows: 24,
            harness: Harness::Claude,
            deliver: Some(Deliver::Auto),
            ..common::new_session(Some("agent-auto"), &["sh", "-c", EXHAUSTED_SCRIPT])
        }))
        .await
        .unwrap();
    let Response::Created { session: exhausted } = response else {
        panic!("session creation failed: {response:?}");
    };
    quota_of(&mut admin, &exhausted).await;
    let (_, token, address) = common::new_agent(
        &mut admin,
        dir.path(),
        Some("agent-sender"),
        Harness::Generic,
        Deliver::Hold,
    )
    .await;
    let mut sender = Client::connect_addr(address, &token).await.unwrap();

    let (hold, quota) = send_to(&mut sender, "agent-auto@host-a").await;

    assert_eq!(hold, None);
    assert_eq!(quota.as_deref(), Some("5h quota exhausted"));
    daemon.shutdown().await.unwrap();
}

// The quota text stays on the screen after the exit, so only the exit guard in
// `session_quota` keeps an exited session at no quota.
#[tokio::test]
async fn exited_claude_session_reports_no_quota() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let id = status_line_session(
        &mut admin,
        "agent-claude-exited",
        Harness::Claude,
        "printf '\\033[24;1H5h 0%% left 7d 80%% left'; exit 0",
    )
    .await;

    let exited = tokio::time::timeout(Duration::from_secs(30), async {
        loop {
            let latest = summary(&mut admin, &id).await;
            if latest.exit_code.is_some() {
                return latest;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    })
    .await
    .unwrap();
    assert_eq!(exited.exit_code, Some(0));
    assert_eq!(exited.quota, None);
    daemon.shutdown().await.unwrap();
}
