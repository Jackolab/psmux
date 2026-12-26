//! A PowerShell pane that asks for it starts in a UTF-8 console, whatever its
//! arguments are.  Real pseudoconsoles and the inbox powershell.exe.

use crate::{has_utf8_console, native_pty_system, set_utf8_console_helper, CommandBuilder, PtySize, UTF8_CONSOLE_ENV};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Stands for psmux's own helper: `chcp` sets both code pages of its console.
fn use_chcp() {
    set_utf8_console_helper(["cmd.exe", "/d", "/c", "chcp 65001 >nul"].map(OsString::from).to_vec());
}

fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("psmux-utf8-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Run `argv` in a fresh console to its end.  Says whether its console was
/// reported as UTF-8.
fn run(argv: &[&str], ask: Option<&str>) -> bool {
    let pair = native_pty_system().openpty(PtySize::default()).expect("openpty");
    let mut cmd = CommandBuilder::new(argv[0]);
    cmd.args(&argv[1..]);
    cmd.env_remove(UTF8_CONSOLE_ENV);
    if let Some(v) = ask {
        cmd.env(UTF8_CONSOLE_ENV, v);
    }
    let mut child = pair.slave.spawn_command(cmd).expect("spawn");
    let told = has_utf8_console(child.process_id().expect("pid"));
    child.wait().expect("wait");
    told
}

/// Writes output code page, input code page and the request left in the
/// environment to `out`.
fn body(out: &Path) -> String {
    format!(
        "[IO.File]::WriteAllText('{}', \"$([Console]::OutputEncoding.CodePage) $([Console]::InputEncoding.CodePage) $(Test-Path Env:{UTF8_CONSOLE_ENV})\")",
        out.display()
    )
}

#[test]
fn every_kind_of_powershell_start_gets_a_utf8_console() {
    use_chcp();
    let dir = scratch("kinds");
    let (out, script) = (dir.join("out.txt"), dir.join("s.ps1"));
    let body = body(&out);
    std::fs::write(&script, &body).unwrap();
    let encoded = base64_utf16(&body);
    let script = script.to_string_lossy().into_owned();
    for args in [
        &["-Command", body.as_str()][..],
        &["-ExecutionPolicy", "Bypass", "-File", &script],
        &["-EncodedCommand", &encoded],
    ] {
        let _ = std::fs::remove_file(&out);
        let argv: Vec<&str> = ["powershell.exe", "-NoLogo", "-NoProfile"].iter().chain(args).copied().collect();
        let told = run(&argv, Some("1"));
        assert_eq!(std::fs::read_to_string(&out).expect("the shell ran"), "65001 65001 False", "{}", args[0]);
        assert!(told, "{}", args[0]);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The code page of a console is no business of a program that did not ask,
/// and UTF-8 breaks old batch files.
#[test]
fn cmd_and_a_shell_that_did_not_ask_keep_their_console() {
    use_chcp();
    let dir = scratch("keep");
    let out = dir.join("out.txt");
    let body = body(&out);
    assert!(!run(&["powershell.exe", "-NoLogo", "-NoProfile", "-Command", &body], None));
    assert!(!run(&["powershell.exe", "-NoLogo", "-NoProfile", "-Command", &body], Some("0")));
    assert!(!run(&["cmd.exe", "/d", "/c", "exit"], Some("1")));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A helper that hangs or is not there costs the limit at most, never the shell.
#[test]
fn a_helper_that_hangs_or_is_missing_does_not_keep_the_shell_from_starting() {
    use super::PsuedoCon;
    use filedescriptor::Pipe;
    let (input, output) = (Pipe::new().unwrap(), Pipe::new().unwrap());
    let con = PsuedoCon::new(winapi::um::wincon::COORD { X: 80, Y: 25 }, input.read, output.write).unwrap();
    let title: Vec<u16> = "shell\0".encode_utf16().collect();
    let hangs = ["powershell.exe", "-NoProfile", "-Command", "Start-Sleep 60"].map(OsString::from);
    let limit = std::time::Duration::from_millis(50);
    assert!(con.make_utf8(&hangs, &title, limit).is_err());
    assert!(con.make_utf8(&[OsString::from("psmux-no-such-program.exe")], &title, limit).is_err());
    let mut shell = CommandBuilder::new("cmd.exe");
    shell.args(["/d", "/c", "exit 7"]);
    assert_eq!(crate::Child::wait(&mut con.spawn_command(shell).unwrap()).unwrap().exit_code(), 7);
}

fn base64_utf16(s: &str) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes: Vec<u8> = s.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut out = String::new();
    for c in bytes.chunks(3) {
        let n = c.iter().fold(0u32, |n, b| n << 8 | u32::from(*b)) << (8 * (3 - c.len()));
        for i in 0..4 {
            out.push(if i > c.len() { '=' } else { char::from(ABC[(n >> (18 - 6 * i) & 63) as usize]) });
        }
    }
    out
}
