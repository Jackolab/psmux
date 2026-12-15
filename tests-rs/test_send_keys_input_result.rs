// send-keys, send-paste and paste-buffer on the one-shot CLI path ack only
// input the pane writer took.
// The pane writer runs on its own thread, so the handler asks the server
// loop for the writer's result behind the keys (CtrlReq::InputResult) and
// reports a failed write as an error instead of an ack.

use super::*;

use std::io::{Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::{Arc, RwLock};
use std::thread::JoinHandle;
use std::time::Duration;

const TEST_KEY: &str = "unit-test-key";

fn spawn_handler(listener: TcpListener, tx: mpsc::Sender<CtrlReq>) -> JoinHandle<()> {
    std::thread::spawn(move || {
        let (stream, _) = listener.accept().expect("handler: accept");
        handle_connection(stream, tx, TEST_KEY, Arc::new(RwLock::new(std::collections::HashMap::new())));
    })
}

/// A server loop that answers every InputResult with `took`, or never.
fn spawn_loop(rx: mpsc::Receiver<CtrlReq>, took: Option<bool>) -> JoinHandle<()> {
    std::thread::spawn(move || {
        while let Ok(req) = rx.recv() {
            match req {
                CtrlReq::InputResult(reply) => match took {
                    Some(took) => { let _ = reply.send(took); }
                    None => std::mem::forget(reply),
                },
                CtrlReq::PasteBuffer(_, resp) => { let _ = resp.send(None); }
                CtrlReq::SendKeysXRun { resp: Some(resp), .. } => {
                    let _ = resp.send(match took {
                        Some(false) => Err("not in a mode".to_string()),
                        _ => Ok(()),
                    });
                }
                _ => {}
            }
        }
    })
}

fn send_keys(took: Option<bool>) -> String {
    one_shot("send-keys hello Enter", took)
}

fn one_shot(line: &str, took: Option<bool>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").expect("bind");
    let (tx, rx) = mpsc::channel::<CtrlReq>();
    let handler = spawn_handler(listener.try_clone().unwrap(), tx);
    let server = spawn_loop(rx, took);
    let mut client = TcpStream::connect(listener.local_addr().unwrap()).expect("connect");
    client.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
    write!(client, "AUTH {TEST_KEY}\n").unwrap();
    write!(client, "{line}\n").unwrap();
    client.shutdown(Shutdown::Write).unwrap();
    let mut resp = String::new();
    client.read_to_string(&mut resp).expect("read response");
    handler.join().expect("handler thread");
    server.join().expect("server loop");
    resp
}

#[test]
fn send_keys_whose_write_failed_is_an_error() {
    assert_eq!(send_keys(Some(false)), "OK\nERROR: send-keys: pane input failed\n");
}

#[test]
fn send_keys_the_writer_took_is_an_ack() {
    assert_eq!(send_keys(Some(true)), "OK\n");
}

#[test]
fn send_keys_with_no_writer_result_in_time_is_still_an_ack() {
    assert_eq!(send_keys(None), "OK\n");
}

#[test]
fn send_paste_whose_write_failed_is_an_error() {
    assert_eq!(one_shot("send-paste aGk=", Some(false)), "OK\nERROR: send-paste: pane input failed\n");
    assert_eq!(one_shot("send-paste aGk=", Some(true)), "OK\n");
}

#[test]
fn paste_buffer_whose_write_failed_is_an_error() {
    assert_eq!(one_shot("paste-buffer -b tenax-paste-1", Some(false)), "OK\nERROR: paste-buffer: pane input failed\n");
    assert_eq!(one_shot("paste-buffer -b tenax-paste-1", Some(true)), "OK\n");
}

#[test]
fn send_keys_hex_whose_write_failed_is_an_error() {
    assert_eq!(one_shot("send-keys -H 68 69", Some(false)), "OK\nERROR: send-keys: pane input failed\n");
    assert_eq!(one_shot("send-keys -H 68 69", Some(true)), "OK\n");
}

#[test]
fn send_keys_paste_mode_whose_write_failed_is_an_error() {
    assert_eq!(one_shot("send-keys -p hello", Some(false)), "OK\nERROR: send-keys: pane input failed\n");
    assert_eq!(one_shot("send-keys -p hello", Some(true)), "OK\n");
}

/// -X already answers after the copy command ran: the handler waits on
/// SendKeysXRun's reply, and a refusal is the error line.
#[test]
fn send_keys_x_answers_the_copy_command_outcome() {
    assert_eq!(one_shot("send-keys -X cancel", Some(false)), "OK\nERROR: not in a mode\n");
    assert_eq!(one_shot("send-keys -X cancel", Some(true)), "OK\n");
}

/// #828: a send-keys that names a pane goes past an open popup, menu or
/// confirm prompt to that pane, so its pane writer answers for the keys.
/// Untargeted keys still go to the overlay, which has no writer to ask.
#[test]
fn a_named_pane_behind_an_overlay_is_asked_for_its_input_result() {
    use crate::input::input_has_no_single_writer;
    use crate::types::Mode;
    let confirm = Mode::ConfirmMode { prompt: String::new(), command: String::new(), input: String::new() };
    assert!(!input_has_no_single_writer(&confirm, false, true), "the named pane's writer answers");
    assert!(input_has_no_single_writer(&confirm, false, false), "the overlay took untargeted keys");
    assert!(input_has_no_single_writer(&confirm, true, true), "sync input has no single writer");
    assert!(!input_has_no_single_writer(&Mode::Passthrough, false, false));
}
