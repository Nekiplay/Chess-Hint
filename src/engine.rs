use cozy_chess::{util::parse_uci_move, Board, Color, GameStatus, Move};
use std::{
    io::{self, BufRead, BufReader, Write},
    path::Path,
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver, RecvTimeoutError},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
const OVERLAY_MS: u32 = 30;
const QUICK_MS: u32 = 110;
const TOTAL_MS: u32 = 300_000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hint {
    pub side: Color,
    pub mv: Move,
    pub scores: [Option<(i32, Move)>; 4],
    pub ranked: Vec<Move>,
    pub reply: Option<Move>,
    pub score: Option<i32>,
    pub gap_cp: Option<i32>,
    pub depth: Option<u32>,
    pub plan: Vec<Move>,
}
impl Hint {
    pub fn evaluation(&self, mv: Move) -> String {
        let Some(&(raw, _)) = self.scores.iter().flatten().find(|(_, m)| *m == mv) else {
            return "—".into();
        };
        let cp = if self.side == Color::White { raw } else { -raw };
        match cp {
            10000 => "+M".into(),
            -10000 => "-M".into(),
            _ => format!("{:+.2}", cp as f64 / 100.0),
        }
    }
}
pub struct Engine {
    child: Child,
    out: Receiver<io::Result<String>>,
    rand: u64,
    preview: Option<(Board, bool, Vec<Hint>)>,
}
impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.send("quit");
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
impl Engine {
    pub fn start(path: &Path) -> io::Result<Self> {
        let mut cmd = Command::new(path);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        // Stockfish can be silent for seconds between deep iterations.
        // Keep cancellation responsive even when no info line is available.
        let reader = BufReader::new(child.stdout.take().unwrap());
        let (tx, out) = mpsc::channel();
        std::thread::spawn(move || {
            for line in reader.lines() {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        let mut e = Self {
            child,
            out,
            preview: None,
            rand: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos() as u64,
        };
        e.send("uci")?;
        while e.line()?.trim() != "uciok" {}
        let t = std::thread::available_parallelism()
            .map_or(1, |v| v.get().saturating_sub(1).clamp(1, 4));
        e.send(&format!(
            "setoption name Threads value {t}\nsetoption name Hash value 64\nisready"
        ))?;
        while e.line()?.trim() != "readyok" {}
        Ok(e)
    }
    pub(crate) fn send(&mut self, s: &str) -> io::Result<()> {
        writeln!(self.child.stdin.as_mut().unwrap(), "{s}")
    }
    pub(crate) fn line(&mut self) -> io::Result<String> {
        self.out
            .recv()
            .map_err(|_| io::Error::from(io::ErrorKind::UnexpectedEof))?
    }
    fn sample(&mut self) -> u64 {
        self.rand = self.rand.wrapping_mul(6364136223846793005).wrapping_add(1);
        self.rand >> 32
    }
    // A provisional search is never sent to the overlay. Consume it only
    // once, when the complete board (including turn and rights) is confirmed.
    pub fn prepare(&mut self, board: &Board, training: bool) -> io::Result<()> {
        let hints = self.suggestions(std::slice::from_ref(board), training)?;
        self.preview = Some((board.clone(), training, hints));
        Ok(())
    }

    // Publish both potential turns together. Training randomization must not
    // displace either side's top move when the turn is unknown.
    pub fn suggestions(&mut self, boards: &[Board], training: bool) -> io::Result<Vec<Hint>> {
        if let Some((candidate, mode, hints)) = self.preview.take() {
            if training == mode && boards == std::slice::from_ref(&candidate) {
                return Ok(hints);
            }
        }
        let mut hints = Vec::new();
        for board in boards {
            if let Some(hint) = self.search(
                board,
                training && boards.len() == 1,
                OVERLAY_MS,
                || false,
                |_| {},
            )? {
                hints.push(hint);
            }
        }
        Ok(hints)
    }

    pub fn suggest(&mut self, b: &Board, training: bool) -> io::Result<Option<Hint>> {
        self.search(b, training, QUICK_MS, || false, |_| {})
    }

    pub fn refine(
        &mut self,
        b: &Board,
        cancelled: impl FnMut() -> bool,
        progress: impl FnMut(Hint),
    ) -> io::Result<Option<Hint>> {
        self.search(b, false, TOTAL_MS - OVERLAY_MS, cancelled, progress)
    }

    fn search(
        &mut self,
        b: &Board,
        training: bool,
        millis: u32,
        mut cancelled: impl FnMut() -> bool,
        mut progress: impl FnMut(Hint),
    ) -> io::Result<Option<Hint>> {
        if b.status() != GameStatus::Ongoing {
            return Ok(None);
        }
        let early = b.fullmove_number() <= 5;
        let n = 4;
        self.send(&format!(
            "setoption name MultiPV value {n}\nposition fen {b}\ngo movetime {millis}"
        ))?;
        let mut stopped = false;
        let mut depths = [None; 4];
        let mut published = 0;
        let mut complete = None;
        let mut count = 0;
        b.generate_moves(|moves| {
            count += moves.len();
            count >= n
        });
        let lines = count.min(n);
        let mut answers = [None; 4];
        let mut options: [Option<(i32, Move)>; 4] = [None; 4];
        loop {
            if !stopped && cancelled() {
                self.send("stop")?;
                stopped = true;
            }
            let l = match self.out.recv_timeout(Duration::from_millis(15)) {
                Ok(line) => line?,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => {
                    return Err(io::ErrorKind::UnexpectedEof.into())
                }
            };
            // Drain through bestmove so a cancelled search cannot leak into the next one.
            if stopped {
                if l.starts_with("bestmove ") {
                    return Ok(None);
                }
                continue;
            }
            let a: Vec<_> = l.split_whitespace().collect();
            let get = |key: &str| {
                a.iter()
                    .position(|v| *v == key)
                    .and_then(|i| a.get(i + 1).copied())
            };
            if let Some(main) = get("bestmove") {
                // A stopped iteration can repeat a move in two MultiPV slots.
                if let Some((previous, replies, levels)) = complete {
                    for i in 0..lines {
                        if options[i].is_none()
                            || options[..i]
                                .iter()
                                .flatten()
                                .any(|(_, m)| Some(*m) == options[i].map(|p| p.1))
                        {
                            options = previous;
                            answers = replies;
                            depths = levels;
                            break;
                        }
                    }
                }
                // Keep engine order independent of the training highlight.
                let mut ranked = Vec::with_capacity(n);
                for name in std::iter::once(main.to_string())
                    .chain(options.iter().flatten().map(|(_, m)| m.to_string()))
                {
                    if let Ok(legal) = parse_uci_move(b, &name) {
                        if b.is_legal(legal) {
                            let mv = name
                                .parse::<Move>()
                                .map_err(|_| io::Error::other("Invalid move"))?;
                            if !ranked.contains(&mv) {
                                ranked.push(mv);
                            }
                            if ranked.len() == n {
                                break;
                            }
                        }
                    }
                }
                let mut chosen = main.to_string();
                if training {
                    if let Some((score, first)) = options[0] {
                        let roll = self.sample() % 100;
                        let max_loss = if roll < 10 {
                            155
                        } else if roll < 35 {
                            65
                        } else if early {
                            35
                        } else {
                            0
                        };
                        if max_loss > 0 && first.to_string() == main {
                            let choices: Vec<_> = options[1..]
                                .iter()
                                .flatten()
                                .filter(|(s, _)| score - s <= max_loss)
                                .collect();
                            if !choices.is_empty() {
                                chosen = choices[self.sample() as usize % choices.len()]
                                    .1
                                    .to_string();
                            }
                        }
                    }
                }
                if let Ok(legal) = parse_uci_move(b, &chosen) {
                    if b.is_legal(legal) {
                        let idx = options
                            .iter()
                            .position(|v| v.is_some_and(|(_, m)| m.to_string() == chosen));
                        return Ok(Some(Hint {
                            scores: options,
                            ranked,
                            reply: idx.and_then(|i| answers[i]),
                            gap_cp: if options[0].is_some_and(|(_, m)| m.to_string() == main)
                                && depths[0].is_some()
                                && depths[0] == depths[1]
                            {
                                options[0].zip(options[1]).map(|(a, b)| a.0 - b.0)
                            } else {
                                None
                            },
                            depth: idx.and_then(|i| depths[i]),
                            score: idx.and_then(|i| options[i]).map(|p| p.0),
                            side: b.side_to_move(),
                            mv: chosen.parse::<Move>().unwrap(),
                            plan: Vec::new(),
                        }));
                    }
                }
                return Err(io::Error::other("Invalid move"));
            }
            if let Some(idx) = get("multipv")
                .and_then(|s| s.parse::<usize>().ok())
                .filter(|&v| (1..=4).contains(&v))
            {
                depths[idx - 1] = get("depth").and_then(|d| d.parse::<u32>().ok());
                answers[idx - 1] = a
                    .iter()
                    .position(|v| *v == "pv")
                    .and_then(|i| a.get(i + 2))
                    .and_then(|v| v.parse::<Move>().ok());
                options[idx - 1] = get("cp")
                    .and_then(|v| v.parse::<i32>().ok())
                    .or_else(|| {
                        get("mate")
                            .and_then(|v| v.parse::<i32>().ok())
                            .map(|n| n.signum() * 10000)
                    })
                    .zip(get("pv").and_then(|v| v.parse::<Move>().ok()));
                // MultiPV may mix depths while an iteration is in flight.
                // Publish only a complete, legal ranking at a new depth.
                if idx != lines {
                    continue;
                }
                let Some(depth) = depths[0] else {
                    continue;
                };
                if depth <= published || depths[..lines].iter().any(|&d| d != Some(depth)) {
                    continue;
                }
                let mut ranked = Vec::with_capacity(lines);
                for (_, mv) in options[..lines].iter().flatten() {
                    if !ranked.contains(mv)
                        && parse_uci_move(b, &mv.to_string()).is_ok_and(|legal| b.is_legal(legal))
                    {
                        ranked.push(*mv);
                    }
                }
                if ranked.len() == lines && !ranked.is_empty() {
                    published = depth;
                    complete = Some((options, answers, depths));
                    if millis <= QUICK_MS {
                        continue;
                    }
                    progress(Hint {
                        side: b.side_to_move(),
                        mv: ranked[0],
                        scores: options,
                        ranked,
                        reply: answers[0],
                        score: options[0].map(|p| p.0),
                        gap_cp: options[0].zip(options[1]).map(|(a, b)| a.0 - b.0),
                        depth: Some(depth),
                        plan: Vec::new(),
                    });
                }
            }
        }
    }
}
#[test]
#[ignore = "set STOCKFISH to a local UCI executable"]
fn uci() {
    let mut e = Engine::start(Path::new(&std::env::var("STOCKFISH").unwrap())).unwrap();
    for training in [true, false, true] {
        let b = Board::default();
        let hint = e.suggest(&b, training).unwrap().unwrap();
        assert_eq!(hint.ranked.len(), 4);
        for (i, m) in hint.ranked.iter().enumerate() {
            assert_ne!(hint.evaluation(*m), "—");
            assert!(b.is_legal(*m) && !hint.ranked[..i].contains(m));
        }
        if !training {
            assert_eq!(hint.ranked[0], hint.mv);
        }
        assert!(hint.ranked.contains(&hint.mv));
    }
    let game: Board = "r3k1n1/pp1n1p1r/3p4/1PpPp1Pp/4P3/R1N5/1PP1N1PP/2BQK2R w - - 0 14"
        .parse()
        .unwrap();
    let unknown =
        crate::position::Position::read(crate::position::cells(&game), None, None).unwrap();
    e.prepare(&game, false).unwrap();
    let prepared = e.preview.as_ref().unwrap().2.clone();
    assert_eq!(
        e.suggestions(std::slice::from_ref(&game), false).unwrap(),
        prepared
    );
    assert!(e.preview.is_none());
    e.prepare(&game, false).unwrap();
    let other = game.null_move().unwrap();
    let changed = e.suggestions(&[other], false).unwrap();
    assert_eq!(changed[0].side, Color::Black);
    assert!(e.preview.is_none());
    e.prepare(&game, true).unwrap();
    let hints = e.suggestions(&unknown.boards, true).unwrap();
    assert_eq!(hints.len(), 2);
    for (hint, side) in hints.iter().zip([Color::White, Color::Black]) {
        assert_eq!(hint.side, side);
        assert_eq!(hint.ranked[0], hint.mv);
        assert!(unknown.boards[side as usize].is_legal(hint.mv));
    }
    let forced: Board = "7k/8/5K1R/8/8/8/8/8 b - - 0 1".parse().unwrap();
    let hint = e.suggest(&forced, false).unwrap().unwrap();
    assert_eq!(hint.ranked, vec!["h8g8".parse::<Move>().unwrap()]);
}

#[test]
#[ignore = "set STOCKFISH to a local UCI executable"]
fn refine_tactical_capture() {
    let mut engine = Engine::start(Path::new(&std::env::var("STOCKFISH").unwrap())).unwrap();
    let b: Board = "7r/1q3k1p/p2p1ppQ/2rRp3/4P1P1/5P2/P7/K2R4 w - - 0 1"
        .parse()
        .unwrap();
    assert!(engine
        .refine(
            &Board::default(),
            || true,
            |_| panic!("cancelled search published")
        )
        .unwrap()
        .is_none());
    let fast = engine.suggest(&b, false).unwrap().unwrap();
    assert!(b.is_legal(fast.mv));
    let mut depths = Vec::new();
    let start = std::time::Instant::now();
    let hint = engine
        .refine(
            &b,
            || false,
            |h| {
                assert_eq!(h.mv, h.ranked[0]);
                assert!(h.ranked.iter().all(|m| b.is_legal(*m)));
                depths.push(h.depth.unwrap());
                println!(
                    "{:?} depth {} move {}",
                    start.elapsed(),
                    depths.last().unwrap(),
                    h.mv
                );
            },
        )
        .unwrap()
        .unwrap();
    println!(
        "quick {:?}, completed depths {depths:?}, final {:?}",
        fast.depth, hint.depth
    );
    assert!(depths.len() >= 3 && depths.windows(2).all(|d| d[0] < d[1]));
    assert_eq!(hint.mv.to_string(), "d5c5");
    assert_eq!(hint.ranked[0], hint.mv);
    assert!(b.is_legal(hint.mv));
}

// Rough 10+0 budget, frozen at the first suggestion to avoid jumps during MultiPV.
pub struct ThinkTimer {
    hash: u64,
    started: std::time::Instant,
    base: u64,
}
impl ThinkTimer {
    pub fn start(board: &Board, hint: &Hint, now: std::time::Instant) -> Option<Self> {
        let best = *hint.ranked.first()?;
        let legal = parse_uci_move(board, &best.to_string()).ok()?;
        if hint.side != board.side_to_move() || !board.is_legal(legal) {
            return None;
        }
        let mut count = 0;
        board.generate_moves(|moves| {
            count += moves.len();
            false
        });
        let mut after = board.clone();
        after.play(legal);
        let forcing =
            board.occupied().len() > after.occupied().len() || !after.checkers().is_empty();
        let base = if count == 1 {
            1
        } else if after.status() == GameStatus::Won {
            2
        } else {
            let close = hint.gap_cp.is_some_and(|gap| (0..=35).contains(&gap));
            let seconds = 2 + count.min(48) as u64 / 8 + if close { 2 } else { 0 };
            if board.fullmove_number() <= 5 {
                (seconds / 3).clamp(1, 2)
            } else if forcing {
                seconds / 2
            } else {
                seconds
            }
        };
        Some(Self {
            hash: board.hash(),
            started: now,
            base,
        })
    }
    pub fn matches(&self, b: &Board) -> bool {
        self.hash == b.hash()
    }
    pub fn left(&self, rating: u16, now: std::time::Instant) -> u64 {
        let factor = 100 + (1500 - rating as i32) / 25;
        let seconds = ((self.base * factor as u64 + 50) / 100).max(1);
        seconds.saturating_sub(now.duration_since(self.started).as_secs())
    }
}
#[test]
fn countdown_tracks_position() {
    let mut board = Board::default();
    let now = std::time::Instant::now();
    let mv = "e2e4".parse().unwrap();
    let hint = Hint {
        side: Color::White,
        mv,
        scores: [None; 4],
        ranked: vec![mv],
        reply: None,
        score: None,
        gap_cp: Some(10),
        depth: Some(8),
        plan: vec![],
    };
    let timer = ThinkTimer::start(&board, &hint, now).unwrap();
    let initial = timer.left(1500, now);
    assert_eq!(initial, 2);
    let middle: Board = "r1bqk2r/pppp1ppp/2n2n2/2b1p3/2B1P3/2NP1N2/PPP2PPP/R1BQ1RK1 w kq - 5 6"
        .parse()
        .unwrap();
    let quiet = "c1g5".parse().unwrap();
    let mut mid_hint = hint.clone();
    mid_hint.mv = quiet;
    mid_hint.ranked = vec![quiet];
    let mid_timer = ThinkTimer::start(&middle, &mid_hint, now).unwrap();
    assert!((6..=10).contains(&mid_timer.left(1500, now)));
    assert!(timer.left(800, now) > initial && initial > timer.left(2300, now));
    assert_eq!(timer.left(1500, now + Duration::from_secs(2)), initial - 2);
    assert_eq!(timer.left(1500, now + Duration::from_secs(90)), 0);
    assert!(timer.matches(&board));
    board.play(mv);
    assert!(!timer.matches(&board));
    assert!(ThinkTimer::start(&board, &hint, now).is_none());
}

// A premove onto our own pawn is blocked as long as that pawn stays put.
pub fn pawn_recapture(board: &Board, capture: Move, reply: Move) -> Option<Move> {
    if capture.to != reply.to
        || board.piece_on(capture.to) != Some(cozy_chess::Piece::Pawn)
        || board.color_on(capture.to) != Some(!board.side_to_move())
        || !board.is_legal(capture)
    {
        return None;
    }
    let mut next = board.clone();
    next.play(capture);
    next.is_legal(reply).then_some(reply)
}

#[test]
fn premove_requires_a_legal_recapture_on_the_pawn() {
    for (fen, take, answer, other) in [
        (
            "4k3/8/8/3p4/4P3/5P2/8/4K3 b - - 0 10",
            "d5e4",
            "f3e4",
            "d5d4",
        ),
        (
            "4k3/8/5p2/4p3/3P4/8/8/4K3 w - - 0 10",
            "d4e5",
            "f6e5",
            "d4d5",
        ),
    ] {
        let mut b: Board = fen.parse().unwrap();
        let take = take.parse().unwrap();
        let answer = answer.parse().unwrap();
        let other = other.parse().unwrap();
        assert_eq!(pawn_recapture(&b, take, answer), Some(answer));
        assert_eq!(pawn_recapture(&b, other, answer), None);
        assert_eq!(pawn_recapture(&b, take, other), None);
        b.play(other);
        assert!(!b.is_legal(answer));
    }
}
