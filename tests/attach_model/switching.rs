use super::*;

#[test]
fn attached_forgets_the_sessions_mouse_reporting() {
    let t0 = Instant::now();
    let mut model = test_model(ModelOptions::default(), t0);
    let _ = model.on_output(b"\x1b[?1000h".to_vec(), t0);
    assert_step(
        &mut model,
        b"\x1b[<0;10;5M",
        vec![Intent::Forward(b"\x1b[<0;10;5M".to_vec())],
        t0,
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
    assert_step(&mut model, b"\x1b[<0;10;5M", vec![], t0);
}

#[test]
fn attached_forgets_the_previous_team_status() {
    let t0 = Instant::now();
    let mut model = team_model(t0);
    assert_step(
        &mut model,
        &[0x02, b'n'],
        vec![Intent::Switch {
            to: "s2".to_owned(),
        }],
        t0,
    );
    let _ = model.attached(
        "s1".to_owned(),
        Attached {
            in_team: true,
            granted_top: 2,
        },
    );
    assert_step(&mut model, &[0x02, b'n'], vec![], t0);
}

#[test]
fn attached_takes_the_new_granted_top_rows() {
    let t0 = Instant::now();
    let mut model = test_model(ModelOptions::team(), t0);
    let _ = model.attached(
        "s1".to_owned(),
        Attached {
            in_team: false,
            granted_top: 0,
        },
    );
    let _ = model.on_output(b"\x1b[?1000h".to_vec(), t0);
    assert_step(
        &mut model,
        b"\x1b[<0;10;1M",
        vec![Intent::Forward(b"\x1b[<0;10;1M".to_vec())],
        t0,
    );
}

#[test]
fn attached_clears_the_team_regions() {
    let t0 = Instant::now();
    let mut model = team_model(t0);
    assert_step(&mut model, b"\x1b[<0;1;1M", vec![], t0);
    assert_step(&mut model, b"\x1b[<0;1;1m", vec![Intent::OpenPicker], t0);
    let _ = model.attached(
        "s2".to_owned(),
        Attached {
            in_team: true,
            granted_top: 2,
        },
    );
    assert_step(&mut model, b"\x1b[<0;1;1M", vec![], t0);
    assert_step(&mut model, b"\x1b[<0;1;1m", vec![], t0);
}

#[test]
fn picker_opened_clears_the_team_regions() {
    let t0 = Instant::now();
    let mut model = team_model(t0);
    assert_step(&mut model, &[0x02, b'w'], vec![Intent::OpenPicker], t0);
    let _ = model.picker_opened(vec![summary("s1"), summary("s2")]);
    // Cancel restores Live without redrawing regions.
    assert_step(&mut model, b"\x1b", vec![Intent::Redraw], t0);
    assert!(!model.in_picker());
    // Column 17 is inside member s2's region before picker_opened cleared team_regions.
    assert_step(&mut model, b"\x1b[<0;17;1M", vec![], t0);
    assert_step(&mut model, b"\x1b[<0;17;1m", vec![], t0);
}

#[test]
fn next_member_skips_exited_members() {
    let t0 = Instant::now();
    let mut model = test_model(ModelOptions::team(), t0);
    let mut status = team_status("t", &["s1", "s2", "s3"]);
    status.members[1].exited = true;
    let _ = model.on_status(status, t0);

    assert_step(
        &mut model,
        &[0x02, b'n'],
        vec![Intent::Switch {
            to: "s3".to_owned(),
        }],
        t0,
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
    assert_step(
        &mut model_s2,
        &[0x02, b'p'],
        vec![Intent::Switch {
            to: "s1".to_owned(),
        }],
        t0,
    );

    let mut model_s1 = test_model(ModelOptions::team(), t0);
    let _ = model_s1.on_status(team_status("t", &["s1", "s2", "s3"]), t0);
    assert_step(
        &mut model_s1,
        &[0x02, b'p'],
        vec![Intent::Switch {
            to: "s3".to_owned(),
        }],
        t0,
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
        let mut model = test_model(ModelOptions::team(), t0);
        let _ = model.on_status(status.clone(), t0);
        assert_eq!(click_at(&mut model, col), vec![Intent::OpenPicker]);
    }

    for col in [picker_region.first_col - 1, picker_region.last_col + 1] {
        let mut model = test_model(ModelOptions::team(), t0);
        let _ = model.on_status(status.clone(), t0);
        assert_eq!(click_at(&mut model, col), vec![]);
    }
}

#[test]
fn switch_failed_preserves_team_regions() {
    let t0 = Instant::now();
    let mut model = team_model(t0);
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
    assert_step(&mut model, b"\x1b[<0;1;1M", vec![], t0);
    assert_step(&mut model, b"\x1b[<0;1;1m", vec![Intent::OpenPicker], t0);
}

#[test]
fn picker_footer_shows_on_switch_failed_and_clears_on_next_byte() {
    let t0 = Instant::now();
    let mut model = test_model(ModelOptions::default(), t0);
    assert_step(&mut model, &[0x02, b'w'], vec![Intent::OpenPicker], t0);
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
    let mut model = team_model(t0);

    // Team press followed by keyboard switch clears mouse_press.
    assert_step(&mut model, b"\x1b[<0;1;1M", vec![], t0);
    assert_step(
        &mut model,
        &[0x02, b'n'],
        vec![Intent::Switch {
            to: "s2".to_owned(),
        }],
        t0,
    );
    let _ = model.switch_failed(
        "err".to_owned(),
        Attached {
            in_team: true,
            granted_top: 2,
        },
    );
    assert_step(&mut model, b"\x1b[<0;1;1m", vec![], t0);

    // Viewer decorations: nothing when not live (scroll mode) or status hidden.
    let mut viewer = test_model(ModelOptions::viewer(), t0);
    assert_step(&mut viewer, &[0x02, b'['], vec![Intent::Redraw], t0);
    assert_eq!(viewer.on_tick(t0 + Duration::from_secs(1)), vec![]);

    // Picker Attach(own session) -> Redraw and back to Live; Attach(other) -> Switch.
    let mut picker = test_model(ModelOptions::default(), t0);
    let _ = picker.step(&[0x02, b'w'], 0, t0);
    let _ = picker.picker_opened(vec![summary("s1"), summary("s2")]);
    assert_step(&mut picker, b"\r", vec![Intent::Redraw], t0);
    assert!(!picker.in_picker());

    let _ = picker.step(&[0x02, b'w'], 0, t0);
    let _ = picker.picker_opened(vec![summary("s1"), summary("s2")]);
    let _ = picker.step(b"j", 0, t0);
    assert_step(
        &mut picker,
        b"\r",
        vec![Intent::Switch {
            to: "s2".to_owned(),
        }],
        t0,
    );
}

#[test]
fn picker_attach_to_another_session_clears_a_pending_press() {
    let t0 = Instant::now();

    // Picker Attach(other) clears mouse_press.
    let mut attach_other = team_model(t0);
    assert_step(&mut attach_other, b"\x1b[<0;1;1M", vec![], t0);
    assert_step(
        &mut attach_other,
        &[0x02, b'w'],
        vec![Intent::OpenPicker],
        t0,
    );
    let _ = attach_other.picker_opened(vec![summary("s1"), summary("s2")]);
    let _ = attach_other.step(b"j", 0, t0);
    assert_step(
        &mut attach_other,
        b"\r",
        vec![Intent::Switch {
            to: "s2".to_owned(),
        }],
        t0,
    );
    let _ = attach_other.attached(
        "s2".to_owned(),
        Attached {
            in_team: true,
            granted_top: 2,
        },
    );
    let _ = attach_other.on_status(team_status("t", &["s1", "s2"]), t0);
    assert_step(&mut attach_other, b"\x1b[<0;1;1m", vec![], t0);
}
