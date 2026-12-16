use super::*;

fn status_line_sources() -> (TempDir, TempDir) {
    let cwd = TempDir::new().expect("temporary Claude cwd");
    let config = TempDir::new().expect("temporary Claude config");
    std::fs::create_dir(cwd.path().join(".claude")).expect("Claude directory");
    std::fs::write(
        cwd.path().join(".claude/settings.local.json"),
        r#"{"statusLine":{"type":"command","command":"local","padding":2,"refreshInterval":4}}"#,
    )
    .expect("local settings");
    std::fs::write(
        cwd.path().join(".claude/settings.json"),
        r#"{"statusLine":{"type":"command","command":"project"}}"#,
    )
    .expect("project settings");
    std::fs::write(
        config.path().join("settings.json"),
        r#"{"statusLine":{"type":"command","command":"global"}}"#,
    )
    .expect("global settings");
    (cwd, config)
}

fn invalid_status_line_sources() -> (TempDir, TempDir) {
    let cwd = TempDir::new().expect("temporary Claude cwd");
    let config = TempDir::new().expect("temporary Claude config");
    std::fs::create_dir(cwd.path().join(".claude")).expect("Claude directory");
    std::fs::write(cwd.path().join(".claude/settings.local.json"), "{").expect("invalid local");
    std::fs::write(
        cwd.path().join(".claude/settings.json"),
        r#"{"statusLine":{"type":"other","command":"untouched"}}"#,
    )
    .expect("project settings");
    std::fs::write(config.path().join("settings.json"), "[]").expect("invalid global shape");
    (cwd, config)
}

#[test]
fn inline_status_line_wins_with_its_padding_and_refresh_interval() {
    let (cwd, config) = status_line_sources();
    let argv = wire_plain(
        &[
            "claude",
            "--settings",
            r#"{"statusLine":{"type":"command","command":"inline","padding":7,"refreshInterval":9}}"#,
        ],
        cwd.path(),
        config.path(),
    )
    .expect("Claude argv wiring");
    let settings = merged_settings(&argv);
    assert_eq!(settings["statusLine"]["padding"], 7);
    assert_eq!(settings["statusLine"]["refreshInterval"], 9);
    assert!(
        settings["statusLine"]["command"]
            .as_str()
            .unwrap()
            .contains("inline")
    );
}

#[test]
fn local_settings_status_line_wins_over_project_and_global() {
    let (cwd, config) = status_line_sources();
    let argv = wire_plain(&["claude"], cwd.path(), config.path()).expect("Claude argv wiring");
    let settings = merged_settings(&argv);
    assert_eq!(settings["statusLine"]["padding"], 2);
    assert_eq!(settings["statusLine"]["refreshInterval"], 4);
    assert!(
        settings["statusLine"]["command"]
            .as_str()
            .unwrap()
            .contains("local")
    );
}

#[test]
fn project_settings_status_line_wins_when_local_is_absent() {
    let (cwd, config) = status_line_sources();
    std::fs::remove_file(cwd.path().join(".claude/settings.local.json")).unwrap();
    let argv = wire_plain(&["claude"], cwd.path(), config.path()).unwrap();
    let settings = merged_settings(&argv);
    assert!(
        settings["statusLine"]["command"]
            .as_str()
            .unwrap()
            .contains("project")
    );
}

#[test]
fn global_settings_status_line_is_used_when_only_it_remains() {
    let (cwd, config) = status_line_sources();
    std::fs::remove_file(cwd.path().join(".claude/settings.local.json")).unwrap();
    std::fs::remove_file(cwd.path().join(".claude/settings.json")).unwrap();
    let argv = wire_plain(&["claude"], cwd.path(), config.path()).unwrap();
    let settings = merged_settings(&argv);
    assert!(
        settings["statusLine"]["command"]
            .as_str()
            .unwrap()
            .contains("global")
    );
}

#[test]
fn invalid_status_line_sources_leave_the_project_status_line_untouched() {
    let (cwd, config) = invalid_status_line_sources();
    let argv = wire_plain(&["claude"], cwd.path(), config.path()).expect("Claude argv wiring");
    let settings = merged_settings(&argv);
    assert_eq!(
        settings["statusLine"],
        serde_json::json!({"type":"other","command":"untouched"})
    );
}

#[test]
fn a_control_character_in_an_inline_status_line_command_is_kept_as_given() {
    let (cwd, config) = invalid_status_line_sources();
    let argv = wire_plain(
        &[
            "claude",
            "--settings",
            r#"{"statusLine":{"type":"command","command":"bad\u0000command"}}"#,
        ],
        cwd.path(),
        config.path(),
    )
    .expect("Claude argv wiring");
    let settings = merged_settings(&argv);
    assert_eq!(
        settings["statusLine"],
        serde_json::json!({"type":"command","command":"bad\u{0}command"})
    );
}
