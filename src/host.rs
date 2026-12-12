// The compositor the login screen runs in. greet-session starts syndr (the xcyOS default) and
// falls back to niri; it says which in XCY_LOGIN_WM. Both speak one JSON request per line on a
// Unix socket, so only the paths and the request bodies differ.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Host {
    Syndr,
    Niri,
}

/// XCY_LOGIN_WM names the host; without it the socket variables decide (a demo run inside a session)
pub fn detect(wm: Option<&str>, syndr_socket: bool, niri_socket: bool) -> Option<Host> {
    match wm {
        Some("syndr") => Some(Host::Syndr),
        Some("niri") => Some(Host::Niri),
        _ if syndr_socket => Some(Host::Syndr),
        _ if niri_socket => Some(Host::Niri),
        _ => None,
    }
}

fn host() -> Option<Host> {
    let wm = std::env::var("XCY_LOGIN_WM").ok();
    let syndr = std::env::var_os("SYNDR_SOCKET").is_some() || syndr_socket().is_some_and(|p| p.exists());
    detect(wm.as_deref(), syndr, std::env::var_os("NIRI_SOCKET").is_some())
}

/// syndr's socket: SYNDR_SOCKET, else $XDG_RUNTIME_DIR/syndr/ipc-$WAYLAND_DISPLAY.sock
fn syndr_socket() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("SYNDR_SOCKET") {
        return Some(p.into());
    }
    let run = std::env::var_os("XDG_RUNTIME_DIR")?;
    let display = std::env::var("WAYLAND_DISPLAY").ok()?;
    Some(PathBuf::from(run).join("syndr").join(format!("ipc-{display}.sock")))
}

fn request(h: Host, req: &str) -> Option<serde_json::Value> {
    let path: PathBuf = match h {
        Host::Syndr => syndr_socket()?,
        Host::Niri => std::env::var_os("NIRI_SOCKET")?.into(),
    };
    let mut s = UnixStream::connect(path).ok()?;
    s.set_read_timeout(Some(std::time::Duration::from_secs(2))).ok()?;
    s.write_all(format!("{req}\n").as_bytes()).ok()?;
    let mut out = String::new();
    BufReader::new(s).read_line(&mut out).ok()?;
    serde_json::from_str(&out).ok()
}

/// the request body of each command for each host
pub fn body(h: Host, what: &str) -> &'static str {
    match (h, what) {
        (Host::Syndr, "quit") => r#"{"Action":"quit"}"#,
        (Host::Syndr, "next-layout") => r#"{"Action":"switch-layout next"}"#,
        (Host::Syndr, "monitors-off") => r#"{"Action":"power-off-monitors"}"#,
        (Host::Syndr, "layout") => r#"{"Layout":{"short":true}}"#,
        (Host::Niri, "quit") => r#"{"Action":{"Quit":{"skip_confirmation":true}}}"#,
        (Host::Niri, "next-layout") => r#"{"Action":{"SwitchLayout":{"layout":"Next"}}}"#,
        (Host::Niri, "monitors-off") => r#"{"Action":{"PowerOffMonitors":{}}}"#,
        (Host::Niri, "layout") => r#""KeyboardLayouts""#,
        _ => "",
    }
}

fn send(what: &str) {
    if let Some(h) = host() {
        let _ = request(h, body(h, what));
    }
}

pub fn quit() {
    send("quit");
}

pub fn next_layout() {
    send("next-layout");
}

pub fn monitors_off() {
    send("monitors-off");
}

/// the keyboard layouts the host knows: names or codes, and the current one
pub fn layouts() -> Option<(Vec<String>, usize)> {
    let h = host()?;
    let v = request(h, body(h, "layout"))?;
    parse_layouts(h, &v)
}

pub fn parse_layouts(h: Host, v: &serde_json::Value) -> Option<(Vec<String>, usize)> {
    match h {
        // syndr answers only the current one ({"Ok":{"Layout":"us"}}): a list of one
        Host::Syndr => {
            let cur = v["Ok"]["Layout"].as_str().filter(|s| !s.is_empty())?;
            Some((vec![cur.to_string()], 0))
        }
        Host::Niri => {
            let k = &v["Ok"]["KeyboardLayouts"];
            let names = k["names"].as_array()?.iter().filter_map(|n| n.as_str().map(str::to_string)).collect();
            Some((names, k["current_idx"].as_u64().unwrap_or(0) as usize))
        }
    }
}

/// every monitor is off (niri's config can do that): turn a connected one on, the built-in first.
/// syndr's login config never turns a monitor off, so there it has nothing to do
pub fn any_output_on() {
    if host() != Some(Host::Niri) {
        return;
    }
    let Some(v) = request(Host::Niri, r#""Outputs""#) else { return };
    let Some(outs) = v["Ok"]["Outputs"].as_object() else { return };
    if outs.values().any(|o| !o["logical"].is_null()) {
        return;
    }
    let mut names: Vec<&String> = outs.keys().collect();
    names.sort_by_key(|n| (!n.starts_with("eDP") && !n.starts_with("LVDS") && !n.starts_with("DSI"), n.to_string()));
    if let Some(n) = names.first() {
        let req = serde_json::json!({ "Output": { "output": n, "action": "On" } });
        let _ = request(Host::Niri, &req.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_host_comes_from_greet_session_first() {
        assert_eq!(detect(Some("syndr"), false, true), Some(Host::Syndr));
        assert_eq!(detect(Some("niri"), true, false), Some(Host::Niri));
        assert_eq!(detect(None, true, true), Some(Host::Syndr), "syndr is the default");
        assert_eq!(detect(None, false, true), Some(Host::Niri));
        assert_eq!(detect(Some("weston"), false, false), None);
    }

    /// every command has a body on both hosts, and the bodies are JSON
    #[test]
    fn every_command_speaks_both_hosts() {
        for h in [Host::Syndr, Host::Niri] {
            for w in ["quit", "next-layout", "monitors-off", "layout"] {
                let b = body(h, w);
                assert!(serde_json::from_str::<serde_json::Value>(b).is_ok(), "{h:?} {w}: {b}");
            }
        }
        assert_eq!(body(Host::Syndr, "spawn"), "", "nothing else is ever sent");
    }

    #[test]
    fn layouts_are_read_from_either_answer() {
        assert_eq!(parse_layouts(Host::Syndr, &json!({"Ok":{"Layout":"de"}})), Some((vec!["de".into()], 0)));
        assert_eq!(parse_layouts(Host::Syndr, &json!({"Err":"no"})), None);
        let n = json!({"Ok":{"KeyboardLayouts":{"names":["English (US)","Russian"],"current_idx":1}}});
        assert_eq!(parse_layouts(Host::Niri, &n), Some((vec!["English (US)".into(), "Russian".into()], 1)));
    }
}
