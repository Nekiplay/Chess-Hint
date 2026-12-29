// Camera profiles measured at the outer edges of the playing surface.
use crate::{
    position::{cells, Cells, Position},
    vision::{Image, Rect},
};
use cozy_chess::Board;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    Slate,
    Marble,
    Wood,
    Mono,
}
use Style::*;
impl Style {
    fn params(self) -> (f32, f32) {
        match self {
            Slate => (0.785, 0.758),
            Marble => (0.71, 0.654),
            Wood => (0.908, 0.843),
            Mono => (1., 1.),
        }
    }
    pub fn height(self, n: i32) -> i32 {
        (n as f32 * self.params().1).round() as i32
    }
    pub fn point(self, n: i32, u: f32, v: f32) -> (i32, i32) {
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
            Slate if (76..140).contains(&r) && (9..32).contains(&(b - r)) && (g - r).abs() < 9 => {
                -1
            }
            Slate if r > 211 && (2..25).contains(&(r - b)) && (g - b).abs() < 13 => 1,
            Marble if (136..205).contains(&g) && g >= r + 2 && (g - b).abs() < 19 => -1,
            Marble if g > 210 && g - b > 10 && g >= r - 4 => 1,
            Wood if r > 205 && r - g > 32 && g - b > 30 => 1,
            Wood if (101..204).contains(&r) && r - g > 38 && g - b > 19 => -1,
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
            Marble if r - b > 30 && r > 135 && r > g + 5 => 1,
            Wood if r < 127 && g < 86 && r - b < 79 => -1,
            Wood if r > 187 && g > 153 && r - g < 44 => 1,
            Mono if (30..133).contains(&g) => -1,
            Mono if (151..245).contains(&g) => 1,
            _ => 0,
        }
    }
    fn score(self, im: &Image, r: Rect) -> i32 {
        if r.x < 0 || r.y < 0 || r.x + r.n > im.w || r.y + self.height(r.n) > im.h {
            return 0;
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
    pub fn read(self, im: &Image, old: Option<&Position>, seed: Option<&Board>) -> Option<Cells> {
        let n = im.w;
        if self.score(im, Rect { x: 0, y: 0, n }) < 142 {
            return None;
        }
        let mut observed = [0i8; 64];
        for (i, s) in observed.iter_mut().enumerate() {
            let mut count = 0i32;
            for v in [0.43, 0.54, 0.65, 0.73] {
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
        resolve(observed, old, seed)
    }
}
fn resolve(obs: [i8; 64], old: Option<&Position>, seed: Option<&Board>) -> Option<Cells> {
    let mut best = None;
    let mut error = 3;
    let mut ambiguous = false;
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
            ambiguous = true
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
    if ambiguous {
        None
    } else {
        best
    }
}
// Each pair of adjacent checkerboard intersections can be on the middle
// rank. Validate the whole projected grid before accepting that hypothesis.
pub fn detect(im: &Image) -> Vec<(Rect, Style)> {
    let mut found = Vec::new();
    for y in 3..im.h - 3 {
        let mut last = [-10000; 4];
        for x in 3..im.w - 3 {
            let a = im.at(x - 2, y - 2);
            let b = im.at(x + 1, y - 2);
            if ((a >> 8) & 255).abs_diff((b >> 8) & 255) < 42
                || (a & 255).abs_diff(im.at(x + 1, y + 1) & 255) > 29
                || (b & 255).abs_diff(im.at(x - 2, y + 1) & 255) > 29
            {
                continue;
            }
            for (j, style) in [Slate, Marble, Wood, Mono].into_iter().enumerate() {
                if style.tile(a) == 0
                    || style.tile(a) != -style.tile(b)
                    || style.tile(im.at(x - 1, y - 2)) == style.tile(im.at(x, y - 2))
                {
                    continue;
                }
                let d = x - last[j];
                last[j] = x;
                if d < 22 || d > im.w / 6 {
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
                            let score = style.score(im, q);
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
    found
}
#[test]
fn projected_boards() {
    for (t, n, col) in [
        (Slate, 843, [0xebdfda, 0x5e5c6c, 0xbda77b, 0x181818]),
        (Marble, 438, [0xeaf0d4, 0xa0afa7, 0xcba977, 0x493333]),
        (Wood, 627, [0xffbf78, 0x904821, 0xffefce, 0x482f24]),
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
                    im.pixels[(y * n + x) as usize] = col[(i / 8 + i % 8) % 2];
                }
            }
        }
        let mut b = Board::default();
        let mut prev = None;
        for mv in ["", "d2d4", "d7d5"] {
            if !mv.is_empty() {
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
                for y in cy - h / 30..cy + h / 30 {
                    for x in cx - n / 34..cx + n / 34 {
                        frame.pixels[(y * n + x) as usize] =
                            col[if p.is_ascii_uppercase() { 2 } else { 3 }];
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
            prev = Position::read(a.unwrap(), prev.as_ref(), None);
        }
    }
}
