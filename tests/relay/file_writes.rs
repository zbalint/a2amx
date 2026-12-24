use super::*;

#[test]
fn write_pairing_writes_workspace_id() {
    let home = tempdir().unwrap();
    valid_gateway(home.path());
    relay_files::write_pairing(
        home.path(),
        a2amx::config::Provider::Discord,
        &relay_files::Pairing {
            workspace_id: "123".into(),
            user_id: "456".into(),
        },
    )
    .unwrap();
    let raw = fs::read_to_string(home.path().join("state/gateway/pairing.json")).unwrap();
    assert_eq!(raw, r#"{"workspace_id":"123","user_id":"456"}"#);
    let loaded = relay_files::load(home.path()).unwrap();
    assert_eq!(loaded.pairing.as_ref().unwrap().workspace_id, "123");
    assert_eq!(loaded.pairing.as_ref().unwrap().user_id, "456");
}

#[test]
fn write_pairing_rejects_ids_the_provider_rejects() {
    let home = tempdir().unwrap();
    valid_gateway(home.path());
    for (workspace_id, user_id) in [("not-digits", "456"), ("123", "not-digits")] {
        let error = relay_files::write_pairing(
            home.path(),
            a2amx::config::Provider::Discord,
            &relay_files::Pairing {
                workspace_id: workspace_id.into(),
                user_id: user_id.into(),
            },
        )
        .unwrap_err()
        .to_string();
        assert!(
            error.contains("invalid pairing ids for the discord provider"),
            "{error}"
        );
    }
}

#[test]
fn write_token_refuses_wrong_prefix_by_kind_and_a_slack_token_for_discord() {
    let home = tempdir().unwrap();
    let layout = a2amx::layout::Layout::new(home.path().to_path_buf());
    layout.ensure().unwrap();

    let err_bot = relay_files::write_token(
        home.path(),
        a2amx::config::Provider::Slack,
        relay_files::TokenKind::Bot,
        "xapp-wrong-secret",
    )
    .unwrap_err()
    .to_string();
    assert!(
        err_bot.contains("xoxb-") && !err_bot.contains("xapp-wrong-secret"),
        "{err_bot}"
    );

    let err_app = relay_files::write_token(
        home.path(),
        a2amx::config::Provider::Slack,
        relay_files::TokenKind::App,
        "xoxb-wrong-secret",
    )
    .unwrap_err()
    .to_string();
    assert!(
        err_app.contains("xapp-") && !err_app.contains("xoxb-wrong-secret"),
        "{err_app}"
    );

    for slack_tok in ["xoxb-looks-slack", "xapp-looks-slack"] {
        let err_discord = relay_files::write_token(
            home.path(),
            a2amx::config::Provider::Discord,
            relay_files::TokenKind::Bot,
            slack_tok,
        )
        .unwrap_err()
        .to_string();
        assert!(
            err_discord.contains("looks like a Slack token")
                && err_discord.contains("provider = \"slack\"")
                && !err_discord.contains(slack_tok),
            "{err_discord}"
        );
    }
}

#[test]
fn write_token_writes_the_right_file_0600_per_provider_and_kind() {
    let home = tempdir().unwrap();
    let layout = a2amx::layout::Layout::new(home.path().to_path_buf());
    layout.ensure().unwrap();

    relay_files::write_token(
        home.path(),
        a2amx::config::Provider::Discord,
        relay_files::TokenKind::Bot,
        "disc-tok",
    )
    .unwrap();
    relay_files::write_token(
        home.path(),
        a2amx::config::Provider::Slack,
        relay_files::TokenKind::Bot,
        "xoxb-tok",
    )
    .unwrap();
    relay_files::write_token(
        home.path(),
        a2amx::config::Provider::Slack,
        relay_files::TokenKind::App,
        "xapp-tok",
    )
    .unwrap();

    for (path, expected) in [
        (layout.discord_token(), "disc-tok"),
        (layout.slack_bot_token(), "xoxb-tok"),
        (layout.slack_app_token(), "xapp-tok"),
    ] {
        assert_eq!(fs::read_to_string(&path).unwrap(), expected);
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
}

#[test]
fn write_token_app_for_discord_is_an_error() {
    let home = tempdir().unwrap();
    let layout = a2amx::layout::Layout::new(home.path().to_path_buf());
    layout.ensure().unwrap();
    let error = relay_files::write_token(
        home.path(),
        a2amx::config::Provider::Discord,
        relay_files::TokenKind::App,
        "xapp-tok",
    )
    .unwrap_err()
    .to_string();
    assert!(
        error.contains("the Discord provider has no app token"),
        "{error}"
    );
}
