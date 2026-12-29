// Normalised camera calibrations, sorted by projected height.
// (height / capture width, unit square homography, grid size)
#[rustfmt::skip]
const VIEWS: &[(f32, [f32;8],usize)] = &[
    (0.3824, [0.8197, -0.0843, 0.0762, -0.0002, 0.3036, 0.0002, 0.009, -0.2056], 8),
    (0.3922, [0.7321, -0.1223, 0.1149, 0.0004, 0.2809, 0.0, -0.014, -0.2686], 8),
    (0.3932, [0.6105, 0.6587, -0.0102, -0.2158, 0.0923, 0.2158, 0.4624, -0.2162], 8),
    (0.4131, [0.5896, -0.1865, 0.1806, 0.0007, 0.238, 0.0, 0.0016, -0.4238], 8),
    (0.5061, [0.606, -0.2582, 0.2023, 0.0055, 0.2454, 0.0, -0.0132, -0.4911], 8),
    (0.5557, [0.6778, 0.2825, -0.0102, -0.1575, 0.3207, 0.1575, 0.0799, -0.1394], 8),
    (0.5569, [0.569, 0.4587, -0.0102, -0.2443, 0.2479, 0.2443, 0.1234, -0.1162], 8),
    (0.5571, [0.7677, -0.128, 0.1204, 0.0073, 0.4119, 0.0, 0.0068, -0.2544], 8),
    (0.5597, [0.7042, -0.1366, 0.1298, 0.0007, 0.3768, 0.0, 0.017, -0.3267], 8),
    (0.5676, [0.6439, -0.2002, 0.2382, 0.0, 0.3281, 0.1052, 0.0, -0.3561], 8),
    (0.5832, [0.6096, 0.3914, -0.0102, -0.2236, 0.2893, 0.2236, 0.1013, -0.1205], 8),
    (0.6035, [0.7121, 0.1772, -0.0102, -0.1284, 0.3307, 0.1284, 0.1094, -0.2391], 8),
    (0.6182, [0.7238, -0.1471, 0.1926, -0.0102, 0.4043, 0.1522, -0.0068, -0.2689], 8),
    (0.6349, [0.5507, 0.5129, -0.0102, -0.3034, 0.233, 0.3034, 0.1979, -0.1552], 8),
    (0.6441, [0.7146, 0.1969, -0.0102, -0.1584, 0.3772, 0.1584, 0.0607, -0.1685], 8),
    (0.6672, [0.4773, -0.4429, 0.434, 0.207, 0.3081, 0.0, -0.0979, -0.1301], 8),
    (0.668, [0.8766, -0.0598, 0.0511, -0.0044, 0.5655, 0.0044, 0.006, -0.1469], 8),
    (0.6699, [0.5627, 0.4552, -0.0102, -0.2941, 0.3034, 0.2941, 0.1055, -0.1079], 8),
    (0.7119, [0.5909, 0.4014, -0.0102, -0.3055, 0.2852, 0.3055, 0.1425, -0.1703], 8),
    (0.7153, [0.6966, -0.1716, 0.1644, -0.0118, 0.4881, 0.0118, -0.0218, -0.2958], 8),
    (0.7296, [0.7883, -0.1228, 0.1152, 0.0218, 0.542, 0.0, 0.0251, -0.2523], 8),
    (0.7479, [0.6932, 0.5269, -0.1098, -0.2986, 0.3466, 0.2986, 0.1379, -0.1374], 8),
    (0.7686, [0.6811, 0.2666, -0.0102, -0.2178, 0.3138, 0.2178, 0.2365, -0.3084], 8),
    (0.9756, [1.0221, 0.0004, -0.0102, 0.0004, 0.977, 0.0, 0.0016, 0.0014], 8),
    (1.0, [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0], 8),
    (1.024, [1.0189, 0.0012, -0.0102, -0.0015, 1.0242, 0.0015, -0.0015, 0.0017], 10),
];
use super::{Camera, Image, Rect};
use Camera::Calibrated;

pub(super) fn view(i: usize) -> (f32, [f32; 8], usize) {
    VIEWS[i]
}

// Sample both sides of each interior edge. The expected sign alternates
// after each square. A piece can hide a line but cannot dominate the sum.
type Pair = [(i32, i32); 2];
fn stencil(cam: Camera, n: i32, delta: f32, offsets: &[f32]) -> Vec<Pair> {
    let k = cam.size();
    let mut samples = Vec::with_capacity(2 * k * (k - 1) * offsets.len());
    for &t in offsets {
        for a in 1..k {
            for b in 0..k {
                let d = if (a + b) % 2 == 0 { delta } else { -delta };
                let d = if matches!(cam, Camera::Table | Camera::Oblique) {
                    -d
                } else {
                    d
                };
                for axis in [false, true] {
                    samples.push([d, -d].map(|s| {
                        let u = (a as f32 + s) / k as f32;
                        let v = (b as f32 + t) / k as f32;
                        if axis {
                            cam.point(n, v, u)
                        } else {
                            cam.point(n, u, v)
                        }
                    }));
                }
            }
        }
    }
    samples
}
fn strength(cam: Camera, im: &Image, x: i32, y: i32, samples: &[Pair]) -> i32 {
    let mut sum = 0;
    for &[p, q] in samples {
        let pixel = |(i, j): (i32, i32)| {
            let (x, y) = (x + i, y + j);
            if (0..im.w).contains(&x) && (0..im.h).contains(&y) {
                ((im.at(x, y) >> 8) & 255) as i32
            } else {
                128
            }
        };
        sum += (pixel(p) - pixel(q)).clamp(-86, 86);
    }
    (if matches!(cam, Calibrated(_)) {
        sum.abs()
    } else {
        sum
    }) * 10
        / samples.len() as i32
}

pub(super) fn score(im: &Image, r: Rect, cam: Camera) -> i32 {
    strength(cam, im, r.x, r.y, &stencil(cam, r.n, 0.12, &[0.24, 0.76])) / 2
}

fn refine(im: &Image, cam: Camera, mut r: Rect) -> (i32, Rect) {
    for (div, d) in [
        (50, 0.18),
        (110, 0.11),
        (230, 0.065),
        (490, 0.033),
        (1000, 0.018),
    ] {
        let step = (r.n / div).max(1);
        let mut best = (-1, r);
        for k in -2..=2 {
            let width = r.n + k * step;
            let h = (width as f32 * cam.height()).round() as i32;
            if width > im.w || h > im.h {
                continue;
            }
            let mut samples = stencil(cam, width, d, &[0.18, 0.5, 0.82]);
            if d < 0.09 {
                samples.extend(stencil(cam, width, 0.16, &[0.28, 0.72]));
            }
            for i in -2..=2 {
                for j in -2..=2 {
                    let x = (r.x + i * step).clamp(0, im.w - width);
                    let y = (r.y + j * step).clamp(0, im.h - h);
                    let s = strength(cam, im, x, y, &samples);
                    if s > best.0 {
                        best = (s, Rect { x, y, n: width });
                    }
                }
            }
        }
        r = best.1;
    }
    let at = |d| {
        strength(
            cam,
            im,
            r.x,
            r.y,
            &stencil(cam, r.n, d, &[0.15, 0.32, 0.68, 0.85]),
        )
    };
    ((at(0.055) * 2 + at(0.15)) / 3, r)
}

pub(super) fn find(full: &Image) -> Option<(Rect, Camera)> {
    // Bound the coarse pass independently of monitor resolution. Refine in
    // native pixels to avoid rounding small cells twice.
    let scale = (full.w.max(full.h) as f32 / 384.).max(1.);
    let w = (full.w as f32 / scale).round() as i32;
    let h = (full.h as f32 / scale).round() as i32;
    let mut im = Image {
        w,
        h,
        pixels: Vec::with_capacity((w * h) as usize),
    };
    for y in 0..h {
        for x in 0..w {
            im.pixels.push(full.at(
                (((x as f32 + 0.5) * scale) as i32).min(full.w - 1),
                (((y as f32 + 0.5) * scale) as i32).min(full.h - 1),
            ))
        }
    }
    let mut candidates = Vec::new();
    for cam in (0..VIEWS.len()).map(Calibrated).chain([
        Camera::Mobile,
        Camera::Table,
        Camera::Oblique,
        Camera::Display,
    ]) {
        let mut n = w.min((h as f32 / cam.height()) as i32);
        let mut top = [(0, Rect::default()); 3];
        while n >= 105 {
            let samples = stencil(cam, n, 0.24, &[0.26]);
            let sparse = [
                3, 9, 14, 18, 24, 31, 37, 43, 48, 54, 60, 65, 73, 78, 84, 89, 95, 101, 106, 111,
            ]
            .map(|k| samples[k]);
            let step = (n / 30).max(3);
            let height = (n as f32 * cam.height()).round() as i32;
            for y in (0..=h - height).step_by((step / 2).max(2) as usize) {
                for x in (0..=w - n).step_by(step as usize) {
                    if strength(cam, &im, x, y, &sparse) < 180 {
                        continue;
                    }
                    let s = strength(cam, &im, x, y, &samples);
                    if s > top[2].0 && s > 125 {
                        top[2] = (s, Rect { x, y, n });
                        top.sort_unstable_by_key(|v| -v.0);
                    }
                }
            }
            n -= n / 15;
        }
        for (s, r) in top {
            if s > 0 {
                candidates.push((s, cam, r))
            }
        }
    }
    candidates.sort_unstable_by_key(|p| -p.0);
    let px = |x: i32| (x as f32 * scale).round() as i32;
    let mut best = (0, Rect::default(), Calibrated(0));
    // A subgrid of a 10x10 board can look like a perfect 8x8. Keep
    // both hypotheses until the outer rows have been checked.
    let mut finalists = Vec::new();
    for (_, cam, r) in candidates
        .into_iter()
        .enumerate()
        .filter(|(k, (_, cam, _))| *k < 10 || cam.size() == 10)
        .map(|p| p.1)
    {
        let (s, q) = refine(
            full,
            cam,
            Rect {
                x: px(r.x),
                y: px(r.y),
                n: px(r.n),
            },
        );
        finalists.push((s, q, cam));
    }
    finalists.sort_unstable_by_key(|v| -v.0);
    for (s, r, cam) in finalists.into_iter().take(5) {
        let factor = cam.size() as i32;
        let mut accept = |s: i32, r| {
            let weighted = s * factor / 8;
            if s >= 235 && weighted > best.0 {
                best = (weighted, r, cam)
            }
        };
        accept(s, r);
        // Full-cell aliases can survive a fit when one edge is hidden.
        let mid = cam.point(r.n, 0.5, 0.5);
        let grid = stencil(cam, r.n, 0.18, &[0.18, 0.82]);
        for (u, v) in [(0., 1.), (1., 0.), (0., -1.), (-1., 0.)] {
            let z = cam.point(r.n, 0.5 + u / factor as f32, 0.5 + v / factor as f32);
            let x = r.x + z.0 - mid.0;
            let y = r.y + z.1 - mid.1;
            if strength(cam, full, x, y, &grid) > s * 2 / 3 {
                let (t, q) = refine(full, cam, Rect { x, y, n: r.n });
                accept(t, q)
            }
        }
    }
    (best.0 >= 255 && score(full, best.1, best.2) >= 180).then_some((best.1, best.2))
}
