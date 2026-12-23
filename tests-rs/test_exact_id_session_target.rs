// `kill-session -t =$3` reached the right server and killed nothing: the
// server compares the target with names only, and the client gave up after 5 s.
use super::*;

#[test]
fn an_exact_id_reaches_kill_session_as_the_name() {
    for command in ["kill-session", "kill-ses"] {
        assert_eq!(server_target(command, "=$3", "ns__%23work", false), "ns__%23work");
        assert_eq!(server_target(command, "$3", "ns__%23work", false), "ns__%23work");
        assert_eq!(server_target(command, "=work", "work", false), "=work");
        assert_eq!(server_target(command, "=$x", "$x", false), "=$x");
    }
}

#[test]
fn other_targets_stay_as_they_were() {
    // An older server resolves `=$3:` itself, but reads `%23work:` as an id.
    assert_eq!(server_target("send-keys", "=$3:", "%23work", true), "=$3:");
    assert_eq!(server_target("set-option", "=$3", "%23work", false), "=$3");
    assert_eq!(server_target("send-keys", "$3:1.2", "work", true), "work:1.2");
    assert_eq!(server_target("send-keys", "$3", "work", true), "work:");
}
