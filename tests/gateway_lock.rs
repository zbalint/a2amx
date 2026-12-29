#![allow(clippy::expect_used, clippy::unwrap_used)]

//! Runs alone so no sibling test forks a child that holds a copy of the lock descriptor
//! between fork and exec after the parent drops it.

use a2amx::gateway_proc::{self, LockError, State};
use tempfile::tempdir;

#[test]
fn lock_is_exclusive_and_state_reports_holder() {
    let home = tempdir().unwrap();
    let first = gateway_proc::acquire(home.path()).unwrap();
    assert!(matches!(
        gateway_proc::state(home.path()).unwrap(),
        State::Running { .. }
    ));
    assert!(matches!(
        gateway_proc::acquire(home.path()),
        Err(LockError::Held)
    ));
    drop(first);
    assert!(gateway_proc::acquire(home.path()).is_ok());
}
