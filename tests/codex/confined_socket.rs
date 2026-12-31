use super::*;
use std::path::Path;

fn skip_without_bwrap() {
    assert!(
        std::env::var_os("A2AMX_REQUIRE_BWRAP").is_none(),
        "bubblewrap is required for this test"
    );
}

async fn confined_daemon() -> Option<(TempDir, Daemon)> {
    let started = common::start_confined_daemon().await;
    if started.is_none() {
        skip_without_bwrap();
    }
    started
}

fn fake_codex(cwd: &Path) -> PathBuf {
    let program = cwd.join("codex");
    std::fs::write(&program, FAKE_CODEX).unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    program
}

fn codex_request(program: &Path, cwd: &Path, name: &str, extra_env: &[(&str, &str)]) -> Request {
    let mut env = vec![
        ("ARGS_DIR".into(), cwd.to_string_lossy().into_owned()),
        ("PATH".into(), std::env::var("PATH").unwrap_or_default()),
    ];
    env.extend(
        extra_env
            .iter()
            .map(|(key, value)| ((*key).into(), (*value).into())),
    );
    Request::Confine {
        confine: ConfineRequest::default(),
        request: Box::new(Request::NewSession(NewSession {
            argv: vec![program.to_string_lossy().into_owned()],
            cols: 40,
            rows: 10,
            cwd: Some(cwd.to_string_lossy().into_owned()),
            env,
            name: Some(name.into()),
            harness: Harness::Codex,
            ..NewSession::default()
        })),
    }
}

async fn wait_for_app_link(socket_dir: &Path) {
    let app_link = socket_dir.join("app.sock");
    common::eventually(|| async {
        std::fs::symlink_metadata(&app_link)
            .ok()
            .filter(|metadata| metadata.file_type().is_symlink())
            .map(|_| ())
    })
    .await;
}

struct ConfinedCodex {
    fake: FakeCodex,
    _daemon: Daemon,
    state_dir: TempDir,
    cwd: PathBuf,
    _work: TempDir,
    sender_token: String,
    sender_addr: SocketAddr,
}

impl ConfinedCodex {
    async fn start_with(
        name: &str,
        extra_env: &[(&str, &str)],
        configure: impl FnOnce(&FakeCodex),
    ) -> Option<Self> {
        let (state_dir, daemon) = confined_daemon().await?;
        let mut admin = Client::connect(state_dir.path()).await.unwrap();
        let (_, sender_token, sender_addr) = common::new_agent(
            &mut admin,
            state_dir.path(),
            Some("sender"),
            Harness::Generic,
            Deliver::Hold,
        )
        .await;
        let work = tempfile::tempdir().unwrap();
        let cwd = work.path().join("workspace");
        std::fs::create_dir_all(&cwd).unwrap();
        let program = fake_codex(&cwd);
        let request = codex_request(&program, &cwd, name, extra_env);
        let socket_dir = state_dir.path().join("run/codex/s2/sock");
        std::fs::create_dir_all(&socket_dir).unwrap();
        let created = tokio::spawn(async move { admin.request(request).await.unwrap() });
        wait_for_app_link(&socket_dir).await;
        let fake = FakeCodex::bind(&socket_dir.join("fake"));
        configure(&fake);
        let response = created.await.unwrap();
        assert!(matches!(response, Response::Created { .. }), "{response:?}");
        Some(Self {
            fake,
            _daemon: daemon,
            state_dir,
            cwd,
            _work: work,
            sender_token,
            sender_addr,
        })
    }

    async fn start_agent_impl() -> Option<Self> {
        Self::start_with(
            "agent-impl",
            &[("FAKE_CONFINED", "1"), ("A2AMX_NO_AUTHORIZE_PEERS", "1")],
            |fake| {
                fake.set_threads(&[("thread-1", idle())]);
                fake.auto_enter(true);
            },
        )
        .await
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn confined_codex_replaces_stale_links_in_a_private_socket_dir() {
    let Some((state_dir, daemon)) = confined_daemon().await else {
        return;
    };
    let mut admin = Client::connect(state_dir.path()).await.unwrap();
    let _ = common::new_agent(
        &mut admin,
        state_dir.path(),
        Some("sender"),
        Harness::Generic,
        Deliver::Hold,
    )
    .await;
    let work = tempfile::tempdir().unwrap();
    let cwd = work.path().join("workspace");
    std::fs::create_dir_all(&cwd).unwrap();
    let program = fake_codex(&cwd);
    let request = codex_request(
        &program,
        &cwd,
        "agent-impl",
        &[("FAKE_CONFINED", "1"), ("A2AMX_NO_AUTHORIZE_PEERS", "1")],
    );
    let session_dir = state_dir.path().join("run/codex/s2");
    let socket_dir = session_dir.join("sock");
    std::fs::create_dir_all(&socket_dir).unwrap();
    symlink("/tmp", session_dir.join("stale")).unwrap();
    symlink("/tmp", socket_dir.join("stale")).unwrap();
    let created = tokio::spawn(async move { admin.request(request).await.unwrap() });
    wait_for_app_link(&socket_dir).await;
    assert!(std::fs::symlink_metadata(session_dir.join("stale")).is_err());
    assert!(std::fs::symlink_metadata(socket_dir.join("stale")).is_err());
    for path in [&session_dir, &socket_dir] {
        let mode = std::fs::symlink_metadata(path)
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o700);
    }
    let fake = FakeCodex::bind(&socket_dir.join("fake"));
    fake.set_threads(&[("thread-1", idle())]);
    fake.auto_enter(true);
    let response = created.await.unwrap();
    assert!(matches!(response, Response::Created { .. }), "{response:?}");
    drop(fake);
    drop(daemon);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn confined_codex_app_server_gets_the_confinement_notice_cwd_and_remote_args() {
    let Some(codex) = ConfinedCodex::start_agent_impl().await else {
        return;
    };
    let server_args = common::eventually(|| async {
        complete(&codex.cwd.join("server.args"))
            .map(|text| text.lines().map(str::to_owned).collect::<Vec<_>>())
    })
    .await;
    let instructions: Vec<_> = server_args
        .iter()
        .filter(|argument| argument.starts_with("developer_instructions="))
        .collect();
    assert_eq!(instructions.len(), 1);
    let notice: String = serde_json::from_str(
        instructions[0]
            .strip_prefix("developer_instructions=")
            .expect("developer instructions prefix"),
    )
    .expect("JSON notice");
    assert!(notice.starts_with("This session is confined.\n"));
    assert!(!notice.contains(a2amx::harness::PEER_AUTHORIZATION_PROMPT));
    let expected_notice = a2amx::confine::notice(
        &a2amx::confine::plan(
            &ConfineRequest::default(),
            Harness::Codex,
            &codex.cwd,
            &Host {
                home: PathBuf::from(std::env::var_os("HOME").expect("HOME")),
                layout: a2amx::layout::Layout::new(codex.state_dir.path().to_path_buf()),
                runtime_dir: PathBuf::from(
                    std::env::var_os("XDG_RUNTIME_DIR").expect("XDG_RUNTIME_DIR"),
                ),
            },
        )
        .expect("expected Codex plan"),
    );
    assert_eq!(notice, expected_notice);
    let server_cwd = common::eventually(|| async { complete(&codex.cwd.join("server.cwd")) }).await;
    assert_eq!(server_cwd.trim(), codex.cwd.to_string_lossy());
    let tui_cwd = common::eventually(|| async { complete(&codex.cwd.join("tui.cwd")) }).await;
    assert_eq!(tui_cwd.trim(), codex.cwd.to_string_lossy());
    let guest_socket = format!(
        "unix:///tmp/codex-daemon-{}/app.sock",
        rustix::process::geteuid().as_raw()
    );
    let tui_args = common::eventually(|| async { complete(&codex.cwd.join("tui.args")) }).await;
    assert_eq!(tui_args, format!("--remote\n{guest_socket}\n"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn confined_codex_runs_in_a_private_pid_namespace_that_ends_with_the_session() {
    let Some(codex) = ConfinedCodex::start_agent_impl().await else {
        return;
    };
    let host_pidns = std::fs::read_link("/proc/self/ns/pid")
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let server_ns =
        common::eventually(|| async { complete(&codex.cwd.join("server.pidns")) }).await;
    assert_ne!(server_ns.trim(), host_pidns);
    let tui_ns = common::eventually(|| async { complete(&codex.cwd.join("tui.pidns")) }).await;
    assert_ne!(tui_ns.trim(), host_pidns);
    let mut admin = Client::connect(codex.state_dir.path()).await.unwrap();
    let killed = admin
        .request(Request::Kill {
            session: "s2".into(),
            now: true,
        })
        .await
        .unwrap();
    assert!(matches!(killed, Response::Ok));
    common::eventually(|| async {
        let response = Client::connect(codex.state_dir.path())
            .await
            .unwrap()
            .request(Request::List)
            .await
            .unwrap();
        match response {
            Response::Sessions { sessions }
                if !sessions
                    .iter()
                    .any(|session| session.harness == Harness::Codex) =>
            {
                Some(())
            }
            _ => None,
        }
    })
    .await;
    common::eventually(|| async {
        let alive = std::fs::read_dir("/proc")
            .ok()
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| name.bytes().all(|byte| byte.is_ascii_digit()))
            .any(|pid| {
                std::fs::read_link(format!("/proc/{pid}/ns/pid"))
                    .ok()
                    .is_some_and(|namespace| {
                        let ns = namespace.to_string_lossy();
                        ns.trim() == server_ns.trim() || ns.trim() == tui_ns.trim()
                    })
            });
        (!alive).then_some(())
    })
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn confined_codex_delivers_a_message_to_the_confined_app_server() {
    let Some(codex) = ConfinedCodex::start_agent_impl().await else {
        return;
    };
    let mut sender = Client::connect_addr(codex.sender_addr, &codex.sender_token)
        .await
        .unwrap();
    let Response::Accepted { id, .. } = sender
        .request(Request::SendMessage {
            to: "agent-impl@host-a".into(),
            subject: "Parser issue".into(),
            message: BODY.into(),
        })
        .await
        .unwrap()
    else {
        panic!("message was not accepted");
    };
    let submitted = common::eventually(|| async {
        let response = Client::connect(codex.state_dir.path())
            .await
            .unwrap()
            .request(Request::MessageStatus { id: id.clone() })
            .await
            .unwrap();
        match response {
            Response::Status { message } if message.state == "submitted" => Some(message),
            _ => None,
        }
    })
    .await;
    assert_eq!(submitted.state, "submitted");
    common::eventually(|| async {
        codex
            .fake
            .turn_starts()
            .first()
            .filter(|turn| turn.text.contains(BODY))
            .map(|_| ())
    })
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn confined_codex_plan_failure_does_not_start_app_server() {
    let Some((state_dir, daemon)) = confined_daemon().await else {
        return;
    };
    let mut admin = Client::connect(state_dir.path()).await.unwrap();
    let work = tempfile::tempdir().unwrap();
    let marker = work.path().join("started");
    let fake = work.path().join("codex");
    std::fs::write(&fake, "#!/bin/sh\nprintf started > \"$MARKER\"\nexit 0\n").unwrap();
    std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
    let fake_path = fake.to_string_lossy().into_owned();
    let marker_path = marker.to_string_lossy().into_owned();
    let response = admin
        .request(Request::Confine {
            confine: ConfineRequest {
                write: vec!["relative".into()],
                ..ConfineRequest::default()
            },
            request: Box::new(Request::NewSession(NewSession {
                argv: vec![fake_path],
                cols: 40,
                rows: 10,
                cwd: Some(work.path().to_string_lossy().into_owned()),
                env: vec![("MARKER".into(), marker_path)],
                reset: vec![],
                control_from: vec![],
                watch: vec![],
                activity: None,
                heartbeat: None,
                name: Some("plan-refused".into()),
                harness: Harness::Codex,
                deliver: Some(Deliver::Hold),
                team: None,
                role: None,
                remote: None,
            })),
        })
        .await;
    assert!(response.is_ok(), "daemon request failed: {response:?}");
    let Response::Error { message } = response.unwrap() else {
        panic!("expected confinement plan refusal");
    };
    assert!(message.contains("relative"), "{message}");
    assert!(
        !marker.exists(),
        "Codex app-server launch marker was created"
    );
    assert!(
        !state_dir.path().join("codex").exists(),
        "Codex app-server state was created despite plan refusal"
    );
    drop(daemon);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn confined_codex_rejects_hostile_socket_links() {
    let Some((state_dir, daemon)) = confined_daemon().await else {
        return;
    };
    let mut admin = Client::connect(state_dir.path()).await.unwrap();
    let _ = common::new_agent(
        &mut admin,
        state_dir.path(),
        Some("sender"),
        Harness::Generic,
        Deliver::Hold,
    )
    .await;
    let work = tempfile::tempdir().unwrap();
    let outside = tempfile::tempdir().unwrap();
    let outside_socket = outside.path().join("outside.sock");
    let listener = std::os::unix::net::UnixListener::bind(&outside_socket).unwrap();
    listener.set_nonblocking(true).unwrap();
    let guest_prefix = format!("/tmp/codex-daemon-{}", rustix::process::geteuid().as_raw());
    let cases = [
        (0, "FAKE_LINK", format!("{guest_prefix}/../../outside")),
        (
            1,
            "FAKE_HASH_LINK",
            outside_socket.to_string_lossy().into_owned(),
        ),
        (3, "FAKE_LINK", "/tmp/elsewhere/fake".into()),
    ];
    for (index, key, value) in cases {
        let cwd = work.path().join(format!("case-{index}"));
        std::fs::create_dir_all(&cwd).unwrap();
        let program = fake_codex(&cwd);
        let request = codex_request(
            &program,
            &cwd,
            &format!("hostile-{index}"),
            &[(key, &value), ("FAKE_EXIT", "1")],
        );
        let mut request_client = Client::connect(state_dir.path()).await.unwrap();
        let response =
            tokio::time::timeout(Duration::from_secs(30), request_client.request(request))
                .await
                .unwrap()
                .unwrap();
        let Response::Error { message } = response else {
            panic!("hostile socket link was accepted: {response:?}");
        };
        assert!(message.contains("unexpected socket link"), "{message}");
    }
    assert!(listener.accept().is_err());
    drop(daemon);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn confined_codex_rejects_an_overlong_socket_link() {
    let Some((state_dir, daemon)) = confined_daemon().await else {
        return;
    };
    let mut admin = Client::connect(state_dir.path()).await.unwrap();
    let _ = common::new_agent(
        &mut admin,
        state_dir.path(),
        Some("sender"),
        Harness::Generic,
        Deliver::Hold,
    )
    .await;
    let work = tempfile::tempdir().unwrap();
    let cwd = work.path().join("case-2");
    std::fs::create_dir_all(&cwd).unwrap();
    let program = fake_codex(&cwd);
    let guest_prefix = format!("/tmp/codex-daemon-{}", rustix::process::geteuid().as_raw());
    let overlong_link = format!("{guest_prefix}/{}", "x".repeat(81));
    let request = codex_request(
        &program,
        &cwd,
        "hostile-2",
        &[("FAKE_LINK", &overlong_link), ("FAKE_EXIT", "5")],
    );
    let existing_dirs = std::fs::read_dir(state_dir.path().join("run/codex"))
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .collect::<Vec<_>>();
    let mut request_client = Client::connect(state_dir.path()).await.unwrap();
    let pending = tokio::spawn(async move { request_client.request(request).await });
    let socket_dir = common::eventually(|| async {
        std::fs::read_dir(state_dir.path().join("run/codex"))
            .ok()?
            .filter_map(Result::ok)
            .filter_map(|entry| {
                let session_dir = entry.path();
                if existing_dirs.contains(&session_dir) {
                    return None;
                }
                let socket_dir = session_dir.join("sock");
                std::fs::symlink_metadata(socket_dir.join("app.sock"))
                    .ok()
                    .filter(|metadata| metadata.file_type().is_symlink())
                    .map(|_| socket_dir)
            })
            .max()
    })
    .await;
    let fake_server = FakeCodex::bind(&socket_dir.join("short"));
    let response = tokio::time::timeout(Duration::from_secs(30), pending)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    let Response::Error { message } = response else {
        panic!("hostile socket link was accepted: {response:?}");
    };
    assert!(message.contains("unexpected socket link"), "{message}");
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(fake_server.connections(), 0);
    drop(daemon);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn confined_codex_rejects_host_substituted_socket_dir() {
    let Some((state_dir, daemon)) = confined_daemon().await else {
        return;
    };
    let mut admin = Client::connect(state_dir.path()).await.unwrap();
    let _ = common::new_agent(
        &mut admin,
        state_dir.path(),
        Some("sender"),
        Harness::Generic,
        Deliver::Hold,
    )
    .await;
    let work = tempfile::tempdir().unwrap();
    let cwd = work.path().join("workspace");
    std::fs::create_dir_all(&cwd).unwrap();
    let program = fake_codex(&cwd);
    let request = codex_request(
        &program,
        &cwd,
        "substitute",
        &[("A2AMX_NO_AUTHORIZE_PEERS", "1"), ("FAKE_CONFINED", "1")],
    );
    std::fs::create_dir_all(state_dir.path().join("run/codex")).unwrap();
    let session_dir = state_dir.path().join("run/codex/s2");
    let socket_dir = session_dir.join("sock");
    let pending = tokio::spawn(async move { admin.request(request).await.unwrap() });
    wait_for_app_link(&socket_dir).await;
    let original = session_dir.join("sock-original");
    std::fs::rename(&socket_dir, &original).unwrap();
    let substitute = work.path().join("substitute");
    std::fs::create_dir(&substitute).unwrap();
    let fake = FakeCodex::bind(&substitute.join("fake"));
    let guest_fake = format!(
        "/tmp/codex-daemon-{}/fake",
        rustix::process::geteuid().as_raw()
    );
    symlink(guest_fake, substitute.join("app.sock")).unwrap();
    symlink(&substitute, &socket_dir).unwrap();
    let response = tokio::time::timeout(Duration::from_secs(35), pending)
        .await
        .unwrap()
        .unwrap();
    let Response::Error { message } = response else {
        panic!("substituted socket directory was accepted: {response:?}");
    };
    assert!(message.contains("unexpected socket link"), "{message}");
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(fake.connections(), 0);
    drop(daemon);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn confined_codex_guest_cannot_replace_socket_directory() {
    let Some((state_dir, daemon)) = confined_daemon().await else {
        return;
    };
    let mut admin = Client::connect(state_dir.path()).await.unwrap();
    let _ = common::new_agent(
        &mut admin,
        state_dir.path(),
        Some("sender"),
        Harness::Generic,
        Deliver::Hold,
    )
    .await;
    let work = tempfile::tempdir().unwrap();
    let cwd = work.path().join("workspace");
    std::fs::create_dir_all(&cwd).unwrap();
    let program = fake_codex(&cwd);
    let session_dir = state_dir.path().join("run/codex/s2");
    let socket_dir = session_dir.join("sock");
    let session_dir_str = session_dir.to_string_lossy().into_owned();
    let request = codex_request(
        &program,
        &cwd,
        "guest-mutation",
        &[
            ("FAKE_CONFINED", "1"),
            ("FAKE_GUEST_MUTATION", "1"),
            ("FAKE_SESSION_DIR", &session_dir_str),
        ],
    );
    let created = tokio::spawn(async move { admin.request(request).await.unwrap() });
    wait_for_app_link(&socket_dir).await;
    let fake = FakeCodex::bind(&socket_dir.join("fake"));
    let response = created.await.unwrap();
    assert!(matches!(response, Response::Created { .. }), "{response:?}");
    let mutation = common::eventually(|| async { complete(&cwd.join("guest-mutation")) }).await;
    for expected in [
        "parent:\ns2\n",
        "codex:\ns2\n",
        "mv=fail",
        "ln=fail",
        "touch=fail",
    ] {
        assert!(mutation.contains(expected), "{mutation}");
    }
    let app_link = std::fs::symlink_metadata(socket_dir.join("app.sock")).unwrap();
    assert!(app_link.is_symlink());
    assert!(fake.connections() >= 1);
    drop(daemon);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn confined_app_server_does_not_inherit_daemon_environment() {
    if a2amx::confine::resolve_bwrap(None).is_err() {
        skip_without_bwrap();
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let state = dir.path().join("state");
    let home = dir.path().join("home");
    let runtime = dir.path().join("runtime");
    std::fs::create_dir_all(&state).unwrap();
    std::fs::create_dir_all(&home).unwrap();
    std::fs::create_dir_all(&runtime).unwrap();
    let _daemon = common::spawn_daemon_process_with_env(
        &state,
        &home,
        &runtime,
        &[("A2AMX_TEST_AMBIENT_MARKER", "secret-from-daemon")],
    );
    let mut admin = Client::connect(&state).await.unwrap();
    let work = tempfile::tempdir().unwrap();
    let cwd = work.path().join("workspace");
    std::fs::create_dir_all(&cwd).unwrap();
    let program = fake_codex(&cwd);
    let socket_dir = state.join("run/codex/s1/sock");
    let request = codex_request(&program, &cwd, "confined-env", &[("FAKE_CONFINED", "1")]);
    let created = tokio::spawn(async move { admin.request(request).await.unwrap() });
    wait_for_app_link(&socket_dir).await;
    let fake = FakeCodex::bind(&socket_dir.join("fake"));
    let response = created.await.unwrap();
    assert!(matches!(response, Response::Created { .. }), "{response:?}");
    assert!(fake.connections() >= 1);
    let server_env = common::eventually(|| async { complete(&cwd.join("server.env")) }).await;
    assert!(
        server_env
            .lines()
            .all(|line| !line.starts_with("A2AMX_TEST_AMBIENT_MARKER=")),
        "daemon marker leaked to confined app-server: {server_env}"
    );
    assert!(
        server_env
            .lines()
            .any(|line| line.starts_with("A2AMX_SESSION=")),
        "expected A2AMX_SESSION in confined app-server env: {server_env}"
    );
}
