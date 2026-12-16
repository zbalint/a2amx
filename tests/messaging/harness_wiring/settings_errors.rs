use super::*;

fn invalid_settings_files() -> TempDir {
    let directory = TempDir::new().expect("temporary settings directory");
    let invalid_file = directory.path().join("invalid.json");
    std::fs::write(&invalid_file, "{").expect("invalid settings file");
    let array_file = directory.path().join("array.json");
    std::fs::write(&array_file, "[1]").expect("array settings file");
    directory
}

#[test]
fn claude_settings_errors_fail_with_settings_context() {
    let directory = invalid_settings_files();
    let error = |args: &[&str]| {
        let error = wire_plain(
            args,
            directory.path(),
            Path::new("/nonexistent/a2amx-config"),
        )
        .expect_err("settings input should fail");
        assert!(
            error.to_string().contains("--settings"),
            "error lacked --settings context: {error}"
        );
    };

    error(&["claude", "--settings", "missing.json"]);
    error(&["claude", "--settings", "invalid.json"]);
    error(&["claude", "--settings", "{bad"]);
    error(&["claude", "--settings", "{bad}"]);
    error(&["claude", "--settings", "array.json"]);
    error(&["claude", "--settings", r#"{"hooks":3}"#]);
    error(&[
        "claude",
        "--settings",
        r#"{"hooks":{"UserPromptSubmit":"x"}}"#,
    ]);
    error(&["claude", "--settings"]);
    error(&["claude", "--settings="]);
}

#[test]
fn claude_settings_error_messages_are_exact() {
    let directory = invalid_settings_files();
    let cases: [(&[&str], &str); 10] = [
        (&["claude", "--settings"], "--settings is missing its value"),
        (
            &["claude", "--settings="],
            "--settings= needs a non-empty value",
        ),
        (
            &["claude", "--settings", "  "],
            "--settings needs a non-empty value",
        ),
        (
            &["claude", "--settings", "missing.json"],
            "cannot read --settings file missing.json",
        ),
        (
            &["claude", "--settings", "{"],
            "cannot read --settings file {",
        ),
        (
            &["claude", "--settings", "array.json"],
            "--settings JSON must be an object",
        ),
        (
            &["claude", "--settings=", "--settings"],
            "--settings= needs a non-empty value",
        ),
        (
            &["claude", "--settings", "{}", "--settings="],
            "--settings= needs a non-empty value",
        ),
        (
            &["claude", "--settings", "{x"],
            "cannot read --settings file {x",
        ),
        (
            &["claude", "--settings", "x}"],
            "cannot read --settings file x}",
        ),
    ];

    for (args, expected) in cases {
        let message = wire_plain(
            args,
            directory.path(),
            Path::new("/nonexistent/a2amx-config"),
        )
        .expect_err("settings input should fail")
        .to_string();
        assert_eq!(message, expected);
    }
}

#[test]
fn claude_settings_after_the_separator_are_untouched() {
    let after_separator = wire_plain(
        &["claude", "--", "--settings"],
        Path::new("."),
        Path::new("/nonexistent/a2amx-config"),
    )
    .expect("settings after -- should be untouched");
    assert_eq!(
        &after_separator[after_separator.len() - 2..],
        ["--", "--settings"]
    );
}
