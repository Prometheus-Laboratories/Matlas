//! **Axolotl**, a background of the home screen: a pond seen from above in
//! the pond's blocks (see [`crate::pond`]), with an axolotl floating on its
//! back in the middle.
//!
//! It is a loop of [`LOOP`] seconds that closes on itself:
//! - the axolotl breathes, its belly rising, its gills sway, it drifts and
//!   turns a little, rings spread from it and its shadow follows it on the
//!   bed;
//! - the water's light gathers in rounded cells (the bright edges of a
//!   moving Voronoi web, its cells rounded where the nearest two points are
//!   near alike);
//! - two shoals of tiny fish cross, bubbles rise in
//!   dotted trails, seaweed sways;
//! - frilly corals and lily pads along the sides and in the corners leave
//!   the middle open for the words;
//! - pastel turquoise water and pink and lavender corals in the light
//!   theme; deep blue night water, magenta and violet corals and glowing
//!   motes in the dark one.
//!
//! Drawn on the processor into a texture of one texel a cell, at [`FPS`],
//! as the pond is; greys in high contrast.

use crate::pond::{self, Pad, Path, Rgb, Sink, add, disc, fbm, hash, hash01, hex, mix, scale, smooth, to_u8};
use crate::theme::Palette;
use egui::{Color32, Rect, pos2, vec2};

/// Frames a second while it moves, as the pond's.
pub const FPS: f64 = pond::FPS;
/// The loop, in seconds: the pond's, whose fish and pads it shares.
pub const LOOP: f64 = pond::LOOP;
/// A cell's side, in points.
pub const CELL: f32 = pond::CELL;

const TAU: f32 = std::f32::consts::TAU;

// ------------------------------------------------------------- colours --

/// The colours of a theme.
struct Tones {
    night: bool,
    shallow: Rgb,
    deep: Rgb,
    caustic: Rgb,
    caustic_gain: f32,
    ring: Rgb,
    /// The corals' palettes: shade, body, light.
    corals: [[Rgb; 3]; 4],
    weed: [Rgb; 2],
    fish: [Rgb; 3],
    bubble: Rgb,
    motes: [Rgb; 2],
    skin: Rgb,
    skin_shade: Rgb,
    skin_light: Rgb,
    belly: Rgb,
    belly_light: Rgb,
    line: Rgb,
    gill: Rgb,
    gill_dark: Rgb,
    gill_light: Rgb,
    cheek: Rgb,
    face: Rgb,
    /// The pond's colours, for its fish and pads.
    pond: pond::Tones,
}

impl Tones {
    fn of(dark: bool) -> Self {
        let mut pond = pond::Tones::of(dark);
        if dark {
            (pond.pad, pond.pad_dark, pond.pad_light) = (hex(0x1d5a52), hex(0x123d3a), hex(0x2c7a68));
            Self {
                night: true,
                shallow: hex(0x0e2c5a),
                deep: hex(0x061634),
                caustic: hex(0x5d8ef0),
                caustic_gain: 0.28,
                ring: hex(0x8fb4ff),
                corals: [
                    [hex(0x7a1660), hex(0xc8309a), hex(0xd64aa4)],
                    [hex(0x3e2288), hex(0x7446d0), hex(0x8a6ee0)],
                    [hex(0x6a1a7c), hex(0xa23cc0), hex(0xb85ccc)],
                    [hex(0x8a1848), hex(0xd8407c), hex(0xd6628c)],
                ],
                weed: [hex(0x14504a), hex(0x23705e)],
                fish: [hex(0xe0803a), hex(0xd8b040), hex(0x4a90e0)],
                bubble: hex(0x86a6dc),
                motes: [hex(0x8ff8ff), hex(0xff9ce8)],
                skin: hex(0xe6c0d0),
                skin_shade: hex(0xd09ab4),
                skin_light: hex(0xf8e0ea),
                belly: hex(0xf6a8c8),
                belly_light: hex(0xffc8dc),
                line: hex(0x8a2e60),
                gill: hex(0xff5fa2),
                gill_dark: hex(0xc23278),
                gill_light: hex(0xff9cc8),
                cheek: hex(0xff86b4),
                face: hex(0x4a1634),
                pond,
            }
        } else {
            (pond.pad, pond.pad_dark, pond.pad_light) = (hex(0x8fd08a), hex(0x62ad6c), hex(0xbfeeae));
            Self {
                night: false,
                shallow: hex(0xb2ece2),
                deep: hex(0x74d0d0),
                caustic: hex(0xf6fffc),
                caustic_gain: 0.2,
                ring: hex(0xffffff),
                corals: [
                    [hex(0xe46f9a), hex(0xff9dc0), hex(0xffd0e0)],
                    [hex(0x9a7ad8), hex(0xc4a8f2), hex(0xe6d8ff)],
                    [hex(0xe88a78), hex(0xffb4a0), hex(0xffdcd0)],
                    [hex(0xc76ac0), hex(0xec9ce0), hex(0xfcd2f4)],
                ],
                weed: [hex(0x4fae86), hex(0x78cc9c)],
                fish: [hex(0xff8c3a), hex(0xffc93a), hex(0x3a8cf0)],
                bubble: hex(0xffffff),
                motes: [hex(0xffffff), hex(0xffffff)],
                skin: hex(0xffe6ee),
                skin_shade: hex(0xf3bccd),
                skin_light: hex(0xfff8fa),
                belly: hex(0xffb8d0),
                belly_light: hex(0xffd6e4),
                line: hex(0xc04e7e),
                gill: hex(0xff78a8),
                gill_dark: hex(0xe0507f),
                gill_light: hex(0xffb0cc),
                cheek: hex(0xff98b8),
                face: hex(0x6a2846),
                pond,
            }
        }
    }
}

// ------------------------------------------------------------ axolotl --

/// The axolotl at a moment: where its head is (cells), its turn, its size
/// (cells a unit of its drawing), its breath (0–1), its gills' and tail's
/// sway.
struct Axo {
    at: [f32; 2],
    cos: f32,
    sin: f32,
    size: f32,
    breath: f32,
    gills: [[f32; 3]; 2],
    tail: f32,
}

impl Axo {
    /// A cell's centre in the axolotl's own units: x to its left hand (the
    /// viewer's right), y from its head to its tail.
    fn local(&self, x: f32, y: f32) -> [f32; 2] {
        let (dx, dy) = ((x - self.at[0]) / self.size, (y - self.at[1]) / self.size);
        [dx * self.cos + dy * self.sin, -dx * self.sin + dy * self.cos]
    }

    /// A point of its own units on the grid.
    fn world(&self, q: [f32; 2]) -> [f32; 2] {
        let (x, y) = (q[0] * self.size, q[1] * self.size);
        [self.at[0] + x * self.cos - y * self.sin, self.at[1] + x * self.sin + y * self.cos]
    }
}

#[inline]
fn len(x: f32, y: f32) -> f32 {
    (x * x + y * y).sqrt()
}

/// Roughly the distance to an ellipse, negative inside.
#[inline]
fn ellipse(q: [f32; 2], c: [f32; 2], rx: f32, ry: f32) -> f32 {
    (len((q[0] - c[0]) / rx, (q[1] - c[1]) / ry) - 1.0) * rx.min(ry)
}

/// The distance to the segment `a`–`b`, and how far along it the nearest
/// point is (0–1).
#[inline]
fn segment(q: [f32; 2], a: [f32; 2], b: [f32; 2]) -> (f32, f32) {
    let (bx, by) = (b[0] - a[0], b[1] - a[1]);
    let u = (((q[0] - a[0]) * bx + (q[1] - a[1]) * by) / (bx * bx + by * by).max(1e-6)).clamp(0.0, 1.0);
    (len(q[0] - a[0] - bx * u, q[1] - a[1] - by * u), u)
}

#[inline]
fn smin(a: f32, b: f32, k: f32) -> f32 {
    let h = (0.5 + 0.5 * (b - a) / k).clamp(0.0, 1.0);
    b + (a - b) * h - k * h * (1.0 - h)
}

/// The tail's middle line, from where it leaves the body to its tip.
fn tail_line(a: &Axo) -> [[f32; 2]; 9] {
    std::array::from_fn(|i| {
        let u = i as f32 / 8.0;
        [7.5 * u * u + 4.5 * u * u * a.tail - 1.5 * (u * std::f32::consts::PI).sin(), 24.0 + 25.0 * u]
    })
}

/// The distance to the tail and how far along it, given its half-width at
/// each point.
fn tail(q: [f32; 2], line: &[[f32; 2]; 9], width: impl Fn(f32) -> f32) -> f32 {
    let mut best = f32::MAX;
    for i in 0..8 {
        let (d, u) = segment(q, line[i], line[i + 1]);
        best = best.min(d - width((i as f32 + u) / 8.0));
    }
    best
}

/// The head, body and tail as one shape.
fn trunk(a: &Axo, q: [f32; 2]) -> f32 {
    let head = ellipse(q, [0.0, 0.0], 15.0, 12.0);
    let body = ellipse(q, [0.0, 18.5], 10.5 + 0.35 * a.breath, 12.5);
    smin(head, body, 5.0)
}

/// The tail's half-width along it: a leaf, fullest a third of the way,
/// round at its tip.
fn tail_width(u: f32) -> f32 {
    6.2 + 1.4 * (std::f32::consts::PI * 0.8 * u).sin() - 5.3 * u.powf(1.3)
}

/// The arms, raised by the cheeks, with four fingers each (one side, x ≥ 0).
fn arm(a: &Axo, q: [f32; 2]) -> f32 {
    let lift = 0.7 * a.breath;
    let hand = [15.4, 6.2 - lift];
    let mut d = segment(q, [8.5, 12.5], [14.6, 7.2 - lift]).0 - 2.4;
    d = smin(d, len(q[0] - hand[0], q[1] - hand[1]) - 2.7, 1.0);
    for k in 0..4 {
        let ang = -2.35 + 0.55 * k as f32;
        let f = [hand[0] + 2.8 * ang.cos(), hand[1] + 2.8 * ang.sin()];
        d = smin(d, len(q[0] - f[0], q[1] - f[1]) - 1.15, 0.5);
    }
    d
}

/// The hind legs (one side).
fn leg(q: [f32; 2]) -> f32 {
    let foot = [10.6, 29.6];
    let mut d = ellipse(q, [9.0, 27.6], 3.6, 3.2);
    d = smin(d, len(q[0] - foot[0], q[1] - foot[1]) - 2.4, 1.5);
    for k in 0..3 {
        let ang = 0.0 + 0.65 * k as f32;
        let f = [foot[0] + 2.4 * ang.cos(), foot[1] + 2.4 * ang.sin()];
        d = smin(d, len(q[0] - f[0], q[1] - f[1]) - 1.15, 0.8);
    }
    d
}

/// The three gills of one side: the distance to the nearest, how far from
/// its stalk, its frills' reach there, and how far along it.
fn gills(q: [f32; 2], sway: &[f32; 3]) -> (f32, f32, f32, f32) {
    const BASE: [f32; 3] = [-1.0, -0.5, 0.0];
    const LENGTH: [f32; 3] = [11.5, 13.0, 11.0];
    let mut best = (f32::MAX, 0.0, 0.0, 0.0);
    for g in 0..3 {
        let a = BASE[g];
        let b = [13.6 * a.cos(), 10.8 * a.sin()];
        let dir = a * 1.12 - 0.12 + sway[g];
        let e = [b[0] + LENGTH[g] * dir.cos(), b[1] + LENGTH[g] * dir.sin()];
        let (d, u) = segment(q, b, e);
        if d > 4.0 || d - 4.0 > best.0 {
            continue;
        }
        let core = 1.4 - 0.4 * u;
        let bumps = smooth(-0.6, 1.0, (u * LENGTH[g] / 2.6 * TAU).cos());
        let frill = 2.5 * bumps * smooth(0.05, 0.3, u) * (1.0 - 0.25 * u);
        let sd = d - core - frill;
        if sd < best.0 {
            best = (sd, d, core + frill, u);
        }
    }
    best
}

/// The axolotl's colour at `q` (its own units), and how much of the cell it
/// covers; none off it.
fn axolotl_at(a: &Axo, tones: &Tones, q: [f32; 2], line: &[[f32; 2]; 9]) -> Option<(Rgb, f32)> {
    if ellipse(q, [0.0, 14.0], 33.0, 40.0) > 0.0 {
        return None;
    }
    let ow = 1.05 / a.size;
    let side = if q[0] < 0.0 { 1 } else { 0 };
    let m = [q[0].abs(), q[1]];
    // In front: the arms.
    let d = arm(a, m);
    if d < 0.0 {
        if d > -ow {
            return Some((tones.line, 1.0));
        }
        let lit = smooth(0.0, 2.2, -d);
        return Some((mix(tones.skin_shade, tones.skin, lit), 1.0));
    }
    let d = trunk(a, q);
    if d < 0.0 {
        if d > -ow {
            return Some((tones.line, 1.0));
        }
        // Rounded: a shade along the rim, a light on the head.
        let mut c = mix(tones.skin_shade, tones.skin, smooth(0.0, 3.2, -d - ow));
        let hl = len(q[0] + 5.5, q[1] + 5.5);
        c = mix(c, tones.skin_light, 0.85 * (1.0 - smooth(1.5, 4.5, hl)));
        // The belly, rising as it breathes.
        let grow = 1.0 + 0.07 * a.breath;
        let b = ellipse(q, [0.0, 19.5], 6.6 * grow, 9.0 * grow);
        if b < 0.0 {
            c = mix(tones.belly, tones.belly_light, smooth(0.0, 3.0, -b) * (0.35 + 0.65 * a.breath) * (1.0 - smooth(18.0, 24.0, q[1])));
            let sheen = len(q[0] + 2.4, q[1] - 15.5);
            c = mix(c, tones.skin_light, (0.25 + 0.35 * a.breath) * (1.0 - smooth(0.8, 2.6, sheen)));
        }
        // The cheeks, the closed eyes, the little mouth.
        if ellipse(m, [10.3, 4.6], 2.7, 1.7) < 0.0 {
            c = mix(c, tones.cheek, 0.85);
        }
        let (ex, ey) = (m[0] - 6.8, q[1] - 1.6);
        if (len(ex, ey) - 2.4).abs() < 0.62 && ey < 0.45 {
            return Some((tones.face, 1.0));
        }
        let (mx, my) = (m[0] - 1.35, q[1] - 4.4);
        if (len(mx, my) - 1.35).abs() < 0.6 && my > -0.15 {
            return Some((tones.face, 1.0));
        }
        return Some((c, 1.0));
    }
    // Behind: the legs, the gills, the tail's fin.
    let d = leg(m);
    if d < 0.0 {
        return Some((if d > -ow { tones.line } else { mix(tones.skin_shade, tones.skin, smooth(0.0, 2.0, -d)) }, 1.0));
    }
    let (d, from, reach, u) = gills(m, &a.gills[side]);
    if d < 0.0 {
        let c = if d > -ow * 0.95 {
            tones.gill_dark
        } else if from < 0.75 {
            mix(tones.gill_dark, tones.gill, 0.4)
        } else {
            mix(tones.gill, tones.gill_light, smooth(0.3, 1.0, from / reach) * 0.8 + 0.2 * smooth(0.6, 1.0, u))
        };
        return Some((c, 1.0));
    }
    let d = tail(q, line, tail_width);
    if d < 0.0 {
        let middle = tail(q, line, |u| tail_width(u) * 0.42);
        let c = if d > -ow {
            tones.line
        } else if middle < 0.0 {
            mix(tones.skin_shade, tones.skin, smooth(0.0, 1.5, -middle))
        } else {
            mix(tones.skin_light, tones.gill_light, 0.3)
        };
        return Some((c, 1.0));
    }
    None
}

/// A rough outline of the axolotl, for its shadow: negative inside.
fn axolotl_shape(q: [f32; 2], line: &[[f32; 2]; 9]) -> f32 {
    let far = ellipse(q, [0.0, 14.0], 36.0, 44.0);
    if far > 0.0 {
        return far + 20.0;
    }
    let head = ellipse(q, [0.0, -1.0], 19.0, 13.5);
    let t = tail(q, line, |u| tail_width(u) + 0.5);
    smin(smin(head, ellipse(q, [0.0, 19.0], 12.0, 14.0), 5.0), t, 3.0)
}

/// The cells the axolotl may cover, for its pose: x and y ranges.
fn axolotl_box(a: &Axo, grow: f32, cols: usize, rows: usize) -> (std::ops::Range<i32>, std::ops::Range<i32>) {
    let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
    for q in [[-32.0, -24.0], [32.0, -24.0], [-32.0, 64.0], [32.0, 64.0]] {
        let p = a.world(q);
        for k in 0..2 {
            lo[k] = lo[k].min(p[k] - grow);
            hi[k] = hi[k].max(p[k] + grow);
        }
    }
    let cx = (lo[0].floor().max(0.0) as i32)..(hi[0].ceil().min(cols as f32) as i32);
    let cy = (lo[1].floor().max(0.0) as i32)..(hi[1].ceil().min(rows as f32) as i32);
    (cx, cy)
}

// --------------------------------------------------------------- scene --

/// A trail of bubbles rising: where it starts, its way (cells), how many
/// bubbles at once, how many pass a loop.
struct Trail {
    at: [f32; 2],
    way: [f32; 2],
    count: usize,
    rate: f32,
    phase: f32,
}

/// A strand of seaweed from the edge: its root, its heading, its length.
struct Weed {
    at: [f32; 2],
    heading: f32,
    length: f32,
    phase: f32,
    seed: u32,
}

/// A tiny fish, on its closed way round: where it is at the loop's start
/// (0–1), its length in cells, its colour, its tail's beats a loop.
struct Minnow {
    path: Path,
    start: f32,
    length: f32,
    colour: usize,
    beats: f32,
}

impl Minnow {
    /// Into cells: a body fullest behind the head, a forked tail beating.
    fn draw(&self, t: f32, sink: &mut Sink, colours: &[Rgb; 3]) {
        let head = (self.start + t / LOOP as f32) * self.path.length;
        let beat = TAU * self.beats * t / LOOP as f32;
        let n = 8;
        let mut last = self.path.at(head);
        for j in 0..=n {
            let u = j as f32 / n as f32;
            let d = head - u * self.length;
            let (p, q) = (self.path.at(d + 0.5), self.path.at(d - 0.5));
            let (tx, ty) = (p[0] - q[0], p[1] - q[1]);
            let tl = len(tx, ty).max(1e-4);
            let wag = 0.9 * u * u * (beat - u * 3.0).sin();
            let c = self.path.at(d);
            let at = [c[0] - ty / tl * wag, c[1] + tx / tl * wag];
            let r = if u < 0.3 { 0.8 + 0.6 * (u / 0.3).sqrt() } else { 1.4 * (1.0 - (u - 0.3) / 0.7).max(0.0) + 0.3 };
            let col = if u < 0.15 { scale(colours[self.colour], 1.12) } else if u > 0.75 { scale(colours[self.colour], 0.82) } else { colours[self.colour] };
            disc(at, [0.0; 2], r, &mut |x, y, _, _| sink(x, y, col, 0.95));
            last = at;
        }
        // The tail's two lobes.
        let back = self.path.at(head - self.length - 1.0);
        let (bx, by) = (last[0] - back[0], last[1] - back[1]);
        let bl = len(bx, by).max(1e-4);
        let (nx, ny) = (-by / bl, bx / bl);
        let spread = 1.3 + 0.4 * beat.sin();
        for s in [-1.0f32, 1.0] {
            let tip = [last[0] - bx / bl * 1.4 + nx * spread * s, last[1] - by / bl * 1.4 + ny * spread * s];
            sink(tip[0].floor() as i32, tip[1].floor() as i32, scale(colours[self.colour], 0.8), 0.9);
        }
    }
}

struct Mote {
    at: [f32; 2],
    reach: [f32; 2],
    turns: [f32; 2],
    phase: [f32; 3],
    blinks: f32,
}

/// Everything that depends only on the grid's size.
struct Scene {
    cols: usize,
    rows: usize,
    /// The water with the corals on its bed, per cell, without the light;
    /// and how much of a cell is coral.
    base: Vec<Rgb>,
    coral: Vec<f32>,
    /// How strongly the caustics show, from patch to patch.
    glow: Vec<f32>,
    grain: Vec<f32>,
    /// Where the axolotl's head floats and its size.
    home: [f32; 2],
    size: f32,
    fish: Vec<Minnow>,
    pads: Vec<Pad>,
    weeds: Vec<Weed>,
    trails: Vec<Trail>,
    motes: Vec<Mote>,
}

/// The caustics' cells, in cells.
const WEB: f32 = 13.0;

impl Scene {
    fn new(cols: usize, rows: usize, tones: &Tones) -> Self {
        let (w, h) = (cols as f32, rows as f32);
        let at = |fx: f32, fy: f32| [fx * w, fy * h];
        let sz = (w.min(h * 1.6) / 220.0).clamp(0.6, 1.3);
        let n = cols * rows;

        // The water: a little deeper in the middle.
        let mut base = vec![[0.0; 3]; n];
        let mut grain = vec![0.0; n];
        let mut glow = vec![0.0; n];
        for y in 0..rows {
            for x in 0..cols {
                let (fx, fy) = (x as f32 / w, y as f32 / h);
                let middle = 1.0 - (((fx - 0.5) / 0.6).powi(2) + ((fy - 0.45) / 0.7).powi(2)).sqrt().min(1.0);
                let depth = (0.3 + 0.5 * middle + 0.2 * fbm(x as f32 / 30.0, y as f32 / 30.0, 7)).clamp(0.0, 1.0);
                base[y * cols + x] = mix(tones.shallow, tones.deep, depth);
                grain[y * cols + x] = hash(x as i32, y as i32, 41);
                glow[y * cols + x] = 0.55 + 0.45 * smooth(-0.5, 0.6, fbm(x as f32 / 45.0, y as f32 / 45.0, 9));
            }
        }

        // The corals, in clusters along the sides and in the corners, on
        // the bed: ruffled rosettes, branches and grapes.
        let mut coral = vec![0.0f32; n];
        let mut put = |x: i32, y: i32, c: Rgb, a: f32| {
            if x >= 0 && y >= 0 && (x as usize) < cols && (y as usize) < rows {
                let i = y as usize * cols + x as usize;
                base[i] = mix(base[i], c, a);
                coral[i] = coral[i].max(a);
            }
        };
        let clusters: [([f32; 2], f32); 11] = [
            (at(0.02, 0.07), 1.1),
            (at(0.22, -0.01), 0.75),
            (at(0.05, 0.40), 0.9),
            (at(0.02, 0.66), 0.75),
            (at(0.06, 0.94), 1.15),
            (at(0.21, 1.02), 0.8),
            (at(0.98, 0.10), 1.0),
            (at(0.79, -0.01), 0.7),
            (at(0.96, 0.46), 0.95),
            (at(0.94, 0.93), 1.15),
            (at(0.80, 1.02), 0.75),
        ];
        for (k, &(c, scale_k)) in clusters.iter().enumerate() {
            let k = k as i32;
            let r = 14.0 * sz * scale_k;
            // Grapes and branches first, under the rosettes.
            for b in 0..3 {
                let a = hash01(k, b, 501) * TAU;
                let root = [c[0] + a.cos() * r * 0.9, c[1] + a.sin() * r * 0.9];
                let pal = tones.corals[(hash01(k, b + 10, 501) * 4.0) as usize % 4];
                if b == 0 {
                    branch(root, a, 9.0 * sz * scale_k, 1.3 * sz.max(0.8), 3, (k * 10 + b) as u32, &pal, &mut put);
                } else {
                    for g in 0..4 {
                        let ga = hash01(k, b * 20 + g, 502) * TAU;
                        let gd = hash01(k, b * 20 + g, 503) * 3.5 * sz;
                        let gr = (1.4 + 0.9 * hash01(k, b * 20 + g, 504)) * sz.max(0.8);
                        grape([root[0] + ga.cos() * gd, root[1] + ga.sin() * gd], gr, &pal, &mut put);
                    }
                }
            }
            for s in 0..2 {
                let (a, d) = (hash01(k, s, 505) * TAU, if s == 0 { 0.0 } else { r * (0.55 + 0.3 * hash01(k, s, 506)) });
                let rr = r * if s == 0 { 0.7 } else { 0.38 + 0.15 * hash01(k, s, 507) };
                let pal = tones.corals[((k + s * 2) % 4) as usize];
                rosette([c[0] + a.cos() * d, c[1] + a.sin() * d], rr, hash01(k, s, 508) * TAU, &pal, &mut put);
            }
        }

        // Seaweed from the left and right edges.
        let mut weeds = Vec::new();
        for i in 0..12 {
            let left = i % 2 == 0;
            let fy = 0.16 + 0.68 * hash01(i, 0, 601);
            weeds.push(Weed {
                at: [if left { -1.0 } else { w + 1.0 }, fy * h],
                heading: if left { 0.25 * hash(i, 1, 601) } else { std::f32::consts::PI + 0.25 * hash(i, 1, 601) },
                length: (14.0 + 14.0 * hash01(i, 2, 601)) * sz,
                phase: hash01(i, 3, 601) * TAU,
                seed: i as u32,
            });
        }

        let size = (w.min(h * 1.6) / 205.0).clamp(0.85, 1.4);
        let home = at(0.5, 0.29);

        // Two shoals of tiny fish crossing, three to a shoal, and one alone.
        let mut fish = Vec::new();
        let shoals: [(Vec<[f32; 2]>, usize, f32); 3] = [
            (vec![at(0.08, 0.30), at(0.32, 0.16), at(0.62, 0.10), at(0.90, 0.24), at(0.72, 0.36), at(0.40, 0.40)], 0, 0.0),
            (vec![at(0.93, 0.50), at(0.84, 0.62), at(0.88, 0.84), at(0.96, 0.95), at(0.98, 0.70)], 1, 0.4),
            (vec![at(0.18, 0.54), at(0.30, 0.42), at(0.80, 0.46), at(0.68, 0.56)], 2, 0.7),
        ];
        for (s, (keys, colour, start)) in shoals.into_iter().enumerate() {
            let count = if s == 2 { 1 } else { 3 };
            for k in 0..count {
                let off = [[0.0, 0.0], [3.5, 2.5], [-3.0, 3.5]][k];
                let path = Path::new(&keys.iter().map(|q| [q[0] + off[0] * sz, q[1] + off[1] * sz]).collect::<Vec<_>>());
                let lag = 7.0 * sz * k as f32 / path.length;
                fish.push(Minnow { path, start: start - lag, length: (6.5 - 0.5 * k as f32) * sz.max(0.85), colour, beats: 40.0 + 6.0 * k as f32 });
            }
        }

        let pad = |fx: f32, fy: f32, r: f32, seed: i32| Pad { at: at(fx, fy), radius: r * sz, turn: hash(seed, 0, 61) * TAU, phase: hash01(seed, 1, 61) * TAU };
        let pads = vec![pad(0.14, 0.20, 6.0, 1), pad(0.18, 0.31, 3.8, 2), pad(0.12, 0.74, 5.0, 3), pad(0.88, 0.25, 5.4, 4), pad(0.85, 0.72, 6.2, 5), pad(0.90, 0.80, 3.4, 6)];

        let trails = [(0.08, 0.20), (0.11, 0.55), (0.16, 0.86), (0.92, 0.32), (0.89, 0.62), (0.86, 0.90)]
            .iter()
            .enumerate()
            .map(|(i, &(fx, fy))| {
                let i = i as i32;
                let inward = if fx < 0.5 { 1.0 } else { -1.0 };
                Trail { at: at(fx, fy), way: [inward * (6.0 + 6.0 * hash01(i, 0, 701)) * sz, -(14.0 + 10.0 * hash01(i, 1, 701)) * sz], count: 6, rate: 3.0 + (hash01(i, 2, 701) * 3.0).floor(), phase: hash01(i, 3, 701) }
            })
            .collect();

        let motes = (0..26)
            .map(|i| {
                let fx = if i % 4 == 0 { 0.3 + 0.4 * hash01(i, 0, 91) } else if i % 2 == 0 { 0.02 + 0.24 * hash01(i, 0, 91) } else { 0.74 + 0.24 * hash01(i, 0, 91) };
                Mote {
                    at: at(fx, 0.04 + 0.92 * hash01(i, 1, 91)),
                    reach: [3.0 + 7.0 * hash01(i, 2, 91), 2.0 + 5.0 * hash01(i, 3, 91)],
                    turns: [1.0 + (hash01(i, 4, 91) * 2.0).floor(), 1.0 + (hash01(i, 5, 91) * 2.0).floor()],
                    phase: [hash01(i, 6, 91) * TAU, hash01(i, 7, 91) * TAU, hash01(i, 8, 91) * TAU],
                    blinks: 2.0 + (hash01(i, 9, 91) * 4.0).floor(),
                }
            })
            .collect();

        Self { cols, rows, base, coral, glow, grain, home, size, fish, pads, weeds, trails, motes }
    }
}

/// A frilly coral seen from above: a round, gently scalloped body with a
/// clear rim, one fold inside it, lit at its top left.
fn rosette(c: [f32; 2], r: f32, turn: f32, pal: &[Rgb; 3], put: &mut Sink) {
    disc(c, [0.0; 2], r * 1.12, &mut |x, y, dx, dy| {
        let a = dy.atan2(dx) + turn;
        let d = len(dx, dy);
        let edge = r * (1.0 + 0.09 * (6.0 * a).sin());
        if d > edge {
            return;
        }
        let col = if d > edge - 1.0 || (d - edge * 0.5).abs() < 0.5 || d < 1.0 {
            pal[0]
        } else if len(dx + 0.3 * edge, dy + 0.3 * edge) < 0.32 * edge {
            pal[2]
        } else {
            pal[1]
        };
        put(x, y, col, 1.0);
    });
}

/// A branching coral: tubes forking from its root, their tips lighter.
#[allow(clippy::too_many_arguments)]
fn branch(at: [f32; 2], heading: f32, length: f32, width: f32, depth: u32, seed: u32, pal: &[Rgb; 3], put: &mut Sink) {
    let end = [at[0] + heading.cos() * length, at[1] + heading.sin() * length];
    let steps = (length * 2.0) as usize + 1;
    for s in 0..=steps {
        let u = s as f32 / steps as f32;
        let p = [at[0] + (end[0] - at[0]) * u, at[1] + (end[1] - at[1]) * u];
        disc(p, [0.0; 2], width, &mut |x, y, dx, dy| {
            let col = if len(dx, dy) > width - 0.7 { pal[0] } else { pal[1] };
            put(x, y, col, 1.0);
        });
    }
    if depth == 0 {
        disc(end, [0.0; 2], width + 0.5, &mut |x, y, dx, dy| put(x, y, if dx + dy < 0.0 { pal[2] } else { pal[1] }, 1.0));
        return;
    }
    for k in 0..2 {
        let turn = heading + if k == 0 { -0.55 } else { 0.5 } + 0.25 * hash(seed as i32, k, 521);
        branch(end, turn, length * 0.68, (width * 0.85).max(0.8), depth - 1, seed * 3 + k as u32 + 1, pal, put);
    }
}

/// A round polyp, lit at its top left.
fn grape(c: [f32; 2], r: f32, pal: &[Rgb; 3], put: &mut Sink) {
    disc(c, [0.0; 2], r, &mut |x, y, dx, dy| {
        let d = len(dx, dy);
        let col = if d > r - 0.6 { pal[0] } else if dx + dy < -0.4 * r { pal[2] } else { pal[1] };
        put(x, y, col, 1.0);
    });
}

// --------------------------------------------------------------- frame --

/// What the axolotl's pond draws with: its scene, kept while the grid's
/// size and theme hold, and its buffers.
#[derive(Default)]
pub struct Pool {
    scene: Option<(bool, Scene)>,
    rgb: Vec<Rgb>,
    shadow: Vec<f32>,
    fish: Vec<[f32; 4]>,
    web: Vec<[f32; 2]>,
}

impl Pool {
    /// One frame, `cols` × `rows` cells, `t` seconds in (any: the loop
    /// repeats), for the theme of `pal` on the page's colour `page`.
    pub fn frame(&mut self, pal: &Palette, page: Color32, cols: usize, rows: usize, t: f64) -> egui::ColorImage {
        let (cols, rows) = (cols.max(1), rows.max(1));
        let tones = Tones::of(pal.dark);
        if self.scene.as_ref().is_none_or(|(dark, s)| s.cols != cols || s.rows != rows || *dark != pal.dark) {
            self.scene = Some((pal.dark, Scene::new(cols, rows, &tones)));
        }
        let Some((_, scene)) = self.scene.as_ref() else { unreachable!() };
        let n = cols * rows;
        let t = t.rem_euclid(LOOP) as f32;
        let p = t / LOOP as f32;

        // The axolotl now: five breaths a loop, a slow drift and turn.
        let axo = {
            let turn = -0.1 + 0.07 * (TAU * p + 0.6).sin();
            let drift = [2.6 * (TAU * p).sin(), 1.6 * (TAU * 2.0 * p + 1.0).sin()];
            let sway = |side: f32| std::array::from_fn(|g| 0.13 * (TAU * 4.0 * p + g as f32 * 0.9 + side * 1.7).sin());
            Axo {
                at: [scene.home[0] + drift[0], scene.home[1] + drift[1]],
                cos: turn.cos(),
                sin: turn.sin(),
                size: scene.size,
                breath: 0.5 - 0.5 * (TAU * 5.0 * p).cos(),
                gills: [sway(0.0), sway(1.0)],
                tail: 0.6 * (TAU * 2.0 * p).sin(),
            }
        };
        let line = tail_line(&axo);

        // Shadows on the bed: the axolotl's, soft, and the pads'.
        self.shadow.clear();
        self.shadow.resize(n, 1.0);
        {
            let soft = axo.size.recip();
            let off = [3.0, 4.5];
            let (xs, ys) = axolotl_box(&axo, 6.0, cols, rows);
            for y in ys {
                for x in xs.clone() {
                    let q = axo.local(x as f32 + 0.5 - off[0], y as f32 + 0.5 - off[1]);
                    let d = axolotl_shape(q, &line);
                    let s = 1.0 - smooth(-2.0 * soft, 3.0 * soft + 1.0, d);
                    if s > 0.0 {
                        let i = y as usize * cols + x as usize;
                        self.shadow[i] = self.shadow[i].min(1.0 - 0.24 * s);
                    }
                }
            }
            let shadow = &mut self.shadow;
            for pad in &scene.pads {
                pond::draw_pad(pad, &tones.pond, t, [1.4, 1.8], true, &mut |x, y, _, a| {
                    if x >= 0 && y >= 0 && (x as usize) < cols && (y as usize) < rows {
                        let i = y as usize * cols + x as usize;
                        shadow[i] = shadow[i].min(1.0 - 0.3 * a);
                    }
                });
            }
        }

        // The bed: the water and corals, the seaweed swaying over them.
        self.rgb.clear();
        self.rgb.extend_from_slice(&scene.base);
        {
            let rgb = &mut self.rgb;
            for wd in &scene.weeds {
                let steps = (wd.length * 2.0) as usize;
                let mut pos = wd.at;
                for s in 0..steps {
                    let u = s as f32 / steps as f32;
                    let a = wd.heading + 0.5 * u * (TAU * 2.0 * p + wd.phase - u * 3.0).sin();
                    pos = [pos[0] + a.cos() * 0.5, pos[1] + a.sin() * 0.5];
                    let r = 1.3 * (1.0 - 0.6 * u) + 0.5 * (u * 9.0 + wd.seed as f32).sin().max(0.0);
                    disc(pos, [0.0; 2], r, &mut |x, y, _, _| {
                        if x >= 0 && y >= 0 && (x as usize) < cols && (y as usize) < rows {
                            let i = y as usize * cols + x as usize;
                            rgb[i] = mix(rgb[i], tones.weed[((u * 6.0) as usize + wd.seed as usize) % 2], 0.9);
                        }
                    });
                }
            }
        }

        // The fish, under the water.
        self.fish.clear();
        self.fish.resize(n, [0.0; 4]);
        {
            let murk = mix(tones.deep, tones.shallow, 0.5);
            let fish = &mut self.fish;
            for k in &scene.fish {
                k.draw(t, &mut |x, y, c, a| {
                    if x >= 0 && y >= 0 && (x as usize) < cols && (y as usize) < rows {
                        let i = y as usize * cols + x as usize;
                        let c = mix(c, murk, 0.2);
                        let a = a * 0.9;
                        let f = &mut fish[i];
                        for ch in 0..3 {
                            f[ch] = f[ch] * (1.0 - a) + c[ch] * a;
                        }
                        f[3] = a + f[3] * (1.0 - a);
                    }
                }, &tones.fish);
            }
        }

        // The caustics' points: each turns round its place a whole number
        // of times a loop.
        let (gw, gh) = (cols as i32 / WEB as i32 + 4, rows as i32 / WEB as i32 + 4);
        self.web.clear();
        for j in -1..gh - 1 {
            for i in -1..gw - 1 {
                let turns = 1.0 + (hash01(i, j, 801) * 2.0).floor();
                let a = TAU * turns * p * if hash(i, j, 802) > 0.0 { 1.0 } else { -1.0 } + hash01(i, j, 803) * TAU;
                let r = 0.12 + 0.1 * hash01(i, j, 804);
                self.web.push([(i as f32 + 0.5 + 0.32 * hash(i, j, 805) + r * a.cos()) * WEB, (j as f32 + 0.5 + 0.32 * hash(i, j, 806) + r * a.sin()) * WEB]);
            }
        }

        // The rings spreading from the axolotl.
        let middle = axo.world([0.0, 14.0]);
        let rings: Vec<(f32, f32)> = (0..4)
            .filter_map(|k| {
                let dt = (t - k as f32 * LOOP as f32 / 4.0).rem_euclid(LOOP as f32);
                let life = 10.0;
                (dt < life).then(|| ((26.0 + 6.0 * dt) * axo.size, 0.55 * (1.0 - dt / life).powi(2) * smooth(0.0, 0.8, dt)))
            })
            .collect();

        // The light in the water.
        let (web, shadow, fish) = (&self.web, &self.shadow, &self.fish);
        let warp_x: Vec<f32> = (0..rows).map(|y| 1.8 * (y as f32 * 0.2 + TAU * 2.0 * p).sin()).collect();
        let warp_y: Vec<f32> = (0..cols).map(|x| 1.8 * (x as f32 * 0.17 - TAU * 3.0 * p + 1.0).sin()).collect();
        self.rgb.chunks_mut(cols).enumerate().for_each(|(y, row)| {
            for (x, out) in row.iter_mut().enumerate() {
                let i = y * cols + x;
                let (fx, fy) = (x as f32 + 0.5 + warp_x[y], y as f32 + 0.5 + warp_y[x]);
                let (gi, gj) = ((fx / WEB).floor() as i32 + 1, (fy / WEB).floor() as i32 + 1);
                let (mut f1, mut f2) = (f32::MAX, f32::MAX);
                for j in (gj - 1).max(0)..=(gj + 1).min(gh - 1) {
                    for i in (gi - 1).max(0)..=(gi + 1).min(gw - 1) {
                        let q = web[(j * gw + i) as usize];
                        let d = (fx - q[0]).powi(2) + (fy - q[1]).powi(2);
                        if d < f1 {
                            f2 = f1;
                            f1 = d;
                        } else if d < f2 {
                            f2 = d;
                        }
                    }
                }
                // Where the nearest two points are near alike, an edge of a
                // cell; rounded, as the ratio's lines are arcs.
                let ratio = (f1 / f2.max(1e-6)).sqrt();
                let mut caustic = (0.35 * smooth(0.5, 0.88, ratio) + 0.65 * smooth(0.76, 0.99, ratio)) * scene.glow[i] * (1.0 - 0.5 * scene.coral[i]);
                let (dx, dy) = (x as f32 + 0.5 - middle[0], y as f32 + 0.5 - middle[1]);
                let dist = len(dx, dy);
                let mut ring = 0.0;
                for &(r, s) in &rings {
                    let e = (dist - r) / 1.0;
                    if e.abs() < 3.0 {
                        ring += s * (-e * e).exp();
                    }
                }
                caustic += ring * 0.4;
                let mut c = *out;
                let f = fish[i];
                if f[3] > 0.0 {
                    c = mix(c, [f[0], f[1], f[2]], f[3]);
                }
                c = add(c, tones.caustic, caustic * tones.caustic_gain);
                c = scale(c, shadow[i]);
                c = add(c, tones.ring, ring * 0.5);
                *out = c;
            }
        });

        // On the water: the pads, the axolotl, the bubbles, the motes.
        {
            let rgb = &mut self.rgb;
            let mut put = |x: i32, y: i32, c: Rgb, a: f32| {
                if x >= 0 && y >= 0 && (x as usize) < cols && (y as usize) < rows {
                    let i = y as usize * cols + x as usize;
                    rgb[i] = mix(rgb[i], c, a);
                }
            };
            for pad in &scene.pads {
                pond::draw_pad(pad, &tones.pond, t, [0.0; 2], false, &mut put);
            }
            let (xs, ys) = axolotl_box(&axo, 1.0, cols, rows);
            for y in ys {
                for x in xs.clone() {
                    let q = axo.local(x as f32 + 0.5, y as f32 + 0.5);
                    if let Some((c, a)) = axolotl_at(&axo, &tones, q, &line) {
                        put(x, y, c, a);
                    }
                }
            }
            for tr in &scene.trails {
                for k in 0..tr.count {
                    let s = (k as f32 + (tr.rate * p + tr.phase).fract()) / tr.count as f32;
                    let fade = smooth(0.0, 0.12, s) * (1.0 - smooth(0.8, 1.0, s));
                    let wob = 1.2 * (s * 7.0 + tr.phase * TAU).sin();
                    let wl = len(tr.way[0], tr.way[1]).max(1e-3);
                    let at = [tr.at[0] + tr.way[0] * s - tr.way[1] / wl * wob, tr.at[1] + tr.way[1] * s + tr.way[0] / wl * wob];
                    let (x, y) = (at[0].floor() as i32, at[1].floor() as i32);
                    let a = 0.75 * fade;
                    if s < 0.45 {
                        put(x, y, tones.bubble, a * 0.8);
                    } else {
                        put(x, y, tones.bubble, a);
                        put(x + 1, y, tones.bubble, a * 0.5);
                        put(x, y + 1, tones.bubble, a * 0.5);
                        put(x + 1, y + 1, tones.bubble, a * 0.25);
                    }
                }
            }
            if tones.night {
                for (k, m) in scene.motes.iter().enumerate() {
                    let at = [m.at[0] + m.reach[0] * (TAU * m.turns[0] * p + m.phase[0]).sin(), m.at[1] + m.reach[1] * (TAU * m.turns[1] * p + m.phase[1]).sin()];
                    let b = (0.5 + 0.5 * (TAU * m.blinks * p + m.phase[2]).sin()).powi(3);
                    if b <= 0.02 {
                        continue;
                    }
                    let glow = tones.motes[k % 2];
                    let (x, y) = (at[0].floor() as i32, at[1].floor() as i32);
                    for dy in -2..=2i32 {
                        for dx in -2..=2i32 {
                            let d2 = (dx * dx + dy * dy) as f32;
                            let a = if d2 == 0.0 { b * 1.2 } else { b * 0.55 * (-d2 * 0.5).exp() };
                            if a > 0.02 && x + dx >= 0 && y + dy >= 0 && ((x + dx) as usize) < cols && ((y + dy) as usize) < rows {
                                let i = (y + dy) as usize * cols + (x + dx) as usize;
                                rgb[i] = add(rgb[i], glow, a);
                            }
                        }
                    }
                }
            }
        }

        // The last pass: the cells' own small differences, greys in high
        // contrast.
        let page_rgb = crate::backdrop::rgb_f(page);
        let mut pixels = vec![Color32::BLACK; n];
        for (i, out) in pixels.iter_mut().enumerate() {
            let mut c = scale(self.rgb[i], 1.0 + 0.04 * scene.grain[i] * (1.0 - scene.coral[i]));
            if pal.high {
                let l = crate::backdrop::luminance([c[0].clamp(0.0, 1.0), c[1].clamp(0.0, 1.0), c[2].clamp(0.0, 1.0)]).powf(1.0 / 2.2);
                c = mix(page_rgb, [l; 3], 0.45);
            }
            *out = Color32::from_rgb(to_u8(c[0]), to_u8(c[1]), to_u8(c[2]));
        }
        egui::ColorImage::new([cols, rows], pixels)
    }
}

// --------------------------------------------------------- on the page --

/// The axolotl's pond as the home screen keeps it: the frames' texture and
/// the bevel laid over every cell.
#[derive(Default)]
pub struct View {
    pool: Pool,
    texture: Option<egui::TextureHandle>,
    key: Option<(usize, usize, bool, bool, i64)>,
    bevel: Option<((usize, bool), egui::TextureHandle)>,
}

/// The axolotl's pond behind `rect`, at frame `frame` (of [`FPS`]); drawn
/// again only when the frame or what it is drawn for changes.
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
        let image = view.pool.frame(&pal, page, cols, rows, frame as f64 / FPS);
        match &mut view.texture {
            Some(t) => t.set(image, egui::TextureOptions::NEAREST),
            None => view.texture = Some(ui.ctx().load_texture("home axolotl", image, egui::TextureOptions::NEAREST)),
        }
        view.key = Some(key);
    }
    let bevel_key = (pitch, pal.dark);
    if view.bevel.as_ref().is_none_or(|(k, _)| *k != bevel_key) {
        view.bevel = Some((bevel_key, ui.ctx().load_texture("home axolotl bevel", pond::bevel(pitch, pal.dark), egui::TextureOptions::NEAREST_REPEAT)));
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

    #[test]
    fn the_loop_closes() {
        let mut pool = Pool::default();
        let page = Color32::from_rgb(248, 248, 249);
        let a = pool.frame(&pal(false), page, 160, 100, 0.0);
        let b = pool.frame(&pal(false), page, 160, 100, LOOP);
        let diff: u32 = a.pixels.iter().zip(&b.pixels).map(|(p, q)| (p.r() as i32 - q.r() as i32).unsigned_abs() + (p.g() as i32 - q.g() as i32).unsigned_abs()).sum();
        assert!(diff < 160 * 100 / 4, "the loop's end differs from its start by {diff}");
    }

    #[test]
    fn it_moves_and_is_the_same_twice() {
        let mut pool = Pool::default();
        let page = Color32::from_rgb(8, 8, 9);
        let a = pool.frame(&pal(true), page, 160, 100, 3.0);
        let b = pool.frame(&pal(true), page, 160, 100, 3.0);
        let c = pool.frame(&pal(true), page, 160, 100, 3.5);
        assert_eq!(a.pixels, b.pixels);
        assert_ne!(a.pixels, c.pixels);
    }

    /// The frame's time on the processor at the size of a large window,
    /// beside the pond's (MASSIF_PERF=1 prints both).
    #[test]
    fn a_frame_costs_no_more_than_the_ponds() {
        let page = Color32::from_rgb(248, 248, 249);
        let (cols, rows) = (1400 / 6, 1000 / 6);
        let runs = 30;
        let mut pool = Pool::default();
        pool.frame(&pal(false), page, cols, rows, 0.0);
        let start = std::time::Instant::now();
        for i in 0..runs {
            pool.frame(&pal(false), page, cols, rows, i as f64 / FPS);
        }
        let axolotl = start.elapsed().as_secs_f64() * 1000.0 / runs as f64;
        let mut koi = pond::Pond::default();
        koi.frame(&pal(false), page, cols, rows, 0.0);
        let start = std::time::Instant::now();
        for i in 0..runs {
            koi.frame(&pal(false), page, cols, rows, i as f64 / FPS);
        }
        let pond = start.elapsed().as_secs_f64() * 1000.0 / runs as f64;
        if std::env::var_os("MASSIF_PERF").is_some() {
            eprintln!("axolotl: {cols} × {rows} cells, {axolotl:.2} ms a frame; pond {pond:.2} ms");
        }
    }
}
