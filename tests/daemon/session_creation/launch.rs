use super::*;

#[tokio::test]
async fn generic_session_with_channel_env_refuses_the_bridge() {
    let (dir, daemon) = common::start_daemon().await;
    let mut client = Client::connect(dir.path()).await.unwrap();
    let token_path = dir.path().join("generic.token");
    let script = format!(
        "printf '%s\\n' \"$A2AMX_TOKEN\" > '{}'; sleep 30",
        token_path.display()
    );
    create_session(
        &mut client,
        NewSession {
            env: vec![("A2AMX_CLAUDE_CHANNEL".into(), "1".into())],
            name: Some("generic-channel".into()),
            ..generic_session(&["sh", "-c", &script])
        },
    )
    .await;
    let token = common::eventually(|| async {
        let content = std::fs::read_to_string(&token_path).ok()?;
        let trimmed = content.trim().to_owned();
        (!trimmed.is_empty()).then_some(trimmed)
    })
    .await;
    let bridge_err = Client::connect_addr(daemon.addrs()[0], &token)
        .await
        .unwrap()
        .bridge()
        .await
        .err()
        .expect("generic session must refuse bridge");
    assert_eq!(bridge_err.to_string(), "session is not an omp session");
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn codex_session_strips_no_authorize_peers_from_the_app_server_env() {
    use std::os::unix::fs::PermissionsExt;

    let (dir, daemon) = common::start_daemon().await;
    let mut client = Client::connect(dir.path()).await.unwrap();
    let env_record = dir.path().join("codex.env");
    let stub = dir.path().join("codex-stub");
    std::fs::write(
        &stub,
        format!(
            r#"#!/usr/bin/env python3
import os, sys
if len(sys.argv) >= 2 and sys.argv[1] == "app-server":
    with open({env_record:?}, "w") as f:
        f.write(os.environ.get("A2AMX_NO_AUTHORIZE_PEERS", "ABSENT"))
"#,
            env_record = env_record.to_string_lossy()
        ),
    )
    .unwrap();
    std::fs::set_permissions(&stub, std::fs::Permissions::from_mode(0o700)).unwrap();
    let stub_arg = stub.to_string_lossy().into_owned();
    let _codex_resp = client
        .request(Request::NewSession(NewSession {
            cwd: Some(dir.path().to_string_lossy().into_owned()),
            env: vec![("A2AMX_NO_AUTHORIZE_PEERS".into(), "1".into())],
            name: Some("codex-env-strip".into()),
            harness: a2amx::harness::Harness::Codex,
            ..generic_session(&[&stub_arg])
        }))
        .await
        .unwrap();
    let recorded = common::eventually(|| async { std::fs::read_to_string(&env_record).ok() }).await;
    assert_eq!(recorded, "ABSENT");
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn cwd_environment_and_argument_boundaries_reach_the_child() {
    let (dir, daemon) = common::start_daemon().await;
    let mut client = Client::connect(dir.path()).await.unwrap();
    let id = create_session(
        &mut client,
        NewSession {
            cols: 100,
            cwd: Some(dir.path().to_str().unwrap().into()),
            env: vec![
                ("VALUE".into(), "supplied".into()),
                ("TERM".into(), "wrong".into()),
                ("COLORTERM".into(), "wrong".into()),
            ],
            ..generic_session(&[
                "sh",
                "-c",
                "printf '%s|%s|%s|%s|%s' \"$VALUE\" \"$1\" \"$TERM\" \"$COLORTERM\" \"$PWD\"",
                "argv0",
                "literal ; $text",
            ])
        },
    )
    .await;
    eventually_sessions(&mut client, |s| s[0].exit_code == Some(0)).await;
    let mut attachment = Client::connect(dir.path())
        .await
        .unwrap()
        .attach(
            &id,
            AttachOptions::new(Size { cols: 100, rows: 5 }, AttachMode::Plain),
        )
        .await
        .unwrap();
    let mut emu = Emulator::new(Size { cols: 100, rows: 5 });
    match next(&mut attachment).await {
        ServerFrame::Data(bytes) => {
            emu.feed(&bytes);
        }
        f => panic!("{f:?}"),
    }
    assert!(text(&emu).contains("supplied|literal ; $text|xterm-256color|truecolor|"));
    assert!(text(&emu).contains(dir.path().to_str().unwrap()));
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn a_descriptor_without_close_on_exec_is_not_passed_to_a_session() {
    use std::os::fd::AsRawFd;

    let file = std::fs::File::open("/dev/null").unwrap();
    let leaked = rustix::io::fcntl_dupfd_cloexec(&file, 200).unwrap();
    rustix::io::fcntl_setfd(&leaked, rustix::io::FdFlags::empty()).unwrap();
    let fd = leaked.as_raw_fd();

    let (dir, daemon) = common::start_daemon().await;
    let fds_file = dir.path().join("session-fds.txt");
    let mut client = Client::connect(dir.path()).await.unwrap();
    create_session(
        &mut client,
        NewSession {
            cols: 80,
            rows: 24,
            cwd: Some(dir.path().to_str().unwrap().into()),
            ..generic_session(&[
                "sh",
                "-c",
                "ls /proc/self/fd > \"$1\"",
                "argv0",
                fds_file.to_str().unwrap(),
            ])
        },
    )
    .await;
    eventually_sessions(&mut client, |s| s[0].exit_code == Some(0)).await;

    let contents = std::fs::read_to_string(&fds_file).unwrap();
    let listed: Vec<i32> = contents
        .split_whitespace()
        .map(|token| token.parse::<i32>().unwrap())
        .collect();
    assert!(listed.contains(&0), "expected fd 0 in {listed:?}");
    assert!(listed.contains(&1), "expected fd 1 in {listed:?}");
    assert!(listed.contains(&2), "expected fd 2 in {listed:?}");
    assert!(
        !listed.contains(&fd),
        "leaked descriptor {fd} reached the session: {listed:?}"
    );

    drop(leaked);
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn a_new_session_opens_its_terminal_at_the_requested_size() {
    let (dir, daemon) = common::start_daemon().await;
    let mut client = Client::connect(dir.path()).await.unwrap();
    let out = dir.path().join("pty-size");
    create_session(
        &mut client,
        NewSession {
            cols: 101,
            rows: 37,
            env: vec![("OUT".into(), out.to_str().unwrap().into())],
            ..generic_session(&[
                "sh",
                "-c",
                "stty size > \"$OUT.part\" && mv \"$OUT.part\" \"$OUT\"; exec sleep 30",
            ])
        },
    )
    .await;
    let content = common::eventually(|| async { std::fs::read_to_string(&out).ok() }).await;
    daemon.shutdown().await.unwrap();
    assert_eq!(content, "37 101\n");
}
