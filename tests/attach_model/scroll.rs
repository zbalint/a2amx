use super::*;

#[test]
fn step_scroll_mode_wheel_down_and_quit() {
    let t0 = Instant::now();
    let mut model = test_model(ModelOptions::default(), t0);
    let read = b"\x02[\x1b[<65;10;5M";
    assert_eq!(
        model.step(read, 0, t0),
        Step {
            consumed: 2,
            intents: vec![Intent::Redraw],
        }
    );
    assert_eq!(
        model.step(read, 2, t0),
        Step {
            consumed: 11,
            intents: vec![
                Intent::Scroll(Scroll::LineDown),
                Intent::Scroll(Scroll::LineDown),
                Intent::Scroll(Scroll::LineDown),
            ],
        }
    );
    assert_eq!(
        model.step(b"q", 0, t0),
        Step {
            consumed: 1,
            intents: vec![Intent::Scroll(Scroll::Bottom), Intent::Redraw],
        }
    );
    assert_eq!(
        model.step(b"x", 0, t0),
        Step {
            consumed: 1,
            intents: vec![Intent::Forward(b"x".to_vec())],
        }
    );
}

#[test]
fn step_wheel_up_with_session_mouse_off_enters_scroll_mode() {
    let t0 = Instant::now();
    let mut model = test_model(ModelOptions::default(), t0);
    assert_eq!(
        model.step(b"\x1b[<64;10;5M", 0, t0),
        Step {
            consumed: 11,
            intents: vec![
                Intent::Redraw,
                Intent::Scroll(Scroll::LineUp),
                Intent::Scroll(Scroll::LineUp),
                Intent::Scroll(Scroll::LineUp),
            ],
        }
    );
}

#[test]
fn survivor_scroll_entry_keeps_parser_while_already_scrolling() {
    let t0 = Instant::now();
    let mut model = test_model(ModelOptions::default(), t0);
    assert_eq!(
        model.step(&[0x02, b'['], 0, t0),
        Step {
            consumed: 2,
            intents: vec![Intent::Redraw],
        }
    );
    assert_eq!(
        model.step(b"\x1b", 0, t0),
        Step {
            consumed: 1,
            intents: vec![],
        }
    );
    assert_eq!(
        model.step(b"\x1b[<64;10;5M", 0, t0),
        Step {
            consumed: 11,
            intents: vec![
                Intent::Scroll(Scroll::LineUp),
                Intent::Scroll(Scroll::LineUp),
                Intent::Scroll(Scroll::LineUp),
            ],
        }
    );
    assert_eq!(
        model.step(b"[A", 0, t0),
        Step {
            consumed: 1,
            intents: vec![],
        }
    );
    assert_eq!(
        model.step(b"[A", 1, t0),
        Step {
            consumed: 1,
            intents: vec![Intent::Scroll(Scroll::LineUp)],
        }
    );
}
