use super::*;

#[test]
fn claude_readiness_accepts_idle_and_mid_turn_composers() {
    let f1 = f1_bytes();
    assert!(harness::ready(Harness::Claude, &screen_from(&f1), false));

    let f2 = "\x1b[2J\x1b[?2004h\x1b[1;1H✢ Spinning… (4s)\x1b[2;1H".to_owned()
        + &"─".repeat(40)
        + "\x1b[3;1H❯ Press up to edit queued messages\x1b[4;1H"
        + &"─".repeat(40)
        + "\x1b[3;3H\x1b[?25h";
    assert!(claude_ready(&f2));
}

#[test]
fn claude_readiness_accepts_the_non_breaking_space_after_the_glyph() {
    // Claude Code 2.1.286 draws its composer as the glyph plus U+00A0, not a plain space.
    let rules = "─".repeat(40);
    let bytes = format!(
        "\x1b[2J\x1b[?2004h\x1b[2;1H{rules}\x1b[3;1H❯\u{a0}\x1b[4;1H{rules}\x1b[3;3H\x1b[?25h"
    )
    .into_bytes();
    assert!(harness::ready(Harness::Claude, &screen_from(&bytes), false));
}

#[test]
fn claude_readiness_rejects_each_non_ready_fixture() {
    let f1 = f1_bytes();

    let f5 = "\x1b[2J\x1b[?2004h\x1b[2;1H".to_owned()
        + &"─".repeat(40)
        + "\x1b[3;1H❯ \x1b[3;3H\x1b[?25h";
    assert!(!claude_ready(&f5));

    let f6 = "\x1b[2J\x1b[?2004h\x1b[2;1H".to_owned()
        + &"─".repeat(40)
        + "\x1b[3;1H ❯ \x1b[4;1H"
        + &"─".repeat(40)
        + "\x1b[3;3H\x1b[?25h";
    assert!(!claude_ready(&f6));

    let mut f7 = f1.clone();
    f7.extend_from_slice(b"\x1b[?2004l");
    assert!(!harness::ready(Harness::Claude, &screen_from(&f7), false));

    let f8 = String::from_utf8([f1.as_slice(), b"\x1b[8;1HEnter to confirm"].concat())
        .expect("ASCII suffix");
    let mut f8 = f8.into_bytes();
    f8.extend_from_slice(b"\x1b[3;3H\x1b[?25h");
    assert!(!harness::ready(Harness::Claude, &screen_from(&f8), false));

    assert!(!harness::ready(Harness::Claude, &screen_from(&f1), true));

    let f3 = "\x1b[2J\x1b[?2004h\x1b[1;1H".to_owned()
        + &"─".repeat(40)
        + "\x1b[2;2HAccessing workspace:\x1b[6;2H❯ No, exit\x1b[7;4HYes, I trust this folder\x1b[9;2HEnter to confirm · Esc to cancel\x1b[?25l";
    assert!(!claude_ready(&f3));
}

#[test]
fn claude_readiness_rejects_a_hidden_nonempty_composer() {
    let rules = "─".repeat(40);
    let typed =
        format!("\x1b[2J\x1b[?2004h\x1b[2;1H{rules}\x1b[3;1H❯ x\x1b[4;1H{rules}\x1b[3;3H\x1b[?25l");
    assert!(!claude_ready(&typed));
}

#[test]
fn claude_readiness_rejects_a_hidden_cursor_outside_the_composer_start() {
    let rules = "─".repeat(40);
    let cursor_after_start =
        format!("\x1b[2J\x1b[?2004h\x1b[2;1H{rules}\x1b[3;1H❯ \x1b[4;1H{rules}\x1b[3;5H\x1b[?25l");
    assert!(!claude_ready(&cursor_after_start));
}

#[test]
fn claude_readiness_rejects_a_hidden_empty_composer_with_guard_failures() {
    let rules = "─".repeat(40);
    let empty =
        format!("\x1b[2J\x1b[?2004h\x1b[2;1H{rules}\x1b[3;1H❯ \x1b[4;1H{rules}\x1b[3;3H\x1b[?25l");
    let empty_screen = screen_from(empty.as_bytes());
    assert!(!harness::ready(Harness::Claude, &empty_screen, true));

    let dialog = format!("{empty}\x1b[8;1HEnter to confirm\x1b[3;3H");
    assert!(!claude_ready(&dialog));

    let paste_off = format!("{empty}\x1b[?2004l");
    assert!(!claude_ready(&paste_off));
}

#[test]
fn claude_readiness_rejects_markerless_menu_row() {
    let rules = "─".repeat(40);
    let menu = format!(
        "\x1b[2J\x1b[?2004h\x1b[2;1H{rules}\x1b[3;1H❯ 1. Yes\x1b[4;1H{rules}\x1b[3;3H\x1b[?25l"
    );
    assert!(!claude_ready(&menu));
}

#[test]
fn claude_readiness_rejects_mcp_row_with_glyph_at_column_two() {
    let rules = "─".repeat(40);
    let mcp = format!(
        "\x1b[2J\x1b[?2004h\x1b[2;1H{rules}\x1b[3;1H  ❯ view\x1b[4;1H{rules}\x1b[3;3H\x1b[?25l"
    );
    assert!(!claude_ready(&mcp));
}

#[test]
fn claude_readiness_rejects_a_slash_picker_row() {
    let rules = "─".repeat(40);
    let picker =
        format!("\x1b[2J\x1b[?2004h\x1b[2;1H{rules}\x1b[3;1H❯ /\x1b[4;1H{rules}\x1b[3;4H\x1b[?25l");
    assert!(!claude_ready(&picker));
}

#[test]
fn claude_readiness_rejects_text_in_the_last_column() {
    let rules = "─".repeat(40);
    let edge_text = format!(
        "\x1b[2J\x1b[?2004h\x1b[2;1H{rules}\x1b[3;1H❯ \x1b[4;1H{rules}\x1b[3;40Hx\x1b[3;3H\x1b[?25l"
    );
    assert!(!claude_ready(&edge_text));
}

#[test]
fn claude_readiness_rejects_a_plain_suggestion_without_an_inverse_cursor() {
    let rules = "─".repeat(40);
    let suggestion = format!(
        "\x1b[2J\x1b[?2004h\x1b[2;1H{rules}\x1b[3;1H❯\u{a0}c\x1b[2mheck\x1b[0m \x1b[2mmessage_status\x1b[0m\x1b[4;1H{rules}\x1b[3;3H\x1b[?25l"
    );
    assert!(!claude_ready(&suggestion));
}

#[test]
fn generic_readiness_only_uses_bracketed_paste_and_scroll_state() {
    let f1 = f1_bytes();
    assert!(harness::ready(Harness::Generic, &screen_from(&f1), false));

    let mut paste_off = f1.clone();
    paste_off.extend_from_slice(b"\x1b[?2004l");
    assert!(!harness::ready(
        Harness::Generic,
        &screen_from(&paste_off),
        false
    ));
    assert!(!harness::ready(Harness::Generic, &screen_from(&f1), true));
}

#[test]
fn claude_readiness_rejects_a_glyph_on_the_top_row() {
    let rules = "─".repeat(40);
    let top_row_zero = format!("\x1b[2J\x1b[?2004h\x1b[1;1H❯ \x1b[2;1H{rules}\x1b[1;3H\x1b[?25h");
    assert!(!claude_ready(&top_row_zero));
}

#[test]
fn claude_readiness_rejects_a_non_space_after_the_glyph() {
    let rules = "─".repeat(40);
    let non_space_after_glyph =
        format!("\x1b[2J\x1b[?2004h\x1b[2;1H{rules}\x1b[3;1H❯x\x1b[4;1H{rules}\x1b[3;3H\x1b[?25h");
    assert!(!claude_ready(&non_space_after_glyph));
}

#[test]
fn claude_readiness_rejects_a_dialog_marker_above_the_composer() {
    let rules = "─".repeat(40);
    let dialog_marker = format!(
        "\x1b[2J\x1b[?2004h\x1b[1;1HEnter to confirm\x1b[2;1H{rules}\x1b[3;1H❯ \x1b[4;1H{rules}\x1b[3;3H\x1b[?25h"
    );
    assert!(!claude_ready(&dialog_marker));
}
