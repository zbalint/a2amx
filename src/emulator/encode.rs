//! Encodes cells, the cursor and mode changes as escape-sequence bytes for the snapshot serializer.
//! Names alacritty's cell and color types, which the semgrep rule allows in this file by name.

use alacritty_terminal::term::cell::{Cell as AlacrittyCell, Flags};
use alacritty_terminal::vte::ansi::{Color as AlacrittyColor, NamedColor};

use super::{Cursor, Modes, MouseMode};

pub(super) fn is_skipped_cell(cell: &AlacrittyCell) -> bool {
    cell.flags
        .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
}

fn has_default_colors(cell: &AlacrittyCell) -> bool {
    is_default_color(cell.fg) && is_default_color(cell.bg)
}

pub(super) fn is_default_blank(cell: &AlacrittyCell) -> bool {
    if cell.c != ' ' || !has_default_colors(cell) {
        return false;
    }
    let visible_flags = cell.flags.difference(Flags::WRAPLINE);
    visible_flags.is_empty() && cell.zerowidth().is_none_or(|chars| chars.is_empty())
}

fn is_default_color(color: AlacrittyColor) -> bool {
    matches!(
        color,
        AlacrittyColor::Named(NamedColor::Foreground | NamedColor::Background)
    )
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct CellStyle {
    attrs: Flags,
    fg: AlacrittyColor,
    bg: AlacrittyColor,
}

impl Default for CellStyle {
    fn default() -> Self {
        Self {
            attrs: Flags::empty(),
            fg: AlacrittyColor::Named(NamedColor::Foreground),
            bg: AlacrittyColor::Named(NamedColor::Background),
        }
    }
}

impl CellStyle {
    pub(super) fn from_cell(cell: &AlacrittyCell) -> Self {
        Self {
            attrs: cell.flags.intersection(
                Flags::BOLD
                    | Flags::DIM
                    | Flags::ITALIC
                    | Flags::ALL_UNDERLINES
                    | Flags::INVERSE
                    | Flags::HIDDEN
                    | Flags::STRIKEOUT,
            ),
            fg: cell.fg,
            bg: cell.bg,
        }
    }
}

pub(super) fn append_cell_glyph(render: &mut Vec<u8>, cell: &AlacrittyCell) {
    let mut encoded = [0; 4];
    render.extend_from_slice(cell.c.encode_utf8(&mut encoded).as_bytes());
    if let Some(zerowidth) = cell.zerowidth() {
        for character in zerowidth {
            render.extend_from_slice(character.encode_utf8(&mut encoded).as_bytes());
        }
    }
}

const STYLE_SGR_PARAMS: [(Flags, usize); 7] = [
    (Flags::BOLD, 1),
    (Flags::DIM, 2),
    (Flags::ITALIC, 3),
    (Flags::ALL_UNDERLINES, 4),
    (Flags::INVERSE, 7),
    (Flags::HIDDEN, 8),
    (Flags::STRIKEOUT, 9),
];

fn write_sgr_params(render: &mut Vec<u8>, params: &[usize]) {
    render.extend_from_slice(b"\x1b[");
    for (index, param) in params.iter().enumerate() {
        if index != 0 {
            render.push(b';');
        }
        push_decimal(render, *param);
    }
    render.push(b'm');
}

pub(super) fn append_cell_style(render: &mut Vec<u8>, style: CellStyle) {
    render.extend_from_slice(b"\x1b[0m");
    let mut params = [0usize; 20];
    let mut count = 0;
    let flags = style.attrs;
    for &(flag, param) in &STYLE_SGR_PARAMS {
        if flags.intersects(flag) {
            push_param(&mut params, &mut count, param);
        }
    }
    append_color_params(&mut params, &mut count, style.fg, true);
    append_color_params(&mut params, &mut count, style.bg, false);

    if count == 0 {
        return;
    }
    write_sgr_params(render, &params[..count]);
}

fn append_color_params(
    params: &mut [usize; 20],
    count: &mut usize,
    color: AlacrittyColor,
    foreground: bool,
) {
    let base = if foreground { 38 } else { 48 };
    match color {
        AlacrittyColor::Named(NamedColor::Foreground | NamedColor::Background) => {}
        AlacrittyColor::Named(named) if (named as usize) < 16 => {
            push_param(params, count, base);
            push_param(params, count, 5);
            push_param(params, count, named as usize);
        }
        AlacrittyColor::Named(_) => {}
        AlacrittyColor::Indexed(index) => {
            push_param(params, count, base);
            push_param(params, count, 5);
            push_param(params, count, usize::from(index));
        }
        AlacrittyColor::Spec(rgb) => {
            push_param(params, count, base);
            push_param(params, count, 2);
            push_param(params, count, usize::from(rgb.r));
            push_param(params, count, usize::from(rgb.g));
            push_param(params, count, usize::from(rgb.b));
        }
    }
}

fn push_param(params: &mut [usize; 20], count: &mut usize, value: usize) {
    if *count < params.len() {
        params[*count] = value;
        *count += 1;
    }
}

pub(super) fn append_cursor(render: &mut Vec<u8>, cursor: Cursor, origin: usize) {
    append_cursor_position(
        render,
        usize::from(cursor.row),
        usize::from(cursor.col),
        origin,
    );
    if cursor.visible {
        render.extend_from_slice(b"\x1b[?25h");
    } else {
        render.extend_from_slice(b"\x1b[?25l");
    }
}

pub(super) fn append_cursor_position(render: &mut Vec<u8>, row: usize, col: usize, origin: usize) {
    render.extend_from_slice(b"\x1b[");
    push_decimal(render, row + origin + 1);
    render.push(b';');
    push_decimal(render, col + 1);
    render.push(b'H');
}

fn append_keypad_mode(render: &mut Vec<u8>, previous: Modes, current: Modes, explicit: bool) {
    if !explicit && previous.app_keypad == current.app_keypad {
        return;
    }
    if current.app_keypad {
        render.extend_from_slice(b"\x1b=");
    } else {
        render.extend_from_slice(b"\x1b>");
    }
}

fn append_mouse_mode(render: &mut Vec<u8>, previous: Modes, current: Modes, explicit: bool) {
    if !explicit && previous.mouse == current.mouse {
        return;
    }
    if explicit {
        append_private_mode(render, 1000, false, true);
        append_private_mode(render, 1002, false, true);
        append_private_mode(render, 1003, false, true);
    } else if previous.mouse != MouseMode::Off {
        append_private_mode(render, mouse_mode_number(previous.mouse), false, true);
    }
    if current.mouse != MouseMode::Off {
        append_private_mode(render, mouse_mode_number(current.mouse), true, true);
    }
}

pub(super) fn append_mode_changes(
    render: &mut Vec<u8>,
    previous: Modes,
    current: Modes,
    explicit: bool,
) {
    append_private_mode(
        render,
        2004,
        current.bracketed_paste,
        explicit || previous.bracketed_paste != current.bracketed_paste,
    );
    append_private_mode(
        render,
        1,
        current.app_cursor,
        explicit || previous.app_cursor != current.app_cursor,
    );
    append_keypad_mode(render, previous, current, explicit);
    append_private_mode(
        render,
        1004,
        current.focus_reporting,
        explicit || previous.focus_reporting != current.focus_reporting,
    );
    append_mouse_mode(render, previous, current, explicit);
    append_private_mode(
        render,
        1006,
        current.mouse_sgr,
        explicit || previous.mouse_sgr != current.mouse_sgr,
    );
}

fn mouse_mode_number(mode: MouseMode) -> usize {
    match mode {
        MouseMode::Off => 1000,
        MouseMode::Click => 1000,
        MouseMode::Drag => 1002,
        MouseMode::Motion => 1003,
    }
}

fn append_private_mode(render: &mut Vec<u8>, mode: usize, enabled: bool, emit: bool) {
    if !emit {
        return;
    }
    render.extend_from_slice(b"\x1b[?");
    push_decimal(render, mode);
    render.push(if enabled { b'h' } else { b'l' });
}

fn push_decimal(render: &mut Vec<u8>, mut value: usize) {
    let mut digits = [0u8; 20];
    let mut index = digits.len();
    if value == 0 {
        render.push(b'0');
        return;
    }
    while value != 0 {
        index -= 1;
        digits[index] = b'0' + (value % 10) as u8;
        value /= 10;
    }
    render.extend_from_slice(&digits[index..]);
}
