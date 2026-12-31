use crate::position::{cells, Cells, Position};
use cozy_chess::{Board, Move};

#[derive(Default)]
pub struct History {
    boards: Vec<Board>,
    moves: Vec<Move>,
    cursor: usize,
    id: Option<u128>,
}

impl History {
    pub fn boards(&self) -> &[Board] {
        &self.boards
    }

    pub fn restore(
        &mut self,
        raw: Cells,
        prior: &Position,
        forced: Option<bool>,
    ) -> Option<Position> {
        if prior.boards.as_slice() != [self.boards.get(self.cursor)?.clone()] {
            return None;
        }
        for flip in [prior.flip, !prior.flip] {
            if forced.is_some_and(|f| f != flip) {
                continue;
            }
            let mut a = raw;
            if flip {
                a.reverse();
            }
            if prior.a == a {
                return None;
            }
            let Some((i, b)) = self
                .boards
                .iter()
                .enumerate()
                .filter(|(_, b)| cells(b) == a)
                .min_by_key(|(i, _)| i.abs_diff(self.cursor))
            else {
                continue;
            };
            // Repetition by a legal move must still advance the clocks.
            // A reverse move inferred by changing the turn is not legal here.
            if prior
                .transition(&a)
                .is_some_and(|(before, _, _)| before == self.boards[self.cursor])
            {
                return None;
            }
            self.cursor = i;
            return Some(Position {
                a,
                flip,
                boards: vec![b.clone()],
            });
        }
        None
    }

    fn append(&mut self, before: &Board, mv: Move, after: &Board) -> bool {
        if self.boards.get(self.cursor) != Some(before) {
            *self = Self::default();
            self.boards.push(before.clone());
        }
        if self.moves.get(self.cursor) == Some(&mv) {
            self.cursor += 1;
            return false;
        }
        if self.cursor < self.moves.len() {
            self.id = None;
            self.moves.truncate(self.cursor);
            self.boards.truncate(self.cursor + 1);
        }
        self.moves.push(mv);
        self.boards.push(after.clone());
        self.cursor += 1;
        true
    }

    fn tsv(&self) -> String {
        use std::fmt::Write;
        let mut text = format!("start\t{}\n", self.boards[0]);
        for (pair, &mv) in self.boards.windows(2).zip(&self.moves) {
            let uci = cozy_chess::util::display_uci_move(&pair[0], mv);
            writeln!(text, "{uci}\t{}", pair[1]).unwrap();
        }
        text
    }

    pub fn record(&mut self, before: &Board, mv: Move, after: &Board) -> std::io::Result<()> {
        if !self.append(before, mv, after) {
            return Ok(());
        }
        let id = *self.id.get_or_insert_with(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        });
        let root = crate::studio::root();
        let dir = root.join("games");
        std::fs::create_dir_all(&dir)?;
        let text = self.tsv();
        std::fs::write(dir.join(format!("{id}.tsv")), &text)?;
        std::fs::write(root.join("last.tsv"), text)
    }
}

#[test]
fn rewind_and_branch() {
    for flip in [false, true] {
        let mut h = History::default();
        let mut b = Board::default();
        for uci in ["e2e4", "a7a6", "e4e5", "d7d5", "g1f3", "g8f6"] {
            let before = b.clone();
            let mv = uci.parse().unwrap();
            b.play(mv);
            h.append(&before, mv, &b);
        }
        let original = h.tsv();
        for i in [5, 4, 0, 4] {
            let p = Position {
                a: cells(&b),
                flip,
                boards: vec![b.clone()],
            };
            let mut raw = cells(&h.boards[i]);
            if flip {
                raw.reverse();
            }
            let restored = h.restore(raw, &p, None).unwrap();
            b = restored.boards[0].clone();
            assert_eq!(b, h.boards[i]);
            assert_eq!(original, h.tsv());
        }
        let mv = "e5d6".parse().unwrap();
        let mut next = b.clone();
        next.play(mv);
        h.append(&b, mv, &next);
        assert!(h.tsv().contains("e5d6"));
        assert!(!h.tsv().contains("g1f3"));
    }
}

#[test]
fn rewind_restores_castling_and_legal_repetition_advances() {
    let mut line = History::default();
    let mut b = Board::default();
    for uci in ["g1f3", "g8f6", "f3g1", "f6g8", "h2h3", "h7h6", "h1h2"] {
        let mv = uci.parse().unwrap();
        let before = b.clone();
        b.play(mv);
        let prior = Position {
            a: cells(&before),
            boards: vec![before.clone()],
            flip: false,
        };
        assert!(line.restore(cells(&b), &prior, None).is_none());
        line.append(&before, mv, &b);
    }
    let prior = Position {
        a: cells(&b),
        boards: vec![b],
        flip: false,
    };
    let raw = cells(&line.boards[6]);
    let restored = line.restore(raw, &prior, None).unwrap();
    assert_eq!(restored.boards[0].to_string(), line.boards[6].to_string());
    assert!(restored.boards[0]
        .castle_rights(cozy_chess::Color::White)
        .short
        .is_some());
}
