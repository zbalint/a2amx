use super::*;

#[test]
fn step_plain_bytes_forwards_verbatim() {
    let t0 = Instant::now();
    let mut model = test_model(false, 0, false, None, t0);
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
    let mut model = test_model(false, 0, false, None, t0);
    assert_eq!(
        model.step(&[0x02, b'd'], 0, t0),
        Step {
            consumed: 2,
            intents: vec![Intent::Detach],
        }
    );

    let mut model = test_model(false, 0, false, None, t0);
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
    let mut model = test_model(false, 0, false, None, t0);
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

#[test]
fn step_guards_pass_through_segmentation_and_mode_dispatch() {
    let t0 = Instant::now();
    let after = Some(Duration::from_secs(10));

    // Empty read or offset >= read.len() returns consumed=0 and does not reset viewer_after.
    let mut model = test_model(false, 0, false, after, t0);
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
    assert_eq!(
        model.on_tick(t0 + Duration::from_secs(10)),
        vec![
            Intent::SetViewer { viewer: true },
            Intent::Output(render_status(&StatusBar::new("s1", None, 0x02), 80, 24)),
            Intent::Output(viewer::marker(80, 24)),
        ]
    );

    // Focus report at offset 0 and non-zero offset do NOT call viewer.own_input.
    let mut model = test_model(false, 0, false, after, t0);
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
    assert_eq!(
        model.on_tick(t0 + Duration::from_secs(10)),
        vec![
            Intent::SetViewer { viewer: true },
            Intent::Output(render_status(&StatusBar::new("s1", None, 0x02), 80, 24)),
            Intent::Output(viewer::marker(80, 24)),
        ]
    );

    // Non-focus input at offset 0 resets viewer_after timer.
    let mut model = test_model(false, 0, false, after, t0);
    assert_eq!(
        model.step(b"a", 0, t0 + Duration::from_secs(5)),
        Step {
            consumed: 1,
            intents: vec![Intent::Forward(b"a".to_vec())],
        }
    );
    assert_eq!(model.on_tick(t0 + Duration::from_secs(10)), vec![]);

    // pass_through: live + session_mouse + !viewer + granted_top == 0 forwards raw mouse report.
    let mut model = test_model(false, 0, false, None, t0);
    let _ = model.on_output(b"\x1b[?1000h".to_vec(), t0);
    assert_eq!(
        model.step(b"\x1b[<64;1;1M", 0, t0),
        Step {
            consumed: 10,
            intents: vec![Intent::Forward(b"\x1b[<64;1;1M".to_vec())],
        }
    );

    // With viewer=true and granted_top=0, pass_through is false: wheel 64 enters scroll mode.
    let mut viewer_model = test_model(false, 0, true, None, t0);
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

    // segment_end stops at a later mouse report (start > offset).
    let mut seg_model = test_model(false, 0, false, None, t0);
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

    // Picker mode: mouse report at offset is consumed whole with no intents;
    // escape_alone uses full read == [0x1b] (so b"x\x1b" at offset 1 does NOT cancel).
    let mut picker_model = test_model(false, 0, false, None, t0);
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
