use crate::engine::Engine;
use cozy_chess::{Board, GameStatus};
use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
pub fn root() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("ChessHint")
}
pub fn record(b: &Board, mv: cozy_chess::Move, next: &Board) {
    let m = cozy_chess::util::display_uci_move(b, mv);
    let _ = std::fs::create_dir_all(root());
    let file = root().join("last.tsv");
    let prior = std::fs::read_to_string(&file).unwrap_or_default();
    let mut text = if *b != Board::default()
        && prior
            .lines()
            .last()
            .is_some_and(|s| s.ends_with(&b.to_string()))
    {
        prior
    } else {
        format!("start\t{b}\n")
    };
    text.push_str(&format!("{m}\t{next}\n"));
    let _ = std::fs::write(file, text);
}
pub fn title() -> String {
    format!("ChessHint Studio · {}", std::process::id())
}
pub fn start(path: PathBuf) -> std::io::Result<String> {
    use std::hash::{BuildHasher, RandomState};
    init_capture();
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
                "capture" => ("text/plain", capture()),
                "capture?on" if method == "POST" => {
                    set_capture(true);
                    ("text/plain", "ok".into())
                }
                "capture?off" if method == "POST" => {
                    set_capture(false);
                    ("text/plain", "ok".into())
                }
                "last" => (
                    "text/plain",
                    std::fs::read_to_string(root().join("last.tsv")).unwrap_or_default(),
                ),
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
                                "{} {} {} {}",
                                h.score.map_or("NaN".into(), |s| s.to_string()),
                                h.mv,
                                h.reply.map_or("-".into(), |m| m.to_string()),
                                h.ranked
                                    .iter()
                                    .skip(1)
                                    .map(ToString::to_string)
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

pub const DEFAULTS:&str="Ctrl+KeyX,Ctrl+Alt+KeyF,Ctrl+Alt+KeyV,Ctrl+Alt+KeyP,Ctrl+Alt+KeyQ,Insert,Ctrl+Alt+KeyS,Ctrl+Alt+KeyG";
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
    if out.len() != 8 {
        return Err(0);
    }
    Ok(out)
}
pub fn keys() -> String {
    std::fs::read_to_string(root().join("hotkeys.txt"))
        .ok()
        .filter(|s| parse_keys(s).is_ok())
        .unwrap_or_else(|| DEFAULTS.into())
}

static CAPTURE: AtomicBool = AtomicBool::new(false);
pub fn init_capture() {
    let on = std::fs::read_to_string(root().join("capture.txt")).is_ok_and(|s| s.trim() == "on");
    CAPTURE.store(on, Ordering::Relaxed);
}
pub fn capture_mode() -> bool {
    CAPTURE.load(Ordering::Relaxed)
}
pub fn set_capture(on: bool) {
    CAPTURE.store(on, Ordering::Relaxed);
    let _ = std::fs::create_dir_all(root());
    let _ = std::fs::write(root().join("capture.txt"), if on { "on" } else { "off" });
}
pub fn capture() -> String {
    if capture_mode() {
        "on".into()
    } else {
        "off".into()
    }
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
    assert_eq!(parse_keys(DEFAULTS).unwrap()[5], (0, 45));
    assert_eq!(parse_keys(&DEFAULTS.replace("Insert", "Ctrl+KeyX")), Err(5));
    assert_eq!(parse_keys(&DEFAULTS.replace("Insert", "KeyA")), Err(5));
    assert_eq!(
        parse_keys(&DEFAULTS.replace("Insert", "Shift+F8")).unwrap()[5],
        (4, 119)
    )
}
