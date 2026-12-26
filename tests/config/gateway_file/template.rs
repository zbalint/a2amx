use super::*;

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
fn gateway_empty_existing_file_is_preserved() {
    let (_dir, layout) = layout();
    fs::write(layout.gateway_config(), "").unwrap();
    fs::set_permissions(layout.gateway_config(), fs::Permissions::from_mode(0o600)).unwrap();
    config::ensure_gateway_file(&layout).unwrap();
    assert_eq!(fs::read(layout.gateway_config()).unwrap(), b"");
}
