use super::*;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn status_notes_messages_lost_in_a_daemon_restart_only_for_wanted_names() {
    let dir = tempfile::tempdir().unwrap();
    let daemon = common::start_daemon_in(dir.path(), Some("host-a"), Default::default()).await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let (_recipient_id, _recipient_token, _recipient_addr) = common::new_agent(
        &mut admin,
        dir.path(),
        Some("wanted-wanted"),
        Harness::Generic,
        Deliver::Hold,
    )
    .await;
    let (_sender_id, sender_token, sender_addr) = common::new_agent(
        &mut admin,
        dir.path(),
        Some("sender"),
        Harness::Generic,
        Deliver::Hold,
    )
    .await;
    let mut sender = Client::connect_addr(sender_addr, &sender_token)
        .await
        .unwrap();
    let accepted = sender
        .request(Request::SendMessage {
            to: "wanted-wanted@host-a".into(),
            subject: "restart".into(),
            message: "body".into(),
        })
        .await
        .unwrap();
    assert!(matches!(accepted, Response::Accepted { .. }));
    drop(daemon);

    let restarted = common::start_daemon_in(dir.path(), Some("host-a"), Default::default()).await;
    std::fs::write(
        dir.path().join("wanted.toml"),
        "team = \"wanted\"\n[[session]]\nname = 'wanted'\ncommand = ['cat']",
    )
    .unwrap();
    let wanted = run_binary(dir.path(), &["team", "status", "--file", "wanted.toml"]).unwrap();
    assert!(wanted.status.success());
    assert!(String::from_utf8_lossy(&wanted.stderr).contains("1 message(s)"));

    std::fs::write(
        dir.path().join("other.toml"),
        "[[session]]\nname = 'other'\ncommand = ['cat']",
    )
    .unwrap();
    let other = run_binary(dir.path(), &["team", "status", "--file", "other.toml"]).unwrap();
    assert!(other.status.success());
    assert!(!String::from_utf8_lossy(&other.stderr).contains("lost in a daemon restart"));

    restarted.shutdown().await.unwrap();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn exited_conflicts_prevent_every_spawn_and_down_removes_exited_sessions() {
    let (dir, _daemon) = common::start_daemon().await;
    assert!(
        run_binary(
            dir.path(),
            &[
                "new",
                "--detach",
                "--name",
                "local-exited",
                "--",
                "sh",
                "-c",
                "exit 0"
            ]
        )
        .unwrap()
        .status
        .success()
    );
    common::eventually(|| async {
        let output = run_binary(dir.path(), &["list"]).unwrap();
        String::from_utf8(output.stdout)
            .unwrap()
            .contains("exited(0)")
            .then_some(())
    })
    .await;
    std::fs::write(
        dir.path().join("a2amx.toml"),
        r#"
team = "local"
[[session]]
name = "missing"
command = ["cat"]
[[session]]
name = "exited"
command = ["cat"]
"#,
    )
    .unwrap();
    let up = run_binary(dir.path(), &["team", "up", "--detach"]).unwrap();
    assert!(!up.status.success());
    assert!(up.stdout.is_empty());
    assert!(
        String::from_utf8(up.stderr)
            .unwrap()
            .contains("session local-exited has exited (s1); run a2amx kill local-exited first")
    );
    let listed = String::from_utf8(run_binary(dir.path(), &["list"]).unwrap().stdout).unwrap();
    assert!(listed.contains("s1  local-exited"));
    assert!(!listed.contains("missing") && !listed.contains("s2"));
    let down = run_binary(dir.path(), &["team", "down"]).unwrap();
    assert!(down.status.success());
    assert_eq!(
        down.stdout,
        b"no session local-missing\nkilled local-exited s1\n"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn first_spawn_failure_keeps_started_sessions_and_stops_the_team() {
    let (dir, _daemon) = common::start_daemon().await;
    std::fs::write(
        dir.path().join("a2amx.toml"),
        r#"
team = "local"
[[session]]
name = "started"
command = ["cat"]
[[session]]
name = "broken"
command = ["/nonexistent-a2amx-test-executable"]
[[session]]
name = "later"
command = ["cat"]
"#,
    )
    .unwrap();
    let output = run_binary(dir.path(), &["team", "up", "--detach"]).unwrap();
    assert!(!output.status.success());
    assert_eq!(output.stdout, b"started local-started s1\n");
    assert!(
        String::from_utf8(output.stderr)
            .unwrap()
            .contains("failed local-broken:")
    );
    let listed = String::from_utf8(run_binary(dir.path(), &["list"]).unwrap().stdout).unwrap();
    let cells = common::list_cells(&listed, "s1");
    assert_eq!(
        &cells[..5],
        ["s1", "local-started", "local", "(private)", "generic"]
    );
    assert!(!listed.contains("broken") && !listed.contains("later"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn team_up_over_an_exited_member_prints_the_exact_conflict_stderr() {
    let (dir, _daemon) = common::start_daemon().await;
    let file = dir.path().join("config/team.toml");
    let file_arg = file.to_str().unwrap();
    std::fs::write(
        &file,
        "team = \"demo\"\n[[session]]\nname = \"alpha\"\ncommand = [\"true\"]\n",
    )
    .unwrap();
    assert!(
        run_binary(dir.path(), &["team", "up", "--detach", "--file", file_arg])
            .unwrap()
            .status
            .success()
    );

    // Wait for alpha to exit, then re-run `team up` to characterize exact conflict stderr.
    common::eventually(|| async {
        let status = run_binary(dir.path(), &["team", "status", "--file", file_arg]).unwrap();
        String::from_utf8_lossy(&status.stdout)
            .contains("exited")
            .then_some(())
    })
    .await;
    let conflict = run_binary(dir.path(), &["team", "up", "--detach", "--file", file_arg]).unwrap();
    assert!(!conflict.status.success());
    assert_eq!(
        String::from_utf8(conflict.stderr).unwrap(),
        "session demo-alpha has exited (s1); run a2amx kill demo-alpha first\na2amx: team has session conflicts\n"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn team_up_spawn_failure_prints_the_started_session_and_the_exact_failed_line() {
    let (dir, _daemon) = common::start_daemon().await;
    // P13 abort: first session starts, second fails create_session (`failed NAME: ...`), exits non-zero.
    let abort_file = dir.path().join("config/abort.toml");
    std::fs::write(
        &abort_file,
        "team = \"abort\"\n[[session]]\nname = \"one\"\ncommand = [\"cat\"]\n[[session]]\nname = \"two\"\ncommand = [\"/definitely/missing/a2amx-cmd\"]\n",
    )
    .unwrap();
    let aborted = run_binary(
        dir.path(),
        &[
            "team",
            "up",
            "--detach",
            "--file",
            abort_file.to_str().unwrap(),
        ],
    )
    .unwrap();
    assert!(!aborted.status.success());
    assert_eq!(
        String::from_utf8(aborted.stdout).unwrap(),
        "started abort-one s1\n"
    );
    let abort_err = String::from_utf8(aborted.stderr).unwrap();
    assert_eq!(
        abort_err,
        "a2amx: failed abort-two: Failed to spawn command '/definitely/missing/a2amx-cmd': No such file or directory (os error 2)\n"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn team_up_notes_lost_messages_before_conflict_lines() {
    let dir = tempfile::tempdir().unwrap();
    let daemon = common::start_daemon_in(dir.path(), Some("host-a"), Default::default()).await;
    let mut admin = Client::connect(dir.path()).await.unwrap();
    let (_recipient_id, _recipient_token, _recipient_addr) = common::new_agent(
        &mut admin,
        dir.path(),
        Some("wanted-wanted"),
        Harness::Generic,
        Deliver::Hold,
    )
    .await;
    let (_sender_id, sender_token, sender_addr) = common::new_agent(
        &mut admin,
        dir.path(),
        Some("sender"),
        Harness::Generic,
        Deliver::Hold,
    )
    .await;
    let mut sender = Client::connect_addr(sender_addr, &sender_token)
        .await
        .unwrap();
    let accepted = sender
        .request(Request::SendMessage {
            to: "wanted-wanted@host-a".into(),
            subject: "restart".into(),
            message: "body".into(),
        })
        .await
        .unwrap();
    assert!(matches!(accepted, Response::Accepted { .. }));
    drop(daemon);

    let _restarted = common::start_daemon_in(dir.path(), Some("host-a"), Default::default()).await;
    let mut admin2 = Client::connect(dir.path()).await.unwrap();
    let (conflict_id, _, _) = common::new_agent(
        &mut admin2,
        dir.path(),
        Some("wanted-wanted"),
        Harness::Generic,
        Deliver::Hold,
    )
    .await;
    std::fs::write(
        dir.path().join("wanted.toml"),
        "team = \"wanted\"\n[[session]]\nname = 'wanted'\ncommand = ['cat']",
    )
    .unwrap();
    let up = run_binary(
        dir.path(),
        &["team", "up", "--detach", "--file", "wanted.toml"],
    )
    .unwrap();
    assert!(!up.status.success());
    assert_eq!(
        String::from_utf8(up.stderr).unwrap(),
        format!(
            "note: 1 message(s) to this team were lost in a daemon restart; see a2amx messages --state undeliverable\nsession wanted-wanted ({conflict_id}) is running with a different team setting; run a2amx team down first\na2amx: team has session conflicts\n"
        )
    );
}
