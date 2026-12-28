use super::*;

#[test]
fn confined_status_shows_dim_confined_tag() {
    let mut status = info("agent-plan@host-a");
    status.confined = true;
    let text = String::from_utf8(bar_bytes("agent-plan", &status, 80)).expect("utf8 status");
    assert!(text.contains("\x1b[2m[confined]\x1b[22m"));
}

#[test]
fn auto_confined_status_shows_mode_tag() {
    let mut status = info("agent-plan@host-a");
    status.confined = true;
    status.confine_auto = true;
    let text = String::from_utf8(bar_bytes("agent-plan", &status, 80)).expect("utf8 status");
    assert!(text.contains("\x1b[2m[confined auto]\x1b[22m"));
}

#[test]
fn status_shows_sanitized_role_and_private_team_before_harness() {
    let mut status = info("agent-plan@host-a");
    status.role = Some("architect\nunsafe".into());
    status.team = Some(a2amx::messaging::TeamScope {
        name: "demo\r\nteam".into(),
        private: true,
        allow: Vec::new(),
        agents: Vec::new(),
    });
    status.harness = Some(Harness::Claude);
    let text = bar_text("agent-plan@host-a", &status, 160);
    assert!(text.contains("role architect?unsafe"));
    assert!(text.contains("team demo??team (private)"));
    assert!(text.contains("role architect?unsafe │ team demo??team (private) │ claude"));
}

#[test]
fn details_drop_in_priority_order_as_the_terminal_narrows() {
    let mut info = info("agent-plan@host-a");
    info.activity = Some(Activity::Working);
    info.harness = Some(Harness::Claude);
    info.pending = 2;
    info.quota = Some(QuotaInfo {
        five_hour_left: Some(92),
        weekly_left: Some(42),
        limit_reached: false,
    });
    // E1: ordinary quota is hidden.
    assert_eq!(
        bar_text("s1", &info, 80),
        format!(
            " agent-plan@host-a │ ● working │ claude {} 2 pending ",
            " ".repeat(28)
        )
    );
    info.quota = Some(QuotaInfo {
        five_hour_left: Some(92),
        weekly_left: Some(12),
        limit_reached: false,
    });
    // E2-E6: harness, quota, activity, then pending are removed.
    for (cols, left, padding, right) in [
        (
            80,
            " agent-plan@host-a │ ● working │ 5h 92% wk 12% │ claude ",
            12,
            " 2 pending ",
        ),
        (
            60,
            " agent-plan@host-a │ ● working │ 5h 92% wk 12% ",
            1,
            " 2 pending ",
        ),
        (50, " agent-plan@host-a │ ● working ", 7, " 2 pending "),
        (36, " agent-plan@host-a ", 5, " 2 pending "),
        (28, " agent-plan@host-a ", 8, ""),
    ] {
        assert_eq!(
            bar_text("s1", &info, cols),
            format!("{left}{}{right}", " ".repeat(padding)),
            "cols {cols}"
        );
    }
}

#[test]
fn low_quota_boundary_resetting_and_held_activity_match_the_bar_contract() {
    let mut info = info("a");
    info.activity = Some(Activity::Idle);
    info.quota = Some(QuotaInfo {
        limit_reached: true,
        ..Default::default()
    });
    // E13.
    assert_eq!(
        bar_text("s1", &info, 40),
        format!(" a │ ● idle │ limit {}", " ".repeat(19))
    );
    info.activity = None;
    info.quota = Some(QuotaInfo {
        five_hour_left: Some(15),
        ..Default::default()
    });
    // E14-E15.
    assert_eq!(
        bar_text("s1", &info, 40),
        format!(" a │ 5h 15% {}", " ".repeat(27))
    );
    info.quota = Some(QuotaInfo {
        five_hour_left: Some(16),
        ..Default::default()
    });
    assert_eq!(bar_text("s1", &info, 40), format!(" a {}", " ".repeat(36)));
    info.quota = None;
    info.activity = Some(Activity::Busy);
    // E16.
    assert_eq!(
        bar_text("s1", &info, 40),
        format!(" a │ ● resetting {}", " ".repeat(22))
    );
    info.activity = Some(Activity::Working);
    info.hold = Some("human_draft".into());
    // E17.
    assert_eq!(
        bar_text("s1", &info, 60),
        format!(" a {} HELD human_draft · ^B r ", " ".repeat(31))
    );
}

#[test]
fn weekly_quota_is_shown_from_fifteen_percent_down() {
    let mut info = info("a");
    for (weekly_left, expected) in [
        (0, format!(" a │ wk 0% {}", " ".repeat(28))),
        (15, format!(" a │ wk 15% {}", " ".repeat(27))),
        (16, format!(" a {}", " ".repeat(36))),
    ] {
        info.quota = Some(QuotaInfo {
            weekly_left: Some(weekly_left),
            ..Default::default()
        });
        assert_eq!(bar_text("s1", &info, 40), expected, "weekly {weekly_left}");
    }
}

#[test]
fn activity_dot_states_cover_starting_resetting_and_precedence() {
    let mut info = info("a");
    info.activity = Some(Activity::Busy);
    for (starting, color, prefix) in [
        (true, "\x1b[38;5;221m", " a │ ● starting "),
        (false, "\x1b[38;5;209m", " a │ ● resetting "),
    ] {
        info.starting = starting;
        let rendered = bar_bytes("s1", &info, 40);
        assert!(String::from_utf8_lossy(&rendered).contains(color));
        assert!(visible(&rendered).starts_with(prefix));
    }

    info.activity = Some(Activity::Waiting);
    let waiting = bar_bytes("s1", &info, 40);
    assert!(String::from_utf8_lossy(&waiting).contains("\x1b[38;5;141m"));
    assert_eq!(
        visible(&waiting),
        format!(" a │ ● waiting {}", " ".repeat(24))
    );
}
