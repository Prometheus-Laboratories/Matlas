//! The textures of a tree as it grows, for the Grow trees window's
//! Procedural picture: sprays of leaves or needles, four of each species,
//! and each species' bark, drawn here once from their shapes. They are in
//! greys (and a little warmth here and there) that the picture colours:
//! the species' green, the light on each card.
//!
//! Without mipmaps (egui's wgpu has none), each spray is drawn twice, large
//! for a tree seen close and small for one seen whole, each pixel the mean
//! of several samples: a card of a few pixels stays a soft spray, not a
//! glitter of texels.

use egui::{Color32, ColorImage, Pos2, Rect, pos2};
use massif_core::treegen::Leaf;
use std::f32::consts::{PI, TAU};
use std::sync::OnceLock;

/// The large and the small sprays' cells, in pixels.
const BIG: usize = 96;
const SMALL: usize = 32;
/// Sprays per row of the atlas, and the atlas's size.
const ROW: usize = 8;
const W: usize = BIG * ROW;
const H: usize = BIG * 4 + SMALL * 3;

const KINDS: [Leaf; 5] = [Leaf::Oak, Leaf::Beech, Leaf::Birch, Leaf::Pine, Leaf::Spruce];

fn kind(leaf: Leaf) -> usize {
    KINDS.iter().position(|&k| k == leaf).unwrap_or(0)
}

/// Where in the atlas `leaf`'s spray `variant` is, the stem at the bottom
/// middle, in texture coordinates.
pub fn spray(leaf: Leaf, variant: u8, small: bool) -> Rect {
    let k = kind(leaf) * 4 + (variant & 3) as usize;
    let (cell, top) = if small { (SMALL, BIG * 4) } else { (BIG, 0) };
    let (x, y) = ((k % ROW) * cell, top + (k / ROW) * cell);
    Rect::from_min_max(pos2(x as f32 / W as f32, y as f32 / H as f32), pos2((x + cell) as f32 / W as f32, (y + cell) as f32 / H as f32))
}

/// Where `leaf`'s species' bark is: across it left to right, along it top
/// to bottom (it repeats that way).
pub fn bark(leaf: Leaf) -> Rect {
    let x = kind(leaf) * BIG;
    // (Half a pixel in on each side, so that the next tile does not bleed.)
    Rect::from_min_max(pos2((x as f32 + 0.5) / W as f32, (BIG * 3) as f32 / H as f32), pos2((x + BIG) as f32 / W as f32 - 0.5 / W as f32, (BIG * 4) as f32 / H as f32))
}

/// A point of plain white.
pub fn white() -> Pos2 {
    pos2((W as f32 - 4.0) / W as f32, (H as f32 - 4.0) / H as f32)
}

/// The atlas, drawn the first time it is asked for.
pub fn image() -> &'static ColorImage {
    static IMAGE: OnceLock<ColorImage> = OnceLock::new();
    IMAGE.get_or_init(draw)
}

fn hash(a: u32, b: u32) -> f32 {
    let mut h = a.wrapping_mul(0x9E37_79B1) ^ b.wrapping_mul(0x85EB_CA77);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    (h & 0xFFFF) as f32 / 65535.0
}

/// What a spray is made of, in its cell's units (0 to 1, y down).
enum Part {
    /// A stick from `a` to `b`, `w` half wide at `a` to `w2` at `b`.
    Stick { a: [f32; 2], b: [f32; 2], w: f32, w2: f32, grey: f32 },
    /// A leaf from its stem `at`, pointing `angle` (radians, 0 right, y
    /// down), `len` long and `wide` of its length at its widest.
    Leaf { at: [f32; 2], angle: f32, len: f32, wide: f32, grey: f32, warm: f32, shape: Shape },
}

#[derive(Clone, Copy)]
enum Shape {
    Oak,
    Beech,
    Birch,
}

impl Part {
    /// Its colour at `q` (grey, warmth), if it covers it.
    fn at(&self, q: [f32; 2], fine: bool) -> Option<(f32, f32)> {
        match *self {
            Part::Stick { a, b, w, w2, grey } => {
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let l2 = dx * dx + dy * dy;
                let t = (((q[0] - a[0]) * dx + (q[1] - a[1]) * dy) / l2.max(1e-9)).clamp(0.0, 1.0);
                let (px, py) = (a[0] + dx * t - q[0], a[1] + dy * t - q[1]);
                let r = w + (w2 - w) * t;
                (px * px + py * py <= r * r).then_some((grey, 0.3))
            }
            Part::Leaf { at, angle, len, wide, grey, warm, shape } => {
                let (s, c) = angle.sin_cos();
                let (x, y) = (q[0] - at[0], q[1] - at[1]);
                let u = (x * c + y * s) / len;
                let v = (-x * s + y * c) / len;
                if !(0.0..=1.0).contains(&u) {
                    return None;
                }
                let (half, edge) = outline(shape, u, wide);
                let a = v.abs();
                if a > half {
                    return None;
                }
                // The halves either side of the midrib a little apart, the
                // midrib and veins lighter, the rim darker.
                let mut g = grey * if v > 0.0 { 1.0 } else { 0.9 };
                if a < 0.012 + 0.01 * (1.0 - u) {
                    g += 0.12;
                } else if fine {
                    let vein = (u * 8.0 - a * 7.0).rem_euclid(1.0);
                    if vein < 0.08 {
                        g += 0.05;
                    }
                }
                if half - a < edge {
                    g *= 0.86;
                }
                Some((g.min(1.0), warm))
            }
        }
    }

    /// A box round it.
    fn bounds(&self) -> [f32; 4] {
        match *self {
            Part::Stick { a, b, w, w2, .. } => {
                let r = w.max(w2);
                [a[0].min(b[0]) - r, a[1].min(b[1]) - r, a[0].max(b[0]) + r, a[1].max(b[1]) + r]
            }
            Part::Leaf { at, len, .. } => [at[0] - len, at[1] - len, at[0] + len, at[1] + len],
        }
    }
}

/// A leaf's half width at `u` along it (0 its stem, 1 its tip), of its
/// length, and how wide its rim is.
fn outline(shape: Shape, u: f32, wide: f32) -> (f32, f32) {
    let stalk = 0.012;
    match shape {
        Shape::Oak => {
            // Widest past its middle, five rounded lobes a side, two small
            // ears at its foot.
            if u < 0.06 {
                return (stalk, 0.0);
            }
            let w = (PI * ((u - 0.06) / 0.94).powf(0.85)).sin().powf(0.7);
            let lobe = 0.56 + 0.44 * (PI * (4.3 * u + 0.15)).cos().abs().powf(0.6);
            (wide * 0.5 * w * if u < 0.16 { 0.75 } else { lobe }, 0.02)
        }
        Shape::Beech => {
            if u < 0.05 {
                return (stalk, 0.0);
            }
            let w = (PI * ((u - 0.05) / 0.95).powf(0.9)).sin().powf(0.75);
            (wide * 0.5 * w * (1.0 + 0.05 * (TAU * 8.0 * u).sin()), 0.018)
        }
        Shape::Birch => {
            if u < 0.08 {
                return (stalk, 0.0);
            }
            // Widest low, to a point, toothed.
            let w = (PI * ((u - 0.08) / 0.92).powf(0.6)).sin().powf(1.1);
            let tooth = 1.0 + 0.09 * ((u * 16.0).fract() - 0.5);
            (wide * 0.5 * w * tooth, 0.02)
        }
    }
}

/// The parts of `leaf`'s spray `variant`.
fn parts(leaf: Leaf, variant: u32) -> Vec<Part> {
    let r = |k: u32| hash(variant * 131 + 7, k);
    let mut out = Vec::new();
    let stick = |out: &mut Vec<Part>, a: [f32; 2], b: [f32; 2], w: f32| out.push(Part::Stick { a, b, w, w2: w * 0.6, grey: 0.42 });
    match leaf {
        Leaf::Oak => {
            // A short shoot ending in a rosette of five to seven lobed
            // leaves, two more on the way.
            let top = [0.5 + (r(1) - 0.5) * 0.12, 0.42 + r(2) * 0.08];
            stick(&mut out, [0.5, 1.0], top, 0.016);
            for k in 0..2 {
                let y = 0.78 - k as f32 * 0.14;
                let side = if (k + variant).is_multiple_of(2) { 1.0 } else { -1.0 };
                let a = -PI / 2.0 + side * (1.1 + r(10 + k) * 0.3);
                out.push(Part::Leaf { at: [0.5 + (top[0] - 0.5) * (1.0 - y), y], angle: a, len: 0.3 + r(20 + k) * 0.06, wide: 0.5, grey: 0.72 + r(30 + k) * 0.12, warm: r(40 + k) * 0.6, shape: Shape::Oak });
            }
            let n = 5 + (r(3) * 3.0) as u32;
            for k in 0..n {
                let t = k as f32 / (n - 1) as f32;
                // From behind (darker) to the front.
                let a = -PI / 2.0 + (t - 0.5) * 2.9 + (r(50 + k) - 0.5) * 0.35;
                let len = 0.36 + r(60 + k) * 0.14;
                let front = (k % 2) as f32;
                out.push(Part::Leaf { at: top, angle: a, len, wide: 0.48 + r(70 + k) * 0.08, grey: 0.7 + 0.18 * front + r(80 + k) * 0.1, warm: r(90 + k), shape: Shape::Oak });
            }
        }
        Leaf::Beech | Leaf::Birch => {
            // A zigzag twig, its leaves either side in one plane.
            let (shape, n, len, wide) = if leaf == Leaf::Beech { (Shape::Beech, 7, 0.27, 0.55) } else { (Shape::Birch, 8, 0.22, 0.62) };
            let mut p = [0.5, 1.0];
            let mut pts = vec![p];
            for k in 0..n {
                let side = if k % 2 == 0 { 1.0 } else { -1.0 };
                let q = [p[0] + side * 0.025 + (r(k) - 0.5) * 0.02, p[1] - 0.75 / n as f32];
                stick(&mut out, p, q, 0.012 * (1.0 - k as f32 / n as f32 * 0.5));
                p = q;
                pts.push(p);
            }
            for (k, &at) in pts.iter().enumerate().skip(1) {
                let k = k as u32;
                let side = if k.is_multiple_of(2) { 1.0 } else { -1.0 };
                let a = -PI / 2.0 + side * (0.95 + r(100 + k) * 0.35) * if k as usize == n as usize { 0.1 } else { 1.0 };
                out.push(Part::Leaf { at, angle: a, len: len * (0.85 + r(110 + k) * 0.3), wide, grey: 0.72 + r(120 + k) * 0.2, warm: r(130 + k), shape });
            }
        }
        Leaf::Pine => {
            // A shoot, its long needles in pairs along it, a tuft at its end.
            let top = [0.5 + (r(1) - 0.5) * 0.1, 0.45];
            stick(&mut out, [0.5, 1.0], top, 0.018);
            for k in 0..46 {
                let k = k as u32;
                let t = 0.25 + 0.75 * r(200 + k);
                let at = [0.5 + (top[0] - 0.5) * t, 1.0 - (1.0 - top[1]) * t];
                let side = if k.is_multiple_of(2) { 1.0 } else { -1.0 };
                let a = -PI / 2.0 + side * (0.25 + r(300 + k) * 0.7) * (1.2 - t * 0.5);
                let l = 0.3 + r(400 + k) * 0.18;
                out.push(Part::Stick { a: at, b: [at[0] + a.cos() * l, at[1] + a.sin() * l], w: 0.009, w2: 0.006, grey: 0.6 + r(500 + k) * 0.35 });
            }
        }
        Leaf::Spruce => {
            // A drooping spray: a twig with twigs aside, short needles all
            // round each.
            let mut twigs = vec![([0.5, 1.0], [0.5 + (r(1) - 0.5) * 0.1, 0.12])];
            for k in 0..4 {
                let k = k as u32;
                let t = 0.3 + k as f32 * 0.16;
                let at = [0.5, 1.0 - 0.88 * t];
                let side = if k.is_multiple_of(2) { 1.0 } else { -1.0 };
                let a = -PI / 2.0 + side * (0.8 + r(10 + k) * 0.3);
                let l = 0.32 * (1.0 - t * 0.6);
                twigs.push((at, [at[0] + a.cos() * l, at[1] + a.sin() * l]));
            }
            for (j, &(a, b)) in twigs.iter().enumerate() {
                stick(&mut out, a, b, if j == 0 { 0.012 } else { 0.008 });
                let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
                let n = ((dx * dx + dy * dy).sqrt() * 160.0) as u32;
                let base = dy.atan2(dx);
                for k in 0..n {
                    let kk = k + j as u32 * 1000;
                    let t = r(600 + kk).max(0.08);
                    let at = [a[0] + dx * t, a[1] + dy * t];
                    let side = if k.is_multiple_of(2) { 1.0 } else { -1.0 };
                    let ang = base + side * (0.6 + r(700 + kk) * 0.8);
                    let l = 0.05 + r(800 + kk) * 0.035;
                    out.push(Part::Stick { a: at, b: [at[0] + ang.cos() * l, at[1] + ang.sin() * l], w: 0.008, w2: 0.006, grey: 0.6 + r(900 + kk) * 0.35 });
                }
            }
        }
    }
    out
}

/// Draws `parts` into the image's cell at `(x, y)`, `cell` pixels wide, each
/// pixel the mean of `n`² samples.
fn paint(img: &mut ColorImage, parts: &[Part], x0: usize, y0: usize, cell: usize, n: usize) {
    let fine = cell >= BIG;
    let boxes: Vec<[f32; 4]> = parts.iter().map(Part::bounds).collect();
    for py in 0..cell {
        for px in 0..cell {
            let mut acc = [0.0f32; 4];
            for sy in 0..n {
                for sx in 0..n {
                    let q = [(px as f32 + (sx as f32 + 0.5) / n as f32) / cell as f32, (py as f32 + (sy as f32 + 0.5) / n as f32) / cell as f32];
                    // The topmost part over it.
                    let hit = parts.iter().zip(&boxes).rev().find_map(|(p, b)| if q[0] < b[0] || q[1] < b[1] || q[0] > b[2] || q[1] > b[3] { None } else { p.at(q, fine) });
                    if let Some((g, warm)) = hit {
                        acc[0] += g * (1.0 + 0.06 * warm);
                        acc[1] += g;
                        acc[2] += g * (1.0 - 0.18 * warm);
                        acc[3] += 1.0;
                    }
                }
            }
            let k = 1.0 / (n * n) as f32;
            let px8 = |v: f32| (v * k * 255.0).round().clamp(0.0, 255.0) as u8;
            img.pixels[(y0 + py) * W + x0 + px] = Color32::from_rgba_premultiplied(px8(acc[0]), px8(acc[1]), px8(acc[2]), px8(acc[3]));
        }
    }
}

/// A grey of bark at `(u, v)`: `u` across (0 to 1), `v` along, repeating
/// every 1.
fn bark_grey(leaf: Leaf, u: f32, v: f32) -> f32 {
    // Noise that repeats along: sums of waves of whole periods.
    let wave = |u: f32, v: f32, s: u32| -> f32 {
        let mut t = 0.0;
        for k in 1..4u32 {
            let ph = hash(s, k) * TAU;
            let ph2 = hash(s, k + 9) * TAU;
            t += ((TAU * k as f32 * v + ph + u * (3.0 + k as f32) * 2.1).sin() + (u * (5.0 + 3.0 * k as f32) + ph2 + (TAU * k as f32 * v).cos()).sin()) / k as f32;
        }
        t * 0.35
    };
    match leaf {
        Leaf::Oak => {
            // Ridged plates between deep furrows that run along, broken now
            // and then.
            let a = u * 6.0 + 0.55 * wave(u, v, 1);
            let d = ((a.fract() - 0.5).abs() * 2.0).powf(1.6);
            let crack = ((v * 6.0 + (a.floor() * 0.37).fract() * 3.0).fract() < 0.05) as u8 as f32;
            (0.95 - 0.6 * d - 0.25 * crack + 0.07 * wave(u * 3.0, v, 2)).clamp(0.25, 1.0)
        }
        Leaf::Beech => (0.92 + 0.06 * wave(u * 2.0, v, 3) - 0.18 * ((v * 9.0 + u * 0.5).fract() < 0.03 && hash((u * 10.0) as u32, (v * 9.0) as u32) < 0.4) as u8 as f32).clamp(0.5, 1.0),
        Leaf::Birch => {
            // White, with dark lenticels across it and patches at times.
            let band = (v * 14.0).floor();
            let dash = ((v * 14.0).fract() < 0.12 && (u * 2.5 + hash(band as u32, 5) * 3.0).fract() < 0.55) as u8 as f32;
            let patch = (wave(u * 1.5, v, 6) > 0.55) as u8 as f32;
            (1.0 - 0.7 * dash - 0.55 * patch).clamp(0.2, 1.0)
        }
        Leaf::Pine => {
            // Plates, cracked along and across.
            let a = u * 4.0 + 0.4 * wave(u, v, 7);
            let col = a.floor();
            let b = v * 5.0 + hash(col as u32, 8) * 2.0;
            let edge = ((a.fract() - 0.5).abs() * 2.0).max((b.fract() - 0.5).abs() * 2.0);
            (0.95 - 0.55 * edge.powf(3.0) + 0.06 * wave(u * 2.0, v, 9)).clamp(0.3, 1.0)
        }
        Leaf::Spruce => (0.8 + 0.12 * wave(u * 4.0, v * 1.0, 10) - 0.2 * ((v * 11.0 + (u * 5.0).floor() * 0.3).fract() < 0.1) as u8 as f32).clamp(0.4, 1.0),
    }
}

fn draw() -> ColorImage {
    let mut img = ColorImage::new([W, H], vec![Color32::TRANSPARENT; W * H]);
    for (ki, &leaf) in KINDS.iter().enumerate() {
        for v in 0..4u32 {
            let parts = parts(leaf, v + ki as u32 * 17);
            let k = ki * 4 + v as usize;
            paint(&mut img, &parts, (k % ROW) * BIG, (k / ROW) * BIG, BIG, 3);
            paint(&mut img, &parts, (k % ROW) * SMALL, BIG * 4 + (k / ROW) * SMALL, SMALL, 4);
        }
        // The bark: across left to right, along top to bottom.
        for py in 0..BIG {
            for px in 0..BIG {
                let mut g = 0.0;
                for s in 0..4 {
                    let (dx, dy) = ((s % 2) as f32 * 0.5 + 0.25, (s / 2) as f32 * 0.5 + 0.25);
                    g += bark_grey(leaf, (px as f32 + dx) / BIG as f32, (py as f32 + dy) / BIG as f32);
                }
                let g = (g * 0.25 * 255.0).round() as u8;
                img.pixels[(BIG * 3 + py) * W + ki * BIG + px] = Color32::from_gray(g);
            }
        }
    }
    for y in H - 8..H {
        for x in W - 8..W {
            img.pixels[y * W + x] = Color32::WHITE;
        }
    }
    img
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_atlas_has_sprays_bark_and_white() {
        let img = image();
        let at = |p: Pos2| img.pixels[(p.y * H as f32) as usize * W + (p.x * W as f32) as usize];
        assert_eq!(at(white()), Color32::WHITE);
        for leaf in KINDS {
            for small in [false, true] {
                let r = spray(leaf, 1, small);
                let (x0, y0) = ((r.min.x * W as f32) as usize, (r.min.y * H as f32) as usize);
                let cell = if small { SMALL } else { BIG };
                let covered = (0..cell * cell).filter(|&i| img.pixels[(y0 + i / cell) * W + x0 + i % cell].a() > 128).count();
                // A spray covers part of its cell, not none, not all.
                assert!(covered > cell * cell / 12 && covered < cell * cell * 3 / 4, "{leaf:?} small {small}: {covered} of {}", cell * cell);
            }
            assert!(at(bark(leaf).center()).a() == 255);
        }
    }
}
