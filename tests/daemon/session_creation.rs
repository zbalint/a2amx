use super::*;
use a2amx::wire::ActivityWatch;

const NEEDS_COMMAND_AND_SIZE: &str = "command and nonzero dimensions are required";

fn empty_activity() -> Option<ActivityWatch> {
    Some(ActivityWatch {
        working_after: None,
        idle_after: None,
    })
}

fn bad_team() -> TeamScope {
    TeamScope {
        private: true,
        ..common::team_scope("Bad_Team")
    }
}

fn worker() -> NewSession {
    NewSession {
        name: Some("worker".into()),
        ..generic_session(&["cat"])
    }
}

/// The daemon refuses `session` with exactly `expected`.
async fn assert_new_session_refused(client: &mut Client, session: NewSession, expected: &str) {
    assert_eq!(
        client.request(Request::NewSession(session)).await.unwrap(),
        Response::Error {
            message: expected.into()
        },
        "{expected}"
    );
}

type SessionEdit = fn(&mut NewSession);

/// Each row edits a fresh `base()` request and the daemon refuses the result with the row's text.
async fn assert_edits_refused(
    client: &mut Client,
    base: impl Fn() -> NewSession,
    rows: &[(SessionEdit, &str)],
) {
    for (edit, expected) in rows {
        let mut session = base();
        edit(&mut session);
        assert_new_session_refused(client, session, expected).await;
    }
}

#[tokio::test]
async fn new_session_refuses_an_invalid_request_shape() {
    let (dir, daemon) = common::start_daemon().await;
    let mut client = Client::connect(dir.path()).await.unwrap();
    assert_edits_refused(
        &mut client,
        worker,
        &[
            (|s| s.argv.clear(), NEEDS_COMMAND_AND_SIZE),
            (|s| s.cols = 0, NEEDS_COMMAND_AND_SIZE),
            (|s| s.rows = 0, NEEDS_COMMAND_AND_SIZE),
            (
                |s| s.reset = vec!["clear".into()],
                "reset step 1 must start with '/'",
            ),
            (|s| s.role = Some("".into()), "role must not be empty"),
        ],
    )
    .await;
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn new_session_refuses_bad_names_watch_lists_and_heartbeats() {
    let (dir, daemon) = common::start_daemon().await;
    let mut client = Client::connect(dir.path()).await.unwrap();
    assert_edits_refused(
        &mut client,
        worker,
        &[
            (
                |s| s.control_from = vec!["Bad_Name".into()],
                "control_from entry \"Bad_Name\": invalid name \"Bad_Name\": expected [a-z0-9][a-z0-9-]{0,62}",
            ),
            (
                |s| s.watch = vec!["Bad_Name".into()],
                "watch entry \"Bad_Name\": invalid name \"Bad_Name\": expected [a-z0-9][a-z0-9-]{0,62}",
            ),
            (|s| s.watch = vec!["worker".into()], "session worker watches itself"),
            (
                |s| {
                    s.watch = vec!["peer".into()];
                    s.heartbeat = Some(0);
                },
                "invalid heartbeat \"0s\": expected a number followed by s, m or h, from 1s to 24h",
            ),
            (
                |s| s.heartbeat = Some(1),
                "session worker: heartbeat needs a non-empty watch",
            ),
            (
                |s| s.name = Some("Bad_Name".into()),
                "invalid name \"Bad_Name\": expected [a-z0-9][a-z0-9-]{0,62}",
            ),
        ],
    )
    .await;
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn new_session_reports_the_command_or_control_from_error_before_a_later_one() {
    let (dir, daemon) = common::start_daemon().await;
    let mut client = Client::connect(dir.path()).await.unwrap();
    assert_edits_refused(
        &mut client,
        worker,
        &[
            (
                |s| {
                    s.argv.clear();
                    s.control_from = vec!["Bad_Name".into()];
                },
                NEEDS_COMMAND_AND_SIZE,
            ),
            (
                |s| {
                    s.control_from = vec!["Bad_Name".into()];
                    s.watch = vec!["worker".into()];
                },
                "control_from entry \"Bad_Name\": invalid name \"Bad_Name\": expected [a-z0-9][a-z0-9-]{0,62}",
            ),
        ],
    )
    .await;
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn a_refused_new_session_does_not_consume_a_session_number() {
    let (dir, daemon) = common::start_daemon().await;
    let mut client = Client::connect(dir.path()).await.unwrap();
    assert_new_session_refused(
        &mut client,
        NewSession {
            cols: 0,
            ..generic_session(&["cat"])
        },
        NEEDS_COMMAND_AND_SIZE,
    )
    .await;
    assert_eq!(create(&mut client, &["cat"], vec![]).await, "s1");
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn new_session_input_checks_are_refused_in_a_fixed_order() {
    let (dir, daemon) = common::start_daemon().await;
    let mut client = Client::connect(dir.path()).await.unwrap();
    assert_edits_refused(
        &mut client,
        || generic_session(&["sh", "-c", "sleep 30"]),
        &[
            (
                |s| {
                    s.argv.clear();
                    s.reset = vec!["bad".into()];
                },
                NEEDS_COMMAND_AND_SIZE,
            ),
            (
                |s| {
                    s.reset = vec!["bad".into()];
                    s.control_from = vec!["Bad_Name".into()];
                },
                "reset step 1 must start with '/'",
            ),
            (
                |s| {
                    s.watch = vec!["Bad_Name".into()];
                    s.heartbeat = Some(0);
                },
                "watch entry \"Bad_Name\": invalid name \"Bad_Name\": expected [a-z0-9][a-z0-9-]{0,62}",
            ),
            (
                |s| s.heartbeat = Some(0),
                "invalid heartbeat \"0s\": expected a number followed by s, m or h, from 1s to 24h",
            ),
            (
                |s| {
                    s.heartbeat = Some(10);
                    s.activity = empty_activity();
                },
                "session unnamed: heartbeat needs a non-empty watch",
            ),
        ],
    )
    .await;
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn new_session_activity_team_role_and_remote_checks_are_refused_in_a_fixed_order() {
    use a2amx::messaging::RemoteMode;

    let (dir, daemon) = common::start_daemon().await;
    let mut client = Client::connect(dir.path()).await.unwrap();
    assert_edits_refused(
        &mut client,
        || generic_session(&["sh", "-c", "sleep 30"]),
        &[
            (
                |s| {
                    s.activity = empty_activity();
                    s.team = Some(bad_team());
                },
                "session unnamed: activity needs a non-empty watch",
            ),
            (
                |s| {
                    s.team = Some(bad_team());
                    s.role = Some("".into());
                },
                "team: invalid name \"Bad_Team\": expected [a-z0-9][a-z0-9-]{0,62}",
            ),
            (
                |s| {
                    s.role = Some("".into());
                    s.remote = Some(RemoteMode::Both);
                },
                "role must not be empty",
            ),
        ],
    )
    .await;
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn confinement_without_cwd_is_refused_even_when_the_team_scope_conflicts_with_a_running_team()
{
    use a2amx::confine::ConfineRequest;

    let (dir, daemon) = common::start_daemon().await;
    let mut client = Client::connect(dir.path()).await.unwrap();
    create_session(
        &mut client,
        NewSession {
            name: Some("worker".into()),
            team: Some(TeamScope {
                private: true,
                ..common::team_scope("alpha")
            }),
            ..generic_session(&["sh", "-c", "sleep 30"])
        },
    )
    .await;
    let confined = NewSession {
        name: Some("other".into()),
        team: Some(common::team_scope("alpha")),
        ..generic_session(&["sh", "-c", "sleep 30"])
    };
    assert_eq!(
        client
            .request(Request::Confine {
                confine: ConfineRequest::default(),
                request: Box::new(Request::NewSession(confined)),
            })
            .await
            .unwrap(),
        Response::Error {
            message: "confinement requires an explicit cwd".into()
        }
    );
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn an_exited_session_keeps_its_name_in_use() {
    let (dir, daemon) = common::start_daemon().await;
    let mut client = Client::connect(dir.path()).await.unwrap();
    create_session(
        &mut client,
        NewSession {
            name: Some("done".into()),
            ..generic_session(&["true"])
        },
    )
    .await;
    common::eventually(|| async {
        let mut probe = Client::connect(dir.path()).await.ok()?;
        list(&mut probe)
            .await
            .into_iter()
            .find(|s| s.name.as_deref() == Some("done") && s.exit_code.is_some())
    })
    .await;
    assert_new_session_refused(
        &mut client,
        NewSession {
            name: Some("done".into()),
            ..generic_session(&["sh", "-c", "sleep 30"])
        },
        "session name done is already in use",
    )
    .await;
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn failed_spawns_and_zero_sizes_leave_no_sessions() {
    let (dir, daemon) = common::start_daemon().await;
    let mut client = Client::connect(dir.path()).await.unwrap();
    for (argv, cols, rows) in [
        (vec![], 40, 5),
        (vec!["/no-such-a2amx-program".into()], 40, 5),
        (vec!["cat".into()], 0, 5),
        (vec!["cat".into()], 40, 0),
    ] {
        assert!(matches!(
            client
                .request(Request::NewSession(NewSession {
                    argv,
                    cols,
                    rows,
                    ..generic_session(&[])
                }))
                .await
                .unwrap(),
            Response::Error { .. }
        ));
        assert_eq!(list(&mut client).await, vec![]);
    }
    assert!(matches!(
        client
            .request(Request::Kill {
                session: "unknown".into(),
                now: true,
            })
            .await
            .unwrap(),
        Response::Error { .. }
    ));
    let id = create(&mut client, &["cat"], vec![]).await;
    assert!(
        Client::connect(dir.path())
            .await
            .unwrap()
            .attach(&id, false, Size { cols: 0, rows: 5 }, AttachMode::Plain)
            .await
            .is_err()
    );
    assert!(
        Client::connect(dir.path())
            .await
            .unwrap()
            .attach(
                "unknown",
                false,
                Size { cols: 40, rows: 5 },
                AttachMode::Plain,
            )
            .await
            .is_err()
    );
    daemon.shutdown().await.unwrap();
}

#[tokio::test]
async fn ids_are_numerically_ordered_and_not_reused_after_kill() {
    let (dir, daemon) = common::start_daemon().await;
    let mut client = Client::connect(dir.path()).await.unwrap();
    for _ in 0..11 {
        create(&mut client, &["cat"], vec![]).await;
    }
    let ids = list(&mut client)
        .await
        .into_iter()
        .map(|s| s.id)
        .collect::<Vec<_>>();
    assert_eq!(
        ids,
        [
            "s1", "s2", "s3", "s4", "s5", "s6", "s7", "s8", "s9", "s10", "s11"
        ]
    );
    assert_eq!(
        client
            .request(Request::Kill {
                session: "s1".into(),
                now: true,
            })
            .await
            .unwrap(),
        Response::Ok
    );
    assert_eq!(create(&mut client, &["cat"], vec![]).await, "s12");
    daemon.shutdown().await.unwrap();
}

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
async fn concurrent_new_session_with_one_name_creates_exactly_one() {
    let (dir, daemon) = common::start_daemon().await;
    let mut first_client = Client::connect(dir.path()).await.unwrap();
    let mut second_client = Client::connect(dir.path()).await.unwrap();
    let request = || {
        Request::NewSession(NewSession {
            name: Some("concurrent-name".into()),
            ..generic_session(&["sleep", "60"])
        })
    };
    let (first_result, second_result) = tokio::join!(
        first_client.request(request()),
        second_client.request(request())
    );
    let (session, message) = match (first_result.unwrap(), second_result.unwrap()) {
        (Response::Created { session }, Response::Error { message })
        | (Response::Error { message }, Response::Created { session }) => (session, message),
        responses => panic!("unexpected concurrent responses: {responses:?}"),
    };
    assert!(!session.is_empty());
    assert_eq!(message, "session name concurrent-name is already in use");
    let sessions = list(&mut first_client).await;
    assert_eq!(
        sessions
            .iter()
            .filter(|summary| summary.name.as_deref() == Some("concurrent-name"))
            .count(),
        1
    );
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
        .attach(&id, false, Size { cols: 100, rows: 5 }, AttachMode::Plain)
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
