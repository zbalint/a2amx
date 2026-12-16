use super::*;

use std::os::unix::fs::symlink;

const SLACK_WARNING: &str = "warning: the Slack provider does not check the workspace size; max_members is not enforced (backlog G18)";
const SLACK_CONFIG: &str = "provider = \"slack\"\nworkspace_id = \"T12345678\"\n";

fn slack_home() -> tempfile::TempDir {
    let home = tempfile::tempdir().unwrap();
    let layout = a2amx::layout::Layout::new(home.path().to_path_buf());
    layout.ensure().unwrap();
    write_private(&layout.gateway_config(), SLACK_CONFIG);
    write_private(&layout.slack_bot_token(), "xoxb-bot\n");
    write_private(&layout.slack_app_token(), "xapp-app\n");
    write_private(
        &layout.pairing(),
        r#"{"workspace_id":"T12345678","user_id":"U12345678"}"#,
    );
    home
}

fn gateway_run(home: &Path, extra: &[&str]) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_a2amx"));
    command.args(["--home"]).arg(home).args(["gateway", "run"]);
    command.args(extra);
    command.output().unwrap()
}

#[test]
fn gateway_up_refuses_missing_inputs_and_symlinked_link() {
    let home = tempfile::tempdir().unwrap();
    prepare_state(home.path());
    fs::remove_file(a2amx::layout::Layout::new(home.path().to_path_buf()).gateway_config())
        .unwrap();
    let output = run_gateway_up(home.path(), false, "");
    assert_error_contains(output, "gateway.toml");

    let home = tempfile::tempdir().unwrap();
    prepare_state(home.path());
    fs::remove_file(a2amx::layout::Layout::new(home.path().to_path_buf()).discord_token()).unwrap();
    let output = run_gateway_up(home.path(), false, "");
    assert_error_contains(output, "discord.token");

    let home = tempfile::tempdir().unwrap();
    prepare_state(home.path());
    fs::remove_dir_all(a2amx::layout::Layout::new(home.path().to_path_buf()).link_dir()).unwrap();
    let output = run_gateway_up(home.path(), false, "");
    assert_error_contains(
        output,
        "the a2amx daemon is not running in this a2amx directory; start it first",
    );

    let home = tempfile::tempdir().unwrap();
    prepare_state(home.path());
    let target = home.path().join("link-target");
    fs::create_dir(&target).unwrap();
    fs::remove_dir_all(a2amx::layout::Layout::new(home.path().to_path_buf()).link_dir()).unwrap();
    symlink(
        &target,
        a2amx::layout::Layout::new(home.path().to_path_buf()).link_dir(),
    )
    .unwrap();
    let output = run_gateway_up(home.path(), false, "");
    assert_error_contains(
        output,
        "the a2amx daemon is not running in this a2amx directory; start it first",
    );
}

#[test]
fn gateway_up_refuses_each_missing_link_file() {
    for missing in ["addr", "gateway.token"] {
        let home = tempfile::tempdir().unwrap();
        prepare_state(home.path());
        fs::remove_file(
            a2amx::layout::Layout::new(home.path().to_path_buf())
                .link_dir()
                .join(missing),
        )
        .unwrap();
        let output = run_gateway_up(home.path(), false, "");
        assert_error_contains(
            output,
            "the a2amx daemon is not running in this a2amx directory; start it first",
        );
    }
}

#[test]
fn gateway_up_requires_pairing_without_fallback() {
    let home = tempfile::tempdir().unwrap();
    prepare_state(home.path());
    fs::remove_file(a2amx::layout::Layout::new(home.path().to_path_buf()).pairing()).unwrap();
    let output = run_gateway_up(home.path(), false, "");
    assert_error_contains(output, "not paired; run with --pair");
}

#[tokio::test]
async fn gateway_up_requires_bubblewrap_without_fallback_with_running_daemon() {
    let (home, daemon) = common::start_daemon().await;
    prepare_gateway_files(home.path());
    let output = run_gateway_up(home.path(), false, "");
    assert_error_contains(
        output,
        "bubblewrap is required to run the gateway; it never runs unconfined",
    );
    daemon.shutdown().await.unwrap();
}

#[test]
fn gateway_up_refuses_a_bubblewrap_that_fails_preflight() {
    let home = tempfile::tempdir().unwrap();
    prepare_state(home.path());
    let path = tempfile::tempdir().unwrap();
    symlink("/bin/false", path.path().join("bwrap")).unwrap();
    let path = path.path().to_string_lossy().into_owned();
    let output = run_gateway_up(home.path(), false, &path);
    assert_error_contains(
        output,
        "bubblewrap is required to run the gateway; it never runs unconfined",
    );
}

#[test]
fn up_for_slack_fails_before_bwrap_naming_a_missing_app_token_file() {
    let home = tempfile::tempdir().unwrap();
    let layout = a2amx::layout::Layout::new(home.path().to_path_buf());
    layout.ensure().unwrap();
    write_private(&layout.gateway_config(), SLACK_CONFIG);
    write_private(&layout.slack_bot_token(), "xoxb-bot\n");
    let output = run_gateway_up(home.path(), false, "");
    assert_error_contains(output, "slack-app.token");
}

#[test]
fn gateway_up_refuses_preflight_and_link_failures_without_creating_lock() {
    let home = tempfile::tempdir().unwrap();
    prepare_state(home.path());
    let path = tempfile::tempdir().unwrap();
    symlink("/bin/false", path.path().join("bwrap")).unwrap();
    let path = path.path().to_string_lossy().into_owned();
    let output = run_gateway_up(home.path(), false, &path);
    assert_error_contains(
        output,
        "bubblewrap is required to run the gateway; it never runs unconfined",
    );
    assert!(!home.path().join("run/gateway.lock").exists());

    let home = tempfile::tempdir().unwrap();
    prepare_state(home.path());
    fs::remove_file(a2amx::layout::Layout::new(home.path().to_path_buf()).link_addr()).unwrap();
    let output = run_gateway_up(home.path(), false, "");
    assert_error_contains(
        output,
        "the a2amx daemon is not running in this a2amx directory; start it first",
    );
    assert!(!home.path().join("run/gateway.lock").exists());
}

#[test]
fn gateway_run_for_slack_prints_the_unenforced_member_limit_warning_once() {
    let home = slack_home();
    let out_slack = gateway_run(home.path(), &[]);
    assert!(!out_slack.status.success());
    let stderr_slack = String::from_utf8_lossy(&out_slack.stderr);
    assert_eq!(
        stderr_slack.matches(SLACK_WARNING).count(),
        1,
        "{stderr_slack}"
    );
}

#[test]
fn gateway_run_for_slack_with_pair_only_prints_no_warning() {
    let home = slack_home();
    let out_pair_only = gateway_run(home.path(), &["--pair-only"]);
    assert!(!out_pair_only.status.success());
    let stderr_pair_only = String::from_utf8_lossy(&out_pair_only.stderr);
    assert!(
        !stderr_pair_only.contains(SLACK_WARNING),
        "{stderr_pair_only}"
    );
}

#[test]
fn gateway_run_for_discord_prints_no_warning() {
    let home = tempfile::tempdir().unwrap();
    prepare_state(home.path());
    let out_discord = gateway_run(home.path(), &[]);
    assert!(!out_discord.status.success());
    let stderr_discord = String::from_utf8_lossy(&out_discord.stderr);
    assert!(!stderr_discord.contains(SLACK_WARNING), "{stderr_discord}");
}
