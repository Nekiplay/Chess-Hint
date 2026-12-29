// Projective camera profiles in units of capture width. On oblique views
// the capture covers the interior: outer corners can be off screen.
use super::*;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Camera {
    Oblique,
    Table,
    Mobile,
    Display,
    Flat,
}
use Camera::*;
impl Camera {
    pub fn matrix(self) -> [f32; 8] {
        match self {
            Flat => [1., 0., 0., 0., 1., 0., 0., 0.],
            Oblique => [
                1.0547, 0.5593, -0.3483, -0.3733, 0.6383, 0.3733, 0.098, -0.1616,
            ],
            Table => [0.576, -0.449, 0.392, 0.19, 0.353, 0., -0.093, -0.172],
            Mobile => [0.614, -0.195, 0.195, 0., 0.42, 0., 0., -0.386],
            Display => [0.628, 0.39, 0., -0.2, 0.193, 0.2, 0.236, -0.218],
        }
    }
    pub fn point(self, n: i32, u: f32, v: f32) -> (i32, i32) {
        let [a, b, c, d, e, f, g, h] = self.matrix();
        let k = n as f32 / (1. + g * u + h * v);
        (
            ((a * u + b * v + c) * k).round() as i32,
            ((d * u + e * v + f) * k).round() as i32,
        )
    }
    pub fn height(self) -> f32 {
        match self {
            Flat => 1.,
            Oblique => 1.207,
            Table => 0.739,
            Mobile => 0.684,
            Display => 0.503,
        }
    }
}
type Probe = [(i32, i32); 4];
fn probes(cam: Camera, n: i32, d: f32) -> Vec<Probe> {
    let mut out = Vec::with_capacity(49);
    for y in 1..8 {
        for x in 1..8 {
            let sign = if ((x + y) % 2 == 0) != matches!(cam, Oblique | Table) {
                d
            } else {
                -d
            };
            out.push(
                [(-d, -sign), (d, sign), (d, -sign), (-d, sign)]
                    .map(|(u, v)| cam.point(n, (x as f32 + u) / 8., (y as f32 + v) / 8.)),
            );
        }
    }
    out
}
// Alternating polarity suppresses straight edges. Count only intersections
// having two bright and two dark quadrants, tolerating occlusion by pieces.
fn contrast(im: &Image, x: i32, y: i32, grid: &[Probe]) -> i32 {
    let mut sum = 0;
    for probe in grid {
        let [a, b, c, d] = probe.map(|(i, j)| {
            let (u, v) = (x + i, y + j);
            if (0..im.w).contains(&u) && (0..im.h).contains(&v) {
                ((im.at(u, v) >> 8) & 255) as i32
            } else {
                128
            }
        });
        sum += (a.min(b) - c.max(d)).clamp(0, 75) - (c.min(d) - a.max(b)).clamp(0, 75);
    }
    sum
}
pub fn score(im: &Image, r: Rect, cam: Camera) -> i32 {
    contrast(im, r.x, r.y, &probes(cam, r.n, 0.18)) / 8
}
pub fn find(im: &Image) -> Option<(Rect, Style)> {
    let mut best = (0, Rect::default(), Mobile);
    for cam in [Flat, Oblique, Table, Mobile, Display] {
        let mut n = im.w.min((im.h as f32 / cam.height()) as i32);
        let mut candidates = Vec::new();
        while n >= 200 {
            let h = Photo(cam).height(n);
            let step = (n / 52).max(5);
            let grid = probes(cam, n, 0.23);
            let sparse: Vec<_> = [9, 11, 15, 19, 24, 29, 33, 37, 39]
                .map(|i| grid[i])
                .to_vec();
            for y in (0..=im.h - h).step_by(step as usize) {
                for x in (0..=im.w - n).step_by(step as usize) {
                    if contrast(im, x, y, &sparse) < 80 {
                        continue;
                    }
                    let s = contrast(im, x, y, &grid);
                    if s >= 700 {
                        candidates.push((s, Rect { x, y, n }));
                    }
                }
            }
            n -= n / 22;
        }
        candidates.sort_unstable_by_key(|p| -p.0);
        for (_, mut r) in candidates.into_iter().take(12) {
            for (div, d) in [(70, 0.19), (160, 0.14), (320, 0.11)] {
                let step = (r.n / div).max(1);
                let mut local = (0, r);
                for k in -2..=2 {
                    let width = r.n + k * step;
                    let grid = probes(cam, width, d);
                    for i in -2..=2 {
                        for j in -2..=2 {
                            let q = Rect {
                                x: r.x + i * step,
                                y: r.y + j * step,
                                n: width,
                            };
                            if q.x < 0
                                || q.y < 0
                                || q.x + width > im.w
                                || q.y + Photo(cam).height(width) > im.h
                            {
                                continue;
                            }
                            let s = contrast(im, q.x, q.y, &grid);
                            if s > local.0 {
                                local = (s, q)
                            }
                        }
                    }
                }
                r = local.1;
            }
            let s = (contrast(im, r.x, r.y, &probes(cam, r.n, 0.13))
                + 2 * contrast(im, r.x, r.y, &probes(cam, r.n, 0.22)))
                / 3;
            // Verify that the crossings persist close to the fitted grid.
            // A trapezoid can otherwise cover only the centre of a flat board.
            let tight = contrast(im, r.x, r.y, &probes(cam, r.n, 0.075));
            let s = if matches!(cam, Mobile | Flat) {
                (s + tight) / 2
            } else {
                s
            };
            if s > best.0 {
                best = (s, r, cam)
            }
        }
    }
    (best.0 >= 1200).then_some((best.1, Photo(best.2)))
}
