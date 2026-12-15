//! #828 + tenax #11487: a send-keys that names a pane goes past an open
//! confirm prompt, popup or menu to that pane, so the one-shot path's
//! InputResult must be answered by that pane's writer, not acked by the
//! overlay. Registered from src/server/mod.rs.

use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use crate::types::{AppState, CtrlReq, LayoutKind, Mode, Node, TempTarget};
use ratatui::layout::Rect;

/// A pane writer whose input pipe broke: every mark answers false.
struct BrokenSink;

impl std::io::Write for BrokenSink {
    fn write(&mut self, _: &[u8]) -> std::io::Result<usize> {
        Err(std::io::Error::new(std::io::ErrorKind::BrokenPipe, "broken"))
    }
    fn flush(&mut self) -> std::io::Result<()> { Ok(()) }
}

impl crate::pane::PaneInputSink for BrokenSink {
    fn queue_mark(&mut self, reply: mpsc::Sender<bool>) -> Result<(), mpsc::Sender<bool>> {
        let _ = reply.send(false);
        Ok(())
    }
}

fn make_pane(id: usize) -> crate::types::Pane {
    let (master, _writer) = crate::util::stub_pane_pty(portable_pty::PtySize { rows: 24, cols: 80, pixel_width: 0, pixel_height: 0 });
    let epoch = Instant::now() - Duration::from_secs(2);
    crate::types::Pane {
        master,
        writer: Box::new(BrokenSink),
        child: crate::util::StubChild::exited(),
        term: Arc::new(Mutex::new(vt100::Parser::new(24, 80, 0))),
        last_rows: 24,
        last_cols: 80,
        id,
        title: format!("pane{id}"),
        title_locked: false,
        child_pid: None,
        data_version: Arc::new(AtomicU64::new(0)),
        last_title_check: epoch,
        last_infer_title: epoch,
        dead: false,
        last_text_input: None,
        last_special_key: None,
        vt_bridge_cache: None,
        vti_mode_cache: None,
        mouse_input_cache: None,
        win32_input_latched: false, input_off: false,
        scroll_fg_cache: None,
        mouse_proto_owner: None,
        wheel_auth: None,
        cursor_shape: Arc::new(AtomicU8::new(0)),
        bell_pending: Arc::new(AtomicBool::new(false)),
        cpr_pending: Arc::new(AtomicBool::new(false)),
        color_query_pending: Arc::new(std::sync::atomic::AtomicU32::new(0)),
        copy_state: None, live_term: None,
        pane_style: None,
        pane_options: Default::default(),
        squelch_until: None,
        output_ring: Arc::new(Mutex::new(std::collections::VecDeque::new())),
        spawned_at: None,
        start_command: String::new(),
        cwd_hint: None,
    }
}

/// One window, one pane (%7) whose writer is broken, a confirm prompt open.
fn app_with_confirm_overlay() -> AppState {
    let mut app = AppState::new("ir_overlay".to_string());
    app.last_window_area = Rect::new(0, 0, 80, 24);
    app.windows.push(crate::types::Window {
        root: Node::Split { kind: LayoutKind::Horizontal, sizes: vec![100], children: vec![Node::Leaf(make_pane(7))] },
        active_path: vec![0],
        name: "w0".to_string(),
        id: 0,
        area: Rect::new(0, 0, 80, 24),
        window_size: None,
        window_options: Default::default(),
        activity_flag: false,
        bell_flag: false,
        silence_flag: false,
        last_output_time: Instant::now(),
        last_seen_version: 0,
        manual_rename: false,
        layout_index: 0,
        pane_mru: vec![],
        zoom_saved: None,
        linked_from: None,
        floating: Vec::new(),
        floating_focus: None,
    });
    app.active_idx = 0;
    app.mode = Mode::ConfirmMode { prompt: "kill?".into(), command: "kill-pane".into(), input: String::new() };
    app
}

/// The loop's steps for one request: whether it names a pane, its -t focus,
/// then the InputResult arm.
fn run_input_result(app: &mut AppState, req: CtrlReq) -> Option<bool> {
    let names_pane = crate::server::request_names_pane(&req);
    let mut saved = None;
    let req = match req {
        CtrlReq::Targeted(t, inner) => {
            crate::server::temp_target::apply_temp_target(app, &mut saved, &t).expect("target resolves");
            *inner
        }
        other => other,
    };
    let (tx, rx) = mpsc::channel();
    match req {
        CtrlReq::InputResult(_) => crate::server::answer_input_result(app, tx, names_pane),
        _ => panic!("not an InputResult"),
    }
    crate::server::temp_target::restore_temp_focus(app, &mut saved);
    rx.recv_timeout(Duration::from_secs(5)).ok()
}

#[test]
fn a_send_keys_naming_a_pane_behind_a_confirm_prompt_gets_its_writer_answer() {
    let mut app = app_with_confirm_overlay();
    let (unused, _) = mpsc::channel();
    let target = TempTarget { pane: Some(7), pane_is_id: true, ..Default::default() };
    let req = CtrlReq::Targeted(target, Box::new(CtrlReq::InputResult(unused)));
    assert_eq!(run_input_result(&mut app, req), Some(false), "the named pane's broken writer answers");
    assert!(matches!(app.mode, Mode::ConfirmMode { .. }), "the prompt stays open");
}

#[test]
fn untargeted_keys_go_to_the_confirm_prompt_and_ack() {
    let mut app = app_with_confirm_overlay();
    let (unused, _) = mpsc::channel();
    assert_eq!(run_input_result(&mut app, CtrlReq::InputResult(unused)), Some(true));
}

/// The InputResult arm inside run_server is the step these tests call:
/// it must hand the request's own names_pane to answer_input_result.
#[test]
fn the_server_loop_passes_names_pane_to_the_input_result_arm() {
    let src = include_str!("../src/server/mod.rs");
    let start = src.find("pub fn run_server(").expect("run_server");
    let body = &src[start..];
    assert!(
        body.contains("let names_pane = request_names_pane(&req);"),
        "the loop reads names_pane from the request"
    );
    assert!(
        body.contains("CtrlReq::InputResult(reply) => answer_input_result(&mut app, reply, names_pane),"),
        "the InputResult arm passes the request's names_pane"
    );
}
