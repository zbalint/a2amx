use super::*;

#[test]
fn claude_settings_inline_preserves_user_settings_and_prompt() {
    let cwd_dir = TempDir::new().expect("temporary Claude cwd");
    let config_dir = TempDir::new().expect("temporary Claude config dir");
    let argv = wire_plain(
        &[
            "claude",
            "--settings",
            r#"{"model":"opus"}"#,
            "--",
            "prompt",
        ],
        cwd_dir.path(),
        config_dir.path(),
    )
    .expect("Claude argv wiring");
    assert_eq!(
        argv.iter()
            .filter(|argument| *argument == "--settings")
            .count(),
        1
    );
    assert_eq!(&argv[1..2], ["--mcp-config"]);
    assert_eq!(argv[5], "--settings");
    assert_eq!(
        serde_json::from_str::<serde_json::Value>(&argv[6]).expect("merged settings JSON"),
        serde_json::json!({
            "model": "opus",
            "hooks": {"UserPromptSubmit": [{
                "hooks": [{"type": "command", "command": "'/usr/bin/a2amx' hook", "timeout": 5}]
            }]},
            "statusLine": {
                "type": "command",
                "command": "'/usr/bin/a2amx' statusline"
            }
        })
    );
    assert_eq!(&argv[7..], ["--", "prompt"]);
}

#[test]
fn claude_settings_equal_form_and_whitespace_are_inline() {
    let equal = wire_plain(
        &["claude", r#"--settings={"model":"opus"}"#, "--", "prompt"],
        Path::new("."),
        Path::new("/nonexistent/a2amx-config"),
    )
    .expect("Claude argv wiring");
    let settings = merged_settings(&equal);
    assert_eq!(settings["model"], "opus");
    assert!(
        !equal
            .iter()
            .any(|argument| argument.starts_with("--settings="))
    );

    let whitespace = wire_plain(
        &["claude", "--settings", r#" {"a":1} "#],
        Path::new("."),
        Path::new("/nonexistent/a2amx-config"),
    )
    .expect("Claude argv wiring");
    let settings = merged_settings(&whitespace);
    assert_eq!(settings["a"], 1);
}

#[test]
fn claude_settings_existing_hooks_are_preserved_and_extended() {
    let argv = wire_plain(
        &[
            "claude",
            "--settings",
            r#"{"disableAllHooks":true,"hooks":{"UserPromptSubmit":[{"hooks":[{"type":"command","command":"x"}]}],"Stop":[1]}}"#,
        ],
        Path::new("."),
        Path::new("/nonexistent/a2amx-config"),
    )
    .expect("Claude argv wiring");
    let settings = merged_settings(&argv);
    assert_eq!(settings["disableAllHooks"], true);
    assert_eq!(settings["hooks"]["Stop"], serde_json::json!([1]));
    assert_eq!(
        settings["hooks"]["UserPromptSubmit"]
            .as_array()
            .expect("UserPromptSubmit array")
            .len(),
        2
    );
    assert_eq!(
        settings["hooks"]["UserPromptSubmit"][0],
        serde_json::json!({"hooks":[{"type":"command","command":"x"}]})
    );
    assert_eq!(
        settings["hooks"]["UserPromptSubmit"][1]["hooks"][0]["command"],
        "'/usr/bin/a2amx' hook"
    );
}

#[test]
fn claude_settings_file_forms_resolve_against_session_cwd() {
    let directory = TempDir::new().expect("temporary settings directory");
    let file = directory.path().join("settings.json");
    std::fs::write(&file, r#"{"model":"opus","env":{"A2AMX_TEST":"visible"}}"#)
        .expect("settings file");

    for value in [
        file.to_string_lossy().into_owned(),
        "settings.json".to_owned(),
    ] {
        let argv = wire_plain(
            &["claude", "--settings", value.as_str()],
            directory.path(),
            Path::new("/nonexistent/a2amx-config"),
        )
        .expect("Claude argv wiring");
        let settings = merged_settings(&argv);
        assert_eq!(settings["model"], "opus");
        assert_eq!(settings["env"]["A2AMX_TEST"], "visible");
        assert_eq!(
            settings["hooks"]["UserPromptSubmit"]
                .as_array()
                .expect("UserPromptSubmit array")
                .len(),
            1
        );
    }
}

#[test]
fn claude_settings_last_occurrence_wins() {
    let argv = wire_plain(
        &[
            "claude",
            "--settings",
            r#"{"model":"first"}"#,
            "--settings={\"model\":\"last\"}",
        ],
        Path::new("."),
        Path::new("/nonexistent/a2amx-config"),
    )
    .expect("Claude argv wiring");
    assert_eq!(
        argv.iter()
            .filter(|argument| *argument == "--settings")
            .count(),
        1
    );
    let settings = merged_settings(&argv);
    assert_eq!(settings["model"], "last");
}

#[test]
fn claude_channel_settings_merge_matches_plain_launch() {
    let argv = harness::wire_claude_argv(harness::ClaudeArgvOptions {
        argv: vec![
            "claude".into(),
            "--settings".into(),
            r#"{"model":"opus"}"#.into(),
            "--".into(),
            "prompt".into(),
        ],
        exe: Path::new("/usr/bin/a2amx"),
        cwd: Path::new("."),
        config_dir: Path::new("/nonexistent/a2amx-config"),
        authorize_peers: false,
        role: None,
        channel: true,
    })
    .expect("Claude channel argv wiring");
    assert_eq!(
        argv.iter()
            .filter(|argument| *argument == "--settings")
            .count(),
        1
    );
    let settings = merged_settings(&argv);
    assert_eq!(settings["model"], "opus");
    assert_eq!(
        settings["hooks"]["UserPromptSubmit"]
            .as_array()
            .map(Vec::len),
        Some(1)
    );
    assert_eq!(&argv[argv.len() - 2..], ["--", "prompt"]);
}
