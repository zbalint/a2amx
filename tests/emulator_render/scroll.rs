use a2amx::emulator::{Emulator, Screen, Scroll};

use super::{SIZE, assert_same_screen};

fn row_text(screen: &Screen, row: u16) -> String {
    (0..screen.size.cols)
        .map(|col| screen.cell(row, col).ch)
        .collect()
}

#[test]
fn no_change_and_scrolled_viewport_pause_incremental_updates() {
    let mut emulator = Emulator::new(SIZE);
    let mut mirror = Emulator::new(SIZE);
    emulator.feed(b"one\r\ntwo\r\nthree\r\nfour\r\nfive\r\nsix");
    mirror.feed(&emulator.render_full());
    assert!(emulator.render_update().is_empty());

    emulator.scroll(Scroll::PageUp);
    assert!(emulator.is_scrolled());
    emulator.feed(b"\r\nfour");
    assert!(emulator.render_update().is_empty());

    emulator.scroll(Scroll::Bottom);
    assert!(!emulator.is_scrolled());
    mirror.feed(&emulator.render_update());
    assert_same_screen(&emulator, &mirror);
}

#[test]
fn page_up_reveals_literal_history_and_bottom_restores_live_rows() {
    let mut emulator = Emulator::new(SIZE);
    emulator.feed(
        b"row-00\r\nrow-01\r\nrow-02\r\nrow-03\r\nrow-04\r\nrow-05\r\nrow-06\r\nrow-07\r\nrow-08\r\nrow-09\r\nrow-10\r\nrow-11\r\nrow-12\r\nrow-13\r\nrow-14\r\nrow-15\r\nrow-16\r\nrow-17\r\nrow-18\r\nrow-19\r\nrow-20\r\nrow-21\r\nrow-22\r\nrow-23\r\nrow-24\r\nrow-25\r\nrow-26\r\nrow-27\r\nrow-28\r\nrow-29",
    );
    emulator.render_full();

    emulator.scroll(Scroll::PageUp);
    let history = emulator.screen();
    assert!(emulator.is_scrolled());
    assert!(!history.cursor.visible);
    let expected_history = [
        "row-20              ",
        "row-21              ",
        "row-22              ",
        "row-23              ",
        "row-24              ",
    ];
    for (row, expected) in expected_history.iter().enumerate() {
        assert_eq!(row_text(&history, row as u16), *expected);
    }

    emulator.scroll(Scroll::Bottom);
    let live = emulator.screen();
    assert!(!emulator.is_scrolled());
    let expected_live = [
        "row-25              ",
        "row-26              ",
        "row-27              ",
        "row-28              ",
        "row-29              ",
    ];
    for (row, expected) in expected_live.iter().enumerate() {
        assert_eq!(row_text(&live, row as u16), *expected);
    }
}

#[test]
fn scroll_variants_obey_history_and_live_boundaries() {
    let mut emulator = Emulator::new(SIZE);
    emulator.feed(b"row-00\r\nrow-01\r\nrow-02\r\nrow-03\r\nrow-04\r\nrow-05\r\nrow-06\r\nrow-07\r\nrow-08\r\nrow-09");
    emulator.render_full();

    for scroll in [Scroll::LineDown, Scroll::PageDown, Scroll::Bottom] {
        emulator.scroll(scroll);
        assert!(!emulator.is_scrolled());
        assert!(emulator.render_update().is_empty());
    }

    emulator.scroll(Scroll::Top);
    assert!(emulator.is_scrolled());
    emulator.render_full();
    for scroll in [Scroll::Top, Scroll::LineUp, Scroll::PageUp] {
        emulator.scroll(scroll);
        assert!(emulator.is_scrolled());
        assert!(emulator.render_update().is_empty());
    }

    emulator.scroll(Scroll::LineDown);
    assert!(emulator.is_scrolled());
    assert!(emulator.render_update().is_empty());
    emulator.scroll(Scroll::PageDown);
    assert!(!emulator.is_scrolled());
    assert!(!emulator.render_update().is_empty());
    emulator.scroll(Scroll::Bottom);
    assert!(emulator.render_update().is_empty());
}
