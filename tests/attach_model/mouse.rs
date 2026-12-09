use super::*;

#[test]
fn step_session_mouse_pass_through_and_row_shifting() {
    let t0 = Instant::now();
    let mut model = test_model(false, 0, false, None, t0);
    let _ = model.on_output(b"\x1b[?1000h".to_vec(), t0);
    assert_eq!(
        model.step(b"\x1b[<0;10;5M", 0, t0),
        Step {
            consumed: 10,
            intents: vec![Intent::Forward(b"\x1b[<0;10;5M".to_vec())],
        }
    );

    let mut team_model = test_model(true, 2, false, None, t0);
    let _ = team_model.on_output(b"\x1b[?1000h".to_vec(), t0);
    assert_eq!(
        team_model.step(b"\x1b[<0;10;5M", 0, t0),
        Step {
            consumed: 10,
            intents: vec![Intent::Forward(b"\x1b[<0;10;3M".to_vec())],
        }
    );
}

#[test]
fn survivor_shift_uses_granted_top_not_desired_top() {
    let t0 = Instant::now();
    let mut model = Model::new(
        ModelConfig {
            session: "s1".to_owned(),
            geometry: Geometry {
                viewport: visible_viewport(80, 4),
                in_team: true,
                granted_top: 2,
            },
            prefix: 0x02,
            viewer: false,
            viewer_after: None,
        },
        t0,
    );
    let _ = model.on_output(b"\x1b[?1000h".to_vec(), t0);
    assert_eq!(
        model.step(b"\x1b[<0;5;1M", 0, t0),
        Step {
            consumed: 9,
            intents: vec![],
        }
    );
    assert_eq!(
        model.step(b"\x1b[<0;5;1m", 0, t0),
        Step {
            consumed: 9,
            intents: vec![],
        }
    );
}

#[test]
fn on_output_reemits_mouse_capture_only_after_disable() {
    let t0 = Instant::now();
    let mut model = test_model(false, 0, false, None, t0);
    let enable = model.on_output(b"\x1b[?1000h".to_vec(), t0);
    assert_eq!(
        enable,
        vec![
            Intent::Output(b"\x1b[?1000h".to_vec()),
            Intent::Output(render_status(&StatusBar::new("s1", None, 0x02), 80, 24)),
        ]
    );

    let disable = model.on_output(b"\x1b[?1000l".to_vec(), t0);
    assert_eq!(
        disable,
        vec![
            Intent::Output(b"\x1b[?1000l".to_vec()),
            Intent::Output(b"\x1b[?1000h\x1b[?1006h".to_vec()),
            Intent::Output(render_status(&StatusBar::new("s1", None, 0x02), 80, 24)),
        ]
    );
}

#[test]
fn mouse_report_and_wheel_branches_are_exact() {
    let t0 = Instant::now();
    let mut model = test_model(true, 2, false, None, t0);
    let _ = model.on_status(team_status("t", &["s1", "s2"]), t0);
    let _ = model.on_output(b"\x1b[?1000h".to_vec(), t0);

    // Claimed press row 2 stores Rule; release on row 1 does nothing and clears press.
    assert_eq!(
        model.step(b"\x1b[<0;1;2M", 0, t0),
        Step {
            consumed: 9,
            intents: vec![],
        }
    );
    assert_eq!(
        model.step(b"\x1b[<0;1;1m", 0, t0),
        Step {
            consumed: 9,
            intents: vec![],
        }
    );
    // Subsequent release on row 1 also does nothing (press was cleared).
    assert_eq!(
        model.step(b"\x1b[<0;1;1m", 0, t0),
        Step {
            consumed: 9,
            intents: vec![],
        }
    );

    // Claimed non-release with button != 0 (including wheel 64/65 on row 1/2) does nothing
    // and leaves existing Team press intact.
    assert_eq!(
        model.step(b"\x1b[<0;1;1M", 0, t0),
        Step {
            consumed: 9,
            intents: vec![],
        }
    );
    assert_eq!(
        model.step(b"\x1b[<64;1;1M", 0, t0),
        Step {
            consumed: 10,
            intents: vec![],
        }
    );
    assert_eq!(
        model.step(b"\x1b[<1;1;2M", 0, t0),
        Step {
            consumed: 9,
            intents: vec![],
        }
    );

    // Grid press (row 3, button 0) overwrites Team press with Grid and forwards with session_mouse.
    assert_eq!(
        model.step(b"\x1b[<0;5;3M", 0, t0),
        Step {
            consumed: 9,
            intents: vec![Intent::Forward(b"\x1b[<0;5;1M".to_vec())],
        }
    );
    // Claimed release on row 1 with Grid press + session_mouse forwards with row=1 (not team_click!).
    assert_eq!(
        model.step(b"\x1b[<0;5;1m", 0, t0),
        Step {
            consumed: 9,
            intents: vec![Intent::Forward(b"\x1b[<0;5;1m".to_vec())],
        }
    );

    // Claimed press on row 1 followed by Grid release ignores Team press and clears it.
    assert_eq!(
        model.step(b"\x1b[<0;1;1M", 0, t0),
        Step {
            consumed: 9,
            intents: vec![],
        }
    );
    assert_eq!(
        model.step(b"\x1b[<0;5;3m", 0, t0),
        Step {
            consumed: 9,
            intents: vec![],
        }
    );
    assert_eq!(
        model.step(b"\x1b[<0;1;1m", 0, t0),
        Step {
            consumed: 9,
            intents: vec![],
        }
    );

    // Grid release with None press + session_mouse forwards; without session_mouse does nothing.
    assert_eq!(
        model.step(b"\x1b[<0;5;3m", 0, t0),
        Step {
            consumed: 9,
            intents: vec![Intent::Forward(b"\x1b[<0;5;1m".to_vec())],
        }
    );
    let mut no_mouse = test_model(true, 2, false, None, t0);
    assert_eq!(
        no_mouse.step(b"\x1b[<0;5;3m", 0, t0),
        Step {
            consumed: 9,
            intents: vec![],
        }
    );
    // Without session_mouse, wheel 65 in Live mode does nothing; wheel 64 enters Scroll + 3 LineUp;
    // wheel 64 again pushes 3 LineUp without Redraw; wheel 65 in Scroll pushes 3 LineDown; button 0 nothing.
    assert_eq!(
        no_mouse.step(b"\x1b[<65;5;3M", 0, t0),
        Step {
            consumed: 10,
            intents: vec![],
        }
    );
    assert_eq!(
        no_mouse.step(b"\x1b[<64;5;3M", 0, t0),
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
    assert_eq!(
        no_mouse.step(b"\x1b[<64;5;3M", 0, t0),
        Step {
            consumed: 10,
            intents: vec![
                Intent::Scroll(Scroll::LineUp),
                Intent::Scroll(Scroll::LineUp),
                Intent::Scroll(Scroll::LineUp),
            ],
        }
    );
    assert_eq!(
        no_mouse.step(b"\x1b[<65;5;3M", 0, t0),
        Step {
            consumed: 10,
            intents: vec![
                Intent::Scroll(Scroll::LineDown),
                Intent::Scroll(Scroll::LineDown),
                Intent::Scroll(Scroll::LineDown),
            ],
        }
    );
    assert_eq!(
        no_mouse.step(b"\x1b[<0;5;3M", 0, t0),
        Step {
            consumed: 9,
            intents: vec![],
        }
    );
}

#[test]
fn scan_session_mouse_modes_and_picker_update() {
    let t0 = Instant::now();
    let mut model = test_model(false, 0, false, None, t0);

    // Modes 1002 and 1003 enable/disable, 1001/1006/25 ignored, truncated ESC[?1000 safe.
    for enable in [b"\x1b[?1002h".as_slice(), b"\x1b[?1003h".as_slice()] {
        assert_eq!(
            model.on_output(enable.to_vec(), t0),
            vec![
                Intent::Output(enable.to_vec()),
                Intent::Output(render_status(&StatusBar::new("s1", None, 0x02), 80, 24)),
            ]
        );
    }
    // Last toggle wins: 1002h followed by 1003l disables and re-emits MOUSE_CAPTURE.
    assert_eq!(
        model.on_output(b"\x1b[?1002h\x1b[?1003l".to_vec(), t0),
        vec![
            Intent::Output(b"\x1b[?1002h\x1b[?1003l".to_vec()),
            Intent::Output(b"\x1b[?1000h\x1b[?1006h".to_vec()),
            Intent::Output(render_status(&StatusBar::new("s1", None, 0x02), 80, 24)),
        ]
    );
    // Near miss 1001, 1006, 25, and truncated ESC[?1000 do NOT emit MOUSE_CAPTURE.
    for ignored in [
        b"\x1b[?1001l".as_slice(),
        b"\x1b[?1006l".as_slice(),
        b"\x1b[?25l".as_slice(),
        b"\x1b[?1000".as_slice(),
    ] {
        assert_eq!(
            model.on_output(ignored.to_vec(), t0),
            vec![
                Intent::Output(ignored.to_vec()),
                Intent::Output(render_status(&StatusBar::new("s1", None, 0x02), 80, 24)),
            ]
        );
    }

    // In picker mode, on_output returns vec![] but still updates session_mouse.
    let _ = model.step(&[0x02, b'w'], 0, t0);
    let _ = model.picker_opened(vec![summary("s1")]);
    assert_eq!(model.on_output(b"\x1b[?1000h".to_vec(), t0), vec![]);
    assert_eq!(
        model.step(b"\x1b", 0, t0),
        Step {
            consumed: 1,
            intents: vec![Intent::Redraw],
        }
    );
    assert_eq!(
        model.step(b"\x1b[<0;1;1M", 0, t0),
        Step {
            consumed: 9,
            intents: vec![Intent::Forward(b"\x1b[<0;1;1M".to_vec())],
        }
    );
}

#[test]
fn tester_survivor_guards_and_mouse_edge_cases() {
    let t0 = Instant::now();

    // 1. granted_top > 0 && live: in Scroll mode with granted_top == 2, wheel press 64 uses handle_mouse_button;
    // with granted_top == 0 in Live mode, wheel release 64 also uses handle_mouse_button.
    let mut scroll_team = test_model(true, 2, false, None, t0);
    assert_eq!(
        scroll_team.step(&[0x02, b'['], 0, t0),
        Step {
            consumed: 2,
            intents: vec![Intent::Redraw],
        }
    );
    assert_eq!(
        scroll_team.step(b"\x1b[<64;1;1M", 0, t0),
        Step {
            consumed: 10,
            intents: vec![
                Intent::Scroll(Scroll::LineUp),
                Intent::Scroll(Scroll::LineUp),
                Intent::Scroll(Scroll::LineUp),
            ],
        }
    );
    let mut top0_live = test_model(false, 0, false, None, t0);
    assert_eq!(
        top0_live.step(b"\x1b[<64;1;1m", 0, t0),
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

    // 2. viewer_decorations_visible without status_visible: on_tick emits only SetViewer.
    let mut hidden_status = Model::new(
        ModelConfig {
            session: "s1".to_owned(),
            geometry: Geometry {
                viewport: Viewport {
                    cols: 80,
                    rows: 24,
                    status_visible: false,
                },
                in_team: false,
                granted_top: 0,
            },
            prefix: 0x02,
            viewer: false,
            viewer_after: Some(Duration::from_secs(1)),
        },
        t0,
    );
    assert_eq!(
        hidden_status.on_tick(t0 + Duration::from_secs(2)),
        vec![Intent::SetViewer { viewer: true }]
    );

    // 3. viewer_decorations_visible without live (picker open): on_tick emits only SetViewer.
    let mut picker_viewer = test_model(false, 0, false, Some(Duration::from_secs(1)), t0);
    assert_eq!(
        picker_viewer.step(&[0x02, b'w'], 0, t0),
        Step {
            consumed: 2,
            intents: vec![Intent::OpenPicker],
        }
    );
    let _ = picker_viewer.picker_opened(vec![summary("s1")]);
    assert_eq!(
        picker_viewer.on_tick(t0 + Duration::from_secs(2)),
        vec![Intent::SetViewer { viewer: true }]
    );

    // 4. claimed_release take() clears press so second release gives [].
    let mut team_click_twice = test_model(true, 2, false, None, t0);
    let _ = team_click_twice.on_status(team_status("t", &["s1", "s2"]), t0);
    assert_eq!(
        team_click_twice.step(b"\x1b[<0;1;1M", 0, t0),
        Step {
            consumed: 9,
            intents: vec![],
        }
    );
    assert_eq!(
        team_click_twice.step(b"\x1b[<0;1;1m", 0, t0),
        Step {
            consumed: 9,
            intents: vec![Intent::OpenPicker],
        }
    );
    assert_eq!(
        team_click_twice.step(b"\x1b[<0;1;1m", 0, t0),
        Step {
            consumed: 9,
            intents: vec![],
        }
    );

    // 6. claimed_release session_mouse requires !viewer.
    let mut viewer_team = test_model(true, 2, true, None, t0);
    let _ = viewer_team.on_output(b"\x1b[?1000h".to_vec(), t0);
    assert_eq!(
        viewer_team.step(b"\x1b[<0;5;3M", 0, t0),
        Step {
            consumed: 9,
            intents: vec![],
        }
    );
    assert_eq!(
        viewer_team.step(b"\x1b[<0;5;1m", 0, t0),
        Step {
            consumed: 9,
            intents: vec![],
        }
    );

    // 7. mouse_mode_toggle requires ESC [ ? prefix.
    let mut prefix_check = test_model(false, 0, false, None, t0);
    assert_eq!(
        prefix_check.on_output(b"abc1000h".to_vec(), t0),
        vec![
            Intent::Output(b"abc1000h".to_vec()),
            Intent::Output(render_status(&StatusBar::new("s1", None, 0x02), 80, 24)),
        ]
    );
    assert_eq!(
        prefix_check.step(b"\x1b[<0;5;3M", 0, t0),
        Step {
            consumed: 9,
            intents: vec![],
        }
    );

    // 8. scan_session_mouse stride is 1 (odd offset toggle still recognized).
    let mut odd_offset = test_model(false, 0, false, None, t0);
    assert_eq!(
        odd_offset.on_output(b"x\x1b[?1000h".to_vec(), t0),
        vec![
            Intent::Output(b"x\x1b[?1000h".to_vec()),
            Intent::Output(render_status(&StatusBar::new("s1", None, 0x02), 80, 24)),
        ]
    );
    assert_eq!(
        odd_offset.step(b"\x1b[<0;5;3M", 0, t0),
        Step {
            consumed: 9,
            intents: vec![Intent::Forward(b"\x1b[<0;5;3M".to_vec())],
        }
    );

    // 9. Picker Attach(other) clears mouse_press.
    let mut attach_other = test_model(true, 2, false, None, t0);
    let _ = attach_other.on_status(team_status("t", &["s1", "s2"]), t0);
    assert_eq!(
        attach_other.step(b"\x1b[<0;1;1M", 0, t0),
        Step {
            consumed: 9,
            intents: vec![],
        }
    );
    assert_eq!(
        attach_other.step(&[0x02, b'w'], 0, t0),
        Step {
            consumed: 2,
            intents: vec![Intent::OpenPicker],
        }
    );
    let _ = attach_other.picker_opened(vec![summary("s1"), summary("s2")]);
    let _ = attach_other.step(b"j", 0, t0);
    assert_eq!(
        attach_other.step(b"\r", 0, t0),
        Step {
            consumed: 1,
            intents: vec![Intent::Switch {
                to: "s2".to_owned(),
            }],
        }
    );
    let _ = attach_other.attached(
        "s2".to_owned(),
        Attached {
            in_team: true,
            granted_top: 2,
        },
    );
    let _ = attach_other.on_status(team_status("t", &["s1", "s2"]), t0);
    assert_eq!(
        attach_other.step(b"\x1b[<0;1;1m", 0, t0),
        Step {
            consumed: 9,
            intents: vec![],
        }
    );

    // 11. Grid press and claimed press require button == 0.
    let mut btn_guard = test_model(true, 2, false, None, t0);
    let _ = btn_guard.on_status(team_status("t", &["s1", "s2"]), t0);
    let _ = btn_guard.on_output(b"\x1b[?1000h".to_vec(), t0);
    assert_eq!(
        btn_guard.step(b"\x1b[<64;5;3M", 0, t0),
        Step {
            consumed: 10,
            intents: vec![Intent::Forward(b"\x1b[<64;5;1M".to_vec())],
        }
    );
    assert_eq!(
        btn_guard.step(b"\x1b[<0;5;1m", 0, t0),
        Step {
            consumed: 9,
            intents: vec![],
        }
    );
    assert_eq!(
        btn_guard.step(b"\x1b[<1;1;1M", 0, t0),
        Step {
            consumed: 9,
            intents: vec![],
        }
    );
    assert_eq!(
        btn_guard.step(b"\x1b[<0;1;1m", 0, t0),
        Step {
            consumed: 9,
            intents: vec![],
        }
    );
}
