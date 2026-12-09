use super::*;

#[test]
fn survivor_attached_resets_session_mouse_status_and_granted_top() {
    let t0 = Instant::now();
    // (a) session_mouse reset
    let mut model = test_model(false, 0, false, None, t0);
    let _ = model.on_output(b"\x1b[?1000h".to_vec(), t0);
    assert_eq!(
        model.step(b"\x1b[<0;10;5M", 0, t0),
        Step {
            consumed: 10,
            intents: vec![Intent::Forward(b"\x1b[<0;10;5M".to_vec())],
        }
    );
    assert_eq!(
        model.attached(
            "s2".to_owned(),
            Attached {
                in_team: false,
                granted_top: 0,
            },
        ),
        vec![Intent::Output(b"\x1b]2;a2amx: s2\x07".to_vec())]
    );
    assert_eq!(
        model.step(b"\x1b[<0;10;5M", 0, t0),
        Step {
            consumed: 10,
            intents: vec![],
        }
    );

    // (b) status reset
    let mut model = test_model(true, 2, false, None, t0);
    let _ = model.on_status(team_status("t", &["s1", "s2"]), t0);
    assert_eq!(
        model.step(&[0x02, b'n'], 0, t0),
        Step {
            consumed: 2,
            intents: vec![Intent::Switch {
                to: "s2".to_owned(),
            }],
        }
    );
    let _ = model.attached(
        "s1".to_owned(),
        Attached {
            in_team: true,
            granted_top: 2,
        },
    );
    assert_eq!(
        model.step(&[0x02, b'n'], 0, t0),
        Step {
            consumed: 2,
            intents: vec![],
        }
    );

    // (c) granted_top reset
    let mut model = test_model(true, 2, false, None, t0);
    let _ = model.attached(
        "s1".to_owned(),
        Attached {
            in_team: false,
            granted_top: 0,
        },
    );
    let _ = model.on_output(b"\x1b[?1000h".to_vec(), t0);
    assert_eq!(
        model.step(b"\x1b[<0;10;1M", 0, t0),
        Step {
            consumed: 10,
            intents: vec![Intent::Forward(b"\x1b[<0;10;1M".to_vec())],
        }
    );
}

#[test]
fn survivor_team_regions_cleared_on_attached_and_picker_opened() {
    let t0 = Instant::now();
    // Part 1: cleared on attached
    let mut model = test_model(true, 2, false, None, t0);
    let _ = model.on_status(team_status("t", &["s1", "s2"]), t0);
    assert_eq!(
        model.step(b"\x1b[<0;1;1M", 0, t0),
        Step {
            consumed: 9,
            intents: vec![],
        }
    );
    assert_eq!(
        model.step(b"\x1b[<0;1;1m", 0, t0),
        Step {
            consumed: 9,
            intents: vec![Intent::OpenPicker],
        }
    );
    let _ = model.attached(
        "s2".to_owned(),
        Attached {
            in_team: true,
            granted_top: 2,
        },
    );
    assert_eq!(
        model.step(b"\x1b[<0;1;1M", 0, t0),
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

    // Part 2: cleared on picker_opened (Cancel restores Live without redrawing regions)
    let mut model = test_model(true, 2, false, None, t0);
    let _ = model.on_status(team_status("t", &["s1", "s2"]), t0);
    assert_eq!(
        model.step(&[0x02, b'w'], 0, t0),
        Step {
            consumed: 2,
            intents: vec![Intent::OpenPicker],
        }
    );
    let _ = model.picker_opened(vec![summary("s1"), summary("s2")]);
    assert_eq!(
        model.step(b"\x1b", 0, t0),
        Step {
            consumed: 1,
            intents: vec![Intent::Redraw],
        }
    );
    assert!(!model.in_picker());
    // Column 17 is inside member s2's region before picker_opened cleared team_regions.
    assert_eq!(
        model.step(b"\x1b[<0;17;1M", 0, t0),
        Step {
            consumed: 10,
            intents: vec![],
        }
    );
    assert_eq!(
        model.step(b"\x1b[<0;17;1m", 0, t0),
        Step {
            consumed: 10,
            intents: vec![],
        }
    );
}

#[test]
fn next_member_skips_exited_members() {
    let t0 = Instant::now();
    let mut model = test_model(true, 2, false, None, t0);
    let mut status = team_status("t", &["s1", "s2", "s3"]);
    status.members[1].exited = true;
    let _ = model.on_status(status, t0);

    assert_eq!(
        model.step(&[0x02, b'n'], 0, t0),
        Step {
            consumed: 2,
            intents: vec![Intent::Switch {
                to: "s3".to_owned(),
            }],
        }
    );
}

#[test]
fn prev_member_moves_backward_and_wraps_to_last() {
    let t0 = Instant::now();
    let mut model_s2 = Model::new(
        ModelConfig {
            session: "s2".to_owned(),
            geometry: Geometry {
                viewport: visible_viewport(80, 24),
                in_team: true,
                granted_top: 2,
            },
            prefix: 0x02,
            viewer: false,
            viewer_after: None,
        },
        t0,
    );
    let _ = model_s2.on_status(team_status("t", &["s1", "s2", "s3"]), t0);
    assert_eq!(
        model_s2.step(&[0x02, b'p'], 0, t0),
        Step {
            consumed: 2,
            intents: vec![Intent::Switch {
                to: "s1".to_owned(),
            }],
        }
    );

    let mut model_s1 = test_model(true, 2, false, None, t0);
    let _ = model_s1.on_status(team_status("t", &["s1", "s2", "s3"]), t0);
    assert_eq!(
        model_s1.step(&[0x02, b'p'], 0, t0),
        Step {
            consumed: 2,
            intents: vec![Intent::Switch {
                to: "s3".to_owned(),
            }],
        }
    );
}

#[test]
fn team_click_column_bounds_are_inclusive() {
    let t0 = Instant::now();
    let status = team_status("t", &["s1"]);
    let line = render_team_line("s1", "t", &status.members, 80);
    let picker_region = line
        .regions
        .iter()
        .find(|region| region.target == TeamTarget::Picker)
        .expect("picker region");
    assert_eq!(picker_region.first_col, 1);
    assert_eq!(picker_region.last_col, 10);

    let click_at = |model: &mut Model, col: u16| {
        let press = format!("\x1b[<0;{col};1M").into_bytes();
        let release = format!("\x1b[<0;{col};1m").into_bytes();
        assert_eq!(model.step(&press, 0, t0).intents, vec![]);
        model.step(&release, 0, t0).intents
    };

    for col in [picker_region.first_col, picker_region.last_col] {
        let mut model = test_model(true, 2, false, None, t0);
        let _ = model.on_status(status.clone(), t0);
        assert_eq!(click_at(&mut model, col), vec![Intent::OpenPicker]);
    }

    for col in [picker_region.first_col - 1, picker_region.last_col + 1] {
        let mut model = test_model(true, 2, false, None, t0);
        let _ = model.on_status(status.clone(), t0);
        assert_eq!(click_at(&mut model, col), vec![]);
    }
}

#[test]
fn switch_failed_preserves_team_regions() {
    let t0 = Instant::now();
    let mut model = test_model(true, 2, false, None, t0);
    let _ = model.on_status(team_status("t", &["s1", "s2"]), t0);
    assert_eq!(
        model.switch_failed(
            "boom".to_owned(),
            Attached {
                in_team: true,
                granted_top: 2,
            },
        ),
        vec![]
    );
    assert_eq!(
        model.step(b"\x1b[<0;1;1M", 0, t0),
        Step {
            consumed: 9,
            intents: vec![],
        }
    );
    assert_eq!(
        model.step(b"\x1b[<0;1;1m", 0, t0),
        Step {
            consumed: 9,
            intents: vec![Intent::OpenPicker],
        }
    );
}

#[test]
fn picker_footer_shows_on_switch_failed_and_clears_on_next_byte() {
    let t0 = Instant::now();
    let mut model = test_model(false, 0, false, None, t0);
    assert_eq!(
        model.step(&[0x02, b'w'], 0, t0),
        Step {
            consumed: 2,
            intents: vec![Intent::OpenPicker],
        }
    );
    let sessions = vec![summary("s1"), summary("s2")];
    let opened = model.picker_opened(sessions.clone());
    assert_eq!(opened.len(), 1);
    assert_eq!(
        model.switch_failed(
            "boom".to_owned(),
            Attached {
                in_team: false,
                granted_top: 0,
            },
        ),
        vec![Intent::RefreshPicker]
    );

    let refreshed = model.picker_sessions(sessions);
    assert_eq!(refreshed.len(), 1);
    let Intent::Output(refreshed_bytes) = &refreshed[0] else {
        panic!("expected Output intent from picker_sessions");
    };
    assert!(
        String::from_utf8_lossy(refreshed_bytes).contains("boom"),
        "expected footer error in refreshed render"
    );

    let next = model.step(b"j", 0, t0);
    assert_eq!(next.consumed, 1);
    assert_eq!(next.intents.len(), 2);
    assert_eq!(next.intents[0], opened[0]);
}

#[test]
fn select_member_clears_press_and_picker_attach_own_vs_other() {
    let t0 = Instant::now();
    let mut model = test_model(true, 2, false, None, t0);
    let _ = model.on_status(team_status("t", &["s1", "s2"]), t0);

    // Team press followed by keyboard switch clears mouse_press.
    assert_eq!(
        model.step(b"\x1b[<0;1;1M", 0, t0),
        Step {
            consumed: 9,
            intents: vec![],
        }
    );
    assert_eq!(
        model.step(&[0x02, b'n'], 0, t0),
        Step {
            consumed: 2,
            intents: vec![Intent::Switch {
                to: "s2".to_owned(),
            }],
        }
    );
    let _ = model.switch_failed(
        "err".to_owned(),
        Attached {
            in_team: true,
            granted_top: 2,
        },
    );
    assert_eq!(
        model.step(b"\x1b[<0;1;1m", 0, t0),
        Step {
            consumed: 9,
            intents: vec![],
        }
    );

    // Viewer decorations: nothing when not live (scroll mode) or status hidden.
    let mut viewer = test_model(false, 0, true, None, t0);
    assert_eq!(
        viewer.step(&[0x02, b'['], 0, t0),
        Step {
            consumed: 2,
            intents: vec![Intent::Redraw],
        }
    );
    assert_eq!(viewer.on_tick(t0 + Duration::from_secs(1)), vec![]);

    // Picker Attach(own session) -> Redraw and back to Live; Attach(other) -> Switch.
    let mut picker = test_model(false, 0, false, None, t0);
    let _ = picker.step(&[0x02, b'w'], 0, t0);
    let _ = picker.picker_opened(vec![summary("s1"), summary("s2")]);
    assert_eq!(
        picker.step(b"\r", 0, t0),
        Step {
            consumed: 1,
            intents: vec![Intent::Redraw],
        }
    );
    assert!(!picker.in_picker());

    let _ = picker.step(&[0x02, b'w'], 0, t0);
    let _ = picker.picker_opened(vec![summary("s1"), summary("s2")]);
    let _ = picker.step(b"j", 0, t0);
    assert_eq!(
        picker.step(b"\r", 0, t0),
        Step {
            consumed: 1,
            intents: vec![Intent::Switch {
                to: "s2".to_owned(),
            }],
        }
    );
}

#[test]
fn picker_attach_to_another_session_clears_a_pending_press() {
    let t0 = Instant::now();

    // Picker Attach(other) clears mouse_press.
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
}
