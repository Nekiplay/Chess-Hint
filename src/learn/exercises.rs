use super::*;
use crate::{
    position::Position,
    vision::{Image, Rect},
};
use std::collections::{HashSet, VecDeque};

#[derive(Default, Clone, Copy)]
pub struct Context {
    pub(super) double_step: Option<usize>,
    pub(super) king_side: Option<bool>,
}

impl Context {
    pub fn keep_direction(&mut self, old: &Position, current: &Position, hints: &[Hint]) {
        if self.king_side.is_some() {
            return;
        }
        let Some(hint) = hints.first() else {
            return;
        };
        if generated(&old.a, Color::White)
            .iter()
            .any(|m| m.mv == hint.mv && m.next == current.a)
        {
            self.king_side = hint.plan.last().and_then(|mv| match mv.to {
                Square::G1 => Some(true),
                Square::C1 => Some(false),
                _ => None,
            });
        }
    }

    pub fn observe(mode: Mode, p: &Position, old: Option<&Position>, im: &Image, r: Rect) -> Self {
        let mut ctx = Self::default();
        if mode == Mode::EnPassant {
            ctx.double_step = (8..16)
                .find(|&i| {
                    let mut before = p.a;
                    before[i] = b'p';
                    before[i + 16] = b'.';
                    p.a[i] == b'.'
                        && p.a[i + 8] == b'.'
                        && p.a[i + 16] == b'p'
                        && old.is_some_and(|prev| prev.a == before)
                })
                .map(|i| i + 16)
                .or_else(|| {
                    let (from, to) = im.pawn_step(r, &p.a, p.flip)?;
                    (from / 8 == 1 && to == from + 16).then_some(to)
                });
        }
        // The two lessons starting with the same array use opposite green arrows.
        if mode == Mode::Castling && im.valid(r) {
            let green = |file: i32| {
                let mut hits = 0u32;
                for u in 2..18 {
                    for v in 8..12 {
                        let x = file * 20 + u;
                        let y = 140 + v;
                        let (x, y) = if p.flip { (159 - x, 159 - y) } else { (x, y) };
                        let [b, g, red, _] = im
                            .at(r.x + x * r.n / 160, r.y + y * r.n / 160)
                            .to_le_bytes();
                        if g.saturating_add(15) > red && g.saturating_sub(b) > 30 {
                            hits += 1;
                        }
                    }
                }
                hits
            };
            let (left, right) = (green(3), green(5));
            if left.abs_diff(right) > 8 && p.a[if right > left { 63 } else { 56 }] == b'R' {
                ctx.king_side = Some(right > left);
            }
        }
        ctx
    }
}

fn generated(a: &Cells, side: Color) -> Vec<Generated> {
    let mut list = Vec::new();
    moves_from(a, side, None, &mut list);
    list
}

fn en_passant(a: &Cells, pawn: usize) -> Option<Move> {
    if !(24..32).contains(&pawn) || a[pawn] != b'p' || a[pawn - 8] != b'.' || a[pawn - 16] != b'.' {
        return None;
    }
    for from in [pawn - 1, pawn + 1] {
        if from / 8 != 3 || a[from] != b'P' {
            continue;
        }
        let mut next = *a;
        next[from] = b'.';
        next[pawn] = b'.';
        next[pawn - 8] = b'P';
        if !in_check(&next, Color::White) {
            return Some(Move {
                from: square(from),
                to: square(pawn - 8),
                promotion: None,
            });
        }
    }
    None
}

fn castle(a: &Cells, king_side: bool) -> Option<Move> {
    let (rook, transit, to) = if king_side {
        (63, 61, 62)
    } else {
        (56, 59, 58)
    };
    if a[60] != b'K'
        || a[rook] != b'R'
        || a[transit] != b'.'
        || a[to] != b'.'
        || (!king_side && a[57] != b'.')
        || in_check(a, Color::White)
    {
        return None;
    }
    let mut next = *a;
    next[60] = b'.';
    next[transit] = b'K';
    if in_check(&next, Color::White) {
        return None;
    }
    next[transit] = b'R';
    next[rook] = b'.';
    next[to] = b'K';
    (!in_check(&next, Color::White)).then_some(Move {
        from: square(60),
        to: square(to),
        promotion: None,
    })
}

pub(super) fn plan(a: &Cells, mode: Mode, ctx: Context) -> Option<Vec<Move>> {
    use Color::{Black, White};
    let mut start = *a;
    let home = b"RNBQKBNR";
    match mode {
        Mode::EnPassant => return Some(vec![en_passant(a, ctx.double_step?)?]),
        Mode::Value => {
            let best = generated(a, White)
                .into_iter()
                .filter(|m| m.capture && !m.star)
                .max_by_key(|m| {
                    let gain = value(a[m.mv.to as usize ^ 56]);
                    let cost = if generated(&m.next, Black).iter().any(|r| r.mv.to == m.mv.to) {
                        value(a[m.mv.from as usize ^ 56])
                    } else {
                        0
                    };
                    (gain - cost, gain)
                })?;
            return Some(vec![best.mv]);
        }
        Mode::Stalemate if has_king(a, Black) => {
            let m = generated(a, White)
                .into_iter()
                .find(|m| !in_check(&m.next, Black) && generated(&m.next, Black).is_empty())?;
            return Some(vec![m.mv]);
        }
        Mode::Setup => {
            for c in &mut start {
                if *c == b'*' {
                    *c = b'.';
                }
            }
            if start == crate::position::cells(&Board::default()) {
                // Introductory and final setup screens accept a pawn move.
                return Some(vec!["e2e4".parse().ok()?]);
            }
            if &start[56..] == home || !start.iter().any(u8::is_ascii_uppercase) {
                return None;
            }
        }
        Mode::Castling if a[60] == b'K' && (a[56] == b'R' || a[63] == b'R') => (),
        Mode::CheckTwo if has_king(a, Black) && !in_check(a, Black) => (),
        _ => return None,
    }
    let placed = |cells: &Cells| {
        cells
            .iter()
            .enumerate()
            .all(|(i, &c)| !c.is_ascii_uppercase() || c == b'P' || (i >= 56 && home[i - 56] == c))
    };
    if mode == Mode::Setup && placed(&start) {
        return None;
    }
    let mut queue = VecDeque::from([(start, Vec::<Move>::new())]);
    let mut seen = HashSet::from([start]);
    while let Some((cells, path)) = queue.pop_front() {
        if mode == Mode::Castling {
            for side in [true, false] {
                if ctx.king_side.is_some_and(|s| s != side) {
                    continue;
                }
                if let Some(mv) = castle(&cells, side) {
                    let mut result = path;
                    result.push(mv);
                    return Some(result);
                }
            }
        }
        for m in generated(&cells, White) {
            let from = m.mv.from as usize ^ 56;
            match mode {
                Mode::Setup
                    if m.capture
                        || cells[from] == b'P'
                        || (from >= 56 && home[from - 56] == cells[from]) =>
                {
                    continue
                }
                Mode::Castling if matches!(from, 56 | 60 | 63) || in_check(&m.next, Black) => {
                    continue
                }
                _ => (),
            }
            if !seen.insert(m.next) {
                continue;
            }
            if seen.len() > 200_000 {
                return None;
            }
            let mut next = path.clone();
            next.push(m.mv);
            match mode {
                Mode::Setup if placed(&m.next) => return Some(next),
                Mode::CheckTwo => {
                    if generated(&m.next, Black).iter().any(|r| r.capture) {
                        continue;
                    }
                    if in_check(&m.next, Black) {
                        return Some(next);
                    }
                    if next.len() == 2 {
                        continue;
                    }
                }
                _ => (),
            }
            queue.push_back((m.next, next));
        }
    }
    None
}
