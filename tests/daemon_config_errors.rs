#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::fs;
use std::net::SocketAddr;

use a2amx::config::{self, Overrides, Source};
use a2amx::layout::Layout;
use a2amx::messaging::Limits;
use tempfile::TempDir;

fn layout() -> (TempDir, Layout) {
    let dir = tempfile::tempdir().unwrap();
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

fn write(layout: &Layout, text: &str) {
    fs::write(layout.daemon_config(), text).unwrap();
}

fn error(layout: &Layout, text: &str, overrides: Overrides) -> String {
    write(layout, text);
    config::load_daemon(layout, &overrides)
        .unwrap_err()
        .to_string()
}

fn expected(layout: &Layout, key: &str, message: &str) -> String {
    format!("{}: key {key}: {message}", layout.daemon_config().display())
}
struct ErrorCase<'a> {
    body: &'a str,
    key: &'a str,
    message: &'a str,
}

fn assert_error(case: ErrorCase<'_>, overrides: Overrides) {
    let (_dir, layout) = layout();
    assert_eq!(
        error(&layout, case.body, overrides),
        expected(&layout, case.key, case.message)
    );
}
macro_rules! file_error_before_override_test {
    ($name:ident, $body:literal, $key:literal, $message:literal, $overrides:expr) => {
        #[test]
        fn $name() {
            assert_error(
                ErrorCase {
                    body: $body,
                    key: $key,
                    message: $message,
                },
                $overrides,
            );
        }
    };
}

#[test]
fn zero_counters_are_rejected_with_key() {
    for key in [
        "max_pending_per_recipient",
        "rate_per_minute",
        "human_inbound_per_minute",
        "human_outbound_per_minute",
        "bot_inbound_per_minute",
        "bot_inbound_per_hour",
        "max_stored_messages",
    ] {
        let (_dir, layout) = layout();
        let body = format!("[limits]\n{key} = 0\n");
        assert_eq!(
            error(&layout, &body, empty_overrides()),
            expected(
                &layout,
                &format!("limits.{key}"),
                "0 is not allowed; use 1 or more"
            )
        );
    }
}

#[test]
fn owner_away_duration_limits_pin_errors() {
    let (_dir, layout) = layout();
    assert_eq!(
        error(&layout, "owner_away = \"3651d\"\n", empty_overrides()),
        expected(
            &layout,
            "owner_away",
            "duration must be between 0s and 3650d"
        )
    );
    write(&layout, "owner_away = \"0s\"\n");
    let loaded = config::load_daemon(&layout, &empty_overrides()).unwrap();
    assert_eq!(loaded.settings.limits.away_secs, 0);
    assert_eq!(
        error(&layout, "owner_away = \"1500ms\"\n", empty_overrides()),
        expected(
            &layout,
            "owner_away",
            "duration must be a whole number of seconds"
        )
    );
}

#[test]
fn file_duration_limits_pin_bounds_and_subseconds() {
    for key in ["retention", "lease", "code_ttl"] {
        let (_dir, layout) = layout();
        let body = format!("[limits]\n{key} = \"0s\"\n");
        assert_eq!(
            error(&layout, &body, empty_overrides()),
            expected(
                &layout,
                &format!("limits.{key}"),
                "duration must be between 1s and 3650d"
            )
        );
        let body = format!("[limits]\n{key} = \"1500ms\"\n");
        assert_eq!(
            error(&layout, &body, empty_overrides()),
            expected(
                &layout,
                &format!("limits.{key}"),
                "duration must be a whole number of seconds"
            )
        );
    }
}

#[test]
fn retention_duration_pins_parser_error() {
    let (_dir, layout) = layout();
    assert_eq!(
        error(&layout, "[limits]\nretention = \"60\"\n", empty_overrides()),
        expected(
            &layout,
            "limits.retention",
            "\"60\" is not a duration; use digits followed by ms, s, m, h or d"
        )
    );
}

#[test]
fn listen_empty_and_malformed_pin_errors() {
    let (_dir, layout) = layout();
    assert_eq!(
        error(&layout, "listen = []\n", empty_overrides()),
        expected(&layout, "listen", "must contain at least one address")
    );
    assert_eq!(
        error(&layout, "listen = [\"bad\"]\n", empty_overrides()),
        expected(&layout, "listen", "invalid socket address syntax")
    );
}

#[test]
fn host_name_pin_errors() {
    let (_dir, layout) = layout();
    assert_eq!(
        error(&layout, "host_name = \"\"\n", empty_overrides()),
        expected(&layout, "host_name", "must not be empty")
    );
    assert_eq!(
        error(
            &layout,
            "",
            Overrides {
                host_name: Some(String::new()),
                ..empty_overrides()
            }
        ),
        expected(&layout, "host_name", "must not be empty")
    );
}

#[test]
fn owner_away_override_pin_error() {
    let (_dir, layout) = layout();
    assert_eq!(
        error(
            &layout,
            "",
            Overrides {
                owner_away_secs: Some(315_360_001),
                ..empty_overrides()
            }
        ),
        expected(
            &layout,
            "owner_away",
            "duration must be between 0s and 3650d"
        )
    );
}

#[test]
fn toml_parse_precedes_listen() {
    let (_dir, layout) = layout();
    let actual = error(&layout, "listen = [\"bad\"\n", empty_overrides());
    assert!(actual.starts_with(&format!("{}: ", layout.daemon_config().display())));
    assert!(actual.contains("expected"));
}

#[test]
fn validation_order_top_level() {
    let (_dir, layout) = layout();
    assert_eq!(
        error(&layout, "listen=[]\nhost_name=\"\"\n", empty_overrides()),
        expected(&layout, "listen", "must contain at least one address")
    );
    assert_eq!(
        error(
            &layout,
            "host_name=\"\"\nowner_away=\"1500ms\"\n",
            empty_overrides()
        ),
        expected(&layout, "host_name", "must not be empty")
    );
    assert_eq!(
        error(
            &layout,
            "owner_away=\"1500ms\"\n",
            Overrides {
                host_name: Some(String::new()),
                ..empty_overrides()
            }
        ),
        expected(
            &layout,
            "owner_away",
            "duration must be a whole number of seconds"
        )
    );
    assert_eq!(
        error(
            &layout,
            "host_name=\"ok\"\n[limits]\nmax_pending_per_recipient=0\nretention=\"0s\"\n",
            empty_overrides()
        ),
        expected(
            &layout,
            "limits.max_pending_per_recipient",
            "0 is not allowed; use 1 or more"
        )
    );
}

struct LimitOrderCase<'a> {
    first: &'a str,
    second: &'a str,
    key: &'a str,
    message: &'a str,
}
fn assert_limit_order(case: LimitOrderCase<'_>) {
    let body = format!("[limits]\n{}\n{}\n", case.first, case.second);
    assert_error(
        ErrorCase {
            body: &body,
            key: case.key,
            message: case.message,
        },
        empty_overrides(),
    );
}

#[test]
fn validation_order_limits() {
    for (first, second, key, message) in [
        (
            "max_pending_per_recipient=0",
            "rate_per_minute=0",
            "limits.max_pending_per_recipient",
            "0 is not allowed; use 1 or more",
        ),
        (
            "rate_per_minute=0",
            "human_inbound_per_minute=0",
            "limits.rate_per_minute",
            "0 is not allowed; use 1 or more",
        ),
        (
            "human_inbound_per_minute=0",
            "human_outbound_per_minute=0",
            "limits.human_inbound_per_minute",
            "0 is not allowed; use 1 or more",
        ),
        (
            "human_outbound_per_minute=0",
            "bot_inbound_per_minute=0",
            "limits.human_outbound_per_minute",
            "0 is not allowed; use 1 or more",
        ),
        (
            "bot_inbound_per_minute=0",
            "bot_inbound_per_hour=0",
            "limits.bot_inbound_per_minute",
            "0 is not allowed; use 1 or more",
        ),
        (
            "bot_inbound_per_hour=0",
            "max_stored_messages=0",
            "limits.bot_inbound_per_hour",
            "0 is not allowed; use 1 or more",
        ),
        (
            "max_stored_messages=0",
            "retention=\"0s\"",
            "limits.max_stored_messages",
            "0 is not allowed; use 1 or more",
        ),
        (
            "retention=\"0s\"",
            "lease=\"0s\"",
            "limits.retention",
            "duration must be between 1s and 3650d",
        ),
        (
            "lease=\"0s\"",
            "code_ttl=\"0s\"",
            "limits.lease",
            "duration must be between 1s and 3650d",
        ),
    ] {
        assert_limit_order(LimitOrderCase {
            first,
            second,
            key,
            message,
        });
    }
}

file_error_before_override_test!(
    override_host_name_precedes_the_first_limit,
    "[limits]\nmax_pending_per_recipient=0\n",
    "host_name",
    "must not be empty",
    Overrides {
        host_name: Some(String::new()),
        ..empty_overrides()
    }
);
file_error_before_override_test!(
    last_file_limit_precedes_override_owner_away,
    "[limits]\ncode_ttl=\"0s\"\n",
    "limits.code_ttl",
    "duration must be between 1s and 3650d",
    Overrides {
        owner_away_secs: Some(315_360_001),
        ..empty_overrides()
    }
);

#[test]
fn file_and_override_sources_follow_keys_order() {
    let (_dir, layout) = layout();
    write(
        &layout,
        "listen=[\"127.0.0.1:9\"]\nhost_name=\"host\"\nowner_away=\"2s\"\n[limits]\nmax_pending_per_recipient=2\nrate_per_minute=3\nhuman_inbound_per_minute=4\nhuman_outbound_per_minute=5\nbot_inbound_per_minute=6\nbot_inbound_per_hour=7\nmax_stored_messages=8\nretention=\"9s\"\nlease=\"10s\"\ncode_ttl=\"11s\"\n",
    );
    let loaded = config::load_daemon(&layout, &empty_overrides()).unwrap();
    assert_eq!(
        loaded.sources,
        [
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
        ]
        .into_iter()
        .map(|key| (key, Source::File))
        .collect::<Vec<_>>()
    );
    assert_eq!(
        loaded.settings.listen,
        vec!["127.0.0.1:9".parse::<SocketAddr>().unwrap()]
    );
    assert_eq!(loaded.settings.host_name.as_deref(), Some("host"));
    assert_eq!(
        loaded.settings.limits,
        Limits {
            max_pending_per_recipient: 2,
            rate_per_minute: 3,
            human_inbound_per_minute: 4,
            human_outbound_per_minute: 5,
            bot_inbound_per_minute: 6,
            bot_inbound_per_hour: 7,
            max_stored_messages: 8,
            retention_secs: 9,
            lease_secs: 10,
            code_secs: 11,
            away_secs: 2,
        }
    );
}

fn assert_source_pin(body: &str, index: usize, source: Source) {
    let (_dir, layout) = layout();
    write(&layout, body);
    let loaded = config::load_daemon(&layout, &empty_overrides()).unwrap();
    for (actual_index, (actual_key, actual_source)) in loaded.sources.iter().enumerate() {
        assert_eq!(*actual_key, key_for_index(actual_index));
        if actual_index == index {
            assert_eq!(*actual_source, source);
        } else {
            assert_eq!(*actual_source, Source::Default);
        }
    }
}

#[test]
fn one_hot_file_sources_are_positional() {
    for (index, (_key, body)) in [
        ("listen", "listen=[\"127.0.0.1:9\"]\n"),
        ("host_name", "host_name=\"host\"\n"),
        ("owner_away", "owner_away=\"1s\"\n"),
        (
            "limits.max_pending_per_recipient",
            "[limits]\nmax_pending_per_recipient=2\n",
        ),
        ("limits.rate_per_minute", "[limits]\nrate_per_minute=2\n"),
        (
            "limits.human_inbound_per_minute",
            "[limits]\nhuman_inbound_per_minute=2\n",
        ),
        (
            "limits.human_outbound_per_minute",
            "[limits]\nhuman_outbound_per_minute=2\n",
        ),
        (
            "limits.bot_inbound_per_minute",
            "[limits]\nbot_inbound_per_minute=2\n",
        ),
        (
            "limits.bot_inbound_per_hour",
            "[limits]\nbot_inbound_per_hour=2\n",
        ),
        (
            "limits.max_stored_messages",
            "[limits]\nmax_stored_messages=2\n",
        ),
        ("limits.retention", "[limits]\nretention=\"2s\"\n"),
        ("limits.lease", "[limits]\nlease=\"2s\"\n"),
        ("limits.code_ttl", "[limits]\ncode_ttl=\"2s\"\n"),
    ]
    .iter()
    .enumerate()
    {
        assert_source_pin(body, index, Source::File);
    }
}

#[test]
fn one_hot_override_sources_are_positional() {
    for (index, (overrides, expected_key)) in [
        (
            Overrides {
                listen: vec!["127.0.0.1:9".parse().unwrap()],
                ..empty_overrides()
            },
            "listen",
        ),
        (
            Overrides {
                host_name: Some("host".into()),
                ..empty_overrides()
            },
            "host_name",
        ),
        (
            Overrides {
                owner_away_secs: Some(2),
                ..empty_overrides()
            },
            "owner_away",
        ),
    ]
    .iter()
    .enumerate()
    {
        let (_dir, layout) = layout();
        let loaded = config::load_daemon(&layout, overrides).unwrap();
        assert_eq!(loaded.sources[index].0, *expected_key);
        for (actual_index, (actual_key, actual_source)) in loaded.sources.iter().enumerate() {
            assert_eq!(*actual_key, key_for_index(actual_index));
            if actual_index == index {
                assert_eq!(*actual_source, Source::Override);
            } else {
                assert_eq!(*actual_source, Source::Default);
            }
        }
    }
}

fn key_for_index(index: usize) -> &'static str {
    [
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
    ][index]
}

file_error_before_override_test!(
    invalid_file_owner_away_is_checked_before_override,
    "owner_away=\"1500ms\"\n",
    "owner_away",
    "duration must be a whole number of seconds",
    Overrides {
        owner_away_secs: Some(2),
        ..empty_overrides()
    }
);
file_error_before_override_test!(
    invalid_file_listen_is_checked_before_override,
    "listen=[]\n",
    "listen",
    "must contain at least one address",
    Overrides {
        listen: vec!["127.0.0.1:9".parse().unwrap()],
        ..empty_overrides()
    }
);
file_error_before_override_test!(
    invalid_file_host_name_is_checked_before_override,
    "host_name=\"\"\n",
    "host_name",
    "must not be empty",
    Overrides {
        host_name: Some("valid".into()),
        ..empty_overrides()
    }
);

fn assert_limits(actual: &Limits, expected: Limits) {
    assert_eq!(*actual, expected);
}

fn assert_sources(
    loaded: &config::LoadedDaemon,
    file_indices: &[usize],
    override_indices: &[usize],
) {
    for (index, (_, source)) in loaded.sources.iter().enumerate() {
        let expected = if file_indices.contains(&index) {
            Source::File
        } else if override_indices.contains(&index) {
            Source::Override
        } else {
            Source::Default
        };
        assert_eq!(*source, expected);
    }
}

#[test]
fn file_owner_away_and_retention_preserve_defaults() {
    let (_dir, layout) = layout();
    write(&layout, "owner_away=\"7s\"\n[limits]\nretention=\"8s\"\n");
    let loaded = config::load_daemon(&layout, &empty_overrides()).unwrap();
    let defaults = Limits::default();
    assert_limits(
        &loaded.settings.limits,
        Limits {
            retention_secs: 8,
            away_secs: 7,
            ..defaults
        },
    );
    assert_sources(&loaded, &[2, 10], &[]);
}

#[test]
fn override_owner_away_preserves_file_limits() {
    let (_dir, layout) = layout();
    write(&layout, "owner_away=\"7s\"\n[limits]\nretention=\"8s\"\n");
    let loaded = config::load_daemon(
        &layout,
        &Overrides {
            owner_away_secs: Some(9),
            ..empty_overrides()
        },
    )
    .unwrap();
    let defaults = Limits::default();
    assert_limits(
        &loaded.settings.limits,
        Limits {
            retention_secs: 8,
            away_secs: 9,
            ..defaults
        },
    );
    assert_eq!(loaded.sources[2], ("owner_away", Source::Override));
    assert_eq!(loaded.sources[10], ("limits.retention", Source::File));
}

#[test]
fn default_limits_with_owner_override_are_preserved() {
    let (_dir, layout) = layout();
    let loaded = config::load_daemon(
        &layout,
        &Overrides {
            owner_away_secs: Some(9),
            ..empty_overrides()
        },
    )
    .unwrap();
    let defaults = Limits::default();
    assert_limits(
        &loaded.settings.limits,
        Limits {
            away_secs: 9,
            ..defaults
        },
    );
    assert_eq!(loaded.sources[2], ("owner_away", Source::Override));
    assert_sources(&loaded, &[], &[2]);
}
