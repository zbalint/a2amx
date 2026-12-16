use super::*;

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
        assert_eq!(bar_bytes("s1", &info, cols), styled_bar(rule_len, body));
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
