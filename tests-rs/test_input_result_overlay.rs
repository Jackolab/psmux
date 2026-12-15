//! #828 + tenax #11487: a send-keys that names a pane goes past an open
//! confirm prompt, popup or menu to that pane, so the one-shot path's
//! InputResult must be answered by that pane's writer, not acked by the
//! overlay. These call the server loop's InputResult step directly; that
//! run_server's arm hands it the request's names_pane is checked in review
//! only (no test runs run_server). Registered from src/server/mod.rs.

use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use crate::types::{AppState, LayoutKind, Mode, Node};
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

#[test]
fn a_named_pane_behind_a_confirm_prompt_answers_from_its_writer() {
    let mut app = app_with_confirm_overlay();
    let (tx, rx) = mpsc::channel();
    crate::server::answer_input_result(&mut app, tx, true);
    assert_eq!(rx.recv_timeout(Duration::from_secs(5)), Ok(false), "the named pane's broken writer answers");
    assert!(matches!(app.mode, Mode::ConfirmMode { .. }), "the prompt stays open");
}

#[test]
fn untargeted_keys_go_to_the_confirm_prompt_and_ack() {
    let mut app = app_with_confirm_overlay();
    let (tx, rx) = mpsc::channel();
    crate::server::answer_input_result(&mut app, tx, false);
    assert_eq!(rx.recv_timeout(Duration::from_secs(5)), Ok(true));
}
