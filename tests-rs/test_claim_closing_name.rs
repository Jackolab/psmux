// A new session waits for the session of the same name that is still closing.
//
// A closing server removes its registry files first and ends its shells and
// itself after that. In between the name looks free but its lock is held. A
// new server that asked for the lock in that time ended without a word, and
// the person read "failed to create session".
//
// The lock belongs to a thread, so each other server is a thread here. The
// wait is a parameter: a test ends the other server inside it, so no test
// depends on time.

use super::*;
use std::sync::mpsc::{channel, Sender};
use std::thread::JoinHandle;

fn key(suffix: &str) -> String {
    format!("psmux-claim-{}-{}", std::process::id(), suffix)
}

/// A server that holds the lock on `name`, and says that it closes if `closing`.
struct Other {
    end: Sender<()>,
    thread: JoinHandle<()>,
}

impl Other {
    fn start(name: &str, closing: bool) -> Other {
        let (end, ended) = channel();
        let (ready, is_ready) = channel();
        let name = name.to_string();
        let thread = std::thread::spawn(move || {
            let _lock = acquire_session_mutex(&name).expect("the name starts free");
            let _closing = closing.then(|| SessionClosing::announce(&name));
            ready.send(()).expect("ready");
            let _ = ended.recv();
        });
        is_ready.recv().expect("the other server holds the name");
        Other { end, thread }
    }

    fn end(self) {
        self.end.send(()).expect("end");
        self.thread.join().expect("the other server ended");
    }
}

#[test]
fn a_new_session_gets_the_name_when_the_closing_one_ends() {
    let _env = crate::util::lock_test_env();
    let name = key("waits");
    let closing = Other::start(&name, true);

    let claim = claim_session_name_with(&name, || {
        closing.end();
        acquire_session_mutex(&name)
    });

    assert!(matches!(claim, NameClaim::Ours(_)), "the new session was refused while the old one closed");
}

#[test]
fn a_close_that_outlasts_the_wait_is_named_as_the_reason() {
    let _env = crate::util::lock_test_env();
    let name = key("outlasts");
    let closing = Other::start(&name, true);

    let claim = claim_session_name_with(&name, || None);

    assert!(matches!(claim, NameClaim::StillClosing), "the refusal does not say that the old session is closing");
    closing.end();
}

#[test]
fn a_name_with_a_running_session_is_refused_at_once() {
    let _env = crate::util::lock_test_env();
    let name = key("running");
    let running = Other::start(&name, false);

    let claim = claim_session_name_with(&name, || panic!("waited for a session that is not closing"));

    assert!(matches!(claim, NameClaim::Taken), "a second server got the name of a running session");
    running.end();
}
