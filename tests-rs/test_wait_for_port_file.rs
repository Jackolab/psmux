// How long a started session is waited for from inside psmux.
//
// The started server may first wait KILL_SERVER_HOLD for a closing session of
// the same name. Whoever waits for it has to wait longer, or the person reads
// "failed to create session" and the session starts a moment later.
//
// The pause is a parameter and counts the time, so no test waits.

use super::*;
use std::cell::Cell;

#[test]
fn a_session_that_waited_for_a_closing_one_still_counts_as_started() {
    let passed = Cell::new(Duration::ZERO);
    // The longest wait for the name, then a second for the start itself.
    let started = crate::warm_pane_sync::KILL_SERVER_HOLD + Duration::from_secs(1);

    let found = wait_for_port_file_with(|| passed.get() >= started, || true, || passed.set(passed.get() + PORT_FILE_STEP));

    assert!(found, "given up after {:?}, the session starts after {:?}", passed.get(), started);
}

#[test]
fn the_wait_ends_when_the_started_server_is_gone() {
    let pauses = Cell::new(0);

    let found = wait_for_port_file_with(|| false, || pauses.get() < 3, || pauses.set(pauses.get() + 1));

    assert!(!found);
    assert_eq!(pauses.get(), 3, "the wait went on after the server had ended");
}
