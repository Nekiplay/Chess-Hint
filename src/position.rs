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
    pub fn read(raw: Cells, old: Option<&Self>, forced: Option<bool>) -> Option<Self> {
        let mut a = raw;
        let mut flip = forced.unwrap_or_else(|| {
            let mut score = 0;
            for (i, &p) in raw.iter().enumerate() {
                if p != b'.' {
                    score += (if p.is_ascii_uppercase() { 1 } else { -1 }) * (i as i32 / 8 * 2 - 7);
                }
            }
            score < 0
        });
        if let Some(prev) = old {
            let mut view = raw;
            if prev.flip {
                view.reverse()
            }
            if prev.a == view && forced.is_none_or(|f| f == prev.flip) {
                return Some(prev.clone());
            }
            if forced.is_none_or(|f| f == prev.flip) {
                if let Some(b) = follow(&prev.boards, &view) {
                    return Some(Self {
                        a: view,
                        flip: prev.flip,
                        boards: vec![b],
                    });
                }
                if view.iter().rev().eq(prev.a.iter()) {
                    flip = !prev.flip;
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
    pub fn threats(&self) -> BitBoard {
        let b = &self.boards[0];
        let occ = b.occupied();
        let mut danger = BitBoard::EMPTY;
        for s in occ {
            let color = b.color_on(s).unwrap();
            let hit = match b.piece_on(s).unwrap() {
                Piece::Pawn => get_pawn_attacks(s, color),
                Piece::Knight => get_knight_moves(s),
                Piece::Bishop => get_bishop_moves(s, occ),
                Piece::Rook => get_rook_moves(s, occ),
                Piece::Queen => get_bishop_moves(s, occ) | get_rook_moves(s, occ),
                Piece::King => get_king_moves(s),
            };
            danger |= hit & b.colors(!color);
        }
        danger
    }
}
#[cfg(test)]
mod tests {
    use super::*;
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
