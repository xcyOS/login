// Что знает экран входа: пользователи (/etc/passwd в пределах UID_MIN..UID_MAX из
// /etc/login.defs, с настоящей оболочкой), сеансы Wayland (*.desktop в wayland-sessions), вид,
// который выложил шелл (look_dir: look.json + wall.png), и кто входил последним (STATE, пишет сам
// экран входа). Файлы вида пишет пользователь: здесь они только данные, всё проверяется.

use std::path::{Path, PathBuf};
use yarro_px::gfx::Img;

/// папка вида: её отдаёт пользователю установщик, шелл пишет сюда при каждой смене вида.
/// XCY_LOGIN_LOOK — для проверок (окружение экрана входа задают greetd и наш конфиг niri)
pub fn look_dir() -> PathBuf {
    std::env::var_os("XCY_LOGIN_LOOK").map(PathBuf::from).unwrap_or_else(|| "/var/lib/xcy-login/look".into())
}
/// память экрана входа (последний пользователь и сеанс): папка пользователя greetd
pub const STATE: &str = "/var/lib/xcy-login/state";
/// шрифты экрана входа (Tiny5, DotGothic16): XCY_LOGIN_FONTS, рядом с бинарником (пакет: bin/ и
/// share/xcy-login/fonts), иначе куда кладёт установщик
pub fn fonts_dir() -> PathBuf {
    if let Some(d) = std::env::var_os("XCY_LOGIN_FONTS").filter(|d| !d.is_empty()) {
        return d.into();
    }
    let near = yarro_px::paths::self_exe().parent().map(|b| b.join("../share/xcy-login/fonts"));
    near.filter(|d| d.is_dir()).unwrap_or_else(|| "/usr/local/share/xcy-login/fonts".into())
}

#[derive(Clone, Debug)]
pub struct User {
    pub name: String,
    /// имя из GECOS («Иван Петров»), пустое — нет
    pub real: String,
}

#[derive(Clone, Debug)]
pub struct Session {
    /// имя файла без .desktop (XDG_SESSION_DESKTOP)
    pub id: String,
    pub name: String,
    pub cmd: Vec<String>,
    /// DesktopNames через «:» (XDG_CURRENT_DESKTOP)
    pub desktops: String,
}

fn login_defs() -> (u32, u32) {
    let t = std::fs::read_to_string("/etc/login.defs").unwrap_or_default();
    let get = |k: &str, d: u32| t.lines().filter_map(|l| l.trim().strip_prefix(k)).find_map(|v| v.split_whitespace().next()?.parse().ok()).unwrap_or(d);
    (get("UID_MIN", 1000), get("UID_MAX", 60000))
}

/// люди, которые могут войти: по uid, без nologin/false
pub fn users() -> Vec<User> {
    let (lo, hi) = login_defs();
    let t = std::fs::read_to_string("/etc/passwd").unwrap_or_default();
    let mut v: Vec<(u32, User)> = t
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split(':').collect();
            if f.len() < 7 {
                return None;
            }
            let uid: u32 = f[2].parse().ok()?;
            let sh = f[6].trim();
            if uid < lo || uid > hi || sh.is_empty() || sh.ends_with("nologin") || sh.ends_with("/false") || f[0].is_empty() {
                return None;
            }
            let real = f[4].split(',').next().unwrap_or("").trim().to_string();
            Some((uid, User { name: f[0].to_string(), real }))
        })
        .collect();
    v.sort_by_key(|x| x.0);
    v.into_iter().map(|x| x.1).take(64).collect()
}

/// Exec из .desktop → argv: кавычки и обратная косая, коды полей (%f, %U…) — прочь
fn split_exec(s: &str) -> Vec<String> {
    let mut out = vec![];
    let mut cur = String::new();
    let (mut q, mut any, mut it) = (false, false, s.chars());
    while let Some(c) = it.next() {
        match c {
            '"' => {
                q = !q;
                any = true;
            }
            '\\' => {
                if let Some(n) = it.next() {
                    cur.push(n);
                }
            }
            c if c.is_whitespace() && !q => {
                if any || !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
                any = false;
            }
            c => cur.push(c),
        }
    }
    if any || !cur.is_empty() {
        out.push(cur);
    }
    out.retain(|a| !(a.len() == 2 && a.starts_with('%')));
    out
}

fn session_dirs() -> Vec<PathBuf> {
    let dirs = std::env::var("XDG_DATA_DIRS").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    let mut v: Vec<PathBuf> = dirs.split(':').filter(|d| d.starts_with('/')).map(|d| Path::new(d).join("wayland-sessions")).collect();
    for d in ["/usr/local/share/wayland-sessions", "/usr/share/wayland-sessions"] {
        if !v.iter().any(|x| x == Path::new(d)) {
            v.push(d.into());
        }
    }
    v
}

/// сеансы Wayland; с одинаковым именем файла — первый по XDG_DATA_DIRS
pub fn sessions() -> Vec<Session> {
    let mut v: Vec<Session> = vec![];
    for d in session_dirs() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        let mut files: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "desktop")).collect();
        files.sort();
        for p in files {
            let id = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            if v.iter().any(|s| s.id == id) {
                continue;
            }
            let Ok(t) = std::fs::read_to_string(&p) else { continue };
            let mut sec = false;
            let (mut name, mut exec, mut desk, mut hidden, mut try_exec) = (String::new(), String::new(), String::new(), false, String::new());
            for l in t.lines() {
                let l = l.trim();
                if l.starts_with('[') {
                    sec = l == "[Desktop Entry]";
                    continue;
                }
                let Some((k, val)) = l.split_once('=').filter(|_| sec) else { continue };
                match k.trim() {
                    "Name" => name = val.trim().to_string(),
                    "Exec" => exec = val.trim().to_string(),
                    "DesktopNames" => desk = val.trim().trim_end_matches(';').replace(';', ":"),
                    "TryExec" => try_exec = val.trim().to_string(),
                    "Hidden" | "NoDisplay" => hidden |= val.trim() == "true",
                    _ => {}
                }
            }
            let cmd = split_exec(&exec);
            // программы сеанса нет (удалили пакет, остался .desktop): такой сеанс не показывать
            if hidden || cmd.is_empty() || !runnable(&try_exec) || (cmd[0].starts_with('/') && !runnable(&cmd[0])) {
                continue;
            }
            v.push(Session { id: id.clone(), name: if name.is_empty() { id } else { name }, cmd, desktops: desk });
        }
    }
    v
}

/// TryExec: пусто — не проверять; путь — исполняемый файл; имя — есть в PATH
fn runnable(p: &str) -> bool {
    use std::os::unix::fs::PermissionsExt;
    let x = |f: &Path| std::fs::metadata(f).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0);
    if p.is_empty() {
        return true;
    }
    if p.contains('/') {
        return x(Path::new(p));
    }
    let path = std::env::var("PATH").ok().filter(|s| !s.is_empty()).unwrap_or_else(|| "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin".into());
    path.split(':').filter(|d| d.starts_with('/')).any(|d| x(&Path::new(d).join(p)))
}

impl Session {
    /// окружение сеанса: тип, имя, рабочий стол
    pub fn env(&self) -> Vec<String> {
        let mut e = vec!["XDG_SESSION_TYPE=wayland".to_string(), format!("XDG_SESSION_DESKTOP={}", self.id)];
        if !self.desktops.is_empty() {
            e.push(format!("XDG_CURRENT_DESKTOP={}", self.desktops));
        }
        e
    }
}

/// the session picked at start: the last one used, then the desktop the system starts by default (xcyOS: the one
/// /etc/xcyos/session.conf names, which the installer sets to the desktop picked first), then the xcyOS desktop through
/// its launcher (xcyos-syndr: xcyos-session brings the keyboard, renderer and GPU environment and tells the user services
/// the desktop is up), then any syndr session, then niri
pub fn default_session(sessions: &[Session], last: &str, system: &str) -> usize {
    let at = |f: &dyn Fn(&Session) -> bool| sessions.iter().position(f);
    let sys = if system.is_empty() { String::new() } else { format!("xcyos-{system}") };
    at(&|s| !last.is_empty() && s.id == last)
        .or_else(|| at(&|s| !sys.is_empty() && s.id == sys))
        .or_else(|| at(&|s| s.id == "xcyos-syndr"))
        .or_else(|| at(&|s| s.id.contains("syndr")))
        .or_else(|| at(&|s| s.id.contains("niri")))
        .unwrap_or(0)
}

/// the desktop xcyOS starts by default: COMPOSITOR= of /etc/xcyos/session.conf, when it names one (not `auto`)
pub fn system_desktop() -> String {
    std::fs::read_to_string("/etc/xcyos/session.conf").map(|t| conf_desktop(&t)).unwrap_or_default()
}

/// COMPOSITOR= of a session.conf text: a plain name, `auto` and anything odd → empty
pub fn conf_desktop(text: &str) -> String {
    let v = text.lines().rev().find_map(|l| l.trim().strip_prefix("COMPOSITOR=")).unwrap_or("").trim().trim_matches(|c| c == '"' || c == '\'');
    let v = v.to_ascii_lowercase();
    if v == "auto" || v.is_empty() || v.len() > 32 || !v.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') { String::new() } else { v }
}

/// the command when no session file is there: xcyOS's launcher for syndr, else syndr's own session script
pub fn fallback_cmd(have: impl Fn(&str) -> bool) -> Vec<String> {
    if have("xcyos-session") {
        vec!["xcyos-session".into(), "syndr".into()]
    } else {
        vec!["syndr-session".into()]
    }
}

/// есть ли программа в PATH (для fallback_cmd)
pub fn in_path(p: &str) -> bool {
    !p.contains('/') && !p.is_empty() && runnable(p)
}

/// последний вход: пользователь и сеанс
pub fn last() -> (String, String) {
    let t = std::fs::read_to_string(Path::new(STATE).join("last")).unwrap_or_default();
    let mut it = t.lines().map(|l| l.trim().to_string());
    (it.next().unwrap_or_default(), it.next().unwrap_or_default())
}

pub fn remember(user: &str, session: &str) {
    let d = Path::new(STATE);
    if d.is_dir() {
        let _ = yarro_px::paths::write_atomic(&d.join("last"), &format!("{user}\n{session}\n"));
    }
}

/// вид, выложенный шеллом: настройки в формате ~/.config/yarro/shell.json. Файл пишет пользователь: читается
/// только обычный файл (не ссылка) и не больше мегабайта (fifo или /dev/zero под этим именем не подвесят вход)
pub fn look_json() -> serde_json::Value {
    yarro_px::paths::read_capped_nofollow(&look_dir().join("look.json"), 1 << 20).and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(serde_json::Value::Null)
}

/// что настроено для экрана входа (вкладка шелла «экран входа», ключи greet* в look.json)
#[derive(Clone, Debug)]
pub struct Opts {
    /// пользователи списком (иначе имя вводят сами)
    pub list: bool,
    pub host: bool,
    pub clock: bool,
    pub power: bool,
    pub kanji: bool,
    /// плотность вуали над обоями
    pub dim: f32,
    /// погасить мониторы после стольких минут простоя (0 — никогда)
    pub off_min: u32,
}

impl Opts {
    pub fn from(v: &serde_json::Value) -> Opts {
        let b = |k: &str, d: bool| v.get(k).and_then(|x| x.as_bool()).unwrap_or(d);
        Opts {
            list: v.get("greetUsers").and_then(|x| x.as_str()) != Some("name"),
            host: b("greetHost", true),
            clock: b("greetClock", true),
            power: b("greetPower", true),
            kanji: b("wallKanji", true),
            dim: v.get("greetDim").and_then(|x| x.as_f64()).map(|x| x as f32).filter(|x| x.is_finite()).unwrap_or(0.55).clamp(0.0, 0.95),
            off_min: v.get("greetOff").and_then(|x| x.as_u64()).unwrap_or(2).min(240) as u32,
        }
    }
}

/// обои: картинка шелла, уже обрезанная и в тонах палитры (размер первого монитора). Читается с
/// потолками: файл ≤ 48 МБ, сторона ≤ 8K, память декодера ≤ 160 МБ; RGB сразу в пиксели холста
pub fn wall() -> Option<Img> {
    let bytes = yarro_px::paths::read_capped_nofollow(&look_dir().join("wall.png"), 48 << 20)?;
    let mut r = image::ImageReader::with_format(std::io::Cursor::new(&bytes), image::ImageFormat::Png);
    let mut lim = image::Limits::default();
    lim.max_image_width = Some(8192);
    lim.max_image_height = Some(8192);
    lim.max_alloc = Some(160 << 20);
    r.limits(lim);
    let img = r.decode().ok()?;
    drop(bytes);
    let (w, h) = (img.width() as i32, img.height() as i32);
    let px: Vec<u32> = match img {
        image::DynamicImage::ImageRgb8(i) => i.pixels().map(|p| 0xff00_0000 | (p.0[0] as u32) << 16 | (p.0[1] as u32) << 8 | p.0[2] as u32).collect(),
        other => {
            let i = other.to_rgba8();
            let out = yarro_px::icons::from_rgba(&i);
            drop(i);
            yarro_px::trim_heap();
            return Some(out);
        }
    };
    yarro_px::trim_heap();
    Some(Img { w, h, px })
}

/// logind или elogind: кнопки питания работают (loginctl; polkit пускает активный местный сеанс).
/// Без них (голый seatd) выключить машину экран входа не может — кнопок нет
pub fn power_ok() -> bool {
    Path::new("/run/systemd/seats").is_dir() && runnable("loginctl")
}

/// как идёт запуск — для greet-session ($XDG_RUNTIME_DIR/xcy-login.status, папка своя): «up N» —
/// первый кадр на экране через N мс после старта, «session N» — greetd запускает сеанс. Пишется
/// до выхода, поэтому быстрый вход никогда не сочтётся сбоем
pub fn status(what: &str, ms: u128) {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let Some(d) = std::env::var_os("XDG_RUNTIME_DIR").filter(|d| !d.is_empty()) else { return };
    let p = Path::new(&d).join("xcy-login.status");
    if let Ok(mut f) = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).custom_flags(libc::O_NOFOLLOW).open(p) {
        let _ = writeln!(f, "{what} {ms}");
    }
}

pub fn hostname() -> String {
    std::fs::read_to_string("/proc/sys/kernel/hostname").map(|s| s.trim().to_string()).unwrap_or_default()
}

/// язык системы, когда в виде не задан: LANG greetd или /etc/locale.conf
pub fn sys_lang() -> String {
    if let Some(l) = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty())) {
        return l;
    }
    let t = std::fs::read_to_string("/etc/locale.conf").unwrap_or_default();
    t.lines().find_map(|l| l.strip_prefix("LANG=")).map(|v| v.trim_matches('"').to_string()).unwrap_or_default()
}

/// the session command through yarro's wrapper (xcy-login-session): only the plain `niri-session`, and only when the wrapper is there;
/// another session (GNOME, Plasma, …) is left alone
pub fn wrap_session(cmd: Vec<String>, wrapper: &std::path::Path) -> Vec<String> {
    if cmd.first().map(String::as_str) == Some("niri-session") && wrapper.is_file() {
        let mut v = vec![wrapper.to_string_lossy().to_string()];
        v.extend(cmd.into_iter().skip(1));
        v
    } else {
        cmd
    }
}

#[cfg(test)]
mod tests {
    use super::split_exec;
    #[test]
    fn the_niri_session_goes_through_the_wrapper_only_when_it_is_there() {
        let d = std::env::temp_dir().join(format!("yarro-wrap-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&d);
        let w = d.join("xcy-login-session");
        assert_eq!(crate::data::wrap_session(vec!["niri-session".into()], &w), vec!["niri-session"], "no wrapper: unchanged");
        std::fs::write(&w, "#!/bin/sh\n").unwrap();
        assert_eq!(crate::data::wrap_session(vec!["niri-session".into()], &w), vec![w.to_string_lossy().to_string()]);
        assert_eq!(crate::data::wrap_session(vec!["gnome-session".into()], &w), vec!["gnome-session"], "other sessions are left alone");
        let _ = std::fs::remove_file(&w);
    }

    fn session(id: &str) -> crate::data::Session {
        crate::data::Session { id: id.into(), name: id.into(), cmd: vec![id.into()], desktops: String::new() }
    }

    // a plain syndr.desktop sorts before xcyos-syndr.desktop: picked first, the session skipped xcyos-session
    #[test]
    fn the_xcyos_desktop_comes_before_a_plain_syndr_session() {
        let v: Vec<_> = ["niri", "syndr", "xcyos", "xcyos-syndr"].into_iter().map(session).collect();
        assert_eq!(crate::data::default_session(&v, "", ""), 3);
        assert_eq!(crate::data::default_session(&v, "niri", ""), 0, "the last session wins");
        assert_eq!(crate::data::default_session(&v, "gone", ""), 3, "a removed last session falls back");
        assert_eq!(crate::data::default_session(&v[..3], "", ""), 1);
        assert_eq!(crate::data::default_session(&v[..1], "", ""), 0);
        assert_eq!(crate::data::default_session(&[], "", ""), 0);
    }

    // a niri-first install with syndr beside it: the first login offered syndr, and the system starts niri
    #[test]
    fn the_desktop_the_system_starts_comes_before_syndr() {
        let v: Vec<_> = ["xcyos", "xcyos-niri", "xcyos-syndr"].into_iter().map(session).collect();
        assert_eq!(crate::data::default_session(&v, "", "niri"), 1);
        assert_eq!(crate::data::default_session(&v, "xcyos-syndr", "niri"), 2, "the last session still wins");
        assert_eq!(crate::data::default_session(&v, "", "mango"), 2, "a desktop without an entry falls back");
        assert_eq!(crate::data::conf_desktop("# x\nCOMPOSITOR=niri\n"), "niri");
        assert_eq!(crate::data::conf_desktop("COMPOSITOR=auto\n"), "");
        assert_eq!(crate::data::conf_desktop("COMPOSITOR=\"Syndr\"\n"), "syndr");
        assert_eq!(crate::data::conf_desktop("COMPOSITOR=../x\n"), "");
        assert_eq!(crate::data::conf_desktop(""), "");
    }

    #[test]
    fn without_a_session_file_xcyos_session_starts_syndr() {
        assert_eq!(crate::data::fallback_cmd(|p| p == "xcyos-session"), vec!["xcyos-session", "syndr"]);
        assert_eq!(crate::data::fallback_cmd(|_| false), vec!["syndr-session"]);
    }

    #[test]
    fn exec() {
        assert_eq!(split_exec("niri-session"), vec!["niri-session"]);
        assert_eq!(split_exec(r#"env A=1 "/opt/my app/run" %U"#), vec!["env", "A=1", "/opt/my app/run"]);
        assert_eq!(split_exec(r#"sh -c "exec \"x\"""#), vec!["sh", "-c", "exec \"x\""]);
    }
}
