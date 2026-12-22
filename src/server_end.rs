//! Why this server ended, written down for the program that watches it.
//!
//! A server holds one session, so a watcher that sees the process go has to
//! know whether somebody ended the session or the server crashed. The exit
//! code cannot say: `kill-server` and `exit` in the last pane both give 0.
//! So the server leaves one small file, `<data dir>/ended/<pid>-<born>`:
//!
//!     pid 4711
//!     born 134423930871444094
//!     reason last-window
//!     shell 0
//!     requested 0
//!
//! `born` is the process creation time that `.pid` files carry too: a pid
//! alone can be used again. `shell` and `requested` count for `panic`: a pane's
//! program was still running, and an end had already begun. No name and no
//! content is ever in it. The reader deletes the file it has read; what no one
//! reads goes after a day. A failed write changes nothing for the server.

use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reason {
    /// The last window closed: its program ended, or a kill of the pane or
    /// the window.
    LastWindow,
    KillSession,
    KillServer,
    /// The last client left under `destroy-unattached`.
    DestroyUnattached,
    Panic,
}

impl Reason {
    fn word(self) -> &'static str {
        match self {
            Reason::LastWindow => "last-window",
            Reason::KillSession => "kill-session",
            Reason::KillServer => "kill-server",
            Reason::DestroyUnattached => "destroy-unattached",
            Reason::Panic => "panic",
        }
    }
}

const KEEP: Duration = Duration::from_secs(24 * 60 * 60);

/// What the panic hook may read: it runs on any thread, with no access to the
/// server's state.
struct State {
    /// The registry name of this server now. `None` until it owns one.
    base: Option<String>,
    /// The programs of its panes.
    shells: Vec<u32>,
    /// An end has begun, and whether its note is on disk.
    begun: Option<bool>,
}

static STATE: Mutex<State> = Mutex::new(State { base: None, shells: Vec::new(), begun: None });

/// The state, also after a panic of the thread that held it. The hook runs on
/// the thread that panicked, so the lock is never held across code that can.
fn state() -> std::sync::MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

/// This server is registered as `base` from here on.
pub(crate) fn set_base(base: &str) {
    state().base = Some(base.to_string());
}

/// The pids of the pane programs, as of this pass of the server loop.
pub(crate) fn set_shells(pids: impl Iterator<Item = u32>) {
    let mut s = state();
    s.shells.clear();
    s.shells.extend(pids);
}

fn dir() -> Option<PathBuf> {
    crate::paths::psmux_dir_opt().map(|d| Path::new(&d).join("ended"))
}

/// Note that this server ends for `reason`. The first reason stays: what a
/// teardown runs into is not why it began.
pub(crate) fn note(reason: Reason) {
    if state().begun.is_some() {
        return;
    }
    let written = dir().is_some_and(|d| write_note(&d, reason, false, false).is_ok());
    state().begun = Some(written);
}

/// The panic of the server loop. A note of an end that had begun stays.
fn note_panic(dir: &Path) {
    let (begun, shells) = {
        let s = state();
        (s.begun, s.shells.clone())
    };
    if begun == Some(true) {
        return;
    }
    let shell = shells.into_iter().any(crate::platform::process_is_alive);
    let _ = write_note(dir, Reason::Panic, shell, begun.is_some());
}

fn write_note(dir: &Path, reason: Reason, shell: bool, requested: bool) -> std::io::Result<()> {
    let pid = std::process::id();
    // Without a creation time no reader could trust the pid.
    let born = crate::platform::process_kill::process_creation_time(pid)
        .ok_or(std::io::ErrorKind::Unsupported)?;
    write_note_as(dir, pid, born, reason, shell, requested)
}

/// A temporary name first, so a reader never sees half a note.
fn write_note_as(
    dir: &Path,
    pid: u32,
    born: u64,
    reason: Reason,
    shell: bool,
    requested: bool,
) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let path = dir.join(format!("{pid}-{born}"));
    let part = path.with_extension("part");
    let body = format!(
        "pid {pid}\nborn {born}\nreason {}\nshell {}\nrequested {}\n",
        reason.word(),
        u8::from(shell),
        u8::from(requested),
    );
    std::fs::write(&part, body)?;
    std::fs::rename(&part, &path)
}

/// Drop the notes nobody read within a day.
pub(crate) fn sweep() {
    if let Some(d) = dir() {
        sweep_at(&d, SystemTime::now());
    }
}

fn sweep_at(dir: &Path, now: SystemTime) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let age = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| now.duration_since(t).ok());
        if age.is_some_and(|a| a > KEEP) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// What a panic does to the server's files. Only a panic of the server loop
/// ends the process: then the note is written and the registry entry goes, so
/// no client finds a dead server. After a panic of any other thread the
/// session runs on, and its files are the only way to reach it.
pub(crate) fn on_panic(server_loop: bool, data: &Path) {
    if !server_loop {
        return;
    }
    note_panic(&data.join("ended"));
    let base = state().base.clone();
    if let Some(base) = base {
        crate::session::remove_session_registry_files(&data.join(format!("{base}.port")));
    }
}

#[cfg(test)]
#[path = "../tests-rs/test_server_end_note.rs"]
mod tests;
