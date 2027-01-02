use crate::{
    engine::{Engine, Hint},
    grades::Grade,
    position::Position,
    vision::{Image, Rect},
};
use cozy_chess::{Board, Color, Move, Square};
use std::{
    mem::{size_of, zeroed},
    path::PathBuf,
    ptr::{null, null_mut},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc::{channel, Receiver, Sender},
        Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

#[derive(Clone, Default)]
struct Scene {
    area: Rect,
    style: Option<crate::perspective::Style>,
    pos: Option<Position>,
    hints: Vec<Hint>,
    last_mover: Option<Color>,
    opening: Option<&'static str>,
    stale: bool,
    training: bool,
    mode: crate::learn::Mode,
    status: String,
    help: bool,
}
#[derive(Default)]
struct Display {
    scene: Scene,
    dirty: bool,
}
type Shared = Arc<Mutex<Display>>;
fn publish(screen: &Shared, s: &Scene) {
    let mut d = screen.lock().unwrap();
    d.scene = s.clone();
    d.dirty = true;
}
struct Play {
    area: Rect,
    cells: crate::position::Cells,
    flip: bool,
    mv: Move,
    pressed: Instant,
}

impl Scene {
    fn play_request(&self) -> Option<Play> {
        if self.stale || self.help {
            return None;
        }
        let p = self.pos.as_ref()?;
        let [hint] = self.hints.as_slice() else {
            return None;
        };
        let mut mv = *hint.ranked.first()?;
        if !p.is_learn() && self.mode.exercise().is_none() {
            let [board] = p.boards.as_slice() else {
                return None;
            };
            let legal = cozy_chess::util::parse_uci_move(board, &mv.to_string()).ok()?;
            if board.side_to_move() != hint.side || !board.is_legal(legal) {
                return None;
            }
            let player = if p.flip { Color::Black } else { Color::White };
            if crate::studio::premove() && hint.side != player {
                if hint.mv != mv {
                    return None;
                }
                mv = crate::engine::pawn_recapture(board, mv, hint.reply?)?;
            }
        }
        Some(Play {
            area: self.area,
            cells: p.a,
            flip: p.flip,
            mv,
            pressed: Instant::now(),
        })
    }
}

fn square_center(
    r: Rect,
    style: Option<crate::perspective::Style>,
    flip: bool,
    sq: Square,
) -> (i32, i32) {
    let i = (sq as i32) ^ if flip { 7 } else { 56 };
    let (dx, dy) = if let Some(t) = style {
        t.point(
            r.n,
            ((i % 8) as f32 + 0.5) / 8.,
            ((i / 8) as f32 + 0.5) / 8.,
        )
    } else {
        ((i % 8 * 2 + 1) * r.n / 16, (i / 8 * 2 + 1) * r.n / 16)
    };
    (r.x + dx, r.y + dy)
}

// Low-level mouse callbacks run on the installing message-loop thread.
thread_local! {
    static BOARD_WINDOW: std::cell::Cell<HWND> = const {std::cell::Cell::new(null_mut())};
    static MOUSE5_HELD: std::cell::Cell<bool> = const {std::cell::Cell::new(false)};
}
const PLAY_MOUSE5: u32 = WM_APP + 5;
unsafe extern "system" fn mouse_hook(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code >= 0
        && matches!(w as u32, WM_XBUTTONDOWN | WM_XBUTTONUP)
        && (*(l as *const MSLLHOOKSTRUCT)).mouseData >> 16 == XBUTTON2 as u32
    {
        if w as u32 == WM_XBUTTONUP {
            if MOUSE5_HELD.replace(false) {
                return 1;
            }
        } else if MOUSE5_HELD.get() {
            return 1;
        } else {
            let host = BOARD_WINDOW.get();
            if !host.is_null()
                && GetForegroundWindow() == host
                && PostMessageW(null_mut(), PLAY_MOUSE5, host as usize, 0) != 0
            {
                MOUSE5_HELD.set(true);
                return 1;
            }
        }
    }
    CallNextHookEx(null_mut(), code, w, l)
}

struct HeldButton(bool);
impl Drop for HeldButton {
    fn drop(&mut self) {
        if self.0 {
            unsafe {
                let mut up: INPUT = zeroed();
                up.r#type = INPUT_MOUSE;
                up.Anonymous.mi.dwFlags = MOUSEEVENTF_LEFTUP;
                SendInput(1, &up, size_of::<INPUT>() as i32);
            }
        }
    }
}

unsafe fn glide_to(
    host: HWND,
    target: crate::motion::Point,
    previous: Option<crate::motion::Point>,
    dragging: bool,
) -> bool {
    let mut pt: POINT = zeroed();
    if GetCursorPos(&mut pt) == 0 {
        return false;
    }
    let mut last = (pt.x, pt.y);
    if previous.is_some_and(|p| p != last) {
        return false;
    }
    let mut path = crate::motion::Glide::new(last, target);
    let mut speed = 10u32;
    if SystemParametersInfoW(SPI_GETMOUSESPEED, 0, (&mut speed as *mut u32).cast(), 0) == 0
        || !(1..=20).contains(&speed)
    {
        speed = 10;
    }
    let monitor = MonitorFromPoint(
        POINT {
            x: target.0,
            y: target.1,
        },
        MONITOR_DEFAULTTONEAREST,
    );
    let (mut dx, mut dy) = (96, 96);
    if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) != 0 || dx == 0 {
        dx = 96;
    }
    path.tune(crate::studio::mouse_dpi(), speed, dx);
    let start = Instant::now();
    loop {
        if GetForegroundWindow() != host
            || (GetAsyncKeyState(VK_LBUTTON as i32) < 0) != dragging
            || GetAsyncKeyState(VK_ESCAPE as i32) < 0
            || GetCursorPos(&mut pt) == 0
            || (pt.x, pt.y) != last
        {
            return false;
        }
        let ms = start.elapsed().as_millis() as u64;
        last = path.at(ms);
        if SetCursorPos(last.0, last.1) == 0 {
            return false;
        }
        if ms >= path.millis {
            return true;
        }
        thread::sleep(Duration::from_millis(7));
    }
}

fn play_once(s: &Scene, req: &Play, host: HWND) -> bool {
    let Some(p) = s.pos.as_ref() else {
        return false;
    };
    let r = s.area;
    if host.is_null()
        || s.stale
        || s.help
        || r != req.area
        || p.flip != req.flip
        || p.a != req.cells
        || req.pressed.elapsed() > Duration::from_millis(350)
        || owner(r, s.style) != host
    {
        return false;
    }
    let Some(frame) = grab(r.x, r.y, r.n, s.style.map_or(r.n, |t| t.height(r.n))) else {
        return false;
    };
    let raw = match s.style {
        Some(t) => t.read(&frame, Some(p), None),
        None => frame.read(Rect { x: 0, y: 0, n: r.n }),
    };
    let Some(mut view) = raw else {
        return false;
    };
    if p.flip {
        view.reverse();
    }
    if view != p.a {
        return false;
    }
    let [Some(from), Some(to)] =
        [req.mv.from, req.mv.to].map(|sq| crate::motion::click_point(r, s.style, p.flip, sq))
    else {
        return false;
    };
    let points = [from, to];
    unsafe {
        let focused = |(x, y)| {
            GetForegroundWindow() == host
                && GetAncestor(WindowFromPoint(POINT { x, y }), GA_ROOT) == host
        };
        if !points.iter().copied().all(focused) {
            return false;
        }
        let drag = crate::studio::drag_move();
        let mut held = HeldButton(false);
        let mut previous = None;
        for (x, y) in points {
            let dragging = held.0;
            if !focused((x, y))
                || (GetAsyncKeyState(VK_LBUTTON as i32) < 0) != dragging
                || !glide_to(host, (x, y), previous, dragging)
            {
                return false;
            }
            thread::sleep(Duration::from_millis(15));
            let mut cursor: POINT = zeroed();
            if !focused((x, y))
                || (GetAsyncKeyState(VK_LBUTTON as i32) < 0) != dragging
                || GetAsyncKeyState(VK_ESCAPE as i32) < 0
                || GetCursorPos(&mut cursor) == 0
                || cursor.x != x
                || cursor.y != y
            {
                return false;
            }
            let clicks = [MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP].map(|flags| {
                let mut input: INPUT = zeroed();
                input.r#type = INPUT_MOUSE;
                input.Anonymous.mi.dwFlags = flags;
                input
            });
            let events = if !drag {
                &clicks[..]
            } else if dragging {
                &clicks[1..]
            } else {
                &clicks[..1]
            };
            let sent = SendInput(
                events.len() as u32,
                events.as_ptr(),
                size_of::<INPUT>() as i32,
            ) as usize;
            if sent > 0 {
                held.0 = events[sent - 1].Anonymous.mi.dwFlags == MOUSEEVENTF_LEFTDOWN;
            }
            if sent != events.len() {
                return false;
            }
            previous = Some((x, y));
            thread::sleep(Duration::from_millis(35));
        }
    }
    true
}

enum Action {
    Play(Play),
    Pick(i32, i32),
    Flip,
    Training,
    Pause,
    Help,
}
struct Job {
    key: Option<u64>,
    boards: Vec<Board>,
    training: bool,
    mode: crate::learn::Mode,
    learn: Option<crate::position::Cells>,
    context: crate::learn::Context,
}
fn engine_path() -> Option<PathBuf> {
    use std::fs;
    let data: &[u8] = include_bytes!("../vendor/stockfish.exe");
    let root = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("ChessHint");
    fs::create_dir_all(&root).ok()?;
    let path = root.join("stockfish-17.1.exe");
    if fs::read(&path).ok().as_deref() != Some(data) {
        let temp = root.join(format!("sf-{}.tmp", std::process::id()));
        fs::write(&temp, data).ok()?;
        fs::rename(&temp, &path).ok()?;
    }
    Some(path)
}
#[derive(Clone, Copy)]
enum Stage {
    Quick,
    Deepening,
    Done,
}
fn worker(
    rx: Receiver<Job>,
    tx: Sender<(u64, Stage, Result<Vec<Hint>, String>)>,
    current: Arc<AtomicU64>,
) {
    let mut engine = engine_path().and_then(|path| Engine::start(&path).ok());
    let mut pending = None;
    while let Some(mut job) = pending.take().or_else(|| rx.recv().ok()) {
        for newer in rx.try_iter() {
            // Speculative analysis must never displace a confirmed request.
            if newer.key.is_some() || job.key.is_none() {
                job = newer;
            }
        }
        if let Some(learn) = job.learn.take() {
            if let Some(key) = job.key {
                let _ = tx.send((
                    key,
                    Stage::Done,
                    Ok(crate::learn::suggestions_context(
                        &learn,
                        &job.boards,
                        job.mode,
                        job.context,
                    )),
                ));
            }
            continue;
        }
        if engine.is_none() {
            engine = engine_path().and_then(|path| Engine::start(&path).ok());
        }
        let Some(e) = engine.as_mut() else {
            if let Some(key) = job.key {
                let _ = tx.send((
                    key,
                    Stage::Done,
                    Err("Не удалось запустить встроенный Stockfish".into()),
                ));
            }
            continue;
        };
        let Some(key) = job.key else {
            if e.prepare(&job.boards[0], job.training).is_err() {
                engine = None;
            }
            continue;
        };
        let result = e.suggestions(&job.boards, job.training);
        let failed = result.is_err();
        let initial = match result.as_deref() {
            Ok([hint]) if !job.training && job.boards.len() == 1 && hint.ranked.len() > 1 => {
                Some(hint.clone())
            }
            _ => None,
        };
        if tx
            .send((
                key,
                if initial.is_some() {
                    Stage::Quick
                } else {
                    Stage::Done
                },
                result.map_err(|_| "Ошибка Stockfish".to_owned()),
            ))
            .is_err()
        {
            return;
        }
        if failed {
            engine = None;
            continue;
        }
        if let Some(mut latest) = initial {
            let mut last_update = Instant::now();
            let result = e.refine(
                &job.boards[0],
                || {
                    pending = rx.try_recv().ok();
                    pending.is_some() || current.load(Ordering::Relaxed) != key
                },
                |hint| {
                    let d = hint.depth.unwrap_or(0);
                    if d > latest.depth.unwrap_or(0)
                        && last_update.elapsed() >= Duration::from_millis(250)
                    {
                        last_update = Instant::now();
                        let _ = tx.send((key, Stage::Deepening, Ok(vec![hint.clone()])));
                        latest = hint;
                    }
                },
            );
            match result {
                Ok(Some(hint)) if hint.depth >= latest.depth => latest = hint,
                Err(_) => engine = None,
                _ => (),
            }
            // Keep the deepest displayed result if interrupted by a preview.
            if current.load(Ordering::Relaxed) == key
                && tx.send((key, Stage::Done, Ok(vec![latest]))).is_err()
            {
                return;
            }
        }
    }
}

// Capture top-down BGRA with one copy and no image codec. Only the board is
// copied on the fast path. Handles never escape the capture thread.
fn grab(x: i32, y: i32, w: i32, h: i32) -> Option<Image> {
    unsafe {
        if w <= 0 || h <= 0 {
            return None;
        }
        let screen = GetDC(null_mut());
        if screen.is_null() {
            return None;
        }
        let dc = CreateCompatibleDC(screen);
        let mut info: BITMAPINFO = zeroed();
        info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = w;
        info.bmiHeader.biHeight = -h;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let mut bits = null_mut();
        let bmp = CreateDIBSection(screen, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        let mut image = None;
        if !dc.is_null() && !bmp.is_null() && !bits.is_null() {
            let old = SelectObject(dc, bmp);
            if BitBlt(dc, 0, 0, w, h, screen, x, y, SRCCOPY) != 0 {
                GdiFlush();
                image = Some(Image {
                    w,
                    h,
                    pixels: std::slice::from_raw_parts(bits.cast::<u32>(), w as usize * h as usize)
                        .to_vec(),
                });
            }
            SelectObject(dc, old);
        }
        DeleteObject(bmp);
        DeleteDC(dc);
        ReleaseDC(null_mut(), screen);
        image
    }
}
fn desktop() -> (i32, i32, i32, i32) {
    unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    }
}
// Follow the native game/browser window across minimization and resizing.
fn owner(r: Rect, style: Option<crate::perspective::Style>) -> HWND {
    unsafe {
        GetAncestor(
            WindowFromPoint(POINT {
                x: r.x + r.n / 2,
                y: r.y + style.map_or(r.n, |t| t.height(r.n)) / 2,
            }),
            GA_ROOT,
        )
    }
}
fn minimized(hwnd: HWND) -> bool {
    unsafe { IsWindow(hwnd) != 0 && IsIconic(hwnd) != 0 }
}

#[derive(Default)]
struct Recovery {
    host: HWND,
    history: Option<Position>,
    line: crate::history::History,
    suspended: bool,
}
impl Recovery {
    fn detach(&mut self, scene: &mut Scene) {
        if let Some(p) = scene.pos.take() {
            self.history = Some(p);
        }
        scene.hints.clear();
        scene.stale = false;
        scene.status = "Поиск доски…".into();
    }
}

fn track(shared: Shared, commands: Receiver<Action>) {
    let (work, rx) = channel();
    let (results, answers) = channel();
    let generation = Arc::new(AtomicU64::new(0));
    let current = generation.clone();
    thread::spawn(move || worker(rx, results, current));

    crate::studio::init_learn();
    let mut s = Scene {
        training: false,
        status: "Поиск доски…".into(),
        ..Default::default()
    };
    publish(&shared, &s);
    let mut scan = Instant::now();
    let mut pick = None;
    let mut paused = false;
    let mut played = None;
    let mut previous = None;
    let mut key = 0;
    let mut ready = None;
    let mut force = None;
    let mut last_seen = Instant::now();
    let mut last_visible = Instant::now();
    let seed = std::env::current_exe()
        .ok()
        .and_then(|p| std::fs::read_to_string(p.with_file_name("position.fen")).ok())
        .and_then(|s| s.trim().parse::<Board>().ok());
    let mut refresh = false;
    let mut recovery = Recovery::default();
    let mut clean: Option<Image> = None;
    loop {
        let now = Instant::now();
        let current_mode = crate::studio::learn_mode();
        if s.mode != current_mode {
            s.mode = current_mode;
            s.last_mover = None;
            s.pos = None;
            s.hints.clear();
            s.status = "Поиск доски…".into();
            previous = None;
            recovery = Recovery::default();
            clean = None;
            force = None;
            scan = now;
            refresh = true;
            key = generation.fetch_add(1, Ordering::Relaxed) + 1;
            ready = None;
            publish(&shared, &s);
        }
        for cmd in commands.try_iter() {
            match cmd {
                Action::Play(req) => {
                    if !paused
                        && !refresh
                        && played != Some(key)
                        && crate::studio::overlay()
                        && play_once(&s, &req, recovery.host)
                    {
                        played = Some(key);
                        previous = None;
                    }
                }
                Action::Pick(x, y) => {
                    pick = Some((x, y));
                    scan = now;
                    paused = false;
                }
                Action::Flip => {
                    if let Some(p) = s.pos.as_ref() {
                        force = Some(!p.flip);
                        previous = None;
                        refresh = true;
                    }
                }
                Action::Training => {
                    s.training = !s.training;
                    refresh = true;
                }
                Action::Pause => {
                    paused = !paused;
                    scan = now;
                    s.status = if paused {
                        "Пауза".into()
                    } else {
                        "Поиск доски…".into()
                    };
                    s.pos = None;
                    s.hints.clear();
                    recovery = Recovery::default();
                    clean = None;
                    previous = None;
                    key = generation.fetch_add(1, Ordering::Relaxed) + 1;
                }
                Action::Help => s.help = !s.help,
            }
            publish(&shared, &s);
        }
        if paused {
            thread::sleep(Duration::from_millis(80));
            continue;
        }
        if pick.is_none() && minimized(recovery.host) {
            if !recovery.suspended {
                recovery.suspended = true;
                recovery.detach(&mut s);
                previous = None;
                clean = None;
                key = generation.fetch_add(1, Ordering::Relaxed) + 1;
                publish(&shared, &s);
            }
            thread::sleep(Duration::from_millis(60));
            continue;
        }
        if recovery.suspended {
            recovery.suspended = false;
            scan = now;
            last_visible = now;
        }
        if !recovery.host.is_null() && unsafe { IsWindow(recovery.host) == 0 } {
            recovery.host = null_mut();
        }
        for (id, stage, result) in ready.take().into_iter().chain(answers.try_iter()) {
            if id == key {
                match result {
                    Ok(h) => {
                        s.status = if matches!(stage, Stage::Quick) {
                            "Быстрая оценка".into()
                        } else if matches!(stage, Stage::Deepening) {
                            "Уточнение…".into()
                        } else if h.is_empty()
                            && (s.mode.exercise().is_some()
                                || s.pos.as_ref().is_some_and(|p| p.is_learn()))
                        {
                            "Решение не найдено".into()
                        } else {
                            String::new()
                        };
                        s.hints = h;
                    }
                    Err(msg) => s.status = msg,
                }
                publish(&shared, &s)
            }
        }
        // Never interpret the dragged sprite or its translucent source as a move.
        if unsafe { GetAsyncKeyState(VK_LBUTTON as i32) } < 0 {
            previous = None;
            last_seen = now;
            last_visible = now;
            thread::sleep(Duration::from_millis(15));
            continue;
        }
        // The cropped read below is enough while the same board is visible.
        // Leave full-screen detection for explicit picks and lost tracking.
        if now >= scan
            && (pick.is_some()
                || s.pos.is_none()
                || last_visible.elapsed() > Duration::from_millis(120)
                || last_seen.elapsed() > Duration::from_millis(500))
        {
            scan = now + Duration::from_secs(1);
            let (x, y, w, h) = desktop();
            if let Some(full) = grab(x, y, w, h) {
                let mut boxes = full.detect();
                boxes.retain(|r| full.score(*r) >= 47);
                let mut projected = crate::perspective::detect(&full);
                // Keep the 2D piece reader when the photo fit describes
                // the same board. A 10x10 grid is never a legal 8x8 crop.
                projected.retain(|(r,t)| !matches!(t, crate::perspective::Style::Photo(cam) if cam.size()==8 && boxes.iter().any(|q|q.near(*r))));
                for (q, _) in &mut projected {
                    boxes.retain(|r| !r.near(*q));
                    boxes.push(*q);
                    q.x += x;
                    q.y += y;
                }
                boxes.sort_by_key(|r| -r.n);
                for r in &mut boxes {
                    r.x += x;
                    r.y += y
                }
                let profile = |r: Rect| projected.iter().find(|(q, _)| *q == r).map(|p| p.1);
                let local = |r: Rect| Rect {
                    x: r.x - x,
                    y: r.y - y,
                    ..r
                };
                let requested = pick.take();
                let restoring = recovery.history.is_some() && s.pos.is_none();
                if requested.is_none() && restoring && !recovery.host.is_null() {
                    boxes.retain(|&r| owner(r, profile(r)) == recovery.host);
                }
                let chosen = if let Some((mx, my)) = requested {
                    boxes
                        .iter()
                        .find(|r| {
                            mx >= r.x
                                && my >= r.y
                                && mx < r.x + r.n
                                && my < r.y + profile(**r).map_or(r.n, |t| t.height(r.n))
                        })
                        .copied()
                } else {
                    let resized = if s.style.is_some()
                        && last_visible.elapsed() > Duration::from_millis(220)
                    {
                        boxes.iter().copied().find(|&r| {
                            profile(r) == s.style
                                && (recovery.host.is_null() || owner(r, s.style) == recovery.host)
                        })
                    } else {
                        None
                    };
                    resized
                        .or_else(|| {
                            s.area.locate(
                                &boxes,
                                restoring || last_seen.elapsed() > Duration::from_secs(1),
                            )
                        })
                        .or_else(|| {
                            if restoring {
                                boxes.first().copied()
                            } else {
                                None
                            }
                        })
                };
                if let Some(area) = chosen {
                    let next = profile(area);
                    let retain = s.pos.is_some()
                        && s.style.is_some_and(|t| {
                            t.retain(&full, local(s.area), local(area), next, s.stale)
                        });
                    let jitter = next == s.style
                        && s.pos.is_some()
                        && !s.stale
                        && area.n == s.area.n
                        && area.x.abs_diff(s.area.x) <= 1
                        && area.y.abs_diff(s.area.y) <= 1;
                    if requested.is_some()
                        || ((area != s.area || next != s.style) && !jitter && !retain)
                    {
                        if requested.is_some() || !area.near(s.area) {
                            let same_board = next.is_some()
                                && next == s.style
                                && area.near(s.area)
                                && !recovery.host.is_null()
                                && recovery.host == owner(area, next);
                            if requested.is_some() && !same_board {
                                recovery = Recovery::default();
                                s.pos = None;
                                s.hints.clear();
                            } else {
                                recovery.detach(&mut s);
                                recovery.host = owner(area, next);
                            }
                            key = generation.fetch_add(1, Ordering::Relaxed) + 1;
                            force = None;
                        }
                        clean = None;
                        s.style = next;
                        s.area = area;
                        previous = None;
                        last_seen = now;
                        s.stale = true;
                        s.status = "Чтение позиции…".into();
                        publish(&shared, &s);
                    }
                } else if requested.is_some() {
                    s.status = "Наведите мышь на доску и нажмите Ctrl+X".into();
                    publish(&shared, &s)
                }
            }
        }
        let r = s.area;
        if r.n > 0
            && (s.pos.is_some() || recovery.host.is_null() || owner(r, s.style) == recovery.host)
        {
            if let Some(frame) = grab(r.x, r.y, r.n, s.style.map_or(r.n, |t| t.height(r.n))) {
                let region = Rect { x: 0, y: 0, n: r.n };
                let sample = match s.style {
                    Some(t) => t.read_history(
                        &frame,
                        s.pos.as_ref().or(recovery.history.as_ref()),
                        seed.as_ref(),
                        recovery.line.boards(),
                    ),
                    None => frame.read(region),
                };
                if sample.is_some()
                    || s.style
                        .map_or_else(|| frame.score(region) >= 8, |t| t.visible(&frame, region))
                {
                    last_visible = now;
                    if matches!(s.style, Some(crate::perspective::Style::Photo(_)))
                        && !s.status.starts_with("Доска найдена")
                    {
                        s.pos = None;
                        s.hints.clear();
                        s.status = "Доска найдена. Расстановка не подтверждена".into();
                        publish(&shared, &s);
                    } else if sample.is_none()
                        && s.pos.is_none()
                        && matches!(
                            s.style,
                            Some(
                                crate::perspective::Style::Marble
                                    | crate::perspective::Style::Slate
                            )
                        )
                        && !s.status.starts_with("Доска найдена")
                    {
                        s.status = "Доска найдена. Нужна история ходов или position.fen".into();
                        publish(&shared, &s);
                    }
                }
                // Some desktop capture paths include our own layered window.
                // Compare only unobstructed pixels until the underlying board moves.
                if s.style.is_none() && frame.has_labels() {
                    if s.pos.is_none() {
                        // The renderer has not yet processed the previous detach.
                        previous = None;
                    } else if !refresh && clean.as_ref().is_some_and(|im| !frame.board_changed(im))
                    {
                        last_seen = now;
                        if s.stale {
                            s.stale = false;
                            s.status.clear();
                            publish(&shared, &s);
                        }
                    } else {
                        recovery.detach(&mut s);
                        key = generation.fetch_add(1, Ordering::Relaxed) + 1;
                        previous = None;
                        clean = None;
                        publish(&shared, &s);
                    }
                } else if let Some(raw) = sample {
                    let settled =
                        crate::vision::Settling::ready(&mut previous, raw, &frame, Instant::now());
                    if !settled
                        && s.mode.exercise().is_none()
                        && force.is_none()
                        && previous.as_ref().is_some_and(|p| p.should_prepare())
                    {
                        if let Some(old) = s.pos.as_ref().or(recovery.history.as_ref()) {
                            let mut view = raw;
                            if old.flip {
                                view.reverse();
                            }
                            if let Some((_, _, next)) = old.transition(&view) {
                                let _ = work.send(Job {
                                    key: None,
                                    boards: vec![next],
                                    training: s.training,
                                    mode: s.mode,
                                    learn: old.is_learn().then(|| view),
                                    context: Default::default(),
                                });
                            }
                        }
                    }
                    if settled {
                        let same = s.pos.as_ref().is_some_and(|p| {
                            if p.flip {
                                p.a.iter().rev().eq(raw.iter())
                            } else {
                                p.a == raw
                            }
                        });
                        // The last-move tint may settle later than the pieces.
                        let new_step = same
                            && s.mode == crate::learn::Mode::EnPassant
                            && s.pos.as_ref().is_some_and(|p| {
                                let step = |im: &Image| im.black_double_step(region, &p.a, p.flip);
                                step(&frame)
                                    .is_some_and(|to| clean.as_ref().and_then(step) != Some(to))
                            });
                        if same && !refresh && !new_step {
                            clean = Some(frame);
                            last_seen = now;
                            if s.stale {
                                s.stale = false;
                                s.status.clear();
                                publish(&shared, &s)
                            }
                        } else {
                            let prior = s.pos.as_ref().or(recovery.history.as_ref());
                            let orientation = force.or_else(|| {
                                if s.style == Some(crate::perspective::Style::Lichess)
                                    && s.mode == crate::learn::Mode::Off
                                {
                                    crate::perspective::lichess_flip(&frame)
                                } else {
                                    None
                                }
                            });
                            let saved = prior
                                .filter(|_| s.mode == crate::learn::Mode::Off)
                                .and_then(|old| recovery.line.restore(raw, old, orientation));
                            let restored = saved.is_some();
                            if let Some(mut p) = saved
                                .or_else(|| Position::read_mode(raw, prior, orientation, s.mode))
                            {
                                if prior.is_none_or(|old| old.a != p.a) {
                                    s.last_mover = None;
                                }
                                let transition = prior
                                    .filter(|_| !restored && s.mode.exercise().is_none())
                                    .and_then(|old| old.transition(&p.a));
                                if let Some((before, mv, next)) = transition {
                                    s.last_mover = Some(before.side_to_move());
                                    if !prior.is_some_and(|p| p.is_learn()) && !p.is_learn() {
                                        if recovery.line.record(&before, mv, &next).is_err() {
                                            report("Could not save game history");
                                        }
                                    }
                                } else if s.style.is_some()
                                    && !p.is_learn()
                                    && s.mode.exercise().is_none()
                                {
                                    if let Some(b) = seed.as_ref().filter(|b| {
                                        prior.is_none() && crate::position::cells(b) == p.a
                                    }) {
                                        p.boards = vec![b.clone()]
                                    } else if p.boards.len() == 2 {
                                        if let Some(b) = crate::perspective::recorded_opening(
                                            p.a,
                                            p.flip,
                                            &frame,
                                            s.style.unwrap(),
                                        ) {
                                            p.boards = vec![b]
                                        }
                                    }
                                } else if p.boards.len() == 2 {
                                    if let Some(side) = frame.pawn_turn(region, &p.a, p.flip) {
                                        p.boards.retain(|b| b.side_to_move() == side);
                                    }
                                }
                                if !restored
                                    && s.mode == crate::learn::Mode::Off
                                    && s.last_mover.is_none()
                                {
                                    if let Some(old) = prior.filter(|old| {
                                        !old.is_learn() && !p.is_learn() && old.a != p.a
                                    }) {
                                        match recovery.line.record_gap(old, &p) {
                                            Ok(side) => s.last_mover = side,
                                            Err(_) => report("Could not save game history"),
                                        }
                                    }
                                }
                                if s.mode == crate::learn::Mode::Off
                                    && recovery.line.observe(&p).is_err()
                                {
                                    report("Could not save screen position");
                                }
                                last_seen = now;
                                key = generation.fetch_add(1, Ordering::Relaxed) + 1;
                                s.stale = false;
                                s.status = if p.is_learn() || s.mode.exercise().is_some() {
                                    "Анализ…"
                                } else if p
                                    .boards
                                    .iter()
                                    .all(|b| b.status() != cozy_chess::GameStatus::Ongoing)
                                {
                                    "Партия завершена"
                                } else {
                                    "Анализ…"
                                }
                                .into();
                                if !same {
                                    force = None;
                                }
                                let mut context = crate::learn::Context::observe(
                                    s.mode, &p, prior, &frame, region,
                                );
                                if s.mode == crate::learn::Mode::Castling {
                                    if let Some(old) = prior {
                                        context.keep_direction(old, &p, &s.hints);
                                    }
                                }
                                let _ = work.send(Job {
                                    key: Some(key),
                                    boards: p.boards.clone(),
                                    training: s.training,
                                    mode: s.mode,
                                    learn: (p.is_learn() || s.mode.exercise().is_some())
                                        .then(|| p.a),
                                    context,
                                });
                                clean = Some(frame);

                                if restored
                                    || prior.is_none()
                                    || p.a == crate::position::cells(&Board::default())
                                {
                                    s.opening = None
                                }
                                if let Some(name) = crate::position::opening_name(&p.a) {
                                    s.opening = Some(name)
                                }
                                recovery.history = None;
                                if recovery.host.is_null() {
                                    recovery.host = owner(r, s.style);
                                }
                                s.pos = Some(p);
                                s.hints.clear();
                                refresh = false;
                                publish(&shared, &s);
                            }
                        }
                    }
                    if settled && s.pos.is_none() && !s.status.starts_with("Доска найдена")
                    {
                        s.status = "Доска найдена. Проверьте расстановку фигур".into();
                        publish(&shared, &s);
                    }
                } else {
                    previous = None
                }
            }
            if s.pos.is_none()
                && last_visible.elapsed() > Duration::from_secs(1)
                && s.status.starts_with("Доска найдена")
            {
                s.status = "Поиск доски…".into();
                publish(&shared, &s)
            }
            if s.pos.is_some() && last_seen.elapsed() > Duration::from_millis(220) && !s.stale {
                s.stale = true;
                publish(&shared, &s)
            }
            if last_visible.elapsed() > Duration::from_secs(2) && s.pos.is_some() {
                recovery.detach(&mut s);
                clean = None;
                previous = None;
                key = generation.fetch_add(1, Ordering::Relaxed) + 1;
                scan = now;
                publish(&shared, &s);
            }
        }
        // Wake on an engine result rather than holding it for another frame.
        // Process commands first on the next iteration so invalidated keys are dropped.
        let delay =
            Duration::from_millis(if r.n > 0 { 30 } else { 70 }).saturating_sub(now.elapsed());
        ready = match answers.recv_timeout(delay) {
            Ok(answer) => Some(answer),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => None,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        };
    }
}
const KEY: u32 = 0x010203;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
unsafe fn line(dc: HDC, a: (i32, i32), b: (i32, i32), color: u32, width: i32) {
    let pen = CreatePen(PS_SOLID, width, color);
    let old = SelectObject(dc, pen);
    MoveToEx(dc, a.0, a.1, null_mut());
    LineTo(dc, b.0, b.1);
    SelectObject(dc, old);
    DeleteObject(pen);
}
unsafe fn text(dc: HDC, x: i32, y: i32, s: &str, color: u32, size: i32) {
    let font = CreateFontW(
        -size,
        0,
        0,
        0,
        700,
        0,
        0,
        0,
        1,
        0,
        0,
        3,
        0,
        wide("Segoe UI").as_ptr(),
    );
    let old = SelectObject(dc, font);
    SetTextColor(dc, color);
    SetBkColor(dc, 0x241d19);
    let str = wide(s);
    TextOutW(dc, x, y, str.as_ptr(), str.len() as i32 - 1);
    SelectObject(dc, old);
    DeleteObject(font);
}
const GRADE_COLORS: [u32; 4] = [0x94ed86, 0x56eaff, 0x497aff, 0xab48ff];

fn grade_worker(rx: Receiver<Board>, tx: Sender<(Board, Vec<Grade>)>) {
    let mut engine = None;
    while let Ok(mut board) = rx.recv() {
        if let Some(newer) = rx.try_iter().last() {
            board = newer;
        }
        if engine.is_none() {
            engine = engine_path().and_then(|path| Engine::start(&path).ok());
            if let Some(e) = engine.as_mut() {
                if e.send("setoption name Threads value 1").is_err() {
                    engine = None;
                }
            }
        }
        let grades = engine
            .as_mut()
            .and_then(|e| crate::grades::analyse(e, &board).ok());
        if grades.is_none() {
            engine = None;
        }
        if tx.send((board, grades.unwrap_or_default())).is_err() {
            break;
        }
    }
}

unsafe fn paint(
    dc: HDC,
    s: &Scene,
    cursor_square: Option<Square>,
    grades: &[Grade],
    w: i32,
    h: i32,
    ox: i32,
    oy: i32,
) {
    let bg = CreateSolidBrush(KEY);
    FillRect(
        dc,
        &RECT {
            left: 0,
            top: 0,
            right: w,
            bottom: h,
        },
        bg,
    );
    DeleteObject(bg);
    let r = s.area;
    let x = r.x - ox;
    let y = r.y - oy;
    let size = (r.n / 31).clamp(12, 21);
    let mut label = s.status.clone();
    let mut panel = (12, 12);
    if let Some(ref p) = s.pos {
        let center = |sq: Square| {
            let (cx, cy) = square_center(r, s.style, p.flip, sq);
            (cx - ox, cy - oy)
        };
        let b = &p.boards[0];
        let compact = s.mode == crate::learn::Mode::Off
            && !p.is_learn()
            && matches!(s.style, None | Some(crate::perspective::Style::Lichess));
        if !compact {
            for i in 0..8 {
                if let Some(t) = s.style {
                    let u = (i as f32 + 0.5) / 8.;
                    let f = if p.flip { 7 - i } else { i };
                    for v in [0.0, 1.0] {
                        let (dx, dy) = t.point(r.n, u, v);
                        text(
                            dc,
                            x + dx - size / 4,
                            y + dy - size / 2,
                            &((b'a' + f as u8) as char).to_string(),
                            0xffffff,
                            size,
                        );
                        let (dx, dy) = t.point(r.n, v, u);
                        text(
                            dc,
                            x + dx - size / 4,
                            y + dy - size / 2,
                            &(8 - f).to_string(),
                            0xffffff,
                            size,
                        );
                    }
                    continue;
                }
                let f = if p.flip { 7 - i } else { i };
                let u = (i * 2 + 1) * r.n / 16;
                for edge in [0, r.n - size - 3] {
                    text(
                        dc,
                        x + u - size / 4,
                        y + edge,
                        &((b'a' + f as u8) as char).to_string(),
                        0xffffff,
                        size,
                    );
                    text(
                        dc,
                        x + edge,
                        y + u - size / 2,
                        &(8 - f).to_string(),
                        0xffffff,
                        size,
                    );
                }
            }
        }
        let hover = cursor_square.filter(|&sq| b.occupied().has(sq));
        if let Some(from) = hover.filter(|_| !compact) {
            let (moves, captures) = p.targets(from);
            let old_brush = SelectObject(dc, GetStockObject(HOLLOW_BRUSH));
            for to in moves {
                let (cx, cy) = center(to);
                let capture = captures.has(to);
                let rad = if capture {
                    r.n / 20
                } else if grades.iter().any(|g| g.marker && g.mv.to == to) {
                    (r.n / 33).max(9)
                } else {
                    (r.n / 65).max(3)
                };
                let color = if capture { 0x36baff } else { 0xe8ec42 };
                let stroke = (r.n / 220).max(1);
                for (width, ink) in [(stroke + 2, 0x29221e), (stroke, color)] {
                    let pen = CreatePen(PS_SOLID, width, ink);
                    let old = SelectObject(dc, pen);
                    Ellipse(dc, cx - rad, cy - rad, cx + rad + 1, cy + rad + 1);
                    SelectObject(dc, old);
                    DeleteObject(pen);
                }
            }
            SelectObject(dc, old_brush);
        }
        let limit = if compact && p.boards.len() == 1 {
            3
        } else if p.boards.len() == 1 || p.is_learn() {
            4
        } else {
            1
        };
        let warnings = crate::grades::warnings(grades, cursor_square.filter(|_| !s.help));
        let preview = !warnings.is_empty();
        let mut badges = Vec::new();
        for hint in &s.hints {
            let moves: Vec<(Move, usize)> = if hint.plan.is_empty() {
                hint.ranked
                    .iter()
                    .take(limit)
                    .enumerate()
                    .map(|(i, m)| (*m, i + 1))
                    .collect()
            } else {
                hint.plan
                    .iter()
                    .enumerate()
                    .map(|(i, m)| (*m, i + 1))
                    .collect()
            };
            let reply_move = hint
                .reply
                .filter(|_| !compact && p.boards.len() == 1 && !s.stale)
                .map(|m| (m, 0));
            let normal = reply_move
                .into_iter()
                .chain(moves.into_iter().rev())
                .filter(|(_, rank)| compact || !preview || *rank == 1)
                .map(|(mv, rank)| (mv, rank, None));
            let highlighted = warnings
                .iter()
                .map(|g| (g.mv, 0, Some(GRADE_COLORS[g.level])));
            for (mv, rank, warning) in highlighted.chain(normal) {
                let reply = rank == 0 && !preview;
                let a = center(mv.from);
                let z = center(mv.to);
                let color = if let Some(c) = warning {
                    c
                } else if s.stale {
                    0x3abaff
                } else if reply {
                    0xe8ec42
                } else if rank > 1 {
                    0xf2d43a
                } else if hint.side == Color::White {
                    0x77f438
                } else {
                    0xffb042
                };
                let thickness = if warning.is_some() {
                    (r.n / 85).clamp(4, 14)
                } else if rank == 1 {
                    (r.n / 60).clamp(5, 18)
                } else if !reply && mv == hint.mv {
                    (r.n / 118).clamp(3, 9)
                } else {
                    (r.n / 210).clamp(2, 7)
                };
                let dx = (z.0 - a.0) as f32;
                let dy = (z.1 - a.1) as f32;
                let len = dx.hypot(dy);
                let unit = (dx / len, dy / len);
                // Keep the shorter arrowhead visible when two moves share a ray.
                let parallel = (rank > 1 || warning.is_some())
                    && hint.plan.is_empty()
                    && hint.ranked.first().is_some_and(|best| {
                        if best.from != mv.from {
                            return false;
                        }
                        let dest = center(best.to);
                        let bx = (dest.0 - a.0) as f32;
                        let by = (dest.1 - a.1) as f32;
                        (dx * by - dy * bx).abs() < 0.04 * len * bx.hypot(by)
                            && dx * bx + dy * by > 0.
                    });
                let shift = if parallel {
                    (r.n as f32 * 0.021).clamp(5., 24.)
                } else {
                    0.
                };
                let offset = |(x, y)| {
                    (
                        x - (unit.1 * shift).round() as i32,
                        y + (unit.0 * shift).round() as i32,
                    )
                };
                let (a, z) = (offset(a), offset(z));
                let pad = (r.n as f32 * 0.047).min(len * 0.36);
                let trim = if p.occupied().has(mv.to) || reply {
                    pad
                } else if warning.is_some() {
                    pad * 0.48
                } else {
                    0.
                };
                let a = (a.0 + (unit.0 * pad) as i32, a.1 + (unit.1 * pad) as i32);
                let z = (z.0 - (unit.0 * trim) as i32, z.1 - (unit.1 * trim) as i32);
                if rank > 0 {
                    let distance = ((z.0 - a.0) as f32).hypot((z.1 - a.1) as f32);
                    let offset = if distance < (size * 2) as f32 {
                        size as f32 * 0.68
                    } else {
                        0.
                    };
                    let along = distance * 0.38;
                    let x = z.0 - (unit.0 * along + unit.1 * offset) as i32;
                    let y = z.1 - (unit.1 * along - unit.0 * offset) as i32;
                    badges.push((x, y, rank, color, compact.then(|| hint.evaluation(mv))));
                }
                let scale = (r.n as f32 * 0.023).min(len * 0.16) / len;
                for (c, t) in [(0x202020, thickness + 3), (color, thickness)] {
                    // Break long shafts around occupied intermediate squares.
                    let mut start = a;
                    let steps = ((len / 3.) as i32).max(1);
                    for i in 1..=steps {
                        let q = (a.0 + (z.0 - a.0) * i / steps, a.1 + (z.1 - a.1) * i / steps);
                        let covered = p.occupied().into_iter().any(|sq| {
                            let (u, v) = center(sq);
                            (q.0 - u).pow(2) + (q.1 - v).pow(2) < (pad as i32).pow(2)
                        });
                        if covered || i == steps {
                            if start != q
                                && (!covered || (start.0 - q.0).abs() + (start.1 - q.1).abs() > 7)
                            {
                                line(dc, start, q, c, t)
                            }
                            start = q;
                        }
                    }
                    for sign in [-0.55, 0.55] {
                        line(
                            dc,
                            z,
                            (
                                z.0 - ((dx + sign * dy) * scale) as i32,
                                z.1 - ((dy - sign * dx) * scale) as i32,
                            ),
                            c,
                            t,
                        );
                    }
                }
            }
        }
        for (x, y, rank, color, score) in badges {
            if let Some(value) = score {
                let font = (size * 2 / 3).max(10);
                text(
                    dc,
                    x - font * value.chars().count() as i32 / 4,
                    y + size / 2,
                    &value,
                    color,
                    font,
                );
            }
            text(
                dc,
                x - size / 4,
                y - size / 2,
                &rank.to_string(),
                color,
                size,
            );
        }
        // Mark forks and pins at the edge, leaving piece centres readable.
        let brush = SelectObject(dc, GetStockObject(HOLLOW_BRUSH));
        let ring = |sq: Square, color: u32| {
            let (u, v) = center(sq);
            let rad = (r.n / 19).max(5);
            let pen = CreatePen(PS_SOLID, (r.n / 240).max(1), color);
            let prior = SelectObject(dc, pen);
            Ellipse(dc, u - rad, v - rad, u + rad, v + rad);
            SelectObject(dc, prior);
            DeleteObject(pen);
        };
        let mut notes = Vec::new();
        if !compact && !s.stale && !p.is_learn() && s.mode.exercise().is_none() {
            for sq in b.pinned() {
                ring(sq, 0xef79c9);
                notes.push(format!("Связка {sq}"))
            }
            for sq in b.occupied() {
                let victims = crate::position::attacked(b, sq);
                if victims.len() >= 2 {
                    notes.push(format!("Вилка {sq}"));
                    ring(sq, 0x36baff);
                    for v in victims {
                        ring(v, 0x36baff)
                    }
                }
            }
            for board in &p.boards {
                for (m, targets) in crate::position::forks(board) {
                    ring(m.to, 0x77f438);
                    if hover.is_none() || hover == Some(m.from) {
                        notes.push(format!("Вилка? {m}"))
                    }
                    if hover == Some(m.from) {
                        for v in targets {
                            ring(v, 0x36baff)
                        }
                    }
                }
            }
        }
        SelectObject(dc, brush);
        if !compact {
            let threats = p.threats();
            for sq in threats {
                let (cx, cy) = center(sq);
                let d = (r.n / 75).max(4);
                for sign in [-1, 1] {
                    line(
                        dc,
                        (cx - d, cy + sign * d),
                        (cx + d, cy - sign * d),
                        0x2121ff,
                        (d / 2).max(2),
                    );
                }
            }
            // Centre each group on its destination, leaving the red cross visible.
            let align = SetTextAlign(dc, TA_CENTER | TA_TOP);
            let mut marks = [[0; 4]; 64];
            for g in grades.iter().filter(|g| g.marker) {
                marks[g.mv.to as usize][g.level] = g.loss;
            }
            for (i, losses) in marks.into_iter().enumerate().filter(|(_, m)| *m != [0; 4]) {
                let sq = Square::index(i);
                let (cx, cy) = center(sq);
                let count = losses.iter().filter(|&&v| v > 0).count() as i32;
                let font = (size - 2).min(r.n / 9 / count).max(9);
                let y = if threats.has(sq) {
                    cy - (r.n / 75).max(4) - font * 5 / 4 - 3
                } else if p.occupied().has(sq) {
                    cy - r.n / 20
                } else {
                    cy - font * 3 / 5
                };
                let spacing = (r.n / 9 / count).min(font * 3);
                let mut x = cx - (count - 1) * spacing / 2;
                let number_y = if threats.has(sq) {
                    cy + (r.n / 75).max(4) + 3
                } else {
                    y + font * 5 / 4
                };
                for level in 1..=3 {
                    if losses[level] > 0 {
                        text(
                            dc,
                            x,
                            y,
                            ["", "?!", "?", "??"][level],
                            GRADE_COLORS[level],
                            font,
                        );
                        let value = format!("−{}", losses[level]);
                        let digits = value.chars().count() as i32;
                        let small = (font - 2).min(spacing * 3 / 2 / digits).max(7);
                        text(dc, x, number_y, &value, GRADE_COLORS[level], small);
                        x += spacing;
                    }
                }
            }
            SetTextAlign(dc, align);
        }
        let status = if s.stale {
            "Последний ход?"
        } else if let Some(label) = s.mode.exercise() {
            label
        } else if p.is_learn()
            && s.mode == crate::learn::Mode::OutOfCheck
            && crate::learn::in_check(&p.a, Color::White)
        {
            "Выход из шаха"
        } else if p.is_learn() && p.a.contains(&b'*') {
            "Сбор звёзд"
        } else if p.is_learn() && s.mode == crate::learn::Mode::Defense {
            "Защита"
        } else if p.is_learn() && s.mode == crate::learn::Mode::Check {
            "Шах"
        } else if p.is_learn() && s.mode == crate::learn::Mode::Mate {
            "Мат"
        } else if p.is_learn() && s.mode == crate::learn::Mode::Battle {
            "Сражение"
        } else if p.is_learn() && s.mode == crate::learn::Mode::Capture {
            "Взятие"
        } else if p.boards.len() == 2 {
            "Обе стороны"
        } else if s.last_mover == Some(Color::White) && b.side_to_move() == Color::Black {
            "Сходили белые · Ход чёрных"
        } else if s.last_mover == Some(Color::Black) && b.side_to_move() == Color::White {
            "Сходили чёрные · Ход белых"
        } else if b.side_to_move() == Color::White {
            "Ход белых"
        } else {
            "Ход чёрных"
        };
        let count = format!(
            "Белые {}  •  Чёрные {}  |  {status}",
            p.piece_count(Color::White),
            p.piece_count(Color::Black)
        );
        if label.is_empty() || label == "Анализ…" {
            label = count
        } else {
            label = format!(
                "Б {} • Ч {} | {label}",
                p.piece_count(Color::White),
                p.piece_count(Color::Black)
            );
        }
        if let Some(h) = s.hints.first() {
            if let Some(depth) = h.depth.filter(|_| p.boards.len() == 1) {
                label.push_str(&format!("  Глубина {depth}"));
            }
            if let Some(cp) = h.score.filter(|_| p.boards.len() == 1) {
                label.push_str(&format!(
                    "  {:+.2}",
                    (if h.side == Color::White { cp } else { -cp }) as f32 / 100.
                ))
            }
            for hint in &s.hints {
                if s.mode == crate::learn::Mode::EnPassant {
                    let file = hint.mv.to.file();
                    label = format!(
                        "Чёрные {file}7–{file}5  →  Белые {}–{}",
                        hint.mv.from, hint.mv.to
                    );
                    continue;
                }
                if !hint.plan.is_empty() {
                    for (i, m) in hint.plan.iter().enumerate() {
                        label.push_str(&format!("  {}.{}", i + 1, m));
                        if compact {
                            label.push_str(&format!(" {}", hint.evaluation(*m)));
                        }
                    }
                    continue;
                }
                if p.boards.len() > 1 && !p.is_learn() {
                    let side = if hint.side == Color::White {
                        "Белые"
                    } else {
                        "Чёрные"
                    };
                    label.push_str(&format!(
                        "  {side} {}{}",
                        hint.mv,
                        if s.stale { "?" } else { "" }
                    ));
                    continue;
                }
                for (i, m) in hint.ranked.iter().take(limit).enumerate() {
                    label.push_str(&format!("  {}.{}", i + 1, m));
                    if compact {
                        label.push_str(&format!(" {}", hint.evaluation(*m)));
                    }
                    if s.stale {
                        label.push('?')
                    } else if !compact && *m == hint.mv && p.boards.len() == 1 {
                        if let Some(reply) = hint.reply {
                            label.push_str(&format!(" → {reply}"));
                        }
                    }
                }
            }
        }
        let mut mon: MONITORINFO = zeroed();
        mon.cbSize = size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(
            MonitorFromPoint(
                POINT {
                    x: r.x + r.n / 2,
                    y: r.y + r.n / 2,
                },
                MONITOR_DEFAULTTONEAREST,
            ),
            &mut mon,
        );
        let below = y + s.style.map_or(r.n, |t| t.height(r.n)) + 3;
        let above = y - size - 8;
        let yy = if below + size + 5 <= mon.rcMonitor.bottom - oy {
            below
        } else if above >= mon.rcMonitor.top - oy {
            above
        } else {
            y + r.n / 2 - size / 2
        };
        let mut extra = Vec::new();
        if let Some(name) = s.opening {
            extra.push(name)
        }
        let tactics = notes.join(" · ");
        if !tactics.is_empty() {
            extra.push(&tactics)
        }
        for (i, line) in extra.into_iter().enumerate() {
            let stride = (i as i32 + 1) * (size + 5);
            let row = if yy == below && yy + stride + size + 4 <= mon.rcMonitor.bottom - oy {
                yy + stride
            } else if above - stride >= mon.rcMonitor.top - oy {
                above - stride
            } else {
                y + stride
            };
            let cap = (r.n * 8 / (size * 5)).max(12) as usize;
            let mut short = line.chars().take(cap).collect::<String>();
            if line.chars().count() > cap {
                short.push('…')
            }
            text(dc, x, row, &short, 0x91f78c, size);
        }
        panel = (x, yy);
    }
    if s.pos.is_none() && s.status.starts_with("Доска найдена") {
        if let Some(crate::perspective::Style::Photo(cam)) = s.style {
            // Short corner ticks leave the squares and the pieces visible.
            for (u, v) in [(0., 0.), (1., 0.), (1., 1.), (0., 1.)] {
                let point = |u, v| {
                    let (a, b) = cam.point(r.n, u, v);
                    (x + a, y + b)
                };
                for end in [
                    point(u + (1. - 2. * u) * 0.045, v),
                    point(u, v + (1. - 2. * v) * 0.045),
                ] {
                    line(dc, point(u, v), end, 0x3abaff, 2);
                }
            }
        }
        text(dc, x, (y - size - 4).max(0), &label, 0x3abaff, size)
    }
    if s.pos.is_some() || s.status.starts_with("Ошибка") {
        text(dc, panel.0, panel.1, &label, 0xffffff, size);
    }
    if s.help {
        let mode = if s.training {
            "Тренировка"
        } else {
            "Лучший ход"
        };
        let left = 20 - ox;
        let top = 28 - oy;
        let bounds = RECT {
            left,
            top,
            right: left + 390,
            bottom: top + 364,
        };
        let brush = CreateSolidBrush(0x241d19);
        FillRect(dc, &bounds, brush);
        DeleteObject(brush);
        text(
            dc,
            left + 18,
            top + 14,
            "ChessHint   /   4.6.10",
            0x91f78c,
            23,
        );
        let state = if s.status.is_empty() {
            format!("{} × {} px", r.n, r.n)
        } else {
            s.status.clone()
        };
        text(
            dc,
            left + 18,
            top + 47,
            &format!("{mode}   •   {state}"),
            0xf1d1b3,
            15,
        );
        let keys = crate::studio::keys();
        for (i, (_shortcut, desc)) in [
            ("Ctrl+X", "Выбрать доску под мышью"),
            ("Ctrl+Alt+F", "Изменить ориентацию"),
            ("Ctrl+Alt+V", "Сменить режим"),
            ("Ctrl+Alt+P", "Пауза / продолжить"),
            (
                "Ctrl+Alt+S",
                if private_mode() {
                    "Anti ScreenShare ВКЛ"
                } else {
                    "Anti ScreenShare ВЫКЛ"
                },
            ),
            ("Insert", "Открыть Studio"),
            ("Ctrl+Alt+G", "Закрыть панель"),
            ("Ctrl+Alt+Q", "Выйти из программы"),
            ("PageUp / M5", "Сыграть лучший ход"),
        ]
        .iter()
        .enumerate()
        {
            let row = top + 81 + i as i32 * 29;
            let key = keys
                .split(',')
                .nth([0, 1, 2, 3, 6, 5, 7, 4, 8][i])
                .unwrap_or_default()
                .replace("Key", "")
                .replace("Digit", "");
            text(dc, left + 18, row, &key, 0x91f78c, 14);
            text(dc, left + 134, row, desc, 0xffffff, 17);
        }
    }
}
// WM_PAINT and the key handler run on the same thread. Do not treat
// a missing/failed affinity lookup as an intentional switch to public mode.
thread_local! { static PRIVATE: std::cell::Cell<bool> = const { std::cell::Cell::new(true) }; }
fn private_mode() -> bool {
    PRIVATE.with(|m| m.get())
}
fn affinity(private: bool) -> u32 {
    if private {
        WDA_EXCLUDEFROMCAPTURE
    } else {
        WDA_NONE
    }
}
fn verified(hwnd: HWND, private: bool) -> bool {
    unsafe {
        let mut mode = 0;
        GetWindowDisplayAffinity(hwnd, &mut mode) != 0 && mode == affinity(private)
    }
}
fn switch_capture(hwnd: HWND, private: bool) -> bool {
    let ok = unsafe { SetWindowDisplayAffinity(hwnd, affinity(private)) != 0 }
        && verified(hwnd, private);
    if ok {
        PRIVATE.with(|m| m.set(private));
    }
    ok
}
fn report(msg: &str) {
    if let Some(dir) = std::env::var_os("LOCALAPPDATA") {
        let p = PathBuf::from(dir).join("ChessHint");
        let _ = std::fs::create_dir_all(&p);
        let _ = std::fs::write(p.join("status.txt"), msg);
    }
}
unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    match msg {
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = zeroed();
            let dest = BeginPaint(hwnd, &mut ps);
            let back = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as HDC;
            if !back.is_null() && verified(hwnd, private_mode()) {
                let r = ps.rcPaint;
                BitBlt(
                    dest,
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    back,
                    r.left,
                    r.top,
                    SRCCOPY,
                );
            }
            EndPaint(hwnd, &ps);
            0
        }
        WM_NCHITTEST => HTTRANSPARENT as isize,
        WM_ERASEBKGND => 1,
        WM_CLOSE => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}
unsafe extern "system" fn find_studio(hwnd: HWND, data: LPARAM) -> BOOL {
    let mut title = [0u16; 256];
    let len = GetWindowTextW(hwnd, title.as_mut_ptr(), 256);
    if IsWindowVisible(hwnd) != 0
        && String::from_utf16_lossy(&title[..len as usize]).starts_with(&crate::studio::title())
    {
        *(data as *mut HWND) = hwnd;
        return 0;
    }
    1
}
unsafe fn toggle_studio(url: &str) {
    let mut window: HWND = null_mut();
    EnumWindows(Some(find_studio), &mut window as *mut HWND as LPARAM);
    if !window.is_null() {
        if GetForegroundWindow() == window && IsIconic(window) == 0 {
            ShowWindow(window, SW_MINIMIZE);
        } else {
            ShowWindow(window, SW_RESTORE);
            SetForegroundWindow(window);
        }
        return;
    }
    // Delegate the local HTTP URL to the user's Windows protocol handler.
    let result = windows_sys::Win32::UI::Shell::ShellExecuteW(
        null_mut(),
        wide("open").as_ptr(),
        wide(url).as_ptr(),
        null(),
        null(),
        SW_SHOWNORMAL,
    ) as isize;
    if result <= 32 {
        report(&format!("Не удалось открыть Studio. Проверьте браузер по умолчанию для HTTP в Windows. Код {result}."));
    }
}

unsafe fn register_keys(hwnd: HWND, spec: &str) -> Result<(), usize> {
    let set = crate::studio::parse_keys(spec)?;
    for (i, (mods, vk)) in set.into_iter().enumerate() {
        if RegisterHotKey(hwnd, i as i32 + 1, mods | MOD_NOREPEAT, vk) == 0 {
            for id in 1..=i as i32 {
                UnregisterHotKey(hwnd, id);
            }
            return Err(i);
        }
    }
    Ok(())
}
unsafe fn update_keys(hwnd: HWND, current: &mut String, new: String) -> String {
    for i in 1..=9 {
        UnregisterHotKey(hwnd, i);
    }
    let result = register_keys(hwnd, &new);
    if result.is_ok() {
        let _ = std::fs::create_dir_all(crate::studio::root());
        if std::fs::write(crate::studio::root().join("hotkeys.txt"), &new).is_ok() {
            *current = new;
            return "ok".into();
        }
        for i in 1..=9 {
            UnregisterHotKey(hwnd, i);
        }
    }
    if register_keys(hwnd, current).is_err() {
        report("Failed to restore global shortcuts");
        PostQuitMessage(1);
    }
    result
        .err()
        .map_or_else(|| "file".into(), |i| i.to_string())
}

pub fn run() {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let inst = GetModuleHandleW(null());
        let name = wide("ChessHintOverlay");
        let mut wc: WNDCLASSW = zeroed();
        wc.hInstance = inst;
        wc.lpszClassName = name.as_ptr();
        wc.lpfnWndProc = Some(proc);
        if RegisterClassW(&wc) == 0 {
            return;
        }
        let (ox, oy, w, h) = desktop();
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
            name.as_ptr(),
            name.as_ptr(),
            WS_POPUP,
            ox,
            oy,
            w,
            h,
            null_mut(),
            null_mut(),
            inst,
            null(),
        );
        if hwnd.is_null()
            || SetLayeredWindowAttributes(hwnd, KEY, 255, LWA_COLORKEY) == 0
            || !switch_capture(hwnd, true)
        {
            report("Windows не подтвердила исключение из записи. Показ отключён.");
            return;
        }
        let mut shortcuts = crate::studio::keys();
        if let Err(i) = register_keys(hwnd, &shortcuts) {
            if shortcuts != crate::studio::DEFAULTS
                && register_keys(hwnd, crate::studio::DEFAULTS).is_ok()
            {
                shortcuts = crate::studio::DEFAULTS.into();
                let _ = std::fs::write(crate::studio::root().join("hotkeys.txt"), &shortcuts);
            } else {
                report(&format!(
                    "Занята клавиша {}. Проверьте hotkeys.txt",
                    shortcuts.split(',').nth(i).unwrap_or_default()
                ));
                DestroyWindow(hwnd);
                return;
            }
        }
        report("ChessHint ready");
        let mut studio = None;
        let shared = Shared::default();
        let worker_screen = shared.clone();
        let (tx, rx) = channel();
        thread::spawn(move || track(worker_screen, rx));
        let dc = GetDC(hwnd);
        let mem = CreateCompatibleDC(dc);
        let bitmap = CreateCompatibleBitmap(dc, w, h);
        let old = SelectObject(mem, bitmap);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, mem as isize);
        let mut msg: MSG = zeroed();
        let mut first = true;
        let (request, jobs) = channel();
        let (answers, results) = channel();
        thread::spawn(move || grade_worker(jobs, answers));
        let mut requested = None;
        let mut grades = Vec::<Grade>::new();
        let mut grade_tip = None;
        let mut hovered = None;
        let mut timer: Option<crate::engine::ThinkTimer> = None;
        let mut tooltip = None;
        let mut displayed = Scene::default();
        let mut visible = crate::studio::overlay();
        let mut premove = crate::studio::premove();
        let hook = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_hook), inst, 0);
        if hook.is_null() {
            report("MOUSE5 unavailable");
        }
        'main: loop {
            if let Some((new, tx)) = crate::studio::REQUEST.lock().unwrap().take() {
                let _ = tx.send(update_keys(hwnd, &mut shortcuts, new));
                shared.lock().unwrap().dirty = true;
            }
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                if msg.message == WM_QUIT {
                    break 'main;
                }
                if msg.message == PLAY_MOUSE5 {
                    if GetForegroundWindow() as usize == msg.wParam {
                        if let Some(req) = displayed.play_request() {
                            let _ = tx.send(Action::Play(req));
                        }
                    }
                    continue;
                }
                if msg.message == WM_HOTKEY {
                    let action = match msg.wParam {
                        1 => {
                            let mut pt = POINT { x: 0, y: 0 };
                            GetCursorPos(&mut pt);
                            Action::Pick(pt.x, pt.y)
                        }
                        2 => Action::Flip,
                        3 => Action::Training,
                        4 => Action::Pause,
                        5 => break 'main,
                        8 => Action::Help,
                        9 => {
                            let Some(request) = displayed.play_request() else {
                                continue;
                            };
                            Action::Play(request)
                        }
                        6 => {
                            if studio.is_none() {
                                studio =
                                    engine_path().and_then(|path| crate::studio::start(path).ok())
                            }
                            if let Some(ref url) = studio {
                                toggle_studio(url);
                            }
                            continue;
                        }
                        7 => {
                            let private = !private_mode();
                            if !switch_capture(hwnd, private) {
                                report(
                                    "Windows не подтвердила новый режим захвата. Показ остановлен.",
                                );
                                break 'main;
                            }
                            report(if private {
                                "Anti ScreenShare ON"
                            } else {
                                "Anti ScreenShare OFF"
                            });
                            shared.lock().unwrap().dirty = true;
                            continue;
                        }
                        _ => continue,
                    };
                    let _ = tx.send(action);
                } else {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            let mut cursor: POINT = zeroed();
            let cursor_ok = GetCursorPos(&mut cursor) != 0;
            let next = {
                let mut d = shared.lock().unwrap();
                let show = crate::studio::overlay();
                if show != visible {
                    visible = show;
                    d.dirty = true;
                }
                let enabled = crate::studio::premove();
                if enabled != premove {
                    premove = enabled;
                    d.dirty = true;
                }
                let scene = &d.scene;
                let board = scene.pos.as_ref().and_then(|p| match p.boards.as_slice() {
                    [b] if !p.is_learn() && scene.mode == crate::learn::Mode::Off => Some(b),
                    _ => None,
                });
                let now = Instant::now();
                if d.dirty && !scene.stale {
                    if !board.is_some_and(|b| timer.as_ref().is_some_and(|t| t.matches(b))) {
                        timer = None;
                    }
                    if timer.is_none() {
                        if let (Some(b), [hint]) = (board, scene.hints.as_slice()) {
                            timer = crate::engine::ThinkTimer::start(b, hint, now);
                        }
                    }
                }
                let current = d.scene.pos.as_ref().and_then(|p| {
                    if !visible || !cursor_ok || d.scene.stale {
                        return None;
                    }
                    match d.scene.style {
                        Some(t) => t.square(d.scene.area, cursor.x, cursor.y, p.flip),
                        None => d.scene.area.square(cursor.x, cursor.y, p.flip),
                    }
                });
                let active = board.filter(|_| visible && !scene.stale && !scene.hints.is_empty());
                let mut repaint = false;
                if requested.as_ref() != active {
                    requested = active.cloned();
                    grades.clear();
                    repaint = true;
                    if let Some(b) = active {
                        let _ = request.send(b.clone());
                    }
                }
                for (b, values) in results.try_iter() {
                    if Some(&b) == active {
                        grades = values;
                        repaint = true;
                    }
                }
                let next_grade = current.filter(|_| !scene.help).and_then(|sq| {
                    let mut lines = Vec::new();
                    for g in grades.iter().filter(|g| g.mv.to == sq) {
                        let label = ["Хороший ход", "Неточность", "Ошибка", "Зевок"][g.level];
                        let loss = if g.level > 0 {
                            format!(" −{} сп", g.loss)
                        } else {
                            String::new()
                        };
                        lines.push((format!(" {} · {label}{loss} ", g.mv), GRADE_COLORS[g.level]));
                    }
                    if lines.is_empty() {
                        return None;
                    }
                    let mut mon: MONITORINFO = zeroed();
                    mon.cbSize = size_of::<MONITORINFO>() as u32;
                    GetMonitorInfoW(MonitorFromPoint(cursor, MONITOR_DEFAULTTONEAREST), &mut mon);
                    let bounds = mon.rcMonitor;
                    let x =
                        (cursor.x - 132).clamp(bounds.left, (bounds.right - 274).max(bounds.left));
                    let y = (cursor.y - 12 - 24 * lines.len() as i32).max(bounds.top);
                    Some((x - ox, y - oy, lines))
                });
                if next_grade != grade_tip {
                    grade_tip = next_grade;
                    repaint = true;
                }
                let tip = timer.as_ref().and_then(|t| {
                    if current.is_none()
                        || scene.help
                        || scene.hints.is_empty()
                        || !t.matches(board?)
                    {
                        return None;
                    }
                    let rating = crate::studio::rating();
                    Some((
                        (cursor.x - ox).clamp(0, (w - 156).max(0)),
                        (cursor.y - oy + 24).min(h - 26),
                        rating,
                        t.left(rating, now),
                    ))
                });
                if repaint || d.dirty || current != hovered || tooltip != tip {
                    tooltip = tip;
                    hovered = current;
                    let changed = std::mem::take(&mut d.dirty);
                    let mut view = d.scene.clone();
                    if !visible {
                        view.pos = None;
                        view.hints.clear();
                        view.status.clear();
                    }
                    Some((view, changed))
                } else {
                    None
                }
            };
            if let Some((scene, changed)) = next {
                if !verified(hwnd, private_mode()) {
                    report("Windows capture exclusion unavailable");
                    break;
                }
                paint(mem, &scene, hovered, &grades, w, h, ox, oy);
                if let Some((x, y, lines)) = &grade_tip {
                    for (i, (line, color)) in lines.iter().enumerate() {
                        text(mem, *x, *y + i as i32 * 24, line, *color, 18);
                    }
                }
                if let Some((x, y, rating, left)) = tooltip {
                    text(
                        mem,
                        x,
                        y,
                        &format!(" {rating} ≈ 0:{left:02} "),
                        0xffffff,
                        18,
                    );
                }
                if changed {
                    BOARD_WINDOW.set(if scene.play_request().is_some() {
                        owner(scene.area, scene.style)
                    } else {
                        null_mut()
                    });
                }
                displayed = scene;

                if first {
                    ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                    first = false;
                }
                InvalidateRect(hwnd, null(), 0);
                UpdateWindow(hwnd);
            }
            MsgWaitForMultipleObjects(0, null(), 0, 12, QS_ALLINPUT);
        }
        if !hook.is_null() {
            UnhookWindowsHookEx(hook);
        }
        ShowWindow(hwnd, SW_HIDE);

        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        SelectObject(mem, old);
        DeleteObject(bitmap);
        DeleteDC(mem);
        ReleaseDC(hwnd, dc);
        DestroyWindow(hwnd);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn page_up_uses_the_displayed_move() {
        use super::*;
        let b = Board::default();
        let mv = "e2e4".parse::<Move>().unwrap();
        let mut scene = Scene {
            area: Rect {
                x: -820,
                y: 20,
                n: 800,
            },
            status: "Быстрая оценка".into(),
            pos: Position::read(crate::position::cells(&b), None, None),
            hints: vec![Hint {
                side: Color::White,
                mv,
                scores: [None; 4],
                ranked: vec![mv],
                reply: None,
                score: None,
                gap_cp: None,
                depth: None,
                plan: vec![],
            }],
            ..Default::default()
        };
        let request = scene.play_request().unwrap();
        scene.hints[0].ranked[0] = "d2d4".parse().unwrap();
        assert_eq!(request.mv, mv);
        assert_ne!(scene.play_request().unwrap().mv, request.mv);
        for style in [None, Some(crate::perspective::Style::Lichess)] {
            for flip in [false, true] {
                for sq in [mv.from, mv.to] {
                    let (x, y) = square_center(scene.area, style, flip, sq);
                    assert_eq!(scene.area.square(x, y, flip), Some(sq));
                }
            }
        }
        scene.stale = true;
        assert!(scene.play_request().is_none());
        scene.stale = false;
        scene.hints[0].ranked[0] = "e2e5".parse().unwrap();
        assert!(scene.play_request().is_none());
        scene.hints[0].ranked[0] = mv;
        scene
            .pos
            .as_mut()
            .unwrap()
            .boards
            .push(b.null_move().unwrap());
        assert!(scene.play_request().is_none());
    }
    #[test]
    fn minimize_restore() {
        use super::*;
        unsafe {
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW,
                wide("STATIC").as_ptr(),
                null(),
                WS_POPUP,
                0,
                0,
                256,
                256,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            assert!(!hwnd.is_null());
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            let mut s = Scene {
                pos: Position::read(crate::position::cells(&Board::default()), None, None),
                ..Default::default()
            };
            let mut rec = Recovery {
                host: hwnd,
                ..Default::default()
            };
            ShowWindow(hwnd, SW_MINIMIZE);
            assert!(minimized(rec.host));
            rec.detach(&mut s);
            assert!(s.pos.is_none());
            ShowWindow(hwnd, SW_RESTORE);
            assert!(!minimized(rec.host));
            let mut b = Board::default();
            b.play("d2d4".parse().unwrap());
            let p = Position::read(crate::position::cells(&b), rec.history.as_ref(), None).unwrap();
            assert_eq!(p.boards, vec![b]);
            DestroyWindow(hwnd);
        }
    }

    #[test]
    fn capture_toggle() {
        use super::*;
        unsafe {
            let hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW,
                wide("STATIC").as_ptr(),
                null(),
                WS_POPUP,
                0,
                0,
                64,
                64,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            assert!(!hwnd.is_null());
            SetLayeredWindowAttributes(hwnd, KEY, 255, LWA_COLORKEY);
            if switch_capture(hwnd, true) {
                assert!(private_mode() && verified(hwnd, true));
                assert!(switch_capture(hwnd, false));
                assert!(!private_mode() && verified(hwnd, false));
                assert!(switch_capture(hwnd, true));
                assert!(private_mode() && verified(hwnd, true));
                println!("Capture affinity ON/OFF/ON confirmed");
            } else {
                println!("Capture affinity unavailable on this desktop");
                assert!(private_mode());
            }
            DestroyWindow(hwnd);
        }
    }

    fn progressive_stockfish_can_be_interrupted(engine: &mut super::Engine) {
        use super::*;
        let b = Board::default();
        let count = std::cell::Cell::new(0);
        let mut depth = 0;
        let result = engine
            .refine(
                &b,
                || count.get() >= 3,
                |hint| {
                    assert_eq!(hint.ranked[0], hint.mv);
                    assert!(b.is_legal(hint.mv));
                    let next = hint.depth.unwrap();
                    assert!(next > depth);
                    depth = next;
                    count.set(count.get() + 1);
                },
            )
            .unwrap();
        assert!(result.is_none());
        assert_eq!(count.get(), 3);
        let next: Board = "7k/8/5K1R/8/8/8/8/8 b - - 0 1".parse().unwrap();
        assert_eq!(
            engine
                .suggest(&next, false)
                .unwrap()
                .unwrap()
                .mv
                .to_string(),
            "h8g8"
        );
    }

    #[test]
    fn bundled_stockfish() {
        let path = super::engine_path().expect("unpack Stockfish");
        let mut engine = super::Engine::start(&path).expect("UCI handshake");
        progressive_stockfish_can_be_interrupted(&mut engine);
        for training in [false, true] {
            let b = super::Board::default();
            let hint = engine.suggest(&b, training).unwrap().unwrap();
            assert!(b.is_legal(hint.mv));
        }
    }
}
