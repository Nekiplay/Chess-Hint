use std::hash::{BuildHasher, RandomState};
pub type Point = (i32, i32);

pub struct Glide {
    start: Point,
    delta: (f64, f64),
    bend: f64,
    pub millis: u64,
}

impl Glide {
    pub fn new(start: Point, end: Point) -> Self {
        Self::with_seed(start, end, RandomState::new().hash_one((start, end)))
    }
    fn with_seed(start: Point, end: Point, seed: u64) -> Self {
        let delta = ((end.0 - start.0) as f64, (end.1 - start.1) as f64);
        let distance = delta.0.hypot(delta.1);
        let bend = ((seed & 65535) as f64 / 65535. - 0.5) * 0.16;
        let millis = (70. + distance.sqrt() * 7.).min(340.) as u64 + (seed >> 16) % 65;
        Self {
            start,
            delta,
            bend,
            millis,
        }
    }
    // SetCursorPos uses absolute pixels. Scale only elapsed time, preserving the target.
    pub fn tune(&mut self, dpi: u32, speed: u32, display_dpi: u32) {
        let gain = (dpi as f64 / 800.) * (speed as f64 / 10.) * (display_dpi as f64 / 96.);
        self.millis = (self.millis as f64 / gain.sqrt().clamp(0.5, 2.))
            .round()
            .clamp(65., 800.) as u64;
    }
    pub fn at(&self, elapsed: u64) -> Point {
        let t = elapsed.min(self.millis) as f64 / self.millis as f64;
        // Minimum-jerk timing along a quadratic arc.
        let u = t * t * t * (10. + t * (6. * t - 15.));
        let offset = 4. * u * (1. - u) * self.bend;
        let (dx, dy) = self.delta;
        (
            self.start.0 + (dx * u - dy * offset).round() as i32,
            self.start.1 + (dy * u + dx * offset).round() as i32,
        )
    }
}
#[test]
fn glides_vary_and_land_exactly() {
    let a = Glide::with_seed((-100, 10), (300, 10), 0);
    let b = Glide::with_seed((-100, 10), (300, 10), 131071);
    assert_ne!(a.millis, b.millis);
    assert_ne!(a.at(a.millis / 2), b.at(b.millis / 2));
    for g in [a, b] {
        assert_eq!(g.at(0), (-100, 10));
        assert_eq!(g.at(g.millis + 10), (300, 10));
        assert!((1..=g.millis).all(|t| g.at(t).0 >= g.at(t - 1).0));
    }
}

use crate::{perspective::Style, vision::Rect};
use cozy_chess::Square;

pub fn click_point(r: Rect, style: Option<Style>, flip: bool, sq: Square) -> Option<Point> {
    aim(r, style, flip, sq, RandomState::new().hash_one(sq))
}

fn aim(r: Rect, style: Option<Style>, flip: bool, sq: Square, seed: u64) -> Option<Point> {
    let i = (sq as i32) ^ if flip { 7 } else { 56 };
    // Sample an ellipse in board coordinates before projecting into screen space.
    let angle = (seed as u32 as f32) * std::f32::consts::TAU / u32::MAX as f32;
    let radius = (0.09 + 0.91 * ((seed >> 32) as f32 / u32::MAX as f32)).sqrt();
    let u = ((i % 8) as f32 + 0.5 + 0.18 * radius * angle.cos()) / 8.;
    let v = ((i / 8) as f32 + 0.5 + 0.22 * radius * angle.sin()) / 8.;
    let (dx, dy) = match style {
        Some(t) => t.point(r.n, u, v),
        None => (
            (u * r.n as f32).round() as i32,
            (v * r.n as f32).round() as i32,
        ),
    };
    let (x, y) = (r.x + dx, r.y + dy);
    let hit = match style {
        Some(t) => t.square(r, x, y, flip),
        None => r.square(x, y, flip),
    };
    (hit == Some(sq)).then_some((x, y))
}

#[test]
fn aim_stays_inside_target() {
    let r = Rect {
        x: -850,
        y: 60,
        n: 800,
    };
    for style in [
        None,
        Some(Style::Marble),
        Some(Style::Slate),
        Some(Style::Lichess),
    ] {
        for flip in [false, true] {
            for sq in Square::ALL {
                let mut points = std::collections::HashSet::new();
                for seed in [
                    0,
                    0xffffffff00000000,
                    0xffffffff40000000,
                    0xffffffff80000000,
                    0xffffffffc0000000,
                ] {
                    points.insert(aim(r, style, flip, sq, seed).unwrap());
                }
                assert_eq!(points.len(), 5);
            }
        }
    }
}

#[test]
fn speed_settings_preserve_target() {
    let duration = |dpi, speed, display| {
        let mut g = Glide::with_seed((0, 0), (500, 200), 10);
        g.tune(dpi, speed, display);
        assert_eq!(g.at(g.millis), (500, 200));
        g.millis
    };
    let default = duration(800, 10, 96);
    assert!(duration(1600, 10, 96) < default);
    assert!(duration(800, 5, 96) > default);
    assert!(duration(800, 10, 144) < default);
    assert_eq!(duration(1600, 5, 96), default);
}
