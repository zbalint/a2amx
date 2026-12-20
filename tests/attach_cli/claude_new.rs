use super::*;

async fn wait_for_file(path: &Path, lines: usize) -> String {
    let path = path.to_owned();
    eventually(move || {
        let path = path.clone();
        async move {
            let content = std::fs::read_to_string(path).ok()?;
            (content.lines().count() == lines).then_some(content)
        }
    })
    .await
}

/// A prepared `a2amx new --detach --harness claude --no-channel <flags>` whose child writes its arguments, one per line, to the returned capture file.
fn claude_new_capture(
    home: &Path,
    flags: &[&str],
) -> anyhow::Result<(Command, tempfile::NamedTempFile)> {
    let capture = tempfile::NamedTempFile::new_in(home)?;
    let mut args = vec!["new", "--detach", "--harness", "claude", "--no-channel"];
    args.extend_from_slice(flags);
    args.extend_from_slice(&[
        "--",
        "sh",
        "-c",
        "printf '%s\\n' \"$@\" >\"$OUT\"; sleep 30",
        "sh",
    ]);
    let mut command = Command::new(env!("CARGO_BIN_EXE_a2amx"));
    command
        .args(cli_args(home, &args))
        .env("OUT", capture.path())
        .stdin(Stdio::null());
    Ok((command, capture))
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn claude_new_wires_mcp_and_optional_peer_authorization() -> anyhow::Result<()> {
    let (dir, _daemon) = common::start_daemon().await;
    let (mut first_cmd, first) = claude_new_capture(dir.path(), &[])?;
    let first_output = first_cmd.output()?;
    assert_eq!(first_output.status.code(), Some(0));
    let first_args = wait_for_file(first.path(), 8).await;
    let first_args: Vec<&str> = first_args.lines().collect();
    assert_eq!(first_args.len(), 8);
    assert_eq!(first_args[0], "--mcp-config");
    let config: serde_json::Value = serde_json::from_str(first_args[1])?;
    let expected_exe = std::fs::canonicalize(env!("CARGO_BIN_EXE_a2amx"))?
        .to_string_lossy()
        .into_owned();
    assert_eq!(
        config["mcpServers"]["a2amx"]["command"],
        serde_json::Value::String(expected_exe.clone())
    );
    assert_eq!(
        config["mcpServers"]["a2amx"]["args"],
        serde_json::json!(["mcp"])
    );
    assert_eq!(first_args[2], "--allowedTools");
    assert_eq!(
        first_args[3],
        "mcp__a2amx__list_agents,mcp__a2amx__send_message,mcp__a2amx__message_status,mcp__a2amx__reset_session"
    );
    assert_eq!(first_args[4], "--append-system-prompt");
    assert_eq!(first_args[5], a2amx::harness::PEER_AUTHORIZATION_PROMPT);
    assert_eq!(first_args[6], "--settings");
    let settings: serde_json::Value = serde_json::from_str(first_args[7])?;
    assert_eq!(
        settings["hooks"]["UserPromptSubmit"][0]["hooks"][0]["command"],
        format!("'{expected_exe}' hook")
    );

    let (mut second_cmd, second) = claude_new_capture(dir.path(), &["--no-authorize-peers"])?;
    let second_output = second_cmd.output()?;
    assert_eq!(second_output.status.code(), Some(0));
    let second_args = wait_for_file(second.path(), 6).await;
    let second_args: Vec<&str> = second_args.lines().collect();
    assert_eq!(second_args.len(), 6);
    assert_eq!(
        second_args,
        vec![
            "--mcp-config",
            first_args[1],
            "--allowedTools",
            "mcp__a2amx__list_agents,mcp__a2amx__send_message,mcp__a2amx__message_status,mcp__a2amx__reset_session",
            "--settings",
            first_args[7],
        ]
    );
    Ok(())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn claude_new_chains_the_status_line_from_the_claude_config_dir() -> anyhow::Result<()> {
    let (dir, _daemon) = common::start_daemon().await;
    let cfg_dir = dir.path().join("cfg");
    let work_dir = dir.path().join("work");
    let home_dir = dir.path().join("home");
    std::fs::create_dir_all(&cfg_dir)?;
    std::fs::create_dir_all(&work_dir)?;
    std::fs::create_dir_all(&home_dir)?;
    std::fs::write(
        cfg_dir.join("settings.json"),
        r#"{"statusLine":{"type":"command","command":"echo cfg-dir-status-line"}}"#,
    )?;

    let (mut command, capture) = claude_new_capture(dir.path(), &[])?;
    let output = command
        .current_dir(&work_dir)
        .env("CLAUDE_CONFIG_DIR", &cfg_dir)
        .env("HOME", &home_dir)
        .output()?;
    assert_eq!(output.status.code(), Some(0));

    let args = wait_for_file(capture.path(), 8).await;
    let args: Vec<&str> = args.lines().collect();
    assert_eq!(args.len(), 8);
    assert_eq!(args[6], "--settings");
    let settings: serde_json::Value = serde_json::from_str(args[7])?;
    let command = settings["statusLine"]["command"]
        .as_str()
        .context("missing statusLine.command")?;
    assert!(
        command.contains("statusline --report"),
        "statusLine.command: {command}"
    );
    assert!(
        command.contains("cfg-dir-status-line"),
        "statusLine.command: {command}"
    );
    Ok(())
}
