use cozy_chess::{util::parse_uci_move, Board, Color, GameStatus, Move};
use std::{
    io::{self, BufRead, BufReader, Write},
    path::Path,
    process::{Child, ChildStdout, Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hint {
    pub side: Color,
    pub mv: Move,
    pub reply: Option<Move>,
    pub score: Option<i32>,
}
pub struct Engine {
    child: Child,
    out: BufReader<ChildStdout>,
    rand: u64,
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
    pub fn suggest(&mut self, b: &Board, training: bool) -> io::Result<Option<Hint>> {
        if b.status() != GameStatus::Ongoing {
            return Ok(None);
        }
        let early = b.fullmove_number() <= 5;
        let n = if training { 5 } else { 1 };
        self.send(&format!(
            "setoption name MultiPV value {n}\nposition fen {b}\ngo movetime 110"
        ))?;
        let mut answers = [None; 5];
        let mut options: [Option<(i32, Move)>; 5] = [None; 5];
        loop {
            let l = self.line()?;
            let a: Vec<_> = l.split_whitespace().collect();
            let get = |key: &str| {
                a.iter()
                    .position(|v| *v == key)
                    .and_then(|i| a.get(i + 1).copied())
            };
            if let Some(main) = get("bestmove") {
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
                            reply: idx.and_then(|i| answers[i]),
                            score: options[0].map(|p| p.0),
                            side: b.side_to_move(),
                            mv: chosen.parse::<Move>().unwrap(),
                        }));
                    }
                }
                return Err(io::Error::other("Invalid move"));
            }
            if let Some(idx) = get("multipv")
                .and_then(|s| s.parse::<usize>().ok())
                .filter(|&v| (1..=5).contains(&v))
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
        assert!(e.suggest(&Board::default(), training).unwrap().is_some());
    }
}
