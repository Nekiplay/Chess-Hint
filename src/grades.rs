use crate::engine::Engine;
use cozy_chess::{util::display_uci_move, Board, GameStatus, Move, Piece};
use std::io;

#[derive(Clone, Copy, Debug)]
pub struct Grade {
    pub mv: Move,
    pub level: usize,
    pub marker: bool,
    pub loss: i32,
}

// Promotions can share a path. Draw it once, using the queen promotion
// when it is a warning, and keep each individual score in the tooltip.
pub fn warnings(grades: &[Grade], target: Option<cozy_chess::Square>) -> Vec<Grade> {
    let mut arrows = Vec::<Grade>::new();
    for &g in grades
        .iter()
        .filter(|g| g.level > 0 && Some(g.mv.to) == target)
    {
        if let Some(old) = arrows.iter_mut().find(|a| a.mv.from == g.mv.from) {
            if g.mv.promotion == Some(Piece::Queen) {
                *old = g;
            }
        } else {
            arrows.push(g);
        }
    }
    arrows
}

#[test]
fn hover_only_shows_bad_moves_to_the_target() {
    let grade = |s: &str, level| Grade {
        mv: s.parse().unwrap(),
        level,
        marker: false,
        loss: 0,
    };
    let grades = [
        grade("b1c3", 2),
        grade("c2c3", 3),
        grade("d2c3", 0),
        grade("e2e4", 1),
    ];
    let arrows = warnings(&grades, Some(cozy_chess::Square::C3));
    assert_eq!(arrows.iter().map(|g| g.level).collect::<Vec<_>>(), [2, 3]);
    assert!(warnings(&grades, None).is_empty());
    let promos = [grade("a7a8n", 3), grade("a7a8q", 1)];
    let arrows = warnings(&promos, Some(cozy_chess::Square::A8));
    assert_eq!(arrows.len(), 1);
    assert_eq!(arrows[0].mv, promos[1].mv);
}

fn level(loss: i32) -> usize {
    match loss {
        ..50 => 0,
        50..100 => 1,
        100..200 => 2,
        _ => 3,
    }
}

// Compare only complete MultiPV iterations. Interrupted iterations may contain
// scores from different depths and duplicate moves.
pub fn analyse(engine: &mut Engine, board: &Board) -> io::Result<Vec<Grade>> {
    if board.status() != GameStatus::Ongoing {
        return Ok(vec![]);
    }
    let mut legal = Vec::new();
    board.generate_moves(|moves| {
        legal.extend(
            moves
                .into_iter()
                .map(|m| display_uci_move(board, m).to_string()),
        );
        false
    });
    let count = legal.len();
    engine.send(&format!(
        "setoption name MultiPV value {count}\nposition fen {board}\ngo depth 6 movetime 500"
    ))?;
    let mut complete = Vec::new();
    let mut scores = Vec::new();
    let mut depth = None;
    loop {
        let line = engine.line()?;
        if line.starts_with("bestmove ") {
            break;
        }
        let words: Vec<_> = line.split_whitespace().collect();
        let get = |key| {
            words
                .iter()
                .position(|&w| w == key)
                .and_then(|i| words.get(i + 1).copied())
        };
        let Some(rank) = get("multipv").and_then(|v| v.parse::<usize>().ok()) else {
            continue;
        };
        let d = get("depth").and_then(|v| v.parse::<u32>().ok());
        if rank == 1 {
            scores.clear();
            depth = d;
        }
        if d.is_none() || depth != d || rank != scores.len() + 1 {
            continue;
        }
        let Some(name) = get("pv") else { continue };
        let score = get("cp").and_then(|v| v.parse::<i32>().ok()).or_else(|| {
            get("mate")
                .and_then(|v| v.parse::<i32>().ok())
                .map(|m| m.signum() * 10000)
        });
        let (Some(cp), Ok(mv)) = (score, name.parse::<Move>()) else {
            continue;
        };
        if !legal.iter().any(|s| s == name) || scores.iter().any(|&(m, _)| m == mv) {
            continue;
        }
        scores.push((mv, cp));
        if scores.len() == count {
            complete.clone_from(&scores)
        }
    }
    let Some(best) = complete.iter().map(|&(_, cp)| cp).max() else {
        return Err(io::Error::other("Incomplete move analysis"));
    };
    complete.sort_by_key(|&(_, cp)| std::cmp::Reverse(cp));
    let mut seen = [[false; 4]; 64];
    Ok(complete
        .into_iter()
        .map(|(mv, cp)| {
            let level = level(best - cp);
            let marker = level > 0 && !seen[mv.to as usize][level];
            seen[mv.to as usize][level] = true;
            Grade {
                mv,
                level,
                marker,
                loss: (best - cp).min(1000),
            }
        })
        .collect())
}

#[test]
fn grade_boundaries() {
    assert_eq!(
        [0, 49, 50, 99, 100, 199, 200, 10000].map(level),
        [0, 0, 1, 1, 2, 2, 3, 3]
    );
}

#[test]
#[ignore = "set STOCKFISH to a local UCI executable"]
fn all_moves() {
    let mut engine =
        Engine::start(std::path::Path::new(&std::env::var("STOCKFISH").unwrap())).unwrap();
    let mut board = Board::default();
    for turn in 0..2 {
        let grades = analyse(&mut engine, &board).unwrap();
        assert_eq!(grades.len(), 20);
        for g in &grades {
            assert_eq!(g.level, level(g.loss));
            let count = grades
                .iter()
                .filter(|x| x.mv.to == g.mv.to && x.level == g.level && x.marker)
                .count();
            assert_eq!(count, usize::from(g.level > 0));
        }
        if turn == 0 {
            board.play("e2e4".parse().unwrap());
        }
    }
}

pub fn compact_moves(ranked: &[Move], grades: &[Grade]) -> Vec<Move> {
    ranked
        .iter()
        .enumerate()
        .filter(|(i, m)| *i == 0 || grades.iter().any(|g| g.mv == **m && g.loss <= 40))
        .take(3)
        .map(|(_, m)| *m)
        .collect()
}

#[test]
fn compact_keeps_best_and_only_two_close_moves() {
    let moves = ["e2e4", "d2d4", "g1f3", "c2c4", "b1c3"].map(|s| s.parse::<Move>().unwrap());
    assert_eq!(compact_moves(&moves, &[]), moves[..1]);
    let scores = moves
        .into_iter()
        .zip([51, 41, 40, 25, 30])
        .map(|(mv, loss)| Grade {
            mv,
            level: level(loss),
            loss,
            marker: false,
        })
        .collect::<Vec<_>>();
    assert_eq!(
        compact_moves(&moves, &scores),
        [moves[0], moves[2], moves[3]]
    );
}
