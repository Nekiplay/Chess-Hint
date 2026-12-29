// Feature layout and row-major weights correspond to tools/scenes/train.py.
use crate::vision::Image;
use std::sync::LazyLock;
static WEIGHTS: LazyLock<Vec<f32>> = LazyLock::new(|| {
    include_bytes!("occupancy.bin")
        .chunks_exact(4)
        .map(|p| f32::from_le_bytes(p.try_into().unwrap()))
        .collect()
});

pub fn classify(im: &Image, a: f32, h: f32) -> [i8; 64] {
    let (hidden, output) = WEIGHTS.split_at(48 * 247);
    std::array::from_fn(|i| {
        let x = (i % 8) as f32 + 0.5;
        let y = (i / 8) as f32 + 0.5;
        let scale = im.w as f32 * a / (1. - y * (1. - a) / 8.) / 8.;
        let mut input = [1.; 247];
        for v in 0..9 {
            for u in 0..9 {
                let xx = im.w as f32 * 0.5 + scale * (x - 4. + (u as f32 - 4.) * 0.092);
                let yy = scale * (y * h + (v as f32 - 6.) * 0.102);
                let [b, g, r, _] = im
                    .at(
                        (xx.round() as i32).clamp(0, im.w - 1),
                        (yy.round() as i32).clamp(0, im.h - 1),
                    )
                    .to_le_bytes();
                let j = 3 * (v * 9 + u);
                input[j..j + 3].copy_from_slice(&[
                    r as f32 / 255.,
                    g as f32 / 255.,
                    b as f32 / 255.,
                ]);
            }
        }
        input[243..246].copy_from_slice(&[h, x / 8., y / 8.]);
        let mut layer = [1.; 49];
        for (z, w) in layer.iter_mut().zip(hidden.chunks_exact(247)) {
            *z = dot(&input, w).max(0.);
        }
        let k = output
            .chunks_exact(49)
            .map(|w| dot(&layer, w))
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .unwrap()
            .0;
        [0, 1, -1][k]
    })
}
fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}
