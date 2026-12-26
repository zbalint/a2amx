use super::*;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn down_kills_only_named_team_sessions_and_reports_missing_names() {
    let (dir, _daemon) = common::start_daemon().await;
    std::fs::write(dir.path().join("config/team.toml"), LIVE_TEAM).unwrap();
    assert!(
        run_binary(
            dir.path(),
            &["team", "up", "--detach", "--file", "config/team.toml"]
        )
        .unwrap()
        .status
        .success()
    );
    assert!(
        run_binary(
            dir.path(),
            &["new", "--detach", "--name", "unrelated", "--", "cat"]
        )
        .unwrap()
        .status
        .success()
    );
    let down = run_binary(dir.path(), &["team", "down", "--file", "config/team.toml"]).unwrap();
    assert!(
        down.status.success(),
        "{}",
        String::from_utf8_lossy(&down.stderr)
    );
    assert_eq!(
        down.stdout,
        b"killed config-architect s1\nkilled config-developer s2\n"
    );
    let repeated = run_binary(dir.path(), &["team", "down", "--file", "config/team.toml"]).unwrap();
    assert!(repeated.status.success());
    assert_eq!(
        repeated.stdout,
        b"no session config-architect\nno session config-developer\n"
    );
    let listed = String::from_utf8(run_binary(dir.path(), &["list"]).unwrap().stdout).unwrap();
    let cells = common::list_cells(&listed, "s3");
    assert_eq!(
        &cells[..5],
        ["s3", "unrelated", "generic", "off", "running"]
    );
    assert!(!listed.contains("config-architect") && !listed.contains("config-developer"));
    let named = run_binary(dir.path(), &["team", "down", "unrelated", "missing"]).unwrap();
    assert!(named.status.success());
    assert_eq!(named.stdout, b"killed unrelated s3\nno session missing\n");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn prefixed_team_down_uses_full_names_and_hints_only_for_explicit_missing_names() {
    let (dir, _daemon) = common::start_daemon().await;
    std::fs::write(
        dir.path().join("config/team.toml"),
        format!("team = \"pfx\"\n{LIVE_TEAM}"),
    )
    .unwrap();
    let up = run_binary(
        dir.path(),
        &["team", "up", "--detach", "--file", "config/team.toml"],
    )
    .unwrap();
    assert!(
        up.status.success(),
        "{}",
        String::from_utf8_lossy(&up.stderr)
    );
    assert_eq!(
        up.stdout,
        b"started pfx-architect s1\nstarted pfx-developer s2\n"
    );
    let named = run_binary(dir.path(), &["team", "down", "architect", "developer"]).unwrap();
    assert!(named.status.success());
    assert_eq!(
        named.stdout,
        b"no session architect\nno session developer\n"
    );
    assert_eq!(
        named.stderr,
        b"hint: names given to team down are full session names (with any team prefix); see a2amx list\n"
    );
    let down = run_binary(dir.path(), &["team", "down", "--file", "config/team.toml"]).unwrap();
    assert!(
        down.status.success(),
        "{}",
        String::from_utf8_lossy(&down.stderr)
    );
    assert_eq!(
        down.stdout,
        b"killed pfx-architect s1\nkilled pfx-developer s2\n"
    );
    assert!(down.stderr.is_empty());
    let repeated = run_binary(dir.path(), &["team", "down", "--file", "config/team.toml"]).unwrap();
    assert!(repeated.status.success());
    assert_eq!(
        repeated.stdout,
        b"no session pfx-architect\nno session pfx-developer\n"
    );
    assert!(repeated.stderr.is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn team_down_with_a_missing_explicit_name_prints_the_hint_and_exits_zero() {
    let (dir, _daemon) = common::start_daemon().await;
    // `team down` with missing explicit name prints `no session`, hint, and exits 0.
    let down_missing = run_binary(dir.path(), &["team", "down", "no-such"]).unwrap();
    assert!(down_missing.status.success());
    assert_eq!(
        String::from_utf8(down_missing.stdout).unwrap(),
        "no session no-such\n"
    );
    assert_eq!(
        String::from_utf8(down_missing.stderr).unwrap(),
        "hint: names given to team down are full session names (with any team prefix); see a2amx list\n"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn team_down_with_a_file_naming_a_missing_member_prints_no_hint() {
    let (dir, _daemon) = common::start_daemon().await;
    // `team down` using team file with a missing session prints `no session` and no hint.
    let missing_file = dir.path().join("config/missing-member.toml");
    std::fs::write(
        &missing_file,
        "team = \"demo\"\n[[session]]\nname = \"ghost\"\ncommand = [\"cat\"]\n",
    )
    .unwrap();
    let down_file = run_binary(
        dir.path(),
        &["team", "down", "--file", missing_file.to_str().unwrap()],
    )
    .unwrap();
    assert!(down_file.status.success());
    assert_eq!(
        String::from_utf8(down_file.stdout).unwrap(),
        "no session demo-ghost\n"
    );
    assert_eq!(String::from_utf8(down_file.stderr).unwrap(), "");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn team_down_duplicate_name_reports_killed_then_failed_and_exits_one() {
    let (dir, _daemon) = common::start_daemon().await;
    let file = dir.path().join("dup.toml");
    std::fs::write(
        &file,
        "team = \"t\"\n[[session]]\nname = \"alpha\"\ncommand = [\"cat\"]\n",
    )
    .unwrap();
    assert!(
        run_binary(
            dir.path(),
            &["team", "up", "--detach", "--file", file.to_str().unwrap()],
        )
        .unwrap()
        .status
        .success()
    );
    let down = run_binary(dir.path(), &["team", "down", "t-alpha", "t-alpha"]).unwrap();
    assert!(!down.status.success());
    assert_eq!(
        String::from_utf8(down.stdout).unwrap(),
        "killed t-alpha s1\n"
    );
    assert_eq!(
        String::from_utf8(down.stderr).unwrap(),
        "failed t-alpha: unknown session s1\na2amx: one or more team sessions could not be killed\n"
    );
}
