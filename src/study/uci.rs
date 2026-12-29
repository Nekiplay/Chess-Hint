//! UCI worker for the isolated local study board.
use super::model::{fen, parse_uci, phase, uci, Review};
use shakmaty::{Chess, Color, Move, Position};
use std::{
    io::{BufRead, BufReader, Write},
    path::Path,
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver},
    time::Duration,
};
#[derive(Clone, Debug)]
pub struct Analysis {
    pub white_cp: i32,
    pub pv: Vec<Move>,
}
struct Engine {
    child: Child,
    lines: Receiver<String>,
}
impl Drop for Engine {
    fn drop(&mut self) {
        let _ = self.send("quit");
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
impl Engine {
    fn start(path: &Path) -> Result<Self, String> {
        let mut command = Command::new(path);
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            command.creation_flags(0x08000000);
        }
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|e| e.to_string())?;
        let stdout = child.stdout.take().ok_or("Missing engine stdout")?;
        let (tx, lines) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    break;
                }
            }
        });
        let mut e = Self { child, lines };
        e.send("uci")?;
        e.wait("uciok")?;
        e.send("setoption name Threads value 1\nsetoption name Hash value 64\nisready")?;
        e.wait("readyok")?;
        Ok(e)
    }
    fn send(&mut self, s: &str) -> Result<(), String> {
        let i = self.child.stdin.as_mut().ok_or("Missing engine stdin")?;
        writeln!(i, "{s}").map_err(|e| e.to_string())?;
        i.flush().map_err(|e| e.to_string())
    }
    fn line(&self) -> Result<String, String> {
        self.lines
            .recv_timeout(Duration::from_secs(8))
            .map_err(|e| format!("UCI response: {e}"))
    }
    fn wait(&self, token: &str) -> Result<(), String> {
        loop {
            if self.line()?.trim() == token {
                return Ok(());
            }
        }
    }
    fn search(&mut self, b: &Chess, root: Option<&Move>) -> Result<(i32, Vec<Move>), String> {
        if b.legal_moves().is_empty() {
            return Ok((0, vec![]));
        }
        self.send(&format!(
            "position fen {}\ngo movetime 180{}",
            fen(b),
            root.map(|m| format!(" searchmoves {}", uci(m)))
                .unwrap_or_default()
        ))?;
        let mut score = None;
        let mut pv = Vec::new();
        loop {
            let line = self.line()?;
            let a: Vec<_> = line.split_whitespace().collect();
            if a.first() == Some(&"bestmove") {
                let best = a
                    .get(1)
                    .and_then(|s| parse_uci(b, s))
                    .ok_or("Invalid bestmove")?;
                if pv.first() != Some(&best) {
                    pv = vec![best];
                }
                return Ok((score.ok_or("Engine returned no score")?, pv));
            }
            if a.first() != Some(&"info") || a.contains(&"lowerbound") || a.contains(&"upperbound")
            {
                continue;
            }
            let Some(i) = a.iter().position(|v| *v == "score") else {
                continue;
            };
            let Some(n) = a.get(i + 2).and_then(|s| s.parse::<i32>().ok()) else {
                continue;
            };
            score = match a.get(i + 1) {
                Some(&"cp") => Some(n),
                Some(&"mate") => Some(if n >= 0 {
                    10000 - n.abs()
                } else {
                    -10000 + n.abs()
                }),
                _ => score,
            };
            if let Some(i) = a.iter().position(|v| *v == "pv") {
                let mut pos = b.clone();
                let mut moves = Vec::new();
                for s in &a[i + 1..] {
                    let Some(m) = parse_uci(&pos, s) else { break };
                    pos.play_unchecked(&m);
                    moves.push(m);
                }
                if !moves.is_empty() {
                    pv = moves;
                }
            }
        }
    }
}
pub fn analyze(path: &Path, b: &Chess) -> Result<Analysis, String> {
    if b.legal_moves().is_empty() {
        let cp = if b.is_check() {
            if b.turn() == Color::White {
                -10000
            } else {
                10000
            }
        } else {
            0
        };
        return Ok(Analysis {
            white_cp: cp,
            pv: vec![],
        });
    }
    let mut e = Engine::start(path)?;
    let (score, mut pv) = e.search(b, None)?;
    if pv.len() == 1 {
        let mut p = b.clone();
        p.play_unchecked(&pv[0]);
        if !p.legal_moves().is_empty() {
            if let Ok((_, next)) = e.search(&p, None) {
                if let Some(reply) = next.first() {
                    pv.push(reply.clone());
                }
            }
        }
    }
    Ok(Analysis {
        white_cp: if b.turn() == Color::White {
            score
        } else {
            -score
        },
        pv,
    })
}
pub fn review(path: &Path, positions: &[Chess], moves: &[Move]) -> Result<Vec<Review>, String> {
    let mut e = Engine::start(path)?;
    let mut result = Vec::new();
    for (b, m) in positions.iter().zip(moves) {
        let (best, _) = e.search(b, None)?;
        let (played, _) = e.search(b, Some(m))?;
        result.push(Review {
            side: b.turn(),
            phase: phase(b),
            loss: (best - played).max(0),
        });
    }
    Ok(result)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires STOCKFISH"]
    fn real_uci() {
        let path = std::env::var("STOCKFISH").unwrap();
        let b = Chess::default();
        let a = analyze(Path::new(&path), &b).unwrap();
        assert!(a.pv.len() >= 2 && b.is_legal(&a.pv[0]));
        let m = parse_uci(&b, "e2e4").unwrap();
        assert_eq!(review(Path::new(&path), &[b], &[m]).unwrap().len(), 1);
    }
}
