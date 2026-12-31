use super::*;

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
}

#[test]
fn owner_away_zero_is_accepted_in_the_file() {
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
}

#[test]
fn an_owner_away_override_of_zero_beats_the_file() {
    let (_dir, layout) = layout();
    fs::write(layout.daemon_config(), "owner_away=\"2m\"\n").unwrap();
    let overrides = Overrides {
        owner_away_secs: Some(0),
        ..empty_overrides()
    };
    let loaded = config::load_daemon(&layout, &overrides).unwrap();
    assert_eq!(loaded.settings.limits.away_secs, 0);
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
fn owner_away_override_above_the_cap_is_rejected() {
    let (_dir, layout) = layout();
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
    let docs = include_str!("../../docs/configuration.md");
    assert!(docs.contains(&config::daemon_template()));
    assert!(docs.contains(&config::gateway_template()));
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
fn show_daemon_marks_only_the_key_set_in_the_file() {
    let cases = [
        ("listen", "listen = [\"127.0.0.1:9000\"]\n"),
        ("host_name", "host_name = \"host-a\"\n"),
        ("owner_away", "owner_away = \"2m\"\n"),
        (
            "limits.max_pending_per_recipient",
            "[limits]\nmax_pending_per_recipient = 51\n",
        ),
        ("limits.rate_per_minute", "[limits]\nrate_per_minute = 21\n"),
        (
            "limits.human_inbound_per_minute",
            "[limits]\nhuman_inbound_per_minute = 22\n",
        ),
        (
            "limits.human_outbound_per_minute",
            "[limits]\nhuman_outbound_per_minute = 31\n",
        ),
        (
            "limits.bot_inbound_per_minute",
            "[limits]\nbot_inbound_per_minute = 7\n",
        ),
        (
            "limits.bot_inbound_per_hour",
            "[limits]\nbot_inbound_per_hour = 70\n",
        ),
        (
            "limits.max_stored_messages",
            "[limits]\nmax_stored_messages = 10001\n",
        ),
        ("limits.retention", "[limits]\nretention = \"3d\"\n"),
        ("limits.lease", "[limits]\nlease = \"2d\"\n"),
        ("limits.code_ttl", "[limits]\ncode_ttl = \"11m\"\n"),
    ];
    for (set_key, body) in cases {
        let (_dir, layout) = layout();
        fs::write(layout.daemon_config(), body).unwrap();
        let shown = config::show_daemon(&layout, None).unwrap();
        for (key, _) in cases {
            let line = shown
                .lines()
                .find(|line| line.starts_with(&format!("{key} = ")))
                .unwrap_or_else(|| {
                    panic!("missing line for {key} when setting {set_key}:\n{shown}")
                });
            let expected = if key == set_key {
                "(file)"
            } else {
                "(default)"
            };
            assert!(
                line.ends_with(expected),
                "when setting {set_key}, expected {key} line to end with {expected}, got: {line}"
            );
        }
    }
}
