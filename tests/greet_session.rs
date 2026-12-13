//! greet-session's text login, the way out when the pixel login cannot start: on xcyOS it must start the desktop
//! through xcyos-session, as the graphical login does.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

fn stub(dir: &Path, name: &str, body: &str) {
    let p = dir.join(name);
    fs::write(&p, format!("#!/bin/sh\n{body}\n")).unwrap();
    fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
}

fn text_login(name: &str, sessions: &[&str]) -> String {
    let root: PathBuf = std::env::temp_dir().join(format!("greet-session-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    let (bin, run) = (root.join("bin"), root.join("run"));
    fs::create_dir_all(&bin).unwrap();
    fs::create_dir_all(&run).unwrap();
    fs::set_permissions(&run, fs::Permissions::from_mode(0o700)).unwrap();
    let log = root.join("agreety.log");
    stub(&bin, "agreety", &format!("echo \"$*\" >{}", log.display()));
    for s in sessions {
        stub(&bin, s, "exit 0");
    }
    // no xcy-login binary: the script goes straight to the text login
    let out = Command::new("/bin/sh")
        .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/greet-session"))
        .env_clear()
        .env("PATH", format!("{}:/usr/bin:/bin", bin.display()))
        .env("XDG_RUNTIME_DIR", &run)
        .env("XCY_LOGIN", root.join("missing"))
        .env("XCY_LOGIN_WM", "syndr")
        .output()
        .unwrap();
    let ran = fs::read_to_string(&log).unwrap_or_default();
    let _ = fs::remove_dir_all(&root);
    assert!(out.status.success(), "greet-session: {}", String::from_utf8_lossy(&out.stderr));
    ran.trim().to_string()
}

#[test]
fn the_text_login_starts_xcyos_session_first() {
    assert_eq!(text_login("xcyos", &["xcyos-session", "syndr-session", "niri-session"]), "--cmd xcyos-session");
}

#[test]
fn without_xcyos_the_text_login_starts_syndr_session() {
    assert_eq!(text_login("void", &["syndr-session", "niri-session"]), "--cmd syndr-session");
}
