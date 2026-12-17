use super::*;

#[test]
fn gateway_defaults_and_full_file() {
    let (_dir, layout) = layout();
    let loaded = config::load_gateway(&layout).unwrap();
    assert_eq!(loaded.workspace_id, None);
    assert_eq!(loaded.settings.control_category, "a2amx");
    assert_eq!(loaded.settings.control_channel, "control");
    assert_eq!(loaded.settings.max_members, 2);
    assert_eq!(loaded.settings.sync, Duration::from_secs(15));
    assert_eq!(loaded.settings.idle, Duration::from_secs(1));
    assert_eq!(loaded.settings.member_check, Duration::from_secs(60));
    assert_eq!(loaded.settings.reconnect, Duration::from_secs(5));
    assert_eq!(loaded.settings.api_base, "https://discord.com/api/v10");
    assert_eq!(loaded.settings.gateway_url, "wss://gateway.discord.gg");
    assert!(
        loaded
            .sources
            .iter()
            .all(|(_, source)| *source == Source::Default)
    );

    fs::write(
        layout.gateway_config(),
        r#"provider = "discord"
guild_id = "123"
control_category = "ops"
control_channel = "alerts"
max_members = 5
sync = "10ms"
idle = "2s"
member_check = "3m"
reconnect = "4h"
api_base = "http://fake.invalid/api"
gateway_url = "ws://fake.invalid/gateway"
away_tag = false
away_tag_bots = []
"#,
    )
    .unwrap();
    fs::set_permissions(layout.gateway_config(), fs::Permissions::from_mode(0o600)).unwrap();
    let loaded = config::load_gateway(&layout).unwrap();
    assert_eq!(loaded.workspace_id.as_deref(), Some("123"));
    assert_eq!(loaded.settings.control_category, "ops");
    assert_eq!(loaded.settings.control_channel, "alerts");
    assert_eq!(loaded.settings.max_members, 5);
    assert_eq!(loaded.settings.sync, Duration::from_millis(10));
    assert_eq!(loaded.settings.idle, Duration::from_secs(2));
    assert_eq!(loaded.settings.member_check, Duration::from_secs(180));
    assert_eq!(loaded.settings.reconnect, Duration::from_secs(4 * 3600));
    assert_eq!(loaded.settings.api_base, "http://fake.invalid/api");
    assert_eq!(loaded.settings.gateway_url, "ws://fake.invalid/gateway");
    assert!(!loaded.settings.away_tag);
    assert!(loaded.settings.away_tag_bots.is_empty());
    assert!(
        loaded
            .sources
            .iter()
            .all(|(key, source)| if *key == "allowed_bots" {
                *source == Source::Default
            } else {
                *source == Source::File
            })
    );
}

#[test]
fn gateway_template_and_show() {
    let (_dir, layout) = layout();
    config::ensure_gateway_file(&layout).unwrap();
    let template = fs::read_to_string(layout.gateway_config()).unwrap();
    assert_eq!(
        fs::metadata(layout.gateway_config())
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
    assert!(!template.contains("api_base"));
    assert!(!template.contains("gateway_url"));
    let shown = config::show_gateway(&layout).unwrap();
    assert!(shown.contains("gateway.toml:"));
    assert!(shown.contains("provider = \"discord\"  (default)"));
    assert!(shown.contains("workspace_id = (unset)  (default)"));
    assert!(shown.contains("sync = \"15s\"  (default)"));
    let uncommented = template
        .lines()
        .take_while(|line| *line != "# [[allowed_bots]]")
        .filter_map(|line| {
            let line = line.strip_prefix("# ")?;
            line.contains(" = ").then_some(line)
        })
        .collect::<Vec<_>>()
        .join("\n");
    fs::write(layout.gateway_config(), format!("{uncommented}\n")).unwrap();
    fs::set_permissions(layout.gateway_config(), fs::Permissions::from_mode(0o600)).unwrap();
    let loaded = config::load_gateway(&layout).unwrap();
    assert_eq!(loaded.workspace_id.as_deref(), Some("123456789012345678"));
    assert_eq!(loaded.settings.sync, Duration::from_secs(15));
}
#[test]
fn gateway_template_writer_preserves_existing_file() {
    let (_dir, layout) = layout();
    fs::write(layout.gateway_config(), "invalid = true\n").unwrap();
    fs::set_permissions(layout.gateway_config(), fs::Permissions::from_mode(0o600)).unwrap();
    config::ensure_gateway_file(&layout).unwrap();
    assert_eq!(
        fs::read_to_string(layout.gateway_config()).unwrap(),
        "invalid = true\n"
    );
}

#[test]
fn gateway_invalid_values_name_key_and_limits() {
    for (body, key) in [
        ("sync = 10\n", "sync"),
        ("guild_id = \"abc\"\n", "guild_id"),
        ("guild_id = \"\"\n", "guild_id"),
        ("guild_id = \"123456789012345678901\"\n", "guild_id"),
        ("control_channel = \"a_BAD\"\n", "control_channel"),
        ("control_category = \"\"\n", "control_category"),
        ("max_members = 0\n", "max_members"),
        ("idle = \"0ms\"\n", "idle"),
        ("sync = \"0s\"\n", "sync"),
        ("sync = \"10\"\n", "sync"),
        ("sync = \"1.5s\"\n", "sync"),
        ("sync = \"1m30s\"\n", "sync"),
        ("sync = \"5w\"\n", "sync"),
        ("sync = \"ms\"\n", "sync"),
        ("sync = \"10 ms\"\n", "sync"),
        ("sync = \"3651d\"\n", "sync"),
        ("idle = \"3651d\"\n", "idle"),
        ("member_check = \"3651d\"\n", "member_check"),
        ("reconnect = \"3651d\"\n", "reconnect"),
        ("reconnect = \"213503982334602d\"\n", "reconnect"),
    ] {
        let (_dir, layout) = layout();
        fs::write(layout.gateway_config(), body).unwrap();
        fs::set_permissions(layout.gateway_config(), fs::Permissions::from_mode(0o600)).unwrap();
        let error = config::load_gateway(&layout).unwrap_err().to_string();
        assert!(
            error.contains("gateway.toml") && error.contains(key),
            "{error}"
        );
    }
    let (_dir, layout) = layout();
    let unknown_key = format!("{}_{}", "sync", "ms");
    let unknown = format!("{unknown_key} = 10\n");
    fs::write(layout.gateway_config(), unknown).unwrap();
    fs::set_permissions(layout.gateway_config(), fs::Permissions::from_mode(0o600)).unwrap();
    let error = config::load_gateway(&layout).unwrap_err().to_string();
    assert!(
        error.contains("gateway.toml") && error.contains(&unknown_key),
        "{error}"
    );
}

#[test]
fn gateway_show_has_exact_absent_and_present_output_and_sources() {
    let (_dir, layout) = layout();
    let expected_absent = format!(
        "gateway.toml: {} (absent)\n\
provider = \"discord\"  (default)\n\
workspace_id = (unset)  (default)\n\
control_category = \"a2amx\"  (default)\n\
control_channel = \"control\"  (default)\n\
max_members = 2  (default)\n\
sync = \"15s\"  (default)\n\
idle = \"1s\"  (default)\n\
member_check = \"1m\"  (default)\n\
reconnect = \"5s\"  (default)\n\
away_tag = false  (default)\n\
away_tag_bots = []  (default)\n\
allowed_bots = []  (default)\n",
        layout.gateway_config().display()
    );
    assert_eq!(config::show_gateway(&layout).unwrap(), expected_absent);
    assert!(!layout.gateway_config().exists());

    fs::write(
        layout.gateway_config(),
        "guild_id = \"123\"\nsync = \"10ms\"\n",
    )
    .unwrap();
    fs::set_permissions(layout.gateway_config(), fs::Permissions::from_mode(0o600)).unwrap();
    let expected_present = format!(
        "gateway.toml: {} (present)\n\
provider = \"discord\"  (default)\n\
workspace_id = \"123\"  (file)\n\
control_category = \"a2amx\"  (default)\n\
control_channel = \"control\"  (default)\n\
max_members = 2  (default)\n\
sync = \"10ms\"  (file)\n\
idle = \"1s\"  (default)\n\
member_check = \"1m\"  (default)\n\
reconnect = \"5s\"  (default)\n\
away_tag = false  (default)\n\
away_tag_bots = []  (default)\n\
allowed_bots = []  (default)\n",
        layout.gateway_config().display()
    );
    assert_eq!(config::show_gateway(&layout).unwrap(), expected_present);
}

#[test]
fn gateway_sources_have_exact_table_order_and_values() {
    let (_dir, layout) = layout();
    let expected = [
        ("provider", Source::Default),
        ("workspace_id", Source::Default),
        ("control_category", Source::Default),
        ("control_channel", Source::Default),
        ("max_members", Source::Default),
        ("sync", Source::Default),
        ("idle", Source::Default),
        ("member_check", Source::Default),
        ("reconnect", Source::Default),
        ("away_tag", Source::Default),
        ("away_tag_bots", Source::Default),
        ("allowed_bots", Source::Default),
    ];
    assert_eq!(config::load_gateway(&layout).unwrap().sources, expected);
    fs::write(layout.gateway_config(), "guild_id = \"123\"\n").unwrap();
    fs::set_permissions(layout.gateway_config(), fs::Permissions::from_mode(0o600)).unwrap();
    let expected_file = [
        ("provider", Source::Default),
        ("workspace_id", Source::File),
        ("control_category", Source::Default),
        ("control_channel", Source::Default),
        ("max_members", Source::Default),
        ("sync", Source::Default),
        ("idle", Source::Default),
        ("member_check", Source::Default),
        ("reconnect", Source::Default),
        ("away_tag", Source::Default),
        ("away_tag_bots", Source::Default),
        ("allowed_bots", Source::Default),
    ];
    assert_eq!(
        config::load_gateway(&layout).unwrap().sources,
        expected_file
    );
}

#[test]
fn gateway_permissions_and_inspection_errors_name_the_path() {
    let (_dir, layout) = layout();
    fs::write(layout.gateway_config(), "guild_id = \"123\"\n").unwrap();
    fs::set_permissions(layout.gateway_config(), fs::Permissions::from_mode(0o644)).unwrap();
    let error = config::show_gateway(&layout).unwrap_err().to_string();
    assert!(
        error.contains(&layout.gateway_config().display().to_string()),
        "{error}"
    );

    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("root");
    fs::create_dir_all(&root).unwrap();
    let config_dir = root.join("config");
    fs::write(&config_dir, "not a directory").unwrap();
    let layout = Layout::new(root);
    let error = config::load_gateway(&layout).unwrap_err().to_string();
    assert!(
        error.contains(&layout.gateway_config().display().to_string()),
        "{error}"
    );
}

#[test]
fn gateway_limits_accept_edges_and_reject_overflow() {
    for body in [
        "max_members = 1\n",
        "sync = \"3650d\"\n",
        "idle = \"3650d\"\n",
        "member_check = \"3650d\"\n",
        "reconnect = \"3650d\"\n",
    ] {
        let (_dir, layout) = layout();
        fs::write(layout.gateway_config(), body).unwrap();
        fs::set_permissions(layout.gateway_config(), fs::Permissions::from_mode(0o600)).unwrap();
        config::load_gateway(&layout).unwrap();
    }
    for body in [
        "sync = \"3650d1ms\"\n",
        "idle = \"3651d\"\n",
        "member_check = \"3651d\"\n",
        "reconnect = \"3651d\"\n",
    ] {
        let (_dir, layout) = layout();
        fs::write(layout.gateway_config(), body).unwrap();
        fs::set_permissions(layout.gateway_config(), fs::Permissions::from_mode(0o600)).unwrap();
        assert!(config::load_gateway(&layout).is_err(), "{body}");
    }
}

#[test]
fn gateway_empty_existing_file_is_preserved() {
    let (_dir, layout) = layout();
    fs::write(layout.gateway_config(), "").unwrap();
    fs::set_permissions(layout.gateway_config(), fs::Permissions::from_mode(0o600)).unwrap();
    config::ensure_gateway_file(&layout).unwrap();
    assert_eq!(fs::read(layout.gateway_config()).unwrap(), b"");
}

fn write_gateway_config(layout: &a2amx::layout::Layout, body: &str) {
    fs::write(layout.gateway_config(), body).unwrap();
    fs::set_permissions(layout.gateway_config(), fs::Permissions::from_mode(0o600)).unwrap();
}

fn assert_workspace_id_loads_from_file(body: &str) {
    let (_dir, layout) = layout();
    write_gateway_config(&layout, body);
    let loaded = config::load_gateway(&layout).unwrap();
    assert_eq!(loaded.workspace_id.as_deref(), Some("123"));
    assert!(loaded.sources.contains(&("workspace_id", Source::File)));
    let shown = config::show_gateway(&layout).unwrap();
    assert!(shown.contains("workspace_id = \"123\"  (file)"), "{shown}");
}

#[test]
fn provider_defaults_to_discord() {
    let (_dir, layout) = layout();
    let loaded = config::load_gateway(&layout).unwrap();
    assert_eq!(loaded.provider, config::Provider::Discord);
    assert!(loaded.sources.contains(&("provider", Source::Default)));
    let shown = config::show_gateway(&layout).unwrap();
    assert!(
        shown.contains("provider = \"discord\"  (default)"),
        "{shown}"
    );
}

#[test]
fn explicit_provider_discord_is_accepted() {
    let (_dir, layout) = layout();
    write_gateway_config(&layout, "provider = \"discord\"\n");
    let loaded = config::load_gateway(&layout).unwrap();
    assert_eq!(loaded.provider, config::Provider::Discord);
    assert!(loaded.sources.contains(&("provider", Source::File)));
    let shown = config::show_gateway(&layout).unwrap();
    assert!(shown.contains("provider = \"discord\"  (file)"), "{shown}");
}

#[test]
fn unknown_provider_is_rejected_naming_the_key() {
    for body in [
        "provider = \"Slack\"\n".to_owned(),
        "provider = \"SLACK\"\n".to_owned(),
        "provider = \" slack \"\n".to_owned(),
        "provider = \"Discord\"\n".to_owned(),
        "provider = \" discord \"\n".to_owned(),
        "provider = \"\"\n".to_owned(),
        "provider = \"other\"\nworkspace_id = \"123\"\nguild_id = \"456\"\n".to_owned(),
    ] {
        let (_dir, layout) = layout();
        write_gateway_config(&layout, &body);
        let error = config::load_gateway(&layout).unwrap_err().to_string();
        assert!(
            error.contains("provider") && error.contains("must be one of: discord, slack"),
            "{error}"
        );
    }
}

#[test]
fn provider_slack_is_accepted_and_shown() {
    let (_dir, layout) = layout();
    write_gateway_config(&layout, "provider = \"slack\"\n");
    let loaded = config::load_gateway(&layout).unwrap();
    assert_eq!(loaded.provider, config::Provider::Slack);
    assert!(loaded.sources.contains(&("provider", Source::File)));
    let shown = config::show_gateway(&layout).unwrap();
    assert!(shown.contains("provider = \"slack\"  (file)"), "{shown}");
}

#[test]
fn provider_error_lists_discord_and_slack() {
    let (_dir, layout) = layout();
    write_gateway_config(&layout, "provider = \"teams\"\n");
    let error = config::load_gateway(&layout).unwrap_err().to_string();
    assert!(
        error.contains("provider") && error.contains("must be one of: discord, slack"),
        "{error}"
    );
}

#[test]
fn slack_workspace_id_rule_rejects_digits_and_accepts_t_ids() {
    let (_dir, cfg_layout) = layout();
    write_gateway_config(
        &cfg_layout,
        "provider = \"slack\"\nworkspace_id = \"T12345678\"\n",
    );
    let loaded = config::load_gateway(&cfg_layout).unwrap();
    assert_eq!(loaded.workspace_id.as_deref(), Some("T12345678"));

    for bad in ["123456789", "U12345678", "W12345678", "T123"] {
        let (_dir, cfg_layout) = layout();
        write_gateway_config(
            &cfg_layout,
            &format!("provider = \"slack\"\nworkspace_id = \"{bad}\"\n"),
        );
        let error = config::load_gateway(&cfg_layout).unwrap_err().to_string();
        assert!(
            error.contains("workspace_id")
                && error.contains(
                    "must be a Slack workspace ID (T followed by capital letters and digits)"
                ),
            "{bad}: {error}"
        );
    }
}

#[test]
fn discord_workspace_id_rule_is_unchanged() {
    let (_dir, cfg_layout) = layout();
    write_gateway_config(
        &cfg_layout,
        "provider = \"discord\"\nworkspace_id = \"123456789\"\n",
    );
    let loaded = config::load_gateway(&cfg_layout).unwrap();
    assert_eq!(loaded.workspace_id.as_deref(), Some("123456789"));

    let (_dir, cfg_layout) = layout();
    write_gateway_config(
        &cfg_layout,
        "provider = \"discord\"\nworkspace_id = \"T12345678\"\n",
    );
    let error = config::load_gateway(&cfg_layout).unwrap_err().to_string();
    assert!(
        error.contains("workspace_id") && error.contains("must be 1 to 20 digits"),
        "{error}"
    );
}

#[test]
fn workspace_id_loads_and_shows_as_workspace_id() {
    assert_workspace_id_loads_from_file("workspace_id = \"123\"\n");
}

#[test]
fn legacy_guild_id_loads_as_workspace_id() {
    assert_workspace_id_loads_from_file("guild_id = \"123\"\n");
}

#[test]
fn workspace_id_and_guild_id_together_are_rejected() {
    for body in [
        "workspace_id = \"123\"\nguild_id = \"456\"\n",
        "workspace_id = \"123\"\nguild_id = \"123\"\n",
    ] {
        let (_dir, layout) = layout();
        write_gateway_config(&layout, body);
        let error = config::load_gateway(&layout).unwrap_err().to_string();
        assert!(
            error.contains("workspace_id") && error.contains("old name"),
            "{error}"
        );
    }
}

#[test]
fn invalid_workspace_id_is_rejected_naming_the_key_as_written() {
    for (body, key) in [
        ("workspace_id = \"abc\"\n", "workspace_id"),
        ("workspace_id = \"\"\n", "workspace_id"),
        ("workspace_id = \"123456789012345678901\"\n", "workspace_id"),
    ] {
        let (_dir, layout) = layout();
        write_gateway_config(&layout, body);
        let error = config::load_gateway(&layout).unwrap_err().to_string();
        assert!(
            error.contains(key) && error.contains("must be 1 to 20 digits"),
            "{error}"
        );
    }
}

#[test]
fn allowed_bots_rules_and_show_output() {
    let (_dir, cfg_layout) = self::layout();
    write_gateway_config(
        &cfg_layout,
        "provider = \"slack\"\nworkspace_id = \"T12345678\"\n\n[[allowed_bots]]\nname = \"assistant\"\nuser_id = \"U0123456789\"\n",
    );
    let loaded = config::load_gateway(&cfg_layout).unwrap();
    assert_eq!(loaded.settings.allowed_bots.len(), 1);
    assert_eq!(loaded.settings.allowed_bots[0].name, "assistant");
    assert_eq!(loaded.settings.allowed_bots[0].user_id, "U0123456789");
    let shown = config::show_gateway(&cfg_layout).unwrap();
    assert!(
        shown.ends_with("allowed_bots = [\"assistant\"]  (file)\n"),
        "{shown}"
    );
    assert!(loaded.sources.ends_with(&[("allowed_bots", Source::File)]));

    let (_dir, cfg_layout) = self::layout();
    write_gateway_config(
        &cfg_layout,
        "provider = \"discord\"\n[[allowed_bots]]\nname = \"assistant\"\nuser_id = \"U0123456789\"\n",
    );
    let error = config::load_gateway(&cfg_layout).unwrap_err().to_string();
    assert!(error.contains("discord"), "{error}");

    for bad in [
        "provider = \"slack\"\n[[allowed_bots]]\nname = \"Bot:1\"\nuser_id = \"U0123456789\"\n",
        "provider = \"slack\"\n[[allowed_bots]]\nname = \"BadName\"\nuser_id = \"U0123456789\"\n",
        "provider = \"slack\"\n[[allowed_bots]]\nname = \"a b\"\nuser_id = \"U0123456789\"\n",
        &format!(
            "provider = \"slack\"\n[[allowed_bots]]\nname = \"{}\"\nuser_id = \"U0123456789\"\n",
            "a".repeat(33)
        ),
        "provider = \"slack\"\n[[allowed_bots]]\nname = \"assistant\"\nuser_id = \"not-a-user\"\n",
        "provider = \"slack\"\n[[allowed_bots]]\nname = \"assistant\"\nuser_id = \"U0123456789\"\n[[allowed_bots]]\nname = \"assistant\"\nuser_id = \"U9999999999\"\n",
        "provider = \"slack\"\n[[allowed_bots]]\nname = \"assistant\"\nuser_id = \"U0123456789\"\n[[allowed_bots]]\nname = \"other\"\nuser_id = \"U0123456789\"\n",
    ] {
        let (_dir, cfg_layout) = self::layout();
        write_gateway_config(&cfg_layout, bad);
        assert!(config::load_gateway(&cfg_layout).is_err(), "{bad}");
    }

    let mut seventeen = String::from("provider = \"slack\"\n");
    for i in 0..17 {
        seventeen.push_str(&format!(
            "[[allowed_bots]]\nname = \"bot-{i}\"\nuser_id = \"U{i:010}\"\n"
        ));
    }
    let (_dir, cfg_layout) = self::layout();
    write_gateway_config(&cfg_layout, &seventeen);
    assert!(config::load_gateway(&cfg_layout).is_err());
}

#[test]
fn allowed_bots_accepts_sixteen_entries_and_rejects_seventeenth() {
    let mut sixteen = String::from("provider = \"slack\"\n");
    for i in 0..16 {
        sixteen.push_str(&format!(
            "[[allowed_bots]]\nname = \"bot-{i}\"\nuser_id = \"U{i:010}\"\n"
        ));
    }
    let (_dir, cfg_layout) = self::layout();
    write_gateway_config(&cfg_layout, &sixteen);
    let loaded = config::load_gateway(&cfg_layout).unwrap();
    assert_eq!(loaded.settings.allowed_bots.len(), 16);

    sixteen.push_str("[[allowed_bots]]\nname = \"bot-16\"\nuser_id = \"U0000000016\"\n");
    write_gateway_config(&cfg_layout, &sixteen);
    assert!(config::load_gateway(&cfg_layout).is_err());
}

#[test]
fn away_tag_and_away_tag_bots_rules_and_show_output() {
    let (_dir, cfg_layout) = self::layout();
    let defaults = config::load_gateway(&cfg_layout).unwrap();
    assert!(!defaults.settings.away_tag);
    assert!(defaults.settings.away_tag_bots.is_empty());

    // Valid Slack config with two allowlisted bots in order.
    write_gateway_config(
        &cfg_layout,
        "provider = \"slack\"\nworkspace_id = \"T12345678\"\naway_tag = true\naway_tag_bots = [\"other\", \"majel\"]\n\n[[allowed_bots]]\nname = \"majel\"\nuser_id = \"U0123456789\"\n\n[[allowed_bots]]\nname = \"other\"\nuser_id = \"U9999999999\"\n",
    );
    let loaded = config::load_gateway(&cfg_layout).unwrap();
    assert!(loaded.settings.away_tag);
    assert_eq!(loaded.settings.away_tag_bots, vec!["other", "majel"]);
    let shown = config::show_gateway(&cfg_layout).unwrap();
    assert!(shown.contains("away_tag = true  (file)\n"), "{shown}");
    assert!(
        shown.contains("away_tag_bots = [\"other\", \"majel\"]  (file)\n"),
        "{shown}"
    );

    // Non-empty away_tag_bots with away_tag = false is accepted and inert.
    write_gateway_config(
        &cfg_layout,
        "provider = \"slack\"\naway_tag = false\naway_tag_bots = [\"majel\"]\n\n[[allowed_bots]]\nname = \"majel\"\nuser_id = \"U0123456789\"\n",
    );
    let inert = config::load_gateway(&cfg_layout).unwrap();
    assert!(!inert.settings.away_tag);
    assert_eq!(inert.settings.away_tag_bots, vec!["majel"]);

    // away_tag = true on Discord is rejected.
    write_gateway_config(&cfg_layout, "provider = \"discord\"\naway_tag = true\n");
    let err = config::load_gateway(&cfg_layout).unwrap_err().to_string();
    assert!(err.contains("away_tag"), "{err}");
    assert!(err.contains("slack"), "{err}");

    // Unknown bot name is rejected, naming the unknown bot and listing known ones.
    write_gateway_config(
        &cfg_layout,
        "provider = \"slack\"\naway_tag = true\naway_tag_bots = [\"ghost\"]\n\n[[allowed_bots]]\nname = \"majel\"\nuser_id = \"U0123456789\"\n",
    );
    let err = config::load_gateway(&cfg_layout).unwrap_err().to_string();
    assert!(err.contains("ghost"), "{err}");
    assert!(err.contains("majel"), "{err}");

    // Duplicate bot name in away_tag_bots is rejected.
    write_gateway_config(
        &cfg_layout,
        "provider = \"slack\"\naway_tag = true\naway_tag_bots = [\"majel\", \"majel\"]\n\n[[allowed_bots]]\nname = \"majel\"\nuser_id = \"U0123456789\"\n",
    );
    let err = config::load_gateway(&cfg_layout).unwrap_err().to_string();
    assert!(err.contains("majel"), "{err}");
}
