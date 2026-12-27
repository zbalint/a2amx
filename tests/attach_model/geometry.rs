use super::*;

#[test]
fn viewport_pty_rows_subtracts_status_and_top_rows() {
    let visible = Viewport {
        cols: 80,
        rows: 24,
        status_visible: true,
    };
    assert_eq!(visible.pty_rows(0), 22);
    assert_eq!(visible.pty_rows(2), 20);

    let hidden = Viewport {
        cols: 80,
        rows: 24,
        status_visible: false,
    };
    assert_eq!(hidden.pty_rows(2), 22);

    assert_eq!(
        Viewport {
            cols: 80,
            rows: 3,
            status_visible: true,
        }
        .pty_rows(0),
        2
    );
    assert_eq!(
        Viewport {
            cols: 80,
            rows: 2,
            status_visible: true,
        }
        .pty_rows(0),
        2
    );
    assert_eq!(
        Viewport {
            cols: 80,
            rows: 1,
            status_visible: true,
        }
        .pty_rows(0),
        1
    );
    assert_eq!(
        Viewport {
            cols: 80,
            rows: 4,
            status_visible: true,
        }
        .pty_rows(2),
        1
    );
}

#[test]
fn viewport_desired_top_follows_rows_visibility_and_team() {
    let view = |rows, status_visible| Viewport {
        cols: 80,
        rows,
        status_visible,
    };
    assert_eq!(view(24, true).desired_top(true), 2);
    assert_eq!(view(6, true).desired_top(true), 2);
    assert_eq!(view(5, true).desired_top(true), 1);
    assert_eq!(view(4, true).desired_top(true), 0);
    assert_eq!(view(24, false).desired_top(true), 0);
    assert_eq!(view(24, true).desired_top(false), 0);
}

#[test]
fn geometry_uses_the_granted_top_not_the_desired_one() {
    let viewport = Viewport {
        cols: 80,
        rows: 24,
        status_visible: true,
    };
    let refused = Geometry {
        viewport,
        in_team: true,
        granted_top: 0,
    };
    assert_eq!(refused.pty_rows(), 22);
    assert_eq!(refused.desired_top(), 2);

    let granted = Geometry {
        viewport,
        in_team: true,
        granted_top: 2,
    };
    assert_eq!(granted.pty_rows(), 20);
}

#[test]
fn resize_sends_pty_rows() {
    let t0 = Instant::now();
    let mut model = test_model(ModelOptions::default(), t0);
    assert_eq!(
        model.resize(100, 30, t0),
        vec![Intent::Resize {
            cols: 100,
            rows: 28,
        }]
    );
}

#[test]
fn status_toggle_with_and_without_team_rows() {
    let t0 = Instant::now();
    let mut team_model = test_model(ModelOptions::team(), t0);
    assert_eq!(
        team_model.step(&[0x02, b's'], 0, t0),
        Step {
            consumed: 2,
            intents: vec![
                Intent::Output(render_team_line("s1", "", &[], 80).bytes),
                Intent::Output(render_team_rule(80, false)),
                Intent::Output(clear_status(80, 24)),
                Intent::Switch {
                    to: "s1".to_owned(),
                },
            ],
        }
    );

    let mut plain_model = test_model(ModelOptions::default(), t0);
    assert_eq!(
        plain_model.step(&[0x02, b's'], 0, t0),
        Step {
            consumed: 2,
            intents: vec![
                Intent::Output(clear_status(80, 24)),
                Intent::Resize { cols: 80, rows: 24 },
            ],
        }
    );
}

#[test]
fn team_status_toggle_back_before_reattach_resizes_without_switching() {
    let t0 = Instant::now();
    let mut model = test_model(ModelOptions::team(), t0);
    let _ = model.step(&[0x02, b's'], 0, t0);
    assert_eq!(
        model.step(&[0x02, b's'], 0, t0),
        Step {
            consumed: 2,
            intents: vec![Intent::Resize { cols: 80, rows: 20 }],
        }
    );
}
