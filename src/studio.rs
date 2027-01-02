use crate::engine::Engine;
use cozy_chess::{Board, GameStatus};
use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    path::PathBuf,
    sync::Mutex,
    time::Duration,
};
pub fn root() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("ChessHint")
}
static OVERLAY: std::sync::OnceLock<std::sync::atomic::AtomicBool> = std::sync::OnceLock::new();
fn visibility() -> &'static std::sync::atomic::AtomicBool {
    OVERLAY.get_or_init(|| {
        std::sync::atomic::AtomicBool::new(
            std::fs::read_to_string(root().join("overlay.txt"))
                .as_deref()
                .ok()
                != Some("0"),
        )
    })
}
pub fn overlay() -> bool {
    visibility().load(std::sync::atomic::Ordering::Relaxed)
}
fn set_overlay(value: &str) -> std::io::Result<()> {
    std::fs::create_dir_all(root())?;
    std::fs::write(root().join("overlay.txt"), value)?;
    visibility().store(value == "1", std::sync::atomic::Ordering::Relaxed);
    Ok(())
}
fn recording_ids(root: &std::path::Path) -> Vec<u128> {
    let mut ids = std::fs::read_dir(root.join("games"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            entry
                .file_name()
                .to_str()?
                .strip_suffix(".tsv")?
                .parse::<u128>()
                .ok()
        })
        .collect::<Vec<_>>();
    ids.sort_unstable_by(|a, b| b.cmp(a));
    ids
}

// Older builds only kept last.tsv. Preserve it before the next game replaces it.
pub fn preserve_last(root: &std::path::Path) -> std::io::Result<()> {
    use std::fs;
    let last = root.join("last.tsv");
    let text = match fs::read_to_string(&last) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        result => result?,
    };
    if text.trim().is_empty() {
        return Ok(());
    }
    let dir = root.join("games");
    for id in recording_ids(root) {
        if fs::read_to_string(dir.join(format!("{id}.tsv"))).is_ok_and(|s| s == text) {
            return Ok(());
        }
    }
    let id = fs::metadata(last)?
        .modified()?
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    fs::create_dir_all(&dir)?;
    fs::File::create_new(dir.join(format!("{id}.tsv")))?.write_all(text.as_bytes())
}

fn catalog(root: &std::path::Path) -> String {
    let last = std::fs::read_to_string(root.join("last.tsv")).unwrap_or_default();
    let mut lines = Vec::new();
    let mut seen = false;
    let summary = |id: &str, time: u128, text: &str| {
        let moves: Vec<_> = text
            .lines()
            .skip(1)
            .filter_map(|row| row.split_once('\t').map(|(m, _)| m))
            .collect();
        let end = text
            .lines()
            .last()
            .and_then(|row| row.split_once('\t'))
            .and_then(|(_, fen)| fen.parse::<Board>().ok());
        let mark = match &end {
            Some(b) if b.status() == GameStatus::Won => "#",
            Some(b) if !b.checkers().is_empty() => "+",
            _ => "",
        };
        let start = text
            .lines()
            .next()
            .and_then(|row| row.strip_prefix("start\t"))
            .unwrap_or_default();
        let fragment = u8::from(start != Board::default().to_string());
        let fen = end.map(|b| b.to_string()).unwrap_or_default();
        format!(
            "{id}\t{time}\t{}\t{mark}\t{fragment}\t{fen}\t{}",
            moves.len(),
            moves.iter().take(6).copied().collect::<Vec<_>>().join(" ")
        )
    };
    for id in recording_ids(root) {
        let path = root.join("games").join(format!("{id}.tsv"));
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        if text.trim().is_empty() {
            continue;
        }
        seen |= text == last;
        lines.push(summary(&id.to_string(), id, &text));
    }
    if !seen && !last.trim().is_empty() {
        let time = std::fs::metadata(root.join("last.tsv"))
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .unwrap_or_default()
            .as_nanos();
        lines.insert(0, summary("last", time, &last));
    }
    lines.join("\n")
}

#[test]
fn legacy_recording_survives_new_games() {
    let dir = std::env::temp_dir().join(format!(
        "chess-history-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir(&dir).unwrap();
    let mut board = Board::default();
    board.play("e2e4".parse().unwrap());
    std::fs::write(
        dir.join("last.tsv"),
        format!("start\t{}\ne2e4\t{board}\n", Board::default()),
    )
    .unwrap();
    assert!(catalog(&dir).starts_with("last\t"));
    preserve_last(&dir).unwrap();
    preserve_last(&dir).unwrap();
    assert_eq!(catalog(&dir).lines().count(), 1);
    std::fs::write(dir.join("last.tsv"), "").unwrap();
    assert!(catalog(&dir).ends_with(&format!("\t1\t\t0\t{board}\te2e4")));
    std::fs::remove_dir_all(dir).unwrap();
}
pub fn title() -> String {
    format!("ChessHint Studio · {}", std::process::id())
}
pub fn start(path: PathBuf) -> std::io::Result<String> {
    use std::hash::{BuildHasher, RandomState};
    init_learn();
    let listener =
        TcpListener::bind("127.0.0.1:43678").or_else(|_| TcpListener::bind("127.0.0.1:0"))?;
    let host = listener.local_addr()?.to_string();
    let token = format!(
        "{:016x}{:016x}",
        RandomState::new().hash_one(1),
        RandomState::new().hash_one(2)
    );
    let url = format!("http://{host}/{token}/");
    std::thread::spawn(move || {
        let mut engine = None;
        for mut client in listener.incoming().flatten() {
            let _ = client.set_read_timeout(Some(Duration::from_secs(2)));
            let _ = client.set_write_timeout(Some(Duration::from_secs(2)));
            let mut buf = BufReader::new(&client);
            let mut first = String::new();
            if buf.read_line(&mut first).is_err() {
                continue;
            }
            let method = if first.starts_with("POST ") {
                "POST"
            } else {
                "GET"
            };
            let Some(route) = first
                .strip_prefix(&format!("{method} /{token}/"))
                .and_then(|s| s.split_once(' '))
                .map(|s| s.0)
            else {
                continue;
            };
            let mut local = false;
            for line in buf.lines().take(64).map_while(Result::ok) {
                if line.is_empty() {
                    break;
                }
                if line.eq_ignore_ascii_case(&format!("Host: {host}")) {
                    local = true
                }
            }
            if !local {
                continue;
            }
            let (kind, body) = match route {
                "openings" => ("text/plain", include_str!("openings.tsv").into()),
                "" => (
                    "text/html",
                    include_str!("../ui/index.html").replace(
                        "<title>ChessHint Studio</title>",
                        &format!("<title>{}</title>", title()),
                    ),
                ),
                "chess.js" => (
                    "text/javascript",
                    include_str!("../ui/chess.js").to_string(),
                ),
                "app.js" => ("text/javascript", include_str!("../ui/app.js").to_string()),
                "keys" => ("text/plain", keys()),
                s if method == "POST" && s.starts_with("keys?") && s.len() < 210 => {
                    ("text/plain", change(&s[5..]))
                }
                "mouse" => ("text/plain", MOUSE.lock().unwrap().clone()),
                r if method == "POST" && r.starts_with("mouse?") => {
                    let value = &r[6..];
                    let ok = valid_mouse(value) && save_mouse(value).is_ok();
                    ("text/plain", if ok { "ok" } else { "error" }.into())
                }
                "rating" => ("text/plain", rating().to_string()),
                r if method == "POST" && r.starts_with("rating?") => {
                    let ok = parse_rating(&r[7..]).is_some_and(|n| save_rating(n).is_ok());
                    ("text/plain", if ok { "ok" } else { "error" }.into())
                }
                "learn" => ("text/plain", learn()),
                r if method == "POST" && r.starts_with("learn?") => {
                    if let Some(mode) = crate::learn::Mode::from_key(&r[6..]) {
                        let result = if set_learn(mode).is_ok() {
                            "ok"
                        } else {
                            "save failed"
                        };
                        ("text/plain", result.into())
                    } else {
                        ("text/plain", "bad mode".into())
                    }
                }
                "overlay" => ("text/plain", u8::from(overlay()).to_string()),
                "overlay?0" | "overlay?1" if method == "POST" => (
                    "text/plain",
                    if set_overlay(&route[8..]).is_ok() {
                        "ok"
                    } else {
                        "error"
                    }
                    .into(),
                ),
                "games" => (
                    "text/plain",
                    recording_ids(&root())
                        .iter()
                        .map(u128::to_string)
                        .collect::<Vec<_>>()
                        .join("\n"),
                ),
                "recordings" => ("text/plain", catalog(&root())),
                r if r.starts_with("game?") => {
                    let Ok(id) = r[5..].parse::<u128>() else {
                        continue;
                    };
                    (
                        "text/plain",
                        std::fs::read_to_string(root().join("games").join(format!("{id}.tsv")))
                            .unwrap_or_default(),
                    )
                }
                "last" => (
                    "text/plain",
                    std::fs::read_to_string(root().join("last.tsv")).unwrap_or_default(),
                ),
                r if r.starts_with("grades?") => {
                    let Ok(b) = r[7..].replace('_', " ").parse::<Board>() else {
                        continue;
                    };
                    if engine.is_none() {
                        engine = Engine::start(&path).ok()
                    }
                    let data = match engine
                        .as_mut()
                        .and_then(|e| crate::grades::analyse(e, &b).ok())
                    {
                        Some(grades) => grades
                            .iter()
                            .map(|g| {
                                format!("{} {} {} {}", g.mv, g.level, u8::from(g.marker), g.loss)
                            })
                            .collect::<Vec<_>>()
                            .join("\n"),
                        None => {
                            engine = None;
                            "error".into()
                        }
                    };
                    ("text/plain", data)
                }
                _ => {
                    let Some(b) = route
                        .strip_prefix("eval?")
                        .and_then(|s| s.replace('_', " ").parse::<Board>().ok())
                    else {
                        continue;
                    };
                    if engine.is_none() {
                        engine = Engine::start(&path).ok()
                    }
                    let value = match b.status() {
                        GameStatus::Won => "-10000 - -".into(),
                        GameStatus::Drawn => "0 - -".into(),
                        _ => match engine
                            .as_mut()
                            .and_then(|e| e.suggest(&b, false).ok().flatten())
                        {
                            Some(h) => format!(
                                "{} {} {} {}|{}",
                                h.score.map_or("NaN".into(), |s| s.to_string()),
                                h.mv,
                                h.reply.map_or("-".into(), |m| m.to_string()),
                                h.ranked
                                    .iter()
                                    .skip(1)
                                    .map(ToString::to_string)
                                    .collect::<Vec<_>>()
                                    .join(" "),
                                h.ranked
                                    .iter()
                                    .map(|m| h.evaluation(*m))
                                    .collect::<Vec<_>>()
                                    .join(" ")
                            ),
                            None => {
                                engine = None;
                                "error".into()
                            }
                        },
                    };
                    ("text/plain", value)
                }
            };
            let _=write!(client,"HTTP/1.1 200 OK\r\nContent-Type: {kind}; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nX-Frame-Options: DENY\r\n\r\n{body}",body.len());
        }
    });
    Ok(url)
}

pub const DEFAULTS:&str="Ctrl+KeyX,Ctrl+Alt+KeyF,Ctrl+Alt+KeyV,Ctrl+Alt+KeyP,Ctrl+Alt+KeyQ,Insert,Ctrl+Alt+KeyS,Ctrl+Alt+KeyG,PageUp";
pub fn parse_keys(spec: &str) -> Result<Vec<(u32, u32)>, usize> {
    let mut out = Vec::new();
    for (i, key) in spec.split(',').enumerate() {
        let mut parts = key.split('+');
        let code = parts.next_back().ok_or(i)?;
        let mut mods = 0;
        for m in parts {
            mods |= match m {
                "Alt" => 1,
                "Ctrl" => 2,
                "Shift" => 4,
                _ => return Err(i),
            }
        }
        let vk = match code {
            "Insert" => 45,
            "Home" => 36,
            "End" => 35,
            "PageUp" => 33,
            "PageDown" => 34,
            _ if code.starts_with('F') => {
                111 + code[1..]
                    .parse::<u32>()
                    .ok()
                    .filter(|n| (1..=11).contains(n))
                    .ok_or(i)?
            }
            _ if mods & 3 != 0 => {
                let k = code
                    .strip_prefix("Key")
                    .or_else(|| code.strip_prefix("Digit"))
                    .ok_or(i)?;
                if k.len() != 1 || !k.as_bytes()[0].is_ascii_alphanumeric() {
                    return Err(i);
                }
                k.as_bytes()[0].to_ascii_uppercase() as u32
            }
            _ => return Err(i),
        };
        if out.contains(&(mods, vk)) {
            return Err(i);
        }
        out.push((mods, vk));
    }
    if out.len() != 9 {
        return Err(0);
    }
    Ok(out)
}
fn upgrade_keys(mut spec: String) -> String {
    if spec.split(',').count() == 8 {
        for key in [
            "PageUp",
            "Ctrl+PageUp",
            "Alt+PageUp",
            "Ctrl+Alt+PageUp",
            "Shift+PageUp",
            "Ctrl+Shift+PageUp",
            "Alt+Shift+PageUp",
            "Ctrl+Alt+Shift+PageUp",
            "F11",
        ] {
            let extended = format!("{spec},{key}");
            if parse_keys(&extended).is_ok() {
                spec = extended;
                break;
            }
        }
    }
    spec
}
pub fn keys() -> String {
    std::fs::read_to_string(root().join("hotkeys.txt"))
        .ok()
        .map(upgrade_keys)
        .filter(|s| parse_keys(s).is_ok())
        .unwrap_or_else(|| DEFAULTS.into())
}

static LEARN: Mutex<crate::learn::Mode> = Mutex::new(crate::learn::Mode::Off);
pub fn init_learn() {
    let mode = std::fs::read_to_string(root().join("learn.txt"))
        .ok()
        .and_then(|s| crate::learn::Mode::from_key(s.trim()))
        .unwrap_or_default();
    *LEARN.lock().unwrap() = mode;
}
pub fn learn_mode() -> crate::learn::Mode {
    *LEARN.lock().unwrap()
}
fn set_learn(mode: crate::learn::Mode) -> std::io::Result<()> {
    let mut current = LEARN.lock().unwrap();
    std::fs::create_dir_all(root())?;
    std::fs::write(root().join("learn.txt"), mode.key())?;
    *current = mode;
    Ok(())
}
pub fn learn() -> String {
    learn_mode().key().into()
}
pub static REQUEST: std::sync::Mutex<Option<(String, std::sync::mpsc::Sender<String>)>> =
    std::sync::Mutex::new(None);
fn change(spec: &str) -> String {
    if let Err(i) = parse_keys(spec) {
        return i.to_string();
    }
    let (tx, rx) = std::sync::mpsc::channel();
    *REQUEST.lock().unwrap() = Some((spec.into(), tx));
    rx.recv_timeout(Duration::from_secs(3))
        .unwrap_or_else(|_| "timeout".into())
}
#[test]
fn shortcuts() {
    assert_eq!(parse_keys(DEFAULTS).unwrap()[8], (0, 33));
    let legacy = DEFAULTS.strip_suffix(",PageUp").unwrap();
    assert_eq!(upgrade_keys(legacy.into()), DEFAULTS);
    let custom = legacy.replace("Insert", "PageUp");
    assert_eq!(
        upgrade_keys(custom.clone()),
        format!("{custom},Ctrl+PageUp")
    );
    assert_eq!(parse_keys(DEFAULTS).unwrap()[5], (0, 45));
    assert_eq!(parse_keys(&DEFAULTS.replace("Insert", "Ctrl+KeyX")), Err(5));
    assert_eq!(parse_keys(&DEFAULTS.replace("Insert", "KeyA")), Err(5));
    assert_eq!(
        parse_keys(&DEFAULTS.replace("Insert", "Shift+F8")).unwrap()[5],
        (4, 119)
    )
}

fn parse_rating(s: &str) -> Option<u16> {
    s.trim().parse().ok().filter(|n| (400..=3000).contains(n))
}
static RATING: std::sync::LazyLock<Mutex<u16>> = std::sync::LazyLock::new(|| {
    Mutex::new(
        std::fs::read_to_string(root().join("rating.txt"))
            .ok()
            .and_then(|s| parse_rating(&s))
            .unwrap_or(1500),
    )
});
pub fn rating() -> u16 {
    *RATING.lock().unwrap()
}
fn save_rating(n: u16) -> std::io::Result<()> {
    let mut value = RATING.lock().unwrap();
    std::fs::create_dir_all(root())?;
    std::fs::write(root().join("rating.txt"), n.to_string())?;
    *value = n;
    Ok(())
}
#[test]
fn rating_limits() {
    assert_eq!(parse_rating("1500"), Some(1500));
    for s in ["399", "3001", "1.5", ""] {
        assert_eq!(parse_rating(s), None);
    }
}

fn valid_mouse(value: &str) -> bool {
    let Some((mode, dpi)) = value.rsplit_once(',') else {
        return false;
    };
    matches!(mode, "click,0" | "click,1" | "drag,0" | "drag,1")
        && dpi.bytes().all(|c| c.is_ascii_digit())
        && dpi
            .parse::<u32>()
            .is_ok_and(|v| (100..=100000).contains(&v))
}
static MOUSE: std::sync::LazyLock<Mutex<String>> = std::sync::LazyLock::new(|| {
    Mutex::new(
        std::fs::read_to_string(root().join("mouse.txt"))
            .ok()
            .map(|s| {
                if s.matches(',').count() == 1 {
                    format!("{s},800")
                } else {
                    s
                }
            })
            .filter(|s| valid_mouse(s))
            .unwrap_or_else(|| "click,0,800".into()),
    )
});
pub fn drag_move() -> bool {
    MOUSE.lock().unwrap().starts_with("drag,")
}
pub fn premove() -> bool {
    MOUSE.lock().unwrap().split(',').nth(1) == Some("1")
}
pub fn mouse_dpi() -> u32 {
    MOUSE
        .lock()
        .unwrap()
        .rsplit(',')
        .next()
        .and_then(|v| v.parse().ok())
        .unwrap_or(800)
}
fn save_mouse(value: &str) -> std::io::Result<()> {
    let mut current = MOUSE.lock().unwrap();
    std::fs::create_dir_all(root())?;
    std::fs::write(root().join("mouse.txt"), value)?;
    *current = value.into();
    Ok(())
}
