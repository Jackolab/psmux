// kill-session ends the session that had the name when the command began.
//
// The close removes its registry files first, so a new session can take the
// name while the command still waits. The command looked the name up again on
// each try: it sent the next kill to the new session, or removed its port file.
//
// The servers here are listeners that speak the two lines the command uses.
// The change of hands happens in the command's own pause, so no test waits.

use super::*;
use std::io::BufRead;
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::mpsc::{channel, Receiver};

const NAME: &str = "work";

/// A data directory of its own, and the variables that a kill reads.
struct Place {
    dir: PathBuf,
    saved: Vec<(&'static str, Option<std::ffi::OsString>)>,
    _env: std::sync::MutexGuard<'static, ()>,
}

impl Place {
    fn new(tag: &str) -> Place {
        let env = crate::util::lock_test_env();
        let dir = std::env::temp_dir().join(format!("psmux-kill-{}-{}", tag, std::process::id()));
        std::fs::create_dir_all(&dir).expect("data directory");
        let vars = ["PSMUX_DATA_DIR", "PSMUX_TARGET_SESSION", "PSMUX_TARGET_FULL"];
        let saved = vars.map(|v| (v, std::env::var_os(v))).to_vec();
        std::env::set_var("PSMUX_DATA_DIR", &dir);
        std::env::set_var("PSMUX_TARGET_SESSION", NAME);
        std::env::remove_var("PSMUX_TARGET_FULL");
        Place { dir, saved, _env: env }
    }

    /// The name now belongs to the server with this port and key.
    fn register(&self, port: u16, key: &str) {
        std::fs::write(self.dir.join("work.key"), key).expect("key file");
        std::fs::write(self.dir.join("work.port"), port.to_string()).expect("port file");
    }

    fn port(&self) -> Option<String> {
        std::fs::read_to_string(self.dir.join("work.port")).ok()
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        for (var, value) in &self.saved {
            match value {
                Some(v) => std::env::set_var(var, v),
                None => std::env::remove_var(var),
            }
        }
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// A session server: answers `session-info` until its `kill-session`, which the receiver gets.
/// After that it refuses, as another program on the same port does. It keeps
/// listening because Windows answers a closed loopback port only after about two seconds.
fn server(key: &'static str) -> (u16, Receiver<()>) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind");
    let port = listener.local_addr().expect("address").port();
    let (killed, kills) = channel();
    std::thread::spawn(move || {
        let mut ended = false;
        for stream in listener.incoming() {
            let mut stream = stream.expect("connection");
            let mut lines = std::io::BufReader::new(stream.try_clone().expect("clone")).lines();
            if lines.next().and_then(Result::ok) != Some(format!("AUTH {}", key)) || ended {
                let _ = stream.write_all(b"ERROR: Invalid session key\n");
                continue;
            }
            match lines.next().and_then(Result::ok).as_deref() {
                Some("kill-session") => {
                    ended = true;
                    let _ = killed.send(());
                }
                _ => {
                    let _ = stream.write_all(b"OK\n");
                }
            }
        }
    });
    (port, kills)
}

#[test]
fn a_kill_spares_a_new_session_that_took_the_name() {
    let place = Place::new("spares");
    let (old, old_kills) = server("old-key");
    let (new, new_kills) = server("new-key");
    place.register(old, "old-key");

    let gone = end_session(NAME, true, Duration::from_secs(5), || place.register(new, "new-key"));

    assert!(gone, "the old session is gone");
    assert!(old_kills.try_recv().is_ok(), "the old session got the kill");
    assert!(new_kills.try_recv().is_err(), "the new session got a kill that was not for it");
    assert_eq!(place.port(), Some(new.to_string()), "the new session lost its port file");
}

#[test]
fn a_kill_keeps_the_port_file_of_a_new_session_that_does_not_answer_yet() {
    let place = Place::new("keeps");
    let (old, _old_kills) = server("old-key");
    place.register(old, "old-key");
    let (new, _new_kills) = server("another key, so it answers no command yet");

    let gone = end_session(NAME, true, Duration::from_secs(5), || place.register(new, "new-key"));

    assert!(gone, "the old session is gone");
    assert_eq!(place.port(), Some(new.to_string()), "the new session lost its port file");
}

#[test]
fn a_kill_removes_the_port_file_that_its_own_session_left() {
    let place = Place::new("removes");
    let (old, old_kills) = server("old-key");
    place.register(old, "old-key");

    let gone = end_session(NAME, true, Duration::from_secs(5), || {});

    assert!(gone, "the session is gone");
    assert!(old_kills.try_recv().is_ok(), "the session got the kill");
    assert_eq!(place.port(), None, "the port file of a dead session stayed");
}
