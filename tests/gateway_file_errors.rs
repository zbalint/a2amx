#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::PathBuf;
use std::time::Duration;

use a2amx::config::{self, AllowedBot, Provider, Source};
use a2amx::layout::Layout;
use tempfile::tempdir;

fn temp_layout() -> (tempfile::TempDir, Layout, PathBuf) {
    let dir = tempdir().unwrap();
    let layout = Layout::new(dir.path().join("root"));
    layout.ensure().unwrap();
    let path = layout.gateway_config();
    (dir, layout, path)
}

fn write_gateway(layout: &Layout, body: &str) -> PathBuf {
    let path = layout.gateway_config();
    fs::write(&path, body).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    path
}

fn load_err(layout: &Layout, body: &str) -> (String, String) {
    let path = write_gateway(layout, body);
    let err = config::load_gateway(layout).unwrap_err().to_string();
    (path.display().to_string(), err)
}

fn two_slack_bots() -> &'static str {
    "\
provider = \"slack\"
[[allowed_bots]]
name = \"majel\"
user_id = \"U0123456789\"
[[allowed_bots]]
name = \"other\"
user_id = \"W0123456789\"
"
}

fn seventeen_bots() -> String {
    let mut out = String::from("provider = \"slack\"\n");
    for i in 0..17 {
        out.push_str(&format!(
            "[[allowed_bots]]\nname = \"bot-{i}\"\nuser_id = \"U{i:010}\"\n"
        ));
    }
    out
}

#[test]
fn refused_allowed_bots_branches_exact_messages() {
    let (_dir, layout, _) = temp_layout();

    let (p, err) = load_err(
        &layout,
        "provider = \"discord\"\n[[allowed_bots]]\nname = \"majel\"\nuser_id = \"U0123456789\"\n",
    );
    assert_eq!(
        err,
        format!("{p}: key allowed_bots: only supported for provider \"slack\", not \"discord\"")
    );

    let (p, err) = load_err(&layout, &seventeen_bots());
    assert_eq!(
        err,
        format!("{p}: key allowed_bots: at most 16 entries are allowed")
    );

    let (p, err) = load_err(
        &layout,
        "provider = \"slack\"\n[[allowed_bots]]\nname = \"Bad_Name\"\nuser_id = \"U0123456789\"\n",
    );
    assert_eq!(
        err,
        format!("{p}: key allowed_bots.name: must match [a-z0-9][a-z0-9-]{{0,31}}")
    );

    let (p, err) = load_err(
        &layout,
        "\
provider = \"slack\"
[[allowed_bots]]
name = \"majel\"
user_id = \"U0123456789\"
[[allowed_bots]]
name = \"majel\"
user_id = \"W0123456789\"
",
    );
    assert_eq!(
        err,
        format!("{p}: key allowed_bots.name: duplicate bot name \"majel\"")
    );

    let (p, err) = load_err(
        &layout,
        "provider = \"slack\"\n[[allowed_bots]]\nname = \"majel\"\nuser_id = \"not-a-user\"\n",
    );
    assert_eq!(
        err,
        format!(
            "{p}: key allowed_bots.user_id: must be a Slack user ID (U or W followed by capital letters and digits)"
        )
    );

    let (p, err) = load_err(
        &layout,
        "\
provider = \"slack\"
[[allowed_bots]]
name = \"majel\"
user_id = \"U0123456789\"
[[allowed_bots]]
name = \"other\"
user_id = \"U0123456789\"
",
    );
    assert_eq!(
        err,
        format!("{p}: key allowed_bots.user_id: duplicate user_id \"U0123456789\"")
    );
}

#[test]
fn refused_away_and_control_and_counter_exact_messages() {
    let (_dir, layout, _) = temp_layout();

    let (p, err) = load_err(&layout, "provider = \"discord\"\naway_tag = true\n");
    assert_eq!(
        err,
        format!("{p}: key away_tag: only supported for provider \"slack\", not \"discord\"")
    );

    let (p, err) = load_err(
        &layout,
        &format!(
            "away_tag_bots = [\"majel\", \"majel\"]\n{}",
            two_slack_bots()
        ),
    );
    assert_eq!(
        err,
        format!("{p}: key away_tag_bots: duplicate bot name \"majel\"")
    );

    let (p, err) = load_err(
        &layout,
        &format!("away_tag_bots = [\"ghost\"]\n{}", two_slack_bots()),
    );
    assert_eq!(
        err,
        format!("{p}: key away_tag_bots: unknown bot \"ghost\" (known allowed_bots: majel, other)")
    );

    let (p, err) = load_err(
        &layout,
        "provider = \"slack\"\naway_tag_bots = [\"ghost\"]\n",
    );
    assert_eq!(
        err,
        format!("{p}: key away_tag_bots: unknown bot \"ghost\" (known allowed_bots: none)")
    );

    for key in ["control_category", "control_channel"] {
        let (p, err) = load_err(&layout, &format!("provider = \"slack\"\n{key} = \"Bad\"\n"));
        assert_eq!(
            err,
            format!(
                "{p}: key {key}: must start with a lowercase letter or digit and contain only lowercase letters, digits, or '-'"
            )
        );
    }

    let (p, err) = load_err(&layout, "provider = \"slack\"\nmax_members = 0\n");
    assert_eq!(
        err,
        format!("{p}: key max_members: 0 is not allowed; use 1 or more")
    );
}

#[test]
fn millis_durations_reject_zero_and_load_distinct_values() {
    let (_dir, layout, _) = temp_layout();

    for key in ["sync", "idle", "member_check", "reconnect"] {
        let (p, err) = load_err(&layout, &format!("provider = \"slack\"\n{key} = \"0ms\"\n"));
        assert_eq!(
            err,
            format!("{p}: key {key}: duration must be between 1ms and 3650d")
        );
    }

    write_gateway(
        &layout,
        "\
provider = \"slack\"
sync = \"1ms\"
idle = \"1500ms\"
member_check = \"2s\"
reconnect = \"3m\"
",
    );
    let loaded = config::load_gateway(&layout).unwrap();
    assert_eq!(loaded.settings.sync, Duration::from_millis(1));
    assert_eq!(loaded.settings.idle, Duration::from_millis(1500));
    assert_eq!(loaded.settings.member_check, Duration::from_secs(2));
    assert_eq!(loaded.settings.reconnect, Duration::from_secs(180));
}

#[test]
fn file_utf8_inspect_toml_mode_and_symlink_errors() {
    let (_dir, layout, path) = temp_layout();
    fs::write(&path, [0xff, 0xfe, 0x00]).unwrap();
    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
    let err = config::load_gateway(&layout).unwrap_err().to_string();
    assert_eq!(
        err,
        format!("{}: gateway.toml is not UTF-8", path.display())
    );

    let (p, err) = load_err(&layout, "unknown_key = 1\nmax_members = 0\n");
    assert!(err.starts_with(&format!("{p}: ")), "{err}");
    assert!(err.contains("unknown field"), "{err}");

    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
    let err = config::load_gateway(&layout).unwrap_err().to_string();
    assert!(err.contains(&path.display().to_string()), "{err}");

    fs::remove_file(&path).unwrap();
    let target = path.with_file_name("real_gateway.toml");
    fs::write(&target, "provider = \"slack\"\n").unwrap();
    fs::set_permissions(&target, fs::Permissions::from_mode(0o600)).unwrap();
    symlink(&target, &path).unwrap();
    let err = config::load_gateway(&layout).unwrap_err().to_string();
    assert!(err.contains(&path.display().to_string()), "{err}");

    let dir2 = tempdir().unwrap();
    let root2 = dir2.path().join("root");
    fs::create_dir_all(&root2).unwrap();
    fs::write(root2.join("config"), "not a dir").unwrap();
    let layout2 = Layout::new(root2);
    let expected_path = layout2.gateway_config();
    let err = config::load_gateway(&layout2).unwrap_err().to_string();
    assert_eq!(err, format!("cannot inspect {}", expected_path.display()));
}

#[test]
fn check_order_top_level_adjacent_pairs() {
    let (_dir, layout, _) = temp_layout();

    let cases = [
        (
            "provider = \"bogus\"\nworkspace_id = \"bad\"\n",
            "key provider:",
        ),
        (
            "provider = \"slack\"\nworkspace_id = \"bad\"\ncontrol_category = \"Bad\"\n",
            "key workspace_id:",
        ),
        (
            "provider = \"slack\"\ncontrol_category = \"Bad\"\ncontrol_channel = \"Bad\"\n",
            "key control_category:",
        ),
        (
            "provider = \"slack\"\ncontrol_channel = \"Bad\"\nmax_members = 0\n",
            "key control_channel:",
        ),
        (
            "provider = \"slack\"\nmax_members = 0\nsync = \"0ms\"\n",
            "key max_members:",
        ),
        (
            "provider = \"slack\"\nsync = \"0ms\"\nidle = \"0ms\"\n",
            "key sync:",
        ),
        (
            "provider = \"slack\"\nidle = \"0ms\"\nmember_check = \"0ms\"\n",
            "key idle:",
        ),
        (
            "provider = \"slack\"\nmember_check = \"0ms\"\nreconnect = \"0ms\"\n",
            "key member_check:",
        ),
        (
            "provider = \"discord\"\nreconnect = \"0ms\"\n[[allowed_bots]]\nname = \"majel\"\nuser_id = \"U0123456789\"\n",
            "key reconnect:",
        ),
        (
            "provider = \"discord\"\naway_tag = true\n[[allowed_bots]]\nname = \"majel\"\nuser_id = \"U0123456789\"\n",
            "key allowed_bots:",
        ),
        (
            "provider = \"discord\"\naway_tag = true\naway_tag_bots = [\"ghost\"]\n",
            "key away_tag:",
        ),
    ];

    for (body, expected_key) in cases {
        let (p, err) = load_err(&layout, body);
        assert!(
            err.starts_with(&format!("{p}: {expected_key}")),
            "expected `{expected_key}` to win for:\n{body}\ngot: {err}"
        );
    }
}

#[test]
fn check_order_allowed_bots_reachable_pairs() {
    let (_dir, layout, _) = temp_layout();

    let (p, err) = load_err(
        &layout,
        "provider = \"slack\"\n[[allowed_bots]]\nname = \"Bad\"\nuser_id = \"bad\"\n",
    );
    assert_eq!(
        err,
        format!("{p}: key allowed_bots.name: must match [a-z0-9][a-z0-9-]{{0,31}}")
    );

    let (p, err) = load_err(
        &layout,
        "\
provider = \"slack\"
[[allowed_bots]]
name = \"majel\"
user_id = \"U0123456789\"
[[allowed_bots]]
name = \"majel\"
user_id = \"bad\"
",
    );
    assert_eq!(
        err,
        format!("{p}: key allowed_bots.name: duplicate bot name \"majel\"")
    );

    let (p, err) = load_err(
        &layout,
        "\
provider = \"slack\"
[[allowed_bots]]
name = \"majel\"
user_id = \"U0123456789\"
[[allowed_bots]]
name = \"majel\"
user_id = \"U0123456789\"
",
    );
    assert_eq!(
        err,
        format!("{p}: key allowed_bots.name: duplicate bot name \"majel\"")
    );

    let mut seventeen_bad_first =
        String::from("provider = \"slack\"\n[[allowed_bots]]\nname = \"Bad\"\nuser_id = \"bad\"\n");
    for i in 1..17 {
        seventeen_bad_first.push_str(&format!(
            "[[allowed_bots]]\nname = \"bot-{i}\"\nuser_id = \"U{i:010}\"\n"
        ));
    }
    let (p, err) = load_err(&layout, &seventeen_bad_first);
    assert_eq!(
        err,
        format!("{p}: key allowed_bots: at most 16 entries are allowed")
    );

    let discord_seventeen = seventeen_bots().replacen("slack", "discord", 1);
    let (p, err) = load_err(&layout, &discord_seventeen);
    assert_eq!(
        err,
        format!("{p}: key allowed_bots: only supported for provider \"slack\", not \"discord\"")
    );
}

const FULL_SLACK_TOML: &str = "\
provider = \"slack\"
workspace_id = \"T0123456789\"
control_category = \"custom-cat\"
control_channel = \"custom-chan\"
max_members = 7
sync = \"250ms\"
idle = \"500ms\"
member_check = \"30s\"
reconnect = \"10s\"
api_base = \"https://slack.example.invalid/api\"
gateway_url = \"wss://slack.example.invalid/ws\"
away_tag = true
away_tag_bots = [\"majel\", \"other\"]

[[allowed_bots]]
name = \"majel\"
user_id = \"U0123456789\"

[[allowed_bots]]
name = \"other\"
user_id = \"W9876543210\"
";

#[test]
fn fully_set_slack_file_loads_every_field_and_twelve_file_sources() {
    let (_dir, layout, _) = temp_layout();
    write_gateway(&layout, FULL_SLACK_TOML);

    let loaded = config::load_gateway(&layout).unwrap();
    assert_eq!(loaded.provider, Provider::Slack);
    assert_eq!(loaded.workspace_id.as_deref(), Some("T0123456789"));
    assert_eq!(loaded.settings.control_category, "custom-cat");
    assert_eq!(loaded.settings.control_channel, "custom-chan");
    assert_eq!(loaded.settings.max_members, 7);
    assert_eq!(loaded.settings.sync, Duration::from_millis(250));
    assert_eq!(loaded.settings.idle, Duration::from_millis(500));
    assert_eq!(loaded.settings.member_check, Duration::from_secs(30));
    assert_eq!(loaded.settings.reconnect, Duration::from_secs(10));
    assert_eq!(
        loaded.settings.api_base,
        "https://slack.example.invalid/api"
    );
    assert_eq!(
        loaded.settings.gateway_url,
        "wss://slack.example.invalid/ws"
    );
    assert!(loaded.settings.away_tag);
    assert_eq!(
        loaded.settings.away_tag_bots,
        vec!["majel".to_owned(), "other".to_owned()]
    );
    assert_eq!(
        loaded.settings.allowed_bots,
        vec![
            AllowedBot {
                name: "majel".to_owned(),
                user_id: "U0123456789".to_owned(),
            },
            AllowedBot {
                name: "other".to_owned(),
                user_id: "W9876543210".to_owned(),
            },
        ]
    );
    assert_eq!(
        loaded.sources,
        vec![
            ("provider", Source::File),
            ("workspace_id", Source::File),
            ("control_category", Source::File),
            ("control_channel", Source::File),
            ("max_members", Source::File),
            ("sync", Source::File),
            ("idle", Source::File),
            ("member_check", Source::File),
            ("reconnect", Source::File),
            ("away_tag", Source::File),
            ("away_tag_bots", Source::File),
            ("allowed_bots", Source::File),
        ]
    );
}

#[test]
fn allowed_bots_only_preserves_order_and_default_sources() {
    let (_dir, layout, _) = temp_layout();
    write_gateway(
        &layout,
        "\
provider = \"slack\"
[[allowed_bots]]
name = \"zeta\"
user_id = \"U0000000002\"
[[allowed_bots]]
name = \"alpha\"
user_id = \"U0000000001\"
",
    );

    let loaded = config::load_gateway(&layout).unwrap();
    assert_eq!(
        loaded.settings.allowed_bots,
        vec![
            AllowedBot {
                name: "zeta".to_owned(),
                user_id: "U0000000002".to_owned(),
            },
            AllowedBot {
                name: "alpha".to_owned(),
                user_id: "U0000000001".to_owned(),
            },
        ]
    );
    assert_eq!(
        loaded.sources,
        vec![
            ("provider", Source::File),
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
            ("allowed_bots", Source::File),
        ]
    );
}

#[test]
fn refused_provider_exact_message() {
    let (_dir, layout, _) = temp_layout();
    let (p, err) = load_err(&layout, "provider = \"teams\"\n");
    assert_eq!(
        err,
        format!("{p}: key provider: must be one of: discord, slack")
    );
}
