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
