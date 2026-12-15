use a2amx::emulator::{Emulator, Size};

use super::{SIZE, assert_render_starts_with, contains_escape};

/// Full render restates every mode off when the emulator is in default modes.
const DEFAULT_MODES_RESET: &str =
    "\x1b[?2004l\x1b[?1l\x1b>\x1b[?1004l\x1b[?1000l\x1b[?1002l\x1b[?1003l\x1b[?1006l";

fn assert_contains_escape(bytes: &[u8], escape: &[u8]) {
    assert!(
        contains_escape(bytes, escape),
        "rendered bytes: {:?}",
        String::from_utf8_lossy(bytes)
    );
}

#[test]
fn default_origin_full_render_preserves_original_bytes() {
    let mut emulator = Emulator::new(Size { cols: 3, rows: 2 });
    emulator.feed(b"AB");
    let render = emulator.render_full();
    assert_render_starts_with(
        &render,
        b"\x1b[2J\x1b[H\x1b[1;1H\x1b[0mAB\x1b[0m\x1b[K\x1b[2;1H\x1b[0m\x1b[0m\x1b[K\x1b[1;3H\x1b[?25h",
    );
}

#[test]
fn shifted_origin_full_render_positions_every_row() {
    let mut emulator = Emulator::new(Size { cols: 3, rows: 2 });
    emulator.set_row_origin(1);
    emulator.feed(b"AB");
    let render = emulator.render_full();
    assert_render_starts_with(
        &render,
        b"\x1b[2;1H\x1b[J\x1b[2;1H\x1b[0mAB\x1b[0m\x1b[K\x1b[3;1H\x1b[0m\x1b[0m\x1b[K\x1b[2;3H\x1b[?25h",
    );
}

#[test]
fn full_render_never_switches_the_client_alternate_screen() {
    let mut emulator = Emulator::new(SIZE);
    emulator.feed(b"main\x1b[?1049halt");

    let render = emulator.render_full();

    assert!(!contains_escape(&render, b"\x1b[?1049h"));
    assert!(!contains_escape(&render, b"\x1b[?1049l"));
}

#[test]
fn full_render_preserves_the_last_column_without_erasing_it() {
    let mut emulator = Emulator::new(Size { cols: 10, rows: 3 });
    emulator.feed(b"abcdefghij");

    let render = emulator.render_full();

    assert_contains_escape(&render, b"\x1b[1;1H\x1b[0mabcdefghij\x1b[0m\x1b[2;1H");
}

#[test]
fn full_render_keeps_clearing_after_a_short_row() {
    let mut emulator = Emulator::new(Size { cols: 10, rows: 3 });
    emulator.feed(b"abcdefghi");

    let render = emulator.render_full();

    assert_contains_escape(&render, b"\x1b[1;1H\x1b[0mabcdefghi\x1b[0m\x1b[K");
}

#[test]
fn full_render_preserves_the_last_column_after_a_wide_glyph() {
    let mut emulator = Emulator::new(Size { cols: 10, rows: 3 });
    emulator.feed("abcdefgh漢".as_bytes());

    let render = emulator.render_full();

    assert_contains_escape(
        &render,
        "\x1b[1;1H\x1b[0mabcdefgh漢\x1b[0m\x1b[2;1H".as_bytes(),
    );
}

#[test]
fn style_back_to_default_emits_only_the_reset_and_a_background_space_is_kept() {
    let mut back_to_default = Emulator::new(Size { cols: 4, rows: 1 });
    back_to_default.feed(b"\x1b[1mb\x1b[0mc");
    assert_render_starts_with(
        &back_to_default.render_full(),
        b"\x1b[2J\x1b[H\x1b[1;1H\x1b[0m\x1b[0m\x1b[1mb\x1b[0mc\x1b[0m\x1b[K\x1b[1;3H\x1b[?25h",
    );

    let mut background_space = Emulator::new(Size { cols: 3, rows: 1 });
    background_space.feed(b"A\x1b[41m ");
    assert_render_starts_with(
        &background_space.render_full(),
        b"\x1b[2J\x1b[H\x1b[1;1H\x1b[0mA\x1b[0m\x1b[48;5;1m \x1b[0m\x1b[K\x1b[1;3H\x1b[?25h",
    );
}

#[test]
fn full_render_of_a_wide_glyph_row_emits_exact_bytes() {
    let mut emu = Emulator::new(Size { cols: 4, rows: 2 });
    emu.feed("漢x".as_bytes());
    assert_eq!(
        emu.render_full(),
        format!(
            "\x1b[2J\x1b[H\
             \x1b[1;1H\x1b[0m漢x\x1b[0m\x1b[K\
             \x1b[2;1H\x1b[0m\x1b[0m\x1b[K\
             \x1b[1;4H\x1b[?25h\
             {DEFAULT_MODES_RESET}"
        )
        .as_bytes()
    );
}

#[test]
fn full_render_of_a_row_ending_in_a_wide_glyph_omits_the_clear_to_end_of_line() {
    let mut wide_end = Emulator::new(Size { cols: 4, rows: 1 });
    wide_end.feed("ab漢".as_bytes());
    assert_eq!(
        wide_end.render_full(),
        format!(
            "\x1b[2J\x1b[H\
             \x1b[1;1H\x1b[0mab漢\x1b[0m\
             \x1b[1;3H\x1b[?25h\
             {DEFAULT_MODES_RESET}"
        )
        .as_bytes()
    );
}

#[test]
fn full_render_resets_before_a_style_change_inside_a_row() {
    let mut mid_style = Emulator::new(Size { cols: 4, rows: 1 });
    mid_style.feed(b"a\x1b[1mb");
    assert_render_starts_with(
        &mid_style.render_full(),
        b"\x1b[2J\x1b[H\x1b[1;1H\x1b[0ma\x1b[0m\x1b[1mb\x1b[0m\x1b[K\x1b[1;3H\x1b[?25h",
    );
}
