// Camera profiles measured at the outer edges of the playing surface.
use crate::{
    position::{cells, Cells, Position},
    vision::{Image, Rect},
};
use cozy_chess::Board;
#[path = "photo.rs"]
mod photo;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Slate,
    Marble,
    Wood,
    Coach,
    CoachWide,
    Mono,
    Low,
    Top,
    Front,
    Side,
    Diagonal,
    Lichess,
    Photo(photo::Camera),
}
use Style::*;
impl Style {
    fn params(self) -> (f32, f32) {
        match self {
            Photo(cam) => (1., cam.height()),
            Slate => (0.785, 0.758),
            Marble => (0.71, 0.654),
            Wood => (0.908, 0.843),
            Coach => (1., 1.),
            CoachWide => (1., 0.712),
            Mono => (1., 1.),
            Low => (0.49, 0.207),
            Top => (1., 1.),
            Front => (0.53, 0.611),
            Side => (0.472, 0.53),
            Diagonal => (1., 0.828),
            Lichess => (1., 1.),
        }
    }
    pub fn height(self, n: i32) -> i32 {
        (n as f32 * self.params().1).round() as i32
    }
    pub fn point(self, n: i32, u: f32, v: f32) -> (i32, i32) {
        if let Photo(cam) = self {
            return cam.point(n, u, v);
        }
        if self == Diagonal {
            let k = n as f32 / (1. - 0.18834 * u - 0.27298 * v);
            return (
                ((0.32306 * u - 0.488604 * v + 0.488604) * k).round() as i32,
                ((0.20349 * u + 0.24234 * v) * k).round() as i32,
            );
        }
        let (u, v) = if self == Side { (v, 1. - u) } else { (u, v) };
        let (a, h) = self.params();
        let z = a / (1. - v * (1. - a));
        let w = n as f32;
        (
            ((0.5 + (u - 0.5) * z) * w).round() as i32,
            (w * h * v * z).round() as i32,
        )
    }
    pub fn square(self, r: Rect, x: i32, y: i32, flip: bool) -> Option<cozy_chess::Square> {
        let (a, h) = self.params();
        let t = (y - r.y) as f32 / (r.n as f32 * h);
        let z = a + t * (1. - a);
        let u = 0.5 + ((x - r.x) as f32 / r.n as f32 - 0.5) / z;
        let v = t / z;
        let (u, v) = match self {
            Photo(cam) => {
                let [a, b, c, d, e, f, g, h] = cam.matrix();
                let px = (x - r.x) as f32 / r.n as f32;
                let py = (y - r.y) as f32 / r.n as f32;
                let (a, b, d, e) = (a - px * g, b - px * h, d - py * g, e - py * h);
                let det = a * e - b * d;
                (
                    ((px - c) * e - (py - f) * b) / det,
                    ((py - f) * a - (px - c) * d) / det,
                )
            }
            Side => (1. - v, u),
            Diagonal => {
                let x = (x - r.x) as f32 / r.n as f32;
                let y = (y - r.y) as f32 / r.n as f32;
                let z = 1.028 - 0.057305 * x + 1.042416 * y;
                (
                    (1.40181 * x + 2.05479 * y - 0.68493) / z,
                    (-1.1771 * x + 2.40101 * y + 0.57513) / z,
                )
            }
            _ => (u, v),
        };
        if !(0.0..1.).contains(&u) || !(0.0..1.).contains(&v) {
            return None;
        }
        Some(cozy_chess::Square::index(
            ((v * 8.) as usize * 8 + (u * 8.) as usize) ^ if flip { 7 } else { 56 },
        ))
    }
    // Tile colour at the margins, away from the piece bases.
    fn tile(self, p: u32) -> i8 {
        let [b, g, r, _] = p.to_le_bytes().map(i32::from);
        match self {
            Slate if (76..140).contains(&r) && (5..35).contains(&(b - r)) && (g - r).abs() < 16 => {
                -1
            }
            Slate if r > 196 && (-1..32).contains(&(r - b)) && (g - b).abs() < 22 => 1,
            Marble if (136..205).contains(&g) && g >= r + 2 && (g - b).abs() < 19 => -1,
            Marble if g > 210 && g - b > 10 && g >= r - 4 => 1,
            Wood if r > 205 && r - g > 32 && g - b > 30 => 1,
            Wood if (101..204).contains(&r) && r - g > 38 && g - b > 19 => -1,
            Lichess if r > 226 && (15..=35).contains(&(r - g)) && (25..=50).contains(&(g - b)) => 1,
            Lichess
                if (158..=202).contains(&r)
                    && (36..=58).contains(&(r - g))
                    && (24..=48).contains(&(g - b)) =>
            {
                -1
            }
            Coach | CoachWide
                if r > 205 && g > 205 && b > 175 && b < r - 12 && (r - g).abs() < 20 =>
            {
                1
            }
            Coach | CoachWide if g > r + 15 && g > b + 30 && (100..180).contains(&g) => -1,
            Top if g >= 205 && b >= 190 => 1,
            Top if g < 190 && r > g + 5 && r - b < 72 => -1,
            Front | Side | Diagonal if g >= 209 && b >= 172 && g >= b => 1,
            Front | Side | Diagonal if g < 204 && r >= g + 5 && r - b < 93 && g >= b => -1,
            Low if g >= 209 && b >= 172 => 1,
            Low if g < 204 && r >= g + 5 && r - b < 93 => -1,
            Mono if r.max(g).max(b) < 20 => -1,
            Mono if r.min(g).min(b) > 246 => 1,
            _ => 0,
        }
    }
    fn piece(self, p: u32) -> i8 {
        let [b, g, r, _] = p.to_le_bytes().map(i32::from);
        match self {
            Slate if r < 73 && g < 73 && b < 77 => -1,
            Slate if r - b > 21 && r > 110 => 1,
            Marble if g < 103 && b < 108 && r < 140 => -1,
            Marble if r - b > 18 && r > 110 && r > g + 3 => 1,
            Wood if r < 125 && g < 88 && r - g < 44 => -1,
            Wood if r > 187 && g > 153 && r - g < 42 && b > 134 => 1,
            Coach | CoachWide if r.min(g).min(b) > 220 => 1,
            Coach | CoachWide if r.max(g).max(b) < 105 => -1,
            Low | Top | Front | Side | Diagonal if r < 73 && g < 74 && b < 85 && r - b < 20 => -1,
            Low | Top | Front | Side | Diagonal
                if r - b > 33 && g - b > 11 && r - g < 69 && r > 83 && b < 216 =>
            {
                1
            }
            Mono if (30..133).contains(&g) => -1,
            Mono if (151..245).contains(&g) => 1,
            _ => 0,
        }
    }
    pub fn visible(self, im: &Image, r: Rect) -> bool {
        self.score(im, r) >= 124
    }
    // A rescan may find a slightly shifted grid or a different projection.
    // Keep a confirmed fit unless the replacement has stronger evidence.
    pub fn retain(
        self,
        im: &Image,
        old: Rect,
        new: Rect,
        style: Option<Style>,
        stale: bool,
    ) -> bool {
        let prior = self.score(im, old);
        if prior < 142 {
            return false;
        }
        let Some(next) = style else {
            return !stale || prior >= 175;
        };
        let tolerance = (old.n / 75).max(3) as u32;
        let small = old.x.abs_diff(new.x) <= tolerance
            && old.y.abs_diff(new.y) <= tolerance
            && old.n.abs_diff(new.n) <= tolerance;
        if !stale && (!small || self != next) && prior >= 175 {
            return true;
        }
        next.score(im, new) <= prior + if stale { 0 } else { 16 }
    }
    fn score(self, im: &Image, r: Rect) -> i32 {
        if let Photo(cam) = self {
            return photo::score(im, r, cam);
        }
        if r.x < 0 || r.y < 0 || r.x + r.n > im.w || r.y + self.height(r.n) > im.h {
            return 0;
        }
        if matches!(self, Low | Top | Front | Side | Diagonal) {
            return self.middle(im, r);
        }
        let mut hits = 0;
        for i in 0..64 {
            for (u, v) in [(0.08, 0.16), (0.92, 0.84), (0.08, 0.84), (0.92, 0.16)] {
                let (x, y) = self.point(r.n, ((i % 8) as f32 + u) / 8., ((i / 8) as f32 + v) / 8.);
                if self.tile(im.at(x + r.x, y + r.y))
                    == if (i / 8 + i % 8) % 2 == 0 { 1 } else { -1 }
                {
                    hits += 1
                }
            }
        }
        hits
    }
    // The rear and front ranks are often completely hidden by tall pieces.
    fn middle(self, im: &Image, r: Rect) -> i32 {
        let mut hits = 0;
        let (us, vs) = if self == Low {
            ([0.16, 0.84], [0.25, 0.75])
        } else {
            ([0.061, 0.939], [0.083, 0.917])
        };
        for row in 2..6 {
            for col in 0..8 {
                let target = if (row + col) % 2 == 0 { 1 } else { -1 };
                for u in us {
                    for v in vs {
                        let (x, y) = self.point(r.n, (col as f32 + u) / 8., (row as f32 + v) / 8.);
                        let tile = self.tile(im.at(r.x + x, r.y + y));
                        if tile == target {
                            hits += 2
                        } else if self == Low && tile != 0 {
                            hits -= 1
                        }
                    }
                }
            }
        }
        if self == Low {
            // Recover evidence from exposed horizontal edges between silhouettes.
            let mut edges = 0;
            for j in 2..=5 {
                for i in 0..8 {
                    for f in [0.2, 0.8] {
                        let (x, y) = self.point(r.n, (i as f32 + f) / 8., j as f32 / 8.);
                        let g = |dy| ((im.at(r.x + x, r.y + y + dy) >> 8) & 255) as i32;
                        let d = (r.n / 200).max(1);
                        let contrast = if (i + j) % 2 == 0 {
                            g(d) - g(-d)
                        } else {
                            g(-d) - g(d)
                        };
                        edges += contrast.clamp(-90, 90);
                    }
                }
            }
            hits = (hits + edges / 42).min(256);
        }
        hits
    }
    pub fn read(self, im: &Image, old: Option<&Position>, seed: Option<&Board>) -> Option<Cells> {
        self.read_history(im, old, seed, &[])
    }

    pub fn read_history(
        self,
        im: &Image,
        old: Option<&Position>,
        seed: Option<&Board>,
        history: &[Board],
    ) -> Option<Cells> {
        let resolve = |obs, old, seed| resolve_history(obs, old, seed, history);
        if matches!(self, Photo(_)) {
            return None;
        }
        let n = im.w;
        if self.score(im, Rect { x: 0, y: 0, n }) < 142 {
            return None;
        }
        if matches!(self, Coach | CoachWide) {
            return resolve(coach_bases(im, self), old, seed);
        }
        if self == Lichess {
            let mut a = im.read_pieces(Rect { x: 0, y: 0, n }, true)?;
            let cell = n as f32 / 8.;
            let min_ink = (n * n / 400).max(4);
            for i in 0..64 {
                let x0 = (i % 8) as f32 * cell;
                let y0 = (i / 8) as f32 * cell;
                let light = ((i / 8) + (i % 8)) % 2 == 0;
                let (tr, tg, tb) = if light {
                    (240, 217, 181)
                } else {
                    (181, 136, 99)
                };
                let mut gold = 0;
                let mut ink = 0;
                for y in y0 as i32..(y0 + cell).ceil() as i32 {
                    for x in x0 as i32..(x0 + cell).ceil() as i32 {
                        if x >= 0 && y >= 0 && x < im.w && y < im.h {
                            let [b, g, r, _] = im.at(x, y).to_le_bytes().map(i32::from);
                            if r > 200 && g > 140 && b < 100 && r - b > 120 {
                                gold += 1;
                            } else {
                                let (dr, dg, db) = (r - tr, g - tg, b - tb);
                                if dr * dr + dg * dg + db * db > 35 * 35 {
                                    ink += 1;
                                }
                            }
                        }
                    }
                }
                if gold > (n / 3).max(40) {
                    a[i] = b'*';
                } else if a[i] != b'.' && ink < min_ink {
                    // A cursor or a small UI mark is not a piece.
                    a[i] = b'.';
                }
            }
            return Some(a);
        }
        if self == Slate {
            let obs = slate_bases(im);
            if let Some(prev) = old {
                if let Some(a) = marked_move(&highlights(im), prev, obs) {
                    return Some(a);
                }
            }
            if let Some(a) = resolve(obs, old, seed).filter(|a| a.map(side) == obs) {
                return Some(a);
            }
        }
        if matches!(self, Low | Top | Front | Side | Wood | Slate) {
            let (a, h) = self.params();
            let mut learned = crate::occupancy::classify(im, a, h);
            if self == Side {
                let view = learned;
                learned = std::array::from_fn(|i| view[(7 - i % 8) * 8 + i / 8]);
            }
            if self == Slate {
                if let Some(prev) = old {
                    if let Some(a) = marked_move(&highlights(im), prev, learned) {
                        return Some(a);
                    }
                }
            }
            if old.is_none() && self == Slate {
                if let Some((a, _)) = early(learned, &highlights(im)) {
                    return Some(a);
                }
            }
            if let Some(position) = resolve(learned, old, seed) {
                return Some(position);
            }
        }
        let a = resolve(self.color_bases(im), old, seed);
        if self == Marble && a.is_none() {
            return resolve(self.fallback_bases(im), old, seed);
        }
        a
    }

    // A tall piece can project its head onto the square behind it.
    // For borderline dark votes require support on both sides of the base.
    fn dark_base(self, im: &Image, i: usize) -> bool {
        let outer = if self == Marble { 0.22 } else { 0.27 };
        let mut hits = [0; 2];
        let rows = if self == Marble {
            [0.32, 0.37, 0.42, 0.47]
        } else {
            [0.55, 0.60, 0.65, 0.70]
        };
        for v in rows {
            for u in [outer, 0.29] {
                for (j, x) in [u, 1. - u].into_iter().enumerate() {
                    let (x, y) =
                        self.point(im.w, ((i % 8) as f32 + x) / 8., ((i / 8) as f32 + v) / 8.);
                    hits[j] += i32::from(self.piece(im.at(x, y)) == -1);
                }
            }
        }
        hits[0] > 0 && hits[1] > 0 && hits.iter().sum::<i32>() >= if self == Marble { 7 } else { 4 }
    }

    fn color_bases(self, im: &Image) -> [i8; 64] {
        let n = im.w;
        if self == Marble {
            return std::array::from_fn(|i| {
                let (row, col) = ((i / 8) as f32, (i % 8) as f32);
                let (mut white, mut black) = (0, 0);
                if i < 56 {
                    let mut upper_white = 0;
                    for j in 0..9 {
                        let v = 0.05 + 0.45 * j as f32 / 8.;
                        for k in 0..9 {
                            let u = 0.15 + 0.70 * k as f32 / 8.;
                            let (x, y) = self.point(n, (col + u) / 8., (row + v) / 8.);
                            match self.piece(im.at(x, y)) {
                                1 => {
                                    white += 1;
                                    if j < 3 {
                                        upper_white += 1;
                                    }
                                }
                                -1 => black += 1,
                                _ => {}
                            }
                        }
                    }
                    // A small pale base must also reach the upper sample rows.
                    // A head projecting from the next rank can cover the lower rows.
                    if (white >= 38 || (white >= 25 && upper_white >= 3)) && white > black {
                        return 1;
                    } else if black >= 33 && black > white && (black >= 54 || self.dark_base(im, i))
                    {
                        return -1;
                    }
                    0
                } else {
                    for v in [0.18, 0.32, 0.46, 0.60] {
                        for u in [0.22, 0.36, 0.5, 0.64, 0.78] {
                            let (x, y) = self.point(n, (col + u) / 8., (row + v) / 8.);
                            match self.piece(im.at(x, y)) {
                                1 => white += 1,
                                -1 => black += 1,
                                _ => {}
                            }
                        }
                    }
                    if white >= 7 && white > black {
                        1
                    } else if black >= 7 && black > white {
                        -1
                    } else {
                        0
                    }
                }
            });
        }
        let rows = [0.43, 0.54, 0.65, 0.73];
        let mut observed = [0i8; 64];
        for (i, s) in observed.iter_mut().enumerate() {
            let mut count = 0i32;
            for v in rows {
                for u in [0.31, 0.4, 0.5, 0.6, 0.69] {
                    let (x, y) =
                        self.point(n, ((i % 8) as f32 + u) / 8., ((i / 8) as f32 + v) / 8.);
                    count += self.piece(im.at(x, y)) as i32;
                }
            }
            if count.abs() >= 7 {
                *s = count.signum() as i8
            }
        }
        observed
    }
}
impl Style {
    fn fallback_bases(self, im: &Image) -> [i8; 64] {
        let n = im.w;
        let rows = if self == Marble {
            [0.52, 0.60, 0.67, 0.74]
        } else {
            [0.43, 0.54, 0.65, 0.73]
        };
        let mut observed = [0i8; 64];
        for (i, s) in observed.iter_mut().enumerate() {
            let mut count = 0i32;
            let samples = if self == Marble && i < 56 {
                [0.30, 0.36, 0.41, 0.47]
            } else {
                rows
            };
            for v in samples {
                for u in [0.31, 0.4, 0.5, 0.6, 0.69] {
                    let (x, y) =
                        self.point(n, ((i % 8) as f32 + u) / 8., ((i / 8) as f32 + v) / 8.);
                    count += self.piece(im.at(x, y)) as i32;
                }
            }
            if count.abs() >= 7 {
                *s = count.signum() as i8
            }
        }
        observed
    }
}

fn coach_bases(im: &Image, style: Style) -> [i8; 64] {
    let n = im.w;
    let us = [
        0.15, 0.221, 0.293, 0.364, 0.435, 0.506, 0.578, 0.649, 0.72, 0.791, 0.862,
    ];
    std::array::from_fn(|i| {
        let (mut white, mut black) = (0, 0);
        for v in us {
            for u in us {
                let (x, y) = style.point(n, ((i % 8) as f32 + u) / 8., ((i / 8) as f32 + v) / 8.);
                match style.piece(im.at(x, y)) {
                    1 => white += 1,
                    -1 => black += 1,
                    _ => {}
                }
            }
        }
        if white >= 6 && white > black {
            1
        } else if black >= 6 {
            -1
        } else {
            0
        }
    })
}
// Recover short openings containing a capture. A missing target square
// costs at least one move of its colour. Bound the search on noisy frames.
fn early(obs: [i8; 64], marks: &[usize]) -> Option<(Cells, Board)> {
    fn search(
        b: &Board,
        target: [u64; 2],
        left: usize,
        marks: u64,
        budget: &mut usize,
        found: &mut Option<Board>,
    ) -> bool {
        if *budget == 0 {
            return true;
        }
        *budget -= 1;
        let us = b.side_to_move();
        let need =
            |c: cozy_chess::Color| (target[c as usize] & !b.colors(c).0).count_ones() as usize;
        if need(us) > left.div_ceil(2) || need(!us) > left / 2 {
            return false;
        }
        if left == 0 {
            if b.occupied().len() == 31 {
                if found.as_ref().is_some_and(|p| cells(p) != cells(b)) {
                    return true;
                }
                *found = Some(b.clone());
            }
            return false;
        }
        let direct = need(us) == left.div_ceil(2);
        b.generate_moves(|moves| {
            for m in moves {
                let src = m.from.bitboard().0;
                let dst = m.to.bitboard().0;
                if src & target[us as usize] != 0
                    || (direct && dst & target[us as usize] == 0)
                    || (left == 1 && marks != 0 && (src | dst) != marks)
                    || (b.occupied().len() == 31 && b.occupied().has(m.to))
                {
                    continue;
                }
                let mut next = b.clone();
                next.play_unchecked(m);
                if search(&next, target, left - 1, marks, budget, found) {
                    return true;
                }
            }
            false
        })
    }
    if obs.iter().filter(|&&c| c != 0).count() != 31 {
        return None;
    }
    let start = Board::default();
    for flip in [false, true] {
        let mask = if flip { 7 } else { 56 };
        let mut target = [0; 2];
        for (i, &c) in obs.iter().enumerate() {
            if c != 0 {
                target[usize::from(c < 0)] |= 1u64 << (i ^ mask)
            }
        }
        let marks = if marks.len() == 2 {
            marks.iter().fold(0, |bits, i| bits | 1u64 << (i ^ mask))
        } else {
            0
        };
        let mut fuel = 50000;
        for depth in 3..=8 {
            let mut found = None;
            if search(&start, target, depth, marks, &mut fuel, &mut found) {
                return None;
            }
            if let Some(b) = found {
                let mut a = cells(&b);
                if flip {
                    a.reverse()
                }
                return Some((a, b));
            }
        }
    }
    None
}
#[test]
fn captured_openings() {
    for (moves, last) in [
        ("e2e3 d7d5 e3e4 e7e6 e4d5 g8f6 f1b5 c7c6", vec![10, 18]),
        ("b2b4 c7c5 d2d4 d7d6 f2f3 d8a5 h2h4 a5b4", vec![]),
    ] {
        let mut b = Board::default();
        for m in moves.split_whitespace() {
            b.play(m.parse().unwrap())
        }
        for flip in [false, true] {
            let mut a = cells(&b);
            if flip {
                a.reverse()
            }
            let mark: Vec<usize> = last
                .iter()
                .map(|&i| if flip { 63 - i } else { i })
                .collect();
            let got = early(a.map(side), &mark);
            assert_eq!(got.map(|v| v.0), Some(a), "{moves} {flip}");
        }
    }
}

#[cfg(test)]
fn resolve(obs: [i8; 64], old: Option<&Position>, seed: Option<&Board>) -> Option<Cells> {
    resolve_history(obs, old, seed, &[])
}
fn resolve_history(
    obs: [i8; 64],
    old: Option<&Position>,
    seed: Option<&Board>,
    history: &[Board],
) -> Option<Cells> {
    let mut best = None;
    let mut error = 3;
    let mut ambiguous = false;
    let material = |a: &Cells| -> i32 {
        a.iter()
            .map(|&p| match p.to_ascii_lowercase() {
                b'q' => 9,
                b'r' => 5,
                b'b' | b'n' => 3,
                b'p' => 1,
                _ => 0,
            })
            .sum()
    };
    let mut check = |b: &Board, flip: bool| {
        let mut a = cells(b);
        if flip {
            a.reverse()
        }
        let diff = a
            .iter()
            .zip(obs)
            .filter(|(p, c)| {
                *c != match **p {
                    b'.' => 0,
                    b'A'..=b'Z' => 1,
                    _ => -1,
                }
            })
            .count();
        if diff < error {
            best = Some(a);
            error = diff;
            ambiguous = false
        } else if diff == error && best != Some(a) {
            if let Some(previous) = best {
                let promotion_only = previous.iter().zip(&a).all(|(p, q)| {
                    p == q
                        || (p.is_ascii_alphabetic()
                            && q.is_ascii_alphabetic()
                            && p.is_ascii_uppercase() == q.is_ascii_uppercase())
                });
                if promotion_only {
                    if material(&a) > material(&previous) {
                        best = Some(a);
                    }
                } else {
                    ambiguous = true;
                }
            } else {
                ambiguous = true;
            }
        }
    };
    for flip in [false, true] {
        let start = Board::default();
        check(&start, flip);
        if old.is_none() {
            start.generate_moves(|moves| {
                for m in moves {
                    let mut first = start.clone();
                    first.play_unchecked(m);
                    check(&first, flip);
                    first.generate_moves(|replies| {
                        for reply in replies {
                            let mut second = first.clone();
                            second.play_unchecked(reply);
                            check(&second, flip);
                        }
                        false
                    });
                }
                false
            });
        }
        if let Some(b) = seed {
            check(b, flip)
        }
    }
    if let Some(p) = old {
        for b in &p.boards {
            check(b, p.flip);
            b.generate_moves(|moves| {
                for m in moves {
                    let mut c = b.clone();
                    c.play_unchecked(m);
                    check(&c, p.flip);
                }
                false
            });
        }
    }
    if error > 0 {
        if let Some(p) = old {
            // Older positions require an exact and unique occupancy match.
            let mut saved = None;
            for board in history {
                let mut a = cells(board);
                if p.flip {
                    a.reverse();
                }
                if a.map(side) == obs {
                    if saved.is_some_and(|s| s != a) {
                        return None;
                    }
                    saved = Some(a);
                }
            }
            if saved.is_some() {
                return saved;
            }
            if let Some(a) = p.alternate_observation(obs) {
                return Some(a);
            }
            let mut answer = None;
            let mut conflict = false;
            for b in &p.boards {
                match crate::position::recover_gap(b, obs, p.flip, 2) {
                    Ok(Some(next)) => {
                        let mut a = cells(&next);
                        if p.flip {
                            a.reverse();
                        }
                        if answer.is_some_and(|prior| prior != a) {
                            conflict = true;
                        }
                        answer = Some(a);
                    }
                    Ok(None) => {}
                    Err(()) => conflict = true,
                }
            }
            if conflict {
                return None;
            }
            if answer.is_none() && error >= 2 {
                if let [b] = p.boards.as_slice() {
                    if let Some(next) = crate::position::recover_gap(b, obs, p.flip, 3).ok()? {
                        let mut a = cells(&next);
                        if p.flip {
                            a.reverse();
                        }
                        return Some(a);
                    }
                }
            }
            if answer.is_some() {
                return answer;
            }
        }
    }
    if (error > 0 || ambiguous) && obs.iter().filter(|&&c| c != 0).count() == 32 {
        if let Some((a, _)) = opening(obs) {
            return Some(a);
        }
    }
    if error > 0 || ambiguous {
        if let Some((a, _)) = early(obs, &[]) {
            return Some(a);
        }
    }
    if ambiguous {
        None
    } else {
        best
    }
}
// Only expand opening moves whose origin was vacated and destination is
// occupied by the mover. Keep the actual board to recover turn and rights.
fn opening(obs: [i8; 64]) -> Option<(Cells, Board)> {
    opening_with_last(obs, &[])
}
fn opening_with_last(obs: [i8; 64], marks: &[usize]) -> Option<(Cells, Board)> {
    use std::collections::HashSet;
    fn walk(
        b: &Board,
        obs: &[i8; 64],
        left: usize,
        out: &mut Option<Board>,
        ambiguous: &mut bool,
        visited: &mut HashSet<u64>,
        last: u64,
    ) {
        // Never return a partial search as a unique match.
        if visited.len() >= 16000 {
            *ambiguous = true;
            return;
        }
        if *ambiguous || !visited.insert(b.hash()) {
            return;
        }
        if left == 0 {
            if cells(b).map(side) == *obs {
                if out.as_ref().is_some_and(|p| cells(p) != cells(b)) {
                    *ambiguous = true
                } else {
                    *out = Some(b.clone())
                }
            }
            return;
        }
        let color = if b.side_to_move() == cozy_chess::Color::White {
            1
        } else {
            -1
        };
        b.generate_moves(|moves| {
            for m in moves {
                if last != 0 {
                    let touched = m.from.bitboard().0 | m.to.bitboard().0;
                    if (left == 1 && touched != last) || (left > 1 && touched & last != 0) {
                        continue;
                    }
                }
                if obs[m.from as usize ^ 56] != 0 || obs[m.to as usize ^ 56] != color {
                    continue;
                }
                let mut next = b.clone();
                next.play_unchecked(m);
                walk(&next, obs, left - 1, out, ambiguous, visited, last);
                if *ambiguous {
                    return true;
                }
            }
            *ambiguous
        });
    }
    for flip in [false, true] {
        let mut view = obs;
        if flip {
            view.reverse()
        }
        let start = Board::default();
        let depth = cells(&start)
            .iter()
            .zip(view)
            .filter(|(p, c)| **p != b'.' && *c == 0)
            .count();
        if !(3..=10).contains(&depth) {
            continue;
        }
        let mut out = None;
        let mut ambiguous = false;
        let last = if marks.len() == 2 {
            marks.iter().fold(0, |mask, i| {
                mask | (1u64 << (i ^ if flip { 7 } else { 56 }))
            })
        } else {
            0
        };
        walk(
            &start,
            &view,
            depth,
            &mut out,
            &mut ambiguous,
            &mut HashSet::new(),
            last,
        );
        if let Some(b) = out.filter(|_| !ambiguous) {
            let mut a = cells(&b);
            if flip {
                a.reverse()
            }
            return Some((a, b));
        }
    }
    None
}
// Lichess prints rank labels in the opposite tile colour at the top
// right. The lower halves of 8 and 2 are wider than those of 1 and 7.
pub fn lichess_flip(im: &Image) -> Option<bool> {
    let n = im.w;
    if n < 256 || im.h < n {
        return None;
    }
    let width = |row: i32| -> Option<usize> {
        // Include antialiased strokes using the midpoint between the
        // green channels of the two board colours (136 and 217).
        let ink = if row % 2 == 0 { 1 } else { -1 };
        let lines: Vec<_> = (row * n / 8..row * n / 8 + n / 36)
            .map(|y| {
                (n - n / 52..n)
                    .filter(|&x| (((im.at(x, y) >> 8) & 255) as i32 - 176) * ink > 0)
                    .count()
            })
            .collect();
        let top = lines.iter().position(|&w| w != 0)?;
        let bottom = lines.iter().rposition(|&w| w != 0)?;
        let height = bottom + 1 - top;
        if height < 4 || height > n as usize / 44 || top == 0 {
            return None;
        }
        Some(lines[top + height / 2..=bottom].iter().sum::<usize>())
    };
    let (a, b, c, d) = (width(0)?, width(1)?, width(6)?, width(7)?);
    let wider = |x: usize, y: usize| x * 4 >= y * 5 && y > 0;
    if wider(d, a) && wider(b, c) {
        Some(true)
    } else if wider(a, d) && wider(c, b) {
        Some(false)
    } else {
        None
    }
}

// Validate the highlighted move before using its destination to infer the turn.
fn lichess_last_move(a: Cells, flip: bool, im: &Image) -> Option<Board> {
    let marks = im.marked_squares(
        Rect {
            x: 0,
            y: 0,
            n: im.w,
        },
        flip,
    )?;
    let mut squares = (0..64).filter(|&i| marks[i]);
    let (mut from, mut to) = (squares.next()?, squares.next()?);
    if squares.next().is_some() {
        return None;
    }
    if a[to] == b'.' {
        std::mem::swap(&mut from, &mut to);
    }
    if a[from] != b'.' || a[to] == b'.' {
        return None;
    }
    let mut before = a;
    before.swap(from, to);
    let turn = if a[to].is_ascii_uppercase() { "w" } else { "b" };
    let mut b = format!("{} {turn} - - 0 1", crate::position::placement(&before))
        .parse::<Board>()
        .ok()?;
    let mv = cozy_chess::Move {
        from: cozy_chess::Square::index(from ^ 56),
        to: cozy_chess::Square::index(to ^ 56),
        promotion: None,
    };
    if !b.is_legal(mv) {
        return None;
    }
    b.play_unchecked(mv);
    (cells(&b) == a).then_some(b)
}

pub fn recorded_opening(a: Cells, flip: bool, im: &Image, style: Style) -> Option<Board> {
    if style == Slate && a.iter().filter(|&&c| c != b'.').count() == 32 {
        let mut marks = highlights(im);
        if flip {
            for i in &mut marks {
                *i = 63 - *i
            }
        }
        if marks.len() == 2 {
            if let Some((_, b)) =
                opening_with_last(a.map(side), &marks).filter(|(raw, _)| *raw == a)
            {
                return Some(b);
            }
        }
    }
    opening_board(a).or_else(|| {
        if style == Lichess {
            lichess_last_move(a, flip, im)
        } else {
            None
        }
    })
}
fn side(p: u8) -> i8 {
    match p {
        b'.' => 0,
        b'A'..=b'Z' => 1,
        _ => -1,
    }
}
pub fn opening_board(a: Cells) -> Option<Board> {
    opening(a.map(side))
        .or_else(|| early(a.map(side), &[]))
        .filter(|(raw, _)| *raw == a)
        .map(|(_, b)| b)
}
// Each pair of adjacent checkerboard intersections can be on the middle
// rank. Validate the whole projected grid before accepting that hypothesis.
fn yellow(p: u32) -> bool {
    let [b, g, r, _] = p.to_le_bytes();
    r > 208 && g > 203 && b < 105
}
// A coloured edge can replace a missing centre intersection. Verify the
// candidate against all ranks so that ordinary yellow UI text is ignored.
fn framed_grid(im: &Image) -> Option<Rect> {
    let mut best = (184, Rect::default());
    let mut tried = 0;
    for y in 1..im.h - 1 {
        let mut x = 0;
        while x < im.w {
            if !yellow(im.at(x, y)) {
                x += 1;
                continue;
            }
            let left = x;
            while x < im.w && yellow(im.at(x, y)) {
                x += 1
            }
            let w = x - left;
            if w < 24 || w > im.w / 6 || yellow(im.at(left + w / 2, y - 1)) {
                continue;
            }
            tried += 1;
            if tried > 30 {
                break;
            }
            for row in 0..=8 {
                let ratio = 0.785 / (1. - row as f32 * 0.215 / 8.);
                let n = (w as f32 * 8. / ratio).round() as i32;
                for col in 0..8 {
                    for width in (n - 14..=n + 16).step_by(2) {
                        let (u, v) = Slate.point(width, (col as f32 + 0.5) / 8., row as f32 / 8.);
                        let q = Rect {
                            x: left + w / 2 - u,
                            y: y - v,
                            n: width,
                        };
                        let score = Slate.score(im, q);
                        if score > best.0 {
                            best = (score, q)
                        }
                    }
                }
            }
            if best.0 > 235 {
                return Some(best.1);
            }
        }
        if tried > 30 {
            break;
        }
    }
    (best.0 > 184).then_some(best.1)
}
fn highlights(im: &Image) -> Vec<usize> {
    let mut result = vec![];
    for i in 0..64 {
        let mut hits = 0;
        for j in 1..10 {
            let t = j as f32 / 10.;
            for (u, v) in [(0., t), (1., t), (t, 0.), (t, 1.)] {
                let (x, y) =
                    Slate.point(im.w, ((i % 8) as f32 + u) / 8., ((i / 8) as f32 + v) / 8.);
                let d = (im.w / 140).max(2);
                if (-d..=d).any(|k| {
                    let (a, b) = if u == t { (x, y + k) } else { (x + k, y) };
                    (0..im.w).contains(&a) && (0..im.h).contains(&b) && yellow(im.at(a, b))
                }) {
                    hits += 1
                }
            }
        }
        if hits >= 22 {
            result.push(i)
        }
    }
    result
}
fn marked_move(mark: &[usize], old: &Position, obs: [i8; 64]) -> Option<Cells> {
    if mark.len() != 2 {
        return None;
    }
    let mut result = None;
    let mut ambiguous = false;
    for b in &old.boards {
        b.generate_moves(|moves| {
            for m in moves {
                let mask = if old.flip { 7 } else { 56 };
                let from = m.from as usize ^ mask;
                let to = m.to as usize ^ mask;
                if !mark.contains(&from) || !mark.contains(&to) || obs[from] != 0 || obs[to] == 0 {
                    continue;
                }
                let mut next = b.clone();
                next.play_unchecked(m);
                let mut a = cells(&next);
                if old.flip {
                    a.reverse()
                }
                if side(a[to]) == obs[to]
                    && a.iter().zip(obs).filter(|(p, c)| side(**p) != *c).count() <= 4
                {
                    if result.is_some() {
                        ambiguous = true
                    }
                    result = Some(a);
                }
            }
            false
        });
    }
    if ambiguous {
        None
    } else {
        result
    }
}

// Fit internal boundaries, not piece-dependent samples from cell interiors.
fn align_slate(im: &Image, r: Rect) -> Rect {
    let mut best = (0, r);
    let radius = (r.n / 38).max(5);
    for n in r.n - radius..=r.n + radius {
        let cx = r.x + r.n / 2;
        let cy = r.y + Slate.point(r.n, 0.5, 0.5).1;
        let x = cx - n / 2;
        let y = cy - Slate.point(n, 0.5, 0.5).1;
        let mut scores = [(0, 0); 2];
        for offset in -5..=5 {
            let mut sums = [0, 0];
            for k in 1..8 {
                for j in 0..8 {
                    let u = k as f32 / 8.;
                    let v = (j as f32 + 0.32) / 8.;
                    for (axis, (px, py)) in [Slate.point(n, u, v), Slate.point(n, v, u)]
                        .into_iter()
                        .enumerate()
                    {
                        let dx = i32::from(axis == 0);
                        let dy = 1 - dx;
                        let tile = |d| {
                            let a = x + px + dx * (offset + d);
                            let b = y + py + dy * (offset + d);
                            if (0..im.w).contains(&a) && (0..im.h).contains(&b) {
                                Slate.tile(im.at(a, b))
                            } else {
                                0
                            }
                        };
                        if tile(0) != 0 && tile(0) == -tile(-1) {
                            sums[axis] += 3
                        }
                        if tile(1) != 0 && tile(1) == -tile(-2) {
                            sums[axis] += 1
                        }
                    }
                }
            }
            for i in 0..2 {
                if sums[i] > scores[i].0 {
                    scores[i] = (sums[i], offset)
                }
            }
        }
        let q = Rect {
            x: x + scores[0].1,
            y: y + scores[1].1,
            n,
        };
        let score = scores[0].0 + scores[1].0;
        if score > best.0 && Slate.score(im, q) >= 155 {
            best = (score, q)
        }
    }
    best.1
}
fn slate_bases(im: &Image) -> [i8; 64] {
    std::array::from_fn(|i| {
        let mut votes = 0i32;
        for v in [0.36, 0.42, 0.48, 0.54] {
            for u in [0.29, 0.34, 0.5, 0.66, 0.71] {
                let (x, y) =
                    Slate.point(im.w, ((i % 8) as f32 + u) / 8., ((i / 8) as f32 + v) / 8.);
                let p = im.at(x, y);
                let [b, g, r, _] = p.to_le_bytes();
                if r < 73 && g < 73 && b < 80 {
                    votes -= 1
                } else if r > 115 && r.saturating_sub(b) > 25 && g > b {
                    votes += 1
                }
            }
        }
        // Tall foreground pieces project outwards. Check the inward
        // edge of a partially covered base before counting the head.
        if votes.abs() < 15 && matches!(i % 8, 0 | 1 | 6 | 7) {
            let mut inner = 0i32;
            for u in [0.29, 0.34, 0.39] {
                let u = if i % 8 < 4 { 1. - u } else { u };
                for v in [0.32, 0.4, 0.48, 0.56] {
                    let (x, y) =
                        Slate.point(im.w, ((i % 8) as f32 + u) / 8., ((i / 8) as f32 + v) / 8.);
                    inner += Slate.piece(im.at(x, y)) as i32;
                }
            }
            if inner.abs() >= 9 {
                return inner.signum() as i8;
            }
            if inner == 0 {
                return 0;
            }
        }
        if (-12..=-9).contains(&votes) && !Slate.dark_base(im, i) {
            return 0;
        }
        if votes.abs() >= 9 {
            votes.signum() as i8
        } else {
            0
        }
    })
}

// A few pixels of drift at the outer ranks can change a piece label.
// On a flat board the internal grid crossings locate the crop precisely.
fn lichess_grid_hits(im: &Image, r: Rect) -> i32 {
    if !im.valid(r) {
        return 0;
    }
    let mut hits = 0;
    for row in 1..8 {
        for col in 1..8 {
            let x = r.x + (col * r.n + 4) / 8;
            let y = r.y + (row * r.n + 4) / 8;
            let sign = if (row + col) % 2 == 0 { 1 } else { -1 };
            for (dx, dy, color) in [(-1, -1, sign), (0, 0, sign), (-1, 0, -sign), (0, -1, -sign)] {
                hits += i32::from(Lichess.tile(im.at(x + dx, y + dy)) == color);
            }
        }
    }
    hits
}

pub fn detect(im: &Image) -> Vec<(Rect, Style)> {
    let mut found = Vec::new();
    for y in 3..im.h - 3 {
        let mut last = [-10000; 7];
        for x in 3..im.w - 3 {
            let a = im.at(x - 2, y - 2);
            let b = im.at(x + 1, y - 2);
            if ((a >> 8) & 255).abs_diff((b >> 8) & 255) < 42
                || (a & 255).abs_diff(im.at(x + 1, y + 1) & 255) > 29
                || (b & 255).abs_diff(im.at(x - 2, y + 1) & 255) > 29
            {
                continue;
            }
            for (j, style) in [Slate, Marble, Wood, Mono, Coach, CoachWide, Lichess]
                .into_iter()
                .enumerate()
            {
                if style.tile(a) == 0
                    || style.tile(a) != -style.tile(b)
                    || style.tile(im.at(x - 1, y - 2)) == style.tile(im.at(x, y - 2))
                {
                    continue;
                }
                let d = x - last[j];
                last[j] = x;
                if d < 16 || d > im.w / 6 {
                    continue;
                }
                let ratio = style.params().0;
                let n = (d as f32 * 4. * (1. + ratio) / ratio).round() as i32;
                for k in 2..=7 {
                    let cx = x + (4 - k) * d;
                    let r = Rect {
                        x: cx - n / 2,
                        y: y - style.point(n, 0.5, 0.5).1,
                        n,
                    };
                    if found.iter().any(|(q, _)| r.near(*q)) {
                        continue;
                    }
                    if style.score(im, r) < 158 {
                        continue;
                    }
                    let mut best = (0, r);
                    for w in n - 6..=n + 6 {
                        for dy in -2..=2 {
                            let q = Rect {
                                x: cx - w / 2,
                                y: y + dy - style.point(w, 0.5, 0.5).1,
                                n: w,
                            };
                            let mut score = style.score(im, q);
                            if style == Lichess && score >= 185 {
                                score += lichess_grid_hits(im, q);
                            }
                            if score > best.0 {
                                best = (score, q)
                            }
                        }
                    }
                    if best.0 >= 185 {
                        found.push((best.1, style))
                    }
                }
            }
        }
    }
    camera_boards(im, &mut found);
    if let Some(q) = framed_grid(im) {
        if !found.iter().any(|(r, t)| *t == Slate && r.near(q)) {
            found.push((q, Slate))
        }
    }
    for (r, t) in &mut found {
        if *t == Slate {
            *r = align_slate(im, *r)
        }
    }
    // Prefer the strongest fit when an offset by a whole cell creates a
    // larger overlapping box. Keep boards in different windows independent.
    found.sort_by_cached_key(|&(r, t)| -t.score(im, r));
    let mut kept: Vec<(Rect, Style)> = Vec::new();
    for (r, t) in found {
        if kept.iter().any(|(q, s)| {
            t == *s
                && r.n.abs_diff(q.n) < (r.n / 4) as u32
                && (r.x - q.x).abs() < r.n / 3
                && (r.y - q.y).abs() < r.n / 3
        }) {
            continue;
        }
        kept.push((r, t));
    }
    let mut found = kept;
    if found.iter().all(|(_, t)| matches!(t, Low | Top | Front)) {
        if let Some((r, Photo(cam))) = photo::find(im) {
            let area = r.n * Photo(cam).height(r.n);
            if cam.size() == 10
                || found.iter().all(|(q, t)| {
                    area > q.n * t.height(q.n) * 5 / 4
                        || (matches!(t, Front)
                            && t.score(im, *q) < 225
                            && photo::score(im, r, cam) > 220)
                })
            {
                found.retain(|(q, _)| {
                    !(q.x + q.n / 2 >= r.x
                        && q.x + q.n / 2 <= r.x + r.n
                        && q.y >= r.y - r.n / 8
                        && q.y < r.y + Photo(cam).height(r.n))
                });
                found.push((r, Photo(cam)));
            }
        }
    }
    found
}
// Search around a checker intersection at the board centre, then fit scale
// and offset against many independent squares, not the grain at one edge.
fn fit(im: &Image, style: Style, cx: i32, cy: i32) -> Option<(i32, Rect)> {
    let mut best = (0, Rect::default());
    let mut n = 160;
    let max = im.w.min((im.h as f32 / style.params().1) as i32);
    let mut probe = |n: i32, x: i32, y: i32| {
        let (dx, dy) = style.point(n, 0.5, 0.5);
        let r = Rect {
            x: x - dx,
            y: y - dy,
            n,
        };
        if r.x < 0 || r.y < 0 || r.x + n > im.w || r.y + style.height(n) > im.h {
            return;
        }
        let mut good = 0;
        for (i, j) in [
            (1, 2),
            (6, 2),
            (1, 5),
            (6, 5),
            (2, 3),
            (5, 3),
            (2, 4),
            (5, 4),
        ] {
            let (a, b) = style.point(n, (i as f32 + 0.5) / 8., (j as f32 + 0.5) / 8.);
            if style.tile(im.at(r.x + a, r.y + b)) == if (i + j) % 2 == 0 { 1 } else { -1 } {
                good += 1
            }
        }
        if good < if style == Low { 3 } else { 4 } {
            return;
        }
        let s = style.score(im, r);
        if s > best.0 {
            best = (s, r)
        }
    };
    while n <= max {
        probe(n, cx, cy);
        n += (n / 35).max(3)
    }
    probe(max, cx, cy);
    if best.0 < if style == Low { 115 } else { 145 } {
        return None;
    }
    let width = best.1.n;
    for w in (width - width / 28..=width + width / 28).step_by(2) {
        let (dx, dy) = style.point(w, 0.5, 0.5);
        for x in [-2, 0, 2] {
            for y in [-2, 0, 2] {
                let r = Rect {
                    x: cx + x - dx,
                    y: cy + y - dy,
                    n: w,
                };
                let score = style.score(im, r);
                if score > best.0 || (score == best.0 && x == 0 && y == 0 && w.abs_diff(width) < 3)
                {
                    best = (score, r)
                }
            }
        }
    }
    (best.0 >= if style == Low { 157 } else { 173 }).then_some(best)
}
fn camera_boards(im: &Image, found: &mut Vec<(Rect, Style)>) {
    let mut hits = Vec::new();
    for y in (5..im.h - 5).step_by(2) {
        for x in (5..im.w - 5).step_by(2) {
            let g = |dx, dy| ((im.at(x + dx, y + dy) >> 8) & 255) as i32;
            let cross = |a: i32, b: i32, c: i32, d: i32| a.min(b) - c.max(d) > 55;
            let diag = cross(g(0, -5), g(0, 5), g(-5, 0), g(5, 0));
            let a = g(-4, -4);
            let b = g(4, 4);
            let c = g(-4, 4);
            let d = g(4, -4);
            if !diag && !cross(a, b, c, d) && !cross(c, d, a, b) {
                continue;
            }
            if hits
                .iter()
                .rev()
                .take(20)
                .any(|&(px, py)| x.abs_diff(px) < 7 && y.abs_diff(py) < 7)
            {
                continue;
            }
            let (x, y) = if !diag {
                let mut mx = (0, x, y);
                for yy in y..=y + 5.min(im.h - y - 5) {
                    for xx in x..=x + 5.min(im.w - x - 5) {
                        let contrast = |d| {
                            (g(xx - x - d, yy - y - d) + g(xx - x + d, yy - y + d)
                                - g(xx - x - d, yy - y + d)
                                - g(xx - x + d, yy - y - d))
                            .abs()
                        };
                        let score = contrast(1) * 2 + contrast(2) + contrast(3);
                        if score > mx.0 {
                            mx = (score, xx, yy)
                        }
                    }
                }
                (mx.1, mx.2)
            } else {
                (x, y)
            };
            hits.push((x, y));
            let styles: &[Style] = if diag {
                &[Diagonal]
            } else if a > c {
                &[Front, Wood, Slate, Top, Low, Marble]
            } else {
                &[Side]
            };
            for &t in styles {
                if let Some((score, r)) = fit(im, t, x, y) {
                    if let Some(idx) = found.iter().position(|(q, _)| {
                        q.near(r)
                            || (q.x.abs_diff(r.x) < r.n as u32 / 2
                                && q.y.abs_diff(r.y) < r.n as u32 / 3)
                    }) {
                        let (q, prev) = found[idx];
                        if score > prev.score(im, q) {
                            found[idx] = (r, t)
                        }
                    } else {
                        found.push((r, t))
                    }
                }
            }
        }
    }
}

#[test]
fn projected_boards() {
    for (t, n, col) in [
        (Slate, 843, [0xebdfda, 0x5e5c6c, 0xbda77b, 0x181818]),
        (Marble, 438, [0xeaf0d4, 0xa0afa7, 0xcba977, 0x493333]),
        (Wood, 627, [0xffbf78, 0x904821, 0xffefce, 0x482f24]),
        (Front, 1066, [0xfffbf2, 0x855f55, 0xd3a870, 0x19171c]),
        (Coach, 528, [0xebebd0, 0x739452, 0xfafafa, 0x303030]),
        (Side, 1144, [0xfffbf2, 0x855f55, 0xd3a870, 0x19171c]),
        (Diagonal, 702, [0xfffbf2, 0x855f55, 0xd3a870, 0x19171c]),
        (Mono, 708, [0xffffff, 0, 0xdddddd, 0x444444]),
    ] {
        let h = t.height(n);
        let r = Rect { x: 0, y: 0, n };
        let mut im = Image {
            w: n,
            h,
            pixels: vec![0x292a30; (n * h) as usize],
        };
        for y in 0..h {
            for x in 0..n {
                if let Some(s) = t.square(r, x, y, false) {
                    let i = s as usize ^ 56;
                    let mut pixel = col[(i / 8 + i % 8) % 2];
                    if t == Wood {
                        let grain = ((x * 431 + y / 6 * 73) % 31 - 15) * 0x101;
                        pixel = (pixel as i32 + grain) as u32;
                    }
                    im.pixels[(y * n + x) as usize] = pixel;
                }
            }
        }
        let mut b = Board::default();
        let mut prev = None;
        for mv in ["", "e2e4", "d7d5", "g1f3", "g8f6", "capture"] {
            if mv == "capture" {
                let seq = match t {
                    Slate => "e2e3 d7d5 e3e4 e7e6 e4d5 g8f6 f1b5 c7c6",
                    Marble => "b2b4 c7c5 d2d4 d7d6 f2f3 d8a5 h2h4 a5b4",
                    _ => continue,
                };
                b = Board::default();
                prev = None;
                for u in seq.split_whitespace() {
                    b.play(u.parse().unwrap())
                }
            } else if !mv.is_empty() {
                b.play(mv.parse().unwrap())
            }
            let mut frame = Image {
                w: n,
                h,
                pixels: im.pixels.clone(),
            };
            for (i, p) in cells(&b).into_iter().enumerate() {
                if p == b'.' {
                    continue;
                }
                let (cx, cy) = t.point(n, ((i % 8) as f32 + 0.5) / 8., ((i / 8) as f32 + 0.5) / 8.);
                for y in (cy - h / 30).max(0)..(cy + h / 30).min(h) {
                    for x in (cx - n / 34).max(0)..(cx + n / 34).min(n) {
                        frame.pixels[(y * n + x) as usize] =
                            col[if p.is_ascii_uppercase() { 2 } else { 3 }];
                    }
                }
            }
            if (mv == "d7d5" || mv == "g8f6" || mv == "capture") && t == Slate {
                for (file, row) in if mv == "capture" {
                    [(2., 1.), (2., 2.)]
                } else if mv == "d7d5" {
                    [(3., 1.), (3., 3.)]
                } else {
                    [(6., 0.), (5., 2.)]
                } {
                    for i in 0..200 {
                        let u = i as f32 / 200.;
                        for (dx, dy) in [(u, 0.), (0., u), (1., u), (u, 1.)] {
                            let (x, y) = t.point(n, (file + dx) / 8., (row + dy) / 8.);
                            for py in y..y + 3 {
                                for px in x..x + 3 {
                                    frame.pixels[(py * n + px) as usize] = 0xffff00;
                                }
                            }
                        }
                    }
                }
            }
            let mut desktop = Image {
                w: n + 100,
                h: h + 100,
                pixels: vec![0x292a30; ((n + 100) * (h + 100)) as usize],
            };
            for y in 0..h {
                let k = ((y + 50) * desktop.w + 50) as usize;
                desktop.pixels[k..k + n as usize]
                    .copy_from_slice(&frame.pixels[(y * n) as usize..((y + 1) * n) as usize]);
            }
            if mv == "d7d5" && t == Slate {
                assert!(framed_grid(&desktop).is_some());
                assert_eq!(highlights(&frame), vec![11, 27]);
                assert_eq!(t.read(&frame, None, None), Some(cells(&b)));
            }
            let boxes = detect(&desktop);
            assert!(
                boxes
                    .iter()
                    .any(|(q, s)| *s == t && q.n.abs_diff(n) < 14 && q.y.abs_diff(50) < 9),
                "{t:?} {boxes:?}"
            );
            let (area, _) = boxes.iter().find(|(_, s)| *s == t).unwrap();
            let crop = Image {
                w: area.n,
                h: t.height(area.n),
                pixels: (0..t.height(area.n))
                    .flat_map(|dy| (0..area.n).map(move |dx| (area.x + dx, area.y + dy)))
                    .map(|(x, y)| desktop.at(x, y))
                    .collect(),
            };
            let a = t.read(&crop, prev.as_ref(), None);
            assert_eq!(a, Some(cells(&b)), "{t:?}");
            if mv == "g8f6" || mv == "capture" {
                assert_eq!(t.read(&crop, None, None), Some(cells(&b)));
                assert_eq!(
                    opening_board(cells(&b)).unwrap().side_to_move(),
                    b.side_to_move()
                );
            }
            prev = Position::read(a.unwrap(), prev.as_ref(), None);
        }
    }
}

#[test]
fn coach_boards_both_orientations_restore_legal_move() {
    let n = 528;
    let colors = [0xebebd0, 0x739452, 0xfafafa, 0x303030];
    for style in [Coach, CoachWide] {
        let h = style.height(n);
        let render = |board: &Board, flip: bool| {
            let mut layout = cells(board);
            if flip {
                layout.reverse();
            }
            let mut im = Image {
                w: n,
                h,
                pixels: vec![0x292a30; (n * h) as usize],
            };
            for y in 0..h {
                for x in 0..n {
                    let Some(s) = style.square(Rect { x: 0, y: 0, n }, x, y, false) else {
                        continue;
                    };
                    let i = s as usize ^ 56;
                    let (cx, cy) =
                        style.point(n, ((i % 8) as f32 + 0.5) / 8., ((i / 8) as f32 + 0.5) / 8.);
                    let pixel = if layout[i] != b'.'
                        && (x - cx).abs() <= n / 34
                        && (y - cy).abs() <= h / 30
                    {
                        colors[if layout[i].is_ascii_uppercase() { 2 } else { 3 }]
                    } else {
                        colors[(i / 8 + i % 8) % 2]
                    };
                    im.pixels[(y * n + x) as usize] = pixel;
                }
            }
            im
        };
        for flip in [false, true] {
            let mut b = Board::default();
            let mut prev = None;
            for mv in ["", "e2e4", "d7d5", "g1f3", "g8f6"] {
                if !mv.is_empty() {
                    b.play(mv.parse().unwrap());
                }
                let im = render(&b, flip);
                let boxes = detect(&im);
                assert!(
                    boxes
                        .iter()
                        .any(|(q, s)| *s == style && q.n.abs_diff(n) < 14),
                    "{style:?} {flip} {mv} {boxes:?}"
                );
                let raw = style.read(&im, prev.as_ref(), None);
                let mut expected = cells(&b);
                if flip {
                    expected.reverse();
                }
                assert_eq!(raw, Some(expected), "{style:?} {flip} {mv}");
                if mv == "e2e4" {
                    assert_eq!(style.read(&im, None, None), Some(expected));
                    let start = Board::default();
                    let a = cells(&start);
                    let old = Position {
                        a,
                        flip,
                        boards: vec![start],
                    };
                    let seen = style.read(&im, Some(&old), None).unwrap();
                    let tracked = Position::read(seen, Some(&old), None).unwrap();
                    assert_eq!(tracked.a, cells(&b));
                    assert_eq!(tracked.flip, flip);
                    assert!(tracked.boards.contains(&b));
                }
                prev = Position::read(raw.unwrap(), prev.as_ref(), None);
            }
        }
    }
}
#[test]
fn promotion_is_not_ambiguous_in_either_orientation() {
    let before: Board = "4r1k1/6p1/p7/2Q4R/8/1P6/PKP4p/4q3 b - - 1 41"
        .parse()
        .unwrap();
    let after: Board = "4r1k1/6p1/p7/2Q4R/8/1P6/PKP5/4q2q w - - 0 42"
        .parse()
        .unwrap();
    for flip in [false, true] {
        let a = cells(&before);
        let old = Position {
            a,
            flip,
            boards: vec![before.clone()],
        };
        let mut expected = cells(&after);
        if flip {
            expected.reverse();
        }
        let raw = resolve(expected.map(side), Some(&old), None);
        assert_eq!(raw, Some(expected), "{flip}");
        let tracked = Position::read(raw.unwrap(), Some(&old), None).unwrap();
        assert_eq!(tracked.a, cells(&after));
        assert_eq!(tracked.flip, flip);
        assert!(tracked.boards.contains(&after));
    }
}

#[test]
#[ignore = "render validation scenes with tools/scenes/train.py"]
fn rendered_scenes() {
    let root = std::env::var("SCENES").unwrap();
    for (name, t) in [
        ("side", Side),
        ("low", Low),
        ("top", Top),
        ("front", Front),
        ("wood", Wood),
        ("slate", Slate),
    ] {
        let (mut count, mut hits, mut found, mut full) = (0, 0, 0, 0);
        for f in std::fs::read_dir(&root).unwrap() {
            let path = f.unwrap().path();
            let file = path.file_name().unwrap().to_str().unwrap();
            if !file.starts_with(name) || !file.ends_with(".rgb") {
                continue;
            }
            let n = file
                .trim_end_matches(".rgb")
                .split('-')
                .next_back()
                .unwrap()
                .parse::<i32>()
                .unwrap();
            let data = std::fs::read(path).unwrap();
            let im = Image {
                w: n,
                h: t.height(n),
                pixels: data[64..]
                    .chunks_exact(3)
                    .map(|p| u32::from_le_bytes([p[2], p[1], p[0], 0]))
                    .collect(),
            };
            let (a, h) = t.params();
            let result = crate::occupancy::classify(&im, a, h);
            let right = result
                .iter()
                .zip(&data[..64])
                .filter(|(p, c)| **p == side(**c))
                .count();
            count += 1;
            hits += right;
            full += usize::from(right == 64);
            let mut screen = Image {
                w: n + 120,
                h: im.h + 100,
                pixels: vec![0x393844; ((n + 120) * (im.h + 100)) as usize],
            };
            for y in 0..im.h {
                let k = ((y + 50) * screen.w + 60) as usize;
                screen.pixels[k..k + n as usize]
                    .copy_from_slice(&im.pixels[(y * n) as usize..((y + 1) * n) as usize]);
            }
            if detect(&screen)
                .iter()
                .any(|(q, s)| *s == t && q.n.abs_diff(n) < n as u32 / 20 && q.y.abs_diff(50) < 12)
            {
                found += 1
            }
        }
        println!(
            "{name}: {hits}/{} cells, {full}/{count} perfect, detected {found}",
            64 * count
        );
        assert!(count >= 20 && hits > count * 59);
    }
}

#[test]
fn resize_and_rescan() {
    for (style, colors) in [
        (Slate, [0xebdfda, 0x5e5c6c, 0xbda77b, 0x181818]),
        (Marble, [0xeaf0d4, 0xa0afa7, 0xcba977, 0x493333]),
    ] {
        let mut old = None;
        let mut position = None;
        let mut board = Board::default();
        for (n, m) in [
            (843, ""),
            (438, "e2e4"),
            (256, "d7d5"),
            (192, "g1f3"),
            (640, "g8f6"),
            (1024, "e4d5"),
        ] {
            if !m.is_empty() {
                board.play(m.parse().unwrap())
            }
            let h = style.height(n);
            let r = Rect { x: 12, y: 14, n };
            let mut im = Image {
                w: 1090,
                h: 850,
                pixels: vec![0x272727; 1090 * 850],
            };
            let layout = cells(&board);
            for y in 0..h {
                for x in 0..n {
                    if let Some(s) = style.square(r, x + r.x, y + r.y, false) {
                        let i = s as usize ^ 56;
                        let (u, v) = style.point(
                            n,
                            ((i % 8) as f32 + 0.5) / 8.,
                            ((i / 8) as f32 + 0.5) / 8.,
                        );
                        let c = if layout[i] != b'.'
                            && (x - u).abs() <= n / 36
                            && (y - v).abs() <= h / 28
                        {
                            if layout[i].is_ascii_uppercase() {
                                2
                            } else {
                                3
                            }
                        } else {
                            (i % 8 + i / 8) % 2
                        };
                        im.pixels[((y + r.y) * im.w + x + r.x) as usize] = colors[c]
                    }
                }
            }
            let candidates = detect(&im);
            let q = candidates
                .iter()
                .find(|(q, t)| *t == style && q.n.abs_diff(n) < 14)
                .unwrap_or_else(|| panic!("{style:?} {n} {candidates:?}"))
                .0;
            if let Some(prev) = old {
                assert!(!style.retain(&im, prev, q, Some(style), false))
            }
            assert!(style.retain(
                &im,
                r,
                Rect {
                    x: 14,
                    n: n + 2,
                    ..r
                },
                Some(style),
                false
            ));
            assert!(style.visible(&im, r));
            let crop = Image {
                w: q.n,
                h: style.height(q.n),
                pixels: (0..style.height(q.n))
                    .flat_map(|y| (0..q.n).map(move |x| (q.x + x, q.y + y)))
                    .map(|(x, y)| im.at(x, y))
                    .collect(),
            };
            let raw = style.read(&crop, position.as_ref(), None);
            assert_eq!(raw, Some(layout), "{style:?} {n} {q:?}");
            position = Position::read(raw.unwrap(), position.as_ref(), None);
            assert_eq!(position.as_ref().unwrap().boards, vec![board.clone()]);
            old = Some(q);
        }
    }
}

#[test]
fn slate_overlapping_heads() {
    for flip in [false, true] {
        let mut b = Board::default();
        let mut prev = None;
        let late = "c2c4 d7d5 g2g4 b8c6 e2e3 g8f6";
        for moves in [
            "",
            "e2e4",
            "d7d5",
            "e4d5 g8f6",
            "g1f3",
            "f6d5",
            late,
            "c4d5",
        ] {
            if moves == late {
                prev = None;
                b = Board::default();
            }
            for m in moves.split_whitespace() {
                b.play(m.parse().unwrap())
            }
            let mut a = cells(&b);
            if flip {
                a.reverse()
            }
            let mut im = Image {
                w: 1007,
                h: 815,
                pixels: vec![0x29292c; 1007 * 815],
            };
            // Measured horizontal boundaries, independently of Style::point.
            let rows = [89, 154, 222, 294, 371, 452, 538, 630, 728];
            for j in 0..8 {
                for y in rows[j]..rows[j + 1] {
                    let width = 662. + 181. * (y - 89) as f32 / 639.;
                    for x in 80..926 {
                        let col = ((x as f32 - 503.) / width + 0.5) * 8.;
                        if !(0.0..8.).contains(&col) {
                            continue;
                        }
                        let c = if (col as usize + j) % 2 == 0 {
                            0xe4d9d3
                        } else {
                            0x575461
                        };
                        im.pixels[y * 1007 + x] = c + 0x10101 * ((y - 89) / 32) as u32;
                    }
                }
            }
            if moves == late {
                for idx in [6, 21] {
                    let i = if flip { 63 - idx } else { idx };
                    let j = i / 8;
                    for y in rows[j]..rows[j + 1] {
                        let w = (662. + 181. * (y - 89) as f32 / 639.) / 8.;
                        let x0 = (503. + (i as f32 % 8. - 4.) * w) as usize;
                        let x1 = x0 + w as usize;
                        for x in x0..x1 {
                            if y - rows[j] < 3 || rows[j + 1] - y <= 3 || x - x0 < 3 || x1 - x <= 3
                            {
                                im.pixels[y * 1007 + x] = 0xffff00;
                            }
                        }
                    }
                }
            }
            for (i, p) in a.iter().enumerate() {
                if *p == b'.' {
                    continue;
                }
                let j = i / 8;
                let cy = (rows[j] + rows[j + 1]) / 2;
                let w = (662. + 181. * (cy - 89) as f32 / 639.) / 8.;
                let cx = 503. + (i as f32 % 8. - 3.5) * w;
                let color = if p.is_ascii_lowercase() {
                    0x171719
                } else {
                    0xbda989
                };
                for (offset, rx, ry) in
                    [(0., 0.282, 0.249), (0.29, 0.15, 0.31), (0.64, 0.177, 0.159)]
                {
                    for y in cy.saturating_sub(100)..cy + 32 {
                        for x in cx as usize - 36..cx as usize + 36 {
                            if ((x as f32 - cx) / (w * rx)).powi(2)
                                + (((y as f32 - cy as f32) / w + offset) / ry).powi(2)
                                < 1.
                            {
                                im.pixels[y * 1007 + x] = color;
                            }
                        }
                    }
                }
            }
            let candidates = detect(&im);
            let q = candidates.iter().max_by_key(|(r, _)| r.n).unwrap();
            assert!(
                q.1 == Slate && q.0.n.abs_diff(843) < 15,
                "{moves} {candidates:?}"
            );
            let r = q.0;
            let h = Slate.height(r.n);
            let crop = Image {
                w: r.n,
                h,
                pixels: (0..h)
                    .flat_map(|y| (0..r.n).map(move |x| (r.x + x, r.y + y)))
                    .map(|(x, y)| im.at(x, y))
                    .collect(),
            };
            if moves == late {
                assert_eq!(slate_bases(&crop), a.map(side));
            }
            assert_eq!(
                Slate.read(&crop, prev.as_ref(), None),
                Some(a),
                "{moves} {flip} {r:?}"
            );
            prev = Position::read(a, prev.as_ref(), None);
            if moves == late {
                let p = prev.as_mut().unwrap();
                let board = recorded_opening(p.a, p.flip, &crop, Slate).unwrap();
                assert_eq!(board.side_to_move(), cozy_chess::Color::White);
                assert_eq!(board.en_passant(), None);
                p.boards = vec![board];
            }
            if moves == "c4d5" {
                assert_eq!(
                    prev.as_ref().unwrap().boards[0].side_to_move(),
                    cozy_chess::Color::Black
                )
            }
        }
    }
}

#[cfg(test)]
#[path = "screenshot_tests.rs"]
mod screenshot_tests;

#[cfg(test)]
#[path = "video_tests.rs"]
mod video_tests;

#[test]
fn marble_pawn_sequences() {
    for flip in [false, true] {
        for reply in ["g8f6", "f7f6"] {
            let mut board = Board::default();
            for mv in ["d2d4", reply, "g2g4", "a7a6"] {
                let old = Position {
                    a: cells(&board),
                    flip,
                    boards: vec![board.clone()],
                };
                board.play(mv.parse().unwrap());
                let mut raw = cells(&board);
                if flip {
                    raw.reverse();
                }
                let observed = raw.map(side);
                assert_eq!(resolve(observed, Some(&old), None), Some(raw));
                let next = Position::read(raw, Some(&old), None).unwrap();
                assert_eq!(next.boards, vec![board.clone()]);
                assert_eq!(next.flip, flip);
            }
        }
    }
}

#[test]
fn marble_dense_sampling_ignores_piece_heads() {
    let n = 438;
    let h = Marble.height(n);
    let tile = [0xeaf0d4, 0xa0afa7, 0xcba977, 0x493333];
    for flip in [false, true] {
        let mut board = Board::default();
        board.play("d2d4".parse().unwrap());
        let mut layout = cells(&board);
        if flip {
            layout.reverse();
        }
        let rect = Rect { x: 0, y: 0, n };
        let mut im = Image {
            w: n,
            h,
            pixels: vec![0x292a30; (n * h) as usize],
        };
        for y in 0..h {
            for x in 0..n {
                if let Some(s) = Marble.square(rect, x, y, false) {
                    let i = s as usize ^ 56;
                    im.pixels[(y * n + x) as usize] = tile[(i / 8 + i % 8) % 2];
                }
            }
        }
        for i in 0..64 {
            if layout[i] == b'.' {
                continue;
            }
            let (row, col) = ((i / 8) as f32, (i % 8) as f32);
            let c = tile[if layout[i].is_ascii_uppercase() { 2 } else { 3 }];
            let (cx, cy) = Marble.point(n, (col + 0.5) / 8., (row + 0.5) / 8.);
            for y in cy.saturating_sub(h / 16).max(0)..(cy + h / 16).min(h) {
                for x in cx.saturating_sub(n / 26).max(0)..(cx + n / 26).min(n) {
                    im.pixels[(y * n + x) as usize] = c;
                }
            }
            if row > 0. {
                for v in [0.3, 0.36, 0.42, 0.48] {
                    for u in [0.3, 0.4, 0.5, 0.6, 0.7] {
                        let (gx, gy) = Marble.point(n, (col + u) / 8., (row - 1. + v) / 8.);
                        for y in gy.saturating_sub(2)..(gy + 3).min(h) {
                            for x in gx.saturating_sub(2)..(gx + 3).min(n) {
                                im.pixels[(y * n + x) as usize] = c;
                            }
                        }
                    }
                }
            }
        }
        assert_eq!(Marble.color_bases(&im), layout.map(side), "{flip}");
    }
}

#[test]
fn recover_after_bishop_g4() {
    for flip in [false, true] {
        let mut b = Board::default();
        for m in "e2e4 c7c5 c2c4 b8c6 g1f3 e7e5 g2g3 d7d6 a2a3 c8g4".split_whitespace() {
            let prev = Position {
                a: cells(&b),
                flip,
                boards: vec![b.clone()],
            };
            b.play(m.parse().unwrap());
            let mut raw = cells(&b);
            if flip {
                raw.reverse()
            }
            assert_eq!(resolve(raw.map(side), Some(&prev), None), Some(raw), "{m}");
            let next = Position::read(raw, Some(&prev), None).unwrap();
            assert_eq!(next.boards, vec![b.clone()]);
        }
        let mut raw = cells(&b);
        if flip {
            raw.reverse()
        }
        let (recovered, board) = opening(raw.map(side)).expect("cold recovery after 5...Bg4");
        assert_eq!(recovered, raw);
        assert_eq!(board.side_to_move(), b.side_to_move());
    }
}

#[test]
fn cool_tinted_boards_are_not_flat_views() {
    for style in [Front, Side, Diagonal] {
        assert_eq!(style.tile(0xfffbf2), 1);
        assert_eq!(style.tile(0x855f55), -1);
        assert_eq!(style.tile(0xeee6fc), 0);
        assert_eq!(style.tile(0x5a414b), 0);
    }
}

#[test]
fn rejects_cool_tinted_photo_boards() {
    for (light, dark, expected) in [(0xfffbf2, 0x855f55, true), (0xeee6fc, 0x5a414b, false)] {
        let cam = photo::Camera::Mobile;
        let n = 640;
        let r = Rect { x: 40, y: 30, n };
        let mut im = Image {
            w: 720,
            h: 500,
            pixels: vec![0x292a30; 720 * 500],
        };
        for y in r.y..r.y + Photo(cam).height(n) {
            for x in r.x..r.x + n {
                if let Some(sq) = Photo(cam).square(r, x, y, false) {
                    let i = sq as usize;
                    im.pixels[(y * im.w + x) as usize] = if (i / 8 + i % 8) % 2 == 0 {
                        light
                    } else {
                        dark
                    };
                }
            }
        }
        assert_eq!(photo::find(&im).is_some(), expected);
    }
}

#[test]
fn pale_marble_opening_in_both_orientations() {
    let n = 440;
    let h = Marble.height(n);
    let r = Rect { x: 0, y: 0, n };
    let mut b = Board::default();
    for mv in ["e2e4", "c7c5", "g1f3", "d7d6", "b1c3", "a7a6"] {
        b.play(mv.parse().unwrap());
    }
    for flip in [false, true] {
        let mut expected = cells(&b);
        if flip {
            expected.reverse();
        }
        let mut im = Image {
            w: n,
            h,
            pixels: vec![0x292a30; (n * h) as usize],
        };
        for y in 0..h {
            for x in 0..n {
                if let Some(s) = Marble.square(r, x, y, false) {
                    let i = s as usize ^ 56;
                    im.pixels[(y * n + x) as usize] = [0xeaf0d4, 0xa0afa7][(i / 8 + i % 8) % 2];
                }
            }
        }
        for (i, p) in expected.iter().copied().enumerate() {
            if p == b'.' {
                continue;
            }
            let white = p.is_ascii_uppercase();
            let radius = if white { 0.23 } else { 0.29 };
            let point =
                |u, v| Marble.point(n, ((i % 8) as f32 + u) / 8., ((i / 8) as f32 + v) / 8.);
            let (left, top) = point(0.5 - radius, 0.12);
            let (right, bottom) = point(0.5 + radius, 0.53);
            for y in top..bottom {
                for x in left..right {
                    im.pixels[(y * n + x) as usize] = if white { 0xd4cabd } else { 0x493333 };
                }
            }
        }
        assert!(detect(&im).iter().any(|(q, s)| *s == Marble && q.near(r)));
        assert_eq!(Marble.color_bases(&im), expected.map(side));
        assert_eq!(Marble.read(&im, None, None), Some(expected));
    }
}

#[test]
fn recover_refilled_origin_in_both_orientations() {
    let mut b: Board = "r3k1nr/pp1n1p1p/3p4/1PpPp3/4P1P1/R1N5/1PP1N1PP/2BQK2R b Kkq - 2 12"
        .parse()
        .unwrap();
    let before = b.clone();
    for m in ["h7h5", "g4g5", "h8h7"] {
        b.play(m.parse().unwrap());
    }
    for flip in [false, true] {
        let old = Position {
            a: cells(&before),
            flip,
            boards: vec![before.clone()],
        };
        let mut raw = cells(&b);
        if flip {
            raw.reverse();
        }
        let seen = resolve(raw.map(side), Some(&old), None).unwrap();
        assert_eq!(seen, raw);
        let p = Position::read(seen, Some(&old), None).unwrap();
        assert_eq!(p.boards, vec![b.clone()]);
        assert_eq!(p.flip, flip);
    }
}

#[test]
fn gap_does_not_guess_a_promotion() {
    let b: Board = "7k/P7/8/8/8/8/8/2K5 w - - 0 1".parse().unwrap();
    let mut after = b.clone();
    after.play("a7a8q".parse().unwrap());
    after.play("h8g7".parse().unwrap());
    assert!(crate::position::recover_gap(&b, cells(&after).map(side), false, 2).is_err());
}

#[test]
fn infer_mover_after_uncertain_turn() {
    for (fen, mv) in [
        ("4k3/8/8/3p4/4P3/8/8/4K3 w - - 0 12", "e4d5"),
        ("4k3/8/8/3p4/4P3/8/8/4K3 b - - 0 12", "d5e4"),
        ("4k3/8/8/3p4/4P3/8/8/4K3 b - - 0 12", "e8d7"),
    ] {
        let board: Board = fen.parse().unwrap();
        let mut next = board.clone();
        next.play(mv.parse().unwrap());
        for flip in [false, true] {
            for stale in [false, true] {
                let mut old = Position::read(cells(&board), None, Some(false)).unwrap();
                assert_eq!(old.boards.len(), 2);
                if stale {
                    old.boards
                        .retain(|b| b.side_to_move() != board.side_to_move());
                }
                old.flip = flip;
                let mut raw = cells(&next);
                if flip {
                    raw.reverse();
                }
                assert_eq!(resolve(raw.map(side), Some(&old), None), Some(raw));
                let p = Position::read(raw, Some(&old), None).unwrap();
                let (before, played, after) = old.transition(&p.a).unwrap();
                assert_eq!(before.side_to_move(), board.side_to_move());
                assert_eq!(played.to_string(), mv);
                assert_eq!(p.boards, vec![after]);
                assert_eq!(p.boards[0].side_to_move(), !board.side_to_move());
                assert!(p.transition(&p.a).is_none());
                raw.reverse();
                let rotated = Position::read(raw, Some(&p), None).unwrap();
                assert_eq!(rotated.boards, p.boards);
                assert_ne!(rotated.flip, p.flip);
            }
        }
    }
}

#[cfg(test)]
fn lichess_pixel(r: i32, g: i32, b: i32) -> u32 {
    b as u32 | ((g as u32) << 8) | ((r as u32) << 16) | 0xff000000
}

#[cfg(test)]
fn lichess_board(cells: &Cells, flip: bool, n: i32) -> Image {
    const SPRITE: [&str; 40] = [
        "0000000000000000000000000000000000000000",
        "0000000000000000000000000000000000000000",
        "0000000000000000000000000000000000000000",
        "0000000000000000000000000000000000000000",
        "0000000000000000000440000000000000000000",
        "0000000000004400008cc8000044000000000000",
        "000000000008cc8008dffd8008cc800000000000",
        "00000000008dffd80ceffec48dffd80000000000",
        "000008c800ceffec44dffd84ceffec408c800000",
        "00008dfec04dffd8408cc8404dffd84ceed80000",
        "0000cfffd808cec4404dd8400cec848dfffc4000",
        "0000cfffc840cfc4008dd8000cfc444dffec4000",
        "00000cdd8404cfd8008eec404dfc8008ddc84000",
        "000000cec404cfdc00ceec408dfc800cdc440000",
        "000000ced804cfec40cffc40cefc804dec400000",
        "0000008eec04cffc84dffd84cffc80cedc400000",
        "0000008dfd84cffd88dffd88dffc84dfd8400000",
        "0000004dfec4dffec8dffdcceffc8cefd8400000",
        "0000004cffd8dfffcceffeccfffd8dffc8000000",
        "0000000cffecdfffdcffffcdfffdcefec4000000",
        "0000000ceffdcfffedffffdefffcdffec4000000",
        "00000008efffeffffffffffffffefffdc4000000",
        "00000008dffffffffffffffffffffffd84000000",
        "00000004dffffffffffffffffffffffd84000000",
        "00000004cffffffffffffffffffffffc80000000",
        "00000000cfffffeeddddddddeeffffec40000000",
        "000000008dffdccccccccccccccdffd840000000",
        "000000000cefdddeeffffffeedddfec440000000",
        "0000000000cfffffffffffffffffec8400000000",
        "00000000004cffffffffffffffffc84000000000",
        "000000000008effffffffffffffec40000000000",
        "00000000000cffffeeeeeeeeffffc40000000000",
        "00000000004cfeccccccccccccefc80000000000",
        "00000000004cdeeffffffffffeddc80000000000",
        "0000000000008cccccddddcccc88440000000000",
        "0000000000000444888888884444400000000000",
        "0000000000000000000000000000000000000000",
        "0000000000000000000000000000000000000000",
        "0000000000000000000000000000000000000000",
        "0000000000000000000000000000000000000000",
    ];
    const ALPHA: [i32; 4] = [0, 96, 192, 255];
    const GRAY: [i32; 4] = [32, 112, 192, 240];
    let mut view = *cells;
    if flip {
        view.reverse();
    }
    let cell = n as f32 / 8.;
    let mut im = Image {
        w: n,
        h: n,
        pixels: vec![0; (n * n) as usize],
    };
    for row in 0..8 {
        for col in 0..8 {
            let (r, g, b) = if (row + col) % 2 == 0 {
                (240, 217, 181)
            } else {
                (181, 136, 99)
            };
            for y in (row as f32 * cell) as i32..((row + 1) as f32 * cell) as i32 {
                for x in (col as f32 * cell) as i32..((col + 1) as f32 * cell) as i32 {
                    im.pixels[(y * n + x) as usize] = lichess_pixel(r, g, b);
                }
            }
        }
    }
    for i in 0..64 {
        let x0 = (i % 8) as f32 * cell;
        let y0 = (i / 8) as f32 * cell;
        match view[i] {
            b'*' => {
                let cx = x0 + cell / 2.;
                let cy = y0 + cell / 2.;
                let radius = cell * 0.35;
                for y in y0 as i32..(y0 + cell) as i32 {
                    for x in x0 as i32..(x0 + cell) as i32 {
                        if (x as f32 - cx).abs() + (y as f32 - cy).abs() <= radius {
                            im.pixels[(y * n + x) as usize] = lichess_pixel(247, 180, 67);
                        }
                    }
                }
            }
            b'Q' => {
                let (r, g, b) = if ((i / 8) + (i % 8)) % 2 == 0 {
                    (240, 217, 181)
                } else {
                    (181, 136, 99)
                };
                for sy in 0..40 {
                    for sx in 0..40 {
                        let ch = SPRITE[sy].as_bytes()[sx];
                        let v = if ch <= b'9' {
                            ch - b'0'
                        } else {
                            ch - b'a' + 10
                        } as usize;
                        let a = ALPHA[v / 4];
                        if a == 0 {
                            continue;
                        }
                        let gray = GRAY[v % 4];
                        let rr = (gray * a + r * (255 - a)) / 255;
                        let gg = (gray * a + g * (255 - a)) / 255;
                        let bb = (gray * a + b * (255 - a)) / 255;
                        let x = x0 as i32 + sx as i32 * cell as i32 / 40;
                        let y = y0 as i32 + sy as i32 * cell as i32 / 40;
                        im.pixels[(y * n + x) as usize] = lichess_pixel(rr, gg, bb);
                    }
                }
            }
            _ => {}
        }
    }
    // A small cursor mark over an empty cell must not become a piece.
    let x0 = 6 * cell as i32 + 12;
    let y0 = 3 * cell as i32 + 24;
    for y in y0..y0 + 8 {
        for x in x0..x0 + 10 {
            im.pixels[(y * n + x) as usize] = lichess_pixel(30, 25, 20);
        }
    }
    im
}

#[test]
fn lichess_boards_both_orientations() {
    let mut canonical = [b'.'; 64];
    canonical[35] = b'Q'; // d4
    canonical[13] = b'*'; // f7
    canonical[53] = b'*'; // f2
    for flip in [false, true] {
        let im = lichess_board(&canonical, flip, 320);
        let mut desktop = Image {
            w: 420,
            h: 420,
            pixels: vec![lichess_pixel(40, 42, 48); 420 * 420],
        };
        for y in 0..320 {
            for x in 0..320 {
                desktop.pixels[((y + 50) * 420 + x + 50) as usize] =
                    im.pixels[(y * 320 + x) as usize];
            }
        }
        let boxes = detect(&desktop);
        assert!(
            boxes
                .iter()
                .any(|(q, s)| *s == Lichess && q.n.abs_diff(320) < 14),
            "{boxes:?}"
        );
        let raw = Lichess.read(&im, None, None).unwrap();
        let mut expected = canonical;
        if flip {
            expected.reverse();
        }
        assert_eq!(raw, expected);
        assert_eq!(raw[30], b'.');
        let p = Position::read(raw, None, Some(flip)).unwrap();
        assert_eq!(p.a, canonical);
        assert_eq!(p.flip, flip);
        assert!(p.is_learn());
        let hs = crate::learn::suggestions(&p.a, &p.boards);
        assert_eq!(hs.len(), 1);
        assert_eq!(hs[0].mv.to_string(), "d4f2");
        let mut next = canonical;
        next[35] = b'.';
        next[53] = b'Q';
        let im2 = lichess_board(&next, flip, 320);
        let raw2 = Lichess.read(&im2, Some(&p), None).unwrap();
        let p2 = Position::read(raw2, Some(&p), Some(flip)).unwrap();
        assert_eq!(p2.a, next);
        assert_eq!(p.transition(&p2.a).unwrap().1.to_string(), "d4f2");
        let hs2 = crate::learn::suggestions(&p2.a, &p2.boards);
        assert_eq!(hs2.len(), 1);
        assert_eq!(hs2[0].mv.to_string(), "f2f7");
    }
}
#[test]
fn lichess_castling_annotations_are_not_pieces() {
    for flip in [false, true] {
        let mut cells = [b'.'; 64];
        cells[35] = b'Q';
        let mut im = lichess_board(&cells, flip, 320);
        if flip {
            cells.reverse();
        }
        // A diagonal arrow across two empty squares ends in a green ring.
        for y in 0i32..120 {
            for x in 0i32..120 {
                let d = (x - 100).pow(2) + (y - 100).pow(2);
                let pixel = if (17 * 17..=19 * 19).contains(&d) {
                    lichess_pixel(108, 159, 88)
                } else if (x - y).abs() < 6 && x < 100 {
                    lichess_pixel(177, 106, 91)
                } else {
                    continue;
                };
                let index = ((200 + y) * 320 + 120 + x) as usize;
                let index = if flip {
                    im.pixels.len() - 1 - index
                } else {
                    index
                };
                im.pixels[index] = pixel;
            }
        }
        let mut desktop = Image {
            w: 330,
            h: 332,
            pixels: vec![0; 330 * 332],
        };
        for (y, row) in im.pixels.chunks(320).enumerate() {
            let start = (y + 7) * 330 + 4;
            desktop.pixels[start..start + 320].copy_from_slice(row);
        }
        assert!(detect(&desktop).contains(&(Rect { x: 4, y: 7, n: 320 }, Lichess)));
        assert_eq!(Lichess.read(&im, None, None), Some(cells));
    }
}

#[test]
fn lichess_checked_king_in_best_moves() {
    let a = crate::position::cells(
        &"4Q2k/7p/1p1bP1p1/p2b2r1/P7/5R1P/8/7K b - - 0 1"
            .parse()
            .unwrap(),
    );
    // Synthetic crown, cross and base on a red radial highlight.
    let king = [
        "                ",
        "       ##       ",
        "      ####      ",
        "       ##       ",
        "       ##       ",
        "   ## #### ##   ",
        "  #### ## ####  ",
        "  ############  ",
        "  ############  ",
        "   ##########   ",
        "    ########    ",
        "    ########    ",
        "    ########    ",
        "    ########    ",
        "                ",
        "                ",
    ];
    for flip in [false, true] {
        let mut raw = a;
        if flip {
            raw.reverse();
        }
        let mut im = lichess_board(&[b'.'; 64], false, 320);
        let k = if flip { 56 } else { 7 };
        for y in 0i32..40 {
            for x in 0i32..40 {
                let d = ((x - 20).pow(2) + (y - 20).pow(2)) as f32;
                let f = (1. - d.sqrt() / 36.).clamp(0., 1.);
                let mut color = lichess_pixel(
                    181 + (50. * f) as i32,
                    136 - (136. * f) as i32,
                    99 - (99. * f) as i32,
                );
                if king[(y * 16 / 40) as usize].as_bytes()[(x * 16 / 40) as usize] == b'#' {
                    color = lichess_pixel(25, 25, 25);
                }
                im.pixels[((k / 8 * 40 + y) * 320 + k % 8 * 40 + x) as usize] = color;
            }
        }
        assert!(detect(&im).iter().any(|(q, s)| *s == Lichess && q.n == 320));
        let read = Lichess.read(&im, None, None).unwrap();
        assert_eq!(read[k as usize], b'k');
        raw[k as usize] = read[k as usize];
        let p = Position::read_mode(raw, None, None, crate::learn::Mode::Off).unwrap();
        assert_eq!(p.flip, flip);
        assert_eq!(p.boards.len(), 1);
        assert_eq!(p.boards[0].side_to_move(), cozy_chess::Color::Black);
        assert!(p.boards[0].is_legal("h8g7".parse().unwrap()));
    }
}

#[test]
fn lichess_endgame_orientation_and_bishop_turn() {
    let a = cells(&"8/8/6p1/8/4K3/6kp/4B3/8 b - - 0 1".parse().unwrap());
    for flip in [false, true] {
        let mut im = lichess_board(&[b'.'; 64], false, 608);
        assert_eq!(lichess_flip(&im), None);
        // Model narrow and wide strokes in the lower half of each rank label.
        for (row, wide) in [(0, !flip), (1, flip), (6, !flip), (7, flip)] {
            let ink = if row % 2 == 0 {
                lichess_pixel(240, 217, 181)
            } else {
                lichess_pixel(181, 136, 99)
            };
            for y in 5..14 {
                for x in 0..if wide || y < 9 { 6 } else { 2 } {
                    im.pixels[(row * 76 + y) * 608 + 599 + x] = ink;
                }
            }
        }
        let orientation = lichess_flip(&im);
        assert_eq!(orientation, Some(flip));
        let mut raw = a;
        if flip {
            raw.reverse();
        }
        let p = Position::read_mode(raw, None, orientation, crate::learn::Mode::Off).unwrap();
        assert_eq!(p.a, a);
        assert_eq!(p.boards.len(), 2);
        assert!(lichess_last_move(a, flip, &im).is_none());
        for i in [61, 52] {
            // f1 to e2
            let j = if flip { 63 - i } else { i };
            for y in 0..76 {
                let start = (j / 8 * 76 + y) * 608 + j % 8 * 76;
                im.pixels[start..start + 76].fill(0xffcdd26a);
            }
        }
        let b = recorded_opening(a, flip, &im, Lichess).unwrap();
        assert_eq!(b.side_to_move(), cozy_chess::Color::Black);
        assert!(b.is_legal("h3h2".parse().unwrap()));
        assert!(!b.is_legal("h3h4".parse().unwrap()));
        assert!(b.is_legal("g3f2".parse().unwrap()));
    }
}

#[test]
fn earlier_occupancy_recovers_a_captured_piece() {
    let mut board = Board::default();
    for uci in ["e2e4", "d7d5", "e4d5", "d8d5", "b1c3"] {
        board.play(uci.parse().unwrap());
    }
    let before = board.clone();
    board.play("d5d2".parse().unwrap());
    for flip in [false, true] {
        let mut target = cells(&before);
        if flip {
            target.reverse();
        }
        let prior = Position {
            a: cells(&board),
            boards: vec![board.clone()],
            flip,
        };
        assert_eq!(
            resolve_history(
                target.map(side),
                Some(&prior),
                None,
                std::slice::from_ref(&before)
            ),
            Some(target)
        );
    }
}
