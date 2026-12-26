use super::*;

#[test]
fn activity_age_preserves_same_state_and_resets_on_transition() {
    use a2amx::session::observe_activity;
    use a2amx::wire::Activity::{Idle, Working};
    use std::time::Instant;

    let t0 = Instant::now();
    let mut slot = None;
    assert_eq!(observe_activity(&mut slot, Idle, t0), Duration::ZERO);
    assert_eq!(slot, Some((Idle, t0)));
    assert_eq!(
        observe_activity(&mut slot, Idle, t0 + Duration::from_secs(5)),
        Duration::from_secs(5)
    );
    assert_eq!(slot, Some((Idle, t0)));
    let changed = t0 + Duration::from_secs(7);
    assert_eq!(
        observe_activity(&mut slot, Working, changed),
        Duration::ZERO
    );
    assert_eq!(slot, Some((Working, changed)));
    assert_eq!(
        observe_activity(&mut slot, Working, t0 + Duration::from_secs(9)),
        Duration::from_secs(2)
    );
    assert_eq!(observe_activity(&mut slot, Working, t0), Duration::ZERO);
    assert_eq!(slot, Some((Working, changed)));
}

#[test]
fn duration_display_floors_at_unit_boundaries() {
    for (seconds, expected) in [
        (0, "1s"),
        (1, "1s"),
        (59, "59s"),
        (60, "1m"),
        (3599, "59m"),
        (3600, "1h"),
        (90000, "25h"),
    ] {
        assert_eq!(
            a2amx::messaging::display_duration(Duration::from_secs(seconds)),
            expected
        );
    }
}
