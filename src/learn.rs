// Lichess Learn / antichess positions with missing kings and immobile stars.
use crate::{
    engine::Hint,
    position::{placement, Cells},
};
use cozy_chess::{Board, Color, Move, Piece, Square};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Off,
    Capture,
    Defense,
    Battle,
    Check,
    OutOfCheck,
    Mate,
    Setup,
    Castling,
    EnPassant,
    Stalemate,
    Value,
    CheckTwo,
}

mod exercises;
pub use exercises::Context;

impl Mode {
    pub fn exercise(self) -> Option<&'static str> {
        match self {
            Self::Setup => Some("Расстановка фигур"),
            Self::Castling => Some("Рокировка"),
            Self::EnPassant => Some("Взятие на проходе"),
            Self::Stalemate => Some("Пат"),
            Self::Value => Some("Ценность фигур"),
            Self::CheckTwo => Some("Шах в два хода"),
            _ => None,
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Mode::Off => "off",
            Mode::Capture => "capture",
            Mode::Defense => "defense",
            Mode::Battle => "battle",
            Mode::Check => "check",
            Mode::OutOfCheck => "outofcheck",
            Mode::Mate => "mate",
            Self::Setup => "setup",
            Self::Castling => "castling",
            Self::EnPassant => "enpassant",
            Self::Stalemate => "stalemate",
            Self::Value => "value",
            Self::CheckTwo => "checktwo",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Some(match key {
            "off" => Mode::Off,
            "capture" => Mode::Capture,
            "defense" => Mode::Defense,
            "battle" => Mode::Battle,
            "check" => Mode::Check,
            "outofcheck" => Mode::OutOfCheck,
            "mate" => Mode::Mate,
            "setup" => Self::Setup,
            "castling" => Self::Castling,
            "enpassant" => Self::EnPassant,
            "stalemate" => Self::Stalemate,
            "value" => Self::Value,
            "checktwo" => Self::CheckTwo,
            _ => return None,
        })
    }
}
fn piece(c: u8) -> Option<(Color, Piece)> {
    let white = c.is_ascii_uppercase();
    let role = match c.to_ascii_lowercase() {
        b'p' => Piece::Pawn,
        b'n' => Piece::Knight,
        b'b' => Piece::Bishop,
        b'r' => Piece::Rook,
        b'q' => Piece::Queen,
        b'k' => Piece::King,
        _ => return None,
    };
    Some((if white { Color::White } else { Color::Black }, role))
}

pub fn is_learn(a: &Cells) -> bool {
    let (mut wk, mut bk, mut pieces, mut stars) = (0, 0, 0, false);
    for &c in a {
        if c == b'.' {
            continue;
        }
        if c == b'*' {
            stars = true;
            continue;
        }
        if !b"PNBRQKpnbrqk".contains(&c) {
            return false;
        }
        pieces += 1;
        if c == b'K' {
            wk += 1;
        } else if c == b'k' {
            bk += 1;
        }
    }
    stars || (pieces > 0 && pieces <= 16 && (wk != 1 || bk != 1))
}

pub fn is_own(c: u8, side: Color) -> bool {
    piece(c).is_some_and(|(col, _)| col == side)
}

pub fn is_enemy(c: u8, side: Color) -> bool {
    piece(c).is_some_and(|(col, _)| col != side) || (c == b'*' && side == Color::White)
}

fn capturable(c: u8, side: Color) -> bool {
    is_enemy(c, side) && piece(c).is_none_or(|(_, role)| role != Piece::King)
}

fn has_king(a: &Cells, side: Color) -> bool {
    a.contains(&if side == Color::White { b'K' } else { b'k' })
}

fn find_king(a: &Cells, side: Color) -> Option<usize> {
    let king = if side == Color::White { b'K' } else { b'k' };
    a.iter().position(|&c| c == king)
}

fn clear_line(a: &Cells, from: usize, to: usize, di: i32, dj: i32) -> bool {
    let (mut i, mut j) = ((from / 8) as i32, (from % 8) as i32);
    loop {
        i += di;
        j += dj;
        if !(0..8).contains(&i) || !(0..8).contains(&j) {
            return false;
        }
        let sq = (i * 8 + j) as usize;
        if sq == to {
            return true;
        }
        if a[sq] != b'.' {
            return false;
        }
    }
}

fn attacked(a: &Cells, target: usize, by: Color) -> bool {
    let (ti, tj) = ((target / 8) as i32, (target % 8) as i32);
    for (sq, &c) in a.iter().enumerate() {
        let Some((color, role)) = piece(c) else {
            continue;
        };
        if color != by {
            continue;
        }
        let (si, sj) = ((sq / 8) as i32, (sq % 8) as i32);
        let (di, dj) = (ti - si, tj - sj);
        let hit = match role {
            Piece::Pawn => {
                let dir = if by == Color::White { -1 } else { 1 };
                di == dir && dj.abs() == 1
            }
            Piece::Knight => (di.abs() == 1 && dj.abs() == 2) || (di.abs() == 2 && dj.abs() == 1),
            Piece::King => di.abs() <= 1 && dj.abs() <= 1 && (di != 0 || dj != 0),
            Piece::Bishop => {
                di.abs() == dj.abs()
                    && di != 0
                    && clear_line(a, sq, target, di.signum(), dj.signum())
            }
            Piece::Rook => {
                (di == 0 || dj == 0)
                    && (di != 0 || dj != 0)
                    && clear_line(a, sq, target, di.signum(), dj.signum())
            }
            Piece::Queen => {
                let straight = (di == 0 || dj == 0) && (di != 0 || dj != 0);
                let diagonal = di.abs() == dj.abs() && di != 0;
                (straight || diagonal) && clear_line(a, sq, target, di.signum(), dj.signum())
            }
        };
        if hit {
            return true;
        }
    }
    false
}

pub fn in_check(a: &Cells, side: Color) -> bool {
    find_king(a, side).is_some_and(|king| attacked(a, king, !side))
}
#[derive(Clone, Debug)]
pub struct Generated {
    pub mv: Move,
    pub capture: bool,
    pub star: bool,
    pub next: Cells,
}

fn square(i: usize) -> Square {
    Square::index(i ^ 56)
}

fn push_move(
    a: &Cells,
    out: &mut Vec<Generated>,
    from: usize,
    to: usize,
    promotion: Option<Piece>,
    capture: bool,
    star: bool,
) {
    let mut next = *a;
    let moved = next[from].to_ascii_lowercase();
    let mut placed = match promotion {
        Some(Piece::Knight) => b'n',
        Some(Piece::Bishop) => b'b',
        Some(Piece::Rook) => b'r',
        Some(Piece::Queen) => b'q',
        _ => moved,
    };
    if next[from].is_ascii_uppercase() {
        placed = placed.to_ascii_uppercase();
    }
    next[from] = b'.';
    next[to] = placed;
    out.push(Generated {
        mv: Move {
            from: square(from),
            to: square(to),
            promotion,
        },
        capture,
        star,
        next,
    });
}

fn line_moves(a: &Cells, out: &mut Vec<Generated>, from: usize, side: Color) {
    let (i, j) = ((from / 8) as i32, (from % 8) as i32);
    let role = piece(a[from]).map(|v| v.1);
    let dirs: &[(i32, i32)] = match role {
        Some(Piece::Bishop) => &[(-1, -1), (-1, 1), (1, -1), (1, 1)],
        Some(Piece::Rook) => &[(-1, 0), (1, 0), (0, -1), (0, 1)],
        Some(Piece::Queen) => &[
            (-1, -1),
            (-1, 1),
            (1, -1),
            (1, 1),
            (-1, 0),
            (1, 0),
            (0, -1),
            (0, 1),
        ],
        _ => return,
    };
    for &(di, dj) in dirs {
        let (mut ni, mut nj) = (i + di, j + dj);
        while (0..8).contains(&ni) && (0..8).contains(&nj) {
            let to = (ni * 8 + nj) as usize;
            let c = a[to];
            if c == b'.' {
                push_move(a, out, from, to, None, false, false);
            } else {
                if capturable(c, side) {
                    push_move(a, out, from, to, None, true, c == b'*');
                }
                break;
            }
            ni += di;
            nj += dj;
        }
    }
}

fn promotions(row: usize, promo_row: usize) -> &'static [Option<Piece>] {
    if row == promo_row {
        &[
            Some(Piece::Queen),
            Some(Piece::Rook),
            Some(Piece::Bishop),
            Some(Piece::Knight),
        ]
    } else {
        &[None]
    }
}

fn moves_from(a: &Cells, side: Color, only: Option<usize>, out: &mut Vec<Generated>) {
    let start = out.len();
    for from in 0..64 {
        if only.is_some_and(|o| o != from) {
            continue;
        }
        let c = a[from];
        if !is_own(c, side) {
            continue;
        }
        let Some((_, role)) = piece(c) else {
            continue;
        };
        let (i, j) = ((from / 8) as i32, (from % 8) as i32);
        match role {
            Piece::Pawn => {
                let dir = if side == Color::White { -1 } else { 1 };
                let start_row = if side == Color::White { 6 } else { 1 };
                let promo_row = if side == Color::White { 0 } else { 7 };
                let ni = i + dir;
                if (0..8).contains(&ni) {
                    let to = (ni * 8 + j) as usize;
                    if a[to] == b'.' {
                        for &p in promotions(ni as usize, promo_row) {
                            push_move(a, out, from, to, p, false, false);
                        }
                        let ni2 = i + 2 * dir;
                        if i as usize == start_row && a[(ni2 * 8 + j) as usize] == b'.' {
                            let to2 = (ni2 * 8 + j) as usize;
                            push_move(a, out, from, to2, None, false, false);
                        }
                    }
                }
                for dj in [-1, 1] {
                    let (ni, nj) = (i + dir, j + dj);
                    if !(0..8).contains(&ni) || !(0..8).contains(&nj) {
                        continue;
                    }
                    let to = (ni * 8 + nj) as usize;
                    let target = a[to];
                    if capturable(target, side) {
                        for &p in promotions(ni as usize, promo_row) {
                            push_move(a, out, from, to, p, true, target == b'*');
                        }
                    }
                }
            }
            Piece::Knight => {
                for (di, dj) in [
                    (-2, -1),
                    (-2, 1),
                    (-1, -2),
                    (-1, 2),
                    (1, -2),
                    (1, 2),
                    (2, -1),
                    (2, 1),
                ] {
                    let (ni, nj) = (i + di, j + dj);
                    if !(0..8).contains(&ni) || !(0..8).contains(&nj) {
                        continue;
                    }
                    let to = (ni * 8 + nj) as usize;
                    let target = a[to];
                    if target == b'.' || capturable(target, side) {
                        push_move(a, out, from, to, None, target != b'.', target == b'*');
                    }
                }
            }
            Piece::King => {
                for di in -1..=1 {
                    for dj in -1..=1 {
                        if di == 0 && dj == 0 {
                            continue;
                        }
                        let (ni, nj) = (i + di, j + dj);
                        if !(0..8).contains(&ni) || !(0..8).contains(&nj) {
                            continue;
                        }
                        let to = (ni * 8 + nj) as usize;
                        let target = a[to];
                        if target == b'.' || capturable(target, side) {
                            push_move(a, out, from, to, None, target != b'.', target == b'*');
                        }
                    }
                }
            }
            Piece::Bishop | Piece::Rook | Piece::Queen => line_moves(a, out, from, side),
        }
    }
    if has_king(a, side) {
        let mut i = start;
        while i < out.len() {
            let legal = find_king(&out[i].next, side)
                .is_some_and(|king| !attacked(&out[i].next, king, !side));
            if legal {
                i += 1;
            } else {
                out.remove(i);
            }
        }
    }
}

pub fn moves_for(a: &Cells, side: Color, only: Option<usize>) -> Vec<Generated> {
    let mut out = Vec::new();
    if !is_learn(a) {
        return out;
    }
    moves_from(a, side, only, &mut out);
    if only.is_none() && out.iter().any(|m| m.capture) {
        out.retain(|m| m.capture);
    }
    out
}

pub fn moves(a: &Cells, side: Color) -> Vec<Generated> {
    moves_for(a, side, None)
}

#[cfg(test)]
pub fn moves_free(a: &Cells, side: Color, only: Option<usize>) -> Vec<Generated> {
    let mut out = Vec::new();
    if is_learn(a) {
        moves_from(a, side, only, &mut out);
    }
    out
}

pub fn transition(a: &Cells, target: &Cells) -> Option<(Color, Move, Generated)> {
    if !is_learn(a) || !is_learn(target) {
        return None;
    }
    // Capture puzzles interleave quiet moves with captures. Prefer mandatory
    // captures for normal Learn positions, then accept any legal piece move.
    for free in [false, true] {
        let mut found = None;
        for side in [Color::White, Color::Black] {
            let mut all = Vec::new();
            moves_from(a, side, None, &mut all);
            if !free && all.iter().any(|m| m.capture) {
                all.retain(|m| m.capture);
            }
            for m in all {
                if m.next == *target {
                    if found.is_some() {
                        return None;
                    }
                    found = Some((side, m.mv, m));
                }
            }
        }
        if found.is_some() {
            return found;
        }
    }
    None
}

pub fn board(a: &Cells, turn: Color) -> Option<Board> {
    let mut cells = *a;
    let (mut wk, mut bk) = (0, 0);
    for &c in cells.iter() {
        if c == b'K' {
            wk += 1
        } else if c == b'k' {
            bk += 1
        }
    }
    let add_king = |cells: &mut Cells, white: bool| {
        let mut slot = None;
        for i in 0..64 {
            let c = cells[i];
            if c == b'.' {
                slot = Some(i);
                break;
            }
        }
        if let Some(i) = slot {
            cells[i] = if white { b'K' } else { b'k' };
        }
    };
    if wk == 0 {
        add_king(&mut cells, true);
    }
    if bk == 0 {
        add_king(&mut cells, false);
    }
    // Synthetic display board only: extra kings are demoted, stars become
    // inert enemy pieces within the standard piece limit.
    if wk > 1 {
        let mut seen = false;
        for c in cells.iter_mut() {
            if *c == b'K' {
                if seen {
                    *c = b'Q';
                }
                seen = true;
            }
        }
    }
    if bk > 1 {
        let mut seen = false;
        for c in cells.iter_mut() {
            if *c == b'k' {
                if seen {
                    *c = b'q';
                }
                seen = true;
            }
        }
    }
    let mut black = cells.iter().filter(|&&c| c.is_ascii_lowercase()).count();
    let mut pawns = cells.iter().filter(|&&c| c == b'p').count();
    for c in cells.iter_mut() {
        if *c != b'*' {
            continue;
        }
        if black >= 16 {
            *c = b'.';
            continue;
        }
        *c = if pawns < 8 {
            pawns += 1;
            b'p'
        } else {
            b'n'
        };
        black += 1;
    }
    for white in [true, false] {
        let is_ours = |c: u8| {
            if white {
                c.is_ascii_uppercase()
            } else {
                c.is_ascii_lowercase()
            }
        };
        let king = if white { b'K' } else { b'k' };
        let mut total = cells.iter().filter(|&&c| is_ours(c)).count();
        for c in cells.iter_mut() {
            if total <= 16 {
                break;
            }
            if is_ours(*c) && *c != king {
                *c = b'.';
                total -= 1;
            }
        }
    }
    let fen = placement(&cells);
    let t = if turn == Color::White { "w" } else { "b" };
    format!("{fen} {t} - - 0 1")
        .parse::<Board>()
        .ok()
        .or_else(|| {
            let fallback = if turn == Color::White {
                "k7/8/8/8/8/8/8/K7 w - - 0 1"
            } else {
                "k7/8/8/8/8/8/8/K7 b - - 0 1"
            };
            fallback.parse().ok()
        })
}

pub fn next_turn(a: &Cells, mover: Color) -> Color {
    let enemy = !mover;
    if moves(a, enemy).is_empty() && !moves(a, mover).is_empty() {
        mover
    } else {
        enemy
    }
}

pub fn boards(a: &Cells) -> Vec<Board> {
    [Color::White, Color::Black]
        .into_iter()
        .filter(|&turn| !moves(a, turn).is_empty())
        .filter_map(|turn| board(a, turn))
        .collect()
}

fn value(c: u8) -> i32 {
    match c.to_ascii_lowercase() {
        b'p' => 1,
        b'n' | b'b' => 3,
        b'r' => 5,
        b'q' => 9,
        b'k' => 1,
        _ => 0,
    }
}

fn material(a: &Cells, side: Color) -> i32 {
    a.iter()
        .filter(|&&c| piece(c).is_some_and(|(col, _)| col == side))
        .map(|&c| value(c))
        .sum()
}

fn search(a: &Cells, side: Color, depth: i32, alpha: i32, beta: i32) -> i32 {
    let mut ms = moves(a, side);
    if depth == 0 || ms.is_empty() {
        return material(a, side) - material(a, !side);
    }
    let mut best = i32::MIN / 2;
    let mut alpha = alpha;
    ms.sort_by_key(|m| -i32::from(m.capture));
    for m in ms {
        let score = -search(&m.next, !side, depth - 1, -beta, -alpha);
        best = best.max(score);
        alpha = alpha.max(best);
        if alpha >= beta {
            break;
        }
    }
    best
}

fn star_distance(a: &Cells, side: Color) -> i32 {
    let stars: Vec<usize> = (0..64).filter(|&i| a[i] == b'*').collect();
    if stars.is_empty() {
        return 0;
    }
    let mut total = 0;
    let mut best = i32::MAX;
    for &s in &stars {
        let (si, sj) = ((s / 8) as i32, (s % 8) as i32);
        let mut nearest = i32::MAX;
        for i in 0..64 {
            if !is_own(a[i], side) {
                continue;
            }
            let (i0, j0) = ((i / 8) as i32, (i % 8) as i32);
            let role = a[i].to_ascii_lowercase();
            let d = if role == b'q' || role == b'r' {
                if i0 == si || j0 == sj {
                    1
                } else {
                    2
                }
            } else if role == b'b' {
                if (i0 - si).abs() == (j0 - sj).abs() {
                    1
                } else {
                    2
                }
            } else {
                (i0 - si).abs() + (j0 - sj).abs()
            };
            nearest = nearest.min(d);
        }
        if nearest != i32::MAX {
            total += nearest;
            best = best.min(nearest);
        }
    }
    total + best
}

fn star_rank(a: &Cells, side: Color, ms: Vec<Generated>) -> Vec<Generated> {
    let initial = a.iter().filter(|&&c| c == b'*').count() as i32;
    let mut scored: Vec<(i32, Generated)> = ms
        .into_iter()
        .map(|m| {
            let left = m.next.iter().filter(|&&c| c == b'*').count() as i32;
            let mut score = (initial - left) * 100000;
            if left > 0 && side == Color::White {
                let next_caps = moves(&m.next, Color::White)
                    .iter()
                    .filter(|n| n.star)
                    .count() as i32;
                score += next_caps * 500;
                score -= star_distance(&m.next, side) * 10;
            }
            if left == 0 {
                score += 10000;
            }
            (score, m)
        })
        .collect();
    scored.sort_by_key(|(s, _)| -s);
    scored.into_iter().map(|(_, m)| m).collect()
}

fn star_plan(a: &Cells, side: Color) -> Option<Vec<Move>> {
    use std::collections::{HashSet, VecDeque};
    if !a.contains(&b'*') || a.iter().any(|&c| is_own(c, !side)) {
        return None;
    }
    let mut nodes: Vec<(Cells, Option<usize>, Option<Move>)> = vec![(*a, None, None)];
    let mut seen: HashSet<Cells> = HashSet::new();
    seen.insert(*a);
    let mut queue: VecDeque<usize> = VecDeque::new();
    queue.push_back(0);
    while let Some(idx) = queue.pop_front() {
        let cells = nodes[idx].0;
        for m in moves(&cells, side) {
            if !seen.insert(m.next) {
                continue;
            }
            let next_idx = nodes.len();
            nodes.push((m.next, Some(idx), Some(m.mv)));
            if !m.next.contains(&b'*') {
                let mut plan = Vec::new();
                let mut cur = Some(next_idx);
                while let Some(i) = cur {
                    if let Some(mv) = nodes[i].2 {
                        plan.push(mv);
                    }
                    cur = nodes[i].1;
                }
                plan.reverse();
                return Some(plan);
            }
            if nodes.len() >= 500_000 {
                return None;
            }
            queue.push_back(next_idx);
        }
    }
    None
}

// A capture is safe when every opponent reply can be recaptured. Lichess
// Learn treats an unprotected capture as losing one of the player's pieces.
pub fn needs_defense(a: &Cells) -> bool {
    !safe_after(a, Color::White)
}

fn safe_after(a: &Cells, side: Color) -> bool {
    let mut replies = Vec::new();
    moves_from(a, !side, None, &mut replies);
    for capture in replies.into_iter().filter(|m| m.capture) {
        let mut recaptures = Vec::new();
        moves_from(&capture.next, side, None, &mut recaptures);
        if !recaptures
            .iter()
            .any(|m| m.capture && m.mv.to == capture.mv.to)
        {
            return false;
        }
    }
    true
}

// Learn puzzles count white moves with stationary targets. Breadth-first
// traversal makes the first solution shortest, including quiet setup moves.
fn shortest_plan(a: &Cells, mode: Mode) -> Option<Vec<Move>> {
    use std::collections::{HashSet, VecDeque};
    let side = Color::White;
    if matches!(mode, Mode::Capture | Mode::Battle) && !a.iter().any(|&c| is_enemy(c, side)) {
        return None;
    }
    let mut nodes: Vec<(Cells, Option<usize>, Option<Move>)> = vec![(*a, None, None)];
    let mut seen: HashSet<Cells> = HashSet::new();
    seen.insert(*a);
    let mut queue: VecDeque<usize> = VecDeque::new();
    queue.push_back(0);
    while let Some(idx) = queue.pop_front() {
        let cells = nodes[idx].0;
        let mut moves = Vec::new();
        moves_from(&cells, side, None, &mut moves);
        // Break ties at the root by rescuing an exposed piece first.
        if idx == 0 && mode == Mode::Defense {
            moves.sort_by_cached_key(|m| {
                let from = m.mv.from as usize ^ 56;
                let exposed = attacked(a, from, !side) && !attacked(a, from, side);
                (!exposed, value(a[from]))
            });
        }
        for m in moves {
            if !seen.insert(m.next) {
                continue;
            }
            if nodes.len() >= 200_000 {
                return None;
            }
            let next_idx = nodes.len();
            nodes.push((m.next, Some(idx), Some(m.mv)));
            let solved = match mode {
                Mode::Capture | Mode::Battle => !m.next.iter().any(|&c| is_enemy(c, side)),
                Mode::Defense => safe_after(&m.next, side),
                Mode::Check => {
                    // A check or setup move must not allow a legal capture.
                    // Even a defended sacrifice loses a piece in this exercise.
                    let mut replies = Vec::new();
                    moves_from(&m.next, !side, None, &mut replies);
                    if replies.iter().any(|reply| reply.capture) {
                        continue;
                    }
                    in_check(&m.next, !side)
                }
                Mode::Mate if in_check(&m.next, !side) => {
                    let mut replies = Vec::new();
                    moves_from(&m.next, !side, None, &mut replies);
                    // A non-mating check requires a black reply.
                    if !replies.is_empty() {
                        continue;
                    }
                    true
                }
                Mode::Mate => false,
                _ => unreachable!(),
            };
            if solved {
                let mut plan = Vec::new();
                let mut cur = Some(next_idx);
                while let Some(i) = cur {
                    if let Some(mv) = nodes[i].2 {
                        plan.push(mv);
                    }
                    cur = nodes[i].1;
                }
                plan.reverse();
                return Some(plan);
            }
            if mode != Mode::Battle || safe_after(&m.next, side) {
                queue.push_back(next_idx);
            }
        }
    }
    None
}
fn plan_hint(plan: Vec<Move>) -> Vec<Hint> {
    let Some(&mv) = plan.first() else {
        return Vec::new();
    };
    vec![Hint {
        side: Color::White,
        mv,
        scores: [None; 4],
        ranked: vec![mv],
        reply: None,
        score: None,
        gap_cp: None,
        depth: None,
        plan,
    }]
}

fn ranked_hint(mut moves: Vec<Move>) -> Vec<Hint> {
    let mut unique = Vec::new();
    for mv in moves.drain(..) {
        if !unique.contains(&mv) {
            unique.push(mv);
        }
    }
    unique.truncate(4);
    let Some(&mv) = unique.first() else {
        return Vec::new();
    };
    vec![Hint {
        side: Color::White,
        mv,
        scores: [None; 4],
        ranked: unique,
        reply: None,
        score: None,
        gap_cp: None,
        depth: None,
        plan: Vec::new(),
    }]
}

fn out_of_check_hints(a: &Cells) -> Vec<Hint> {
    let mut moves = Vec::new();
    moves_from(a, Color::White, None, &mut moves);
    moves.sort_by_key(|m| -i32::from(m.capture));
    ranked_hint(moves.into_iter().map(|m| m.mv).collect())
}

#[cfg(test)]
pub fn suggestions_mode(a: &Cells, boards: &[Board], mode: Mode) -> Vec<Hint> {
    suggestions_context(a, boards, mode, Context::default())
}

pub fn suggestions_context(a: &Cells, boards: &[Board], mode: Mode, context: Context) -> Vec<Hint> {
    if mode.exercise().is_some() {
        return exercises::plan(a, mode, context)
            .map(plan_hint)
            .unwrap_or_default();
    }
    let wk = has_king(a, Color::White);
    let bk = has_king(a, Color::Black);
    match mode {
        Mode::Off => return suggestions(a, boards),
        Mode::Capture | Mode::Battle if !bk => (),
        Mode::Defense if needs_defense(a) => (),
        Mode::Check | Mode::Mate if bk && !in_check(a, Color::Black) => (),
        Mode::OutOfCheck if wk && in_check(a, Color::White) => return out_of_check_hints(a),
        _ => return Vec::new(),
    }
    shortest_plan(a, mode).map(plan_hint).unwrap_or_default()
}

pub fn suggestions(a: &Cells, boards: &[Board]) -> Vec<Hint> {
    let mut sides: Vec<Color> = Vec::new();
    for b in boards {
        let side = b.side_to_move();
        if !sides.contains(&side) {
            sides.push(side)
        }
    }
    if sides.is_empty() {
        sides.push(Color::White);
    }
    let has_stars = a.contains(&b'*');
    let mut hints = Vec::new();
    for side in sides {
        if has_stars && side == Color::White && moves(a, Color::Black).is_empty() {
            if let Some(plan) = star_plan(a, side) {
                if let Some(&mv) = plan.first() {
                    hints.push(Hint {
                        side,
                        mv,
                        scores: [None; 4],
                        ranked: vec![mv],
                        reply: None,
                        score: None,
                        gap_cp: None,
                        depth: None,
                        plan,
                    });
                    continue;
                }
            }
        }
        let mut ms = moves(a, side);
        if ms.is_empty() {
            continue;
        }
        if has_stars {
            ms = star_rank(a, side, ms);
        } else {
            let depth = if ms.len() > 24 { 2 } else { 3 };
            let defend = side == Color::White && !safe_after(a, side);
            let mut scored: Vec<(i32, Generated)> = ms
                .into_iter()
                .map(|m| {
                    let mut score = -search(&m.next, !side, depth - 1, -i32::MAX, i32::MAX);
                    if defend && safe_after(&m.next, side) {
                        score += 1_000_000;
                    }
                    (score, m)
                })
                .collect();
            scored.sort_by_key(|(s, _)| -s);
            ms = scored.into_iter().map(|(_, m)| m).collect();
        }
        let mut moves: Vec<Move> = Vec::new();
        for m in &ms {
            if !moves.contains(&m.mv) {
                moves.push(m.mv)
            }
        }
        let Some(&mv) = moves.first() else { continue };
        moves.truncate(4);
        hints.push(Hint {
            side,
            mv,
            scores: [None; 4],
            ranked: moves,
            reply: None,
            score: None,
            gap_cp: None,
            depth: None,
            plan: Vec::new(),
        });
    }
    hints
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::position::Position;

    fn from_placement(s: &str) -> Cells {
        let mut a = [b'.'; 64];
        let mut i = 0;
        for row in s.split('/') {
            let mut n = 0usize;
            for c in row.bytes() {
                if c.is_ascii_digit() {
                    n = (c - b'0') as usize;
                } else {
                    i += n;
                    n = 0;
                    a[i] = c;
                    i += 1;
                }
            }
            i += n;
        }
        a
    }

    #[test]
    fn protection_position_has_legal_hints_both_orientations() {
        let canonical = from_placement("8/8/8/4bb2/8/8/P2P4/R2K4");
        for flip in [false, true] {
            let mut raw = canonical;
            if flip {
                raw.reverse();
            }
            let p = Position::read(raw, None, Some(flip)).unwrap();
            assert!(p.is_learn());
            assert_eq!(p.a, canonical);
            let hints = suggestions(&p.a, &p.boards);
            assert!(hints.iter().any(|h| h.side == Color::White));
            assert!(hints.iter().any(|h| h.side == Color::Black));
            for h in &hints {
                assert!(moves(&p.a, h.side).iter().any(|m| m.mv == h.mv));
            }
        }
    }

    #[test]
    fn sparse_learn_defaults_to_white_bottom_and_keeps_direction() {
        // Pawn lesson level with one white pawn above the centre. Material cannot
        // tell which side is at the bottom; a normal Learn view has White below.
        let raw = from_placement("*7/3*4/1*6/4*P3/2*5/8/8/8");
        let p = Position::read(raw, None, None).unwrap();
        assert!(p.is_learn());
        assert!(!p.flip);
        assert_eq!(p.a, raw);
        let hints = suggestions(&p.a, &p.boards);
        assert_eq!(hints.len(), 1);
        assert_eq!(hints[0].mv.to_string(), "f5f6");
        let mut after = p.a;
        after[3 * 8 + 5] = b'.';
        after[2 * 8 + 5] = b'P';
        let q = Position::read(after, Some(&p), None).unwrap();
        assert!(!q.flip);
        assert_eq!(q.a, after);
        assert_eq!(p.transition(&after).unwrap().1.to_string(), "f5f6");

        // Another Learn puzzle must not inherit a wrong orientation from the
        // previous sparse position; its pawns also advance toward the top.
        let epu = from_placement("8/8/8/1**1*3/3*2*1/P1PP3P/8/8");
        let r = Position::read(epu, Some(&q), None).unwrap();
        assert!(!r.flip);
        assert_eq!(r.a, epu);
        let hs = suggestions(&r.a, &r.boards);
        assert!(!hs.is_empty());
        let mvs = if hs[0].plan.is_empty() {
            vec![hs[0].mv]
        } else {
            hs[0].plan.clone()
        };
        for mv in mvs {
            let from = ((mv.from as usize) ^ 56) / 8;
            let to = ((mv.to as usize) ^ 56) / 8;
            assert!(to < from, "white pawn move must go up on screen: {mv}");
        }
    }

    #[test]
    fn stars_are_immobile_targets_and_captured() {
        let canonical = from_placement("8/5*2/8/8/3Q4/8/5*2/8");
        let mut raw = canonical;
        raw.reverse();
        let mut p = Position::read(raw, None, Some(true)).unwrap();
        assert!(p.is_learn());
        assert_eq!(p.a, canonical);
        assert_eq!(p.a.iter().filter(|&&c| c == b'*').count(), 2);
        let hints = suggestions(&p.a, &p.boards);
        assert_eq!(hints.len(), 1);
        assert_eq!(hints[0].side, Color::White);
        let played = hints[0].mv;
        assert!(moves(&p.a, Color::White)
            .iter()
            .any(|m| m.mv == played && m.star));
        assert!(moves(&p.a, Color::Black).is_empty());
        let mut after = p.a;
        let from = (played.from as usize) ^ 56;
        let to = (played.to as usize) ^ 56;
        after[from] = b'.';
        after[to] = b'Q';
        let q = Position::read(after, Some(&p), None).unwrap();
        assert_eq!(q.a, after);
        assert_eq!(p.transition(&after).unwrap().1, played);
        // Keep following hints until every star is captured.
        p = q;
        let mut ply = 1;
        while p.a.contains(&b'*') {
            let hs = suggestions(&p.a, &p.boards);
            assert_eq!(hs.len(), 1, "white must keep moving");
            let mv = hs[0].mv;
            let gen = moves(&p.a, Color::White);
            let found = gen.iter().find(|m| m.mv == mv).unwrap();
            assert!(found.star, "must capture a star while any remain");
            let from = (mv.from as usize) ^ 56;
            let to = (mv.to as usize) ^ 56;
            let mut next = p.a;
            next[from] = b'.';
            next[to] = b'Q';
            p = Position::read(next, Some(&p), None).unwrap();
            ply += 1;
            assert!(ply < 10, "star plan must terminate");
        }
        assert_eq!(ply, 2);
    }

    #[test]
    fn star_plan_is_shortest_and_collects_every_star() {
        let mut a = from_placement("5*2/8/8/8/3Q4/*6*/5*2/8");
        let plans = suggestions(&a, &boards(&a));
        assert_eq!(plans.len(), 1);
        let plan = &plans[0].plan;
        assert_eq!(plan.len(), 4, "four stars need four moves");
        let mut stars = a.iter().filter(|&&c| c == b'*').count();
        for &mv in plan {
            let before = stars;
            let gen = moves(&a, Color::White);
            let found = gen.iter().find(|m| m.mv == mv).expect("legal plan move");
            assert!(found.capture);
            assert!(found.star, "each move in this puzzle captures a star");
            a = found.next;
            stars = a.iter().filter(|&&c| c == b'*').count();
            assert_eq!(stars + 1, before);
        }
        assert_eq!(stars, 0);
        // A longer forced detour must still be planned optimally.
        let b = from_placement("7*/8/8/8/8/8/8/3Q4");
        let plan = &suggestions(&b, &boards(&b))[0].plan;
        assert_eq!(plan.len(), 2, "queen needs two moves to reach h8");
    }

    #[test]
    fn capture_plan_avoids_hanging_and_clears_all_pieces() {
        let a = from_placement("8/5b2/5p2/3n2p1/8/6Q1/8/8");
        for flip in [false, true] {
            let mut raw = a;
            if flip {
                raw.reverse();
            }
            let p = Position::read(raw, None, Some(flip)).unwrap();
            assert_eq!(p.a, a);
            let hints = suggestions_mode(&p.a, &p.boards, Mode::Battle);
            let fast = suggestions_mode(&p.a, &p.boards, Mode::Capture);
            assert!(fast[0].plan.len() < 7);
            assert_eq!(hints.len(), 1);
            let plan = &hints[0].plan;
            assert_eq!(plan.len(), 7);
            let mut current = a;
            for &mv in plan {
                let generated = moves_free(&current, Color::White, None);
                let m = generated
                    .into_iter()
                    .find(|m| m.mv == mv)
                    .expect("legal plan move");
                assert!(safe_after(&m.next, Color::White), "{mv} hangs a piece");
                current = m.next;
            }
            assert!(!current.iter().any(|&c| is_enemy(c, Color::White)));
            let first = hints[0].mv;
            let quiet = moves_free(&a, Color::White, None)
                .into_iter()
                .find(|m| m.mv == first)
                .unwrap();
            assert!(!quiet.capture);
            assert_eq!(transition(&a, &quiet.next).unwrap().1, first);
        }
        let hanging = moves_free(&a, Color::White, None)
            .into_iter()
            .find(|m| m.mv.to_string() == "g3g5")
            .unwrap();
        assert!(!safe_after(&hanging.next, Color::White));
        // A defended capture is safe, so combat levels still solve.
        let b = from_placement("2r5/8/3b4/2P5/8/1P6/2B5/8");
        let plan = &suggestions_mode(&b, &boards(&b), Mode::Battle)[0].plan;
        assert_eq!(plan.len(), 4);
    }

    #[test]
    fn protection_level_seven_shows_a_safe_defense() {
        let canonical = from_placement("rr6/3q4/4n3/4P1B1/7P/P7/1B1N1PP1/R5K1");
        assert!(needs_defense(&canonical));
        for flip in [false, true] {
            let mut raw = canonical;
            if flip {
                raw.reverse();
            }
            let p = Position::read(raw, None, Some(flip)).unwrap();
            let hints = suggestions(&p.a, &p.boards);
            let white = hints.iter().find(|h| h.side == Color::White).unwrap();
            let generated = moves_free(&p.a, Color::White, None);
            let defense = generated
                .iter()
                .find(|m| m.mv == white.mv)
                .expect("legal defense move");
            assert!(
                safe_after(&defense.next, Color::White),
                "white hint must defend all pieces"
            );
            assert!(hints.iter().any(|h| h.side == Color::Black));
        }
    }

    #[test]
    fn out_of_check_level_seven_only_shows_legal_evasion() {
        let canonical = from_placement("8/6b1/8/8/q4P2/2KN4/3P4/8");
        assert!(in_check(&canonical, Color::White));
        for flip in [false, true] {
            let mut raw = canonical;
            if flip {
                raw.reverse();
            }
            let p = Position::read(raw, None, Some(flip)).unwrap();
            let legal = moves(&p.a, Color::White);
            assert!(!legal.is_empty());
            let hints = suggestions(&p.a, &p.boards);
            let white = hints.iter().find(|h| h.side == Color::White).unwrap();
            assert!(in_check(&p.a, Color::White));
            assert!(legal.iter().all(|m| {
                find_king(&m.next, Color::White)
                    .is_some_and(|k| !attacked(&m.next, k, Color::Black))
            }));
            assert!(legal.iter().any(|m| m.mv == white.mv));
            assert_eq!(white.mv.to_string(), "d3e5");
        }
    }

    #[test]
    fn defense_without_kings_protects_the_rook_and_knight() {
        let a = from_placement("8/3q4/8/1N3R2/8/2PB4/8/8");
        for flip in [false, true] {
            let mut raw = a;
            if flip {
                raw.reverse();
            }
            let p = Position::read_with(raw, None, Some(flip), true).unwrap();
            assert_eq!(p.a, a);
            let hints = suggestions_mode(&p.a, &p.boards, Mode::Defense);
            assert_eq!(hints.len(), 1);
            let hint = &hints[0];
            assert_eq!(hint.plan, [hint.mv]);
            assert_eq!(hint.mv.to_string(), "d3e4");
            let defense = moves_free(&a, Color::White, None)
                .into_iter()
                .find(|m| m.mv == hint.mv)
                .unwrap();
            assert!(!needs_defense(&defense.next));
        }
    }

    #[test]
    fn check_does_not_sacrifice_the_rook() {
        let a = from_placement("4k3/8/2b5/8/8/8/8/R7");
        for flip in [false, true] {
            let mut raw = a;
            if flip {
                raw.reverse();
            }
            let p = Position::read_with(raw, None, Some(flip), true).unwrap();
            let hints = suggestions_mode(&p.a, &p.boards, Mode::Check);
            assert_eq!(hints.len(), 1);
            assert_eq!(hints[0].plan, ["a1e1".parse::<Move>().unwrap()]);
        }
    }

    #[test]
    fn check_uses_safe_setup_if_both_immediate_checks_lose_the_rook() {
        // Kxa8 and Bxb1 refute the two immediate checks.
        let mut a = from_placement("1k6/8/8/8/8/8/2b5/R7");
        let plan = shortest_plan(&a, Mode::Check).unwrap();
        assert!(plan.len() > 1);
        for mv in plan {
            assert!(!in_check(&a, Color::Black));
            a = moves_free(&a, Color::White, None)
                .into_iter()
                .find(|m| m.mv == mv)
                .unwrap()
                .next;
            assert!(!moves_free(&a, Color::Black, None).iter().any(|m| m.capture));
        }
        assert!(in_check(&a, Color::Black));
    }

    #[test]
    fn additional_lessons_in_both_orientations() {
        use Mode::*;
        for (mode, fen, expected) in [
            (CheckTwo, "2k5/2pb4/8/2R5/8/8/8/8", "c5a5 a5a8"),
            (Value, "8/8/2qrbnp1/3P4/8/8/8/8", "d5c6"),
            (Value, "8/8/4b3/1p6/6r1/8/4Q3/8", "e2e6"),
            (
                EnPassant,
                "rnbqkbnr/ppp1pppp/8/2Pp4/8/8/PP1PPPPP/RNBQKBNR",
                "c5d6",
            ),
            (Setup, "rn4nr/8/8/8/8/8/2NN4/R*4*R", ""),
            (
                Castling,
                "rnbqkbnr/pppppppp/8/8/3P4/1PN1PN2/PBPQBPPP/R3K1R1",
                "e1c1",
            ),
            (
                Castling,
                "rn1qkbnr/ppp1pppp/3p4/8/2b5/4PN2/PPPP1PPP/RNBQK2R",
                "d2d3 e1g1",
            ),
            (
                Castling,
                "rnbqkbnr/pppppppp/8/8/2B5/4PN2/PPPP1PPP/RNBQK2R",
                "e1g1",
            ),
            (
                Castling,
                "rnbqkbnr/pppppppp/8/8/4P3/1PN5/PBPPQPPP/R3KBNR",
                "e1c1",
            ),
            (Stalemate, "k7/8/8/6B1/8/1R6/8/8", "g5e3"),
            (Stalemate, "8/7p/4N2k/8/8/3N4/8/1K6", "d3f4"),
        ] {
            assert_eq!(Mode::from_key(mode.key()), Some(mode));
            for flip in [false, true] {
                let mut raw = from_placement(fen);
                if flip {
                    raw.reverse();
                }
                let p = Position::read_mode(raw, None, Some(flip), mode).unwrap();
                let mut ctx = Context::default();
                if mode == EnPassant {
                    assert!(suggestions_mode(&p.a, &p.boards, mode).is_empty());
                    let mut before = p.clone();
                    before.a[11] = b'p';
                    before.a[27] = b'.';
                    let im = crate::vision::Image {
                        w: 0,
                        h: 0,
                        pixels: vec![],
                    };
                    ctx = Context::observe(mode, &p, Some(&before), &im, Default::default());
                }
                let hints = suggestions_context(&p.a, &p.boards, mode, ctx);
                assert_eq!(hints.len(), 1, "{mode:?}");
                let plan = &hints[0].plan;
                if mode == Setup {
                    assert_eq!(plan.len(), 4);
                    let mut a = p.a.map(|c| if c == b'*' { b'.' } else { c });
                    for &mv in plan {
                        let mut ms = Vec::new();
                        moves_from(&a, Color::White, None, &mut ms);
                        a = ms.into_iter().find(|m| m.mv == mv).unwrap().next;
                    }
                    assert_eq!(&a[56..], b"RN....NR");
                } else {
                    assert_eq!(
                        plan.iter()
                            .map(ToString::to_string)
                            .collect::<Vec<_>>()
                            .join(" "),
                        expected
                    );
                }
            }
        }
    }

    #[test]
    fn en_passant_tracks_four_replies_with_a_selected_pawn() {
        use crate::vision::{Image, Rect};
        let r = Rect { x: 0, y: 0, n: 320 };
        for flip in [false, true] {
            let mode = Mode::EnPassant;
            let mut a = from_placement("rnbqkbnr/pppppppp/8/2PPP2P/8/8/PP1P1PP1/RNBQKBNR");
            let mut old = None;
            let mut selected = None;
            for (file, expected) in [(1, "c5b6"), (5, "e5f6"), (2, "d5c6"), (6, "h5g6")] {
                a[8 + file] = b'.';
                a[24 + file] = b'p';
                let mut raw = a;
                if flip {
                    raw.reverse();
                }
                let p = Position::read_mode(raw, old.as_ref(), Some(flip), mode).unwrap();
                // The opponent responds before the intermediate frame settles.
                let mut im = Image {
                    w: r.n,
                    h: r.n,
                    pixels: vec![0; 320 * 320],
                };
                for y in 0..320 {
                    for x in 0..320 {
                        let j = y / 40 * 8 + x / 40;
                        im.pixels[y * 320 + x] = if Some(j) == selected {
                            0x656e3c
                        } else if j == 8 + file || j == 24 + file {
                            0xcdd26a
                        } else if (x / 40 + y / 40) % 2 == 0 {
                            0xf0d9b5
                        } else {
                            0xb58863
                        };
                    }
                }
                if flip {
                    im.pixels.reverse();
                }
                let ctx = Context::observe(mode, &p, old.as_ref(), &im, r);
                let hints = suggestions_context(&p.a, &p.boards, mode, ctx);
                assert_eq!(hints.len(), 1);
                let mv = hints[0].mv;
                assert_eq!(mv.to_string(), expected);
                a[mv.from as usize ^ 56] = b'.';
                a[24 + file] = b'.';
                a[16 + file] = b'P';
                selected = Some(16 + file);
                old = Some(p);
            }
        }
    }

    #[test]
    fn special_moves_cannot_expose_the_king() {
        let a = from_placement("rn1qkbnr/ppp1pppp/3p4/8/2b5/4PN2/PPPP1PPP/RNBQK2R");
        let p = exercises::plan(&a, Mode::Castling, Context::default()).unwrap();
        assert_eq!(p.len(), 2);
        assert_eq!(p[1].to_string(), "e1g1");
        let a = from_placement("k7/8/8/r1Pp3K/8/8/8/8");
        assert!(exercises::plan(
            &a,
            Mode::EnPassant,
            Context {
                double_step: Some(27),
                ..Default::default()
            }
        )
        .is_none());
        let a = from_placement("4k3/8/8/2Pp2pP/8/8/8/4K3");
        let p = exercises::plan(
            &a,
            Mode::EnPassant,
            Context {
                double_step: Some(30),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(p[0].to_string(), "h5g6");
    }

    #[test]
    fn training_goals_in_both_orientations() {
        assert_eq!(Mode::default(), Mode::Off);
        for (fen, mode, distance) in [
            ("7*/8/8/8/8/8/8/3Q4", Mode::Capture, 2),
            ("rr6/3q4/4n3/4P1B1/7P/P7/1B1N1PP1/R5K1", Mode::Defense, 1),
            ("8/6b1/8/8/q4P2/2KN4/3P4/8", Mode::OutOfCheck, 1),
            ("7k/8/8/8/8/8/8/R7", Mode::Check, 1),
            ("7k/8/6Q1/8/8/8/8/6R1", Mode::Mate, 1),
            ("7k/8/8/8/8/8/8/RR6", Mode::Mate, 2),
        ] {
            assert_eq!(Mode::from_key(mode.key()), Some(mode));
            let a = from_placement(fen);
            for flip in [false, true] {
                let mut raw = a;
                if flip {
                    raw.reverse();
                }
                let p = Position::read_with(raw, None, Some(flip), true).unwrap();
                assert_eq!(p.a, a);
                let hints = suggestions_mode(&p.a, &p.boards, mode);
                let h = &hints[0];
                assert_eq!(h.plan.len().max(1), distance, "{mode:?}");
                let mut current = a;
                for &mv in if h.plan.is_empty() {
                    std::slice::from_ref(&h.mv)
                } else {
                    &h.plan[..]
                } {
                    current = moves_free(&current, Color::White, None)
                        .into_iter()
                        .find(|m| m.mv == mv)
                        .unwrap()
                        .next;
                }
                match mode {
                    Mode::Capture => assert!(!current.contains(&b'*')),
                    Mode::Defense => assert!(!needs_defense(&current)),
                    Mode::OutOfCheck => assert!(!in_check(&current, Color::White)),
                    Mode::Check | Mode::Mate => {
                        assert!(in_check(&current, Color::Black));
                        if mode == Mode::Mate {
                            assert!(moves_free(&current, Color::Black, None).is_empty());
                        }
                    }
                    _ => unreachable!(),
                }
            }
        }
    }

    #[test]
    fn malformed_learn_cells_are_rejected() {
        let mut a = [b'.'; 64];
        a[0] = b'?';
        assert!(!is_learn(&a));
        assert!(Position::read(a, None, None).is_none());
        a[0] = b'*';
        a[1] = b'?';
        assert!(!is_learn(&a));
        // A dense board with missing kings is a recognition failure, not Learn.
        let mut dense = from_placement("rnbq1bnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQ1BNR");
        dense[4] = b'.';
        assert!(!is_learn(&dense));
    }
}
