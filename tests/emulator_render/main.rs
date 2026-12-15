//! Seam 1: incremental rendering, damage tracking, and terminal viewport behavior.

use a2amx::emulator::{Emulator, Size};

mod full_render;
mod mirror;
mod scroll;
mod update;

const SIZE: Size = Size { cols: 20, rows: 5 };

fn assert_same_screen(source: &Emulator, mirror: &Emulator) {
    let expected = source.screen();
    let actual = mirror.screen();
    assert_eq!(expected.size, actual.size);
    assert_eq!(expected.cells, actual.cells);
    assert_eq!(expected.cursor, actual.cursor);
    let mut expected_modes = expected.modes;
    let mut actual_modes = actual.modes;
    expected_modes.alt_screen = false;
    actual_modes.alt_screen = false;
    assert_eq!(expected_modes, actual_modes);
}

fn contains_escape(bytes: &[u8], escape: &[u8]) -> bool {
    bytes.windows(escape.len()).any(|window| window == escape)
}

fn assert_render_starts_with(render: &[u8], expected: &[u8]) {
    assert!(
        render.starts_with(expected),
        "rendered bytes: {:?}",
        String::from_utf8_lossy(render)
    );
}
