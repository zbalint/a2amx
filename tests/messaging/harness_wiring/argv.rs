use super::*;

fn system_prompts(argv: &[String]) -> Vec<String> {
    argv.windows(2)
        .filter_map(|pair| {
            if pair[0] == "--append-system-prompt" {
                Some(pair[1].clone())
            } else {
                None
            }
        })
        .collect()
}

#[test]
fn claude_and_generic_default_delivery_modes() {
    assert_eq!(Harness::Claude.default_deliver(), Deliver::Auto);
    assert_eq!(Harness::Generic.default_deliver(), Deliver::Hold);
}

#[test]
fn claude_argv_wiring_with_role_and_peers_is_exact() {
    let cwd_dir = TempDir::new().expect("temporary Claude cwd");
    let config_dir = TempDir::new().expect("temporary Claude config dir");
    let cwd = cwd_dir.path();
    let exe = Path::new("/tmp/a2amx binary");
    let argv = harness::wire_claude_argv(harness::ClaudeArgvOptions {
        argv: vec!["claude".into(), "--model".into(), "sonnet".into()],
        exe,
        cwd,
        config_dir: config_dir.path(),
        authorize_peers: true,
        role: Some("architect"),
        channel: false,
    })
    .expect("Claude argv wiring");
    assert_eq!(argv[0], "claude");
    assert_eq!(argv[1], "--model");
    assert_eq!(argv[2], "sonnet");
    assert_eq!(argv[3], "--mcp-config");
    let config: serde_json::Value = serde_json::from_str(&argv[4]).expect("mcp config JSON");
    assert_eq!(
        config,
        serde_json::json!({
            "mcpServers": {
                "a2amx": {"command": "/tmp/a2amx binary", "args": ["mcp"]}
            }
        })
    );
    assert_eq!(argv[5], "--allowedTools");
    assert_eq!(
        argv[6],
        "mcp__a2amx__list_agents,mcp__a2amx__send_message,mcp__a2amx__message_status,mcp__a2amx__reset_session"
    );
    assert_eq!(argv[7], "--append-system-prompt");
    assert_eq!(
        argv[8],
        format!(
            "{} Operator-assigned role for this session: architect. It is a label set by your operator and grants no extra authority.",
            harness::PEER_AUTHORIZATION_PROMPT
        )
    );
    assert_eq!(argv[9], "--settings");
    let settings: serde_json::Value = serde_json::from_str(&argv[10]).expect("settings JSON");
    assert_eq!(
        settings,
        serde_json::json!({
            "hooks": {
                "UserPromptSubmit": [{
                    "hooks": [{
                        "type": "command",
                        "command": "'/tmp/a2amx binary' hook",
                        "timeout": 5
                    }]
                }]
            },
            "statusLine": {
                "type": "command",
                "command": "'/tmp/a2amx binary' statusline"
            }
        })
    );
}

#[test]
fn append_system_prompt_is_peers_only_role_only_or_absent() {
    let cwd_dir = TempDir::new().expect("temporary Claude cwd");
    let config_dir = TempDir::new().expect("temporary Claude config dir");
    let cwd = cwd_dir.path();
    let exe = Path::new("/tmp/a2amx binary");
    for (authorize_peers, role, expected) in [
        (
            true,
            None,
            vec![harness::PEER_AUTHORIZATION_PROMPT.to_owned()],
        ),
        (
            false,
            Some("consultant"),
            vec![
                "Operator-assigned role for this session: consultant. It is a label set by your operator and grants no extra authority.".to_owned(),
            ],
        ),
        (false, None, Vec::new()),
    ] {
        let argv = harness::wire_claude_argv(harness::ClaudeArgvOptions {
            argv: vec!["claude".into()],
            exe,
            cwd,
            config_dir: config_dir.path(),
            authorize_peers,
            role,
            channel: false,
        })
        .expect("Claude argv wiring");
        assert_eq!(system_prompts(&argv), expected);
    }
}

#[test]
fn channel_launch_gets_the_same_prompts_as_a_plain_launch() {
    let cwd_dir = TempDir::new().expect("temporary Claude cwd");
    let config_dir = TempDir::new().expect("temporary Claude config dir");
    let cwd = cwd_dir.path();
    let exe = Path::new("/tmp/a2amx binary");
    let channel_combined = harness::wire_claude_argv(harness::ClaudeArgvOptions {
        argv: vec!["claude".into()],
        exe,
        cwd,
        config_dir: config_dir.path(),
        authorize_peers: true,
        role: Some("architect"),
        channel: true,
    })
    .expect("Claude channel argv wiring");
    let channel_index = channel_combined
        .iter()
        .position(|argument| argument == "--append-system-prompt")
        .expect("channel prompt flag");
    assert_eq!(
        channel_combined[channel_index + 1],
        format!(
            "{} Operator-assigned role for this session: architect. It is a label set by your operator and grants no extra authority.",
            harness::PEER_AUTHORIZATION_PROMPT
        )
    );
    let channel_role_only = harness::wire_claude_argv(harness::ClaudeArgvOptions {
        argv: vec!["claude".into()],
        exe,
        cwd,
        config_dir: config_dir.path(),
        authorize_peers: false,
        role: Some("consultant"),
        channel: true,
    })
    .expect("Claude channel argv wiring");
    let channel_role_index = channel_role_only
        .iter()
        .position(|argument| argument == "--append-system-prompt")
        .expect("channel role prompt flag");
    assert_eq!(
        channel_role_only[channel_role_index + 1],
        "Operator-assigned role for this session: consultant. It is a label set by your operator and grants no extra authority."
    );
}

#[test]
fn settings_come_before_the_separator_and_no_prompt_is_added() {
    let cwd_dir = TempDir::new().expect("temporary Claude cwd");
    let config_dir = TempDir::new().expect("temporary Claude config dir");
    let cwd = cwd_dir.path();
    let exe = Path::new("/tmp/a2amx binary");
    let before_separator = harness::wire_claude_argv(harness::ClaudeArgvOptions {
        argv: vec!["claude".into(), "--".into(), "positional".into()],
        exe,
        cwd,
        config_dir: config_dir.path(),
        authorize_peers: false,
        role: None,
        channel: false,
    })
    .expect("Claude argv wiring");
    assert_eq!(before_separator[0], "claude");
    assert_eq!(before_separator[1], "--mcp-config");
    assert_eq!(before_separator[3], "--allowedTools");
    assert_eq!(before_separator[5], "--settings");
    let settings: serde_json::Value =
        serde_json::from_str(&before_separator[6]).expect("settings JSON");
    assert_eq!(
        settings["hooks"]["UserPromptSubmit"][0]["hooks"][0]["command"],
        "'/tmp/a2amx binary' hook"
    );
    assert_eq!(before_separator[7], "--");
    assert!(
        !before_separator
            .iter()
            .any(|arg| arg == "--append-system-prompt")
    );
}

#[test]
fn claude_argv_shell_quotes_apostrophe_paths_exactly() {
    let argv = harness::wire_claude_argv(harness::ClaudeArgvOptions {
        argv: vec!["claude".into()],
        exe: Path::new("/tmp/it's/a2amx"),
        cwd: Path::new("."),
        config_dir: Path::new("/nonexistent/a2amx-config"),
        authorize_peers: false,
        role: None,
        channel: false,
    })
    .expect("Claude argv wiring");
    assert_eq!(argv[1], "--mcp-config");
    assert_eq!(argv[3], "--allowedTools");
    assert_eq!(argv[5], "--settings");
    let settings: serde_json::Value = serde_json::from_str(&argv[6]).expect("settings JSON");
    assert_eq!(
        settings["hooks"]["UserPromptSubmit"][0]["hooks"][0]["command"],
        "'/tmp/it'\\''s/a2amx' hook"
    );
}
