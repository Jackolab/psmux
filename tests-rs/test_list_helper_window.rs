// A CLI command list whose later command leaves the session starts this binary
// again for it. A caller without a console (a service, a tray program) must not
// get a console window on the desktop for that helper; a caller with a console
// must keep sharing it, because an attach or a prompt needs it.
//
// The list's own run-shell runs `report_the_helpers_console` below as a child
// of the helper, while the helper is alive. It joins the helper's console and
// prints what it finds, so nothing here depends on timing.
#![cfg(windows)]

use std::ffi::c_void;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

const DETACHED_PROCESS: u32 = 0x0000_0008;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const TH32CS_SNAPPROCESS: u32 = 2;
const STD_OUTPUT_HANDLE: u32 = -11i32 as u32;
const MARK: &str = "HELPER-CONSOLE ";

#[repr(C)]
struct ProcessEntry {
    size: u32,
    usage: u32,
    pid: u32,
    heap: usize,
    module: u32,
    threads: u32,
    parent: u32,
    priority: i32,
    flags: u32,
    exe: [u16; 260],
}

#[link(name = "kernel32")]
extern "system" {
    fn FreeConsole() -> i32;
    fn AttachConsole(pid: u32) -> i32;
    fn GetConsoleWindow() -> *mut c_void;
    fn GetStdHandle(which: u32) -> *mut c_void;
    fn SetStdHandle(which: u32, handle: *mut c_void) -> i32;
    fn GetConsoleProcessList(pids: *mut u32, count: u32) -> u32;
    fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> *mut c_void;
    fn Process32FirstW(snapshot: *mut c_void, entry: *mut ProcessEntry) -> i32;
    fn Process32NextW(snapshot: *mut c_void, entry: *mut ProcessEntry) -> i32;
    fn CloseHandle(handle: *mut c_void) -> i32;
}

#[link(name = "user32")]
extern "system" {
    fn IsWindowVisible(window: *mut c_void) -> i32;
    fn GetClassNameW(window: *mut c_void, name: *mut u16, len: i32) -> i32;
}

/// (pid, parent pid, lower case program name) of every process.
fn processes() -> Vec<(u32, u32, String)> {
    let mut all = Vec::new();
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        let mut entry: ProcessEntry = std::mem::zeroed();
        entry.size = std::mem::size_of::<ProcessEntry>() as u32;
        let mut more = Process32FirstW(snapshot, &mut entry);
        while more != 0 {
            let len = entry.exe.iter().position(|c| *c == 0).unwrap_or(entry.exe.len());
            let name = String::from_utf16_lossy(&entry.exe[..len]).to_lowercase();
            all.push((entry.pid, entry.parent, name));
            more = Process32NextW(snapshot, &mut entry);
        }
        CloseHandle(snapshot);
    }
    all
}

/// The nearest psmux above this process: the helper that runs the run-shell.
fn helper_pid() -> u32 {
    let all = processes();
    let mut pid = std::process::id();
    for _ in 0..8 {
        let parent = all.iter().find(|p| p.0 == pid).map(|p| p.1).expect("parent pid");
        let name = all.iter().find(|p| p.0 == parent).map(|p| p.2.as_str()).unwrap_or("");
        if name == "psmux.exe" {
            return parent;
        }
        pid = parent;
    }
    panic!("no psmux.exe above this process");
}

/// Not a test of its own: the tests below start it through run-shell.
#[test]
#[ignore = "started by the list tests through run-shell"]
fn report_the_helpers_console() {
    let helper = helper_pid();
    let mut pids = [0u32; 64];
    let mut class = [0u16; 128];
    let (attached, n, window, visible, class_len) = unsafe {
        // Started by Windows PowerShell or cmd, joining a console puts that
        // console in the place of the output pipe, and the report never arrives.
        let output = GetStdHandle(STD_OUTPUT_HANDLE);
        FreeConsole();
        let attached = AttachConsole(helper);
        SetStdHandle(STD_OUTPUT_HANDLE, output);
        let n = GetConsoleProcessList(pids.as_mut_ptr(), pids.len() as u32) as usize;
        let window = GetConsoleWindow();
        let (visible, len) = if window.is_null() {
            (0, 0)
        } else {
            (IsWindowVisible(window), GetClassNameW(window, class.as_mut_ptr(), class.len() as i32))
        };
        (attached, n, window, visible, len as usize)
    };
    println!(
        "\n{MARK}attached={} shown={} class={} clients={:?}",
        attached != 0,
        visible != 0,
        if window.is_null() { "none".into() } else { String::from_utf16_lossy(&class[..class_len]) },
        &pids[..n.min(pids.len())],
    );
}

/// One namespace in its own data directory, ended on drop.
struct Rig {
    ns: String,
    dir: PathBuf,
}

impl Rig {
    fn new(tag: &str) -> Self {
        let ns = format!("list-window-{tag}-{}", std::process::id());
        let dir = std::env::temp_dir().join(&ns);
        std::fs::create_dir_all(&dir).expect("data directory");
        let rig = Rig { ns, dir };
        let made = rig
            .psmux(CREATE_NO_WINDOW, &["new-session", "-d", "-s", "one", "cmd"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .expect("start psmux");
        assert!(made.success(), "new-session: {made}");
        rig
    }

    fn psmux(&self, flags: u32, args: &[&str]) -> Command {
        let mut c = Command::new(env!("CARGO_BIN_EXE_psmux"));
        for (key, _) in std::env::vars_os() {
            let name = key.to_string_lossy().to_uppercase();
            if name.starts_with("PSMUX") || name.starts_with("TMUX") {
                c.env_remove(&key);
            }
        }
        c.env("PSMUX_DATA_DIR", &self.dir)
            .env("USERPROFILE", &self.dir)
            .env("HOME", &self.dir)
            .args(["-L", &self.ns])
            .args(args)
            .stdin(Stdio::null())
            .creation_flags(flags);
        c
    }

    /// `display-message ; run-shell <report> ; run-shell <exit 7>`, and the
    /// pid of the psmux that was given the list.
    fn list(&self, flags: u32) -> (u32, Output) {
        let me = std::env::current_exe().expect("test program");
        let report = format!(
            "{} --exact report_the_helpers_console --ignored --nocapture",
            me.display()
        );
        let child = self
            .psmux(flags, &[
                "display-message", "-t", "one", "-p", "first",
                ";", "run-shell", &report,
                ";", "run-shell", "cmd /c exit 7",
                ";", "display-message", "-t", "one", "-p", "never",
            ])
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("start the list");
        let pid = child.id();
        (pid, child.wait_with_output().expect("the list ends"))
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        let _ = self
            .psmux(CREATE_NO_WINDOW, &["kill-server"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// The report line, after the checks that hold with and without a console:
/// the output comes through in order, and the first failed command ends the
/// list with its exit code.
fn report(out: &Output) -> String {
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let all = format!("{text}\n{}", String::from_utf8_lossy(&out.stderr));
    assert!(text.starts_with("first"), "the first command's output comes first: {all}");
    assert!(!text.contains("never"), "nothing runs after the failed command: {all}");
    assert_eq!(out.status.code(), Some(7), "the failed command's exit code: {all}");
    let line = text.lines().find_map(|l| l.strip_prefix(MARK));
    let line = line.unwrap_or_else(|| panic!("no report in: {all}")).to_string();
    println!("{line}");
    assert!(line.starts_with("attached=true"), "the report joined the helper's console: {line}");
    line
}

#[test]
fn a_list_run_without_a_console_shows_no_window() {
    let rig = Rig::new("none");
    let (_, out) = rig.list(DETACHED_PROCESS);
    let line = report(&out);
    // No window at all, not only none in sight: a service's window station
    // never shows one, and Windows Terminal may draw it for the console.
    assert!(line.contains(" class=none "), "the helper opened a console window: {line}");
}

#[test]
fn a_list_run_in_a_console_keeps_its_helper_there() {
    let rig = Rig::new("own");
    // A console without a window, so that this test shows none either.
    let (caller, out) = rig.list(CREATE_NO_WINDOW);
    let line = report(&out);
    let clients = line.split("clients=").nth(1).unwrap_or("");
    let shared = clients
        .trim_matches(|c| c == '[' || c == ']')
        .split(", ")
        .any(|p| p == caller.to_string());
    assert!(shared, "the helper left the console of psmux {caller}: {line}");
}
