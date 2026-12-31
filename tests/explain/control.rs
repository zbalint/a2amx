use super::*;
use a2amx::client::{AttachMode, AttachOptions, BridgeLink, Client};
use a2amx::emulator::Size;
use a2amx::harness::{Deliver, Harness};
use a2amx::wire::{BridgeDown, BridgeUp, ClientFrame, ExplainInfo, NewSession, Request, Response};
use std::time::Duration;

async fn claude_explain_target(admin: &mut Client, composer: &str) -> String {
    let rules = "─".repeat(40);
    let command = format!(
        "stty raw -echo; printf '\\033[2J\\033[?2004h\\033[2;1H{rules}\\033[3;1H❯ {composer}\\033[4;1H{rules}\\033[3;3H\\033[?25h'; exec cat >/dev/null"
    );
    match admin
        .request(Request::NewSession(NewSession {
            argv: vec!["sh".into(), "-c".into(), command],
            cols: 40,
            rows: 10,
            cwd: None,
            env: vec![("A2AMX_CLAUDE_CHANNEL".into(), "1".into())],
            reset: vec![],
            control_from: vec![],
            watch: vec![],
            name: Some("target".into()),
            harness: Harness::Claude,
            deliver: Some(Deliver::Auto),
            heartbeat: None,
            activity: None,
            team: None,
            role: None,
            remote: None,
        }))
        .await
        .unwrap()
    {
        Response::Created { session } => session,
        response => panic!("unexpected target response: {response:?}"),
    }
}

async fn wait_explain(home: &Path, target: &str, matches: impl Fn(&ExplainInfo) -> bool) {
    let home = home.to_owned();
    let target = target.to_owned();
    let matches = &matches;
    common::eventually(|| {
        let home = home.clone();
        let target = target.clone();
        async move {
            let mut client = Client::connect(&home).await.ok()?;
            let response = client
                .request(Request::Explain { session: target })
                .await
                .ok()?;
            let Response::Explain { info } = response else {
                return None;
            };
            matches(&info).then_some(())
        }
    })
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn session_token_cannot_explain() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let (_session, token, address) = common::new_agent(
        &mut admin,
        dir.path(),
        Some("worker"),
        Harness::Generic,
        Deliver::Hold,
    )
    .await;
    let mut session = Client::connect_addr(address, &token).await.unwrap();
    let response = session
        .request(Request::Explain {
            session: "s1".into(),
        })
        .await
        .unwrap();
    assert_eq!(
        response,
        Response::Error {
            message: "not permitted for a session token".into()
        }
    );
    daemon.shutdown().await.unwrap();
}

async fn omp_explain_target(admin: &mut Client, home: &Path) -> (String, BridgeLink) {
    let output = home.join("target.credentials");
    let target = match admin
        .request(Request::NewSession(NewSession { argv: vec![
            "sh".into(),
            "-c".into(),
            "printf '%s\\n%s\\n' \"$A2AMX_TOKEN\" \"$A2AMX_ADDR\" > \"$OUT\"; printf '\\033[?2004h'; exec cat".into(),
        ],
        cols: 40,
        rows: 10,
        cwd: None,
        env: vec![("OUT".into(), output.to_string_lossy().into_owned())],
        reset: vec![],
        control_from: vec!["controller".into()],
        watch: vec![],
        activity: None,
        heartbeat: None,
        name: Some("target".into()),
        harness: Harness::Omp,
        deliver: Some(Deliver::Auto),
        team: None,
        role: None,
        remote: None, }))
        .await
        .unwrap()
    {
        Response::Created { session } => session,
        response => panic!("unexpected target response: {response:?}"),
    };
    let (target_token, target_address) = common::eventually(|| async {
        let text = std::fs::read_to_string(&output).ok()?;
        let mut lines = text.lines();
        let token = lines.next()?.to_owned();
        let address = lines.next()?.parse().ok()?;
        (token.len() == 64).then_some((token, address))
    })
    .await;
    let mut bridge = Client::connect_addr(target_address, &target_token)
        .await
        .unwrap()
        .bridge()
        .await
        .unwrap();
    bridge
        .send(BridgeUp::Hello {
            protocol: 1,
            omp_version: "18.4.5".into(),
            missing: vec![],
        })
        .await
        .unwrap();
    assert!(matches!(
        bridge.recv().await.unwrap(),
        Some(BridgeDown::Ready)
    ));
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
    (target, bridge)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn stale_omp_draft_preview_does_not_clear_the_hold() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let (_controller, _controller_token, _controller_address) = common::new_agent(
        &mut admin,
        dir.path(),
        Some("controller"),
        Harness::Generic,
        Deliver::Hold,
    )
    .await;
    let (target, _bridge) = omp_explain_target(&mut admin, dir.path()).await;

    let mut attachment = Client::connect(dir.path())
        .await
        .unwrap()
        .attach(
            &target,
            AttachOptions::new(Size { cols: 40, rows: 10 }, AttachMode::Plain),
        )
        .await
        .unwrap();
    attachment
        .send(ClientFrame::Input(b"x".to_vec()))
        .await
        .unwrap();
    let home = dir.path().to_owned();
    let target_id = target.clone();
    common::eventually(|| {
        let home = home.clone();
        let target = target_id.clone();
        async move {
            let mut client = Client::connect(&home).await.ok()?;
            let response = client
                .request(Request::Explain { session: target })
                .await
                .ok()?;
            let Response::Explain { info } = response else {
                return None;
            };
            (info.reset.code.as_deref() == Some("draft_present")
                && info.reset.reason.as_deref() == Some("hold human_draft"))
            .then_some(())
        }
    })
    .await;
    tokio::time::sleep(Duration::from_millis(2200)).await;

    for _ in 0..2 {
        let response = admin
            .request(Request::Explain {
                session: target.clone(),
            })
            .await
            .unwrap();
        let Response::Explain { info } = response else {
            panic!("unexpected explain response: {response:?}");
        };
        let hold = info.hold.as_ref().expect("registered session hold");
        assert_eq!(hold.reason, "human_draft");
        assert_eq!(hold.explanation, None);
        assert!(info.reset.allowed, "{info:?}");
    }
    daemon.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn claude_native_explain_reports_hold_and_stale_reset_gate() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let target = claude_explain_target(&mut admin, "").await;
    wait_explain(dir.path(), &target, |info| info.ready == Some(true)).await;

    let mut attachment = Client::connect(dir.path())
        .await
        .unwrap()
        .attach(
            &target,
            AttachOptions::new(Size { cols: 40, rows: 10 }, AttachMode::Plain),
        )
        .await
        .unwrap();
    attachment
        .send(ClientFrame::Input(b"x".to_vec()))
        .await
        .unwrap();
    wait_explain(dir.path(), &target, |info| {
        info.reset.reason.as_deref() == Some("hold human_draft")
    })
    .await;

    let Response::Explain { info } = admin
        .request(Request::Explain {
            session: target.clone(),
        })
        .await
        .unwrap()
    else {
        panic!("expected explain response");
    };
    let hold = info.hold.as_ref().expect("session hold");
    assert_eq!(hold.reason, "human_draft");
    assert_eq!(hold.explanation, None);
    assert!(!info.reset.allowed);

    tokio::time::sleep(Duration::from_millis(2200)).await;
    let Response::Explain { info } = admin
        .request(Request::Explain { session: target })
        .await
        .unwrap()
    else {
        panic!("expected explain response");
    };
    let hold = info.hold.as_ref().expect("registered session hold");
    assert_eq!(hold.reason, "human_draft");
    assert_eq!(hold.explanation, None);
    assert!(info.reset.allowed, "{info:?}");
    daemon.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn claude_native_explain_keeps_nonempty_composer_held() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let target = claude_explain_target(&mut admin, "draft").await;
    wait_explain(dir.path(), &target, |info| info.ready == Some(true)).await;

    let mut attachment = Client::connect(dir.path())
        .await
        .unwrap()
        .attach(
            &target,
            AttachOptions::new(Size { cols: 40, rows: 10 }, AttachMode::Plain),
        )
        .await
        .unwrap();
    attachment
        .send(ClientFrame::Input(b"x".to_vec()))
        .await
        .unwrap();
    wait_explain(dir.path(), &target, |info| {
        info.reset.reason.as_deref() == Some("hold human_draft")
    })
    .await;
    tokio::time::sleep(Duration::from_millis(2200)).await;

    let Response::Explain { info } = admin
        .request(Request::Explain { session: target })
        .await
        .unwrap()
    else {
        panic!("expected explain response");
    };
    let hold = info.hold.as_ref().expect("registered session hold");
    assert_eq!(hold.reason, "human_draft");
    assert_eq!(hold.explanation, None);
    assert!(!info.reset.allowed);
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn agy_background_job_explain_reports_waiting_and_cause() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let rules = "─".repeat(40);
    let command = format!(
        "stty raw -echo; printf '\\033[2J\\033[?2004h\\033[2;1H{rules}\\033[3;1H> \\033[4;1H{rules}\\033[5;1H  ● [21:48:54] sleep 60 running\\033[6;1H{rules}\\033[3;3H\\033[?25h'; exec cat >/dev/null"
    );
    let Response::Created { session } = admin
        .request(Request::NewSession(NewSession {
            argv: vec!["sh".into(), "-c".into(), command],
            cols: 40,
            rows: 10,
            cwd: None,
            env: vec![],
            reset: vec![],
            control_from: vec![],
            watch: vec![],
            name: Some("agy-wait".into()),
            harness: Harness::Agy,
            deliver: None,
            heartbeat: None,
            activity: None,
            team: None,
            role: None,
            remote: None,
        }))
        .await
        .unwrap()
    else {
        panic!("expected created response");
    };
    wait_explain(dir.path(), &session, |info| info.ready == Some(true)).await;
    tokio::time::sleep(Duration::from_millis(10_500)).await;

    let Response::Explain { info } = admin.request(Request::Explain { session }).await.unwrap()
    else {
        panic!("expected explain response");
    };
    assert_eq!(info.activity, Some(a2amx::wire::Activity::Waiting));
    assert_eq!(
        info.activity_cause.as_deref(),
        Some("background job running")
    );
    let rendered = a2amx::table::format_explain(&info);
    assert!(
        rendered.contains("activity: waiting (background job running)\n"),
        "rendered explain:\n{rendered}"
    );
    daemon.shutdown().await.unwrap();
}

async fn wait_pty_draft_registered(home: &Path, session_id: &str) {
    // List reads the channel hold directly without deliver_hold, so waiting for
    // human_draft here proves the PTY draft is registered before Explain is sampled.
    let home = home.to_owned();
    let session_id = session_id.to_owned();
    common::eventually(|| {
        let home = home.clone();
        let session_id = session_id.clone();
        async move {
            let mut client = Client::connect(&home).await.ok()?;
            let Response::Sessions { sessions } = client.request(Request::List).await.ok()? else {
                return None;
            };
            sessions
                .iter()
                .any(|s| s.id == session_id && s.hold_reason.as_deref() == Some("human_draft"))
                .then_some(())
        }
    })
    .await;
}

#[tokio::test]
async fn pty_channel_hold_and_deliver_hold_priority_in_explain() {
    let (dir, daemon) = common::start_daemon().await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let (auto_id, _, _) = common::new_agent(
        &mut admin,
        dir.path(),
        Some("auto-pty"),
        Harness::Generic,
        Deliver::Auto,
    )
    .await;
    let (hold_id, _, _) = common::new_agent(
        &mut admin,
        dir.path(),
        Some("hold-pty"),
        Harness::Generic,
        Deliver::Hold,
    )
    .await;

    for (id, expected_reason, expected_explanation) in [
        (
            &auto_id,
            "human_draft",
            "A person typed in the recipient session. Delivery resumes when they submit or release it (prefix, then r).",
        ),
        (
            &hold_id,
            "deliver_hold",
            "The recipient session only holds messages; a person must deliver by hand or restart it with automatic delivery.",
        ),
    ] {
        let mut attach = Client::connect(dir.path())
            .await
            .unwrap()
            .attach(
                id,
                AttachOptions::new(Size { cols: 40, rows: 10 }, AttachMode::Plain),
            )
            .await
            .unwrap();
        attach
            .send(ClientFrame::Input(b"x".to_vec()))
            .await
            .unwrap();
        wait_pty_draft_registered(dir.path(), id).await;
        let Response::Explain { info } = admin
            .request(Request::Explain {
                session: id.clone(),
            })
            .await
            .unwrap()
        else {
            panic!("expected explain response");
        };
        assert_eq!(
            info.hold,
            Some(a2amx::wire::HoldInfo {
                reason: expected_reason.into(),
                explanation: Some(expected_explanation.into()),
            })
        );
    }
    daemon.shutdown().await.unwrap();
}
