// The syndr config of the login screen (`xcy-login syndr`, written by greet-session at every start).
// Like the niri one (kdl.rs) it takes from look.json only the monitors and the keyboard layouts, each
// value checked against a whitelist first (kdl::outputs), and it drops every built-in binding: the
// compositor of the login screen sees everyone's passwords, so nothing in it may start a program
// but the login screen itself (and wlsunset when the shell turned the night light on).
// --plain: no monitors and no layouts (when the full config fails `syndr --check-config`).

use serde_json::Value;

fn q(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// the sanitized output blocks of kdl::outputs as syndr [[outputs]] tables; `off` monitors are left
/// out (syndr keeps every connected monitor on, so the login screen is never on a dark one)
pub fn outputs(kdl: &str) -> String {
    let mut out = String::new();
    let mut cur: Option<(String, Vec<String>, bool)> = None;
    let flush = |cur: &mut Option<(String, Vec<String>, bool)>, out: &mut String| {
        if let Some((name, fields, off)) = cur.take() {
            if !off {
                *out += &format!("\n[[outputs]]\nname = {}\n", q(&name));
                for f in fields {
                    *out += &f;
                    *out += "\n";
                }
            }
        }
    };
    for l in kdl.lines().map(str::trim) {
        if let Some(rest) = l.strip_prefix("output \"").and_then(|r| r.strip_suffix("\" {")) {
            flush(&mut cur, &mut out);
            cur = Some((rest.to_string(), Vec::new(), false));
            continue;
        }
        let Some((_, fields, off)) = cur.as_mut() else { continue };
        let w: Vec<&str> = l.split_whitespace().collect();
        match w.as_slice() {
            ["}"] => flush(&mut cur, &mut out),
            ["off"] => *off = true,
            // the resolution only: syndr picks the advertised mode, never a forced modeline
            ["mode", m] => {
                if let Some((res, _)) = m.trim_matches('"').split_once('@') {
                    fields.push(format!("mode = {}", q(res)));
                }
            }
            ["scale", s] => fields.push(format!("scale = {s}")),
            ["transform", t] => fields.push(format!("transform = {t}")),
            ["position", x, y] => {
                if let (Some(x), Some(y)) = (x.strip_prefix("x="), y.strip_prefix("y=")) {
                    fields.push(format!("position = [{x}, {y}]"));
                }
            }
            _ => {}
        }
    }
    flush(&mut cur, &mut out);
    out
}

/// the whole config; me is the path of xcy-login
pub fn config(look: &Value, plain: bool, me: &str) -> String {
    let s = |k: &str| look.get(k).and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    let ok = |v: &str, extra: &str, max: usize| !v.is_empty() && v.len() <= max && v.chars().all(|c| c.is_ascii_alphanumeric() || extra.contains(c));
    // the login screen leaves (logged in, crashed, shutting down): syndr after it. The exit code goes
    // to greet-session's runtime folder; syndr gives what it starts its own stderr, so the login
    // screen's messages go to greet-session's log (XCY_LOGIN_LOG)
    let run = "\"$0\" 2>>\"${XCY_LOGIN_LOG:-/dev/null}\"; rc=$?; [ -d \"$XDG_RUNTIME_DIR\" ] && echo $rc >\"$XDG_RUNTIME_DIR/xcy-login.rc\"; \"${XCY_LOGIN_SYNDR:-syndr}\" msg action quit";
    // syndr runs each autostart entry through sh -c
    let mut auto = vec![format!("sh -c {} {}", shq(run), shq(me))];
    if !plain {
        if let Some(night) = night(look) {
            auto.push(night);
        }
    }
    let mut c = String::from("# xcy-login: syndr of the login screen (written by `xcy-login syndr` at every start)\n\n");
    c += &format!("autostart = [{}]\n", auto.iter().map(|a| toml_str(a)).collect::<Vec<_>>().join(", "));
    // without systemd syndr runs /etc/xdg/autostart itself (syndr 0.22.1.6): never as the greeter account
    c += "xdg_autostart = \"off\"\n";
    c += "\n[bindings]\ndisable_defaults = [\"keys\", \"mouse\", \"gestures\", \"touch\"]\n";
    c += "\n[session]\nrestore_windows = false\nrestore_camera = false\nrestore_bookmarks = false\n";
    c += "\n[background]\ntype = \"none\"\n";
    c += "\n[xwayland]\nenabled = false\n";
    if std::path::Path::new("/usr/share/icons/yarro-cursor/cursors").is_dir() {
        c += "\n[cursor]\ntheme = \"yarro-cursor\"\nsize = 24\n";
    }
    c += "\n[input.keyboard]\n";
    let (lay, opt) = (s("kbLayout"), s("kbSwitch"));
    if !plain && ok(&lay, ",_-()", 120) {
        c += &format!("layout = {}\n", q(&lay));
        if ok(&opt, ",_-():", 200) {
            c += &format!("options = {}\n", q(&opt));
        }
    }
    let numlock = plain || look.get("greetNumlock").and_then(|v| v.as_bool()).unwrap_or(true);
    c += &format!("num_lock = {numlock}\n");
    c += "\n[input.trackpad]\ntap_to_click = true\n";
    if !plain {
        c += &outputs(&crate::kdl::outputs(&s("outputs")));
    }
    c
}

fn toml_str(s: &str) -> String {
    q(s)
}

/// one shell word in single quotes
fn shq(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// the night light, as kdl::night builds it, as one autostart command
fn night(look: &Value) -> Option<String> {
    let line = crate::kdl::night(look);
    let args = line.trim().strip_prefix("spawn-at-startup ")?;
    // the KDL arguments are double-quoted digits, dots, minus signs and a fixed path: a shell reads them as is
    Some(args.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// the login screen's compositor binds nothing: no terminal, no launcher, no gesture
    #[test]
    fn the_login_compositor_has_no_bindings_and_starts_only_the_login_screen() {
        let c = config(&json!({}), false, "/usr/bin/xcy-login");
        assert!(c.contains("disable_defaults = [\"keys\", \"mouse\", \"gestures\", \"touch\"]"), "{c}");
        assert!(!c.contains("[keybindings]"), "{c}");
        let auto: Vec<&str> = c.lines().filter(|l| l.starts_with("autostart")).collect();
        assert_eq!(auto.len(), 1);
        assert!(auto[0].contains("/usr/bin/xcy-login") && auto[0].contains("msg action quit"), "{c}");
        assert!(c.contains("[xwayland]\nenabled = false"));
        let parsed: toml::Value = toml::from_str(&c).expect("valid TOML");
        assert_eq!(parsed["autostart"].as_array().map(Vec::len), Some(1));
        assert_eq!(parsed["xdg_autostart"].as_str(), Some("off"), "the login screen starts no XDG autostart entry: {c}");
        let plain: toml::Value = toml::from_str(&config(&json!({}), true, "/usr/bin/xcy-login")).expect("valid TOML");
        assert_eq!(plain["xdg_autostart"].as_str(), Some("off"));
    }

    /// layouts and outputs come through the whitelist; junk does not reach the file
    #[test]
    fn look_values_are_whitelisted() {
        let look = json!({
            "kbLayout": "us,ru", "kbSwitch": "grp:win_space_toggle", "greetNumlock": false,
            "outputs": "output \"DP-1\" {\n    mode \"2560x1440@143.912\"\n    scale 1.25\n    transform \"90\"\n    position x=0 y=0\n}\noutput \"HDMI-A-1\" {\n    off\n}\n"
        });
        let c = config(&look, false, "/usr/bin/xcy-login");
        let v: toml::Value = toml::from_str(&c).expect("valid TOML");
        assert_eq!(v["input"]["keyboard"]["layout"].as_str(), Some("us,ru"));
        assert_eq!(v["input"]["keyboard"]["num_lock"].as_bool(), Some(false));
        let outs = v["outputs"].as_array().expect("outputs");
        assert_eq!(outs.len(), 1, "the off monitor is left out: {c}");
        assert_eq!(outs[0]["name"].as_str(), Some("DP-1"));
        assert_eq!(outs[0]["mode"].as_str(), Some("2560x1440"));
        assert_eq!(outs[0]["scale"].as_float(), Some(1.25));
        assert_eq!(outs[0]["transform"].as_str(), Some("90"));
        assert_eq!(outs[0]["position"].as_array().map(Vec::len), Some(2));
        let evil = config(&json!({ "kbLayout": "us\"\nautostart = [\"sh\"]", "outputs": "output \"x\\\" {\n}\n" }), false, "/usr/bin/xcy-login");
        let v: toml::Value = toml::from_str(&evil).expect("valid TOML");
        assert!(v["input"]["keyboard"].get("layout").is_none(), "{evil}");
        assert_eq!(v["autostart"].as_array().map(Vec::len), Some(1), "{evil}");
    }

    #[test]
    fn plain_has_no_monitors_or_layouts() {
        let look = json!({ "kbLayout": "de", "outputs": "output \"DP-1\" {\n    scale 2\n}\n" });
        let c = config(&look, true, "/usr/bin/xcy-login");
        assert!(!c.contains("layout =") && !c.contains("[[outputs]]"), "{c}");
        toml::from_str::<toml::Value>(&c).expect("valid TOML");
    }
}
