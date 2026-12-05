#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::io::Write;
use std::process::{Command, Stdio};

const BIN: &str = env!("CARGO_BIN_EXE_a2amx");

#[test]
fn gateway_token_with_an_empty_line_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("state");
    let mut command = Command::new(BIN);
    command
        .args(["--home", home.to_str().unwrap(), "gateway", "token"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn().unwrap();
    child.stdin.as_mut().unwrap().write_all(b"\n").unwrap();
    drop(child.stdin.take());
    let output = child.wait_with_output().unwrap();

    assert!(!output.status.success());
    assert_eq!(
        String::from_utf8_lossy(&output.stderr),
        "a2amx: gateway token is empty\n"
    );
    assert!(!home.join("config/secrets/discord.token").exists());
}

#[test]
fn token_app_flag_writes_slack_app_token_mode_0600_under_a_slack_config() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("state");
    let config_dir = home.join("config");
    std::fs::create_dir_all(&config_dir).unwrap();
    std::fs::write(config_dir.join("gateway.toml"), "provider = \"slack\"\n").unwrap();
    std::fs::set_permissions(
        config_dir.join("gateway.toml"),
        std::fs::Permissions::from_mode(0o600),
    )
    .unwrap();

    let mut command = Command::new(BIN);
    command
        .args([
            "--home",
            home.to_str().unwrap(),
            "gateway",
            "token",
            "--app",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn().unwrap();
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(b"  xapp-1-test-token  \n")
        .unwrap();
    drop(child.stdin.take());
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{output:?}");
    let path = home.join("config/secrets/slack-app.token");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "xapp-1-test-token");
    assert_eq!(
        std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
}

#[test]
fn token_without_app_flag_writes_slack_bot_token_under_a_slack_config() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("state");
    let config_dir = home.join("config");
    std::fs::create_dir_all(&config_dir).unwrap();
    std::fs::write(config_dir.join("gateway.toml"), "provider = \"slack\"\n").unwrap();
    std::fs::set_permissions(
        config_dir.join("gateway.toml"),
        std::fs::Permissions::from_mode(0o600),
    )
    .unwrap();

    let mut command = Command::new(BIN);
    command
        .args(["--home", home.to_str().unwrap(), "gateway", "token"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn().unwrap();
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(b"xoxb-test-token\n")
        .unwrap();
    drop(child.stdin.take());
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{output:?}");
    let path = home.join("config/secrets/slack-bot.token");
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "xoxb-test-token");
    assert_eq!(
        std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
        0o600
    );
}

#[test]
fn token_app_flag_is_refused_for_discord_and_writes_nothing() {
    use std::os::unix::fs::PermissionsExt;

    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("state");
    let config_dir = home.join("config");
    std::fs::create_dir_all(&config_dir).unwrap();
    std::fs::write(config_dir.join("gateway.toml"), "provider = \"discord\"\n").unwrap();
    std::fs::set_permissions(
        config_dir.join("gateway.toml"),
        std::fs::Permissions::from_mode(0o600),
    )
    .unwrap();

    let mut command = Command::new(BIN);
    command
        .args([
            "--home",
            home.to_str().unwrap(),
            "gateway",
            "token",
            "--app",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn().unwrap();
    let _ = child.stdin.take();
    let output = child.wait_with_output().unwrap();
    assert!(!output.status.success(), "{output:?}");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("the Discord provider has no app token"),
        "{stderr}"
    );
    assert!(!home.join("config/secrets/discord.token").exists());
    assert!(!home.join("config/secrets/slack-app.token").exists());
}

#[test]
fn token_still_defaults_to_discord_without_a_gateway_file() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("state");
    let mut command = Command::new(BIN);
    command
        .args(["--home", home.to_str().unwrap(), "gateway", "token"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = command.spawn().unwrap();
    child
        .stdin
        .as_mut()
        .unwrap()
        .write_all(b"discord-bot-token\n")
        .unwrap();
    drop(child.stdin.take());
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(
        std::fs::read_to_string(home.join("config/secrets/discord.token")).unwrap(),
        "discord-bot-token"
    );
    assert!(!home.join("config/secrets/slack-bot.token").exists());
}
