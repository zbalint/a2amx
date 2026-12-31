use super::*;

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
