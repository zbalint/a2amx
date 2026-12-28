use super::*;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dry_run_prints_wired_commands_without_starting_or_installing() {
    let (dir, _daemon) = common::start_daemon().await;
    std::fs::write(
        dir.path().join("dry.toml"),
        r#"
team = "wired"
[[session]]
name = "claude"
command = ["claude", "--settings", "{\"x\":\"UNIQUE-SECRET\"}"]
cwd = "."
role = "developer"
attach = true
watch = ["/other"]
control_from = ["/other"]
heartbeat = "5s"
activity = { working_after = "2m", idle_after = "30s" }
[[session]]
name = "generic"
command = ["sh", "-c", "echo generic"]
[[session]]
name = "omp"
command = ["omp", "--secret"]
"#,
    )
    .unwrap();
    let output = run_binary(
        dir.path(),
        &["team", "up", "--dry-run", "--file", "dry.toml"],
    )
    .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("would start wired-claude\n"));
    assert!(stdout.contains("would start wired-generic\n"));
    assert!(stdout.contains("would start wired-omp\n"));
    assert!(stdout.contains("  harness: claude\n"));
    assert!(stdout.contains("  cwd: "));
    assert!(stdout.contains("  role: developer\n"));
    assert!(stdout.contains("  attach: true\n"));
    assert!(stdout.contains("  watch: other\n"));
    assert!(stdout.contains("  control_from: other\n"));
    assert!(stdout.contains("  heartbeat: 5s\n"));
    assert!(stdout.contains("  activity: working_after 2m, idle_after 30s\n"));
    assert!(stdout.contains("  command: claude "));
    assert!(stdout.contains("--mcp-config "));
    assert!(stdout.contains("--settings "));
    assert!(stdout.contains("--append-system-prompt "));
    assert!(stdout.contains("\nomp extension install skipped (dry run)\n"));
    assert!(!stdout.contains("UNIQUE-SECRET"));
    assert!(!String::from_utf8_lossy(&output.stderr).contains("UNIQUE-SECRET"));
    assert!(!dir.path().join("omp").exists());
    let listed = run_binary(dir.path(), &["list"]).unwrap();
    assert!(listed.status.success());
    assert!(!String::from_utf8_lossy(&listed.stdout).contains("claude"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dry_run_prints_exact_private_team_report() {
    let (dir, _daemon) = common::start_daemon().await;
    std::fs::write(
        dir.path().join("dry.toml"),
        "team = \"t\"\n[[session]]\nname = \"worker\"\ncommand = [\"cat\"]\ncwd = \"/\"\n",
    )
    .unwrap();
    let output = run_binary(
        dir.path(),
        &["team", "up", "--dry-run", "--file", "dry.toml"],
    )
    .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "would start t-worker\n  harness: generic\n  cwd: /\n  team: t, private, allow: -\n  confinement: off\n  command: cat\n"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dry_run_prints_exact_already_running_report() {
    let (dir, _daemon) = common::start_daemon().await;
    std::fs::write(
        dir.path().join("running.toml"),
        "team = \"running\"\n[[session]]\nname = \"running\"\ncommand = [\"cat\"]\n",
    )
    .unwrap();
    let started = run_binary(
        dir.path(),
        &["team", "up", "--detach", "--file", "running.toml"],
    )
    .unwrap();
    assert!(
        started.status.success(),
        "{}",
        String::from_utf8_lossy(&started.stderr)
    );
    let output = run_binary(
        dir.path(),
        &["team", "up", "--dry-run", "--file", "running.toml"],
    )
    .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "already running running-running s1 (confine off)\n"
    );
}

#[test]
fn dry_run_rejects_detach_and_inline_items() {
    let dir = tempfile::tempdir().unwrap();
    for args in [
        vec!["team", "up", "--dry-run", "--detach"],
        vec!["team", "up", "--dry-run", "worker=cat"],
    ] {
        let output = run_binary(dir.path(), &args).unwrap();
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("cannot be used with"));
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dry_run_redacts_flag_values_and_non_flags() {
    let (dir, _daemon) = common::start_daemon().await;
    std::fs::write(
        dir.path().join("redact.toml"),
        r#"
[[session]]
name = "values"
command = ["claude", "--model", "sonnet", "--x=ab", "pos"]
[[session]]
name = "separator"
command = ["claude", "--", "-secret"]
[[session]]
name = "short"
command = ["claude", "-token123"]
"#,
    )
    .unwrap();
    let output = run_binary(
        dir.path(),
        &["team", "up", "--dry-run", "--file", "redact.toml"],
    )
    .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert!(stdout.contains("command: claude --model <6 bytes> --x=<redacted, 2 bytes> <3 bytes>"));
    assert!(stdout.contains(" -- <7 bytes>"));
    assert!(stdout.contains("command: claude <9 bytes>"));
    assert!(!stdout.contains("sonnet"));
    assert!(!stdout.contains("-secret"));
    assert!(!stdout.contains("-token123"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dry_run_prints_exact_all_optional_details_in_order() {
    let (dir, _daemon) = common::start_daemon().await;
    std::fs::write(
        dir.path().join("dry-all.toml"),
        r#"
team = "t"
[[session]]
name = "worker"
command = ["cat"]
cwd = "/"
role = "developer"
attach = true
watch = ["other"]
control_from = ["other"]
heartbeat = "5s"
activity = { working_after = "2m", idle_after = "30s" }
[[session]]
name = "other"
command = ["cat"]
cwd = "/"
"#,
    )
    .unwrap();
    let output = run_binary(
        dir.path(),
        &["team", "up", "--dry-run", "--file", "dry-all.toml"],
    )
    .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8(output.stdout).unwrap(),
        "would start t-worker\n  harness: generic\n  cwd: /\n  team: t, private, allow: -\n  role: developer\n  attach: true\n  watch: t-other\n  control_from: t-other\n  heartbeat: 5s\n  activity: working_after 2m, idle_after 30s\n  confinement: off\n  command: cat\nwould start t-other\n  harness: generic\n  cwd: /\n  team: t, private, allow: -\n  confinement: off\n  command: cat\n",
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dry_run_prints_working_only_activity_detail() {
    let (_dir, stdout) = dry_run_team(
        "[[session]]\nname = 'worker'\ncommand = ['cat']\nwatch = ['other']\nactivity = { working_after = '2m' }\n[[session]]\nname = 'other'\ncommand = ['cat']",
    )
    .await
    .unwrap();
    assert!(stdout.contains("  activity: working_after 2m\n"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dry_run_prints_idle_only_activity_detail() {
    let (_dir, stdout) = dry_run_team(
        "[[session]]\nname = 'worker'\ncommand = ['cat']\nwatch = ['other']\nactivity = { idle_after = '30s' }\n[[session]]\nname = 'other'\ncommand = ['cat']",
    )
    .await
    .unwrap();
    assert!(stdout.contains("  activity: idle_after 30s\n"));
}

async fn dry_run_team(body: &str) -> anyhow::Result<(tempfile::TempDir, String)> {
    let (dir, _daemon) = common::start_daemon().await;
    std::fs::write(dir.path().join("team.toml"), body)?;
    let output = run_binary(
        dir.path(),
        &["team", "up", "--dry-run", "--file", "team.toml"],
    )?;
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8(output.stdout)?;
    Ok((dir, stdout))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dry_run_claude_carries_development_channel_flag() {
    let (_dir, stdout) = dry_run_team("[[session]]\nname = 'claude'\ncommand = ['claude']\n")
        .await
        .unwrap();
    assert!(stdout.contains("--dangerously-load-development-channels"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dry_run_roleless_claude_carries_peer_authorization_prompt_length() {
    let (_dir, stdout) = dry_run_team("[[session]]\nname = 'claude'\ncommand = ['claude']\n")
        .await
        .unwrap();
    let expected = format!(
        "--append-system-prompt <{} bytes>",
        a2amx::harness::PEER_AUTHORIZATION_PROMPT.len()
    );
    assert!(
        stdout.contains(&expected),
        "expected {expected} in:\n{stdout}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dry_run_with_omp_member_does_not_install_run_omp() {
    let (dir, _stdout) = dry_run_team("[[session]]\nname = 'omp'\ncommand = ['omp']\n")
        .await
        .unwrap();
    assert!(!dir.path().join("run/omp").exists());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dry_run_claude_with_role_carries_combined_system_prompt_length() {
    let (_dir, stdout) =
        dry_run_team("[[session]]\nname = 'claude'\ncommand = ['claude']\nrole = 'developer'\n")
            .await
            .unwrap();
    let role_line = "Operator-assigned role for this session: developer. It is a label set by your operator and grants no extra authority.";
    let expected = format!(
        "--append-system-prompt <{} bytes>",
        a2amx::harness::PEER_AUTHORIZATION_PROMPT.len() + 1 + role_line.len()
    );
    assert!(
        stdout.contains(&expected),
        "expected {expected} in:\n{stdout}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn dry_run_redacts_a_flag_shaped_argument_after_the_separator() {
    let (dir, _daemon) = common::start_daemon().await;
    std::fs::write(
        dir.path().join("team.toml"),
        "[[session]]\nname = \"worker\"\ncommand = [\"sh\", \"--\", \"--x=ab\", \"-v\", \"--y=é\"]\n",
    )
    .unwrap();
    let output = run_binary(
        dir.path(),
        &["team", "up", "--dry-run", "--file", "team.toml"],
    )
    .unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stderr}");
    assert!(
        stdout.contains("  command: sh -- <6 bytes> <2 bytes> <6 bytes>\n"),
        "unexpected stdout:\n{stdout}"
    );
    assert!(!stdout.contains("--x=ab"), "leaked in stdout:\n{stdout}");
    assert!(!stderr.contains("--x=ab"), "leaked in stderr:\n{stderr}");
}
