// A pane that got fewer rows lost the top rows of its screen: they were in
// neither the history nor the screen.
//
// The rule below was measured on Windows 11 build 10.0.26300, on 2026-12-26,
// with PowerShell 5.1 straight on a pseudo console (CreatePseudoConsole flags
// 0x6 and 0xE, the two psmux uses), by reading what it sent after each
// ResizePseudoConsole. Measure again if a Windows update breaks this.
// Not measured on Windows 10: its older console may drop rows by another rule.
// psmux leaves the rule off there, see shorter_screen_before_windows_11.rs.
//
// 1. After every size change Windows repaints the whole screen from the top
//    left: ESC[H, each row, ESC[K for the empty rest.
// 2. used = the last row with text, or the cursor's row if that is lower.
//    It drops `used - new height` rows from the top. So empty rows below the
//    text go first.
//      30 to 27 rows, 60 lines and a prompt: the top 3 rows go.
//      20 to 4 rows, 5 lines and a prompt: the top 2 rows go.
// 3. The cursor's row never goes. With the cursor in row 2 of 29 used rows,
//    30 to 27 rows drops 1 row from the top and 1 from the bottom.
// 4. A new width wraps long lines again before rule 2 counts.
//      100x30 to 40x20, 14 lines of 80 columns: 29 rows, the top 9 go, which
//      is four lines and the first half of the fifth.
// 5. A taller screen gets empty rows at the bottom. Dropped rows are never
//    sent again.
// 6. While the alternate screen is in use, the main screen keeps its size.
//    Windows changes it when the alternate screen ends, then repaints it.
//
// The `repaint` calls below replay that.

fn parser(rows: u16, cols: u16, history: usize) -> vt100_psmux::Parser {
    vt100_psmux::Parser::new(rows, cols, history)
}

fn line(n: usize) -> String {
    format!("LINE {n:04}")
}

/// Print lines `from..=to`, each with a line end.
fn print(p: &mut vt100_psmux::Parser, from: usize, to: usize) {
    for n in from..=to {
        p.process(line(n).as_bytes());
        p.process(b"\r\n");
    }
}

/// What Windows sends after a size change: these rows, then empty ones.
fn repaint(p: &mut vt100_psmux::Parser, shown: &[String], cursor: (u16, u16)) {
    let (rows, _) = p.screen().size();
    let mut out = String::from("\x1b[?25l\x1b[H");
    for r in 0..usize::from(rows) {
        if r > 0 {
            out.push_str("\r\n");
        }
        if let Some(text) = shown.get(r) {
            out.push_str(text);
        }
        out.push_str("\x1b[K");
    }
    out.push_str(&format!("\x1b[{};{}H\x1b[?25h", cursor.0, cursor.1));
    p.process(out.as_bytes());
}

/// The rows in the history, oldest first.
fn history(p: &mut vt100_psmux::Parser) -> Vec<String> {
    let (_, cols) = p.screen().size();
    let filled = p.screen().scrollback_filled();
    let mut rows = Vec::new();
    for offset in (1..=filled).rev() {
        p.screen_mut().set_scrollback(offset);
        rows.push(p.screen().rows(0, cols).next().unwrap());
    }
    p.screen_mut().set_scrollback(0);
    rows
}

fn screen(p: &vt100_psmux::Parser) -> Vec<String> {
    let (_, cols) = p.screen().size();
    p.screen().rows(0, cols).collect()
}

/// Every numbered line in the history and on the screen, in order.
fn all_lines(p: &mut vt100_psmux::Parser) -> Vec<String> {
    let mut rows = history(p);
    rows.extend(screen(p));
    rows.retain(|r| r.starts_with("LINE"));
    rows
}

fn lines(from: usize, to: usize) -> Vec<String> {
    (from..=to).map(line).collect()
}

#[test]
fn rows_dropped_from_the_top_go_into_the_history_once() {
    let mut p = parser(30, 100, 1000);
    print(&mut p, 1, 60);
    p.screen_mut().set_size(27, 100);
    assert_eq!(all_lines(&mut p), lines(1, 60), "before the repaint");
    repaint(&mut p, &lines(35, 60), (27, 1));
    assert_eq!(all_lines(&mut p), lines(1, 60), "after the repaint");
}

#[test]
fn shorter_and_taller_again_many_times_keeps_each_line_once() {
    let mut p = parser(30, 100, 1000);
    print(&mut p, 1, 60);
    for _ in 0..5 {
        p.screen_mut().set_size(27, 100);
        repaint(&mut p, &lines(35, 60), (27, 1));
        p.screen_mut().set_size(30, 100);
        repaint(&mut p, &lines(35, 60), (27, 1));
    }
    assert_eq!(all_lines(&mut p), lines(1, 60));
}

#[test]
fn quick_changes_with_one_repaint_at_the_end_keep_each_line_once() {
    let mut p = parser(30, 100, 1000);
    print(&mut p, 1, 60);
    for rows in [27, 20, 24, 14, 30, 14] {
        p.screen_mut().set_size(rows, 100);
    }
    repaint(&mut p, &lines(48, 60), (14, 1));
    assert_eq!(all_lines(&mut p), lines(1, 60));
}

#[test]
fn empty_rows_below_the_text_go_first() {
    let mut p = parser(30, 100, 1000);
    print(&mut p, 1, 5);
    p.screen_mut().set_size(20, 100);
    assert_eq!(p.screen().scrollback_filled(), 0);
    p.screen_mut().set_size(4, 100);
    assert_eq!(history(&mut p), lines(1, 2));
    assert_eq!(all_lines(&mut p), lines(1, 5));
    assert_eq!(p.screen().cursor_position(), (3, 0));
}

#[test]
fn text_below_the_cursor_stays_and_the_top_goes() {
    let mut p = parser(30, 100, 1000);
    print(&mut p, 1, 29);
    p.process(b"\x1b[10;1H");
    p.screen_mut().set_size(27, 100);
    assert_eq!(history(&mut p), lines(1, 2));
    assert_eq!(screen(&p), lines(3, 29));
    assert_eq!(p.screen().cursor_position(), (7, 0));
}

#[test]
fn the_row_with_the_cursor_never_goes() {
    let mut p = parser(30, 100, 1000);
    print(&mut p, 1, 29);
    p.process(b"\x1b[2;1H");
    p.screen_mut().set_size(27, 100);
    assert_eq!(history(&mut p), lines(1, 1));
    assert_eq!(p.screen().cursor_position(), (0, 0));
}

#[test]
fn a_full_screen_program_puts_nothing_into_the_history() {
    let mut p = parser(30, 100, 1000);
    print(&mut p, 1, 60);
    let before = p.screen().scrollback_filled();
    p.process(b"\x1b[?1049h\x1b[H");
    print(&mut p, 901, 929);
    p.screen_mut().set_size(27, 100);
    assert_eq!(p.screen().scrollback_filled(), before);
    p.screen_mut().set_size(30, 100);
    // Windows changes the covered screen only when the program ends, so at the
    // old size nothing of it was dropped.
    p.process(b"\x1b[?1049l");
    repaint(&mut p, &lines(32, 60), (30, 1));
    assert_eq!(all_lines(&mut p), lines(1, 60));
}

#[test]
fn the_covered_screen_gets_its_new_size_when_the_program_ends() {
    let mut p = parser(30, 100, 1000);
    print(&mut p, 1, 60);
    p.process(b"\x1b[?1049h\x1b[HMENU");
    p.screen_mut().set_size(27, 100);
    assert_eq!(p.screen().size(), (27, 100));
    p.process(b"\x1b[?1049l");
    assert_eq!(p.screen().size(), (27, 100));
    repaint(&mut p, &lines(35, 60), (27, 1));
    assert_eq!(all_lines(&mut p), lines(1, 60));
}

#[test]
fn a_reset_inside_a_full_screen_program_keeps_the_new_size() {
    let mut p = parser(30, 100, 1000);
    p.process(b"\x1b[?1049h");
    p.screen_mut().set_size(27, 80);
    p.process(b"\x1bc");
    assert_eq!(p.screen().size(), (27, 80));
}

#[test]
fn a_full_history_drops_its_oldest_lines() {
    let mut p = parser(30, 100, 10);
    print(&mut p, 1, 60);
    assert_eq!(history(&mut p), lines(22, 31));
    p.screen_mut().set_size(27, 100);
    assert_eq!(history(&mut p), lines(25, 34));
}

#[test]
fn no_history_keeps_none() {
    let mut p = parser(30, 100, 0);
    print(&mut p, 1, 60);
    p.screen_mut().set_size(27, 100);
    assert_eq!(p.screen().scrollback_filled(), 0);
}

#[test]
fn a_narrower_screen_counts_the_rows_of_wrapped_lines() {
    // 26 lines and a 41 column prompt fill 27 of 30 rows. At 33 columns the
    // prompt needs two rows, so one line has to go.
    let mut p = parser(30, 100, 1000);
    print(&mut p, 35, 60);
    let prompt = format!("{}> ", "p".repeat(39));
    p.process(prompt.as_bytes());
    p.screen_mut().set_size(27, 33);
    assert_eq!(history(&mut p), lines(35, 35));
    let mut shown = lines(36, 60);
    shown.push(prompt);
    let mut out = String::from("\x1b[H");
    out.push_str(&shown.join("\x1b[K\r\n"));
    out.push_str("\x1b[K");
    p.process(out.as_bytes());
    assert_eq!(all_lines(&mut p), lines(35, 60));
}

#[test]
fn a_line_cut_between_history_and_screen_is_one_line_when_copied() {
    // 14 lines of 80 columns and the cursor's row are 29 rows at 40 columns.
    // With 20 rows, 9 go: four whole lines and the first half of the fifth.
    let long = |n: usize| format!("{} {}", line(n), "x".repeat(70));
    let mut p = parser(30, 100, 1000);
    for n in 1..=14 {
        p.process(long(n).as_bytes());
        p.process(b"\r\n");
    }
    p.screen_mut().set_size(20, 40);
    let filled = p.screen().scrollback_filled();
    assert_eq!(filled, 9);
    let mut out = String::from("\x1b[H");
    out.push_str(&"x".repeat(40));
    out.push_str("\r\n");
    for n in 6..=14 {
        out.push_str(&long(n));
        out.push_str("\r\n");
    }
    out.push_str("\x1b[K");
    p.process(out.as_bytes());

    p.screen_mut().set_scrollback(filled);
    let copied = p.screen().contents_between(0, 0, 10, 0);
    let want: Vec<String> = (1..=5).map(long).collect();
    assert_eq!(copied.trim_end(), want.join("\n"));
}

#[test]
fn a_wide_character_that_does_not_fit_moves_to_the_next_row() {
    // Three columns and a wide character per group; at 4 columns each group
    // needs its own row and nothing may be lost.
    let mut p = parser(4, 10, 100);
    p.process("abc\u{4F60}def\u{4F60}\r\n1\r\n2\r\n".as_bytes());
    p.screen_mut().set_size(3, 4);
    let kept = history(&mut p);
    assert_eq!(kept.concat(), "abc\u{4F60}def\u{4F60}"[..kept.concat().len()]);
    assert!(!kept.is_empty());
}

#[test]
fn a_one_column_screen_does_not_hang_on_a_wide_character() {
    let mut p = parser(4, 10, 100);
    p.process("\u{4F60}\u{4F60}\r\n1\r\n2\r\n".as_bytes());
    p.screen_mut().set_size(2, 1);
    assert_eq!(p.screen().size(), (2, 1));
}

#[test]
fn a_view_into_the_history_stays_on_its_lines() {
    let mut p = parser(30, 100, 1000);
    print(&mut p, 1, 60);
    p.screen_mut().set_scrollback(10);
    let top = p.screen().rows(0, 100).next().unwrap();
    p.screen_mut().set_size(27, 100);
    assert_eq!(p.screen().rows(0, 100).next().unwrap(), top);
}
