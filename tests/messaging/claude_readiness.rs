use super::*;

mod composer_empty;
mod paste_view;
mod ready;

fn screen_from(bytes: &[u8]) -> a2amx::emulator::Screen {
    let mut emulator = Emulator::new(Size { cols: 40, rows: 10 });
    emulator.feed(bytes);
    emulator.screen()
}

fn f1_bytes() -> Vec<u8> {
    let rules = "─".repeat(40);
    format!("\x1b[2J\x1b[?2004h\x1b[2;1H{rules}\x1b[3;1H❯ \x1b[4;1H{rules}\x1b[3;3H\x1b[?25h")
        .into_bytes()
}

fn claude_ready(frame: &str) -> bool {
    harness::ready(Harness::Claude, &screen_from(frame.as_bytes()), false)
}

fn composer_is_empty(frame: &str) -> bool {
    harness::claude_composer_empty(&screen_from(frame.as_bytes()), false)
}
