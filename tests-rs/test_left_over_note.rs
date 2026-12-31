// A command that sees a server without a `.port` file does not end it at once:
// it may be a server of an older psmux in the middle of a normal close.

use super::*;
use std::collections::HashMap;
use std::path::PathBuf;

const SECOND: u64 = 10_000_000;
const START: u64 = 1_000 * SECOND;

fn dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("psmux_left_{}_{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(d.join("servers")).unwrap();
    d
}

fn owned(pid: u32, creation: u64) -> HashMap<u32, Option<u64>> {
    HashMap::from([(pid, Some(creation))])
}

#[test]
fn a_left_over_is_ended_by_a_later_command_not_by_the_first() {
    let d = dir("later");
    let o = owned(7, 100);
    assert!(seen_long_ago(&d, &[7], &o, START).is_empty(), "ended at first sight");
    assert!(seen_long_ago(&d, &[7], &o, START + 9 * SECOND).is_empty(), "ended inside the longest close");
    assert_eq!(seen_long_ago(&d, &[7], &o, START + 10 * SECOND), vec![7]);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_server_that_is_listed_again_starts_anew() {
    let d = dir("healed");
    let o = owned(7, 100);
    seen_long_ago(&d, &[7], &o, START);
    seen_long_ago(&d, &[], &o, START + 5 * SECOND);
    assert!(!d.join("servers").join("7.left").exists(), "the note stays after the server is listed again");
    assert!(seen_long_ago(&d, &[7], &o, START + 60 * SECOND).is_empty(), "an old note counted for a new sight");
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_note_counts_only_for_the_process_it_names() {
    let d = dir("reuse");
    seen_long_ago(&d, &[7], &owned(7, 100), START);
    assert!(seen_long_ago(&d, &[7], &owned(7, 200), START + 60 * SECOND).is_empty(), "a reused pid took over the note");
    assert_eq!(seen_long_ago(&d, &[7], &owned(7, 200), START + 70 * SECOND), vec![7]);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_clock_set_back_does_not_keep_a_left_over() {
    let d = dir("clock");
    let o = owned(7, 100);
    seen_long_ago(&d, &[7], &o, START + 3600 * SECOND);
    assert!(seen_long_ago(&d, &[7], &o, START).is_empty());
    assert_eq!(seen_long_ago(&d, &[7], &o, START + 10 * SECOND), vec![7]);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn a_note_is_not_read_as_a_marker() {
    let d = dir("marker");
    seen_long_ago(&d, &[7], &owned(7, 100), START);
    assert!(d.join("servers").join("7.left").exists());
    assert!(read_owned_server_pids(&d).is_empty(), "the note claims a server");
    let _ = std::fs::remove_dir_all(&d);
}
