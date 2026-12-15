#[path = "common/status_layout.rs"]
mod status_layout_helpers;
use a2amx::harness::Harness;
use a2amx::status;
use a2amx::wire::{Activity, QuotaInfo, RemoteLease, RemoteStatus, StatusInfo, TeamMember};
use status_layout_helpers::{bar_text, full_remote_status, info, region, team_member, visible};

const PRE: &str = "\x1b7\x1b[23;1H\x1b[0m\x1b[2K\x1b[38;5;240m";
const BAR: &str = "\x1b[0m\x1b[24;1H\x1b[0m\x1b[38;5;252;48;5;236m";
const POST: &str = "\x1b[0m\x1b8";

fn styled_bar(rule_len: usize, body: &str) -> Vec<u8> {
    format!("{PRE}{}{BAR}{body}{POST}", "─".repeat(rule_len)).into_bytes()
}

#[test]
fn remote_status_renders_active_gateway_cell() {
    let status: StatusInfo = serde_json::from_value(serde_json::json!({
        "address": "agent-plan@host-a",
        "pending": 0,
        "remote": {"lease": "active", "gateway": true}
    }))
    .expect("remote status payload");
    let rendered = String::from_utf8(status::render(
        &status::StatusBar::new("agent-plan", Some(&status), 2),
        80,
        24,
    ))
    .expect("utf8 status");
    assert!(rendered.contains("\x1b[38;5;78m●"));
    assert!(rendered.contains("remote on "));
}

#[test]
fn remote_status_cells_have_locked_text_colors_and_priority() {
    for (lease, gateway, text, color) in [
        (
            RemoteLease::None,
            false,
            "remote: no lease",
            "\x1b[38;5;244m",
        ),
        (RemoteLease::Active, true, "remote on", "\x1b[38;5;78m"),
        (
            RemoteLease::Active,
            false,
            "remote: gateway off",
            "\x1b[38;5;209m",
        ),
        (
            RemoteLease::Ended,
            true,
            "remote: lease ended",
            "\x1b[38;5;203m",
        ),
    ] {
        let mut status = info("agent-plan@host-a");
        status.remote = Some(RemoteStatus { lease, gateway });
        let rendered = status::render(
            &status::StatusBar::new("agent-plan", Some(&status), 2),
            80,
            24,
        );
        let rendered = String::from_utf8(rendered).expect("utf8 status");
        assert!(rendered.contains(text), "{text}: {rendered:?}");
        assert!(rendered.contains(color), "{text}: {rendered:?}");
    }

    let status = full_remote_status("agent-plan@host-a");
    let rendered = bar_text("agent-plan", &status, 120);
    assert!(rendered.find("remote on").unwrap() < rendered.find("1 pending").unwrap());
    assert!(rendered.find("1 pending").unwrap() < rendered.find("HELD").unwrap());
    for cols in 2..=120 {
        let text = bar_text("agent-plan", &status, cols);
        assert!(
            text.chars().count() <= usize::from(cols - 1),
            "status overflows at {cols}: {text:?}"
        );
    }
}

#[test]
fn remote_status_shrinks_before_confined_after_hint_and_pending() {
    let status = full_remote_status("agent-plan@host-a");
    let full = bar_text("agent-plan", &status, 120);
    assert!(full.contains("remote on"));
    assert!(full.contains("[confined]"));

    assert!(
        (2..=120).any(|cols| !bar_text("agent-plan", &status, cols).contains("pending")),
        "pending is never dropped"
    );
    assert!(
        (2..=120).any(|cols| {
            let text = bar_text("agent-plan", &status, cols);
            !text.contains("· ^B r") && text.contains("remote on")
        }),
        "release hint is never dropped before remote on"
    );
    assert!(
        (2..=120).any(|cols| {
            let text = bar_text("agent-plan", &status, cols);
            !text.contains("remote on") && text.contains("[confined]")
        }),
        "remote on is never dropped before [confined]"
    );
}
#[test]
fn remote_status_exact_fit_drops_pending_at_width_minus_one() {
    let status = full_remote_status("a@h");

    let exact = bar_text("a@h", &status, 65);
    assert!(exact.contains("a@h"));
    assert!(exact.contains("[confined]"));
    assert!(exact.contains("remote on"));
    assert!(exact.contains("1 pending"));
    assert!(exact.contains("HELD human_draft"));
    assert!(exact.contains("· ^B r"));

    let minus_one = bar_text("a@h", &status, 64);
    assert!(minus_one.contains("[confined]"));
    assert!(minus_one.contains("remote on"));
    assert!(minus_one.contains("HELD human_draft"));
    assert!(minus_one.contains("· ^B r"));
    assert!(!minus_one.contains("1 pending"));
}

#[test]
fn remote_status_drops_pending_before_remote_cell() {
    let status = full_remote_status("a@h");

    let rendered = bar_text("a@h", &status, 64);
    assert!(rendered.contains("remote on"));
    assert!(!rendered.contains("1 pending"));
}

#[test]
fn confined_status_shows_dim_confined_tag() {
    let mut status = info("agent-plan@host-a");
    status.confined = true;
    let rendered = status::render(
        &status::StatusBar::new("agent-plan", Some(&status), 2),
        80,
        24,
    );
    let text = String::from_utf8(rendered).expect("utf8 status");
    assert!(text.contains("\x1b[2m[confined]\x1b[22m"));
}
#[test]
fn auto_confined_status_shows_mode_tag() {
    let mut status = info("agent-plan@host-a");
    status.confined = true;
    status.confine_auto = true;
    let rendered = status::render(
        &status::StatusBar::new("agent-plan", Some(&status), 2),
        80,
        24,
    );
    let text = String::from_utf8(rendered).expect("utf8 status");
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
fn held_status_hides_activity_and_drops_pending_before_the_release_hint() {
    let mut info = info("agent-plan@host-a");
    info.activity = Some(Activity::Working);
    info.harness = Some(Harness::Claude);
    info.pending = 2;
    info.quota = Some(QuotaInfo {
        five_hour_left: Some(92),
        weekly_left: Some(42),
        limit_reached: false,
    });
    info.hold = Some("human_draft".into());
    // E7-E9: activity is hidden while held; pending precedes the hint in removal order.
    for (cols, left, padding, right) in [
        (
            100,
            " agent-plan@host-a │ claude ",
            35,
            " 2 pending  HELD human_draft · ^B r ",
        ),
        (50, " agent-plan@host-a ", 5, " HELD human_draft · ^B r "),
        (40, " agent-plan@host-a ", 2, " HELD human_draft "),
    ] {
        assert_eq!(
            bar_text("s1", &info, cols),
            format!("{left}{}{right}", " ".repeat(padding))
        );
    }
}

#[test]
fn held_status_clips_the_name_without_empty_bold_spans() {
    let mut info = info("agent-plan@host-a");
    info.hold = Some("human_draft".into());
    // E10-E11 and B5: clipped name spans must not emit empty bold sequences.
    for (cols, visible_text, rule_len, body) in [
        (
            20,
            "  HELD human_draft ",
            19,
            " \x1b[0m\x1b[1;37;41m HELD human_draft ",
        ),
        (8, " HELD h", 7, "\x1b[0m\x1b[1;37;41m HELD h"),
    ] {
        assert_eq!(bar_text("s1", &info, cols), visible_text);
        assert_eq!(
            status::render(&status::StatusBar::new("s1", Some(&info), 2), cols, 24),
            styled_bar(rule_len, body)
        );
    }
}

#[test]
fn a_hold_that_r_does_not_release_gets_no_release_hint() {
    let mut info = info("agent-plan@host-a");
    info.hold = Some("channel_down".into());
    // E12: a future hold not released by r gets no hint.
    assert_eq!(
        bar_text("s1", &info, 60),
        format!(" agent-plan@host-a {} HELD channel_down ", " ".repeat(21))
    );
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
fn activity_dot_states_cover_starting_resetting_and_precedence() {
    let mut info = info("a");
    info.activity = Some(Activity::Busy);
    info.starting = true;
    let starting = status::render(&status::StatusBar::new("s1", Some(&info), 2), 40, 24);
    assert!(String::from_utf8_lossy(&starting).contains("\x1b[38;5;221m"));
    assert!(visible(&starting).starts_with(" a │ ● starting "));

    info.starting = false;
    let resetting = status::render(&status::StatusBar::new("s1", Some(&info), 2), 40, 24);
    assert!(String::from_utf8_lossy(&resetting).contains("\x1b[38;5;209m"));
    assert!(visible(&resetting).starts_with(" a │ ● resetting "));

    info.activity = Some(Activity::Waiting);
    let waiting = status::render(&status::StatusBar::new("s1", Some(&info), 2), 40, 24);
    assert!(String::from_utf8_lossy(&waiting).contains("\x1b[38;5;141m"));
    assert_eq!(
        visible(&waiting),
        format!(" a │ ● waiting {}", " ".repeat(24))
    );
}

#[test]
fn team_line_dot_states_cover_held_starting_exited_and_unknown() {
    let members = [
        TeamMember {
            held: true,
            starting: true,
            ..team_member("held", "held", Some(Activity::Working), false)
        },
        TeamMember {
            held: false,
            starting: true,
            ..team_member("starting", "starting", Some(Activity::Busy), false)
        },
        TeamMember {
            held: true,
            starting: true,
            ..team_member("exited", "exited", Some(Activity::Busy), true)
        },
        TeamMember {
            held: true,
            starting: true,
            ..team_member("unknown", "unknown", None, false)
        },
    ];
    let bytes = status::render_team_line("other", "dev", &members, 200).bytes;
    let text = String::from_utf8_lossy(&bytes);
    for (expected, label) in [
        ("\x1b[38;5;203m●\x1b[38;5;252m held", "held"),
        ("\x1b[38;5;221m●\x1b[38;5;252m starting", "starting"),
        ("\x1b[38;5;244m●\x1b[38;5;252m exited", "exited"),
        ("\x1b[38;5;244m●\x1b[38;5;252m unknown", "unknown"),
    ] {
        assert!(text.contains(expected), "{label}");
    }
}

#[test]
fn styled_bar_bytes_restore_cursor_and_foreground() {
    // B1-B3.
    assert_eq!(
        status::render(&status::StatusBar::new("s1", None, 2), 40, 24),
        styled_bar(39, &format!(" \x1b[1ms1\x1b[22m {}", " ".repeat(35)))
    );
    let mut info = info("a");
    info.activity = Some(Activity::Working);
    assert_eq!(
        status::render(&status::StatusBar::new("s1", Some(&info), 2), 40, 24),
        styled_bar(
            39,
            &format!(
                " \x1b[1ma\x1b[22m \x1b[38;5;240m│\x1b[38;5;252m \x1b[38;5;75m●\x1b[38;5;252m working {}",
                " ".repeat(24)
            )
        )
    );
    info.activity = None;
    info.hold = Some("channel_down".into());
    assert_eq!(
        status::render(&status::StatusBar::new("s1", Some(&info), 2), 40, 24),
        styled_bar(
            39,
            &format!(
                " \x1b[1ma\x1b[22m {}\x1b[0m\x1b[1;37;41m HELD channel_down ",
                " ".repeat(17)
            )
        )
    );
    // B4.
    info.hold = None;
    for (activity, color) in [(Activity::Idle, 78), (Activity::Busy, 209)] {
        info.activity = Some(activity);
        let rendered = status::render(&status::StatusBar::new("s1", Some(&info), 2), 40, 24);
        let bytes = String::from_utf8_lossy(&rendered);
        assert!(bytes.contains(&format!("\x1b[38;5;{color}m●\x1b[38;5;252m")));
    }
    info.activity = None;
    for (quota, span) in [
        (
            QuotaInfo {
                five_hour_left: Some(15),
                ..Default::default()
            },
            "\x1b[38;5;221m5h 15%\x1b[38;5;252m",
        ),
        (
            QuotaInfo {
                limit_reached: true,
                ..Default::default()
            },
            "\x1b[38;5;203mlimit\x1b[38;5;252m",
        ),
    ] {
        info.quota = Some(quota);
        let rendered = status::render(&status::StatusBar::new("s1", Some(&info), 2), 40, 24);
        let bytes = String::from_utf8_lossy(&rendered);
        assert!(bytes.contains(span));
    }
}

#[test]
fn release_hint_respects_prefix_range_and_each_releasable_reason() {
    let mut info = info("a");
    for reason in [
        "human_draft",
        "unsubmitted_envelope",
        "corrupted_submissions",
    ] {
        info.hold = Some(reason.into());
        for (prefix, letter) in [(1, 'A'), (26, 'Z')] {
            let text = visible(&status::render(
                &status::StatusBar::new("s1", Some(&info), prefix),
                80,
                24,
            ));
            assert!(text.ends_with(&format!(" HELD {reason} · ^{letter} r ")));
        }
        for prefix in [0, 27, 255] {
            let text = visible(&status::render(
                &status::StatusBar::new("s1", Some(&info), prefix),
                80,
                24,
            ));
            assert!(text.ends_with(&format!(" HELD {reason} ")));
            assert!(!text.contains('^'));
        }
    }
}

#[test]
fn partial_name_clipping_preserves_style_and_character_boundaries() {
    assert_eq!(
        status::render(&status::StatusBar::new("éabc", None, 2), 5, 24),
        styled_bar(4, " \x1b[1méab\x1b[22m")
    );
}

#[test]
fn daemon_text_controls_are_replaced_before_layout() {
    let mut info = info("a\x1bb");
    assert_eq!(
        status::render(&status::StatusBar::new("s1", Some(&info), 2), 40, 24),
        styled_bar(39, &format!(" \x1b[1ma?b\x1b[22m {}", " ".repeat(34)))
    );
    assert_eq!(
        status::render(&status::StatusBar::new("a\nb", None, 2), 6, 24),
        styled_bar(5, " \x1b[1ma?b\x1b[22m ")
    );
    info.address = "a".into();
    info.hold = Some("x\n".into());
    assert_eq!(
        status::render(&status::StatusBar::new("s1", Some(&info), 2), 10, 24),
        styled_bar(9, "\x1b[0m\x1b[1;37;41m HELD x? ")
    );
}

#[test]
fn tiny_terminals_do_not_draw_a_bar() {
    assert_eq!(
        status::render(&status::StatusBar::new("s1", None, 2), 40, 2),
        Vec::<u8>::new()
    );
    assert_eq!(
        status::render(&status::StatusBar::new("s1", None, 2), 1, 24),
        Vec::<u8>::new()
    );
    assert_eq!(
        status::render(&status::StatusBar::new("s1", None, 2), 0, 0),
        Vec::<u8>::new()
    );
}

#[test]
fn separator_reserves_a_row_only_above_three_rows() {
    assert_eq!(
        status::render(&status::StatusBar::new("s1", None, 2), 4, 4),
        "\x1b7\x1b[3;1H\x1b[0m\x1b[2K\x1b[38;5;240m───\x1b[0m\x1b[4;1H\x1b[0m\x1b[38;5;252;48;5;236m \x1b[1ms1\x1b[22m\x1b[0m\x1b8".as_bytes()
    );
    assert_eq!(
        status::render(&status::StatusBar::new("s1", None, 2), 4, 3),
        "\x1b7\x1b[3;1H\x1b[0m\x1b[38;5;252;48;5;236m \x1b[1ms1\x1b[22m\x1b[0m\x1b8".as_bytes()
    );
    assert_eq!(
        status::render(&status::StatusBar::new("s1", None, 2), 4, 2),
        Vec::<u8>::new()
    );
}

#[test]
fn team_rule_draws_clears_and_skips_narrow_terminals() {
    assert_eq!(
        status::render_team_rule(10, true),
        "\x1b7\x1b[2;1H\x1b[0m\x1b[2K\x1b[38;5;240m─────────\x1b[0m\x1b8".as_bytes()
    );
    assert_eq!(
        status::render_team_rule(10, false),
        b"\x1b7\x1b[2;1H\x1b[0m\x1b[2K\x1b8".to_vec()
    );
    assert!(status::render_team_rule(1, true).is_empty());
}

#[test]
fn team_line_matches_the_locked_worked_example() {
    let line = status::render_team_line(
        "a",
        "dev",
        &[
            team_member("a", "alpha", Some(Activity::Idle), false),
            team_member("b", "beta", Some(Activity::Working), false),
        ],
        40,
    );
    assert_eq!(
        line.bytes,
        [
            b"\x1b7\x1b[1;1H\x1b[0m\x1b[2K\x1b[38;5;252;48;5;236m team dev \x1b[38;5;240m\xe2\x94\x82\x1b[38;5;252m \x1b[38;5;78m\xe2\x97\x8f\x1b[38;5;252m \x1b[1malpha\x1b[22m  \x1b[38;5;75m\xe2\x97\x8f\x1b[38;5;252m beta  ".as_slice(),
            b"          ",
            b"\x1b[0m\x1b8",
        ]
        .concat()
    );
    assert_eq!(
        line.regions,
        vec![
            region(1, 12, status::TeamTarget::Picker),
            region(13, 21, status::TeamTarget::Session("a".into())),
            region(22, 29, status::TeamTarget::Session("b".into())),
        ]
    );
}

fn team_line_text(team: &str, name: &str) -> String {
    let line = status::render_team_line(
        "a",
        team,
        &[team_member("a", name, Some(Activity::Idle), false)],
        80,
    );
    String::from_utf8_lossy(&line.bytes).into_owned()
}

#[test]
fn team_line_truncates_names_and_preserves_current_member_on_overflow() {
    let members = [
        team_member("a", "alpha", Some(Activity::Idle), false),
        team_member("b", "beta", Some(Activity::Working), false),
        team_member("c", "gamma", Some(Activity::Busy), false),
    ];
    let truncated_text = team_line_text("a very long team name", "a very long member name");
    assert!(truncated_text.contains("team a very long tea…"));
    assert!(truncated_text.contains("a very long mem…"));
    let exact_text = team_line_text("dev", "1234567890123456");
    assert!(exact_text.contains("1234567890123456"));
    assert!(!exact_text.contains("1234567890123456…"));
    let seventeen_text = team_line_text("dev", "12345678901234567");
    assert!(seventeen_text.contains("123456789012345…"));
    assert!(!seventeen_text.contains("12345678901234567"));

    let overflow = status::render_team_line("b", "dev", &members, 30);
    assert!(
        overflow
            .regions
            .iter()
            .any(|region| region.target == status::TeamTarget::Session("b".into()))
    );
    assert!(
        overflow
            .regions
            .iter()
            .any(|region| region.target == status::TeamTarget::Picker)
    );
    assert!(String::from_utf8_lossy(&overflow.bytes).contains(" +2 "));
}

#[test]
fn team_line_clears_empty_members_and_rejects_narrow_columns() {
    assert_eq!(
        status::render_team_line("a", "dev", &[], 4).bytes,
        b"\x1b7\x1b[1;1H\x1b[0m\x1b[2K\x1b[38;5;252;48;5;236m   \x1b[0m\x1b8".to_vec()
    );
    assert!(
        status::render_team_line("a", "dev", &[], 1)
            .bytes
            .is_empty()
    );
}
