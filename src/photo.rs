// Projective camera profiles in units of capture width. On oblique views
// the capture covers the interior: outer corners can be off screen.
use super::*;
#[path = "grid_fit.rs"]
mod grid_fit;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Camera {
    Oblique,
    Table,
    Mobile,
    Display,
    Calibrated(usize),
}
use Camera::*;
impl Camera {
    pub fn size(self) -> usize {
        if let Calibrated(i) = self {
            grid_fit::view(i).2
        } else {
            8
        }
    }
    pub fn matrix(self) -> [f32; 8] {
        match self {
            Calibrated(i) => grid_fit::view(i).1,
            Oblique => [
                1.0547, 0.5593, -0.3483, -0.3733, 0.6383, 0.3733, 0.098, -0.1616,
            ],
            Table => [0.581, -0.430, 0.374, 0.197, 0.350, 0., -0.097, -0.157],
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
            Calibrated(i) => grid_fit::view(i).0,
            Oblique => 1.207,
            Table => 0.733,
            Mobile => 0.684,
            Display => 0.503,
        }
    }
}
pub fn score(im: &Image, r: Rect, cam: Camera) -> i32 {
    grid_fit::score(im, r, cam)
}
pub fn find(im: &Image) -> Option<(Rect, Style)> {
    let (r, cam) = grid_fit::find(im)?;
    let mut sums = [0i64; 3];
    let mut count = 0;
    for i in 0..64 {
        for (du, dv) in [(0.25, 0.25), (0.75, 0.75), (0.25, 0.75), (0.75, 0.25)] {
            let u = ((i % 8) as f32 + du) / 8.;
            let v = ((i / 8) as f32 + dv) / 8.;
            let (dx, dy) = cam.point(r.n, u, v);
            let (x, y) = (r.x + dx, r.y + dy);
            if (0..im.w).contains(&x) && (0..im.h).contains(&y) {
                let [b, g, red, _] = im.at(x, y).to_le_bytes();
                sums[0] += red as i64;
                sums[1] += g as i64;
                sums[2] += b as i64;
                count += 1;
            }
        }
    }
    if count == 0 || sums[0] < sums[2] || sums[1] < sums[2] {
        return None;
    }
    Some((r, Photo(cam)))
}
