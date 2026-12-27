use super::*;

fn viewer_decorations() -> Vec<Intent> {
    vec![
        Intent::Output(viewer::marker(80, 24)),
        Intent::Output(viewer::overlay(80, 22, 0, 0x02)),
    ]
}

#[test]
fn viewer_blocks_input_batches_and_ignores_a_focus_report() {
    let t0 = Instant::now();
    let mut model = test_model(ModelOptions::viewer(), t0);
    assert_step(&mut model, b"a", viewer_decorations(), t0);

    let read = b"a\x1b[<0;10;5Mb";
    assert_eq!(
        model.step(read, 0, t0),
        Step {
            consumed: 1,
            intents: viewer_decorations(),
        }
    );
    assert_eq!(
        model.step(read, 1, t0),
        Step {
            consumed: 10,
            intents: vec![],
        }
    );
    assert_eq!(
        model.step(read, 11, t0),
        Step {
            consumed: 1,
            intents: viewer_decorations(),
        }
    );
    assert_step(&mut model, b"\x1b[I", vec![], t0);
}

#[test]
fn a_focus_report_does_not_restart_the_idle_clock() {
    let t0 = Instant::now();
    let mut idle_model = test_model(
        ModelOptions {
            viewer_after: Some(Duration::from_secs(1)),
            ..Default::default()
        },
        t0,
    );
    assert_eq!(
        idle_model.step(b"\x1b[I", 0, t0 + Duration::from_millis(900)),
        Step {
            consumed: 3,
            intents: vec![Intent::Forward(b"\x1b[I".to_vec())],
        }
    );
    assert_eq!(
        idle_model.on_tick(t0 + Duration::from_secs(1)),
        vec![
            Intent::SetViewer { viewer: true },
            Intent::Output(render_status(&StatusBar::new("s1", None, 0x02), 80, 24)),
            Intent::Output(viewer::marker(80, 24)),
        ]
    );
}

#[test]
fn input_restarts_the_idle_clock() {
    let t0 = Instant::now();
    let mut active_model = test_model(
        ModelOptions {
            viewer_after: Some(Duration::from_secs(1)),
            ..Default::default()
        },
        t0,
    );
    assert_eq!(
        active_model.step(b"a", 0, t0 + Duration::from_millis(900)),
        Step {
            consumed: 1,
            intents: vec![Intent::Forward(b"a".to_vec())],
        }
    );
    assert_eq!(active_model.on_tick(t0 + Duration::from_secs(1)), vec![]);
}

#[test]
fn viewer_idle_with_the_status_line_hidden_draws_no_decorations() {
    let t0 = Instant::now();

    // viewer_decorations_visible without status_visible: on_tick emits only SetViewer.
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
}

#[test]
fn viewer_idle_while_the_picker_is_open_draws_no_decorations() {
    let t0 = Instant::now();

    // viewer_decorations_visible without live (picker open): on_tick emits only SetViewer.
    let mut picker_viewer = test_model(
        ModelOptions {
            viewer_after: Some(Duration::from_secs(1)),
            ..Default::default()
        },
        t0,
    );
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
}
