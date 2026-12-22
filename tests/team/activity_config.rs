use super::*;

fn assert_activity_cycle(text: &str, expected: &str) {
    let error = match team::parse(text, std::path::Path::new("/work/demo"), false) {
        Ok(_) => panic!("expected activity cycle error"),
        Err(error) => error.to_string(),
    };
    assert_eq!(error, expected);
}

const RING_FROM_OUTSIDE: &str = r#"
team = "demo"
[[session]]
name = "x"
command = ["sh"]
[[session]]
name = "a"
command = ["sh"]
watch = ["b"]
activity = { idle_after = "30s" }
[[session]]
name = "b"
command = ["sh"]
watch = ["c"]
activity = { idle_after = "30s" }
[[session]]
name = "c"
command = ["sh"]
watch = ["a", "x"]
activity = { idle_after = "30s" }
"#;

const TWO_ACTIVITY_RINGS: &str = r#"
team = "demo"
[[session]]
name = "a"
command = ["sh"]
watch = ["b"]
activity = { idle_after = "30s" }
[[session]]
name = "b"
command = ["sh"]
watch = ["a"]
activity = { idle_after = "30s" }
[[session]]
name = "c"
command = ["sh"]
watch = ["d"]
activity = { idle_after = "30s" }
[[session]]
name = "d"
command = ["sh"]
watch = ["c"]
activity = { idle_after = "30s" }
"#;

#[test]
fn heartbeat_team_entry_requires_watch_and_validates_interval() {
    let parsed = team::parse(
        r#"
    [[session]]
    name = "architect"
    command = ["sh"]
    watch = ["/developer"]
    heartbeat = "30m"
    "#,
        std::path::Path::new("/work/demo"),
        false,
    )
    .unwrap();
    assert_eq!(parsed[0].heartbeat.as_deref(), Some("30m"));

    let no_watch = team::parse(
        r#"
    [[session]]
    name = "architect"
    command = ["sh"]
    heartbeat = "30m"
    "#,
        std::path::Path::new("/work/demo"),
        false,
    )
    .unwrap_err();
    assert!(format!("{no_watch:#}").contains("heartbeat needs a non-empty watch"));

    for value in ["0s", "25h", "30", "m", "1d", "-5m"] {
        let error = team::parse(&format!(
            "[[session]]\nname = \"architect\"\ncommand = [\"sh\"]\nwatch = [\"/developer\"]\nheartbeat = {value:?}"
        ), std::path::Path::new("/work/demo"), false)
        .unwrap_err();
        assert!(
            format!("{error:#}").contains("invalid heartbeat"),
            "{value}: {error:#}"
        );
    }
}

#[test]
fn activity_team_entry_requires_watch_duration_and_validates_fields() {
    let parsed = team::parse(
        r#"
    [[session]]
    name = "architect"
    command = ["sh"]
    watch = ["/developer"]
    activity = { working_after = "2m", idle_after = "30s" }
    "#,
        std::path::Path::new("/work/demo"),
        false,
    )
    .unwrap();
    assert_eq!(
        parsed[0]
            .activity
            .as_ref()
            .and_then(|activity| activity.working_after.as_deref()),
        Some("2m")
    );

    for (text, expected) in [
        (
            "[[session]]\nname = \"architect\"\ncommand = [\"sh\"]\nactivity = { idle_after = \"30s\" }",
            "activity needs a non-empty watch",
        ),
        (
            "[[session]]\nname = \"architect\"\ncommand = [\"sh\"]\nwatch = [\"/developer\"]\nactivity = {}",
            "activity needs at least one duration",
        ),
        (
            "[[session]]\nname = \"architect\"\ncommand = [\"sh\"]\nwatch = [\"/developer\"]\nactivity = { idle_after = \"25h\" }",
            "invalid activity idle_after",
        ),
        (
            "[[session]]\nname = \"architect\"\ncommand = [\"sh\"]\nwatch = [\"/developer\"]\nactivity = { nope = \"30s\" }",
            "unknown field",
        ),
    ] {
        let error = team::parse(text, std::path::Path::new("/work/demo"), false).unwrap_err();
        assert!(
            format!("{error:#}").contains(expected),
            "{expected}: {error:#}"
        );
    }
}

#[test]
fn activity_team_cycles_are_rejected_in_file_order() {
    let mutual = team::parse(
        r#"
    [[session]]
    name = "a"
    command = ["sh"]
    watch = ["b"]
    activity = { idle_after = "30s" }
    [[session]]
    name = "b"
    command = ["sh"]
    watch = ["a"]
    activity = { working_after = "2m" }
    "#,
        std::path::Path::new("/work/demo"),
        false,
    )
    .unwrap_err();
    assert!(
        format!("{mutual:#}").contains("activity notices would loop between demo-a and demo-b")
    );

    let ring = team::parse(
        r#"
    [[session]]
    name = "a"
    command = ["sh"]
    watch = ["b"]
    activity = { idle_after = "30s" }
    [[session]]
    name = "b"
    command = ["sh"]
    watch = ["c"]
    activity = { idle_after = "30s" }
    [[session]]
    name = "c"
    command = ["sh"]
    watch = ["a"]
    activity = { idle_after = "30s" }
    "#,
        std::path::Path::new("/work/demo"),
        false,
    )
    .unwrap_err();
    assert!(
        format!("{ring:#}")
            .contains("activity notices would loop between demo-a, demo-b and demo-c")
    );

    team::parse(
        r#"
    [[session]]
    name = "a"
    command = ["sh"]
    watch = ["b"]
    activity = { idle_after = "30s" }
    [[session]]
    name = "b"
    command = ["sh"]
    "#,
        std::path::Path::new("/work/demo"),
        false,
    )
    .unwrap();
}

#[test]
fn activity_cycle_ignores_a_watcher_without_an_activity_block() {
    team::parse(
        r#"
        team = "demo"
        [[session]]
        name = "a"
        command = ["sh"]
        watch = ["b"]
        activity = { idle_after = "30s" }
        [[session]]
        name = "b"
        command = ["sh"]
        watch = ["a"]
        "#,
        std::path::Path::new("/work/demo"),
        false,
    )
    .expect("watcher without activity does not close a cycle");
}

#[test]
fn activity_cycle_ignores_a_watched_name_outside_the_team() {
    team::parse(
        r#"
        team = "demo"
        [[session]]
        name = "worker"
        command = ["sh"]
        watch = ["/other"]
        activity = { idle_after = "30s" }
        [[session]]
        name = "other"
        command = ["sh"]
        watch = ["third"]
        activity = { idle_after = "30s" }
        [[session]]
        name = "third"
        command = ["sh"]
        "#,
        std::path::Path::new("/work/demo"),
        false,
    )
    .expect("an outside watch and open chain do not form a cycle");
}

#[test]
fn activity_cycle_entered_from_outside_the_ring_names_only_the_ring() {
    assert_activity_cycle(
        RING_FROM_OUTSIDE,
        "activity notices would loop between demo-a, demo-b and demo-c",
    );
}

#[test]
fn activity_cycle_reports_the_ring_reached_first_in_file_order() {
    for _ in 0..32 {
        assert_activity_cycle(
            TWO_ACTIVITY_RINGS,
            "activity notices would loop between demo-a and demo-b",
        );
    }
}

#[test]
fn activity_cycle_follows_watchers_in_file_order_from_a_shared_watched_name() {
    assert_activity_cycle(
        r#"
team = "demo"
[[session]]
name = "w"
command = ["sh"]
[[session]]
name = "p"
command = ["sh"]
watch = ["w", "r"]
activity = { idle_after = "30s" }
[[session]]
name = "q"
command = ["sh"]
watch = ["w", "s"]
activity = { idle_after = "30s" }
[[session]]
name = "r"
command = ["sh"]
watch = ["p"]
activity = { idle_after = "30s" }
[[session]]
name = "s"
command = ["sh"]
watch = ["q"]
activity = { idle_after = "30s" }
"#,
        "activity notices would loop between demo-p and demo-r",
    );
}
