// A session name may start with `%` or `@` (Tenax stores `#work` as
// `%23work`). Only a number after the sign makes it a pane or window id.
use super::*;

#[test]
fn a_sign_without_a_number_names_a_session() {
    for name in ["%23work", "%2Ecfg", "%x", "@dev", "@2x", "%", "@"] {
        for target in [name.to_string(), format!("={name}"), format!("={name}:")] {
            let pt = parse_target(&target);
            assert_eq!(pt.session.as_deref(), Some(name), "{target}");
            assert_eq!((pt.window, pt.pane), (None, None), "{target}");
        }
    }
}

#[test]
fn window_and_pane_parts_survive_an_id_like_name() {
    for name in ["%23work", "@dev", "%5", "@2"] {
        let pt = parse_target(&format!("={name}:3.%7"));
        assert_eq!(pt.session.as_deref(), Some(name));
        assert_eq!((pt.window, pt.window_is_id), (Some(3), false), "{name}");
        assert_eq!((pt.pane, pt.pane_is_id), (Some(7), true), "{name}");
    }
}

#[test]
fn a_number_is_still_an_id() {
    let pt = parse_target("%5");
    assert_eq!((pt.session, pt.pane, pt.pane_is_id), (None, Some(5), true));
    let pt = parse_target("@2.%3");
    assert_eq!((pt.session, pt.window, pt.window_is_id), (None, Some(2), true));
    assert_eq!((pt.pane, pt.pane_is_id), (Some(3), true));
}
