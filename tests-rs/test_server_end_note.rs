use super::*;

/// The state is the process's own, so these tests take turns.
static TURN: Mutex<()> = Mutex::new(());

struct Dir(PathBuf);

impl Dir {
    fn new(tag: &str) -> Self {
        let d = std::env::temp_dir().join(format!("psmux-end-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Dir(d)
    }

    fn files(&self) -> Vec<String> {
        let mut v: Vec<String> = std::fs::read_dir(&self.0)
            .map(|rd| rd.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect())
            .unwrap_or_default();
        v.sort();
        v
    }

    /// A registry entry for `base`.
    fn register(&self, base: &str) {
        for ext in ["port", "key", "pid", "sid"] {
            std::fs::write(self.0.join(format!("{base}.{ext}")), "1").unwrap();
        }
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn reset(base: &str, begun: Option<bool>, shells: Vec<u32>) -> std::sync::MutexGuard<'static, ()> {
    let turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    *state() = State { base: Some(base.into()), shells, begun };
    turn
}

/// The whole file: the reader's contract, and no session name in it.
#[test]
fn a_note_holds_the_identity_and_the_reason() {
    let d = Dir::new("whole");
    write_note_as(&d.0, 11, 22, Reason::KillServer, false, false).unwrap();
    assert_eq!(d.files(), ["11-22"]);
    let body = std::fs::read_to_string(d.0.join("11-22")).unwrap();
    assert_eq!(body, "pid 11\nborn 22\nreason kill-server\nshell 0\nrequested 0\n");
    let words = [Reason::LastWindow, Reason::KillSession, Reason::DestroyUnattached, Reason::Panic]
        .map(Reason::word);
    assert_eq!(words, ["last-window", "kill-session", "destroy-unattached", "panic"]);
}

/// A side thread's panic leaves the server running: its files stay, and no
/// note says it ended. They used to go, and the living session left the list.
#[test]
fn a_side_threads_panic_keeps_a_living_server_reachable() {
    let _turn = reset("ns__work", None, vec![]);
    let d = Dir::new("side");
    d.register("ns__work");
    let before = d.files();
    on_panic(false, &d.0);
    assert_eq!(d.files(), before);
}

/// The loop's panic takes the entry this server has now. The hook kept the
/// name from the start, so a claimed standby removed the next standby's files
/// and left its own.
#[cfg(windows)]
#[test]
fn a_panic_of_the_loop_takes_this_servers_own_entry() {
    let _turn = reset("ns____warm__", None, vec![std::process::id()]);
    let d = Dir::new("loop");
    d.register("ns__work");
    d.register("ns____warm__");
    set_base("ns__work");
    on_panic(true, &d.0);
    let left = d.files();
    assert!(!left.iter().any(|f| f.starts_with("ns__work.")), "{left:?}");
    assert_eq!(left.iter().filter(|f| f.starts_with("ns____warm__.")).count(), 4, "{left:?}");
    let notes: Vec<_> = std::fs::read_dir(d.0.join("ended")).unwrap().flatten().collect();
    assert_eq!(notes.len(), 1);
    let body = std::fs::read_to_string(notes[0].path()).unwrap();
    assert!(body.ends_with("reason panic\nshell 1\nrequested 0\n"), "{body}");
}

/// A panic while the server already ends does not turn it into a crash.
#[cfg(windows)]
#[test]
fn a_panic_during_a_requested_end_is_not_a_crash() {
    let d = Dir::new("ending");
    {
        let _turn = reset("ns__work", Some(true), vec![std::process::id()]);
        on_panic(true, &d.0);
        assert!(!d.0.join("ended").exists(), "the first note stays");
    }
    let _turn = reset("ns__work", Some(false), vec![std::process::id()]);
    on_panic(true, &d.0);
    let note = std::fs::read_dir(d.0.join("ended")).unwrap().flatten().next().unwrap();
    let body = std::fs::read_to_string(note.path()).unwrap();
    assert!(body.ends_with("shell 1\nrequested 1\n"), "the first note was not written: {body}");
}

/// Notes nobody read go after a day, younger ones wait for their reader.
#[test]
fn unread_notes_go_after_a_day() {
    let d = Dir::new("sweep");
    write_note_as(&d.0, 1, 2, Reason::LastWindow, false, false).unwrap();
    let hour = Duration::from_secs(3600);
    sweep_at(&d.0, SystemTime::now() + KEEP - hour);
    assert_eq!(d.files(), ["1-2"]);
    sweep_at(&d.0, SystemTime::now() + KEEP + hour);
    assert!(d.files().is_empty());
}
