//! **Forest river**, a background of the home screen: a river seen from
//! above, winding through a forest between low banks of sandy rock, laid in
//! blocks as the pond is — a cell every [`crate::pond::CELL`] points, each
//! one colour, a bevel over the grid.
//!
//! The view is fixed, straight down but for the trees' shadows. The banks,
//! boulders, grass and most trees are drawn once for a size and theme; each
//! frame lays the water again — its ripples and sparkles drifting
//! downstream, foam flickering at the little falls and around the rocks —
//! and a few crowns swaying by a cell.
//!
//! Light comes from the top left, shadows fall to the bottom right. The
//! light theme is a summer day; the dark one a dusk, the low sun warm
//! from the left, long shadows, the water's ripples catching the sky's
//! orange and pink, a few fireflies. In high contrast the colours turn to greys.

use crate::pond::CELL;
use crate::theme::Palette;
use egui::{Color32, Rect, pos2, vec2};

/// Frames a second while the water moves.
pub const FPS: f64 = 12.0;

type Rgb = [f32; 3];

fn hex(v: u32) -> Rgb {
    [((v >> 16) & 255) as f32 / 255.0, ((v >> 8) & 255) as f32 / 255.0, (v & 255) as f32 / 255.0]
}

#[inline]
fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

#[inline]
fn scale(a: Rgb, k: f32) -> Rgb {
    [a[0] * k, a[1] * k, a[2] * k]
}

#[inline]
fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A value from -1 to 1 for whole numbers `i`, `j` and a seed.
#[inline]
fn hash(i: i32, j: i32, seed: u32) -> f32 {
    let mut h = (i as u32).wrapping_mul(0x9e37_79b1) ^ (j as u32).wrapping_mul(0x85eb_ca6b) ^ seed.wrapping_mul(0xc2b2_ae35);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 12;
    (h & 0xffff) as f32 / 32767.5 - 1.0
}

/// Smooth noise over the plane, -1 to 1.
fn noise(x: f32, y: f32, seed: u32) -> f32 {
    let (i, j) = (x.floor(), y.floor());
    let (fx, fy) = (x - i, y - j);
    let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let (i, j) = (i as i32, j as i32);
    let a = hash(i, j, seed) + (hash(i + 1, j, seed) - hash(i, j, seed)) * sx;
    let b = hash(i, j + 1, seed) + (hash(i + 1, j + 1, seed) - hash(i, j + 1, seed)) * sx;
    a + (b - a) * sy
}

fn fbm(x: f32, y: f32, seed: u32) -> f32 {
    noise(x, y, seed) * 0.55 + noise(x * 2.03, y * 2.03, seed + 1) * 0.3 + noise(x * 4.1, y * 4.1, seed + 2) * 0.15
}

// ------------------------------------------------------------- colours --

/// The kinds of plant, each with four tones from shade to light.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Teal,
    BlueGreen,
    Olive,
    Moss,
    Orange,
    Mustard,
    Blossom,
    Lilac,
    Bush,
}

impl Kind {
    fn tones(self) -> [Rgb; 4] {
        let t = |a, b, c, d| [hex(a), hex(b), hex(c), hex(d)];
        match self {
            Kind::Teal => t(0x123532, 0x1d4a45, 0x2a625a, 0x3f7d70),
            Kind::BlueGreen => t(0x15303d, 0x1f4554, 0x2d5d6c, 0x447987),
            Kind::Olive => t(0x4a5620, 0x667530, 0x84933e, 0xa4ad54),
            Kind::Moss => t(0x33491d, 0x48642a, 0x60823a, 0x7fa04e),
            Kind::Orange => t(0x8a4320, 0xb05c28, 0xcf7a34, 0xe89b4c),
            Kind::Mustard => t(0x8a6a1e, 0xae8b29, 0xcca838, 0xe3c35a),
            Kind::Blossom => t(0x7e2b5b, 0xa53f79, 0xc85898, 0xe37fb6),
            Kind::Lilac => t(0x6a5a92, 0x8672b0, 0xa38fcc, 0xc1b0e4),
            Kind::Bush => t(0x3e5524, 0x54702f, 0x6a8a3a, 0x86a54c),
        }
    }

    fn conifer(self) -> bool {
        matches!(self, Kind::Teal | Kind::BlueGreen)
    }
}

/// The ground's and the water's colours, by day.
struct Tones {
    grass: [Rgb; 4],
    rock: [Rgb; 4],
    stone: [Rgb; 3],
    deep: Rgb,
    shallow: Rgb,
    ripple: Rgb,
    sparkle: Rgb,
    foam: Rgb,
}

const DAY: Tones = Tones {
    grass: [[0.49, 0.52, 0.22], [0.60, 0.58, 0.25], [0.72, 0.62, 0.27], [0.80, 0.68, 0.32]],
    rock: [[0.55, 0.46, 0.34], [0.69, 0.58, 0.42], [0.79, 0.68, 0.51], [0.87, 0.78, 0.61]],
    stone: [[0.38, 0.39, 0.39], [0.55, 0.56, 0.55], [0.71, 0.72, 0.70]],
    deep: [0.20, 0.32, 0.43],
    shallow: [0.33, 0.47, 0.57],
    ripple: [0.52, 0.65, 0.73],
    sparkle: [0.93, 0.96, 0.97],
    foam: [0.95, 0.97, 0.96],
};

const DUSK: Tones = Tones {
    grass: [[0.13, 0.12, 0.07], [0.17, 0.15, 0.08], [0.21, 0.17, 0.09], [0.25, 0.20, 0.10]],
    rock: [[0.22, 0.15, 0.15], [0.31, 0.21, 0.19], [0.41, 0.27, 0.23], [0.52, 0.34, 0.26]],
    stone: [[0.12, 0.10, 0.13], [0.22, 0.18, 0.21], [0.34, 0.26, 0.27]],
    deep: [0.11, 0.10, 0.23],
    shallow: [0.17, 0.14, 0.30],
    ripple: [0.62, 0.36, 0.42],
    sparkle: [0.98, 0.76, 0.46],
    foam: [0.80, 0.68, 0.66],
};

/// The low sun's light at dusk.
const SUN: Rgb = [1.0, 0.62, 0.34];

/// A plant's colour at dusk: deep, warm.
fn dusk(c: Rgb) -> Rgb {
    [c[0] * 0.4 + 0.03, c[1] * 0.42 + 0.02, c[2] * 0.4 + 0.035]
}

/// The dusk's light across the picture, `xf` (0–1) from its left: golden
/// on the sun's side, violet on the other.
fn glow(c: Rgb, xf: f32) -> Rgb {
    let g = mix([1.16, 1.0, 0.9], [0.9, 0.9, 1.05], smooth(0.0, 1.0, xf));
    [c[0] * g[0], c[1] * g[1], c[2] * g[2]]
}

/// A crown's cell's colour: its tone of `ramp`, 4 the rim the low sun
/// lights on its left at dusk (the lightest tone by day).
fn plant(ramp: &[Rgb; 4], tone: u8, dark: bool) -> Rgb {
    match (tone, dark) {
        (4, true) => mix(dusk(ramp[3]), SUN, 0.32),
        (4, false) => ramp[3],
        (t, true) => dusk(ramp[t as usize]),
        (t, false) => ramp[t as usize],
    }
}

/// `cells` with their sunlit rim: a lit cell with no leaf to its left.
fn rimmed(mut cells: Vec<([i8; 2], u8)>) -> Vec<([i8; 2], u8)> {
    let set: std::collections::HashSet<[i8; 2]> = cells.iter().map(|c| c.0).collect();
    for c in &mut cells {
        if c.1 >= 1 && !set.contains(&[c.0[0] - 1, c.0[1]]) {
            c.1 = 4;
        }
    }
    cells
}

/// `c` as shown: in high contrast, a grey of its lightness on the page.
fn shown(c: Rgb, high: bool, page: Rgb) -> Color32 {
    let c = if high {
        let l = crate::backdrop::luminance([c[0].clamp(0.0, 1.0), c[1].clamp(0.0, 1.0), c[2].clamp(0.0, 1.0)]).powf(1.0 / 2.2);
        mix(page, [l; 3], 0.45)
    } else {
        c
    };
    let u = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    Color32::from_rgb(u(c[0]), u(c[1]), u(c[2]))
}

// --------------------------------------------------------------- scene --

/// A crown seen from above: its cells as offsets from `at`, a tone each.
struct Crown {
    at: [i32; 2],
    cells: Vec<([i8; 2], u8)>,
    kind: Kind,
}

/// A crown that sways: by a cell, in its own time.
struct Swaying {
    crown: Crown,
    period: f32,
    phase: f32,
}

/// A cell of water: where it is, how deep, across the stream (`u`, for the
/// ripples to follow the bends), and what it shows besides water.
struct Water {
    at: u32,
    x: i16,
    y: i16,
    u: f32,
    depth: f32,
    shade: f32,
    /// 0 plain, 1 along a rock or the bank, 2 at the falls, 3 to 7 under
    /// them, further down.
    foam: u8,
}

/// What does not move, for a size and a theme.
struct Scene {
    key: (usize, usize, bool, bool),
    still: Vec<Color32>,
    water: Vec<Water>,
    swaying: Vec<Swaying>,
    flies: Vec<[f32; 3]>,
    dark: bool,
    high: bool,
    page: Rgb,
}

/// The background's frames: the scene, made again when the size or the
/// theme changes.
#[derive(Default)]
pub struct River {
    scene: Option<Scene>,
}

/// A conifer's crown of radius `r`: a star of needles in tiers, lighter
/// towards its top and the light.
fn conifer(r: f32, seed: u32) -> Vec<([i8; 2], u8)> {
    let n = 7.0 + (hash(seed as i32, 3, 5).abs() * 3.0).floor();
    let turn = hash(seed as i32, 4, 5) * 3.0;
    let reach = r.ceil() as i32 + 1;
    let mut cells = Vec::new();
    for dy in -reach..=reach {
        for dx in -reach..=reach {
            let (fx, fy) = (dx as f32, dy as f32);
            let d = (fx * fx + fy * fy).sqrt();
            let a = fy.atan2(fx);
            let edge = r * (0.72 + 0.28 * (0.5 + 0.5 * (n * a + turn).cos()));
            if d > edge + 0.35 {
                continue;
            }
            let up = 1.0 - d / r.max(0.5);
            let tier = (up * 3.0).fract();
            let lit = -(fx + fy) / (r * 1.5).max(1.0);
            let mut v = 0.9 + 1.6 * up + 1.2 * lit + 0.3 * hash(dx, dy, seed);
            if tier < 0.22 && d > 0.8 {
                v -= 1.0;
            }
            cells.push(([dx as i8, dy as i8], v.round().clamp(0.0, 3.0) as u8));
        }
    }
    cells
}

/// A broadleaf crown of radius `r`: a few round clumps, each lit from the
/// top left.
fn broadleaf(r: f32, seed: u32) -> Vec<([i8; 2], u8)> {
    let mut clumps = vec![(0.0, 0.0, r * 0.75)];
    for k in 0..4 {
        let a = std::f32::consts::TAU * (k as f32 / 4.0 + 0.15 * hash(k, 1, seed));
        clumps.push((a.cos() * r * 0.42, a.sin() * r * 0.42, r * (0.5 + 0.1 * hash(k, 2, seed))));
    }
    let reach = r.ceil() as i32 + 1;
    let mut cells = Vec::new();
    for dy in -reach..=reach {
        for dx in -reach..=reach {
            let (fx, fy) = (dx as f32, dy as f32);
            let edge = 0.35 * noise(fx * 0.7 + (seed % 97) as f32, fy * 0.7, seed);
            let mut best: Option<(f32, f32)> = None;
            for &(cx, cy, cr) in &clumps {
                let (ux, uy) = ((fx - cx) / cr, (fy - cy) / cr);
                let inside = 1.0 - (ux * ux + uy * uy).sqrt() + edge;
                if inside > 0.0 && best.is_none_or(|(b, _)| inside > b) {
                    best = Some((inside, -0.65 * ux - 0.75 * uy));
                }
            }
            if let Some((inside, lit)) = best {
                let v = 1.5 + 1.2 * lit + 0.6 * noise(fx * 0.9, fy * 0.9, seed + 9) - 0.8 * (1.0 - inside.min(0.3) / 0.3);
                cells.push(([dx as i8, dy as i8], v.round().clamp(0.0, 3.0) as u8));
            }
        }
    }
    cells
}

impl Scene {
    fn new(cols: usize, rows: usize, dark: bool, high: bool, page: Color32) -> Self {
        let tones = if dark { &DUSK } else { &DAY };
        let page = crate::backdrop::rgb_f(page);
        let (fc, fr) = (cols as f32, rows as f32);
        let unit = fr.min(fc * 0.8);
        // The river: its middle across each row, and half its width.
        let middle = |y: f32| fc * (0.46 + 0.17 * (y / fr * 2.7 + 0.9).sin() + 0.05 * (y / fr * 7.1).sin());
        let half = |y: f32| unit * (0.085 + 0.015 * (y / fr * 5.3 + 1.0).sin()) + 1.5;
        // The bank's rock, cells wide, beyond the water.
        let bank = |x: f32, y: f32| 3.5 + 3.5 * (0.5 + 0.5 * fbm(x * 0.08, y * 0.11, 11));
        let falls = (0.2 * fr).round() as i32;
        // Each cell: how far it is beyond the water's edge (negative in
        // the water), and on which side.
        let mut colour = vec![[0.0f32; 3]; cols * rows];
        let mut shade = vec![1.0f32; cols * rows];
        let mut kind = vec![0u8; cols * rows]; // 0 grass, 1 rock, 2 water, 3 stone, 4 plant
        let beyond = |x: f32, y: f32| (x - middle(y)).abs() - half(y);
        for y in 0..rows {
            for x in 0..cols {
                let (px, py) = (x as f32, y as f32);
                let e = beyond(px, py);
                let i = y * cols + x;
                if e < 0.0 {
                    kind[i] = 2;
                } else if e < bank(px, py) {
                    kind[i] = 1;
                    // Strata along the bank, the faces towards the water lit
                    // on the right bank, in shade on the left.
                    let s = fbm(px * 0.35, py * 0.12, 13) + 0.25 * (e * 1.3).sin();
                    let mut t = (1.6 + 1.6 * s).clamp(0.0, 3.0);
                    let face = 1.0 - smooth(0.0, 1.6, e);
                    t += if px < middle(py) { -1.3 * face } else { 0.6 * face };
                    colour[i] = tones.rock[t.round().clamp(0.0, 3.0) as usize];
                } else {
                    let g = fbm(px * 0.06, py * 0.06, 17) + 0.35 * hash(x as i32, y as i32, 19);
                    colour[i] = tones.grass[(1.6 + 1.8 * g).round().clamp(0.0, 3.0) as usize];
                }
            }
        }
        // The falls: a ledge of rock across the river, the water pouring
        // over it.
        // Boulders along the water's edge and a few in the stream.
        let mut stones: Vec<(f32, f32, f32)> = Vec::new();
        let mut y = 1.0;
        while y < fr {
            for side in [-1.0f32, 1.0] {
                let k = (y as i32) * 2 + (side > 0.0) as i32;
                if hash(k, 1, 29) > -0.2 {
                    let r = 1.3 + 1.4 * hash(k, 2, 29).abs();
                    let off = half(y) + 0.6 * hash(k, 3, 29);
                    stones.push((middle(y) + side * off, y + 1.2 * hash(k, 4, 29), r));
                }
            }
            if hash(y as i32, 5, 29) > 0.75 {
                stones.push((middle(y) + 0.5 * half(y) * hash(y as i32, 6, 29), y, 0.8 + 0.5 * hash(y as i32, 7, 29).abs()));
            }
            y += 3.0 + 2.0 * hash(y as i32, 8, 29).abs();
        }
        for side in [-1.0f32, 1.0] {
            let y = falls as f32;
            stones.push((middle(y) + side * (half(y) - 0.5), y + 0.5, 1.8));
        }
        // Shadows first, under the stones and the trees.
        // By day to the bottom right; at dusk long, to the right, the sun
        // low on the left.
        let shadow = |shade: &mut Vec<f32>, cx: f32, cy: f32, r: f32, k: f32| {
            let discs: &[(f32, f32, f32)] = if dark { &[(0.7, 0.3, 0.95), (1.5, 0.35, 0.85), (2.3, 0.4, 0.72), (3.0, 0.45, 0.58)] } else { &[(0.55, 0.65, 0.95)] };
            for &(ax, ay, size) in discs {
                let (sx, sy) = (cx + ax * r + 0.8, cy + ay * r + if dark { 0.5 } else { 1.0 });
                let reach = r.ceil() as i32 + 1;
                for dy in -reach..=reach {
                    for dx in -reach..=reach {
                        let (x, y) = (sx.round() as i32 + dx, sy.round() as i32 + dy);
                        if x >= 0 && y >= 0 && (x as usize) < cols && (y as usize) < rows && ((dx * dx + dy * dy) as f32).sqrt() < r * size {
                            let i = y as usize * cols + x as usize;
                            shade[i] = shade[i].min(k);
                        }
                    }
                }
            }
        };
        for &(cx, cy, r) in &stones {
            shadow(&mut shade, cx, cy, r, 0.7);
        }
        // The trees, on a loose grid over the land.
        let step = (unit * 0.075).max(5.0);
        let mut crowns: Vec<(f32, f32, f32, Kind, u32)> = Vec::new();
        let mut gy = -0.5 * step;
        let mut row = 0;
        while gy < fr + step {
            let mut gx = -0.5 * step + (row % 2) as f32 * 0.5 * step;
            while gx < fc + step {
                let seed = ((gx * 7.0) as i32 * 131 + (gy * 3.0) as i32) as u32;
                let cx = gx + 0.45 * step * hash(seed as i32, 1, 41);
                let cy = gy + 0.45 * step * hash(seed as i32, 2, 41);
                let r = step * (0.3 + 0.35 * hash(seed as i32, 3, 41).abs());
                let clear = beyond(cx, cy) - bank(cx, cy);
                if clear > r * 0.6 {
                    let p = 0.5 + 0.5 * hash(seed as i32, 4, 41);
                    let near_water = clear < r * 2.5;
                    let kind = if p < 0.28 {
                        Kind::Teal
                    } else if p < 0.5 {
                        Kind::BlueGreen
                    } else if p < 0.66 {
                        Kind::Olive
                    } else if p < 0.84 {
                        Kind::Moss
                    } else if p < 0.875 {
                        Kind::Orange
                    } else if p < 0.91 {
                        Kind::Mustard
                    } else if near_water && p < 0.96 {
                        Kind::Lilac
                    } else {
                        Kind::Bush
                    };
                    let r = match kind {
                        Kind::Lilac | Kind::Bush => r * 0.45,
                        k if k.conifer() => r * 0.95,
                        _ => r,
                    };
                    crowns.push((cx, cy, r, kind, seed));
                }
                gx += step;
            }
            gy += step * 0.85;
            row += 1;
        }
        // Small bushes and ferns along the top of the banks.
        let mut y = 0.0;
        while y < fr {
            for side in [-1.0f32, 1.0] {
                let k = (y as i32) * 2 + (side > 0.0) as i32;
                if hash(k, 1, 43) > 0.1 {
                    let x = middle(y) + side * (half(y) + bank(middle(y) + side * half(y), y) + 1.0 + 1.5 * hash(k, 2, 43).abs());
                    let kind = if hash(k, 3, 43) > 0.7 { Kind::Lilac } else { Kind::Bush };
                    crowns.push((x, y, 1.2 + 0.6 * hash(k, 4, 43).abs(), kind, k as u32 + 900));
                }
            }
            y += 2.5;
        }
        // One or two trees in blossom, where they show: the largest
        // broadleaf crowns off the middle.
        let mut order: Vec<usize> = (0..crowns.len()).filter(|&k| matches!(crowns[k].3, Kind::Olive | Kind::Moss) && (crowns[k].0 / fc - 0.5).abs() > 0.2).collect();
        order.sort_by(|&a, &b| crowns[b].2.total_cmp(&crowns[a].2).then(a.cmp(&b)));
        for &k in order.iter().step_by(7).take(2) {
            crowns[k].3 = Kind::Blossom;
        }
        for &(cx, cy, r, kind, _) in &crowns {
            if !matches!(kind, Kind::Bush | Kind::Lilac) || r > 1.5 {
                shadow(&mut shade, cx, cy, r, if kind.conifer() { 0.55 } else { 0.62 });
            }
        }
        // The ground, shaded, and the stones over it.
        for i in 0..cols * rows {
            if kind[i] != 2 {
                colour[i] = scale(colour[i], shade[i]);
            }
        }
        for &(cx, cy, r) in &stones {
            let reach = r.ceil() as i32 + 1;
            for dy in -reach..=reach {
                for dx in -reach..=reach {
                    let (x, y) = (cx.round() as i32 + dx, cy.round() as i32 + dy);
                    let (fx, fy) = (x as f32 - cx, y as f32 - cy);
                    if x < 0 || y < 0 || x as usize >= cols || y as usize >= rows || (fx * fx + fy * fy).sqrt() > r {
                        continue;
                    }
                    let i = y as usize * cols + x as usize;
                    let lit = -(fx + fy) / (r * 1.4).max(1.0);
                    colour[i] = tones.stone[(1.0 + 1.3 * lit + 0.3 * hash(x, y, 31)).round().clamp(0.0, 2.0) as usize];
                    kind[i] = 3;
                }
            }
        }
        // The crowns, back to front, those that sway kept aside.
        crowns.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.total_cmp(&b.0)));
        let mut swaying = Vec::new();
        for &(cx, cy, r, k, seed) in &crowns {
            let cells = rimmed(if k.conifer() { conifer(r, seed) } else { broadleaf(r, seed) });
            let crown = Crown { at: [cx.round() as i32, cy.round() as i32], cells, kind: k };
            if !k.conifer() && r > 2.5 && hash(seed as i32, 9, 47) > 0.55 {
                swaying.push(Swaying { crown, period: 5.0 + 3.0 * hash(seed as i32, 10, 47).abs(), phase: hash(seed as i32, 11, 47) });
                continue;
            }
            let ramp = k.tones();
            for &(d, tone) in &crown.cells {
                let (x, y) = (crown.at[0] + d[0] as i32, crown.at[1] + d[1] as i32);
                if x >= 0 && y >= 0 && (x as usize) < cols && (y as usize) < rows {
                    let i = y as usize * cols + x as usize;
                    colour[i] = plant(&ramp, tone, dark);
                    kind[i] = 4;
                }
            }
        }
        // The water left to draw each frame.
        let mut water = Vec::new();
        for y in 0..rows {
            for x in 0..cols {
                let i = y * cols + x;
                if kind[i] != 2 {
                    continue;
                }
                let (px, py) = (x as f32, y as f32);
                let e = beyond(px, py);
                let near_stone = [(-1, 0), (1, 0), (0, -1), (0, 1), (0, -2)].iter().any(|&(dx, dy): &(i32, i32)| {
                    let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                    nx >= 0 && ny >= 0 && (nx as usize) < cols && (ny as usize) < rows && kind[ny as usize * cols + nx as usize] == 3
                });
                let dy = y as i32 - falls;
                let foam = if (0..=1).contains(&dy) {
                    2
                } else if (2..=6).contains(&dy) {
                    1 + dy as u8
                } else if near_stone || e > -0.8 {
                    1
                } else {
                    0
                };
                water.push(Water { at: i as u32, x: x as i16, y: y as i16, u: px - middle(py), depth: (-e / half(py)).clamp(0.0, 1.0), shade: shade[i], foam });
            }
        }
        // A few fireflies over the land, at dusk.
        let flies = if dark {
            (0..5)
                .map(|k| {
                    let mut at = [0.0, 0.0];
                    for n in 0..20 {
                        at = [fc * (0.5 + 0.5 * hash(k, n, 53)), fr * (0.5 + 0.5 * hash(k, n, 59))];
                        if beyond(at[0], at[1]) > 6.0 {
                            break;
                        }
                    }
                    [at[0], at[1], 10.0 * hash(k, 1, 61).abs()]
                })
                .collect()
        } else {
            Vec::new()
        };
        let glowing = |i: usize, c: Rgb| if dark { glow(c, (i % cols) as f32 / fc) } else { c };
        let still = colour.iter().enumerate().map(|(i, &c)| shown(glowing(i, c), high, page)).collect();
        Self { key: (cols, rows, dark, high), still, water, swaying, flies, dark, high, page }
    }

    /// `c` at column `x` as shown: in the dusk's light, in high contrast.
    fn show(&self, c: Rgb, x: usize) -> Color32 {
        shown(if self.dark { glow(c, x as f32 / self.key.0 as f32) } else { c }, self.high, self.page)
    }

    fn water(&self, w: &Water, t: f32) -> Rgb {
        let tones = if self.dark { &DUSK } else { &DAY };
        let (x, y) = (w.x as i32, w.y as i32);
        let mut c = mix(tones.shallow, tones.deep, smooth(0.0, 0.75, w.depth));
        // Ripples drifting downstream, slowly, following the bends.
        let flow = t * 1.6;
        let r = noise(w.u * 0.32, (y as f32 - flow) * 0.38, 71) + 0.5 * noise(w.u * 0.7, (y as f32 - flow * 1.4) * 0.8, 73);
        if r > 0.42 {
            // At dusk the sky in them: orange on the sun's side, pink on
            // the other.
            let ripple = if self.dark { mix([0.86, 0.48, 0.28], tones.ripple, w.x as f32 / self.key.0 as f32) } else { tones.ripple };
            let strong = if self.dark { 0.55 } else { 0.8 };
            c = mix(c, ripple, if r > 0.62 { strong } else { strong * 0.55 });
        } else if r < -0.55 {
            c = scale(c, 0.9);
        }
        c = scale(c, 0.55 + 0.45 * w.shade);
        // Sparkles carried along.
        let drift = flow.floor() as i32;
        if w.depth > 0.15 && hash(x, y - drift, 79) > 0.988 && w.shade > 0.9 {
            c = mix(c, tones.sparkle, 0.85);
        }
        // Foam, flickering.
        let tick = (t * 5.0).floor() as i32;
        match w.foam {
            2 => c = mix(c, tones.foam, if hash(x, y, 83 + tick as u32) > -0.6 { 0.92 } else { 0.6 }),
            3..=7 => {
                // Under the falls, thinning out downstream.
                let below = y - (flow * 1.5).floor() as i32;
                if hash(x, below, 89) > -0.45 + 0.28 * (w.foam - 3) as f32 {
                    c = mix(c, tones.foam, 0.75);
                }
            }
            1 if hash(x, y, 101 + tick as u32) > 0.35 => c = mix(c, tones.foam, 0.65),
            _ => {}
        }
        c
    }
}

impl River {
    /// One frame, `cols` × `rows` cells, `t` seconds in, for the theme of
    /// `pal` on the page's colour `page`.
    pub fn frame(&mut self, pal: &Palette, page: Color32, cols: usize, rows: usize, t: f64) -> egui::ColorImage {
        let (cols, rows) = (cols.max(1), rows.max(1));
        let key = (cols, rows, pal.dark, pal.high);
        if self.scene.as_ref().is_none_or(|s| s.key != key) {
            self.scene = Some(Scene::new(cols, rows, pal.dark, pal.high, page));
        }
        let Some(scene) = self.scene.as_ref() else { unreachable!() };
        let mut pixels = scene.still.clone();
        let t = t as f32;
        for w in &scene.water {
            pixels[w.at as usize] = scene.show(scene.water(w, t), w.x as usize);
        }
        for s in &scene.swaying {
            let a = std::f32::consts::TAU * (t / s.period + s.phase);
            let dx = (0.9 * a.sin()).round() as i32;
            let dy = (0.6 * (a + 0.8).sin()).round() as i32;
            let ramp = s.crown.kind.tones();
            for &(d, tone) in &s.crown.cells {
                let (x, y) = (s.crown.at[0] + d[0] as i32 + dx, s.crown.at[1] + d[1] as i32 + dy);
                if x >= 0 && y >= 0 && (x as usize) < cols && (y as usize) < rows {
                    pixels[y as usize * cols + x as usize] = scene.show(plant(&ramp, tone, scene.dark), x as usize);
                }
            }
        }
        for f in &scene.flies {
            let ph = f[2];
            let glow = (t * 0.9 + ph).sin();
            if glow < 0.2 {
                continue;
            }
            let (x, y) = ((f[0] + 3.0 * (t * 0.21 + ph).sin()).round() as i32, (f[1] + 2.0 * (t * 0.17 + ph * 1.3).cos()).round() as i32);
            if x >= 0 && y >= 0 && (x as usize) < cols && (y as usize) < rows {
                let i = y as usize * cols + x as usize;
                let under = crate::backdrop::rgb_f(pixels[i]);
                pixels[i] = shown(mix(under, [0.88, 0.94, 0.52], 0.4 + 0.5 * glow), scene.high, scene.page);
            }
        }
        egui::ColorImage::new([cols, rows], pixels)
    }
}

// --------------------------------------------------------- on the page --

/// The river as the home screen keeps it: the frames' texture, and the
/// bevel laid over every cell.
#[derive(Default)]
pub struct View {
    river: River,
    texture: Option<egui::TextureHandle>,
    key: Option<(usize, usize, bool, bool, i64)>,
    bevel: Option<((usize, bool), egui::TextureHandle)>,
}

/// The river behind `rect`, at frame `frame` (of [`FPS`]); drawn again only
/// when the frame or what it is drawn for changes.
pub fn paint(ui: &egui::Ui, rect: Rect, page: Color32, frame: i64, view: &mut View) {
    let pal = Palette::of(ui);
    let ppp = ui.ctx().pixels_per_point();
    let pitch = ((CELL * ppp).round() as usize).max(3);
    let cell = pitch as f32 / ppp;
    let cols = ((rect.width() / cell).ceil() as usize).max(1);
    let rows = ((rect.height() / cell).ceil() as usize).max(1);
    let origin = pos2((rect.left() * ppp).round() / ppp, (rect.top() * ppp).round() / ppp);
    let shown = Rect::from_min_size(origin, vec2(cols as f32, rows as f32) * cell);
    let key = (cols, rows, pal.dark, pal.high, frame);
    if view.key != Some(key) || view.texture.is_none() {
        let image = view.river.frame(&pal, page, cols, rows, frame as f64 / FPS);
        match &mut view.texture {
            Some(t) => t.set(image, egui::TextureOptions::NEAREST),
            None => view.texture = Some(ui.ctx().load_texture("home river", image, egui::TextureOptions::NEAREST)),
        }
        view.key = Some(key);
    }
    let bevel_key = (pitch, pal.dark);
    if view.bevel.as_ref().is_none_or(|(k, _)| *k != bevel_key) {
        view.bevel = Some((bevel_key, ui.ctx().load_texture("home river bevel", crate::pond::bevel(pitch, pal.dark), egui::TextureOptions::NEAREST_REPEAT)));
    }
    let painter = ui.painter_at(rect);
    if let Some(t) = &view.texture {
        painter.image(t.id(), shown, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
    }
    if let Some((_, b)) = &view.bevel {
        painter.image(b.id(), shown, Rect::from_min_max(pos2(0.0, 0.0), pos2(cols as f32, rows as f32)), Color32::WHITE);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pal(dark: bool) -> Palette {
        Palette::themed(dark, false)
    }

    /// The water, its foam and a few crowns move; the banks and the rest of
    /// the forest stand still; a frame is the same drawn twice.
    #[test]
    fn only_the_water_and_a_few_crowns_move() {
        let page = Color32::from_rgb(248, 248, 249);
        for dark in [false, true] {
            let mut river = River::default();
            let a = river.frame(&pal(dark), page, 220, 150, 0.0);
            let b = river.frame(&pal(dark), page, 220, 150, 0.0);
            let c = river.frame(&pal(dark), page, 220, 150, 2.3);
            assert_eq!(a.pixels, b.pixels);
            let changed = a.pixels.iter().zip(&c.pixels).filter(|(p, q)| p != q).count();
            assert!(changed > 200, "the water flows ({changed} cells)");
            assert!(changed < a.pixels.len() / 4, "the banks stand still ({changed} cells)");
        }
    }

    /// The frame's time on the processor, at the size of a large window
    /// (MASSIF_PERF=1 prints it): best and mean of a few runs.
    #[test]
    fn a_frame_is_cheap() {
        let page = Color32::from_rgb(248, 248, 249);
        let (cols, rows) = (1400 / 6, 1000 / 6);
        let mut river = River::default();
        let start = std::time::Instant::now();
        river.frame(&pal(false), page, cols, rows, 0.0);
        let scene = start.elapsed().as_secs_f64() * 1000.0;
        let (mut best, mut sum) = (f64::MAX, 0.0);
        let runs = 60;
        for i in 0..runs {
            let start = std::time::Instant::now();
            std::hint::black_box(river.frame(&pal(false), page, cols, rows, i as f64 / FPS));
            let ms = start.elapsed().as_secs_f64() * 1000.0;
            best = best.min(ms);
            sum += ms;
        }
        if std::env::var_os("MASSIF_PERF").is_some() {
            eprintln!("river: {cols} × {rows} cells, scene {scene:.2} ms, best {best:.3} ms, mean {:.3} ms a frame", sum / runs as f64);
        }
    }
}
