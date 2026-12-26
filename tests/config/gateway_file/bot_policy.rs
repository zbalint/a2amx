use super::*;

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
