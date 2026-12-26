use super::*;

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
