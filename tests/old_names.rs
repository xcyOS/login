//! The rename of 2026-12-12 (xcyOS ADR-X54): the compositor is syndr and the
//! shell yarro. No tracked file of this repository may carry their earlier
//! names, in its path or its text. The names are spelled in pieces so this
//! file does not trip its own check.

const OLD_NAMES: [&str; 2] = [concat!("xcy", "wm"), concat!("xcy", "shell")];

#[test]
fn the_tree_has_no_old_names() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(".");
    let Ok(out) = std::process::Command::new("git").arg("-C").arg(&root).args(["ls-files", "-z"]).output() else {
        return;
    };
    if !out.status.success() {
        return;
    }
    let hit = |s: &str| {
        let s = s.to_ascii_lowercase();
        OLD_NAMES.iter().any(|o| s.contains(o))
    };
    let mut found = Vec::new();
    for f in String::from_utf8_lossy(&out.stdout).split('\0').filter(|f| !f.is_empty()) {
        if hit(f) {
            found.push(format!("path: {f}"));
        }
        if let Ok(text) = std::fs::read_to_string(root.join(f)) {
            for (i, l) in text.lines().enumerate().filter(|(_, l)| hit(l)) {
                found.push(format!("{f}:{}: {}", i + 1, l.trim()));
            }
        }
    }
    assert!(found.is_empty(), "old names:\n{}", found.join("\n"));
}
