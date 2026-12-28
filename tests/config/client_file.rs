use super::*;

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
fn a_viewer_after_override_of_zero_turns_the_viewer_off() {
    let (_dir, layout) = layout();
    fs::write(layout.client_config(), "viewer_after = \"10m\"\n").unwrap();
    let loaded = config::load_client(
        &layout,
        &ClientOverrides {
            prefix: None,
            viewer_after_secs: Some(0),
        },
    )
    .unwrap();
    assert_eq!(loaded.settings.viewer_after, None);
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
fn client_template_round_trip_and_mode() {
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
}

#[test]
fn client_writer_leaves_existing_files_alone() {
    let (_dir, layout) = layout();
    fs::write(layout.client_config(), "").unwrap();
    config::ensure_client_file(&layout).unwrap();
    assert_eq!(fs::read(layout.client_config()).unwrap(), b"");
    fs::remove_file(layout.client_config()).unwrap();
    fs::write(layout.client_config(), "invalid = true\n").unwrap();
    let original = fs::read(layout.client_config()).unwrap();
    config::ensure_client_file(&layout).unwrap();
    assert_eq!(fs::read(layout.client_config()).unwrap(), original);

    fs::remove_file(layout.client_config()).unwrap();
    let target = layout.root().join("missing-client");
    symlink(&target, layout.client_config()).unwrap();
    config::ensure_client_file(&layout).unwrap();
    assert!(!target.exists());
    assert_eq!(layout.client_config().read_link().unwrap(), target);
}

#[test]
fn client_file_limits_and_kinds_are_rejected() {
    let (_dir, layout) = layout();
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
    assert!(include_str!("../../docs/configuration.md").contains(&template));
}
