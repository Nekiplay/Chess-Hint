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

    fn begin(&mut self, before: &Board) {
        *self = Self::default();
        // The first stable frame may already contain the opening moves.
        let start = Board::default();
        self.boards.push(start.clone());
        if let Some((first, middle, reply)) = pair(&start, before) {
            self.moves.extend([first, reply]);
            self.boards.extend([middle, before.clone()]);
            self.cursor = 2;
        } else if before != &start {
            let mut first = None;
            if before.fullmove_number() == 1 && before.side_to_move() != start.side_to_move() {
                start.generate_moves(|moves| {
                    for mv in moves {
                        let mut next = start.clone();
                        next.play_unchecked(mv);
                        if &next == before {
                            first = Some(mv);
                            return true;
                        }
                    }
                    false
                });
            }
            if let Some(mv) = first {
                self.moves.push(mv);
                self.boards.push(before.clone());
                self.cursor = 1;
            } else {
                self.boards[0] = before.clone();
            }
        }
    }

    // A confirmed board can be the first or the last frame we ever see.
    pub fn observe(&mut self, position: &Position) -> std::io::Result<()> {
        let [board] = position.boards.as_slice() else {
            return Ok(());
        };
        if position.is_learn() || self.boards.get(self.cursor) == Some(board) {
            return Ok(());
        }
        self.begin(board);
        if *board == Board::default() {
            return Ok(());
        }
        self.persist(&crate::studio::root())
    }

    fn append(&mut self, before: &Board, mv: Move, after: &Board) -> bool {
        if self.boards.get(self.cursor) != Some(before) {
            self.begin(before);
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

    pub fn record_gap(
        &mut self,
        old: &Position,
        new: &Position,
    ) -> std::io::Result<Option<cozy_chess::Color>> {
        let ([before], [after]) = (old.boards.as_slice(), new.boards.as_slice()) else {
            return Ok(None);
        };
        let Some((first, middle, last)) = pair(before, after) else {
            return Ok(None);
        };
        self.record(before, first, &middle)?;
        self.record(&middle, last, after)?;
        Ok(Some(middle.side_to_move()))
    }

    pub fn record(&mut self, before: &Board, mv: Move, after: &Board) -> std::io::Result<()> {
        if !self.append(before, mv, after) {
            return Ok(());
        }
        self.persist(&crate::studio::root())
    }
    fn persist(&mut self, root: &std::path::Path) -> std::io::Result<()> {
        if self.id.is_none() {
            crate::studio::preserve_last(root)?;
        }
        let id = *self.id.get_or_insert_with(|| {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        });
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
// Recognition can advance by two plies when a quick reply arrives between
// samples. Only write the missing moves if exactly one legal pair fits.
fn pair(before: &Board, after: &Board) -> Option<(Move, Board, Move)> {
    if before.side_to_move() != after.side_to_move()
        || before.fullmove_number().checked_add(1) != Some(after.fullmove_number())
    {
        return None;
    }
    let mut found = None;
    let ambiguous = before.generate_moves(|moves| {
        for first in moves {
            let mut middle = before.clone();
            middle.play_unchecked(first);
            if middle.generate_moves(|replies| {
                for reply in replies {
                    let mut end = middle.clone();
                    end.play_unchecked(reply);
                    if &end == after {
                        if found.is_some() {
                            return true;
                        }
                        found = Some((first, middle.clone(), reply));
                    }
                }
                false
            }) {
                return true;
            }
        }
        false
    });
    if ambiguous {
        None
    } else {
        found
    }
}

#[test]
fn paired_moves_include_final_check_and_mate() {
    for (line, mate) in [
        (["e2e4", "e7e5", "f2f3", "d8h4"], false),
        (["f2f3", "e7e5", "g2g4", "d8h4"], true),
    ] {
        let mut b = Board::default();
        for m in &line[..2] {
            b.play(m.parse().unwrap());
        }
        let mut end = b.clone();
        for m in &line[2..] {
            end.play(m.parse().unwrap());
        }
        let (first, middle, last) = pair(&b, &end).unwrap();
        let mut history = History::default();
        history.append(&b, first, &middle);
        history.append(&middle, last, &end);
        assert_eq!(history.moves.len(), 4);
        assert_eq!(history.boards[0], Board::default());
        assert!(history.tsv().ends_with(&format!("{}\t{end}\n", line[3])));
        assert_eq!(end.status() == cozy_chess::GameStatus::Won, mate);
        assert!(!end.checkers().is_empty());
    }
}

#[test]
fn screen_archive_includes_opening_and_final_position() {
    let dir = std::env::temp_dir().join(format!(
        "chess-screen-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    let mut h = History::default();
    let mut board = Board::default();
    board.play("f2f3".parse().unwrap());
    h.begin(&board);
    h.persist(&dir).unwrap();
    for uci in ["e7e5", "g2g4", "d8h4"] {
        let before = board.clone();
        let mv = uci.parse().unwrap();
        board.play(mv);
        h.append(&before, mv, &board);
        h.persist(&dir).unwrap();
    }
    let file = std::fs::read_dir(dir.join("games"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    let text = std::fs::read_to_string(file).unwrap();
    assert_eq!(text.lines().count(), 5);
    assert_eq!(text, std::fs::read_to_string(dir.join("last.tsv")).unwrap());
    assert!(text.ends_with(&format!("d8h4\t{board}\n")));
    h.begin(&board);
    assert_eq!(h.tsv(), format!("start\t{board}\n"));
    std::fs::remove_dir_all(dir).unwrap();
}
