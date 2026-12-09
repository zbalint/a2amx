use super::*;

#[test]
fn viewer_blocks_batches_and_ignores_focus_report_for_idle_clock() {
    let t0 = Instant::now();
    let mut model = test_model(false, 0, true, None, t0);
    let expected_marker = viewer::marker(80, 24);
    let expected_overlay = viewer::overlay(80, 22, 0, 0x02);
    assert_eq!(
        model.step(b"a", 0, t0),
        Step {
            consumed: 1,
            intents: vec![
                Intent::Output(expected_marker.clone()),
                Intent::Output(expected_overlay.clone()),
            ],
        }
    );

    let read = b"a\x1b[<0;10;5Mb";
    assert_eq!(
        model.step(read, 0, t0),
        Step {
            consumed: 1,
            intents: vec![
                Intent::Output(expected_marker.clone()),
                Intent::Output(expected_overlay.clone()),
            ],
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
            intents: vec![
                Intent::Output(expected_marker.clone()),
                Intent::Output(expected_overlay),
            ],
        }
    );
    assert_eq!(
        model.step(b"\x1b[I", 0, t0),
        Step {
            consumed: 3,
            intents: vec![],
        }
    );

    let mut idle_model = test_model(false, 0, false, Some(Duration::from_secs(1)), t0);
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
            Intent::Output(expected_marker),
        ]
    );

    let mut active_model = test_model(false, 0, false, Some(Duration::from_secs(1)), t0);
    assert_eq!(
        active_model.step(b"a", 0, t0 + Duration::from_millis(900)),
        Step {
            consumed: 1,
            intents: vec![Intent::Forward(b"a".to_vec())],
        }
    );
    assert_eq!(active_model.on_tick(t0 + Duration::from_secs(1)), vec![]);
}
