use super::*;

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
fn team_line_fits_members_beside_one_and_two_digit_overflow_counts() {
    let all = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l"]
        .map(|id| team_member(id, id, Some(Activity::Idle), false));
    for (count, suffix, keep_b) in [(11, " +9 ", true), (12, " +11 ", false)] {
        let line = status::render_team_line("a", "dev", &all[..count], 27);
        assert!(
            String::from_utf8_lossy(&line.bytes).contains(suffix),
            "count {count}: expected {suffix:?}"
        );
        let has_session = |id: &str| {
            line.regions
                .iter()
                .any(|region| region.target == status::TeamTarget::Session(id.into()))
        };
        assert!(has_session("a"), "count {count}: missing region for a");
        assert_eq!(has_session("b"), keep_b, "count {count}: region for b");
    }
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
