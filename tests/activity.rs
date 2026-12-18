use std::time::{Duration, Instant};

use a2amx::activity::{Thresholds, Tracker};

struct Timeline {
    base: Instant,
    tracker: Tracker,
}

fn timeline(working_after: Option<u64>, idle_after: Option<u64>) -> Timeline {
    Timeline {
        base: Instant::now(),
        tracker: Tracker::new(Thresholds {
            working_after: working_after.map(Duration::from_secs),
            idle_after: idle_after.map(Duration::from_secs),
        }),
    }
}

impl Timeline {
    fn observe(&mut self, seconds: u64, working: bool) -> Option<bool> {
        self.tracker
            .observe(self.base + Duration::from_secs(seconds), working)
    }
}

#[test]
fn idle_baseline_waits_for_idle_threshold_and_stays_silent() {
    let mut timeline = timeline(Some(120), Some(30));

    for seconds in 0..=40 {
        assert_eq!(
            timeline.observe(seconds, false),
            None,
            "idle baseline at t={seconds}s",
        );
    }
}

#[test]
fn working_transition_repeats_until_announced() {
    let mut timeline = timeline(Some(120), Some(30));
    assert_eq!(timeline.observe(0, false), None);
    assert_eq!(timeline.observe(30, false), None);
    assert_eq!(timeline.observe(40, true), None);
    assert_eq!(timeline.observe(159, true), None);
    assert_eq!(timeline.observe(160, true), Some(true));
    assert_eq!(timeline.observe(161, true), Some(true));
    timeline.tracker.announced(true);
    assert_eq!(timeline.observe(162, true), None);
}

#[test]
fn idle_transition_repeats_until_announced() {
    let mut timeline = timeline(Some(120), Some(30));
    assert_eq!(timeline.observe(0, true), None);
    assert_eq!(timeline.observe(120, true), None);
    timeline.tracker.announced(true);
    assert_eq!(timeline.observe(200, false), None);
    assert_eq!(timeline.observe(229, false), None);
    assert_eq!(timeline.observe(230, false), Some(false));
    timeline.tracker.announced(false);
    assert_eq!(timeline.observe(231, false), None);
}

#[test]
fn short_working_flap_coalesces_back_to_announced_idle() {
    let mut timeline = timeline(Some(120), Some(30));
    assert_eq!(timeline.observe(0, false), None);
    assert_eq!(timeline.observe(30, false), None);
    timeline.tracker.announced(false);
    assert_eq!(timeline.observe(300, true), None);
    assert_eq!(timeline.observe(350, true), None);
    assert_eq!(timeline.observe(351, false), None);
    assert_eq!(timeline.observe(381, false), None);
}

#[test]
fn disabled_working_direction_advances_reference_silently() {
    let mut timeline = timeline(None, Some(30));
    assert_eq!(timeline.observe(0, true), None);
    assert_eq!(timeline.observe(100, false), None);
    assert_eq!(timeline.observe(130, false), Some(false));
    timeline.tracker.announced(false);
    assert_eq!(timeline.observe(135, true), None);
    assert_eq!(timeline.observe(165, false), None);
    assert_eq!(timeline.observe(195, false), Some(false));
}

#[test]
fn disabled_idle_direction_advances_reference_silently() {
    let mut timeline = timeline(Some(120), None);
    assert_eq!(timeline.observe(0, false), None);
    assert_eq!(timeline.observe(50, true), None);
    assert_eq!(timeline.observe(170, true), Some(true));
    timeline.tracker.announced(true);
    assert_eq!(timeline.observe(180, false), None);
    assert_eq!(timeline.observe(230, true), None);
    assert_eq!(timeline.observe(350, true), Some(true));
}

#[test]
fn pending_idle_notice_survives_unsettled_working_observation() {
    let mut timeline = timeline(Some(120), Some(30));
    assert_eq!(timeline.observe(0, true), None);
    assert_eq!(timeline.observe(120, true), None);
    timeline.tracker.announced(true);
    assert_eq!(timeline.observe(130, false), None);
    assert_eq!(timeline.observe(160, false), Some(false));
    assert_eq!(timeline.observe(190, true), Some(false));
}

#[test]
fn returning_to_reference_before_announcement_cancels_notice() {
    let mut timeline = timeline(Some(120), Some(30));
    assert_eq!(timeline.observe(0, true), None);
    assert_eq!(timeline.observe(120, true), None);
    timeline.tracker.announced(true);
    assert_eq!(timeline.observe(130, false), None);
    assert_eq!(timeline.observe(160, false), Some(false));
    assert_eq!(timeline.observe(200, true), Some(false));
    assert_eq!(timeline.observe(320, true), None);
}
