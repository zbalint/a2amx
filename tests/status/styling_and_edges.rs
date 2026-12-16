use super::*;

#[test]
fn a_bar_with_no_info_is_the_bold_name_and_padding() {
    assert_eq!(
        status::render(&status::StatusBar::new("s1", None, 2), 40, 24),
        styled_bar(39, &format!(" \x1b[1ms1\x1b[22m {}", " ".repeat(35)))
    );
}

#[test]
fn a_working_session_and_a_held_one_are_exact_bytes() {
    let mut info = info("a");
    info.activity = Some(Activity::Working);
    assert_eq!(
        bar_bytes("s1", &info, 40),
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
        bar_bytes("s1", &info, 40),
        styled_bar(
            39,
            &format!(
                " \x1b[1ma\x1b[22m {}\x1b[0m\x1b[1;37;41m HELD channel_down ",
                " ".repeat(17)
            )
        )
    );
}

#[test]
fn activity_dot_and_quota_spans_restore_the_foreground() {
    let mut info = info("a");
    for (activity, color) in [(Activity::Idle, 78), (Activity::Busy, 209)] {
        info.activity = Some(activity);
        let rendered = bar_bytes("s1", &info, 40);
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
        let rendered = bar_bytes("s1", &info, 40);
        let bytes = String::from_utf8_lossy(&rendered);
        assert!(bytes.contains(span));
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
        bar_bytes("s1", &info, 40),
        styled_bar(39, &format!(" \x1b[1ma?b\x1b[22m {}", " ".repeat(34)))
    );
    assert_eq!(
        status::render(&status::StatusBar::new("a\nb", None, 2), 6, 24),
        styled_bar(5, " \x1b[1ma?b\x1b[22m ")
    );
    info.address = "a".into();
    info.hold = Some("x\n".into());
    assert_eq!(
        bar_bytes("s1", &info, 10),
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
