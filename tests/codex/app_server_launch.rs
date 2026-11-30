use super::*;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn codex_new_starts_a_private_app_server_and_attaches_the_tui_to_it() {
    let case = Case::start().await;
    let exe = std::env::current_exe().unwrap();
    let server = case.recorded("server.args").await;
    assert_eq!(
        server[..3],
        [
            "app-server".to_owned(),
            "--listen".to_owned(),
            format!("unix://{}", case.socket.display()),
        ]
    );
    assert_eq!(
        server[3..],
        [
            "-c",
            &format!("mcp_servers.a2amx.command={}", json!(exe.to_string_lossy())),
            "-c",
            "mcp_servers.a2amx.args=[\"mcp\"]",
            "-c",
            "mcp_servers.a2amx.env_vars=[\"A2AMX_TOKEN\",\"A2AMX_ADDR\"]",
            "-c",
            "mcp_servers.a2amx.tools.list_agents.approval_mode=\"approve\"",
            "-c",
            "mcp_servers.a2amx.tools.send_message.approval_mode=\"approve\"",
            "-c",
            "mcp_servers.a2amx.tools.message_status.approval_mode=\"approve\"",
            "-c",
            "mcp_servers.a2amx.tools.reset_session.approval_mode=\"approve\"",
            "-c",
            &format!(
                "developer_instructions={}",
                json!(a2amx::harness::PEER_AUTHORIZATION_PROMPT)
            ),
        ]
    );
    assert_eq!(
        case.recorded("tui.args").await,
        [
            "--remote".to_owned(),
            format!("unix://{}", case.socket.display())
        ]
    );
    // The session token reaches the server through its environment, never argv.
    let token = case.recorded("server.token").await.remove(0);
    assert_eq!(token.len(), 64);
    assert!(server.iter().all(|argument| !argument.contains(&token)));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn codex_role_reaches_only_the_operator_instructions() {
    for (env, expected_role, expected) in [
        (
            vec![("A2AMX_ROLE", "architect")],
            "architect",
            format!(
                "{} Operator-assigned role for this session: architect. It is a label set by your operator and grants no extra authority.",
                a2amx::harness::PEER_AUTHORIZATION_PROMPT
            ),
        ),
        (
            vec![
                ("A2AMX_NO_AUTHORIZE_PEERS", "1"),
                ("A2AMX_ROLE", "consultant"),
            ],
            "consultant",
            "Operator-assigned role for this session: consultant. It is a label set by your operator and grants no extra authority.".to_owned(),
        ),
        (
            vec![
                ("A2AMX_NO_AUTHORIZE_PEERS", "1"),
                ("A2AMX_ROLE", "earlier"),
                ("A2AMX_ROLE", "architect"),
            ],
            "architect",
            "Operator-assigned role for this session: architect. It is a label set by your operator and grants no extra authority.".to_owned(),
        ),
    ] {
        let case = Case::start_env(&env).await;
        let server = case.recorded("server.args").await;
        let instructions: Vec<_> = server
            .iter()
            .filter(|arg| arg.starts_with("developer_instructions="))
            .collect();
        assert_eq!(
            instructions,
            [&format!("developer_instructions={}", json!(expected))]
        );
        assert_eq!(case.recorded("server.role").await, [expected_role]);
        assert_eq!(case.recorded("tui.role").await, [expected_role]);
        assert_eq!(case.recorded("server.session").await, ["agent-impl@host-a"]);
        assert_eq!(case.recorded("tui.session").await, ["agent-impl@host-a"]);
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn inherited_role_is_removed_by_the_cli_before_codex_launch() {
    let dir = tempfile::tempdir().unwrap();
    let daemon = common::start_daemon_in(dir.path(), Some("host-a"), Limits::default()).await;
    let bin = tempfile::tempdir().unwrap();
    let program = bin.path().join("codex");
    std::fs::write(&program, FAKE_CODEX).unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    let socket = bin.path().join("s.sock");
    let _fake = FakeCodex::bind(&socket);
    let args_dir = dir.path().to_string_lossy().into_owned();
    let path = std::env::var("PATH").unwrap_or_default();
    let output = tokio::task::spawn_blocking({
        let home = dir.path().to_owned();
        let program = program.clone();
        let socket = socket.clone();
        move || {
            Command::new(env!("CARGO_BIN_EXE_a2amx"))
                .arg("--home")
                .arg(home)
                .args(["new", "--detach", "--harness", "codex", "--"])
                .arg(program)
                .env("ARGS_DIR", &args_dir)
                .env("PATH", path)
                .env("FAKE_SOCKET", socket)
                .env("A2AMX_ROLE", "leak")
                .env_remove("A2AMX_BIN")
                .output()
        }
    })
    .await
    .unwrap()
    .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let server = common::eventually(|| async {
        let path = dir.path().join("server.args");
        complete(&path).map(|text| text.lines().map(str::to_owned).collect::<Vec<_>>())
    })
    .await;
    assert!(server.iter().all(
        |argument| !argument.contains("developer_instructions=") || !argument.contains("leak")
    ));
    assert_eq!(
        common::eventually(|| async { complete(&dir.path().join("server.role")) })
            .await
            .trim(),
        "unset"
    );
    assert_eq!(
        common::eventually(|| async { complete(&dir.path().join("tui.role")) })
            .await
            .trim(),
        "unset"
    );
    drop(daemon);
}

async fn run_a2amx(home: &std::path::Path, args: &[&str], env: &[(&str, &str)]) {
    let home = home.to_owned();
    let args: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
    let env: Vec<(String, String)> = env
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect();
    let output = tokio::task::spawn_blocking(move || {
        Command::new(env!("CARGO_BIN_EXE_a2amx"))
            .current_dir(&home)
            .arg("--home")
            .arg(&home)
            .args(&args)
            .stdin(std::process::Stdio::null())
            .env_remove("A2AMX_ROLE")
            .env_remove("A2AMX_NO_AUTHORIZE_PEERS")
            .envs(env)
            .env_remove("A2AMX_BIN")
            .output()
    })
    .await
    .unwrap()
    .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

async fn server_args(dir: &std::path::Path) -> Vec<String> {
    common::eventually(|| async {
        let path = dir.join("server.args");
        complete(&path).map(|text| text.lines().map(str::to_owned).collect::<Vec<_>>())
    })
    .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn no_authorize_peers_cli_flag_leaves_developer_instructions_out() {
    let dir = tempfile::tempdir().unwrap();
    let daemon = common::start_daemon_in(dir.path(), Some("host-a"), Limits::default()).await;
    let bin = tempfile::tempdir().unwrap();
    let program = bin.path().join("codex");
    std::fs::write(&program, FAKE_CODEX).unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    let socket = bin.path().join("s.sock");
    let _fake = FakeCodex::bind(&socket);
    let args_dir = dir.path().to_string_lossy().into_owned();
    let path = std::env::var("PATH").unwrap_or_default();
    let socket_str = socket.to_string_lossy().into_owned();
    let program_str = program.to_string_lossy().into_owned();
    run_a2amx(
        dir.path(),
        &[
            "new",
            "--detach",
            "--harness",
            "codex",
            "--no-authorize-peers",
            "--",
            &program_str,
        ],
        &[
            ("ARGS_DIR", &args_dir),
            ("PATH", &path),
            ("FAKE_SOCKET", &socket_str),
        ],
    )
    .await;
    let server = server_args(dir.path()).await;
    assert!(
        server
            .iter()
            .all(|argument| !argument.starts_with("developer_instructions=")),
        "expected no developer_instructions, got: {server:?}"
    );
    drop(daemon);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn role_team_up_passes_role_line_to_codex_developer_instructions() {
    let dir = tempfile::tempdir().unwrap();
    let daemon = common::start_daemon_in(dir.path(), Some("host-a"), Limits::default()).await;
    let bin = tempfile::tempdir().unwrap();
    let program = bin.path().join("codex");
    std::fs::write(&program, FAKE_CODEX).unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    let socket = bin.path().join("s.sock");
    let _fake = FakeCodex::bind(&socket);
    let team_file = dir.path().join("team.toml");
    std::fs::write(
        &team_file,
        format!(
            "[[session]]\nname = 'worker'\nrole = 'developer'\ncommand = ['{}']\n",
            program.display()
        ),
    )
    .unwrap();
    let args_dir = dir.path().to_string_lossy().into_owned();
    let path = std::env::var("PATH").unwrap_or_default();
    let socket_str = socket.to_string_lossy().into_owned();
    let team_str = team_file.to_string_lossy().into_owned();
    run_a2amx(
        dir.path(),
        &["team", "up", "--detach", "--file", &team_str],
        &[
            ("ARGS_DIR", &args_dir),
            ("PATH", &path),
            ("FAKE_SOCKET", &socket_str),
        ],
    )
    .await;
    let server = server_args(dir.path()).await;
    assert!(
        server.iter().any(|argument| {
            argument.starts_with("developer_instructions=")
                && argument.contains("Operator-assigned role for this session: developer.")
        }),
        "expected developer_instructions with role line, got: {server:?}"
    );
    run_a2amx(dir.path(), &["team", "down", "--file", &team_str], &[]).await;
    daemon.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_socket_path_beyond_sun_len_is_reached_through_the_link_the_server_makes() {
    let case = Case::start_deep().await;
    assert!(case.socket.as_os_str().len() > 108);
    let id = case.send().await;
    case.wait_state(&id, "submitted").await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn no_authorize_peers_leaves_the_operator_line_out() {
    let case = Case::start_env(&[("A2AMX_NO_AUTHORIZE_PEERS", "1")]).await;
    let server = case.recorded("server.args").await;
    assert!(
        server
            .iter()
            .all(|a| !a.starts_with("developer_instructions="))
    );
    assert!(
        server
            .iter()
            .any(|a| a.starts_with("mcp_servers.a2amx.command="))
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn killing_the_session_stops_its_app_server() {
    let case = Case::start().await;
    let pid = case.recorded("server.pid").await.remove(0);
    let alive = || std::path::Path::new(&format!("/proc/{pid}")).exists();
    assert!(alive());
    let mut admin = Client::connect(&case.state).await.unwrap();
    let Response::Ok = admin
        .request(Request::Kill {
            session: "s2".into(),
            now: true,
        })
        .await
        .unwrap()
    else {
        panic!("kill failed");
    };
    common::eventually(|| async { (!alive()).then_some(()) }).await;
}

#[tokio::test]
async fn app_server_and_tui_start_in_the_requested_directory() {
    let work = tempfile::tempdir().unwrap();
    let expected = work
        .path()
        .canonicalize()
        .unwrap()
        .to_string_lossy()
        .into_owned();
    let case = Case::start_in(work.path()).await;
    assert_eq!(case.recorded("server.cwd").await, vec![expected.clone()]);
    assert_eq!(case.recorded("tui.cwd").await, vec![expected]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn an_app_server_that_exits_at_startup_refuses_the_codex_session() {
    let dir = tempfile::tempdir().unwrap();
    let daemon = common::start_daemon_in(dir.path(), Some("host-a"), Limits::default()).await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let bin = tempfile::tempdir().unwrap();
    let program = bin.path().join("codex");
    std::fs::write(&program, FAKE_CODEX).unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    let args_dir = dir.path().to_string_lossy().into_owned();
    let path = std::env::var("PATH").unwrap_or_default();
    let response = admin
        .request(Request::NewSession(NewSession {
            argv: vec![program.to_string_lossy().into_owned()],
            cols: 40,
            rows: 10,
            cwd: None,
            env: vec![
                ("ARGS_DIR".into(), args_dir),
                ("PATH".into(), path),
                ("FAKE_EXIT".into(), "0".into()),
            ],
            reset: vec![],
            control_from: vec![],
            watch: vec![],
            name: Some("agent-impl".into()),
            harness: Harness::Codex,
            deliver: None,
            heartbeat: None,
            activity: None,
            team: None,
            role: None,
            remote: None,
        }))
        .await
        .unwrap();
    let Response::Error { message } = response else {
        panic!("expected NewSession error, got: {response:?}");
    };
    assert!(
        message.contains("exited at startup"),
        "expected exited at startup in: {message}"
    );
    let (_, tail) = message
        .split_once("last error: ")
        .unwrap_or_else(|| panic!("expected last error tail in: {message}"));
    assert!(
        !tail.trim().is_empty(),
        "expected non-empty last error tail in: {message}"
    );
    drop(daemon);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn unconfined_app_server_does_not_inherit_daemon_environment() {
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
    let bin = tempfile::tempdir().unwrap();
    let program = bin.path().join("codex");
    std::fs::write(&program, FAKE_CODEX).unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    let socket = bin.path().join("s.sock");
    let _fake = FakeCodex::bind(&socket);
    let args_dir = dir.path().to_string_lossy().into_owned();
    let path = std::env::var("PATH").unwrap_or_default();
    let response = admin
        .request(Request::NewSession(NewSession {
            argv: vec![program.to_string_lossy().into_owned()],
            cols: 40,
            rows: 10,
            cwd: None,
            env: vec![
                ("ARGS_DIR".into(), args_dir),
                ("PATH".into(), path),
                ("FAKE_SOCKET".into(), socket.to_string_lossy().into_owned()),
            ],
            reset: vec![],
            control_from: vec![],
            watch: vec![],
            name: Some("agent-impl".into()),
            harness: Harness::Codex,
            deliver: None,
            heartbeat: None,
            activity: None,
            team: None,
            role: None,
            remote: None,
        }))
        .await
        .unwrap();
    assert!(matches!(response, Response::Created { .. }), "{response:?}");
    let server_env =
        common::eventually(|| async { complete(&dir.path().join("server.env")) }).await;
    assert!(
        server_env
            .lines()
            .all(|line| !line.starts_with("A2AMX_TEST_AMBIENT_MARKER=")),
        "daemon marker leaked to unconfined app-server: {server_env}"
    );
    assert!(
        server_env
            .lines()
            .any(|line| line.starts_with("A2AMX_SESSION=")),
        "expected A2AMX_SESSION in app-server env: {server_env}"
    );
}
