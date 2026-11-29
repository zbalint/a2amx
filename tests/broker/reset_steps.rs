use super::*;

async fn spawn_reset_target(
    admin: &mut Client,
    name: &str,
    harness: Harness,
    script: &str,
) -> String {
    match admin
        .request(Request::NewSession {
            argv: vec!["sh".into(), "-c".into(), script.into()],
            cols: 40,
            rows: 10,
            cwd: None,
            env: vec![],
            reset: vec![],
            control_from: vec!["controller".into()],
            watch: vec![],
            name: Some(name.into()),
            harness,
            deliver: Some(Deliver::Auto),
            heartbeat: None,
            activity: None,
            team: None,
            role: None,
            remote: None,
        })
        .await
        .unwrap()
    {
        Response::Created { session } => session,
        response => panic!("unexpected target response: {response:?}"),
    }
}

async fn send_one_reset(address: SocketAddr, token: &str, target: &str) -> (String, String) {
    let mut controller = Client::connect_addr(address, token).await.unwrap();
    match controller
        .request(Request::Reset {
            session: target.to_owned(),
        })
        .await
        .unwrap()
    {
        Response::Failed { code, message } => (code, message),
        response => panic!("unexpected reset response: {response:?}"),
    }
}

#[tokio::test]
async fn reset_unsubmitted_when_screen_becomes_not_ready_after_paste() {
    let dir = tempfile::tempdir().unwrap();
    let daemon = common::start_daemon_in(dir.path(), Some("host-a"), Limits::default()).await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let (_, controller_token, controller_addr) = common::new_agent(
        &mut admin,
        dir.path(),
        Some("controller"),
        Harness::Generic,
        Deliver::Hold,
    )
    .await;
    let target = spawn_reset_target(
        &mut admin,
        "target",
        Harness::Generic,
        "stty raw -echo; printf '\\033[?2004h'; dd bs=1 count=18 >/dev/null 2>&1; printf '\\033[?2004l'; exec cat >/dev/null",
    )
    .await;
    wait_claude_ready(dir.path(), &target).await;

    let (code, message) = send_one_reset(controller_addr, &controller_token, &target).await;
    assert_eq!(code, "held");
    assert_eq!(message, "step 1 of 1 was not submitted: screen_not_ready");

    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn reset_failed_write_when_recipient_exits_after_paste() {
    let dir = tempfile::tempdir().unwrap();
    let daemon = common::start_daemon_in(dir.path(), Some("host-a"), Limits::default()).await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let (_, controller_token, controller_addr) = common::new_agent(
        &mut admin,
        dir.path(),
        Some("controller"),
        Harness::Generic,
        Deliver::Hold,
    )
    .await;
    let target = spawn_reset_target(
        &mut admin,
        "target",
        Harness::Generic,
        "stty raw -echo; printf '\\033[?2004h'; dd bs=1 count=18 >/dev/null 2>&1",
    )
    .await;
    wait_claude_ready(dir.path(), &target).await;

    let (code, message) = send_one_reset(controller_addr, &controller_token, &target).await;
    assert_eq!(code, "write_failed");
    assert_eq!(
        message,
        "step 1 of 1 failed: recipient exited during delivery"
    );

    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn reset_exited_when_session_exits_during_step_settle() {
    let dir = tempfile::tempdir().unwrap();
    let daemon = common::start_daemon_in(dir.path(), Some("host-a"), Limits::default()).await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let (_, controller_token, controller_addr) = common::new_agent(
        &mut admin,
        dir.path(),
        Some("controller"),
        Harness::Generic,
        Deliver::Hold,
    )
    .await;
    let target = spawn_reset_target(
        &mut admin,
        "target",
        Harness::Generic,
        "printf '\\033[?2004h'; IFS= read -r _",
    )
    .await;
    wait_claude_ready(dir.path(), &target).await;

    let (code, message) = send_one_reset(controller_addr, &controller_token, &target).await;
    assert_eq!(code, "exited");
    assert_eq!(message, "session exited during step 1 of 1");

    daemon.shutdown().await.unwrap();
}
