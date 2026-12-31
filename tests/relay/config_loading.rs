use super::*;

#[test]
fn load_does_not_create_missing_home() {
    let parent = tempdir().unwrap();
    let home = parent.path().join("missing");
    let error = relay_files::load(&home).expect_err("missing gateway files");
    assert!(!home.exists(), "load must not create the a2amx directory");
    assert!(!error.to_string().is_empty());
}

#[test]
fn load_reads_defaults_and_pairing() {
    let home = tempdir().unwrap();
    valid_gateway(home.path());
    write_file(
        &home.path().join("state/gateway/pairing.json"),
        r#"{"guild_id":"123","user_id":"456"}"#,
        0o600,
    );
    let loaded = relay_files::load(home.path()).unwrap();
    assert_eq!(loaded.workspace_id, "123");
    assert_eq!(loaded.config.control_category, "a2amx");
    assert_eq!(loaded.config.control_channel, "control");
    assert_eq!(loaded.config.max_members, 2);
    assert_eq!(loaded.pairing.as_ref().unwrap().user_id, "456");
    assert_eq!(
        loaded.credentials,
        relay_files::Credentials::Discord(a2amx::discord::Token::new("bot-token".into()))
    );
}

#[test]
fn load_rejects_missing_or_comments_only_gateway_guild() {
    for comments in [None, Some("# gateway settings only\n")] {
        let home = tempdir().unwrap();
        let layout = a2amx::layout::Layout::new(home.path().to_path_buf());
        layout.ensure().unwrap();
        write_file(&layout.discord_token(), "bot-token\n", 0o600);
        if let Some(comments) = comments {
            write_file(&layout.gateway_config(), comments, 0o600);
        }
        let error = relay_files::load(home.path()).unwrap_err().to_string();
        assert!(
            error.contains("gateway.toml")
                && error.contains("workspace_id")
                && error.contains("not set"),
            "{error}"
        );
    }
}

#[test]
fn gateway_template_with_workspace_id_loads_through_relay() {
    let home = tempdir().unwrap();
    let layout = a2amx::layout::Layout::new(home.path().to_path_buf());
    layout.ensure().unwrap();
    write_file(&layout.discord_token(), "bot-token\n", 0o600);
    a2amx::config::ensure_gateway_file(&layout).unwrap();
    let template = fs::read_to_string(layout.gateway_config()).unwrap();
    let template = template
        .lines()
        .map(|line| {
            line.strip_prefix("# workspace_id = ")
                .map(|value| format!("workspace_id = {value}"))
                .unwrap_or_else(|| line.to_owned())
        })
        .collect::<Vec<_>>()
        .join("\n");
    write_file(&layout.gateway_config(), &format!("{template}\n"), 0o600);
    assert_eq!(
        relay_files::load(home.path()).unwrap().workspace_id,
        "123456789012345678"
    );
}
#[test]
fn load_rejects_unknown_config_key() {
    let home = tempdir().unwrap();
    valid_gateway(home.path());
    fs::OpenOptions::new()
        .append(true)
        .open(home.path().join("config/gateway.toml"))
        .unwrap()
        .write_all(b"unknown = true\n")
        .unwrap();
    let error = relay_files::load(home.path()).unwrap_err().to_string();
    assert!(error.contains("unknown") || error.contains("gateway.toml"));
    assert!(error.contains("unknown"));
}

#[test]
fn loaded_type_is_public_contract() {
    fn assert_loaded(_: Loaded) {}
    let _ = assert_loaded;
}

#[test]
fn load_rejects_loose_modes_for_each_secret_file() {
    for file in ["discord.token", "config.toml", "pairing.json"] {
        let home = tempdir().unwrap();
        valid_gateway(home.path());
        if file == "pairing.json" {
            write_file(
                &home.path().join("state/gateway/pairing.json"),
                r#"{"guild_id":"123","user_id":"456"}"#,
                0o644,
            );
        } else {
            let path = if file == "discord.token" {
                home.path().join("config/secrets/discord.token")
            } else {
                home.path().join("config/gateway.toml")
            };
            fs::set_permissions(path, fs::Permissions::from_mode(0o644)).unwrap();
        }
        let error = relay_files::load(home.path()).unwrap_err().to_string();
        let expected = if file == "config.toml" {
            "gateway.toml"
        } else {
            file
        };
        assert!(error.contains(expected), "{error}");
    }
}

#[test]
fn load_rejects_symlinked_secret_file() {
    let home = tempdir().unwrap();
    valid_gateway(home.path());
    let target = home.path().join("token-target");
    write_file(&target, "bot-token\n", 0o600);
    fs::remove_file(home.path().join("config/secrets/discord.token")).unwrap();
    std::os::unix::fs::symlink(&target, home.path().join("config/secrets/discord.token")).unwrap();
    let error = relay_files::load(home.path()).unwrap_err().to_string();
    assert!(error.contains("discord.token"), "{error}");
}

#[test]
fn load_rejects_bad_values_and_oversized_config() {
    for config in [
        "guild_id = \"not-numeric\"\n",
        "guild_id = \"123\"\ncontrol_channel = \"a_BAD\"\n",
        "guild_id = \"123\"\nidle = \"0ms\"\n",
    ] {
        let home = tempdir().unwrap();
        valid_gateway(home.path());
        write_file(&home.path().join("config/gateway.toml"), config, 0o600);
        assert!(relay_files::load(home.path()).is_err(), "{config}");
    }
    let home = tempdir().unwrap();
    valid_gateway(home.path());
    write_file(
        &home.path().join("config/gateway.toml"),
        &format!("guild_id = \"123\"\n#{}\n", "x".repeat(70 * 1024)),
        0o600,
    );
    let error = relay_files::load(home.path()).unwrap_err().to_string();
    assert!(error.contains("64 KiB"), "{error}");
}

fn assert_mismatched_pairing_rejected(pairing_json: &str, expected: &str) {
    let home = tempdir().unwrap();
    valid_gateway(home.path());
    write_file(
        &home.path().join("state/gateway/pairing.json"),
        pairing_json,
        0o600,
    );
    let error = relay_files::load(home.path()).unwrap_err().to_string();
    assert!(error.contains(expected), "{error}");
}

#[test]
fn load_rejects_pairing_for_another_guild() {
    assert_mismatched_pairing_rejected(r#"{"guild_id":"999","user_id":"456"}"#, "pairing");
}

#[test]
fn load_rejects_symlinked_config_and_pairing() {
    for (file, target, contents) in [
        ("config.toml", "config-target", "guild_id = \"123\"\n"),
        (
            "pairing.json",
            "pairing-target",
            r#"{"guild_id":"123","user_id":"456"}"#,
        ),
    ] {
        let home = tempdir().unwrap();
        valid_gateway(home.path());
        let target_path = home.path().join(target);
        write_file(&target_path, contents, 0o600);
        let path = home.path().join(if file == "config.toml" {
            "config/gateway.toml"
        } else {
            "state/gateway/pairing.json"
        });
        if path.exists() {
            fs::remove_file(&path).unwrap();
        }
        std::os::unix::fs::symlink(&target_path, &path).unwrap();
        let error = relay_files::load(home.path()).unwrap_err().to_string();
        let expected = if file == "config.toml" {
            "gateway.toml"
        } else {
            file
        };
        assert!(error.contains(expected), "{error}");
    }
}

#[test]
fn legacy_pairing_with_guild_id_loads() {
    let home = tempdir().unwrap();
    valid_gateway(home.path());
    write_file(
        &home.path().join("state/gateway/pairing.json"),
        r#"{"guild_id":"123","user_id":"456"}"#,
        0o600,
    );
    let loaded = relay_files::load(home.path()).unwrap();
    assert_eq!(loaded.pairing.as_ref().unwrap().workspace_id, "123");
}

#[test]
fn load_rejects_invalid_pairing_ids() {
    for pairing_json in [
        r#"{"workspace_id":"not-digits","user_id":"456"}"#,
        r#"{"workspace_id":"123","user_id":"not-digits"}"#,
    ] {
        assert_mismatched_pairing_rejected(
            pairing_json,
            "was not made for the discord provider; delete it and run `a2amx gateway up --pair`",
        );
    }
}

#[test]
fn pairing_workspace_id_must_match_config() {
    assert_mismatched_pairing_rejected(
        r#"{"workspace_id":"999","user_id":"456"}"#,
        "belongs to another workspace than workspace_id in gateway.toml; delete it and run `a2amx gateway up --pair`",
    );
}

#[test]
fn pairing_id_length_boundary_accepts_20_and_rejects_21_digits() {
    let home = tempdir().unwrap();
    valid_gateway(home.path());
    let twenty = "12345678901234567890";
    write_file(
        &home.path().join("state/gateway/pairing.json"),
        &format!(r#"{{"workspace_id":"123","user_id":"{twenty}"}}"#),
        0o600,
    );
    let loaded = relay_files::load(home.path()).unwrap();
    assert_eq!(loaded.pairing.as_ref().unwrap().user_id, twenty);

    let twenty_one = "123456789012345678901";
    for pairing_json in [
        format!(r#"{{"workspace_id":"{twenty_one}","user_id":"456"}}"#),
        format!(r#"{{"workspace_id":"123","user_id":"{twenty_one}"}}"#),
    ] {
        assert_mismatched_pairing_rejected(
            &pairing_json,
            "was not made for the discord provider; delete it and run `a2amx gateway up --pair`",
        );
    }
}

fn valid_slack_gateway(home: &std::path::Path) {
    let layout = a2amx::layout::Layout::new(home.to_path_buf());
    layout.ensure().unwrap();
    write_file(
        &layout.gateway_config(),
        "provider = \"slack\"\nworkspace_id = \"T12345678\"\n",
        0o600,
    );
    write_file(&layout.slack_bot_token(), "xoxb-bot-secret\n", 0o600);
    write_file(&layout.slack_app_token(), "xapp-app-secret\n", 0o600);
}

#[test]
fn slack_load_reads_bot_and_app_token() {
    let home = tempdir().unwrap();
    valid_slack_gateway(home.path());
    let loaded = relay_files::load(home.path()).unwrap();
    assert_eq!(loaded.provider(), a2amx::config::Provider::Slack);
    assert_eq!(
        loaded.credentials,
        relay_files::Credentials::Slack {
            bot: a2amx::slack::BotToken::new("xoxb-bot-secret".into()),
            app: a2amx::slack::AppToken::new("xapp-app-secret".into()),
        }
    );
    assert_eq!(loaded.workspace_id, "T12345678");
}

#[test]
fn slack_load_requires_the_app_token_file_naming_it() {
    let home = tempdir().unwrap();
    valid_slack_gateway(home.path());
    let layout = a2amx::layout::Layout::new(home.path().to_path_buf());
    fs::remove_file(layout.slack_app_token()).unwrap();
    let error = relay_files::load(home.path()).unwrap_err().to_string();
    assert!(error.contains("slack-app.token"), "{error}");
}

#[test]
fn slack_load_rejects_swapped_token_files_by_prefix_without_printing_them() {
    let home = tempdir().unwrap();
    valid_slack_gateway(home.path());
    let layout = a2amx::layout::Layout::new(home.path().to_path_buf());
    write_file(&layout.slack_bot_token(), "xapp-secret-bot-swap\n", 0o600);
    write_file(&layout.slack_app_token(), "xoxb-secret-app-swap\n", 0o600);
    let error = relay_files::load(home.path()).unwrap_err().to_string();
    assert!(
        error.contains("slack-bot.token") && error.contains("xoxb-"),
        "{error}"
    );
    assert!(!error.contains("xapp-secret-bot-swap"), "{error}");

    write_file(&layout.slack_bot_token(), "xoxb-real-bot\n", 0o600);
    let error = relay_files::load(home.path()).unwrap_err().to_string();
    assert!(
        error.contains("slack-app.token") && error.contains("xapp-"),
        "{error}"
    );
    assert!(!error.contains("xoxb-secret-app-swap"), "{error}");
}

#[test]
fn slack_files_follow_the_same_secure_read_rules() {
    for target_is_bot in [true, false] {
        // mode 0644
        let home = tempdir().unwrap();
        valid_slack_gateway(home.path());
        let layout = a2amx::layout::Layout::new(home.path().to_path_buf());
        let path = if target_is_bot {
            layout.slack_bot_token()
        } else {
            layout.slack_app_token()
        };
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        let error = relay_files::load(home.path()).unwrap_err().to_string();
        assert!(error.contains("permissions"), "{error}");

        // symlink
        let home = tempdir().unwrap();
        valid_slack_gateway(home.path());
        let layout = a2amx::layout::Layout::new(home.path().to_path_buf());
        let path = if target_is_bot {
            layout.slack_bot_token()
        } else {
            layout.slack_app_token()
        };
        let real = home.path().join("target.tok");
        write_file(&real, "xoxb-real\n", 0o600);
        fs::remove_file(&path).unwrap();
        std::os::unix::fs::symlink(&real, &path).unwrap();
        assert!(relay_files::load(home.path()).is_err());

        // directory
        let home = tempdir().unwrap();
        valid_slack_gateway(home.path());
        let layout = a2amx::layout::Layout::new(home.path().to_path_buf());
        let path = if target_is_bot {
            layout.slack_bot_token()
        } else {
            layout.slack_app_token()
        };
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
        assert!(relay_files::load(home.path()).is_err());

        // empty
        let home = tempdir().unwrap();
        valid_slack_gateway(home.path());
        let layout = a2amx::layout::Layout::new(home.path().to_path_buf());
        let path = if target_is_bot {
            layout.slack_bot_token()
        } else {
            layout.slack_app_token()
        };
        write_file(&path, "   \n", 0o600);
        let error = relay_files::load(home.path()).unwrap_err().to_string();
        assert!(error.contains("empty"), "{error}");
    }
}

#[test]
fn discord_load_ignores_slack_token_files() {
    let home = tempdir().unwrap();
    valid_gateway(home.path());
    let layout = a2amx::layout::Layout::new(home.path().to_path_buf());
    write_file(&layout.slack_bot_token(), "not-a-valid-token\n", 0o644);
    write_file(&layout.slack_app_token(), "also-bad\n", 0o644);
    let loaded = relay_files::load(home.path()).unwrap();
    assert_eq!(loaded.provider(), a2amx::config::Provider::Discord);
    assert_eq!(
        loaded.credentials,
        relay_files::Credentials::Discord(a2amx::discord::Token::new("bot-token".into()))
    );
}

#[test]
fn slack_pairing_accepts_u_ids_and_discord_pairing_rejects_them() {
    let home = tempdir().unwrap();
    valid_slack_gateway(home.path());
    let pairing = relay_files::Pairing {
        workspace_id: "T12345678".into(),
        user_id: "U12345678".into(),
    };
    relay_files::write_pairing(home.path(), a2amx::config::Provider::Slack, &pairing).unwrap();
    let loaded = relay_files::load(home.path()).unwrap();
    assert_eq!(loaded.pairing.as_ref().unwrap().user_id, "U12345678");

    let discord_err =
        relay_files::write_pairing(home.path(), a2amx::config::Provider::Discord, &pairing)
            .unwrap_err()
            .to_string();
    assert!(discord_err.contains("discord"), "{discord_err}");

    let discord_home = tempdir().unwrap();
    valid_gateway(discord_home.path());
    write_file(
        &discord_home.path().join("state/gateway/pairing.json"),
        r#"{"workspace_id":"T12345678","user_id":"U12345678"}"#,
        0o600,
    );
    let load_err = relay_files::load(discord_home.path())
        .unwrap_err()
        .to_string();
    assert!(load_err.contains("discord"), "{load_err}");
}

#[test]
fn workspace_id_not_set_text_names_the_provider() {
    for (cfg, expected) in [
        ("provider = \"discord\"\n", "<your Discord server id>"),
        ("provider = \"slack\"\n", "<your Slack workspace id>"),
    ] {
        let home = tempdir().unwrap();
        let layout = a2amx::layout::Layout::new(home.path().to_path_buf());
        layout.ensure().unwrap();
        write_file(&layout.gateway_config(), cfg, 0o600);
        write_file(&layout.discord_token(), "bot-token\n", 0o600);
        write_file(&layout.slack_bot_token(), "xoxb-bot\n", 0o600);
        write_file(&layout.slack_app_token(), "xapp-app\n", 0o600);
        let error = relay_files::load(home.path()).unwrap_err().to_string();
        assert!(error.contains(expected), "{cfg} -> {error}");
    }
}

#[test]
fn slack_workspace_id_must_start_with_t() {
    let home = tempdir().unwrap();
    valid_slack_gateway(home.path());
    let layout = a2amx::layout::Layout::new(home.path().to_path_buf());
    write_file(
        &layout.gateway_config(),
        "provider = \"slack\"\nworkspace_id = \"U12345678\"\n",
        0o600,
    );
    let error = relay_files::load(home.path()).unwrap_err().to_string();
    assert!(error.contains("workspace_id"), "{error}");

    let write_err = relay_files::write_pairing(
        home.path(),
        a2amx::config::Provider::Slack,
        &relay_files::Pairing {
            workspace_id: "U12345678".into(),
            user_id: "U12345678".into(),
        },
    )
    .unwrap_err()
    .to_string();
    assert!(write_err.contains("slack"), "{write_err}");
}

#[test]
fn slack_user_id_rule_is_u_or_w_only() {
    let home = tempdir().unwrap();
    valid_slack_gateway(home.path());
    relay_files::write_pairing(
        home.path(),
        a2amx::config::Provider::Slack,
        &relay_files::Pairing {
            workspace_id: "T12345678".into(),
            user_id: "W12345678".into(),
        },
    )
    .unwrap();
    let loaded = relay_files::load(home.path()).unwrap();
    assert_eq!(loaded.pairing.as_ref().unwrap().user_id, "W12345678");

    let error = relay_files::write_pairing(
        home.path(),
        a2amx::config::Provider::Slack,
        &relay_files::Pairing {
            workspace_id: "T12345678".into(),
            user_id: "T12345678".into(),
        },
    )
    .unwrap_err()
    .to_string();
    assert!(error.contains("slack"), "{error}");
}

#[test]
fn a_discord_pairing_under_a_slack_config_fails_naming_the_file_and_the_fix() {
    let home = tempdir().unwrap();
    valid_slack_gateway(home.path());
    write_file(
        &home.path().join("state/gateway/pairing.json"),
        r#"{"workspace_id":"123456789","user_id":"987654321"}"#,
        0o600,
    );
    let error = relay_files::load(home.path()).unwrap_err().to_string();
    assert!(
        error.contains("pairing.json")
            && error.contains("slack")
            && error.contains("a2amx gateway up --pair"),
        "{error}"
    );
}

#[test]
fn load_order_reads_config_before_tokens_and_bot_before_app() {
    let home = tempdir().unwrap();
    let layout = a2amx::layout::Layout::new(home.path().to_path_buf());
    layout.ensure().unwrap();
    // Malformed gateway.toml with missing tokens: must fail on gateway.toml, not token file.
    write_file(&layout.gateway_config(), "provider = \"bogus\"\n", 0o600);
    let err_cfg = relay_files::load(home.path()).unwrap_err().to_string();
    assert!(err_cfg.contains("provider"), "{err_cfg}");

    // Valid slack config, both tokens missing: must fail on slack-bot.token first.
    write_file(
        &layout.gateway_config(),
        "provider = \"slack\"\nworkspace_id = \"T12345678\"\n",
        0o600,
    );
    let err_bot = relay_files::load(home.path()).unwrap_err().to_string();
    assert!(err_bot.contains("slack-bot.token"), "{err_bot}");

    // Add bot token, app token still missing: must fail on slack-app.token.
    write_file(&layout.slack_bot_token(), "xoxb-bot\n", 0o600);
    let err_app = relay_files::load(home.path()).unwrap_err().to_string();
    assert!(err_app.contains("slack-app.token"), "{err_app}");
}

#[test]
fn loaded_debug_redacts_tokens_for_each_provider() {
    let discord_home = tempdir().unwrap();
    valid_gateway(discord_home.path());
    let discord_loaded = relay_files::load(discord_home.path()).unwrap();
    let discord_debug = format!("{discord_loaded:?}");
    assert!(!discord_debug.contains("bot-token"), "{discord_debug}");

    let slack_home = tempdir().unwrap();
    valid_slack_gateway(slack_home.path());
    let slack_loaded = relay_files::load(slack_home.path()).unwrap();
    let slack_debug = format!("{slack_loaded:?}");
    assert!(!slack_debug.contains("xoxb-bot-secret"), "{slack_debug}");
    assert!(!slack_debug.contains("xapp-app-secret"), "{slack_debug}");
}

#[test]
fn token_types_debug_prints_only_type_name() {
    let discord = a2amx::discord::Token::new("discord-secret".into());
    assert_eq!(format!("{discord:?}"), "Token");

    let bot = a2amx::slack::BotToken::new("xoxb-secret".into());
    assert_eq!(format!("{bot:?}"), "BotToken");

    let app = a2amx::slack::AppToken::new("xapp-secret".into());
    assert_eq!(format!("{app:?}"), "AppToken");
}
