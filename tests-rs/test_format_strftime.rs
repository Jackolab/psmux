//! The status line's strftime and tmux's ctime time, on one fixed instant
//! and offset: the strings tmux shows, whichever date crate formats them.
use super::*;

/// Saturday 7 March 2026, 14:05:09.042 at UTC+1.
fn at() -> chrono::DateTime<chrono::FixedOffset> {
    use chrono::TimeZone;
    chrono::FixedOffset::east_opt(3600).unwrap()
        .with_ymd_and_hms(2026, 3, 7, 14, 5, 9).unwrap()
        + chrono::Duration::milliseconds(42)
}

fn expand(fmt: &str) -> Option<String> {
    strftime_at(fmt, &at())
}

#[test]
fn the_tmux_fields_render_as_tmux_shows_them() {
    let cases = [
        ("%H", "14"), ("%M", "05"), ("%S", "09"), ("%d", "07"), ("%m", "03"),
        ("%Y", "2026"), ("%y", "26"), ("%a", "Sat"), ("%A", "Saturday"),
        ("%b", "Mar"), ("%B", "March"), ("%e", " 7"), ("%p", "PM"), ("%I", "02"),
        ("%j", "066"), ("%D", "03/07/26"), ("%F", "2026-03-07"), ("%T", "14:05:09"),
        ("%R", "14:05"), ("%-d", "7"), ("%k", "14"), ("%l", " 2"), ("%s", "1772888709"),
    ];
    for (fmt, want) in cases {
        assert_eq!(expand(fmt).as_deref(), Some(want), "{fmt}");
    }
}

#[test]
fn the_default_status_right_shows_time_and_date() {
    assert_eq!(expand("%H:%M %d-%b-%y").as_deref(), Some("14:05 07-Mar-26"));
}

#[test]
fn the_locale_fields_render_as_tmux_does_in_the_c_locale() {
    let cases = [
        ("%c", "Sat Mar  7 14:05:09 2026"), ("%x", "03/07/26"),
        ("%r", "02:05:09 PM"), ("%v", " 7-Mar-2026"), ("%%c %c", "%c Sat Mar  7 14:05:09 2026"),
    ];
    for (fmt, want) in cases {
        assert_eq!(expand(fmt).as_deref(), Some(want), "{fmt}");
    }
}

#[test]
fn a_doubled_percent_is_one_literal_percent() {
    assert_eq!(expand("100%% at %H").as_deref(), Some("100% at 14"));
}

#[test]
fn a_percent_inside_an_expanded_variable_stays_as_typed() {
    let title = escape_strftime_percent("50%d done");
    assert_eq!(expand(&format!("{title} %H")).as_deref(), Some("50%d done 14"));
}

#[test]
fn an_unknown_or_cut_specifier_is_none_not_a_panic() {
    assert_eq!(expand("%! %H"), None);
    assert_eq!(expand("ends in %"), None);
}

#[test]
fn ctime_pads_a_one_digit_day_with_a_space() {
    assert_eq!(ctime_at(&at()), "Sat Mar  7 14:05:09 2026");
}

#[test]
fn a_log_stamp_keeps_milliseconds() {
    assert_eq!(expand("%H:%M:%S%.3f").as_deref(), Some("14:05:09.042"));
}
