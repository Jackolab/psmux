// Which Windows gets the rule for rows that leave a shorter pane.
//
// The rule was measured on Windows 11 (see
// crates/vt100-psmux/tests/shorter_screen_keeps_history.rs). Windows 10 and an
// unknown Windows keep the behaviour they had.

use super::*;

#[test]
fn only_windows_11_and_newer_keep_the_rows_a_shorter_pane_drops() {
    let kept = |build| console_drops_rows_from_the_top(Some(build));
    assert_eq!([19045, 20348, 21999].map(kept), [false; 3], "Windows 10, Server 2022");
    assert_eq!([22000, 26100, 26300].map(kept), [true; 3], "Windows 11");
    assert_eq!(console_drops_rows_from_the_top(None), !cfg!(windows), "build not read");
}
