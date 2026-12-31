use cozy_chess::*;
pub type Cells = [u8; 64]; // a8 through h1
pub fn cells(b: &Board) -> Cells {
    let mut a = [b'.'; 64];
    for s in b.occupied() {
        let c = b.piece_on(s).unwrap() as usize;
        a[s as usize ^ 56] = if b.color_on(s) == Some(Color::White) {
            b"PNBRQK"[c]
        } else {
            b"pnbrqk"[c]
        };
    }
    a
}
pub fn placement(a: &Cells) -> String {
    let mut s = String::new();
    for (i, row) in a.chunks(8).enumerate() {
        if i > 0 {
            s.push('/')
        }
        let mut empty = 0;
        for &p in row {
            if p == b'.' {
                empty += 1;
            } else {
                if empty != 0 {
                    s.push((b'0' + empty) as char);
                    empty = 0;
                }
                s.push(p as char)
            }
        }
        if empty != 0 {
            s.push((b'0' + empty) as char)
        }
    }
    s
}
fn successors(b: &Board) -> Vec<Board> {
    let mut out = Vec::with_capacity(48);
    b.generate_moves(|moves| {
        for m in moves {
            let mut child = b.clone();
            child.play_unchecked(m);
            out.push(child)
        }
        false
    });
    out
}
// Look for a unique legal continuation after missed frames. A square vacated
// earlier may be occupied again, so prune by colour counts, not move origins.
pub(crate) fn recover_gap(
    board: &Board,
    view: [i8; 64],
    flip: bool,
    plies: u32,
) -> Result<Option<Board>, ()> {
    fn visit(
        b: &Board,
        target: [BitBoard; 2],
        left: u32,
        answer: &mut Option<Board>,
        budget: &mut usize,
    ) -> bool {
        if *budget == 0 {
            return true;
        }
        *budget -= 1;
        if left == 0 {
            if b.colors(Color::White) == target[0] && b.colors(Color::Black) == target[1] {
                if answer.as_ref().is_some_and(|prev| prev != b) {
                    return true;
                }
                *answer = Some(b.clone());
            }
            return false;
        }
        for color in [Color::White, Color::Black] {
            let have = b.colors(color);
            let want = target[color as usize];
            let turns = (left + u32::from(color == b.side_to_move())) / 2;
            let rights = b.castle_rights(color);
            let castle = turns > 0 && (rights.short.is_some() || rights.long.is_some());
            if have.len() < want.len()
                || have.len() - want.len() > left - turns
                || (want & !have).len() > turns + u32::from(castle)
            {
                return false;
            }
        }
        b.generate_moves(|moves| {
            for m in moves {
                let mut next = b.clone();
                next.play_unchecked(m);
                if visit(&next, target, left - 1, answer, budget) {
                    return true;
                }
            }
            false
        })
    }
    let mut target = [BitBoard::EMPTY; 2];
    for (i, c) in view.into_iter().enumerate() {
        if c != 0 {
            target[usize::from(c < 0)] |= Square::index(i ^ if flip { 7 } else { 56 }).bitboard();
        }
    }
    let mut answer = None;
    // Ambiguity and exhausted budget both invalidate any partial result.
    let mut budget = 16000;
    if visit(board, target, plies, &mut answer, &mut budget) {
        Err(())
    } else {
        Ok(answer)
    }
}

fn follow(boards: &[Board], a: &Cells) -> Option<Board> {
    let mut children = Vec::new();
    for b in boards {
        for c in successors(b) {
            if cells(&c) == *a {
                return Some(c);
            }
            children.push(c)
        }
    }
    let mut found = None;
    for c in children {
        for next in successors(&c) {
            if cells(&next) == *a {
                if found.is_some() {
                    return None;
                }
                found = Some(next);
            }
        }
    }
    found
}
#[derive(Clone, Debug)]
pub struct Position {
    pub a: Cells,
    pub flip: bool,
    pub boards: Vec<Board>,
}
impl Position {
    // A turn inferred from a single frame may be wrong. Only reconsider
    // it if the complete change matches a legal move, never while in check.
    fn alternate_turn(&self) -> Option<Board> {
        let [board] = self.boards.as_slice() else {
            return None;
        };
        let mut other = board.null_move()?;
        // Changing a hypothesis is not a played move. Discard en passant,
        // but do not advance either counter.
        other.set_halfmove_clock(board.halfmove_clock());
        other.set_fullmove_number(board.fullmove_number());
        Some(other)
    }

    pub fn transition(&self, target: &Cells) -> Option<(Board, Move, Board)> {
        if self.a == *target {
            return None;
        }
        if self.is_learn() {
            let (mover, mv, _) = crate::learn::transition(&self.a, target)?;
            let before = crate::learn::board(&self.a, mover)?;
            let after = crate::learn::board(target, crate::learn::next_turn(target, mover))?;
            return Some((before, mv, after));
        }
        // The destination is newly occupied by the mover, including on
        // captures, castling, promotion and en passant.
        let mut mover = None;
        for (&before, &after) in self.a.iter().zip(target) {
            if before == after || after == b'.' {
                continue;
            }
            let color = if after.is_ascii_uppercase() {
                Color::White
            } else {
                Color::Black
            };
            if mover.is_some_and(|c| c != color) {
                return None;
            }
            mover = Some(color);
        }
        let mover = mover?;
        let b = self
            .boards
            .iter()
            .find(|b| b.side_to_move() == mover)
            .cloned()
            .or_else(|| self.alternate_turn())?;
        let mut result = None;
        b.generate_moves(|moves| {
            for m in moves {
                let mut next = b.clone();
                next.play_unchecked(m);
                if cells(&next) == *target {
                    result = Some((b.clone(), m, next));
                    return true;
                }
            }
            false
        });
        result
    }

    pub fn is_learn(&self) -> bool {
        crate::learn::is_learn(&self.a)
    }

    pub fn occupied(&self) -> BitBoard {
        let mut board = BitBoard::EMPTY;
        for (i, &c) in self.a.iter().enumerate() {
            if c != b'.' && c != b'*' {
                board |= Square::index(i ^ 56).bitboard();
            }
        }
        board
    }

    pub fn piece_count(&self, color: Color) -> usize {
        self.a
            .iter()
            .filter(|&&c| {
                if color == Color::White {
                    c.is_ascii_uppercase()
                } else {
                    c.is_ascii_lowercase()
                }
            })
            .count()
    }
    pub(crate) fn alternate_observation(&self, obs: [i8; 64]) -> Option<Cells> {
        let b = self.alternate_turn()?;
        let next = recover_gap(&b, obs, self.flip, 1).ok()??;
        let mut a = cells(&next);
        if self.flip {
            a.reverse();
        }
        Some(a)
    }

    pub fn read(raw: Cells, old: Option<&Self>, forced: Option<bool>) -> Option<Self> {
        Self::read_with(raw, old, forced, true)
    }

    pub fn read_mode(
        raw: Cells,
        old: Option<&Self>,
        forced: Option<bool>,
        mode: crate::learn::Mode,
    ) -> Option<Self> {
        if mode.exercise().is_none() {
            return Self::read_with(raw, old, forced, mode != crate::learn::Mode::Off);
        }
        // Some lessons have both kings, others have starred squares or
        // consecutive white moves. Never infer the turn from game history here.
        let flip = forced.unwrap_or_else(|| old.is_some_and(|p| p.flip));
        let mut a = raw;
        if flip {
            a.reverse();
        }
        if !a.iter().any(u8::is_ascii_uppercase) || !a.iter().all(|c| b".*PNBRQKpnbrqk".contains(c))
        {
            return None;
        }
        Some(Self {
            a,
            flip,
            boards: vec![crate::learn::board(&a, Color::White)?],
        })
    }

    pub fn read_with(
        raw: Cells,
        old: Option<&Self>,
        forced: Option<bool>,
        learn: bool,
    ) -> Option<Self> {
        let mut a = raw;
        let flip = forced.unwrap_or_else(|| {
            let mut score = 0;
            for (i, &p) in raw.iter().enumerate() {
                if p != b'.' && p != b'*' {
                    score += (if p.is_ascii_uppercase() { 1 } else { -1 }) * (i as i32 / 8 * 2 - 7);
                }
            }
            // Material balance ceases to be orientation evidence in endings.
            if raw.iter().filter(|&&c| c != b'.' && c != b'*').count() <= 8 {
                old.is_some_and(|p| p.flip)
            } else {
                score < 0
            }
        });
        if learn && crate::learn::is_learn(&raw) {
            if let Some(prev) = old.filter(|p| p.is_learn()) {
                for orientation in [prev.flip, !prev.flip] {
                    if forced.is_some_and(|f| f != orientation) {
                        continue;
                    }
                    let mut candidate = raw;
                    if orientation {
                        candidate.reverse();
                    }
                    if prev.a == candidate {
                        return Some(Self {
                            flip: orientation,
                            ..prev.clone()
                        });
                    }
                    if let Some((mover, _, _)) = crate::learn::transition(&prev.a, &candidate) {
                        let next = crate::learn::board(
                            &candidate,
                            crate::learn::next_turn(&candidate, mover),
                        )?;
                        return Some(Self {
                            a: candidate,
                            flip: orientation,
                            boards: vec![next],
                        });
                    }
                }
            }
            // Learn boards are sparse and cannot be oriented by material.
            // Unless the previous Learn position proves the orientation, assume
            // the normal white-at-bottom view.
            let fallback = forced.unwrap_or(false);
            if fallback {
                a.reverse();
            }
            let boards = crate::learn::boards(&a);
            if boards.is_empty() {
                return None;
            }
            return Some(Self {
                a,
                flip: fallback,
                boards,
            });
        }
        if let Some(prev) = old {
            let mut view = raw;
            if prev.flip {
                view.reverse()
            }
            for orientation in [prev.flip, !prev.flip] {
                if forced.is_some_and(|f| f != orientation) {
                    continue;
                }
                let mut candidate = raw;
                if orientation {
                    candidate.reverse();
                }
                if prev.a == candidate {
                    return Some(Self {
                        flip: orientation,
                        ..prev.clone()
                    });
                }
                if let Some((_, _, next)) = prev.transition(&candidate) {
                    return Some(Self {
                        a: candidate,
                        flip: orientation,
                        boards: vec![next],
                    });
                }
            }
            if forced.is_none_or(|f| f == prev.flip) {
                if let Some(b) = follow(&prev.boards, &view).or_else(|| {
                    let [b] = prev.boards.as_slice() else {
                        return None;
                    };
                    let obs = view.map(|c| match c {
                        b'.' => 0,
                        b'A'..=b'Z' => 1,
                        _ => -1,
                    });
                    recover_gap(b, obs, false, 3)
                        .ok()
                        .flatten()
                        .filter(|next| cells(next) == view)
                }) {
                    return Some(Self {
                        a: view,
                        flip: prev.flip,
                        boards: vec![b],
                    });
                }
            }
        }
        if flip {
            a.reverse();
        }
        let start = Board::default();
        let mut boards = Vec::new();
        if a == cells(&start) {
            boards.push(start)
        } else if a.iter().filter(|&&p| p != b'.').count() == 32 {
            if let Some(b) = follow(&[start], &a) {
                boards.push(b)
            }
        }
        if boards.is_empty() {
            // A lone frame does not give the right to castle or take en passant.
            let fen = placement(&a);
            for turn in ["w", "b"] {
                if let Ok(b) = format!("{fen} {turn} - - 0 1").parse::<Board>() {
                    boards.push(b)
                }
            }
        }
        if boards.is_empty() {
            return None;
        }
        Some(Self { a, flip, boards })
    }
    /// Destinations and captures for the hovered piece. When previewing
    /// the opposite colour, a null move clears any en passant privilege.
    pub fn targets(&self, from: Square) -> (BitBoard, BitBoard) {
        let empty = (BitBoard::EMPTY, BitBoard::EMPTY);
        if self.is_learn() {
            let idx = (from as usize) ^ 56;
            let side = if self.a[idx].is_ascii_uppercase() {
                Color::White
            } else if self.a[idx].is_ascii_lowercase() {
                Color::Black
            } else {
                return empty;
            };
            let mut dest = BitBoard::EMPTY;
            let mut captures = BitBoard::EMPTY;
            for m in crate::learn::moves_for(&self.a, side, Some(idx)) {
                dest |= m.mv.to.bitboard();
                if m.capture {
                    captures |= m.mv.to.bitboard();
                }
            }
            return (dest, captures);
        }
        let b = &self.boards[0];
        let Some(side) = b.color_on(from) else {
            return empty;
        };
        let alternate;
        let board = if let Some(active) = self
            .boards
            .iter()
            .find(|board| board.side_to_move() == side)
        {
            active
        } else {
            let Some(other) = b.null_move() else {
                return empty;
            };
            alternate = other;
            &alternate
        };
        let mut dest = BitBoard::EMPTY;
        let mut captures = BitBoard::EMPTY;
        board.generate_moves_for(from.bitboard(), |moves| {
            for m in moves {
                // In cozy-chess castling points at the friendly rook.
                let to = if board.color_on(m.to) == Some(side) {
                    Square::new(
                        if m.to.file() > from.file() {
                            File::G
                        } else {
                            File::C
                        },
                        from.rank(),
                    )
                } else {
                    m.to
                };
                dest |= to.bitboard();
                if board.color_on(to) == Some(!side)
                    || (board.piece_on(from) == Some(Piece::Pawn) && from.file() != to.file())
                {
                    captures |= to.bitboard();
                }
            }
            false
        });
        (dest, captures)
    }
    pub fn threats(&self) -> BitBoard {
        if self.is_learn() {
            return BitBoard::EMPTY;
        }
        let b = &self.boards[0];
        let mut danger = BitBoard::EMPTY;
        for s in b.occupied() {
            danger |= attacked(b, s);
        }
        danger
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn resume_after_zero_one_or_two_plies() {
        for flip in [false, true] {
            let raw = |board: &Board| {
                let mut a = cells(board);
                if flip {
                    a.reverse();
                }
                a
            };
            let mut b: Board = "rnbqkb1r/ppp1pppp/5n2/3p4/3P4/5N1P/PPPNPPP1/R1BQKB1R b KQkq - 0 4"
                .parse()
                .unwrap();
            let saved = Position {
                flip,
                a: cells(&b),
                boards: vec![b.clone()],
            };
            for step in ["", "e7e6", "e2e3"] {
                if !step.is_empty() {
                    b.play(step.parse().unwrap());
                }
                let p = Position::read(raw(&b), Some(&saved), None).unwrap();
                assert_eq!(p.flip, flip);
                assert_eq!(p.boards, vec![b.clone()]);
                assert_eq!(p.threats().has(Square::H3), step.is_empty());
            }
        }
    }

    #[test]
    fn b_pawn_advances_toward_rank_four() {
        let b: Board = "8/4k3/2R5/2P5/5KP1/8/8/r7 w - - 0 1".parse().unwrap();
        let p = Position::read(cells(&b), None, None).unwrap();
        assert!(!p.flip);
        assert!(p.targets(Square::G4).0.has(Square::G5));
    }
    #[test]
    fn queen_on_d3() {
        let b: Board = "r1b1k2r/pp3ppp/3bpn2/3qN3/3P4/1PpQ4/P4PPP/R1B1KB1R w - - 0 1"
            .parse()
            .unwrap();
        let p = Position::read(cells(&b), None, None).unwrap();
        let (moves, takes) = p.targets(Square::D3);
        assert_eq!(moves.len(), 17);
        assert_eq!(takes, Square::H7.bitboard() | Square::C3.bitboard());
        assert!(!moves.has(Square::D4));
        assert_eq!(p.targets(Square::D2).0, BitBoard::EMPTY);
    }

    #[test]
    fn castle_pin_and_en_passant() {
        for (fen, from, want, skip) in [
            (
                "4k3/8/8/8/8/8/8/R3K2R w KQ - 0 1",
                Square::E1,
                Square::G1,
                Square::H1,
            ),
            (
                "k3r3/8/8/8/8/8/4R3/4K3 w - - 0 1",
                Square::E2,
                Square::E3,
                Square::F2,
            ),
            (
                "4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 2",
                Square::E5,
                Square::D6,
                Square::D5,
            ),
        ] {
            let b: Board = fen.parse().unwrap();
            let p = Position {
                a: cells(&b),
                flip: false,
                boards: vec![b],
            };
            let (moves, takes) = p.targets(from);
            assert!(moves.has(want) && !moves.has(skip));
            if from == Square::E5 {
                assert!(takes.has(want))
            }
        }
    }

    #[test]
    fn turn_and_flip() {
        let mut b = Board::default();
        for s in ["d2d4", "d7d6", "b1c3", "g8f6", "c1f4", "c8f5"] {
            b.play(s.parse().unwrap());
        }
        let mut raw = cells(&b);
        raw.reverse();
        let p = Position::read(raw, None, None).unwrap();
        assert!(p.flip);
        assert_eq!(p.boards.len(), 2);
        b.play("e2e4".parse().unwrap());
        let mut raw = cells(&b);
        raw.reverse();
        let q = Position::read(raw, Some(&p), None).unwrap();
        assert_eq!(q.boards.len(), 1);
        assert_eq!(q.boards[0].side_to_move(), Color::Black);
        assert!(q.threats().has(Square::E4));
    }
}
pub fn opening_name(a: &Cells) -> Option<&'static str> {
    use std::{collections::HashMap, sync::LazyLock};
    static BOOK: LazyLock<HashMap<&str, &str>> = LazyLock::new(|| {
        include_str!("openings.tsv")
            .lines()
            .filter_map(|line| line.split_once('\t'))
            .collect()
    });
    BOOK.get(placement(a).as_str()).copied()
}
pub fn attacked(b: &Board, s: Square) -> BitBoard {
    let Some(color) = b.color_on(s) else {
        return BitBoard::EMPTY;
    };
    let occ = b.occupied();
    let hits = match b.piece_on(s).unwrap() {
        Piece::Pawn => get_pawn_attacks(s, color),
        Piece::Knight => get_knight_moves(s),
        Piece::Bishop => get_bishop_moves(s, occ),
        Piece::Rook => get_rook_moves(s, occ),
        Piece::Queen => get_bishop_moves(s, occ) | get_rook_moves(s, occ),
        Piece::King => get_king_moves(s),
    };
    hits & b.colors(!color)
}
pub fn forks(b: &Board) -> Vec<(Move, BitBoard)> {
    let mut list = vec![];
    b.generate_moves(|moves| {
        for m in moves {
            let mut next = b.clone();
            next.play_unchecked(m);
            let targets = attacked(&next, m.to);
            if targets.len() >= 2 {
                list.push((m, targets))
            }
        }
        false
    });
    list
}
#[test]
fn forks_and_book() {
    let mut b = Board::default();
    for m in ["e2e4", "c7c5"] {
        b.play(m.parse().unwrap())
    }
    assert!(opening_name(&cells(&b)).unwrap().starts_with("B20"));
    let b: Board = "r3k2r/8/4N3/1N6/8/8/8/4K3 w - - 0 1".parse().unwrap();
    let lines = forks(&b);
    for m in ["b5c7", "e6c7"] {
        assert!(lines
            .iter()
            .any(|(mv, v)| mv.to_string() == m && v.has(Square::E8)));
    }
}
