use std::path::PathBuf;

use a2amx::gateway_launch::{LaunchPlan, sandbox_argv};

fn sample_plan() -> LaunchPlan {
    LaunchPlan {
        bwrap: PathBuf::from("/usr/bin/bwrap"),
        layout: a2amx::layout::Layout::new(PathBuf::from("/home/me/state")),
        exe: PathBuf::from("/opt/a2amx"),
        rust_log: None,
        resolv_target: None,
        die_with_parent: true,
        provider: a2amx::config::Provider::Discord,
    }
}

fn binds(argv: &[String]) -> Vec<&[String]> {
    argv.windows(4)
        .filter(|w| w[0] == "--ro-bind" || w[0] == "--bind")
        .collect()
}

#[test]
fn sandbox_argv_matches_worked_vector_with_external_resolv_target() {
    let layout = LaunchPlan {
        rust_log: Some("debug".into()),
        resolv_target: Some(PathBuf::from("/mnt/wsl/resolv.conf")),
        ..sample_plan()
    };
    let argv = sandbox_argv(&layout, &[]);
    let joined = argv.join("\n");
    for path in [
        "run/link",
        "config/gateway.toml",
        "config/secrets/discord.token",
        "state/gateway",
    ] {
        assert!(joined.contains(path), "missing bind {path}");
    }
    assert!(joined.contains("--chdir"));
    assert!(joined.contains("--remount-ro"));
}

#[test]
fn sandbox_argv_binds_only_the_link_gateway_config_token_and_gateway_state_of_the_layout() {
    let layout = sample_plan();
    let argv = sandbox_argv(&layout, &[]);
    let bind_paths = binds(&argv);
    let layout_bind_paths: Vec<_> = bind_paths
        .iter()
        .filter(|w| {
            w[1].contains("/run/link")
                || w[1].contains("/config/")
                || w[1].contains("/state/gateway")
        })
        .collect();
    assert_eq!(layout_bind_paths.len(), 4);
    assert!(
        bind_paths
            .iter()
            .any(|w| w[1].ends_with("run/link") && w[2].ends_with("run/link"))
    );
    assert!(
        bind_paths
            .iter()
            .any(|w| w[1].ends_with("config/gateway.toml") && w[2].ends_with("config/gateway.toml"))
    );
    assert!(bind_paths.iter().any(|w| {
        w[1].ends_with("config/secrets/discord.token")
            && w[2].ends_with("config/secrets/discord.token")
    }));
    assert!(
        bind_paths
            .iter()
            .any(|w| w[1].ends_with("state/gateway") && w[2].ends_with("state/gateway"))
    );
}

#[test]
fn sandbox_argv_binds_the_link_config_and_token_read_only_and_the_gateway_state_writable() {
    let layout = sample_plan();
    let argv = sandbox_argv(&layout, &[]);
    let bind_paths = binds(&argv);
    for path in [
        "run/link",
        "config/gateway.toml",
        "config/secrets/discord.token",
    ] {
        assert!(
            bind_paths
                .iter()
                .any(|w| w[0] == "--ro-bind" && w[1].ends_with(path) && w[2].ends_with(path)),
            "expected read-only bind for {path}"
        );
    }
    assert!(bind_paths.iter().any(|w| {
        w[0] == "--bind" && w[1].ends_with("state/gateway") && w[2].ends_with("state/gateway")
    }));
}

#[test]
fn sandbox_argv_binds_no_broad_part_of_the_state_root() {
    let layout = sample_plan();
    let argv = sandbox_argv(&layout, &[]);
    let bind_paths = binds(&argv);
    for path in [
        "/home/me/state",
        "/home/me/state/config",
        "/home/me/state/state",
        "/home/me/state/log",
    ] {
        assert!(
            !bind_paths.iter().any(|w| w[1] == path || w[2] == path),
            "unexpected broad bind {path}"
        );
    }
}

#[test]
fn sandbox_argv_remounts_read_only_and_starts_in_the_gateway_state_directory() {
    let layout = sample_plan();
    let argv = sandbox_argv(&layout, &[]);
    assert!(argv.iter().any(|arg| arg == "--remount-ro"));
    assert_eq!(
        argv.windows(2).find(|w| w[0] == "--chdir").unwrap()[1],
        "/home/me/state/state/gateway"
    );
}

#[test]
fn sandbox_argv_background_omits_die_with_parent() {
    let layout = LaunchPlan {
        die_with_parent: false,
        ..sample_plan()
    };
    let argv = sandbox_argv(
        &layout,
        &[
            "/opt/a2amx".into(),
            "--home".into(),
            "/home/me/state".into(),
            "gateway".into(),
            "run".into(),
        ],
    );
    assert_eq!(
        &argv[0..5],
        [
            "/usr/bin/bwrap",
            "--unshare-user",
            "--unshare-ipc",
            "--unshare-pid",
            "--tmpfs",
        ]
    );
}

#[test]
fn sandbox_argv_dies_with_the_parent_when_asked() {
    let argv = sandbox_argv(&sample_plan(), &[]);
    assert_eq!(
        &argv[0..3],
        ["/usr/bin/bwrap", "--die-with-parent", "--unshare-user"]
    );
}

#[test]
fn sandbox_argv_mounts_tmpfs_over_the_root_then_over_a_bounded_tmp() {
    let argv = sandbox_argv(&sample_plan(), &[]);
    let targets: Vec<&str> = argv
        .windows(2)
        .filter(|w| w[0] == "--tmpfs")
        .map(|w| w[1].as_str())
        .collect();
    assert_eq!(targets, ["/", "/tmp"]);
    assert!(
        argv.windows(4)
            .any(|w| w == ["--size", "1073741824", "--tmpfs", "/tmp"])
    );
}

#[test]
fn sandbox_argv_binds_the_resolv_target_read_only_when_given() {
    let plan = LaunchPlan {
        resolv_target: Some(PathBuf::from("/mnt/wsl/resolv.conf")),
        ..sample_plan()
    };
    let argv = sandbox_argv(&plan, &[]);
    assert!(
        argv.windows(3)
            .any(|w| w == ["--ro-bind", "/mnt/wsl/resolv.conf", "/mnt/wsl/resolv.conf"])
    );
}

#[test]
fn sandbox_keeps_inner_arguments_after_separator() {
    let layout = LaunchPlan {
        layout: a2amx::layout::Layout::new(PathBuf::from("/tmp/- state 'quoted'")),
        ..sample_plan()
    };
    let inner = vec![
        "/opt/a2amx".into(),
        "--home".into(),
        "/tmp/- state 'quoted'".into(),
        "gateway".into(),
        "run".into(),
        "--ro-bind".into(),
        "value with spaces".into(),
    ];
    let argv = sandbox_argv(&layout, &inner);
    let separator = argv.iter().position(|argument| argument == "--").unwrap();
    assert_eq!(&argv[separator + 1..], inner);
}

#[test]
fn sandbox_for_slack_binds_both_slack_token_files_and_not_discord_token() {
    let plan = LaunchPlan {
        provider: a2amx::config::Provider::Slack,
        ..sample_plan()
    };
    let argv = sandbox_argv(&plan, &[]);
    let joined = argv.join("\n");
    assert!(
        joined.contains("config/secrets/slack-bot.token"),
        "{joined}"
    );
    assert!(
        joined.contains("config/secrets/slack-app.token"),
        "{joined}"
    );
    assert!(!joined.contains("config/secrets/discord.token"), "{joined}");
}

#[test]
fn sandbox_for_discord_is_unchanged() {
    let plan = sample_plan();
    let argv = sandbox_argv(&plan, &[]);
    let joined = argv.join("\n");
    assert!(joined.contains("config/secrets/discord.token"), "{joined}");
    assert!(!joined.contains("slack-bot.token"), "{joined}");
    assert!(!joined.contains("slack-app.token"), "{joined}");
}
