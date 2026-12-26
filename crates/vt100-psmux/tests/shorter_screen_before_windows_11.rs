// The rule in shorter_screen_keeps_history.rs was measured on Windows 11. An
// older console may drop rows by another rule, and a guess could show a line
// twice. So there a size change moves nothing into the history, as before.
//
// `keep_dropped_rows` holds for the whole process, so this is one test in a
// file of its own.

#[test]
fn a_size_change_moves_nothing_into_the_history() {
    vt100_psmux::keep_dropped_rows(false);
    let mut p = vt100_psmux::Parser::new(30, 100, 1000);
    for n in 1..=60 {
        p.process(format!("LINE {n:04}\r\n").as_bytes());
    }
    let before = p.screen().scrollback_filled();
    assert_eq!(before, 31, "precondition: these lines scrolled off");

    p.screen_mut().set_size(27, 100);
    p.screen_mut().set_size(14, 33);
    assert_eq!(p.screen().scrollback_filled(), before, "main screen");

    p.process(b"\x1b[?1049h");
    p.screen_mut().set_size(10, 33);
    p.process(b"\x1b[?1049l");
    assert_eq!(p.screen().scrollback_filled(), before, "covered screen");
    assert_eq!(p.screen().size(), (10, 33));
}
