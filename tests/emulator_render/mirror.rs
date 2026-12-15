use a2amx::emulator::{Attrs, Emulator, Modes, MouseMode, Size};

use super::{SIZE, assert_same_screen, contains_escape};

#[test]
fn incremental_render_mirrors_content_cursor_modes_and_buffer_switches() {
    let mut source = Emulator::new(SIZE);
    let mut mirror = Emulator::new(SIZE);

    mirror.feed(&source.render_full());
    assert_same_screen(&source, &mirror);

    for bytes in [
        b"hello".as_slice(),
        b"\x1b[31mred\x1b[0m".as_slice(),
        b"\x1b[3;7H".as_slice(),
        b"\x1b[2K".as_slice(),
        b"\x1b[2;4r\x1b[4;1Hscroll\r\n".as_slice(),
        b"\x1b[?1049halt\x1b[?2004h".as_slice(),
        b"\x1b[?1049l".as_slice(),
    ] {
        source.feed(bytes);
        mirror.feed(&source.render_update());
        assert_same_screen(&source, &mirror);
    }
}

#[test]
fn resize_requires_a_new_size_full_render() {
    let mut source = Emulator::new(SIZE);
    source.feed(b"before resize");
    source.render_full();
    let resized = Size { cols: 12, rows: 3 };
    source.resize(resized);

    let mut mirror = Emulator::new(resized);
    mirror.feed(&source.render_full());

    assert_same_screen(&source, &mirror);
}

#[test]
fn cursor_and_mode_only_transitions_are_rendered_without_screen_damage() {
    let mut source = Emulator::new(SIZE);
    let mut mirror = Emulator::new(SIZE);
    mirror.feed(&source.render_full());

    source.feed(b"\x1b[?25l\x1b[?2004h\x1b[?1h\x1b=\x1b[?1004h\x1b[?1002h\x1b[?1006h");
    let update = source.render_update();
    assert!(contains_escape(&update, b"\x1b[?25l"));
    assert!(contains_escape(&update, b"\x1b[?2004h"));
    assert!(contains_escape(&update, b"\x1b[?1006h"));
    assert!(!contains_escape(&update, b"\x1b[?1049"));
    mirror.feed(&update);
    assert_same_screen(&source, &mirror);
    assert_eq!(
        source.screen().modes,
        Modes {
            alt_screen: false,
            bracketed_paste: true,
            app_cursor: true,
            app_keypad: true,
            focus_reporting: true,
            mouse: MouseMode::Drag,
            mouse_sgr: true,
        }
    );
}

#[test]
fn mouse_mode_transitions_cover_click_motion_and_off() {
    let mut source = Emulator::new(SIZE);
    let mut mirror = Emulator::new(SIZE);
    mirror.feed(&source.render_full());

    for (bytes, expected, marker) in [
        (
            b"\x1b[?1000h".as_slice(),
            MouseMode::Click,
            b"\x1b[?1000h".as_slice(),
        ),
        (
            b"\x1b[?1003h".as_slice(),
            MouseMode::Motion,
            b"\x1b[?1003h".as_slice(),
        ),
        (
            b"\x1b[?1003l".as_slice(),
            MouseMode::Off,
            b"\x1b[?1003l".as_slice(),
        ),
    ] {
        source.feed(bytes);
        let update = source.render_update();
        assert!(contains_escape(&update, marker));
        mirror.feed(&update);
        assert_same_screen(&source, &mirror);
        assert_eq!(source.screen().modes.mouse, expected);
    }
}

#[test]
fn exact_cursor_cell_damage_survives_incremental_rendering() {
    let mut source = Emulator::new(SIZE);
    let mut mirror = Emulator::new(SIZE);
    mirror.feed(&source.render_full());

    source.feed(b"A");
    source.feed(b"\x1b[D");
    let write_update = source.render_update();
    mirror.feed(&write_update);
    assert_same_screen(&source, &mirror);

    source.feed(b"\x1b[1X");
    let erase_update = source.render_update();
    mirror.feed(&erase_update);
    assert_same_screen(&source, &mirror);

    source.feed(b"A");
    mirror.feed(&source.render_full());
    source.feed("\u{301}".as_bytes());
    let combining_update = source.render_update();
    assert!(contains_escape(&combining_update, "\u{301}".as_bytes()));
    mirror.feed(&combining_update);
    assert_same_screen(&source, &mirror);
}

#[test]
fn render_preserves_wide_and_combining_cells_and_drops_side_effects() {
    let mut source = Emulator::new(SIZE);
    source.feed("A\u{301}漢B".as_bytes());
    source.feed(b"\x1b]52;c;aGVsbG8=\x07\x1b]8;;https://example.invalid\x07");
    let full = source.render_full();

    assert!(contains_escape(&full, "\u{301}".as_bytes()));
    assert!(!contains_escape(&full, b"\x1b]52;"));
    assert!(!contains_escape(&full, b"\x1b]8;"));

    let mut mirror = Emulator::new(SIZE);
    mirror.feed(&full);
    assert_same_screen(&source, &mirror);
    assert!(source.screen().cell(0, 1).attrs.contains(Attrs::WIDE));
    assert!(
        source
            .screen()
            .cell(0, 2)
            .attrs
            .contains(Attrs::WIDE_SPACER)
    );
}

#[test]
fn every_underline_variant_maps_to_the_public_underline_bit() {
    let mut source = Emulator::new(SIZE);
    source.feed(b"\x1b[4mA\x1b[0m\x1b[4:2mB\x1b[0m\x1b[4:3mC\x1b[0m\x1b[4:4mD\x1b[0m\x1b[4:5mE");
    let screen = source.screen();
    for col in 0..5 {
        assert!(screen.cell(0, col).attrs.contains(Attrs::UNDERLINE));
    }

    let mut mirror = Emulator::new(SIZE);
    mirror.feed(&source.render_full());
    assert_same_screen(&source, &mirror);
}

#[test]
fn combining_updates_include_wide_bases_and_the_right_margin() {
    for input in ["漢", "\x1b[1;19H漢"] {
        let mut source = Emulator::new(SIZE);
        let mut mirror = Emulator::new(SIZE);
        source.feed(input.as_bytes());
        mirror.feed(&source.render_full());
        source.feed("\u{301}".as_bytes());
        let update = source.render_update();
        assert!(contains_escape(&update, "\u{301}".as_bytes()));
        mirror.feed(&update);
        assert_same_screen(&source, &mirror);
    }
}
