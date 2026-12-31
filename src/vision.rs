use std::collections::HashMap;
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub n: i32,
}
impl Rect {
    pub fn square(self, x: i32, y: i32, flip: bool) -> Option<cozy_chess::Square> {
        let (dx, dy) = (x - self.x, y - self.y);
        if !(0..self.n).contains(&dx) || !(0..self.n).contains(&dy) {
            return None;
        }
        let index = (dy * 8 / self.n) * 8 + dx * 8 / self.n;
        Some(cozy_chess::Square::index(
            (index ^ if flip { 7 } else { 56 }) as usize,
        ))
    }

    pub fn locate(self, boxes: &[Self], lost: bool) -> Option<Self> {
        if self.n == 0 {
            return boxes.first().copied();
        }
        boxes.iter().find(|r| r.near(self)).copied().or_else(|| {
            if lost && boxes.len() == 1 {
                Some(boxes[0])
            } else {
                None
            }
        })
    }

    pub fn near(self, b: Self) -> bool {
        let d = (self.n.min(b.n) / 9).max(5);
        [
            (self.x - b.x, self.y - b.y),
            (
                self.x + self.n / 2 - b.x - b.n / 2,
                self.y + self.n / 2 - b.y - b.n / 2,
            ),
        ]
        .iter()
        .any(|(x, y)| x.abs() <= d && y.abs() <= d)
    }
}
pub struct Image {
    pub w: i32,
    pub h: i32,
    pub pixels: Vec<u32>,
}
fn gray(p: u32) -> i32 {
    (((p & 255) + 2 * ((p >> 8) & 255) + ((p >> 16) & 255)) / 4) as i32
}
impl Image {
    pub(crate) fn at(&self, x: i32, y: i32) -> u32 {
        self.pixels[(y * self.w + x) as usize]
    }
    fn level(&self, x: i32, y: i32) -> i32 {
        gray(self.at(x, y))
    }
    // BGRA pixels of the opaque coordinate backgrounds, at both edges.
    pub fn has_labels(&self) -> bool {
        let size = (self.w / 31).clamp(12, 21);
        let mut hits = 0;
        for i in 0..8 {
            let x = (2 * i + 1) * self.w / 16;
            for y in [2, self.h - size - 1] {
                for dx in -2..=2 {
                    hits += (self.at(x + dx, y) & 0xffffff == 0x191d24) as usize;
                }
            }
        }
        hits >= 12
    }

    // Only used with a captured overlay. Ignore GDI arrow, text, threat and
    // hover colours. Keep the reference clean even across repeated repaints.
    pub fn board_changed(&self, clean: &Self) -> bool {
        if (self.w, self.h) != (clean.w, clean.h) {
            return true;
        }
        for i in 0..64 {
            let mut changed = 0;
            for v in 4..20 {
                for u in 4..20 {
                    let x = (i % 8 * 24 + u) * self.w / 192;
                    let y = (i / 8 * 24 + v) * self.h / 192;
                    let p = self.at(x, y) & 0xffffff;
                    if matches!(
                        p,
                        0x191d24
                            | 0x202020
                            | 0xffba3a
                            | 0x38f477
                            | 0x42b0ff
                            | 0xff2121
                            | 0xffba36
                            | 0x42ece8
                            | 0x1e2229
                    ) {
                        continue;
                    }
                    if p == 0xffffff
                        && [(-2, 0), (2, 0), (0, -2), (0, 2)]
                            .iter()
                            .any(|&(dx, dy)| self.at(x + dx, y + dy) & 0xffffff == 0x191d24)
                    {
                        continue;
                    }
                    if (gray(p) - clean.level(x, y)).abs() > 48 {
                        changed += 1;
                        if changed >= 18 {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }

    pub fn valid(&self, r: Rect) -> bool {
        r.n >= 128 && r.x >= 0 && r.y >= 0 && r.x + r.n <= self.w && r.y + r.n <= self.h
    }
    // Estimate the two background colours independently. A solid window covering
    // both parities should not count as evidence for either colour.
    pub fn score(&self, r: Rect) -> i32 {
        if !self.valid(r) {
            return 0;
        }
        let mut bins = [0i32; 64];
        for i in 0..64 {
            let x = r.x + (i % 8 * 100 + 11) * r.n / 800;
            let y = r.y + (i / 8 * 100 + 69) * r.n / 800;
            let l = self.level(x, y);
            if l >= 90 {
                bins[(l / 4) as usize] += if (i / 8 + i % 8) % 2 == 0 { 1 } else { -1 };
            }
        }
        let mut lo = 0;
        let mut hi = 0;
        for b in bins.windows(3) {
            let sum = b.iter().sum::<i32>();
            lo = lo.min(sum);
            hi = hi.max(sum)
        }
        hi - lo
    }
    // Look for opposite-colour quadrants at grid intersections. Vote for all
    // possible offsets, then check the full 8-by-8 pattern rather than a crop.
    pub fn detect(&self) -> Vec<Rect> {
        let mut votes = HashMap::<(i32, i32, i32), u32>::new();
        let max = self.w.min(self.h) / 8 + 1;
        let mut hits = Vec::new();
        for y in 3..self.h - 3 {
            hits.clear();
            for x in 3..self.w - 3 {
                let a = self.level(x - 2, y - 2);
                let b = self.level(x + 1, y - 2);
                if (a - b).abs() < 32 || a.min(b) < 90 || a.max(b) < 170 {
                    continue;
                }
                if (a - self.level(x + 1, y + 1)).abs() > 12
                    || (b - self.level(x - 2, y + 1)).abs() > 12
                {
                    continue;
                }
                if (self.level(x - 1, y - 2) - self.level(x, y - 2)).abs() < 14
                    || (self.level(x - 2, y - 1) - self.level(x - 2, y)).abs() < 14
                {
                    continue;
                }
                hits.push(x);
            }
            for pair in hits.windows(2) {
                let d = pair[1] - pair[0];
                if !(16..=max).contains(&d) {
                    continue;
                }
                for row in 1..8 {
                    let t = y - row * d;
                    if t < -8 || t + d * 8 > self.h + 8 {
                        continue;
                    }
                    for col in 1..7 {
                        let l = pair[0] - col * d;
                        if l < -8 || l + d * 8 > self.w + 8 {
                            continue;
                        }
                        *votes.entry((l, t, d)).or_default() += 1;
                    }
                }
            }
        }
        let mut ranked: Vec<_> = votes.into_iter().filter(|v| v.1 >= 3).collect();
        ranked.sort_unstable_by_key(|v| std::cmp::Reverse((v.1, v.0)));
        let mut result: Vec<(Rect, i32)> = Vec::new();
        for ((x, y, d), v) in ranked.into_iter().take(500) {
            let n = (d * 8).min(self.w).min(self.h);
            let r = Rect {
                x: x.clamp(0, self.w - n),
                y: y.clamp(0, self.h - n),
                n,
            };
            // A well supported full grid suppresses offsets from the same
            // intersections. Keep other scales to allow thumbnails nearby.
            if result.iter().any(|(a, merit)| {
                *merit > 1080
                    && self.score(*a) >= 58
                    && (r.n - a.n).abs() <= 12
                    && (a.x - r.x).abs() < r.n * 4 / 5
                    && (a.y - r.y).abs() < r.n * 4 / 5
            }) {
                continue;
            }
            if result
                .iter()
                .any(|(a, _)| (a.x - r.x).abs() < 3 && (a.y - r.y).abs() < 3 && a.n == r.n)
            {
                continue;
            }
            let mut best = (r, 0);
            for delta in [0, -1, 1, -2, 2, -3, 3, -4, 4, -5, 5, -6, 6] {
                if best.1 >= 1330 {
                    break;
                }
                let side = n + delta;
                if side < 128 || side > self.w.min(self.h) {
                    continue;
                }
                for ox in [0, -delta / 2, -delta] {
                    for oy in [0, -delta / 2, -delta] {
                        let q = Rect {
                            x: (x + ox).clamp(0, self.w - side),
                            y: (y + oy).clamp(0, self.h - side),
                            n: side,
                        };
                        let mut merit = self.score(q) * 24;
                        // Reward cell boundaries rather than a slightly shifted board.
                        for i in 1..8 {
                            for k in 0..8 {
                                let p = (side * i + 4) / 8;
                                let u = (side * (k * 8 + 1)) / 64;
                                merit += (self.level(q.x + p - 1, q.y + u)
                                    - self.level(q.x + p, q.y + u))
                                .abs()
                                .min(60)
                                    / 10;
                                merit += (self.level(q.x + u, q.y + p - 1)
                                    - self.level(q.x + u, q.y + p))
                                .abs()
                                .min(60)
                                    / 10;
                            }
                        }
                        if merit > best.1 {
                            best = (q, merit)
                        }
                    }
                }
            }
            let score = self.score(best.0);
            if score >= 20 && v >= 4 {
                result.push((best.0, best.1 + v as i32));
            }
        }
        result.sort_by_key(|(r, s)| (-*s, -r.n, r.x, r.y));
        let mut kept = Vec::<Rect>::new();
        for (r, _) in result {
            if !kept
                .iter()
                .any(|a| (a.x - r.x).abs() < r.n * 4 / 5 && (a.y - r.y).abs() < r.n * 4 / 5)
            {
                kept.push(r)
            }
        }
        kept.sort_by_key(|r| (self.score(*r) < 47, -r.n, r.x));
        kept
    }
    /// Sample several points away from corner numbers and piece centres.
    /// Only accept a pair of strongly highlighted squares with one empty
    /// origin and a pawn on a plausible destination. Called on new positions.
    pub fn pawn_turn(
        &self,
        r: Rect,
        cells: &crate::position::Cells,
        flip: bool,
    ) -> Option<cozy_chess::Color> {
        let (_, to) = self.pawn_step(r, cells, flip)?;
        Some(if cells[to] == b'p' {
            cozy_chess::Color::White
        } else {
            cozy_chess::Color::Black
        })
    }

    pub(crate) fn marked_squares(&self, r: Rect, flip: bool) -> Option<[bool; 64]> {
        if !self.valid(r) {
            return None;
        }
        let mut votes = [0u8; 64];
        for (u, v) in [(9, 28), (91, 28), (9, 64), (91, 64), (11, 43)] {
            let samples: [u32; 64] = std::array::from_fn(|i| {
                let j = if flip { 63 - i } else { i } as i32;
                self.at(
                    r.x + (j % 8 * 100 + u) * r.n / 800,
                    r.y + (j / 8 * 100 + v) * r.n / 800,
                ) & 0xffffff
            });
            for parity in 0..2 {
                let indices = (0..64).filter(|i| (i % 8 + i / 8) % 2 == parity);
                let mut bg = [0u8; 3];
                for (ch, median) in bg.iter_mut().enumerate() {
                    let mut values = [0; 32];
                    for (dst, i) in values.iter_mut().zip(indices.clone()) {
                        *dst = samples[i].to_le_bytes()[ch];
                    }
                    *median = *values.select_nth_unstable(16).1;
                }
                for i in indices {
                    let p = samples[i].to_le_bytes();
                    if (0..3).any(|ch| bg[ch].abs_diff(p[ch]) >= 25) {
                        votes[i] += 1
                    }
                }
            }
        }
        Some(votes.map(|count| count >= 4))
    }

    // In the en passant lesson a selection can mark additional cells.
    // Accept only one complete black double step, never a lone highlight.
    pub fn black_double_step(
        &self,
        r: Rect,
        cells: &crate::position::Cells,
        flip: bool,
    ) -> Option<usize> {
        let marked = self.marked_squares(r, flip)?;
        let mut candidates = (8..16).filter(|&i| {
            marked[i]
                && marked[i + 16]
                && cells[i] == b'.'
                && cells[i + 8] == b'.'
                && cells[i + 16] == b'p'
        });
        let from = candidates.next()?;
        candidates.next().is_none().then_some(from + 16)
    }

    fn pawn_step(
        &self,
        r: Rect,
        cells: &crate::position::Cells,
        flip: bool,
    ) -> Option<(usize, usize)> {
        let squares = self.marked_squares(r, flip)?;
        let mut marked = (0..64).filter(|&i| squares[i]);
        let (mut from, mut to) = (marked.next()?, marked.next()?);
        if marked.next().is_some() {
            return None;
        }
        if cells[to] == b'.' {
            std::mem::swap(&mut from, &mut to)
        }
        if cells[from] != b'.' || from % 8 != to % 8 {
            return None;
        }
        match cells[to] {
            b'p' if to == from + 8
                || (from / 8 == 1 && to == from + 16 && cells[from + 8] == b'.') =>
            {
                Some((from, to))
            }
            b'P' if from == to + 8
                || (from / 8 == 6 && from == to + 16 && cells[from - 8] == b'.') =>
            {
                Some((from, to))
            }
            _ => None,
        }
    }

    pub fn read(&self, r: Rect) -> Option<[u8; 64]> {
        self.read_pieces(r, false)
    }

    pub(crate) fn read_pieces(&self, r: Rect, lichess: bool) -> Option<[u8; 64]> {
        if self.score(r) < 47 {
            return None;
        }
        let mut out = [b'.'; 64];
        for (i, p) in out.iter_mut().enumerate() {
            let mut f = [0f32; 512];
            let mut dark = 0;
            let mut core = 0;
            let mut rim_min = 255;
            let mut rim_max = 0;
            let mut low = 255;
            let mut high = 0;
            for y in 0..32 {
                for x in 0..32 {
                    if !(6..26).contains(&x) && !(6..26).contains(&y) {
                        continue;
                    }
                    let v = self.at(
                        r.x + ((i as i32 % 8 * 64 + 2 * x + 1) * r.n) / 512,
                        r.y + ((i as i32 / 8 * 64 + 2 * y + 1) * r.n) / 512,
                    );
                    // Remove the red check glow and olive selection background
                    // before measuring the neutral silhouette of a Lichess piece.
                    let [b, g, red, _] = v.to_le_bytes();
                    let v = if lichess && red.saturating_sub(g) > 60 && red.saturating_sub(b) > 85 {
                        if (i / 8 + i % 8) % 2 == 0 {
                            0xfff0d9b5
                        } else {
                            0xffb58863
                        }
                    } else if lichess
                        && (75..125).contains(&red)
                        && red.abs_diff(g) < 15
                        && g.saturating_sub(b) > 40
                    {
                        0xffb58863
                    } else {
                        v
                    };
                    let lum = gray(v);
                    if (7..25).contains(&x) && (6..26).contains(&y) {
                        low = low.min(lum);
                        high = high.max(lum);
                    }
                    // A legal-move dot only changes the centre. Sample a band
                    // beyond its radius, away from edge coordinates and rings.
                    let d2 = (2 * x - 31).pow(2) + (2 * y - 31).pow(2);
                    if (14 * 14..=24 * 24).contains(&d2) {
                        rim_min = rim_min.min(lum);
                        rim_max = rim_max.max(lum);
                    }
                    let [b, g, red, _] = v.to_le_bytes();
                    if lum < 115 {
                        dark += 1
                    }
                    // Ignore printed edge coordinates when deciding occupancy.
                    if (8..24).contains(&x)
                        && (7..26).contains(&y)
                        && ((lum < 115 && red.max(g).max(b) - red.min(g).min(b) < 46)
                            || (lum > 200 && red.max(g).max(b) - red.min(g).min(b) < 20))
                    {
                        core += 1
                    }
                    let j = ((y / 2 * 16 + x / 2) * 2) as usize;
                    f[j] += (142 - lum).clamp(0, 85) as f32 / 340.;
                    if red.saturating_sub(b) > 95 && red.saturating_sub(g) > 12 {
                        f[j + 1] += (lum - 78).clamp(0, 100) as f32 / 400.;
                    } else if red.max(g).max(b) - red.min(g).min(b) < 16 {
                        f[j + 1] += (lum - 165).clamp(0, 85) as f32 / 340.;
                    }
                }
            }
            // Lichess arrows and rings can have high contrast but lack
            // the neutral black or white interior of a chess piece.
            if lichess && core < 23 {
                continue;
            }
            if rim_max - rim_min < 24 || (core < 23 && high - low < 48) {
                continue;
            }
            if dark > 700 {
                return None;
            }
            let mut best = f32::NEG_INFINITY;
            for (label, w) in b"PNBRQKpnbrqk".iter().zip(WEIGHTS.chunks_exact(513)) {
                let mut score = w[512];
                for j in 0..512 {
                    score += w[j] * f[j];
                }
                if score > best {
                    best = score;
                    *p = *label;
                }
            }
        }
        // Flat solid silhouettes often lack the outlines of the training SVGs.
        // Confirm both ranks and colour before inferring the starting array.
        for flip in [false, true] {
            let mut start = crate::position::cells(&cozy_chess::Board::default());
            if flip {
                start.reverse()
            }
            if [0, 56].into_iter().any(|k| {
                out[k..k + 8]
                    .iter()
                    .filter(|c| c.eq_ignore_ascii_case(&b'p'))
                    .count()
                    >= 5
            }) {
                continue;
            }
            if out.iter().zip(start).all(|(&c, b)| {
                (c == b'.') == (b == b'.') && c.is_ascii_uppercase() == b.is_ascii_uppercase()
            }) {
                return Some(start);
            }
        }
        Some(out)
    }
}
static WEIGHTS: std::sync::LazyLock<Vec<f32>> = std::sync::LazyLock::new(|| {
    include_bytes!("pieces.bin")
        .chunks_exact(4)
        .map(|p| f32::from_le_bytes(p.try_into().unwrap()))
        .collect()
});
#[test]
#[ignore = "generate test cases first"]
fn fixtures() {
    let mut ok = 0;
    let mut total = 0;
    let mut det = std::time::Duration::ZERO;
    let mut read = det;
    for entry in std::fs::read_dir(std::env::var("CASES").unwrap()).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap();
        let n = name.split('-').last().unwrap().parse::<i32>().unwrap();
        let data = std::fs::read(&path).unwrap();
        let im = Image {
            w: if name.starts_with("browser-") {
                806
            } else {
                n + 300
            },
            h: if name.starts_with("browser-") {
                400
            } else {
                n + 70
            },
            pixels: data[64..]
                .chunks_exact(4)
                .map(|p| u32::from_le_bytes(p.try_into().unwrap()))
                .collect(),
        };
        total += 1;
        let t = std::time::Instant::now();
        let boxes = im.detect();
        det += t.elapsed();
        let t = std::time::Instant::now();
        let got = boxes.first().and_then(|r| im.read(*r));
        read += t.elapsed();
        if name.starts_with("border-") || name.starts_with("gold-") {
            let pos =
                crate::position::Position::read(got.expect("missing board"), None, None).unwrap();
            let turn = im.pawn_turn(boxes[0], &pos.a, pos.flip);
            if name.starts_with("border-") {
                assert_eq!(pos.a[28], b'N');
                assert_eq!(pos.a[18], b'n');
                assert_eq!(turn, Some(cozy_chess::Color::White), "{name}");
            } else {
                assert_eq!(turn, Some(cozy_chess::Color::Black), "{name}");
            }
        }
        if got.as_ref().map(|a| &a[..]) == Some(&data[..64]) {
            ok += 1
        } else {
            println!(
                "{name} {boxes:?} {:?}",
                got.map(|a| String::from_utf8_lossy(&a).into_owned())
            );
        }
    }
    println!(
        "correct: {ok}/{total} detect {:?} read {:?}",
        det / total,
        read / total
    );
    assert!(total > 0);
    assert_eq!(ok, total);
}

#[cfg(test)]
mod tests {
    use super::*;
    fn draw(im: &mut Image, r: Rect, green: bool) {
        let colors = if green {
            [0xededcf, 0x739652]
        } else {
            [0xf0d9b5, 0xb58863]
        };
        for y in 0..r.n {
            for x in 0..r.n {
                let i = (x * 8 / r.n + y * 8 / r.n) % 2;
                im.pixels[((y + r.y) * im.w + x + r.x) as usize] = colors[i as usize];
            }
        }
    }
    #[test]
    fn small_browser_hover_and_reacquire() {
        use cozy_chess::Square;
        let old = Rect { x: 3, y: 4, n: 608 };
        let r = Rect {
            x: 150,
            y: 123,
            n: 256,
        };
        let mut im = Image {
            w: 806,
            h: 400,
            pixels: vec![0x1d1d1d; 806 * 400],
        };
        draw(&mut im, r, false);
        let boxes = im.detect();
        assert_eq!(Rect::default().locate(&boxes, false), Some(r));
        assert_eq!(old.locate(&boxes, true), Some(r));
        assert_eq!(r.square(262, 299, false), Some(Square::D3));
        assert_eq!(r.square(262, 299, true), Some(Square::E6));
        assert_eq!(r.square(406, 299, false), None);
        assert_eq!(r.square(149, 299, false), None);
        assert_eq!(r.square(405, 378, false), Some(Square::H1));
    }

    #[test]
    fn arrows_over_reversed_board() {
        for n in [256, 633] {
            let r = Rect { x: 0, y: 0, n };
            let mut clean = Image {
                w: n,
                h: n,
                pixels: vec![0; (n * n) as usize],
            };
            draw(&mut clean, r, true);
            let mut frame = Image {
                w: n,
                h: n,
                pixels: clean.pixels.clone(),
            };
            assert!(!frame.has_labels());
            let cx = 7 * n / 16;
            for y in 0..n {
                for x in 0..n {
                    let i = (y * n + x) as usize;
                    if y < 10 && (x * 8 % n - n / 2).abs() < n / 5 {
                        frame.pixels[i] = 0x191d24;
                    }
                    if (x - cx).abs() < n / 140 && (11 * n / 16..13 * n / 16).contains(&y) {
                        frame.pixels[i] = 0xffba3a;
                    }
                }
            }
            assert!(frame.has_labels());
            assert!(!frame.board_changed(&clean));
            for y in 11 * n / 16 - n / 32..11 * n / 16 + n / 32 {
                for x in cx - n / 40..cx + n / 40 {
                    if (x - cx).abs() > n / 140 {
                        frame.pixels[(y * n + x) as usize] = 0;
                    }
                }
            }
            assert!(frame.board_changed(&clean));
        }
    }

    #[test]
    fn empty_marked_cells_are_not_pawns() {
        let r = Rect { x: 0, y: 0, n: 608 };
        let mut im = Image {
            w: 608,
            h: 608,
            pixels: vec![0; 608 * 608],
        };
        draw(&mut im, r, false);
        for i in [0, 1, 7, 11, 45, 46, 63] {
            let cx = i % 8 * 76 + 38;
            let cy = i / 8 * 76 + 38;
            for dy in -11i32..=11 {
                for dx in -11i32..=11 {
                    if dx * dx + dy * dy <= 110 {
                        im.pixels[((cy + dy) * 608 + cx + dx) as usize] = 0x839765;
                    }
                }
            }
        }
        assert_eq!(im.read(r), Some([b'.'; 64]));
    }

    #[test]
    fn selected_lichess_square_does_not_hide_the_board() {
        let r = Rect { x: 0, y: 0, n: 320 };
        let mut im = Image {
            w: r.n,
            h: r.n,
            pixels: vec![0; 320 * 320],
        };
        draw(&mut im, r, false);
        for y in 80..120 {
            for x in 40..80 {
                im.pixels[y * 320 + x] = 0x656e3c;
            }
        }
        for _ in 0..2 {
            assert_eq!(im.read_pieces(r, true), Some([b'.'; 64]));
            im.pixels.reverse();
        }
    }

    #[test]
    fn turn_requires_a_pair_of_pawn_highlights() {
        let r = Rect { x: 0, y: 0, n: 568 };
        let cells = *b"r.bqkbnrpppppp.p..n...p.....N...................PPPPPPPPRNBQKB.R";
        let mut im = Image {
            w: r.n,
            h: r.n,
            pixels: vec![0; r.n as usize * r.n as usize],
        };
        draw(&mut im, r, false);
        assert_eq!(im.pawn_turn(r, &cells, false), None);
        for (row, color) in [(1, 0xcd6d4d), (2, 0xf9ae90)] {
            for y in row * 71..(row + 1) * 71 {
                for x in 6 * 71..7 * 71 {
                    im.pixels[y * 568 + x] = color;
                }
            }
            if row == 1 {
                assert_eq!(im.pawn_turn(r, &cells, false), None)
            }
        }
        assert_eq!(
            im.pawn_turn(r, &cells, false),
            Some(cozy_chess::Color::White)
        );
        im.pixels.reverse();
        assert_eq!(
            im.pawn_turn(r, &cells, true),
            Some(cozy_chess::Color::White)
        );
    }

    #[test]
    fn full_desktop_with_five_boards() {
        let mut im = Image {
            w: 1920,
            h: 1080,
            pixels: vec![0x1d1d1d; 1920 * 1080],
        };
        for (n, x, y) in [
            (608, 340, 122),
            (192, 340, 806),
            (192, 550, 806),
            (192, 760, 806),
            (447, 1330, 180),
        ] {
            draw(&mut im, Rect { x, y, n }, n != 608);
        }
        let start = std::time::Instant::now();
        let results = im.detect();
        println!("1920x1080 scan {:?}", start.elapsed());
        assert_eq!(results[0].n, 608);
        assert_eq!(results.len(), 5);
    }
    #[test]
    fn resized_with_thumbnails() {
        let mut im = Image {
            w: 1280,
            h: 900,
            pixels: vec![0x202020; 1280 * 900],
        };
        let old = Rect { x: 7, y: 6, n: 608 };
        draw(&mut im, old, false);
        for x in [8, 210, 412] {
            draw(&mut im, Rect { x, y: 670, n: 192 }, true)
        }
        assert_eq!(im.detect()[0], old);
        im.pixels.fill(0x202020);
        let small = Rect { n: 160, ..old };
        draw(&mut im, small, true);
        let found = im.detect();
        assert_eq!(found[0], small);
        assert!(old.near(found[0]));
    }
    #[test]
    fn wide_flat_board_keeps_its_left_column() {
        use cozy_chess::Square;
        let mut im = Image {
            w: 1920,
            h: 1080,
            pixels: vec![0x1d1d1d; 1920 * 1080],
        };
        let r = Rect {
            x: 306,
            y: 140,
            n: 928,
        };
        draw(&mut im, r, false);
        let boxes = im.detect();
        assert_eq!(boxes[0], r);
        assert_eq!(im.score(r), 64);
        assert_eq!(r.square(r.x + 4, r.y + 4, false), Some(Square::A8));
        assert_eq!(r.square(r.x + 4, r.y + 4, true), Some(Square::H1));
    }
}

// A pawn in transit can produce the same legal one-step move for several
// frames. Compare pixels against a fixed reference to catch slow movement too.
pub struct Settling {
    cells: [u8; 64],
    frame: Image,
    since: std::time::Instant,
    samples: u8,
}

impl Settling {
    // Start the quick search on the second sample, one frame before confirmation.
    pub fn should_prepare(&self) -> bool {
        self.samples == 2
    }

    pub fn ready(
        state: &mut Option<Self>,
        cells: [u8; 64],
        frame: &Image,
        now: std::time::Instant,
    ) -> bool {
        if let Some(s) = state {
            if s.cells == cells && !frame.board_changed(&s.frame) {
                s.samples = s.samples.saturating_add(1);
                return s.samples >= 3
                    && now.duration_since(s.since) >= std::time::Duration::from_millis(54);
            }
        }
        *state = Some(Self {
            cells,
            frame: Image {
                w: frame.w,
                h: frame.h,
                pixels: frame.pixels.clone(),
            },
            since: now,
            samples: 1,
        });
        false
    }
}

#[test]
fn moving_pawn_does_not_commit_a_short_move() {
    use std::time::{Duration, Instant};
    let now = Instant::now();
    for flip in [false, true] {
        let mut state = None;
        let mut frame = Image {
            w: 400,
            h: 400,
            pixels: vec![0x927c53; 160000],
        };
        let mut tick = |ms, y, uci: &str| {
            let mut board = cozy_chess::Board::default();
            board.play(uci.parse().unwrap());
            let mut a = crate::position::cells(&board);
            if flip {
                a.reverse()
            }
            frame.pixels.fill(0x927c53);
            for row in y..y + 20 {
                for col in 215..235 {
                    let i = (row * 400 + col) as usize;
                    frame.pixels[if flip { 159999 - i } else { i }] = 0xfefefe;
                }
            }
            Settling::ready(&mut state, a, &frame, now + Duration::from_millis(ms))
        };
        for (ms, y) in [(0, 280), (90, 270), (180, 260), (270, 250)] {
            assert!(!tick(ms, y, "e2e3"))
        }
        assert!(!tick(300, 215, "e2e4"));
        assert!(!tick(330, 215, "e2e4"));
        assert!(tick(360, 215, "e2e4"));
    }
}

#[test]
fn preview_once_before_confirmation() {
    use std::time::{Duration, Instant};
    let now = Instant::now();
    let mut state = None;
    let frame = Image {
        w: 400,
        h: 400,
        pixels: vec![0; 160000],
    };
    let b = cozy_chess::Board::default();
    for (offset, mv) in [(0, "e2e3"), (60, "e2e4")] {
        let mut next = b.clone();
        next.play(mv.parse().unwrap());
        for ms in [0, 30, 53, 54, 60, 90] {
            let ready = Settling::ready(
                &mut state,
                crate::position::cells(&next),
                &frame,
                now + Duration::from_millis(offset + ms),
            );
            assert_eq!(state.as_ref().unwrap().should_prepare(), ms == 30);
            assert_eq!(ready, ms >= 54);
            if offset == 0 && ms == 53 {
                break;
            }
        }
    }
}
