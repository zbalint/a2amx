use super::*;

// Matches the 2 s STALE_DRAFT_MARGIN in src/session/reset.rs plus slack.
const STALE_DRAFT_MARGIN_WAIT: Duration = Duration::from_millis(2200);

async fn sleep_past_stale_draft_margin(since: std::time::Instant) {
    tokio::time::sleep(STALE_DRAFT_MARGIN_WAIT.saturating_sub(since.elapsed())).await;
}

async fn reset_failed(controller: &mut Client, target: &str) -> (String, String) {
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

fn accepted_id(response: Response) -> String {
    match response {
        Response::Accepted { id, .. } => id,
        response => panic!("unexpected send response: {response:?}"),
    }
}

async fn wait_explain(
    home: &Path,
    target: &str,
    predicate: impl Fn(&a2amx::wire::ExplainInfo) -> bool,
) {
    common::eventually(|| async {
        let mut admin = Client::connect(home).await.ok()?;
        let Response::Explain { info } = admin
            .request(Request::Explain {
                session: target.to_owned(),
            })
            .await
            .ok()?
        else {
            return None;
        };
        predicate(&info).then_some(())
    })
    .await;
}

async fn capture_envelope(capture: &Path, count: usize) -> String {
    common::eventually(|| async {
        let raw = std::fs::read_to_string(capture).ok()?;
        let mut envs = raw
            .split("\x1b[200~")
            .skip(1)
            .filter_map(|part| part.split_once("\x1b[201~").map(|(env, _)| env.to_owned()));
        let mut picked = None;
        for _ in 0..count {
            picked = Some(envs.next()?);
        }
        picked
    })
    .await
}

async fn spawn_claude_capture_target(
    admin: &mut Client,
    dir: &Path,
) -> (String, String, std::path::PathBuf) {
    let out = tempfile::NamedTempFile::new_in(dir).unwrap();
    let capture = dir.join("captured_stdin");
    let screen = claude_ready_screen("");
    let script = format!(
        "stty raw -echo; printf '%s\\n%s\\n' \"$A2AMX_TOKEN\" \"$A2AMX_ADDR\" > \"{}\"; {screen}; exec tee \"{}\" >/dev/null",
        out.path().display(),
        capture.display(),
    );
    let target = spawn_reset_target(admin, Harness::Claude, &script, &[]).await;
    let token = common::eventually(|| async {
        let text = std::fs::read_to_string(out.path()).ok()?;
        let token = text.lines().next()?.to_owned();
        (token.len() == 64).then_some(token)
    })
    .await;
    (target, token, capture)
}

async fn start_omp_esc_hold(
    dir: &Path,
    daemon: &a2amx::daemon::Daemon,
    idle: bool,
) -> (String, BridgeLink, Client, String, std::time::Instant) {
    let mut admin = Client::connect(dir).await.unwrap();
    let (target, mut bridge, controller_addr, controller_token, target_token) =
        omp_reset_target(&mut admin, dir, daemon.addrs()[0]).await;
    bridge
        .send(BridgeUp::State {
            idle,
            pending: false,
            draft: false,
            queue: None,
            host_pending: None,
            provider: None,
        })
        .await
        .unwrap();

    let mut attachment = Client::connect(dir)
        .await
        .unwrap()
        .attach(
            &target,
            false,
            Size { cols: 40, rows: 10 },
            AttachMode::Plain,
        )
        .await
        .unwrap();
    attachment
        .send(ClientFrame::Input(vec![0x1b]))
        .await
        .unwrap();
    let esc_at = std::time::Instant::now();
    wait_explain(dir, &target, |info| {
        info.hold.as_ref().map(|h| h.reason.as_str()) == Some("human_draft")
    })
    .await;
    let controller = Client::connect_addr(controller_addr, &controller_token)
        .await
        .unwrap();
    (target, bridge, controller, target_token, esc_at)
}

fn two_step_claude_script(marker: &Path, ready_flag: &Path) -> String {
    let screen = claude_ready_screen("");
    format!(
        "stty raw -echo; {screen}; dd bs=1 count=17 >/dev/null 2>&1; dd bs=1 count=17 >/dev/null 2>&1; : > '{}'; printf '\\033[?2004l'; while [ ! -f '{}' ]; do sleep 0.05; done; {screen}; stty sane; exec cat >/dev/null",
        marker.display(),
        ready_flag.display(),
    )
}

#[tokio::test]
async fn reset_unsubmitted_envelope_hold_is_never_stale() {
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
    let ready_flag = dir.path().join("ready");
    let screen = claude_ready_screen("");
    let script = format!(
        "stty raw -echo; {screen}; dd bs=1 count=18 >/dev/null 2>&1; printf '\\033[?2004l'; while [ ! -f '{}' ]; do sleep 0.05; done; {screen}; stty sane; exec cat >/dev/null",
        ready_flag.display()
    );
    // Claude is required because Generic never treats any hold as a stale draft.
    let target = spawn_reset_target(&mut admin, Harness::Claude, &script, &[]).await;
    wait_claude_ready(dir.path(), &target).await;

    let mut controller = Client::connect_addr(controller_addr, &controller_token)
        .await
        .unwrap();
    let (code, message) = reset_failed(&mut controller, &target).await;
    assert_eq!(code, "held");
    assert_eq!(message, "step 1 of 1 was not submitted: screen_not_ready");

    std::fs::write(&ready_flag, b"").unwrap();
    wait_claude_ready(dir.path(), &target).await;

    let (code, message) = reset_failed(&mut controller, &target).await;
    assert_eq!(code, "held");
    assert_eq!(
        message,
        "reset gate rejected step 1 of 1: hold unsubmitted_envelope"
    );

    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn reset_corrupted_submissions_hold_is_never_stale() {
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
    let mut controller = Client::connect_addr(controller_addr, &controller_token)
        .await
        .unwrap();
    let (target, target_token, capture) = spawn_claude_capture_target(&mut admin, dir.path()).await;
    wait_claude_ready(dir.path(), &target).await;
    let mut target_client = Client::connect_addr(daemon.addrs()[0], &target_token)
        .await
        .unwrap();

    let m1 = accepted_id(send(&mut controller, "target@host-a", "test", "first").await);
    wait_status(&mut admin, &m1, |m| m.state == "submitted").await;
    let env1 = capture_envelope(&capture, 1).await;
    // Corrupt inside the envelope so strip_envelopes returns None and restore stays None.
    let corrupted1 = env1.replacen("controller@host-a", "controller@host-aX", 1);

    // Report corrupted1 twice to retire m1 (MAX_MESSAGE_REJECTIONS = 2) before sending m2.
    let verdict = target_client
        .request(Request::ReportPrompt {
            prompt: corrupted1.clone(),
        })
        .await
        .unwrap();
    assert!(matches!(verdict, Response::PromptVerdict { ref verdict, .. } if verdict == "block"));

    let _ = capture_envelope(&capture, 2).await;
    wait_status(&mut admin, &m1, |m| m.state == "submitted").await;
    let verdict = target_client
        .request(Request::ReportPrompt { prompt: corrupted1 })
        .await
        .unwrap();
    assert!(matches!(verdict, Response::PromptVerdict { ref verdict, .. } if verdict == "block"));

    let m2 = accepted_id(send(&mut controller, "target@host-a", "test", "second").await);
    wait_status(&mut admin, &m2, |m| m.state == "submitted").await;
    let env2 = capture_envelope(&capture, 3).await;
    // The third corruption also leaves restore as None so the mutant is not blocked by restore.is_none().
    let corrupted2 = env2.replacen("controller@host-a", "controller@host-aX", 1);
    let verdict = target_client
        .request(Request::ReportPrompt { prompt: corrupted2 })
        .await
        .unwrap();
    assert!(matches!(verdict, Response::PromptVerdict { ref verdict, .. } if verdict == "block"));

    let (code, message) = reset_failed(&mut admin, &target).await;
    assert_eq!(code, "held");
    assert_eq!(
        message,
        "reset gate rejected step 1 of 1: hold corrupted_submissions"
    );

    let _ = admin
        .request(Request::Kill {
            session: target,
            now: true,
        })
        .await;
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn reset_restored_draft_hold_is_never_stale_on_omp() {
    let dir = tempfile::tempdir().unwrap();
    let daemon = common::start_daemon_in(dir.path(), Some("host-a"), Limits::default()).await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    // OMP never restores drafts; Claude PtyChannel::prepare consumes restore as soon as ready.
    let (target, mut bridge, controller_addr, controller_token, target_token) =
        omp_reset_target(&mut admin, dir.path(), daemon.addrs()[0]).await;
    bridge
        .send(BridgeUp::State {
            idle: true,
            pending: false,
            draft: false,
            queue: None,
            host_pending: None,
            provider: None,
        })
        .await
        .unwrap();

    let mut controller = Client::connect_addr(controller_addr, &controller_token)
        .await
        .unwrap();
    let _id = accepted_id(send(&mut controller, "target@host-a", "test", "hello").await);
    let Some(BridgeDown::Deliver { envelope, .. }) = bridge.recv().await.unwrap() else {
        panic!("expected BridgeDown::Deliver");
    };

    let mut target_client = Client::connect_addr(daemon.addrs()[0], &target_token)
        .await
        .unwrap();
    let verdict = target_client
        .request(Request::ReportPrompt {
            prompt: format!("{envelope} my draft"),
        })
        .await
        .unwrap();
    assert!(matches!(verdict, Response::PromptVerdict { ref verdict, .. } if verdict == "block"));

    let (code, message) = reset_failed(&mut controller, &target).await;
    assert_eq!(code, "draft_present");
    assert_eq!(message, "reset gate rejected step 1 of 1: hold human_draft");

    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn reset_omp_disconnected_bridge_preserves_human_draft_hold() {
    let dir = tempfile::tempdir().unwrap();
    let daemon = common::start_daemon_in(dir.path(), Some("host-a"), Limits::default()).await;
    let idle = true;
    let (target, bridge, mut controller, target_token, esc_at) =
        start_omp_esc_hold(dir.path(), &daemon, idle).await;

    drop(bridge);
    // Sync point: accepted only after the old link is gone; without Hello connected stays false.
    let _probe = common::eventually(|| async {
        Client::connect_addr(daemon.addrs()[0], &target_token)
            .await
            .ok()?
            .bridge()
            .await
            .ok()
    })
    .await;

    sleep_past_stale_draft_margin(esc_at).await;

    let (code, message) = reset_failed(&mut controller, &target).await;
    assert_eq!(code, "draft_present");
    assert_eq!(message, "reset gate rejected step 1 of 1: hold human_draft");

    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn reset_omp_busy_preserves_human_draft_hold() {
    let dir = tempfile::tempdir().unwrap();
    let daemon = common::start_daemon_in(dir.path(), Some("host-a"), Limits::default()).await;
    let idle = false;
    let (target, _bridge, mut controller, _target_token, esc_at) =
        start_omp_esc_hold(dir.path(), &daemon, idle).await;

    sleep_past_stale_draft_margin(esc_at).await;

    let (code, message) = reset_failed(&mut controller, &target).await;
    assert_eq!(code, "draft_present");
    assert_eq!(message, "reset gate rejected step 1 of 1: hold human_draft");

    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn reset_stale_draft_clears_during_final_step_wait() {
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
    let marker = dir.path().join("step2_seen");
    let ready_flag = dir.path().join("ready");
    let script = two_step_claude_script(&marker, &ready_flag);
    let target = spawn_reset_target(&mut admin, Harness::Claude, &script, &["/one", "/two"]).await;
    wait_claude_ready(dir.path(), &target).await;

    let mut attachment = Client::connect(dir.path())
        .await
        .unwrap()
        .attach(
            &target,
            false,
            Size { cols: 40, rows: 10 },
            AttachMode::Plain,
        )
        .await
        .unwrap();

    let mut controller = Client::connect_addr(controller_addr, &controller_token)
        .await
        .unwrap();
    let target_name = target.clone();
    let reset_task = tokio::spawn(async move {
        controller
            .request(Request::Reset {
                session: target_name,
            })
            .await
            .unwrap()
    });

    common::eventually(|| async { marker.exists().then_some(()) }).await;
    attachment
        .send(ClientFrame::Input(vec![0x1b]))
        .await
        .unwrap();
    let esc_at = std::time::Instant::now();
    wait_explain(dir.path(), &target, |info| {
        info.activity_cause.as_deref() == Some("held: human_draft")
    })
    .await;
    sleep_past_stale_draft_margin(esc_at).await;
    std::fs::write(&ready_flag, b"").unwrap();

    let response = reset_task.await.unwrap();
    assert!(
        matches!(response, Response::Reset { steps: 2 }),
        "{response:?}"
    );

    // Read info.hold after reset because reset_gate_decision gives the same reply on the mutant.
    let Response::Explain { info } = admin
        .request(Request::Explain { session: target })
        .await
        .unwrap()
    else {
        panic!("expected Explain response");
    };
    assert!(info.hold.is_none(), "{:?}", info.hold);

    daemon.shutdown().await.unwrap();
}
