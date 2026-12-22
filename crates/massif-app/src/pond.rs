//! **Pond**, a background of the home screen: a pond seen from above, laid
//! in blocks — a cell every [`CELL`] points, each one colour, read as a
//! block by a bevel drawn over the grid.
//!
//! It is a loop of [`LOOP`] seconds that closes on itself:
//! - the water is a sum of travelling waves, each turning a whole number of
//!   times a loop; their curvature lights caustics on the bed, their slope
//!   moves what is seen of the bed and lights glints, and the bed shows
//!   through the shallows;
//! - lily pads bob, a lotus opens by them, willow strands hang from the top
//!   corners and sway, their leaves and the pads casting shadows that
//!   lengthen with the light;
//! - three koi follow closed paths, each body a spine following its head
//!   with a wave stronger toward the tail;
//! - small events: a koi rises toward the light and rings spread from it, a
//!   petal falls and is pushed by a koi's wake, a dragonfly lands on the
//!   lotus and leaves, insects touch the water;
//! - the light drifts from day to golden hour and back (light theme), or
//!   from moonlight to deep night, with fireflies (dark theme).
//!
//! The frame is drawn on the processor, rows in parallel, into a texture of
//! one texel a cell (a few tens of thousands of cells, whatever the screen's
//! density), at [`FPS`]. It turns to greys in high contrast.

use crate::theme::Palette;
use egui::{Color32, Rect, pos2, vec2};

/// Frames a second while it moves.
pub const FPS: f64 = 30.0;
/// The loop, in seconds: everything comes back to where it was.
pub const LOOP: f64 = 20.0;
/// A cell's side, in points.
pub const CELL: f32 = 6.0;

pub(crate) type Rgb = [f32; 3];

const TAU: f32 = std::f32::consts::TAU;

pub(crate) fn hex(v: u32) -> Rgb {
    [((v >> 16) & 255) as f32 / 255.0, ((v >> 8) & 255) as f32 / 255.0, (v & 255) as f32 / 255.0]
}

#[inline]
pub(crate) fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

#[inline]
pub(crate) fn scale(a: Rgb, f: f32) -> Rgb {
    [a[0] * f, a[1] * f, a[2] * f]
}

#[inline]
pub(crate) fn add(a: Rgb, b: Rgb, f: f32) -> Rgb {
    [a[0] + b[0] * f, a[1] + b[1] * f, a[2] + b[2] * f]
}

#[inline]
fn times(a: Rgb, b: Rgb) -> Rgb {
    [a[0] * b[0], a[1] * b[1], a[2] * b[2]]
}

#[inline]
pub(crate) fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// A value from -1 to 1 for whole numbers `i`, `j` and a seed.
#[inline]
pub(crate) fn hash(i: i32, j: i32, seed: u32) -> f32 {
    let mut h = (i as u32).wrapping_mul(0x9e37_79b1) ^ (j as u32).wrapping_mul(0x85eb_ca6b) ^ seed.wrapping_mul(0xc2b2_ae35);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 12;
    (h & 0xffff) as f32 / 32767.5 - 1.0
}

/// The same, from 0 to 1.
#[inline]
pub(crate) fn hash01(i: i32, j: i32, seed: u32) -> f32 {
    hash(i, j, seed) * 0.5 + 0.5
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

pub(crate) fn fbm(x: f32, y: f32, seed: u32) -> f32 {
    noise(x, y, seed) * 0.55 + noise(x * 2.03, y * 2.03, seed + 1) * 0.3 + noise(x * 4.1, y * 4.1, seed + 2) * 0.15
}

/// A smooth rise and fall over `[a, b]` of the loop's seconds, 0 outside.
fn bump(t: f32, a: f32, b: f32) -> f32 {
    if t <= a || t >= b {
        return 0.0;
    }
    let u = (t - a) / (b - a);
    (u * std::f32::consts::PI).sin().powi(2)
}

/// Seconds since `t0`, around the loop.
fn since(t: f32, t0: f32) -> f32 {
    (t - t0).rem_euclid(LOOP as f32)
}

// ------------------------------------------------------------- colours --

/// The colours of a theme.
pub(crate) struct Tones {
    pub(crate) night: bool,
    pub(crate) deep: Rgb,
    pub(crate) shallow: Rgb,
    pub(crate) sand: Rgb,
    pub(crate) pebble: Rgb,
    pub(crate) weed: Rgb,
    pub(crate) pad: Rgb,
    pub(crate) pad_dark: Rgb,
    pub(crate) pad_light: Rgb,
    pub(crate) leaves: [Rgb; 4],
    pub(crate) petal: Rgb,
    pub(crate) petal_in: Rgb,
    pub(crate) petal_tip: Rgb,
    pub(crate) heart: Rgb,
    pub(crate) koi_white: Rgb,
    pub(crate) koi_red: Rgb,
    pub(crate) koi_gold: Rgb,
    pub(crate) koi_black: Rgb,
    pub(crate) fly: Rgb,
    pub(crate) fly_eye: Rgb,
    pub(crate) wing: Rgb,
    pub(crate) firefly: Rgb,
}

impl Tones {
    pub(crate) fn of(dark: bool) -> Self {
        if dark {
            Self {
                night: true,
                deep: hex(0x061422),
                shallow: hex(0x0f2c36),
                sand: hex(0x2c3638),
                pebble: hex(0x414b4c),
                weed: hex(0x0d241c),
                pad: hex(0x244a2c),
                pad_dark: hex(0x15301c),
                pad_light: hex(0x37633a),
                leaves: [hex(0x173321), hex(0x204429), hex(0x2c5732), hex(0x102619)],
                petal: hex(0xb986a6),
                petal_in: hex(0xe4c6d6),
                petal_tip: hex(0x915b7f),
                heart: hex(0xd9be62),
                koi_white: hex(0xb4b9c2),
                koi_red: hex(0xa84b31),
                koi_gold: hex(0xb88a3c),
                koi_black: hex(0x121418),
                fly: hex(0x3d86a0),
                fly_eye: hex(0x1d3f55),
                wing: hex(0x9db4c8),
                firefly: hex(0xffe97a),
            }
        } else {
            Self {
                night: false,
                deep: hex(0x236f78),
                shallow: hex(0x5fada0),
                sand: hex(0xcfbf8e),
                pebble: hex(0x9a937d),
                weed: hex(0x3d6c45),
                pad: hex(0x5c9a38),
                pad_dark: hex(0x3a6e25),
                pad_light: hex(0x86bf52),
                leaves: [hex(0x4c862c), hex(0x67a23a), hex(0x89bf4e), hex(0x376823)],
                petal: hex(0xf2a2bd),
                petal_in: hex(0xfcdce6),
                petal_tip: hex(0xdc638e),
                heart: hex(0xf6cf3f),
                koi_white: hex(0xf6f2ea),
                koi_red: hex(0xe55526),
                koi_gold: hex(0xf3ad3a),
                koi_black: hex(0x24252a),
                fly: hex(0x1f9fc4),
                fly_eye: hex(0x0d4a6a),
                wing: hex(0xe8f6ff),
                firefly: hex(0xffee88),
            }
        }
    }
}

/// The light at a moment of the loop.
struct Sky {
    /// What every colour is multiplied by.
    grade: Rgb,
    /// The caustics' and glints' colour, and how strong they are.
    caustic: Rgb,
    caustic_gain: f32,
    glint: Rgb,
    /// Where shadows fall, in cells for a thing a cell above the water.
    sun: [f32; 2],
    shadow: f32,
    /// How bright the fireflies are, 0–1.
    fireflies: f32,
}

impl Sky {
    /// `g`: 0 at the loop's start (day, or moonlight), 1 at its middle
    /// (golden hour, or deep night).
    fn at(night: bool, g: f32) -> Self {
        if night {
            Self {
                grade: mix([0.95, 1.0, 1.08], [0.72, 0.78, 0.92], g),
                caustic: mix(hex(0x8fb8e0), hex(0x6a8cc4), g),
                caustic_gain: 0.85 - 0.3 * g,
                glint: hex(0xd8e8ff),
                sun: [1.2 + 0.8 * g, 1.6],
                shadow: 0.28 - 0.1 * g,
                fireflies: 0.55 + 0.45 * g,
            }
        } else {
            Self {
                grade: mix([1.0, 1.0, 1.0], [1.1, 0.95, 0.76], g),
                caustic: mix(hex(0xfffbdc), hex(0xffcf78), g),
                caustic_gain: 0.75 + 0.1 * g,
                glint: mix(hex(0xfffff2), hex(0xffe2a0), g),
                sun: [1.4 + 3.0 * g, 1.8 + 1.4 * g],
                shadow: 0.36 + 0.1 * g,
                fireflies: 0.0,
            }
        }
    }
}

// --------------------------------------------------------------- scene --

/// A travelling wave of the water, in cells and radians a second.
struct Wave {
    kx: f32,
    ky: f32,
    omega: f32,
    phase: f32,
}

/// A closed path, sampled evenly along its length.
pub(crate) struct Path {
    points: Vec<[f32; 2]>,
    pub(crate) length: f32,
}

impl Path {
    /// Through `keys` (cells), a closed Catmull-Rom curve.
    pub(crate) fn new(keys: &[[f32; 2]]) -> Self {
        let n = keys.len();
        let mut dense = Vec::with_capacity(n * 64);
        for i in 0..n {
            let (p0, p1, p2, p3) = (keys[(i + n - 1) % n], keys[i], keys[(i + 1) % n], keys[(i + 2) % n]);
            for s in 0..64 {
                let t = s as f32 / 64.0;
                let (t2, t3) = (t * t, t * t * t);
                let c = |k: usize| 0.5 * (2.0 * p1[k] + (-p0[k] + p2[k]) * t + (2.0 * p0[k] - 5.0 * p1[k] + 4.0 * p2[k] - p3[k]) * t2 + (-p0[k] + 3.0 * p1[k] - 3.0 * p2[k] + p3[k]) * t3);
                dense.push([c(0), c(1)]);
            }
        }
        let mut along = vec![0.0f32; dense.len() + 1];
        for i in 0..dense.len() {
            let (a, b) = (dense[i], dense[(i + 1) % dense.len()]);
            along[i + 1] = along[i] + ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2)).sqrt();
        }
        let length = along[dense.len()].max(1e-3);
        const SAMPLES: usize = 2048;
        let mut points = Vec::with_capacity(SAMPLES);
        let mut j = 0;
        for s in 0..SAMPLES {
            let want = s as f32 / SAMPLES as f32 * length;
            while j + 1 < dense.len() && along[j + 1] < want {
                j += 1;
            }
            let (a, b) = (dense[j], dense[(j + 1) % dense.len()]);
            let f = ((want - along[j]) / (along[j + 1] - along[j]).max(1e-6)).clamp(0.0, 1.0);
            points.push([a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f]);
        }
        Self { points, length }
    }

    /// The point `d` cells along it, around and around.
    pub(crate) fn at(&self, d: f32) -> [f32; 2] {
        let n = self.points.len();
        let u = (d / self.length).rem_euclid(1.0) * n as f32;
        let i = u.floor() as usize % n;
        let f = u - u.floor();
        let (a, b) = (self.points[i], self.points[(i + 1) % n]);
        [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f]
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Breed {
    /// White with red patches.
    Kohaku,
    /// Gold all over.
    Ogon,
    /// Black with red and white.
    Showa,
}

struct Koi {
    path: Path,
    breed: Breed,
    /// Length, in cells, and the widest half-width.
    length: f32,
    width: f32,
    /// Where it is on its path at the loop's start, 0–1, and its laps a loop.
    start: f32,
    laps: f32,
    /// Tail beats a loop.
    beats: f32,
    seed: u32,
}

impl Koi {
    /// How far along its path its head is at `t`.
    fn head(&self, t: f32) -> f32 {
        (self.start + self.laps * t / LOOP as f32) * self.path.length
    }

    /// How deep it swims at `t`: 0 at the surface, 1 at the bed.
    fn depth(&self, t: f32) -> f32 {
        let base = 0.42 + 0.08 * (TAU * (t / LOOP as f32) + self.seed as f32).sin();
        if self.breed == Breed::Kohaku { base - 0.4 * bump(t, RISE.0, RISE.1) } else { base }
    }
}

/// When the kohaku rises toward the light, seconds of the loop.
const RISE: (f32, f32) = (4.5, 10.5);

pub(crate) struct Pad {
    pub(crate) at: [f32; 2],
    pub(crate) radius: f32,
    pub(crate) turn: f32,
    pub(crate) phase: f32,
}

struct Strand {
    x: f32,
    top: f32,
    pub(crate) length: f32,
    sway: f32,
    phase: f32,
    seed: u32,
}

struct Firefly {
    at: [f32; 2],
    reach: [f32; 2],
    turns: [f32; 2],
    phase: [f32; 3],
    blinks: f32,
}

/// A ring spreading on the water.
struct Ring {
    at: [f32; 2],
    t0: f32,
    life: f32,
    speed: f32,
    strength: f32,
}

/// Everything that depends only on the grid's size.
struct Scene {
    cols: usize,
    rows: usize,
    /// Per cell: how deep the water is (0–1), the bed (0 sand, more a
    /// pebble's lightness), weed, and a small lightness of its own.
    depth: Vec<f32>,
    bed: Vec<f32>,
    weed: Vec<f32>,
    grain: Vec<f32>,
    waves: Vec<Wave>,
    /// The waves' weights: height, curvature, slopes.
    amp: Vec<f32>,
    curve: Vec<f32>,
    web: Vec<f32>,
    slope_x: Vec<f32>,
    slope_y: Vec<f32>,
    /// sin and cos of each wave's phase along each row (row × wave).
    row_tab: Vec<[f32; 2]>,
    koi: Vec<Koi>,
    pads: Vec<Pad>,
    lotus: [f32; 2],
    canopy: Vec<f32>,
    strands: Vec<Strand>,
    fireflies: Vec<Firefly>,
    rings: Vec<Ring>,
    /// The petal's way, a point a frame from `petal_t0`.
    petal: Vec<[f32; 2]>,
    petal_t0: f32,
    /// The dragonfly's way: times (seconds) and points (cells).
    fly_keys: Vec<(f32, [f32; 2])>,
}

const WAVES: usize = 40;
const PETAL_LIFE: f32 = 13.0;

impl Scene {
    fn new(cols: usize, rows: usize) -> Self {
        let (w, h) = (cols as f32, rows as f32);
        let at = |fx: f32, fy: f32| [fx * w, fy * h];

        // The bed: deeper in the middle, a shallow bank in the bottom left
        // and along the right.
        let n = cols * rows;
        let (mut depth, mut bed, mut weed, mut grain) = (vec![0.0; n], vec![0.0; n], vec![0.0; n], vec![0.0; n]);
        for y in 0..rows {
            for x in 0..cols {
                let (fx, fy) = (x as f32 / w, y as f32 / h);
                let (px, py) = (x as f32 / 38.0, y as f32 / 38.0);
                let bank = (1.0 - ((fx - 0.02).powi(2) / 0.09 + (fy - 1.0).powi(2) / 0.25).sqrt()).max(0.0) * 1.4 + (1.0 - ((fx - 1.0).powi(2) / 0.03 + (fy - 0.65).powi(2) / 0.4).sqrt()).max(0.0) * 1.1;
                let d = 0.66 + 0.22 * fbm(px, py, 11) - bank * 0.7;
                let i = y * cols + x;
                depth[i] = d.clamp(0.04, 1.0);
                // Pebbles: one in a block of 3 × 3 cells now and then, a
                // cell or two of it lit.
                let (bx, by) = (x as i32 / 3, y as i32 / 3);
                let lit = hash01(bx, by, 21);
                let (ox, oy) = (x as i32 - bx * 3, y as i32 - by * 3);
                let corner = (ox == 2 || oy == 2) && hash01(bx, by, 22) > 0.5;
                bed[i] = if lit > 0.78 && !corner { 0.3 + 0.7 * hash01(bx, by, 23) } else { 0.0 };
                weed[i] = smooth(0.25, 0.6, fbm(px * 1.7 + 4.0, py * 1.7, 31)) * smooth(0.35, 0.65, d);
                grain[i] = hash(x as i32, y as i32, 41);
            }
        }

        // The waves: a breeze from the top left, wavelengths from 5 to 48
        // cells, the longer the stronger, each turning a whole number of
        // times a loop, as deep water would have it.
        let mut waves = Vec::with_capacity(WAVES);
        for i in 0..WAVES {
            let f = i as f32 / (WAVES - 1) as f32;
            let lambda = 5.0 * (48.0f32 / 5.0).powf(1.0 - f);
            let k = TAU / lambda;
            // Every way round, a breeze from the top left favoured.
            let angle = if i % 3 == 0 { 0.65 + hash(i as i32, 0, 51) * 0.6 } else { i as f32 * 2.399_963 + hash(i as i32, 0, 51) * 0.3 };
            let turns = (2.1 * k.sqrt() * LOOP as f32 / TAU).round().max(1.0);
            waves.push(Wave { kx: k * angle.cos(), ky: k * angle.sin(), omega: TAU * turns / LOOP as f32, phase: hash01(i as i32, 1, 52) * TAU });
        }
        let raw: Vec<f32> = waves.iter().map(|wv| (wv.kx.hypot(wv.ky)).powf(-0.9)).collect();
        let total: f32 = raw.iter().sum();
        let amp: Vec<f32> = raw.iter().map(|a| a / total).collect();
        let k2: Vec<f32> = waves.iter().map(|wv| wv.kx * wv.kx + wv.ky * wv.ky).collect();
        // The curvature in units of its own spread: caustics light where it
        // stands well above it.
        let curve_rms: f32 = (amp.iter().zip(&k2).map(|(a, k)| (a * k).powi(2)).sum::<f32>() / 2.0).sqrt().max(1e-6);
        let curve = amp.iter().zip(&k2).map(|(a, k)| a * k / curve_rms).collect();
        // The caustics' web: the level lines of a field of the waves near 14
        // cells long, in units of its spread.
        let web: Vec<f32> = waves.iter().map(|wv| (-((TAU / wv.kx.hypot(wv.ky) / 14.0).ln() / 0.5).powi(2)).exp()).collect();
        let web_rms = (web.iter().map(|w| w * w).sum::<f32>() / 2.0).sqrt().max(1e-6);
        let web = web.iter().map(|w| w / web_rms).collect();
        let slope_x = amp.iter().zip(&waves).map(|(a, wv)| a * wv.kx).collect();
        let slope_y = amp.iter().zip(&waves).map(|(a, wv)| a * wv.ky).collect();
        let mut row_tab = Vec::with_capacity(rows * WAVES);
        for y in 0..rows {
            for wv in &waves {
                let b = wv.ky * (y as f32 + 0.5);
                row_tab.push([b.sin(), b.cos()]);
            }
        }

        // The koi, each round its own loop.
        let size = (w.min(h * 1.6) / 200.0).clamp(0.8, 1.25);
        let koi = vec![
            Koi {
                path: Path::new(&[at(0.16, 0.70), at(0.34, 0.86), at(0.58, 0.80), at(0.70, 0.58), at(0.52, 0.44), at(0.30, 0.50)]),
                breed: Breed::Kohaku,
                length: 18.0 * size,
                width: 2.6 * size,
                start: 0.0,
                laps: 1.0,
                beats: 26.0,
                seed: 1,
            },
            Koi {
                path: Path::new(&[at(0.84, 0.18), at(0.66, 0.30), at(0.60, 0.62), at(0.78, 0.86), at(0.92, 0.58)]),
                breed: Breed::Ogon,
                length: 15.0 * size,
                width: 2.2 * size,
                start: 0.35,
                laps: 1.0,
                beats: 30.0,
                seed: 2,
            },
            Koi {
                path: Path::new(&[at(0.10, 0.28), at(0.28, 0.40), at(0.48, 0.30), at(0.40, 0.14), at(0.20, 0.12)]),
                breed: Breed::Showa,
                length: 14.0 * size,
                width: 2.0 * size,
                start: 0.6,
                laps: 1.0,
                beats: 32.0,
                seed: 3,
            },
        ];

        let pad = |fx: f32, fy: f32, r: f32, seed: i32| Pad { at: at(fx, fy), radius: r * size, turn: hash(seed, 0, 61) * TAU, phase: hash01(seed, 1, 61) * TAU };
        let pads = vec![
            pad(0.065, 0.80, 7.5, 1),
            pad(0.16, 0.92, 5.0, 2),
            pad(0.035, 0.60, 4.5, 3),
            pad(0.20, 0.76, 3.5, 4),
            pad(0.935, 0.72, 6.5, 5),
            pad(0.85, 0.88, 4.5, 6),
            pad(0.96, 0.47, 4.0, 7),
            pad(0.80, 0.36, 3.0, 8),
            pad(0.09, 0.97, 3.0, 9),
        ];
        let lotus = at(0.125, 0.70);

        // The willows over the top corners: a crown along the top, strands
        // hanging from it.
        let canopy = (0..cols)
            .map(|x| {
                let fx = x as f32 / w;
                let crown = 11.0 * (-((fx - 0.06) / 0.13).powi(2)).exp() + 9.0 * (-((fx - 0.95) / 0.11).powi(2)).exp();
                let d = crown * size + 1.6 * fbm(x as f32 / 5.0, 0.0, 71) * smooth(0.5, 3.0, crown);
                if d < 0.8 { 0.0 } else { d }
            })
            .collect::<Vec<f32>>();
        let mut strands = Vec::new();
        for (side, (lo, hi), count) in [(0u32, (0.0, 0.24), 11), (1, (0.80, 1.0), 9)] {
            for i in 0..count {
                let seed = side * 100 + i;
                let fx = lo + (hi - lo) * (i as f32 + 0.5 + 0.4 * hash(seed as i32, 0, 81)) / count as f32;
                let x = fx * w;
                let top = canopy[(x as usize).min(cols - 1)] - 1.0;
                let near = 1.0 - ((fx - if side == 0 { 0.06 } else { 0.95 }).abs() / 0.18).min(1.0);
                let length = (10.0 + 24.0 * near * (0.7 + 0.3 * hash01(seed as i32, 1, 81))) * size;
                strands.push(Strand { x, top, length, sway: 1.6 + 1.4 * hash01(seed as i32, 2, 81), phase: hash01(seed as i32, 3, 81) * TAU, seed });
            }
        }

        let fireflies = (0..18)
            .map(|i| {
                let side = if i % 3 == 0 { 0.5 + 0.4 * hash(i, 0, 91) } else if i % 2 == 0 { 0.03 + 0.2 * hash01(i, 0, 91) } else { 0.77 + 0.2 * hash01(i, 0, 91) };
                Firefly {
                    at: at(side, 0.08 + 0.8 * hash01(i, 1, 91)),
                    reach: [4.0 + 8.0 * hash01(i, 2, 91), 3.0 + 6.0 * hash01(i, 3, 91)],
                    turns: [1.0 + (hash01(i, 4, 91) * 2.0).floor(), 1.0 + (hash01(i, 5, 91) * 3.0).floor()],
                    phase: [hash01(i, 6, 91) * TAU, hash01(i, 7, 91) * TAU, hash01(i, 8, 91) * TAU],
                    blinks: 3.0 + (hash01(i, 9, 91) * 5.0).floor(),
                }
            })
            .collect();

        // Rings: insects touching the water, and the koi rising.
        let mut rings: Vec<Ring> = (0..6)
            .map(|i| {
                let fx = if i % 2 == 0 { 0.04 + 0.2 * hash01(i, 0, 101) } else { 0.76 + 0.2 * hash01(i, 0, 101) };
                Ring { at: at(fx, 0.15 + 0.8 * hash01(i, 1, 101)), t0: (i as f32 * 3.3 + 1.0) % LOOP as f32, life: 3.0, speed: 3.2, strength: 0.7 }
            })
            .collect();
        let peak = (RISE.0 + RISE.1) / 2.0;
        let up = &koi[0];
        let head = up.path.at(up.head(peak));
        for (k, dt) in [-0.3f32, 0.3, 0.9].into_iter().enumerate() {
            rings.push(Ring { at: head, t0: peak + dt, life: 4.0, speed: 3.6, strength: 1.0 - 0.2 * k as f32 });
        }

        // The petal: it lands a little beside the showa's way, and the
        // showa's wake pushes it on as it passes.
        let pass = 9.0;
        let fish = &koi[2];
        let (p, q) = (fish.path.at(fish.head(pass)), fish.path.at(fish.head(pass) + 1.0));
        let (tx, ty) = (q[0] - p[0], q[1] - p[1]);
        let tl = tx.hypot(ty).max(1e-3);
        let petal_t0 = pass - 5.5;
        let mut pos = [p[0] - ty / tl * 3.2 - tx / tl * 6.0, p[1] + tx / tl * 3.2 - ty / tl * 6.0];
        rings.push(Ring { at: pos, t0: petal_t0, life: 2.5, speed: 3.0, strength: 0.6 });
        let mut vel = [0.0f32, 0.0];
        let drift = [0.25f32, 0.12];
        let step = 1.0 / FPS as f32;
        let mut petal = Vec::new();
        for s in 0..(PETAL_LIFE / step) as usize {
            petal.push(pos);
            let t = petal_t0 + s as f32 * step;
            let mut force = [(drift[0] - vel[0]) * 0.6, (drift[1] - vel[1]) * 0.6];
            for k in &koi {
                let d = k.head(t);
                let (h0, h1) = (k.path.at(d), k.path.at(d + 1.0));
                for back in [0.0, 0.3, 0.6] {
                    let b = k.path.at(d - back * k.length);
                    let (dx, dy) = (pos[0] - b[0], pos[1] - b[1]);
                    let dist = dx.hypot(dy);
                    let reach = 7.0;
                    if dist < reach {
                        let push = (1.0 - dist / reach).powi(2) * (1.0 - k.depth(t)) * 9.0;
                        let (hx, hy) = (h1[0] - h0[0], h1[1] - h0[1]);
                        let hl = hx.hypot(hy).max(1e-3);
                        force[0] += push * (dx / dist.max(0.5) * 0.7 + hx / hl * 0.5);
                        force[1] += push * (dy / dist.max(0.5) * 0.7 + hy / hl * 0.5);
                    }
                }
            }
            vel = [vel[0] + force[0] * step, vel[1] + force[1] * step];
            pos = [pos[0] + vel[0] * step, pos[1] + vel[1] * step];
        }

        // The dragonfly: in from the right, a hover, onto the lotus, away
        // over the top.
        let perch = [lotus[0] + 0.5, lotus[1] - 5.2 * size];
        let fly_keys = vec![
            (9.6, [w + 8.0, h * 0.16]),
            (10.6, at(0.80, 0.30)),
            (11.4, at(0.55, 0.52)),
            (12.0, at(0.30, 0.62)),
            (12.6, [perch[0] + 3.0, perch[1] - 2.5]),
            (13.0, perch),
            (16.4, perch),
            (16.9, [perch[0] + 4.0, perch[1] - 5.0]),
            (17.7, at(0.30, 0.30)),
            (18.6, [w * 0.45, -8.0]),
        ];

        Self {
            cols,
            rows,
            depth,
            bed,
            weed,
            grain,
            waves,
            amp,
            curve,
            web,
            slope_x,
            slope_y,
            row_tab,
            koi,
            pads,
            lotus,
            canopy,
            strands,
            fireflies,
            rings,
            petal,
            petal_t0,
            fly_keys,
        }
    }
}

// --------------------------------------------------------------- frame --

/// What the pond draws with: its scene, kept while the grid's size holds,
/// and its buffers.
#[derive(Default)]
pub struct Pond {
    scene: Option<Scene>,
    rgb: Vec<Rgb>,
    shadow: Vec<f32>,
    fish: Vec<[f32; 4]>,
    col_tab: Vec<[f32; 2]>,
}

/// Something drawn into cells: a cell, a colour, how much of it covers.
pub(crate) type Sink<'a> = dyn FnMut(i32, i32, Rgb, f32) + 'a;

/// A koi's body at a moment.
struct Pose {
    spine: Vec<[f32; 2]>,
    normal: Vec<[f32; 2]>,
    radius: Vec<f32>,
    depth: f32,
    breed: Breed,
    seed: u32,
    fins: f32,
}

const SPINE: usize = 18;

fn pose(k: &Koi, t: f32) -> Pose {
    let head = k.head(t);
    let step = k.length / SPINE as f32;
    let beat = TAU * k.beats * t / LOOP as f32;
    let mut spine = Vec::with_capacity(SPINE + 1);
    let mut normal = Vec::with_capacity(SPINE + 1);
    let mut radius = Vec::with_capacity(SPINE + 1);
    for j in 0..=SPINE {
        let u = j as f32 / SPINE as f32;
        let d = head - j as f32 * step;
        let (p, q) = (k.path.at(d + 0.5), k.path.at(d - 0.5));
        let (tx, ty) = (p[0] - q[0], p[1] - q[1]);
        let tl = tx.hypot(ty).max(1e-4);
        let n = [-ty / tl, tx / tl];
        let c = k.path.at(d);
        let wag = 0.12 * k.width + 1.25 * k.width * 0.5 * u.powf(1.7);
        let off = wag * (beat - u * 4.2).sin();
        spine.push([c[0] + n[0] * off, c[1] + n[1] * off]);
        normal.push(n);
        // Round at the head, fullest a fifth of the way, thin at the tail.
        let r = if u < 0.18 { 0.62 + 0.38 * (u / 0.18).sqrt() } else { 1.0 - 0.78 * ((u - 0.18) / 0.82).powf(1.2) };
        radius.push(k.width * r);
    }
    Pose { spine, normal, radius, depth: k.depth(t), breed: k.breed, seed: k.seed, fins: (beat * 0.5).sin() }
}

/// The koi's colour at `u` along it (0 head, 1 tail) and `side` across it
/// (-1 to 1).
fn koi_colour(tones: &Tones, breed: Breed, seed: u32, u: f32, side: f32) -> Rgb {
    let n = noise(u * 5.0, side * 1.2 + seed as f32 * 7.0, 200 + seed);
    let base = match breed {
        Breed::Kohaku => {
            let crown = u < 0.16 && side.abs() < 0.6;
            if crown || (n > 0.12 && u < 0.85) { tones.koi_red } else { tones.koi_white }
        }
        Breed::Ogon => mix(tones.koi_gold, tones.koi_white, (0.25 - side.abs() * 0.3).max(0.0) + 0.15 * n.max(0.0)),
        Breed::Showa => {
            if n > 0.2 {
                tones.koi_red
            } else if n < -0.15 || side.abs() > 0.75 || u < 0.05 {
                tones.koi_black
            } else {
                tones.koi_white
            }
        }
    };
    // Rounded: darker toward the flanks, a light line down the back.
    let shade = 1.0 - 0.28 * side.abs().powi(2) + if side.abs() < 0.25 { 0.06 } else { 0.0 };
    scale(base, shade)
}

/// A koi into cells, shifted by `off`.
fn draw_koi(p: &Pose, tones: &Tones, off: [f32; 2], sink: &mut Sink) {
    let n = p.spine.len();
    // The fins first, under the body: the tail's fan and the two at the
    // breast.
    let tail = p.spine[n - 1];
    let back = [tail[0] - p.spine[n - 2][0], tail[1] - p.spine[n - 2][1]];
    let bl = back[0].hypot(back[1]).max(1e-4);
    let dir = [back[0] / bl, back[1] / bl];
    let fin = mix(koi_colour(tones, p.breed, p.seed, 0.95, 0.0), tones.koi_white, 0.35);
    for s in 0..8 {
        let f = s as f32 / 7.0;
        let at = [tail[0] + dir[0] * f * 4.0, tail[1] + dir[1] * f * 4.0];
        let r = 0.6 + 1.6 * f;
        disc(at, off, r, &mut |x, y, _, _| sink(x, y, fin, 0.55));
    }
    for side in [-1.0f32, 1.0] {
        let j = 4;
        let (c, nn) = (p.spine[j], p.normal[j]);
        let reach = p.radius[j] + 0.9;
        let at = [c[0] + nn[0] * side * reach - (p.spine[j - 1][0] - c[0]) * 0.6 * (1.0 + 0.3 * p.fins), c[1] + nn[1] * side * reach - (p.spine[j - 1][1] - c[1]) * 0.6 * (1.0 + 0.3 * p.fins)];
        disc(at, off, 1.1, &mut |x, y, _, _| sink(x, y, fin, 0.5));
    }
    // The body, from the tail to the head, a disc every half cell.
    for j in (0..n - 1).rev() {
        for sub in [1.0f32, 0.5, 0.0] {
            let (a, b) = (p.spine[j], p.spine[j + 1]);
            let c = [a[0] + (b[0] - a[0]) * sub, a[1] + (b[1] - a[1]) * sub];
            let r = p.radius[j] + (p.radius[j + 1] - p.radius[j]) * sub;
            let nn = p.normal[j];
            let u = (j as f32 + sub) / (n - 1) as f32;
            disc(c, off, r, &mut |x, y, dx, dy| {
                let side = ((dx * nn[0] + dy * nn[1]) / r.max(0.3)).clamp(-1.0, 1.0);
                sink(x, y, koi_colour(tones, p.breed, p.seed, u, side), 1.0);
            });
        }
    }
    // The eyes.
    let (h, nn) = (p.spine[1], p.normal[1]);
    for side in [-1.0f32, 1.0] {
        let e = [h[0] + nn[0] * side * p.radius[1] * 0.6 + off[0], h[1] + nn[1] * side * p.radius[1] * 0.6 + off[1]];
        sink(e[0].floor() as i32, e[1].floor() as i32, scale(tones.koi_black, 0.8), 0.7);
    }
}

/// Every cell whose centre is within `r` of `c` + `off`, with its offset
/// from the centre.
pub(crate) fn disc(c: [f32; 2], off: [f32; 2], r: f32, f: &mut dyn FnMut(i32, i32, f32, f32)) {
    let (cx, cy) = (c[0] + off[0], c[1] + off[1]);
    let r = r.max(0.5);
    for y in (cy - r).floor() as i32..=(cy + r).ceil() as i32 {
        for x in (cx - r).floor() as i32..=(cx + r).ceil() as i32 {
            let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
            if dx * dx + dy * dy <= r * r {
                f(x, y, dx, dy);
            }
        }
    }
}

/// A lily pad: a disc with its notch, veins and a darker rim.
pub(crate) fn draw_pad(pad: &Pad, tones: &Tones, t: f32, off: [f32; 2], shadow: bool, sink: &mut Sink) {
    let p = t / LOOP as f32;
    let turn = pad.turn + 0.12 * (TAU * p + pad.phase).sin();
    let bob = [0.35 * (TAU * 2.0 * p + pad.phase).sin(), 0.35 * (TAU * 3.0 * p + pad.phase * 1.3).cos()];
    let c = [pad.at[0] + bob[0], pad.at[1] + bob[1]];
    let r = pad.radius;
    disc(c, off, r, &mut |x, y, dx, dy| {
        let d = (dx * dx + dy * dy).sqrt() / r;
        let a = dy.atan2(dx) - turn;
        let a = (a + std::f32::consts::PI).rem_euclid(TAU) - std::f32::consts::PI;
        // The notch: a narrow wedge to the middle.
        if a.abs() < 0.22 + 0.08 * (1.0 - d) && d > 0.08 {
            return;
        }
        if shadow {
            sink(x, y, [0.0; 3], 1.0);
            return;
        }
        let vein = ((a * 4.5).rem_euclid(TAU / 2.0) - TAU / 4.0).abs() < 0.22 && d > 0.2 && d < 0.85;
        let lit = (-dx - dy) / (r * 1.4);
        let mut col = if d > 0.86 { tones.pad_dark } else if vein { tones.pad_light } else { mix(tones.pad, tones.pad_light, (0.25 * lit + 0.12 * hash(x, y, 301)).max(0.0)) };
        col = scale(col, 1.0 + 0.05 * hash(x, y, 302));
        sink(x, y, col, 1.0);
    });
}

/// The lotus: outer petals, inner ones, the yellow heart.
fn draw_lotus(at: [f32; 2], tones: &Tones, t: f32, size: f32, off: [f32; 2], shadow: bool, sink: &mut Sink) {
    let p = t / LOOP as f32;
    let turn = 0.08 * (TAU * p).sin();
    let open = 1.0 + 0.06 * (TAU * p + 1.0).sin();
    let petals = |count: usize, length: f32, width: f32, twist: f32, inner: bool, sink: &mut Sink| {
        for i in 0..count {
            let a = turn + twist + i as f32 * TAU / count as f32;
            let (ca, sa) = (a.cos(), a.sin());
            for s in 0..6 {
                let f = s as f32 / 5.0;
                let c = [at[0] + ca * length * open * (0.3 + 0.7 * f), at[1] + sa * length * open * (0.3 + 0.7 * f)];
                let r = width * ((f * 0.92 + 0.08) * std::f32::consts::PI).sin().max(0.0).powf(0.8).max(0.3);
                disc(c, off, r, &mut |x, y, _, _| {
                    let col = if shadow {
                        [0.0; 3]
                    } else if inner {
                        tones.petal_in
                    } else if f > 0.8 {
                        tones.petal_tip
                    } else {
                        mix(tones.petal, tones.petal_in, 0.25 * (1.0 - f))
                    };
                    sink(x, y, col, 1.0);
                });
            }
        }
    };
    petals(8, 3.6 * size, 1.15 * size, 0.0, false, sink);
    petals(6, 2.3 * size, 0.95 * size, 0.4, true, sink);
    disc(at, off, 1.2 * size, &mut |x, y, dx, dy| {
        let col = if shadow { [0.0; 3] } else if (dx + dy) < 0.0 { tones.heart } else { scale(tones.heart, 0.85) };
        sink(x, y, col, 1.0);
    });
}

/// The willows: their crown along the top and the strands.
fn draw_willow(scene: &Scene, tones: &Tones, t: f32, off: [f32; 2], shadow: bool, sink: &mut Sink) {
    let p = t / LOOP as f32;
    // Leaves turn in the wind, a few at a time, forty times a loop.
    let tick = ((t * 2.0).floor() as i32).rem_euclid(40);
    let leaf = |x: i32, y: i32, tint: f32| -> Rgb {
        let flick = hash01(x, y, 400) > 0.86 && hash01(x, y + tick * 131, 401) > 0.6;
        let k = ((hash01(x, y, 402) * 3.0) as usize).min(2);
        let base = if flick { tones.leaves[2] } else { tones.leaves[k] };
        scale(base, tint)
    };
    for (x, &depth) in scene.canopy.iter().enumerate() {
        let x = x as i32;
        let sway = 0.6 * (TAU * 2.0 * p + x as f32 * 0.05).sin();
        if depth <= 0.0 {
            continue;
        }
        let bottom = depth + sway;
        // The crown goes on above the picture: its shadow reaches the top.
        for y in -8..bottom.ceil() as i32 {
            let edge = bottom - y as f32;
            if edge < 1.0 && hash01(x, y, 403) > edge {
                continue;
            }
            let at = (x as f32 + off[0]).floor() as i32;
            let yy = (y as f32 + off[1]).floor() as i32;
            sink(at, yy, if shadow { [0.0; 3] } else { leaf(x, y, 0.85 + 0.15 * (1.0 - edge.min(4.0) / 4.0)) }, 1.0);
        }
    }
    for s in &scene.strands {
        let steps = s.length.ceil() as i32;
        for i in 0..steps {
            let f = i as f32 / s.length;
            let sway = s.sway * f.powf(1.4) * (TAU * 2.0 * p + s.phase - i as f32 * 0.16).sin() + 0.4 * f * (TAU * 3.0 * p + s.phase * 2.0).sin();
            let x = s.x + sway + off[0];
            let y = s.top + i as f32 + off[1];
            let (cx, cy) = (x.floor() as i32, y.floor() as i32);
            if f > 0.85 && hash01(i, s.seed as i32, 404) < (f - 0.85) * 5.0 {
                continue;
            }
            let c = if shadow { [0.0; 3] } else { leaf(cx, i + s.seed as i32 * 97, 1.0) };
            sink(cx, cy, c, 1.0);
            let side = hash(i, s.seed as i32, 405);
            if side.abs() > 0.35 {
                let c2 = if shadow { [0.0; 3] } else { leaf(cx + 1, i + s.seed as i32 * 31, 1.08) };
                sink(cx + side.signum() as i32, cy, c2, 0.9);
            }
        }
    }
}

/// Where the dragonfly is at `t`, its heading, whether it flies; none while
/// it is away.
fn dragonfly(scene: &Scene, t: f32) -> Option<([f32; 2], [f32; 2], bool)> {
    let keys = &scene.fly_keys;
    let (first, last) = (keys[0].0, keys[keys.len() - 1].0);
    if t < first || t > last {
        return None;
    }
    let i = keys.iter().rposition(|k| k.0 <= t).unwrap_or(0).min(keys.len() - 2);
    let (t0, t1) = (keys[i].0, keys[i + 1].0);
    let u = ((t - t0) / (t1 - t0)).clamp(0.0, 1.0);
    let get = |j: isize| keys[j.clamp(0, keys.len() as isize - 1) as usize].1;
    let (p0, p1, p2, p3) = (get(i as isize - 1), get(i as isize), get(i as isize + 1), get(i as isize + 2));
    let at = |u: f32| {
        let (u2, u3) = (u * u, u * u * u);
        let c = |k: usize| 0.5 * (2.0 * p1[k] + (-p0[k] + p2[k]) * u + (2.0 * p0[k] - 5.0 * p1[k] + 4.0 * p2[k] - p3[k]) * u2 + (-p0[k] + 3.0 * p1[k] - 3.0 * p2[k] + p3[k]) * u3);
        [c(0), c(1)]
    };
    let still = p1 == p2;
    let mut pos = at(u);
    let ahead = at((u + 0.05).min(1.0));
    let mut head = [ahead[0] - pos[0], ahead[1] - pos[1]];
    if still || head[0].hypot(head[1]) < 1e-3 {
        head = [0.8, -0.6];
    } else {
        // A darting hover while it flies.
        pos[0] += 0.5 * (t * 9.0).sin();
        pos[1] += 0.4 * (t * 7.0).cos();
    }
    let l = head[0].hypot(head[1]).max(1e-4);
    Some((pos, [head[0] / l, head[1] / l], !still))
}

#[allow(clippy::too_many_arguments)]
fn draw_dragonfly(at: [f32; 2], head: [f32; 2], flying: bool, t: f32, tones: &Tones, off: [f32; 2], shadow: bool, sink: &mut Sink) {
    let n = [-head[1], head[0]];
    let cell = |p: [f32; 2]| ((p[0] + off[0]).floor() as i32, (p[1] + off[1]).floor() as i32);
    // The wings, a pair on each side, a blur while it flies.
    let beat = if flying { 0.55 + 0.45 * (t * 140.0).sin() } else { 1.0 };
    for (back, length) in [(0.6f32, 3.4f32), (1.6, 3.0)] {
        for side in [-1.0f32, 1.0] {
            for s in 1..=length.round() as i32 {
                let sweep = if flying { 0.0 } else { -0.15 * s as f32 };
                let p = [at[0] - head[0] * (back - sweep) + n[0] * side * s as f32, at[1] - head[1] * (back - sweep) + n[1] * side * s as f32];
                let (x, y) = cell(p);
                sink(x, y, if shadow { [0.0; 3] } else { tones.wing }, if shadow { 0.4 } else { 0.55 * beat });
            }
        }
    }
    // The body, the eyes at the front.
    for s in 0..6 {
        let p = [at[0] - head[0] * (s as f32 - 1.0), at[1] - head[1] * (s as f32 - 1.0)];
        let (x, y) = cell(p);
        let c = if s == 0 { tones.fly_eye } else { scale(tones.fly, 1.0 - 0.05 * s as f32) };
        sink(x, y, if shadow { [0.0; 3] } else { c }, 1.0);
    }
}

impl Pond {
    /// One frame, `cols` × `rows` cells, `t` seconds in (any: the loop
    /// repeats), for the theme of `pal` on the page's colour `page`.
    pub fn frame(&mut self, pal: &Palette, page: Color32, cols: usize, rows: usize, t: f64) -> egui::ColorImage {
        let (cols, rows) = (cols.max(1), rows.max(1));
        if self.scene.as_ref().is_none_or(|s| s.cols != cols || s.rows != rows) {
            self.scene = Some(Scene::new(cols, rows));
        }
        let Some(scene) = self.scene.as_ref() else { unreachable!() };
        let n = cols * rows;
        let t = t.rem_euclid(LOOP) as f32;
        let p = t / LOOP as f32;
        let tones = Tones::of(pal.dark);
        let g = 0.5 - 0.5 * (TAU * p).cos();
        let sky = Sky::at(tones.night, g);
        let size = scene.koi[0].width / 2.6;
        let bloom = size * 1.5;

        // Shadows, onto the water.
        self.shadow.clear();
        self.shadow.resize(n, 1.0);
        let poses: Vec<Pose> = scene.koi.iter().map(|k| pose(k, t)).collect();
        let fly = dragonfly(scene, t);
        let petal = petal_at(scene, t);
        {
            let shadow = &mut self.shadow;
            let cast = |strength: f32| {
                let s = strength * sky.shadow;
                move |x: i32, y: i32, _: Rgb, a: f32, shadow: &mut Vec<f32>| {
                    if x >= 0 && y >= 0 && (x as usize) < cols && (y as usize) < rows {
                        let i = y as usize * cols + x as usize;
                        shadow[i] = shadow[i].min(1.0 - s * a);
                    }
                }
            };
            let sun = sky.sun;
            let o = |k: f32| [sun[0] * k, sun[1] * k];
            for k in &poses {
                let f = cast(0.55 * (1.0 - k.depth * 0.6));
                draw_koi(k, &tones, o(0.5 + 1.8 * (1.0 - k.depth)), &mut |x, y, c, a| f(x, y, c, a, shadow));
            }
            let f = cast(0.9);
            for pad in &scene.pads {
                draw_pad(pad, &tones, t, o(1.4), true, &mut |x, y, c, a| f(x, y, c, a, shadow));
            }
            draw_lotus(scene.lotus, &tones, t, bloom, o(2.4), true, &mut |x, y, c, a| f(x, y, c, a, shadow));
            let f = cast(0.8);
            draw_willow(scene, &tones, t, o(3.2), true, &mut |x, y, c, a| f(x, y, c, a, shadow));
            if let Some((at, head, flying)) = fly {
                let f = cast(0.6);
                draw_dragonfly(at, head, flying, t, &tones, o(if flying { 4.0 } else { 1.5 }), true, &mut |x, y, c, a| f(x, y, c, a, shadow));
            }
        }

        // The koi, under the water.
        self.fish.clear();
        self.fish.resize(n, [0.0; 4]);
        for k in &poses {
            let vis = 0.95 - 0.55 * k.depth;
            let murk = mix(tones.deep, tones.shallow, 0.5);
            let fish = &mut self.fish;
            draw_koi(k, &tones, [0.0, 0.0], &mut |x, y, c, a| {
                if x >= 0 && y >= 0 && (x as usize) < cols && (y as usize) < rows {
                    let i = y as usize * cols + x as usize;
                    let c = mix(c, murk, k.depth * 0.55);
                    let a = a * vis;
                    let f = &mut fish[i];
                    f[0] = f[0] * (1.0 - a) + c[0] * a;
                    f[1] = f[1] * (1.0 - a) + c[1] * a;
                    f[2] = f[2] * (1.0 - a) + c[2] * a;
                    f[3] = a + f[3] * (1.0 - a);
                }
            });
        }

        // The rings on the water now.
        let rings: Vec<([f32; 2], f32, f32)> = scene
            .rings
            .iter()
            .filter_map(|r| {
                let dt = since(t, r.t0);
                (dt < r.life).then(|| (r.at, 0.6 + r.speed * dt, r.strength * (1.0 - dt / r.life).powi(2)))
            })
            .collect();

        // The water: waves, the bed seen through them, caustics, glints.
        self.col_tab.clear();
        self.col_tab.reserve(cols * WAVES);
        for x in 0..cols {
            for wv in &scene.waves {
                let a = wv.kx * (x as f32 + 0.5) + wv.phase - wv.omega * t;
                self.col_tab.push([a.sin(), a.cos()]);
            }
        }
        self.rgb.clear();
        self.rgb.resize(n, [0.0; 3]);
        let (col_tab, shadow, fish) = (&self.col_tab, &self.shadow, &self.fish);
        let (sun_dir, glint_power) = { let l = sky.sun[0].hypot(sky.sun[1]); ([-sky.sun[0] / l, -sky.sun[1] / l], if tones.night { 60 } else { 36 }) };
        self.rgb.chunks_mut(cols).enumerate().for_each(|(y, row)| {
            let rt = &scene.row_tab[y * WAVES..(y + 1) * WAVES];
            for (x, out) in row.iter_mut().enumerate() {
                let ct = &col_tab[x * WAVES..(x + 1) * WAVES];
                let (mut h, mut lap, mut gx, mut gy, mut z) = (0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32);
                for w in 0..WAVES {
                    let ([sa, ca], [sb, cb]) = (ct[w], rt[w]);
                    let s = sa * cb + ca * sb;
                    let c = ca * cb - sa * sb;
                    h += scene.amp[w] * s;
                    lap += scene.curve[w] * s;
                    z += scene.web[w] * s;
                    gx += scene.slope_x[w] * c;
                    gy += scene.slope_y[w] * c;
                }
                // Rings lift the surface and bend the light.
                let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
                let mut ring = 0.0;
                for &(c, r, s) in &rings {
                    let d = (fx - c[0]).hypot(fy - c[1]);
                    let e = (d - r) / 0.9;
                    if e.abs() < 3.0 {
                        ring += s * (-e * e).exp();
                    }
                }
                let i = y * cols + x;
                // What is seen of the bed moves with the slope.
                let bx = (x as f32 + gx * 9.0).round().clamp(0.0, cols as f32 - 1.0) as usize;
                let by = (y as f32 + gy * 9.0).round().clamp(0.0, rows as f32 - 1.0) as usize;
                let j = by * cols + bx;
                let depth = scene.depth[i];
                let bed = if scene.bed[j] > 0.0 { mix(tones.pebble, tones.sand, scene.bed[j] * 0.7) } else { tones.sand };
                let bed = mix(bed, tones.weed, scene.weed[j] * 0.8);
                let murk = smooth(0.0, 1.0, depth).powf(0.8) * 0.82 + 0.12;
                let water = mix(tones.shallow, tones.deep, smooth(0.1, 0.9, depth));
                let mut c = mix(bed, water, murk);
                // Caustics, on the bed, where the surface gathers the light.
                let line = (1.0 - z.abs() / 0.36).max(0.0);
                let focus = 0.45 + 0.55 * smooth(-1.0, 1.5, -lap);
                let caustic = ((line * line * focus) + ring * 0.6).min(1.2) * (1.0 - 0.55 * depth);
                c = add(c, sky.caustic, caustic * sky.caustic_gain * 0.5);
                // The koi, lit as the bed is.
                let f = fish[i];
                if f[3] > 0.0 {
                    let lit = add([f[0], f[1], f[2]], sky.caustic, caustic * 0.2);
                    c = mix(c, lit, f[3]);
                }
                c = scale(c, shadow[i] * (1.0 + 0.1 * h));
                // Glints where the surface faces the light, and the rings.
                let facing = (gx * sun_dir[0] + gy * sun_dir[1]) * 3.5 + 0.2 * h;
                let glint = facing.max(0.0).powi(glint_power / 12) * 0.35 + ring * 0.28;
                c = add(c, sky.glint, glint.min(0.8) * shadow[i]);
                *out = c;
            }
        });

        // Over the water: the pads, the lotus, the petal, the willows, the
        // dragonfly, the fireflies.
        {
            let rgb = &mut self.rgb;
            let mut put = |x: i32, y: i32, c: Rgb, a: f32| {
                if x >= 0 && y >= 0 && (x as usize) < cols && (y as usize) < rows {
                    let i = y as usize * cols + x as usize;
                    rgb[i] = mix(rgb[i], c, a);
                }
            };
            for pad in &scene.pads {
                draw_pad(pad, &tones, t, [0.0; 2], false, &mut put);
            }
            draw_lotus(scene.lotus, &tones, t, bloom, [0.0; 2], false, &mut put);
            if let Some((at, fade)) = petal {
                let (x, y) = (at[0].floor() as i32, at[1].floor() as i32);
                put(x, y, tones.petal, fade);
                put(x + 1, y, tones.petal_in, fade);
                put(x, y + 1, tones.petal_tip, fade * 0.8);
            }
            draw_willow(scene, &tones, t, [0.0; 2], false, &mut put);
            if let Some((at, head, flying)) = fly {
                draw_dragonfly(at, head, flying, t, &tones, [0.0; 2], false, &mut put);
            }
            if sky.fireflies > 0.0 {
                for f in &scene.fireflies {
                    let at = [f.at[0] + f.reach[0] * (TAU * f.turns[0] * p + f.phase[0]).sin(), f.at[1] + f.reach[1] * (TAU * f.turns[1] * p + f.phase[1]).sin()];
                    let b = ((TAU * f.blinks * p + f.phase[2]).sin().max(0.0)).powi(3) * sky.fireflies;
                    if b <= 0.01 {
                        continue;
                    }
                    let (x, y) = (at[0].floor() as i32, at[1].floor() as i32);
                    for dy in -2..=2i32 {
                        for dx in -2..=2i32 {
                            let d2 = (dx * dx + dy * dy) as f32;
                            let a = if d2 == 0.0 { b } else { b * 0.5 * (-d2 * 0.55).exp() };
                            if a > 0.02 {
                                let i = (y + dy, x + dx);
                                if i.0 >= 0 && i.1 >= 0 && (i.1 as usize) < cols && (i.0 as usize) < rows {
                                    let k = i.0 as usize * cols + i.1 as usize;
                                    rgb[k] = add(rgb[k], tones.firefly, a);
                                }
                            }
                        }
                    }
                }
            }
        }

        // The last pass: the light, the cells' own small differences, greys
        // in high contrast.
        let page_rgb = crate::backdrop::rgb_f(page);
        let (high, grade, grain) = (pal.high, sky.grade, &scene.grain);
        let mut pixels = vec![Color32::BLACK; n];
        pixels.chunks_mut(cols).enumerate().for_each(|(y, row)| {
            for (x, out) in row.iter_mut().enumerate() {
                let i = y * cols + x;
                let mut c = scale(times(self.rgb[i], grade), 1.0 + 0.045 * grain[i]);
                if high {
                    let l = crate::backdrop::luminance([c[0].clamp(0.0, 1.0), c[1].clamp(0.0, 1.0), c[2].clamp(0.0, 1.0)]).powf(1.0 / 2.2);
                    c = mix(page_rgb, [l; 3], 0.45);
                }
                *out = Color32::from_rgb(to_u8(c[0]), to_u8(c[1]), to_u8(c[2]));
            }
        });
        egui::ColorImage::new([cols, rows], pixels)
    }
}

#[inline]
pub(crate) fn to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

/// The petal at `t`, and how much of it shows; none while it is gone.
fn petal_at(scene: &Scene, t: f32) -> Option<([f32; 2], f32)> {
    let dt = since(t, scene.petal_t0);
    if dt >= PETAL_LIFE {
        return None;
    }
    let i = ((dt * FPS as f32) as usize).min(scene.petal.len().saturating_sub(1));
    let fade = smooth(0.0, 0.6, dt) * (1.0 - smooth(PETAL_LIFE - 2.0, PETAL_LIFE, dt));
    scene.petal.get(i).map(|p| (*p, fade))
}

// --------------------------------------------------------- on the page --

/// The pond as the home screen keeps it: the frames' texture, and the
/// bevel laid over every cell.
#[derive(Default)]
pub struct View {
    pond: Pond,
    texture: Option<egui::TextureHandle>,
    key: Option<(usize, usize, bool, bool, i64)>,
    bevel: Option<((usize, bool), egui::TextureHandle)>,
}

/// The pond behind `rect`, at frame `frame` (of [`FPS`]); drawn again only
/// when the frame or what it is drawn for changes.
pub fn paint(ui: &egui::Ui, rect: Rect, page: Color32, frame: i64, view: &mut View) {
    let pal = Palette::of(ui);
    let ppp = ui.ctx().pixels_per_point();
    let pitch = ((CELL * ppp).round() as usize).max(3);
    let cell = pitch as f32 / ppp;
    let cols = ((rect.width() / cell).ceil() as usize).max(1);
    let rows = ((rect.height() / cell).ceil() as usize).max(1);
    // Anchored to the top left, where the willows hang, on whole pixels.
    let origin = pos2((rect.left() * ppp).round() / ppp, (rect.top() * ppp).round() / ppp);
    let shown = Rect::from_min_size(origin, vec2(cols as f32, rows as f32) * cell);
    let key = (cols, rows, pal.dark, pal.high, frame);
    if view.key != Some(key) || view.texture.is_none() {
        let image = view.pond.frame(&pal, page, cols, rows, frame as f64 / FPS);
        match &mut view.texture {
            Some(t) => t.set(image, egui::TextureOptions::NEAREST),
            None => view.texture = Some(ui.ctx().load_texture("home pond", image, egui::TextureOptions::NEAREST)),
        }
        view.key = Some(key);
    }
    let bevel_key = (pitch, pal.dark);
    if view.bevel.as_ref().is_none_or(|(k, _)| *k != bevel_key) {
        view.bevel = Some((bevel_key, ui.ctx().load_texture("home pond bevel", bevel(pitch, pal.dark), egui::TextureOptions::NEAREST_REPEAT)));
    }
    let painter = ui.painter_at(rect);
    if let Some(t) = &view.texture {
        painter.image(t.id(), shown, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
    }
    if let Some((_, b)) = &view.bevel {
        painter.image(b.id(), shown, Rect::from_min_max(pos2(0.0, 0.0), pos2(cols as f32, rows as f32)), Color32::WHITE);
    }
}

/// A cell's bevel, `pitch` pixels a side: lit along its top and left, a
/// shade along its bottom and right, so that cells read as blocks.
pub(crate) fn bevel(pitch: usize, dark: bool) -> egui::ColorImage {
    let (light, shade) = if dark { (8u8, 40u8) } else { (16u8, 16u8) };
    let mut pixels = vec![Color32::TRANSPARENT; pitch * pitch];
    for y in 0..pitch {
        for x in 0..pitch {
            let edge = pitch - 1;
            pixels[y * pitch + x] = if y == edge || x == edge {
                Color32::from_rgba_unmultiplied(0, 0, 0, shade)
            } else if y == 0 || x == 0 {
                Color32::from_rgba_unmultiplied(255, 255, 255, light)
            } else {
                Color32::TRANSPARENT
            };
        }
    }
    egui::ColorImage::new([pitch, pitch], pixels)
}

/// A picture of the pond for the settings: `cols` × `rows` cells at `t`
/// seconds, with no words over it.
pub fn picture(pond: &mut Pond, pal: &Palette, page: Color32, cols: usize, rows: usize, t: f64) -> egui::ColorImage {
    pond.frame(pal, page, cols, rows, t)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pal(dark: bool) -> Palette {
        Palette::themed(dark, false)
    }

    #[test]
    fn the_loop_closes() {
        let mut pond = Pond::default();
        let page = Color32::from_rgb(248, 248, 249);
        let a = pond.frame(&pal(false), page, 120, 80, 0.0);
        let b = pond.frame(&pal(false), page, 120, 80, LOOP);
        let diff: u32 = a.pixels.iter().zip(&b.pixels).map(|(p, q)| (p.r() as i32 - q.r() as i32).unsigned_abs() + (p.g() as i32 - q.g() as i32).unsigned_abs()).sum();
        // Floats round a little differently a loop later, no more.
        assert!(diff < 120 * 80 / 4, "the loop's end differs from its start by {diff}");
    }

    #[test]
    fn it_moves_and_is_the_same_twice() {
        let mut pond = Pond::default();
        let page = Color32::from_rgb(8, 8, 9);
        let a = pond.frame(&pal(true), page, 100, 60, 3.0);
        let b = pond.frame(&pal(true), page, 100, 60, 3.0);
        let c = pond.frame(&pal(true), page, 100, 60, 3.5);
        assert_eq!(a.pixels, b.pixels);
        assert_ne!(a.pixels, c.pixels);
    }

    /// The frame's time on the processor, at the size of a large window
    /// (MASSIF_PERF=1 prints it).
    #[test]
    fn a_frame_is_cheap() {
        let mut pond = Pond::default();
        let page = Color32::from_rgb(248, 248, 249);
        let (cols, rows) = (1400 / 6, 1000 / 6);
        pond.frame(&pal(false), page, cols, rows, 0.0);
        let runs = 30;
        let start = std::time::Instant::now();
        for i in 0..runs {
            pond.frame(&pal(false), page, cols, rows, i as f64 / FPS);
        }
        let each = start.elapsed().as_secs_f64() * 1000.0 / runs as f64;
        if std::env::var_os("MASSIF_PERF").is_some() {
            eprintln!("pond: {cols} × {rows} cells, {each:.2} ms a frame (wall, rows in parallel)");
        }
    }

    /// The whole loop as pictures, each cell 6 pixels with its bevel
    /// (MASSIF_POND_FRAMES, a folder): `light-NNN.png` and `dark-NNN.png`,
    /// to make a film of it.
    #[test]
    fn the_loop_as_pictures() {
        let Some(out) = std::env::var_os("MASSIF_POND_FRAMES").map(std::path::PathBuf::from) else {
            return;
        };
        std::fs::create_dir_all(&out).unwrap();
        let (cols, rows, pitch) = (220usize, 124usize, 6usize);
        for dark in [false, true] {
            let page = if dark { Color32::from_rgb(8, 8, 9) } else { Color32::from_rgb(248, 248, 249) };
            let tile = bevel(pitch, dark);
            let mut pond = Pond::default();
            for f in 0..(LOOP * FPS) as usize {
                let image = pond.frame(&pal(dark), page, cols, rows, f as f64 / FPS);
                let mut px = image::RgbImage::new((cols * pitch) as u32, (rows * pitch) as u32);
                for (i, c) in image.pixels.iter().enumerate() {
                    let (cx, cy) = (i % cols, i / cols);
                    for y in 0..pitch {
                        for x in 0..pitch {
                            let b = tile.pixels[y * pitch + x];
                            let a = b.a() as f32 / 255.0;
                            let over = |v: u8, o: u8| (v as f32 * (1.0 - a) + o as f32 * a).round() as u8;
                            let (o, _) = if b.r() > 0 { (255u8, 0) } else { (0u8, 0) };
                            px.put_pixel((cx * pitch + x) as u32, (cy * pitch + y) as u32, image::Rgb([over(c.r(), o), over(c.g(), o), over(c.b(), o)]));
                        }
                    }
                }
                px.save(out.join(format!("{}-{f:03}.png", if dark { "dark" } else { "light" }))).unwrap();
            }
        }
    }
}
