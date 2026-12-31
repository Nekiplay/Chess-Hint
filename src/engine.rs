use cozy_chess::{util::parse_uci_move, Board, Color, GameStatus, Move};
use std::{
    io::{self, BufRead, BufReader, Write},
    path::Path,
    process::{Child, ChildStdout, Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hint {
    pub side: Color,
    pub mv: Move,
    pub ranked: Vec<Move>,
    pub reply: Option<Move>,
    pub score: Option<i32>,
    pub plan: Vec<Move>,
}
pub struct Engine {
    child: Child,
    out: BufReader<ChildStdout>,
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
        let out = BufReader::new(child.stdout.take().unwrap());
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
    fn send(&mut self, s: &str) -> io::Result<()> {
        writeln!(self.child.stdin.as_mut().unwrap(), "{s}")
    }
    fn line(&mut self) -> io::Result<String> {
        let mut line = String::new();
        if self.out.read_line(&mut line)? == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        Ok(line)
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
            if let Some(hint) = self.suggest(board, training && boards.len() == 1)? {
                hints.push(hint);
            }
        }
        Ok(hints)
    }

    pub fn suggest(&mut self, b: &Board, training: bool) -> io::Result<Option<Hint>> {
        self.search(b, training, 110, || false)
    }

    pub fn refine(
        &mut self,
        b: &Board,
        cancelled: impl FnMut() -> bool,
    ) -> io::Result<Option<Hint>> {
        self.search(b, false, 850, cancelled)
    }

    fn search(
        &mut self,
        b: &Board,
        training: bool,
        millis: u32,
        mut cancelled: impl FnMut() -> bool,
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
        let mut answers = [None; 4];
        let mut options: [Option<(i32, Move)>; 4] = [None; 4];
        loop {
            let l = self.line()?;
            // Drain through bestmove after stop so the next position never
            // consumes a line belonging to the cancelled search.
            if stopped || cancelled() {
                if l.starts_with("bestmove ") {
                    return Ok(None);
                }
                if !stopped {
                    self.send("stop")?;
                    stopped = true;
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
                            ranked,
                            reply: idx.and_then(|i| answers[i]),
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
    assert!(engine.refine(&Board::default(), || true).unwrap().is_none());
    let fast = engine.suggest(&b, false).unwrap().unwrap();
    assert!(b.is_legal(fast.mv));
    let hint = engine.refine(&b, || false).unwrap().unwrap();
    assert_eq!(hint.mv.to_string(), "d5c5");
    assert_eq!(hint.ranked[0], hint.mv);
    assert!(b.is_legal(hint.mv));
}
