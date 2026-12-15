use a2amx::emulator::{Emulator, Size};

use super::{SIZE, assert_render_starts_with, assert_same_screen};

#[test]
fn default_origin_incremental_render_literal() {
    let mut emulator = Emulator::new(Size { cols: 4, rows: 2 });
    emulator.feed(b"AB");
    emulator.render_full();
    emulator.feed(b"C");
    assert_eq!(
        emulator.render_update(),
        b"\x1b[1;1H\x1b[0mABC\x1b[0m\x1b[K\x1b[1;4H\x1b[?25h"
    );
}

#[test]
fn first_update_preserves_shifted_origin() {
    let mut emulator = Emulator::new(Size { cols: 3, rows: 2 });
    emulator.set_row_origin(1);
    emulator.feed(b"AB");
    let render = emulator.render_update();
    assert_render_starts_with(
        &render,
        b"\x1b[2;1H\x1b[J\x1b[2;1H\x1b[0mAB\x1b[0m\x1b[K\x1b[3;1H\x1b[0m\x1b[0m\x1b[K\x1b[2;3H\x1b[?25h",
    );
}

#[test]
fn shifted_origin_incremental_render_and_snapshot() {
    let mut emulator = Emulator::new(Size { cols: 4, rows: 2 });
    emulator.set_row_origin(1);
    emulator.feed(b"AB");
    emulator.render_full();
    emulator.feed(b"C");
    assert_eq!(
        emulator.render_update(),
        b"\x1b[2;1H\x1b[0mABC\x1b[0m\x1b[K\x1b[2;4H\x1b[?25h"
    );
    let mut mirror = Emulator::new(Size { cols: 4, rows: 2 });
    mirror.feed(&emulator.snapshot());
    assert_same_screen(&emulator, &mirror);
}

#[test]
fn snapshot_does_not_consume_damage() {
    let mut emulator = Emulator::new(SIZE);
    emulator.render_full();
    emulator.feed(b"changed");
    let _snapshot = emulator.snapshot();
    assert!(!emulator.render_update().is_empty());
}

#[test]
fn combining_mark_on_the_cell_under_a_stationary_cursor_is_rendered() {
    let mut source = Emulator::new(SIZE);
    let _ = source.render_full();
    source.feed(b"A");
    source.feed(b"\x1b[D");
    let _ = source.render_update();
    let _ = source.render_update();
    source.feed("\u{301}".as_bytes());
    assert_eq!(
        source.render_update(),
        "\x1b[1;1H\x1b[0mA\u{301}\x1b[0m\x1b[K\x1b[1;1H\x1b[?25h".as_bytes()
    );
}

#[test]
fn unsupported_query_and_title_side_effects_are_ignored() {
    let mut emulator = Emulator::new(SIZE);
    assert_eq!(emulator.feed(b"\x1b]10;?\x07\x1b]11;?\x07"), b"");
    assert_eq!(emulator.feed(b"\x1b[14t\x1b[16t\x1b]52;c;?\x07"), b"");
    assert_eq!(emulator.feed(b"\x1b[18t"), b"\x1b[8;5;20t");
    assert_eq!(emulator.feed(b"\x1b]0;hidden title\x07\x07"), b"");
    assert_eq!(emulator.screen().cell(0, 0).ch, ' ');
}

#[test]
fn each_sgr_attribute_and_color_update_emits_its_literal_sequence() {
    for (seq, sgr) in [
        (b"\x1b[1mA".as_slice(), "\x1b[1m"),
        (b"\x1b[2mA".as_slice(), "\x1b[2m"),
        (b"\x1b[3mA".as_slice(), "\x1b[3m"),
        (b"\x1b[4mA".as_slice(), "\x1b[4m"),
        (b"\x1b[7mA".as_slice(), "\x1b[7m"),
        (b"\x1b[8mA".as_slice(), "\x1b[8m"),
        (b"\x1b[9mA".as_slice(), "\x1b[9m"),
        (b"\x1b[1;2;3;4;7;8;9mA".as_slice(), "\x1b[1;2;3;4;7;8;9m"),
        (b"\x1b[31;42mA".as_slice(), "\x1b[38;5;1;48;5;2m"),
        (b"\x1b[91;102mA".as_slice(), "\x1b[38;5;9;48;5;10m"),
        (b"\x1b[38;5;200mA".as_slice(), "\x1b[38;5;200m"),
        (
            b"\x1b[38;2;1;2;3;48;2;4;5;6mA".as_slice(),
            "\x1b[38;2;1;2;3;48;2;4;5;6m",
        ),
    ] {
        let mut style_emu = Emulator::new(Size { cols: 4, rows: 1 });
        style_emu.render_full();
        style_emu.feed(seq);
        let expected = format!("\x1b[1;1H\x1b[0m\x1b[0m{sgr}A\x1b[0m\x1b[K");
        assert!(
            style_emu.render_update().starts_with(expected.as_bytes()),
            "seq {seq:?}"
        );
    }
}

#[test]
fn each_mode_change_alone_updates_with_the_cursor_home_and_that_one_sequence() {
    for (seq, expected) in [
        (
            b"\x1b[?2004h".as_slice(),
            b"\x1b[1;1H\x1b[?25h\x1b[?2004h".as_slice(),
        ),
        (
            b"\x1b[?1h".as_slice(),
            b"\x1b[1;1H\x1b[?25h\x1b[?1h".as_slice(),
        ),
        (b"\x1b=".as_slice(), b"\x1b[1;1H\x1b[?25h\x1b=".as_slice()),
        (
            b"\x1b[?1004h".as_slice(),
            b"\x1b[1;1H\x1b[?25h\x1b[?1004h".as_slice(),
        ),
        (
            b"\x1b[?1006h".as_slice(),
            b"\x1b[1;1H\x1b[?25h\x1b[?1006h".as_slice(),
        ),
        (
            b"\x1b[?1000h".as_slice(),
            b"\x1b[1;1H\x1b[?25h\x1b[?1000h".as_slice(),
        ),
        (
            b"\x1b[?1002h".as_slice(),
            b"\x1b[1;1H\x1b[?25h\x1b[?1002h".as_slice(),
        ),
        (
            b"\x1b[?1003h".as_slice(),
            b"\x1b[1;1H\x1b[?25h\x1b[?1003h".as_slice(),
        ),
    ] {
        let mut emu = Emulator::new(Size { cols: 4, rows: 2 });
        emu.render_full();
        emu.feed(seq);
        assert_eq!(emu.render_update(), expected, "seq {seq:?}");
    }
}

#[test]
fn application_keypad_mode_toggles_on_and_off_with_its_own_sequence() {
    let mut emu = Emulator::new(Size { cols: 4, rows: 2 });
    emu.render_full();
    emu.feed(b"\x1b=");
    assert_eq!(emu.render_update(), b"\x1b[1;1H\x1b[?25h\x1b=");
    emu.feed(b"\x1b>");
    assert_eq!(emu.render_update(), b"\x1b[1;1H\x1b[?25h\x1b>");
}

#[test]
fn mouse_mode_changes_switch_off_the_previous_mode_and_a_full_render_restates_the_current_one() {
    let mut emu = Emulator::new(Size { cols: 4, rows: 2 });
    emu.render_full();
    emu.feed(b"\x1b[?1000h");
    assert_eq!(emu.render_update(), b"\x1b[1;1H\x1b[?25h\x1b[?1000h");
    emu.feed(b"\x1b[?1002h");
    assert_eq!(
        emu.render_update(),
        b"\x1b[1;1H\x1b[?25h\x1b[?1000l\x1b[?1002h"
    );
    assert_eq!(
        emu.render_full(),
        concat!(
            "\x1b[2J\x1b[H",
            "\x1b[1;1H\x1b[0m\x1b[0m\x1b[K",
            "\x1b[2;1H\x1b[0m\x1b[0m\x1b[K",
            "\x1b[1;1H\x1b[?25h",
            "\x1b[?2004l\x1b[?1l\x1b>\x1b[?1004l\x1b[?1000l\x1b[?1002l\x1b[?1003l\x1b[?1002h\x1b[?1006l",
        )
        .as_bytes()
    );
    emu.feed(b"\x1b[?1003h");
    assert_eq!(
        emu.render_update(),
        b"\x1b[1;1H\x1b[?25h\x1b[?1002l\x1b[?1003h"
    );
    emu.feed(b"\x1b[?1003l");
    assert_eq!(emu.render_update(), b"\x1b[1;1H\x1b[?25h\x1b[?1003l");
    assert_eq!(emu.render_update(), b"");
}

#[test]
fn writing_a_cell_and_stepping_back_updates_the_row_and_the_cursor() {
    let mut emu = Emulator::new(Size { cols: 4, rows: 2 });
    emu.render_full();
    emu.feed(b"A\x1b[D");
    assert_eq!(
        emu.render_update(),
        b"\x1b[1;1H\x1b[0mA\x1b[0m\x1b[K\x1b[1;1H\x1b[?25h"
    );
}

#[test]
fn erasing_the_cell_under_the_cursor_updates_a_blank_row() {
    let mut emu = Emulator::new(Size { cols: 4, rows: 2 });
    emu.render_full();
    emu.feed(b"A\x1b[D");
    let _ = emu.render_update();
    emu.feed(b"\x1b[1X");
    assert_eq!(
        emu.render_update(),
        b"\x1b[1;1H\x1b[0m\x1b[0m\x1b[K\x1b[1;1H\x1b[?25h"
    );
}

#[test]
fn a_combining_mark_updates_its_base_cell_and_puts_the_cursor_after_it() {
    let mut emu = Emulator::new(Size { cols: 4, rows: 2 });
    emu.render_full();
    emu.feed(b"A");
    emu.render_full();
    emu.feed("\u{301}".as_bytes());
    assert_eq!(
        emu.render_update(),
        "\x1b[1;1H\x1b[0mA\u{301}\x1b[0m\x1b[K\x1b[1;2H\x1b[?25h".as_bytes()
    );
}

#[test]
fn a_combining_mark_on_a_wide_glyph_puts_the_cursor_after_the_glyph() {
    let mut wide_combine = Emulator::new(Size { cols: 4, rows: 1 });
    wide_combine.feed("漢".as_bytes());
    wide_combine.render_full();
    wide_combine.feed("\u{301}".as_bytes());
    assert_eq!(
        wide_combine.render_update(),
        "\x1b[1;1H\x1b[0m漢\u{301}\x1b[0m\x1b[K\x1b[1;3H\x1b[?25h".as_bytes()
    );
}

#[test]
fn moving_the_cursor_re_renders_the_row_it_left_and_the_row_it_enters() {
    let mut emu = Emulator::new(Size { cols: 4, rows: 2 });
    emu.render_full();
    emu.feed(b"A");
    emu.render_full();
    emu.feed("\u{301}".as_bytes());
    let _ = emu.render_update();
    emu.feed(b"\x1b[2;3H");
    assert_eq!(
        emu.render_update(),
        "\x1b[1;1H\x1b[0mA\u{301}\x1b[0m\x1b[K\x1b[2;1H\x1b[0m\x1b[0m\x1b[K\x1b[2;3H\x1b[?25h"
            .as_bytes()
    );
}
