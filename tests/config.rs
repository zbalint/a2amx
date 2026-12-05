#![allow(clippy::expect_used, clippy::unwrap_used)]

use a2amx::config::{self, ClientOverrides, Overrides, Source};
use a2amx::layout::Layout;
use a2amx::messaging::Limits;
use std::fs;
use std::net::SocketAddr;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::process::Command;
use std::time::Duration;
use tempfile::tempdir;

fn layout() -> (tempfile::TempDir, Layout) {
    let dir = tempdir().unwrap();
    let layout = Layout::new(dir.path().join("root"));
    layout.ensure().unwrap();
    (dir, layout)
}
fn empty_overrides() -> Overrides {
    Overrides {
        listen: vec![],
        host_name: None,
        owner_away_secs: None,
    }
}

fn empty_client_overrides() -> ClientOverrides {
    ClientOverrides {
        prefix: None,
        viewer_after_secs: None,
    }
}
fn source_all(loaded: &config::LoadedDaemon, source: Source) {
    assert!(loaded.sources.iter().all(|(_, actual)| *actual == source));
}

#[test]
fn defaults_without_file() {
    let (_dir, layout) = layout();
    let loaded = config::load_daemon(&layout, &empty_overrides()).unwrap();
    assert_eq!(
        loaded.settings.listen,
        vec!["127.0.0.1:0".parse::<SocketAddr>().unwrap()]
    );
    assert_eq!(loaded.settings.host_name, None);
    assert_eq!(loaded.settings.limits, Limits::default());
    source_all(&loaded, Source::Default);
}

#[test]
fn full_file_overrides_every_key() {
    let (_dir, layout) = layout();
    fs::write(
        layout.daemon_config(),
        r#"listen = ["127.0.0.1:9000", "[::1]:9001"]
host_name = "host-a"
owner_away = "2m"
[limits]
max_pending_per_recipient = 51
rate_per_minute = 21
human_inbound_per_minute = 22
human_outbound_per_minute = 31
bot_inbound_per_minute = 7
bot_inbound_per_hour = 70
max_stored_messages = 10001
retention = "3d"
lease = "2d"
code_ttl = "11m"
"#,
    )
    .unwrap();
    let loaded = config::load_daemon(&layout, &empty_overrides()).unwrap();
    assert_eq!(
        loaded.settings.listen,
        vec![
            "127.0.0.1:9000".parse::<SocketAddr>().unwrap(),
            "[::1]:9001".parse::<SocketAddr>().unwrap()
        ]
    );
    assert_eq!(loaded.settings.host_name.as_deref(), Some("host-a"));
    assert_eq!(loaded.settings.limits.max_pending_per_recipient, 51);
    assert_eq!(loaded.settings.limits.rate_per_minute, 21);
    assert_eq!(loaded.settings.limits.human_inbound_per_minute, 22);
    assert_eq!(loaded.settings.limits.human_outbound_per_minute, 31);
    assert_eq!(loaded.settings.limits.bot_inbound_per_minute, 7);
    assert_eq!(loaded.settings.limits.bot_inbound_per_hour, 70);
    assert_eq!(loaded.settings.limits.max_stored_messages, 10001);
    assert_eq!(loaded.settings.limits.away_secs, 120);
    assert_eq!(loaded.settings.limits.retention_secs, 3 * 86400);
    assert_eq!(loaded.settings.limits.lease_secs, 2 * 86400);
    assert_eq!(loaded.settings.limits.code_secs, 11 * 60);
    source_all(&loaded, Source::File);
}

#[test]
fn overrides_beat_file() {
    let (_dir, layout) = layout();
    fs::write(
        layout.daemon_config(),
        "listen=[\"127.0.0.1:9\"]\nhost_name=\"file\"\nowner_away=\"2m\"\n",
    )
    .unwrap();
    let overrides = Overrides {
        listen: vec!["127.0.0.1:10".parse().unwrap()],
        host_name: Some("flag".into()),
        owner_away_secs: Some(5),
    };
    let loaded = config::load_daemon(&layout, &overrides).unwrap();
    assert_eq!(loaded.settings.listen, overrides.listen);
    assert_eq!(loaded.settings.host_name.as_deref(), Some("flag"));
    assert_eq!(loaded.settings.limits.away_secs, 5);
    assert_eq!(
        loaded
            .sources
            .iter()
            .find(|(key, _)| *key == "owner_away")
            .unwrap()
            .1,
        Source::Override
    );
}

#[test]
fn template_round_trip_and_mode() {
    let (_dir, layout) = layout();
    config::ensure_daemon_file(&layout).unwrap();
    let loaded = config::load_daemon(&layout, &empty_overrides()).unwrap();
    assert_eq!(loaded.settings.limits, Limits::default());
    assert_eq!(
        fs::metadata(layout.daemon_config())
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
    let mut text = fs::read_to_string(layout.daemon_config()).unwrap();
    text = text
        .lines()
        .map(|line| {
            if line == "# [limits]" {
                "[limits]".to_owned()
            } else if let Some(rest) = line.strip_prefix("# ") {
                let key_line = rest.split_once(" = ").is_some_and(|(key, _)| {
                    key.chars().all(|c| c.is_ascii_lowercase() || c == '_')
                });
                if key_line {
                    rest.to_owned()
                } else {
                    line.to_owned()
                }
            } else {
                line.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join("\n");
    fs::write(layout.daemon_config(), text).unwrap();
    let loaded = config::load_daemon(&layout, &empty_overrides()).unwrap();
    assert_eq!(
        loaded.settings.listen,
        vec!["127.0.0.1:0".parse::<SocketAddr>().unwrap()]
    );
    assert_eq!(loaded.settings.host_name.as_deref(), Some("host-a"));
    assert_eq!(loaded.settings.limits, Limits::default());
    source_all(&loaded, Source::File);
}

#[test]
fn existing_file_is_unchanged() {
    let (_dir, layout) = layout();
    for body in ["", "not = valid = toml\n"] {
        fs::write(layout.daemon_config(), body).unwrap();
        config::ensure_daemon_file(&layout).unwrap();
        assert_eq!(fs::read(layout.daemon_config()).unwrap(), body.as_bytes());
        fs::remove_file(layout.daemon_config()).unwrap();
    }
}

#[test]
fn invalid_values_name_key_and_file() {
    let cases = [
        ("rate = 1", "rate"),
        ("limits.rate = 1", "limits.rate"),
        ("limits.unknown = 1", "limits.unknown"),
        ("limits.rate_per_minute = \"x\"", "limits.rate_per_minute"),
        (
            "limits.max_pending_per_recipient = 0",
            "limits.max_pending_per_recipient",
        ),
        ("limits.rate_per_minute = 0", "limits.rate_per_minute"),
        (
            "limits.human_inbound_per_minute = 0",
            "limits.human_inbound_per_minute",
        ),
        (
            "limits.human_outbound_per_minute = 0",
            "limits.human_outbound_per_minute",
        ),
        (
            "limits.max_stored_messages = 0",
            "limits.max_stored_messages",
        ),
        ("owner_away = \"3651d\"", "owner_away"),
        ("limits.retention = \"0s\"", "limits.retention"),
        ("limits.lease = \"0s\"", "limits.lease"),
        ("limits.code_ttl = \"0s\"", "limits.code_ttl"),
        ("limits.retention = \"3651d\"", "limits.retention"),
        ("limits.lease = \"3651d\"", "limits.lease"),
        ("limits.code_ttl = \"3651d\"", "limits.code_ttl"),
        ("limits.retention = \"60\"", "limits.retention"),
        ("owner_away = \"é\"", "owner_away"),
        ("owner_away = \"123é\"", "owner_away"),
        (
            "limits.retention = \"213503982334602d\"",
            "limits.retention",
        ),
        ("listen = []", "listen"),
        ("listen = [\"bad\"]", "listen"),
        ("host_name = \"\"", "host_name"),
    ];
    for (body, key) in cases {
        let (_dir, layout) = layout();
        fs::write(layout.daemon_config(), body).unwrap();
        let error = config::load_daemon(&layout, &empty_overrides())
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("daemon.toml") && error.contains(key),
            "{error}"
        );
    }
    let (_dir, layout) = layout();
    fs::write(layout.daemon_config(), "owner_away = \"0s\"\n").unwrap();
    assert_eq!(
        config::load_daemon(&layout, &empty_overrides())
            .unwrap()
            .settings
            .limits
            .away_secs,
        0
    );
    let overrides = Overrides {
        owner_away_secs: Some(315_360_001),
        ..empty_overrides()
    };
    assert!(
        config::load_daemon(&layout, &overrides)
            .unwrap_err()
            .to_string()
            .contains("owner_away")
    );
}

#[test]
fn non_directory_config_parent_is_an_error() {
    let (_dir, layout) = layout();
    fs::remove_dir_all(layout.config_dir()).unwrap();
    fs::write(layout.config_dir(), "not a directory").unwrap();
    let error = config::load_daemon(&layout, &empty_overrides())
        .unwrap_err()
        .to_string();
    assert!(
        error.contains(&layout.daemon_config().display().to_string()),
        "{error}"
    );
}

#[test]
fn bounded_and_nonregular_files_are_rejected() {
    let (_dir, layout) = layout();
    let mut body = b"#".to_vec();
    body.resize(64 * 1024 + 1, b'a');
    fs::write(layout.daemon_config(), &body).unwrap();
    let oversized = config::load_daemon(&layout, &empty_overrides())
        .unwrap_err()
        .to_string();
    assert!(
        oversized.contains("daemon.toml") && oversized.contains("exceeds 65536"),
        "{oversized}"
    );
    fs::remove_file(layout.daemon_config()).unwrap();
    fs::write(layout.daemon_config(), [0xff, 0xfe]).unwrap();
    let non_utf8 = config::load_daemon(&layout, &empty_overrides())
        .unwrap_err()
        .to_string();
    assert!(non_utf8.contains("daemon.toml"), "{non_utf8}");
    fs::remove_file(layout.daemon_config()).unwrap();
    fs::create_dir(layout.daemon_config()).unwrap();
    let directory = config::load_daemon(&layout, &empty_overrides())
        .unwrap_err()
        .to_string();
    assert!(directory.contains("daemon.toml"), "{directory}");
    fs::remove_dir(layout.daemon_config()).unwrap();
    let status = Command::new("mkfifo")
        .arg(layout.daemon_config())
        .status()
        .unwrap();
    assert!(status.success());
    let fifo = config::load_daemon(&layout, &empty_overrides())
        .unwrap_err()
        .to_string();
    assert!(fifo.contains("daemon.toml"), "{fifo}");
    fs::remove_file(layout.daemon_config()).unwrap();
    symlink(layout.root().join("missing"), layout.daemon_config()).unwrap();
    config::ensure_daemon_file(&layout).unwrap();
    assert!(!layout.root().join("missing").exists());
    assert_eq!(
        config::load_daemon(&layout, &empty_overrides())
            .unwrap()
            .settings
            .limits,
        Limits::default()
    );
}

#[test]
fn duration_parser_and_formatter() {
    for (text, expected) in [
        ("0ms", Duration::from_millis(0)),
        ("1ms", Duration::from_millis(1)),
        ("10ms", Duration::from_millis(10)),
        ("250ms", Duration::from_millis(250)),
        ("1000ms", Duration::from_secs(1)),
        ("1500ms", Duration::from_millis(1500)),
        ("60s", Duration::from_secs(60)),
        ("3600s", Duration::from_secs(3600)),
        ("1m", Duration::from_secs(60)),
        ("24h", Duration::from_secs(86400)),
        ("7d", Duration::from_secs(604800)),
        ("90s", Duration::from_secs(90)),
    ] {
        let duration = config::parse_duration(text).unwrap();
        assert_eq!(duration, expected);
        assert_eq!(
            config::parse_duration(&config::format_duration(duration)).unwrap(),
            duration
        );
    }
    assert_eq!(config::format_duration(Duration::from_secs(0)), "0s");
    assert_eq!(config::format_duration(Duration::from_millis(250)), "250ms");
    assert_eq!(
        config::format_duration(Duration::from_millis(1500)),
        "1500ms"
    );
    assert_eq!(config::format_duration(Duration::from_millis(0)), "0s");
    assert_eq!(config::format_duration(Duration::from_millis(1)), "1ms");
    assert_eq!(config::format_duration(Duration::from_millis(1000)), "1s");
    assert_eq!(config::format_duration(Duration::from_secs(60)), "1m");
    assert_eq!(config::format_duration(Duration::from_secs(3600)), "1h");
    assert_eq!(config::format_duration(Duration::from_secs(86400)), "1d");
    assert_eq!(config::format_duration(Duration::from_secs(90)), "90s");
    assert_eq!(config::format_duration(Duration::from_secs(3600)), "1h");
    assert_eq!(config::format_duration(Duration::from_secs(60)), "1m");
    for text in [
        "60",
        "1.5h",
        "1h30m",
        "-1s",
        "",
        "5w",
        "ms",
        "10 ms",
        "é",
        "123é",
        "99999999999999999999d",
    ] {
        assert!(config::parse_duration(text).is_err(), "{text}");
    }
}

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
fn daemon_rejects_subsecond_durations_except_owner_away_zero() {
    for (body, key) in [
        ("owner_away = \"500ms\"\n", "owner_away"),
        ("limits.lease = \"1500ms\"\n", "limits.lease"),
    ] {
        let (_dir, layout) = layout();
        fs::write(layout.daemon_config(), body).unwrap();
        let error = config::load_daemon(&layout, &empty_overrides())
            .unwrap_err()
            .to_string();
        assert!(
            error.contains("whole number of seconds") && error.contains(key),
            "{error}"
        );
    }
    let (_dir, away_layout) = layout();
    fs::write(away_layout.daemon_config(), "owner_away = \"0ms\"\n").unwrap();
    assert_eq!(
        config::load_daemon(&away_layout, &empty_overrides())
            .unwrap()
            .settings
            .limits
            .away_secs,
        0
    );
    let (_dir, lease_layout) = layout();
    fs::write(lease_layout.daemon_config(), "[limits]\nlease = \"0ms\"\n").unwrap();
    let error = config::load_daemon(&lease_layout, &empty_overrides())
        .unwrap_err()
        .to_string();
    assert!(error.contains("limits.lease"), "{error}");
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

#[test]
fn show_daemon_reports_values_and_sources() {
    let (_dir, layout) = layout();
    fs::write(layout.daemon_config(), "[limits]\nretention = \"3d\"\n").unwrap();
    let expected = format!(
        "daemon.toml: {} (present)\n\
listen = [\"127.0.0.1:0\"]  (default)\n\
host_name = (unset)  (default)\n\
owner_away = \"1m\"  (default)\n\
limits.max_pending_per_recipient = 50  (default)\n\
limits.rate_per_minute = 20  (default)\n\
limits.human_inbound_per_minute = 20  (default)\n\
limits.human_outbound_per_minute = 30  (default)\n\
limits.bot_inbound_per_minute = 6  (default)\n\
limits.bot_inbound_per_hour = 60  (default)\n\
limits.max_stored_messages = 10000  (default)\n\
limits.retention = \"3d\"  (file)\n\
limits.lease = \"1d\"  (default)\n\
limits.code_ttl = \"10m\"  (default)\n",
        layout.daemon_config().display()
    );
    assert_eq!(config::show_daemon(&layout, None).unwrap(), expected);
    let expected_env = expected.replace(
        "owner_away = \"1m\"  (default)",
        "owner_away = \"5s\"  (env)",
    );
    assert_eq!(config::show_daemon(&layout, Some(5)).unwrap(), expected_env);
}

#[test]
fn key_table_drives_show_and_template() {
    let (_dir, layout) = layout();
    let show = config::show_daemon(&layout, None).unwrap();
    let template = config::daemon_template();
    for name in [
        "listen",
        "host_name",
        "owner_away",
        "limits.max_pending_per_recipient",
        "limits.rate_per_minute",
        "limits.human_inbound_per_minute",
        "limits.human_outbound_per_minute",
        "limits.bot_inbound_per_minute",
        "limits.bot_inbound_per_hour",
        "limits.max_stored_messages",
        "limits.retention",
        "limits.lease",
        "limits.code_ttl",
    ] {
        assert!(show.contains(&format!("{name} = ")), "{name}");
        let short_name = name.rsplit('.').next().unwrap_or(name);
        assert!(template.contains(&format!("# {short_name} = ")), "{name}");
    }
}

#[test]
fn docs_template_is_consistent() {
    let docs = include_str!("../docs/configuration.md");
    assert!(docs.contains(&config::daemon_template()));
    assert!(docs.contains(&config::gateway_template()));
}

#[test]
fn client_defaults_file_zero_and_overrides() {
    let (_dir, layout) = layout();
    let loaded = config::load_client(&layout, &empty_client_overrides()).unwrap();
    assert_eq!(loaded.settings.prefix, 2);
    assert_eq!(loaded.settings.viewer_after, Some(Duration::from_secs(300)));
    assert_eq!(
        loaded.sources,
        [
            ("prefix", Source::Default),
            ("viewer_after", Source::Default)
        ]
    );

    fs::write(
        layout.client_config(),
        "prefix = \"C-a\"\nviewer_after = \"10m\"\n",
    )
    .unwrap();
    let loaded = config::load_client(&layout, &empty_client_overrides()).unwrap();
    assert_eq!(loaded.settings.prefix, 1);
    assert_eq!(loaded.settings.viewer_after, Some(Duration::from_secs(600)));
    assert_eq!(
        loaded.sources,
        [("prefix", Source::File), ("viewer_after", Source::File)]
    );

    fs::write(layout.client_config(), "viewer_after = \"0s\"\n").unwrap();
    let loaded = config::load_client(&layout, &empty_client_overrides()).unwrap();
    assert_eq!(loaded.settings.viewer_after, None);

    fs::write(
        layout.client_config(),
        "prefix = \"C-a\"\nviewer_after = \"10m\"\n",
    )
    .unwrap();
    let loaded = config::load_client(
        &layout,
        &ClientOverrides {
            prefix: Some(24),
            viewer_after_secs: None,
        },
    )
    .unwrap();
    assert_eq!(loaded.settings.prefix, 24);
    assert_eq!(loaded.sources[0], ("prefix", Source::Override));
    assert_eq!(loaded.sources[1], ("viewer_after", Source::File));

    let loaded = config::load_client(
        &layout,
        &ClientOverrides {
            prefix: None,
            viewer_after_secs: Some(u64::MAX),
        },
    )
    .unwrap();
    assert_eq!(
        loaded.settings.viewer_after,
        Some(Duration::from_secs(u64::MAX))
    );
    assert_eq!(loaded.sources[1], ("viewer_after", Source::Override));
}

#[test]
fn client_invalid_values_name_file_and_key() {
    let (_dir, layout) = layout();
    for body in [
        "unknown = true\n",
        "prefix = \"x\"\n",
        "prefix = \"C-[\"\n",
        "prefix = \"\"\n",
        "prefix = 5\n",
        "viewer_after = \"1500ms\"\n",
        "viewer_after = \"5w\"\n",
        "viewer_after = \"\"\n",
        "viewer_after = \"3651d\"\n",
    ] {
        fs::write(layout.client_config(), body).unwrap();
        let error = config::load_client(&layout, &empty_client_overrides())
            .unwrap_err()
            .to_string();
        assert!(error.contains("client.toml"), "{body}: {error}");
        if body.starts_with("unknown") {
            assert!(error.contains("unknown"), "{error}");
        } else if body == "prefix = 5\n" {
            assert!(
                error.contains("client.toml") && error.contains("prefix"),
                "{error}"
            );
        } else if body.starts_with("prefix") {
            assert!(
                error.starts_with(&format!(
                    "{}: key prefix:",
                    layout.client_config().display()
                )),
                "{error}"
            );
        } else {
            assert!(
                error.starts_with(&format!(
                    "{}: key viewer_after:",
                    layout.client_config().display()
                )),
                "{error}"
            );
        }
    }
    fs::write(layout.client_config(), "viewer_after = \"3651d\"\n").unwrap();
    let error = config::load_client(&layout, &empty_client_overrides())
        .unwrap_err()
        .to_string();
    assert!(error.contains("between 0s and 3650d"), "{error}");
}

#[test]
fn client_template_round_trip_mode_and_writer_safety() {
    let (_dir, layout) = layout();
    config::ensure_client_file(&layout).unwrap();
    assert_eq!(
        fs::metadata(layout.client_config())
            .unwrap()
            .permissions()
            .mode()
            & 0o777,
        0o600
    );
    let loaded = config::load_client(&layout, &empty_client_overrides()).unwrap();
    assert_eq!(loaded.settings.prefix, 2);
    assert_eq!(loaded.settings.viewer_after, Some(Duration::from_secs(300)));
    assert_eq!(
        loaded.sources,
        [
            ("prefix", Source::Default),
            ("viewer_after", Source::Default)
        ]
    );
    let uncommented = fs::read_to_string(layout.client_config())
        .unwrap()
        .lines()
        .filter_map(|line| {
            let line = line.strip_prefix("# ")?;
            line.contains(" = ").then_some(line)
        })
        .collect::<Vec<_>>()
        .join("\n");
    fs::write(layout.client_config(), format!("{uncommented}\n")).unwrap();
    let loaded = config::load_client(&layout, &empty_client_overrides()).unwrap();
    assert_eq!(loaded.settings.prefix, 2);
    assert_eq!(loaded.settings.viewer_after, Some(Duration::from_secs(300)));

    fs::write(layout.client_config(), "").unwrap();
    config::ensure_client_file(&layout).unwrap();
    assert_eq!(fs::read(layout.client_config()).unwrap(), b"");
    fs::remove_file(layout.client_config()).unwrap();
    fs::write(layout.client_config(), "invalid = true\n").unwrap();
    let original = fs::read(layout.client_config()).unwrap();
    config::ensure_client_file(&layout).unwrap();
    assert_eq!(fs::read(layout.client_config()).unwrap(), original);

    fs::remove_file(layout.client_config()).unwrap();
    let mut body = b"#".to_vec();
    body.resize(64 * 1024 + 1, b'a');
    fs::write(layout.client_config(), &body).unwrap();
    let error = config::load_client(&layout, &empty_client_overrides())
        .unwrap_err()
        .to_string();
    assert!(error.contains(": client.toml exceeds 65536"), "{error}");
    fs::write(layout.client_config(), [0xff, 0xfe]).unwrap();
    let error = config::load_client(&layout, &empty_client_overrides())
        .unwrap_err()
        .to_string();
    assert!(error.contains(": client.toml is not UTF-8"), "{error}");

    fs::remove_file(layout.client_config()).unwrap();
    let target = layout.root().join("missing-client");
    symlink(&target, layout.client_config()).unwrap();
    config::ensure_client_file(&layout).unwrap();
    assert!(!target.exists());
    assert_eq!(layout.client_config().read_link().unwrap(), target);

    fs::remove_file(layout.client_config()).unwrap();
    let status = Command::new("mkfifo")
        .arg(layout.client_config())
        .status()
        .unwrap();
    assert!(status.success());
    let error = config::load_client(&layout, &empty_client_overrides())
        .unwrap_err()
        .to_string();
    assert!(
        error.contains(": client.toml is not a regular file"),
        "{error}"
    );
    fs::remove_file(layout.client_config()).unwrap();
}

#[test]
fn client_show_and_template_docs_are_exactly_scoped() {
    let (_dir, layout) = layout();
    let expected = format!(
        "client.toml: {} (absent)\n\
prefix = \"C-b\"  (default)\n\
viewer_after = \"5m\"  (default)\n",
        layout.client_config().display()
    );
    assert_eq!(
        config::show_client(&layout, &empty_client_overrides()).unwrap(),
        expected
    );
    assert!(!layout.config_dir().join("client.toml").exists());
    fs::write(layout.client_config(), "prefix = \"C-B\"\n").unwrap();
    let expected_file = format!(
        "client.toml: {} (present)\n\
prefix = \"C-b\"  (file)\n\
viewer_after = \"5m\"  (default)\n",
        layout.client_config().display()
    );
    assert_eq!(
        config::show_client(&layout, &empty_client_overrides()).unwrap(),
        expected_file
    );
    let expected_override = format!(
        "client.toml: {} (present)\n\
prefix = \"C-a\"  (override)\n\
viewer_after = \"5m\"  (default)\n",
        layout.client_config().display()
    );
    assert_eq!(
        config::show_client(
            &layout,
            &ClientOverrides {
                prefix: Some(1),
                viewer_after_secs: None,
            },
        )
        .unwrap(),
        expected_override
    );
    let template = config::client_template();
    assert!(!template.contains("daemon.toml"));
    assert!(!template.contains("gateway"));
    assert!(include_str!("../docs/configuration.md").contains(&template));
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
fn daemon_bot_limits_validate_and_load_from_file() {
    let (_dir, cfg_layout) = self::layout();
    fs::write(
        cfg_layout.daemon_config(),
        "[limits]\nbot_inbound_per_minute = 3\nbot_inbound_per_hour = 25\n",
    )
    .unwrap();
    let loaded = config::load_daemon(&cfg_layout, &empty_overrides()).unwrap();
    assert_eq!(loaded.settings.limits.bot_inbound_per_minute, 3);
    assert_eq!(loaded.settings.limits.bot_inbound_per_hour, 25);

    for bad in [
        "[limits]\nbot_inbound_per_minute = 0\n",
        "[limits]\nbot_inbound_per_hour = 0\n",
    ] {
        let (_dir, cfg_layout) = self::layout();
        fs::write(cfg_layout.daemon_config(), bad).unwrap();
        assert!(
            config::load_daemon(&cfg_layout, &empty_overrides()).is_err(),
            "{bad}"
        );
    }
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
