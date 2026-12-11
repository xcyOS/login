// xcy-login — экран входа xcyOS: приветствие greetd, которое рисует себя в xcywm (или niri) тем же пиксельным
// лицом, что экран блокировки шелла. Вид (палитра, обои, язык, мониторы, раскладки) выкладывает
// шелл в /var/lib/xcy-login/look; пароль уходит только в greetd.
//
//   xcy-login                  экран входа (его запускает xcywm или niri из greet-session)
//   xcy-login --demo           то же без greetd, пароль «xcyshell», Esc — выйти (в окне niri или
//                               поверх своего сеанса: кнопка «показать» в настройках шелла)
//   xcy-login xcywm [--plain]  конфиг xcywm экрана входа в stdout
//   xcy-login kdl [--plain]    конфиг niri экрана входа в stdout
//   xcy-login shot [-o DIR] [--lang en] [--size WxH]   снимки состояний в PNG без Wayland

mod app;
mod data;
mod draw;
mod greetd;
mod i18n;
mod host;
mod kdl;
mod wmcfg;

use draw::{Phase, G};
use std::path::PathBuf;
use std::time::Instant;
use xcyshell_px::font::Fonts;
use xcyshell_px::look::Look;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match args.first().map(String::as_str) {
        Some("--version") => {
            println!("xcy-login {}", env!("CARGO_PKG_VERSION"));
            0
        }
        Some("-h") | Some("--help") => {
            println!("xcy-login [--demo] | xcywm [--plain] | kdl [--plain] | shot [-o DIR] [--lang en|ru|pt-BR] [--size WxH]");
            0
        }
        Some("xcywm") => {
            let me = xcyshell_px::paths::self_exe().to_string_lossy().to_string();
            print!("{}", wmcfg::config(&data::look_json(), args.iter().any(|a| a == "--plain"), &me));
            0
        }
        Some("kdl") => {
            let me = xcyshell_px::paths::self_exe().to_string_lossy().to_string();
            print!("{}", kdl::config(&data::look_json(), args.iter().any(|a| a == "--plain"), &me));
            0
        }
        Some("shot") => shot(&args[1..]),
        _ => greet(args.iter().any(|a| a == "--demo")),
    };
    std::process::exit(code);
}

fn fonts(look: &Look) -> Fonts {
    let own = look.font("shell");
    if own.is_empty() {
        Fonts::bundled(&data::fonts_dir())
    } else {
        Fonts::with(own)
    }
}

/// состояние экрана входа из вида шелла, пользователей, сеансов и памяти о прошлом входе
fn state(v: &serde_json::Value, demo: bool) -> G {
    let look = Look::from_json(v, None);
    i18n::set(&look.lang);
    // формат часов (шелл решает сам: как на столе или свой): AM/PM, если clock12
    xcyshell_px::time::set_hour12(v.get("clock12").and_then(|x| x.as_bool()).unwrap_or(false));
    let opts = data::Opts::from(v);
    // «имя вводят сами»: список пользователей не читается и не показывается
    let users = if opts.list { data::users() } else { vec![] };
    let sessions = data::sessions();
    let (lu, ls) = data::last();
    let user = users.iter().position(|u| u.name == lu).unwrap_or(0);
    let session = sessions.iter().position(|s| s.id == ls).or_else(|| sessions.iter().position(|s| s.id.contains("xcywm"))).or_else(|| sessions.iter().position(|s| s.id.contains("niri"))).unwrap_or(0);
    let layouts: Vec<String> = v.get("kbLayout").and_then(|x| x.as_str()).unwrap_or("").split(',').map(|s| s.split('(').next().unwrap_or("").trim().to_string()).filter(|s| !s.is_empty()).collect();
    // поле с запасом: пароль не переезжает в памяти, пока его набирают (старые копии не остаются)
    let mut field = xcyshell_px::ui::Field::default();
    field.text.reserve(1024);
    let mut g = G {
        veil: xcyshell_px::face::veil(&look.theme, Some(opts.dim)),
        opts,
        look,
        wall: None,
        users,
        user,
        typed: String::new(),
        sessions,
        session,
        layouts,
        layout: 0,
        caps: false,
        field,
        phase: Phase::Pass,
        prompt: String::new(),
        status: String::new(),
        bad: false,
        fails: 0,
        shake: None,
        host: data::hostname(),
        power: data::power_ok(),
        blink: true,
        born: Instant::now(),
        gone: None,
        demo,
    };
    g.phase = g.first_phase();
    g
}

/// через эту память проходят пароли: ни дампа ядра, ни ptrace от других процессов пользователя
/// экрана входа, ни новых привилегий у дочерних (loginctl их и не просит)
fn harden() -> Result<(), String> {
    let r = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
    // SAFETY: prctl и setrlimit с постоянными аргументами
    let rc = unsafe {
        [
            ("PR_SET_DUMPABLE", libc::prctl(libc::PR_SET_DUMPABLE, 0, 0, 0, 0)),
            ("PR_SET_NO_NEW_PRIVS", libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0)),
            ("RLIMIT_CORE", libc::setrlimit(libc::RLIMIT_CORE, &r)),
        ]
    };
    match rc.iter().find(|(_, v)| *v != 0) {
        // a login screen that cannot keep passwords out of core dumps and ptrace does not start:
        // greet-session falls back to the text login
        Some((what, _)) => Err(format!("{what}: {}", std::io::Error::last_os_error())),
        None => Ok(()),
    }
}

fn greet(demo: bool) -> i32 {
    let t0 = Instant::now();
    if !demo {
        if let Err(e) = harden() {
            eprintln!("xcy-login: cannot harden the process ({e}), not asking for a password");
            return 1;
        }
    }
    // обои декодируются, пока niri отвечает на первые запросы
    let wall = std::thread::spawn(data::wall);
    let v = data::look_json();
    let mut g = state(&v, demo);
    if g.layouts.is_empty() {
        // вид не выложен: раскладки — у композитора («English (US)» → «en», у xcywm сразу код)
        if let Some((names, cur)) = host::layouts() {
            g.layouts = names.iter().map(|n| n.chars().take(2).collect::<String>().to_lowercase()).collect();
            g.layout = cur;
        }
    }
    if g.sessions.is_empty() {
        g.status = i18n::tr("нет сеансов Wayland").to_string();
    }
    let f = fonts(&g.look);
    let w = wall.join().ok().flatten();
    g.set_wall(w);
    g.born = Instant::now();
    xcyshell_px::shed_code_later(10);
    app::run(g, f, t0)
}

/// offscreen-снимки: ввод пароля, проверка, ошибка, вопрос PAM, ввод имени
fn shot(args: &[String]) -> i32 {
    let mut out = PathBuf::from("shots");
    let mut lang = String::new();
    // размер кадра: 1280×720 для проверок, 1920×1080 для README (tools/readme-shots.sh)
    let (mut w, mut h) = (1280, 720);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "-o" => out = it.next().map(PathBuf::from).unwrap_or(out),
            "--lang" => lang = it.next().cloned().unwrap_or_default(),
            "--size" => {
                if let Some((a, b)) = it.next().and_then(|s| s.split_once('x')) {
                    w = a.parse().unwrap_or(w).clamp(320, 7680);
                    h = b.parse().unwrap_or(h).clamp(240, 4320);
                }
            }
            _ => {}
        }
    }
    let mut v = data::look_json();
    if v.is_null() {
        // вид не выложен (машина без экрана входа): вид шелла
        v = std::fs::read_to_string(xcyshell_px::paths::shell_settings()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(serde_json::Value::Null);
    }
    if !v.is_object() {
        // ни вида экрана входа, ни настроек шелла: пустой вид, иначе «animations: false» ниже не запишется и снимок поймает
        // первый кадр появления — сплошной чёрный (так выглядели все десять картинок на машине без look.json)
        v = serde_json::json!({});
    }
    if let Some(o) = v.as_object_mut() {
        o.insert("animations".into(), false.into());
        if !lang.is_empty() {
            o.insert("lang".into(), lang.clone().into());
        }
        if o.get("kbLayout").and_then(|x| x.as_str()).unwrap_or("").is_empty() {
            o.insert("kbLayout".into(), "us,ru".into());
        }
    }
    // русская надпись без перевода — ошибка на любом языке, кроме русского; `--fit`: надписи, которым тесно
    let audit = !matches!(xcyshell_px::i18n::normalize(&lang), "ru" | "");
    i18n::audit(audit);
    xcyshell_px::gfx::watch_text(args.iter().any(|a| a == "--fit"));
    let _ = std::fs::create_dir_all(&out);
    let mut bad = 0;
    let wall = data::wall();
    let mut fonts = fonts(&Look::from_json(&v, None));
    let mut ic = xcyshell_px::icons::Icons::new("");
    for target in ["pass", "busy", "wrong", "caps", "prompt", "name", "other", "second", "minimal", "demo"] {
        let mut g = state(&v, target == "demo");
        g.opts.list = true;
        g.set_wall(if target == "minimal" { None } else { wall.clone() });
        g.host = "xcyshell".into();
        g.power = true;
        g.blink = true;
        g.users = vec![data::User { name: "xcyshell".into(), real: "xcyshell".into() }, data::User { name: "guest".into(), real: String::new() }];
        g.user = 0;
        g.phase = Phase::Pass;
        g.sessions = vec![data::Session { id: "niri".into(), name: "Niri".into(), cmd: vec!["niri-session".into()], desktops: "niri".into() }];
        g.session = 0;
        match target {
            "pass" => g.field.set("xxxxxx"),
            "busy" => g.phase = Phase::Busy,
            "wrong" => g.fails = 2,
            "caps" => {
                g.field.set("xxxxxx");
                g.fails = 1;
                g.caps = true;
            }
            "prompt" => {
                g.phase = Phase::Prompt { hidden: false };
                g.prompt = "Verification code:".into();
            }
            "name" => {
                g.opts.list = false;
                g.users.clear();
                g.phase = Phase::Name;
                g.field.set("xcyshell");
            }
            "other" => {
                g.user = g.users.len();
                g.phase = Phase::Name;
            }
            "minimal" => {
                g.opts.clock = false;
                g.opts.host = false;
                g.opts.power = false;
                g.opts.kanji = false;
            }
            _ => {}
        }
        let mut buf = vec![0u32; (w * h) as usize];
        {
            let mut ui = draw::Ui { cv: xcyshell_px::gfx::Canvas::new(&mut buf, w, h), f: &mut fonts, ic: &mut ic, t: g.look.theme, zones: vec![], ptr: None, down: false, anim: false, blink: true, tr: i18n::tr };
            draw::draw(&mut ui, &g, w, h, target != "second");
        }
        let rgba: Vec<u8> = buf.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8, 255]).collect();
        let path = out.join(format!("greet-{target}.png"));
        let _ = image::save_buffer(&path, &rgba, w as u32, h as u32, image::ColorType::Rgba8);
        println!("{}", path.display());
        for p in xcyshell_px::gfx::fit_report() {
            println!("  layout [{target}]: {p}");
            bad = 1;
        }
        if audit {
            for m in i18n::take_missed() {
                println!("  untranslated [{target}]: {m}");
                bad = 1;
            }
        }
    }
    bad
}
