use super::*;

#[test]
fn step_plain_bytes_forwards_verbatim() {
    let t0 = Instant::now();
    let mut model = test_model(ModelOptions::default(), t0);
    assert_eq!(
        model.step(b"abc", 0, t0),
        Step {
            consumed: 3,
            intents: vec![Intent::Forward(b"abc".to_vec())],
        }
    );
}

#[test]
fn step_detach_command_alone_and_with_leading_bytes() {
    let t0 = Instant::now();
    let mut model = test_model(ModelOptions::default(), t0);
    assert_eq!(
        model.step(&[0x02, b'd'], 0, t0),
        Step {
            consumed: 2,
            intents: vec![Intent::Detach],
        }
    );

    let mut model = test_model(ModelOptions::default(), t0);
    assert_eq!(
        model.step(b"ab\x02dxyz", 0, t0),
        Step {
            consumed: 4,
            intents: vec![Intent::Forward(b"ab".to_vec()), Intent::Detach],
        }
    );
}

#[test]
fn step_open_picker_then_filter_key_in_same_read() {
    let t0 = Instant::now();
    let mut model = test_model(ModelOptions::default(), t0);
    let read = b"\x02w/";
    assert_eq!(
        model.step(read, 0, t0),
        Step {
            consumed: 2,
            intents: vec![Intent::OpenPicker],
        }
    );
    let opened = model.picker_opened(vec![summary("s1")]);
    assert_eq!(opened.len(), 1);
    assert!(matches!(opened[0], Intent::Output(_)));
    assert!(model.in_picker());

    let next = model.step(read, 2, t0);
    assert_eq!(next.consumed, 1);
    assert_eq!(next.intents.len(), 1);
    assert!(matches!(next.intents[0], Intent::Output(_)));
}

#[track_caller]
fn assert_becomes_viewer_at(model: &mut Model, at: Instant) {
    assert_eq!(
        model.on_tick(at),
        vec![
            Intent::SetViewer { viewer: true },
            Intent::Output(render_status(&StatusBar::new("s1", None, 0x02), 80, 24)),
            Intent::Output(viewer::marker(80, 24)),
        ]
    );
}

#[test]
fn an_empty_read_or_an_offset_at_the_end_consumes_nothing_and_keeps_the_viewer_idle_timer() {
    let t0 = Instant::now();
    let after = Some(Duration::from_secs(10));

    // Empty read or offset >= read.len() returns consumed=0 and does not reset viewer_after.
    let mut model = test_model(
        ModelOptions {
            viewer_after: after,
            ..Default::default()
        },
        t0,
    );
    assert_eq!(
        model.step(b"", 0, t0 + Duration::from_secs(5)),
        Step {
            consumed: 0,
            intents: vec![],
        }
    );
    assert_eq!(
        model.step(b"abc", 3, t0 + Duration::from_secs(5)),
        Step {
            consumed: 0,
            intents: vec![],
        }
    );
    assert_becomes_viewer_at(&mut model, t0 + Duration::from_secs(10));
}

#[test]
fn a_focus_report_or_a_later_segment_does_not_reset_the_viewer_idle_timer() {
    let t0 = Instant::now();
    let after = Some(Duration::from_secs(10));

    // Focus report at offset 0 and non-zero offset do NOT call viewer.own_input.
    let mut model = test_model(
        ModelOptions {
            viewer_after: after,
            ..Default::default()
        },
        t0,
    );
    assert_eq!(
        model.step(b"\x1b[I", 0, t0 + Duration::from_secs(5)),
        Step {
            consumed: 3,
            intents: vec![Intent::Forward(b"\x1b[I".to_vec())],
        }
    );
    assert_eq!(
        model.step(b"ab", 1, t0 + Duration::from_secs(5)),
        Step {
            consumed: 1,
            intents: vec![Intent::Forward(b"b".to_vec())],
        }
    );
    assert_becomes_viewer_at(&mut model, t0 + Duration::from_secs(10));
}

#[test]
fn other_input_at_offset_zero_resets_the_viewer_idle_timer() {
    let t0 = Instant::now();
    let after = Some(Duration::from_secs(10));

    // Non-focus input at offset 0 resets viewer_after timer.
    let mut model = test_model(
        ModelOptions {
            viewer_after: after,
            ..Default::default()
        },
        t0,
    );
    assert_eq!(
        model.step(b"a", 0, t0 + Duration::from_secs(5)),
        Step {
            consumed: 1,
            intents: vec![Intent::Forward(b"a".to_vec())],
        }
    );
    assert_eq!(model.on_tick(t0 + Duration::from_secs(10)), vec![]);
}

#[test]
fn a_live_mouse_report_is_forwarded_raw_when_the_session_has_mouse_mode_and_no_team_rows() {
    let t0 = Instant::now();

    // pass_through: live + session_mouse + !viewer + granted_top == 0 forwards raw mouse report.
    let mut model = test_model(ModelOptions::default(), t0);
    let _ = model.on_output(b"\x1b[?1000h".to_vec(), t0);
    assert_eq!(
        model.step(b"\x1b[<64;1;1M", 0, t0),
        Step {
            consumed: 10,
            intents: vec![Intent::Forward(b"\x1b[<64;1;1M".to_vec())],
        }
    );
}

#[test]
fn a_viewer_does_not_pass_mouse_reports_through_and_the_wheel_scrolls() {
    let t0 = Instant::now();

    // With viewer=true and granted_top=0, pass_through is false: wheel 64 enters scroll mode.
    let mut viewer_model = test_model(ModelOptions::viewer(), t0);
    let _ = viewer_model.on_output(b"\x1b[?1000h".to_vec(), t0);
    assert_eq!(
        viewer_model.step(b"\x1b[<64;1;1M", 0, t0),
        Step {
            consumed: 10,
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
fn a_segment_ends_at_a_later_mouse_report_and_scroll_mode_takes_one_byte_a_step() {
    let t0 = Instant::now();

    // segment_end stops at a later mouse report (start > offset).
    let mut seg_model = test_model(ModelOptions::default(), t0);
    assert_eq!(
        seg_model.step(b"ab\x1b[<64;1;1M", 0, t0),
        Step {
            consumed: 2,
            intents: vec![Intent::Forward(b"ab".to_vec())],
        }
    );
    assert_eq!(
        seg_model.step(b"ab\x1b[<64;1;1M", 2, t0),
        Step {
            consumed: 10,
            intents: vec![
                Intent::Redraw,
                Intent::Scroll(Scroll::LineUp),
                Intent::Scroll(Scroll::LineUp),
                Intent::Scroll(Scroll::LineUp),
            ],
        }
    );

    // Scroll mode consumes 1 byte per step.
    assert_eq!(
        seg_model.step(b"qk", 0, t0),
        Step {
            consumed: 1,
            intents: vec![Intent::Scroll(Scroll::Bottom), Intent::Redraw],
        }
    );
}

#[test]
fn in_the_picker_a_mouse_report_is_swallowed_and_only_a_lone_escape_cancels() {
    let t0 = Instant::now();

    // Picker mode: mouse report at offset is consumed whole with no intents;
    // escape_alone uses full read == [0x1b] (so b"x\x1b" at offset 1 does NOT cancel).
    let mut picker_model = test_model(ModelOptions::default(), t0);
    assert_eq!(
        picker_model.step(&[0x02, b'w'], 0, t0),
        Step {
            consumed: 2,
            intents: vec![Intent::OpenPicker],
        }
    );
    let _ = picker_model.picker_opened(vec![summary("s1"), summary("s2")]);
    assert_eq!(
        picker_model.step(b"\x1b[<64;1;1M", 0, t0),
        Step {
            consumed: 10,
            intents: vec![],
        }
    );
    let non_alone_esc = picker_model.step(b"x\x1b", 1, t0);
    assert_eq!(non_alone_esc.consumed, 1);
    assert!(picker_model.in_picker());
    assert_eq!(
        picker_model.step(b"\x1b", 0, t0),
        Step {
            consumed: 1,
            intents: vec![Intent::Redraw],
        }
    );
    assert!(!picker_model.in_picker());
}

#[test]
fn a_step_at_the_end_of_a_read_consumes_nothing_in_the_picker_and_in_scroll_mode() {
    let t0 = Instant::now();
    let mut picker = test_model(ModelOptions::default(), t0);
    assert_step(&mut picker, &[0x02, b'w'], vec![Intent::OpenPicker], t0);
    let _ = picker.picker_opened(vec![summary("s1"), summary("s2")]);
    assert_eq!(
        picker.step(b"x", 1, t0),
        Step {
            consumed: 0,
            intents: vec![],
        }
    );

    let mut scroll = test_model(ModelOptions::default(), t0);
    assert_step(
        &mut scroll,
        b"\x1b[<64;1;1M",
        vec![
            Intent::Redraw,
            Intent::Scroll(Scroll::LineUp),
            Intent::Scroll(Scroll::LineUp),
            Intent::Scroll(Scroll::LineUp),
        ],
        t0,
    );
    assert_eq!(
        scroll.step(b"x", 1, t0),
        Step {
            consumed: 0,
            intents: vec![],
        }
    );
}

#[test]
fn the_picker_consumes_one_byte_of_a_longer_read() {
    let t0 = Instant::now();
    let mut model = test_model(ModelOptions::default(), t0);
    assert_step(&mut model, &[0x02, b'w'], vec![Intent::OpenPicker], t0);
    let _ = model.picker_opened(vec![summary("s1"), summary("s2"), summary("s3")]);

    let mut control = test_model(ModelOptions::default(), t0);
    assert_step(&mut control, &[0x02, b'w'], vec![Intent::OpenPicker], t0);
    let _ = control.picker_opened(vec![summary("s1"), summary("s2"), summary("s3")]);

    let step = model.step(b"jj", 0, t0);
    assert_eq!(step, control.step(b"j", 0, t0));
    assert_eq!(step.consumed, 1);
}
