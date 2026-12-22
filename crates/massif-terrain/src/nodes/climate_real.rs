//! Climate worked out as the weather makes it: the second versions of
//! Wind, Temperature, Humidity and Biomes.
//!
//! Wind is bent and sped up by the relief: it goes round hills, runs fast
//! along valleys that lie with it, speeds up over ridges and drops in their
//! lee. Temperature falls 6.5 °C a kilometre, is warmer on slopes facing
//! the sun and over hot ground. Humidity is the moisture the wind carries
//! from the sea and the lakes, rained out where the air climbs, missing
//! behind mountains, and found again along rivers. Biomes reads the two on
//! Whittaker's diagram.
//!
//! The simulations work on a grid of their own, as fine as their scales
//! in blocks ask for and no finer, so the same terrain gives the same
//! climate whatever resolution it is computed at.

use super::{B, TABLE, coast_biome, to_celsius, to_mask};
use crate::kernel::{Ctx, Footprint, Grid};
use crate::noise::Fbm;
use crate::params::Params;
use crate::registry::{Family, Kernel, NodeSpec, ParamSpec, PortKind, PortSpec, Section, Unit};
use crate::space::Space;
use rayon::prelude::*;

/// The speed a Speed mask of 1 stands for, in km/h.
pub const FASTEST: f32 = 150.0;

/// Millimetres of rain a year a humidity of 1 stands for, on Whittaker's
/// diagram.
pub const WETTEST: f32 = 3000.0;

// ------------------------------------------------------------- the grid --

/// Samples a side of a simulation's own grid: cells of `finest` blocks or
/// more over a terrain of `size`, at most `most`, and never finer than the
/// input's `n`.
fn work_side(size: f64, n: usize, finest: f64, most: usize) -> usize {
    ((size / finest.max(0.5)).ceil() as usize).clamp(16, most).min(n).max(1)
}

/// `src` (`n` a side) averaged down to `m` a side.
fn shrink(src: &[f32], n: usize, m: usize) -> Vec<f32> {
    if m == n {
        return src.to_vec();
    }
    let span = |j: usize| (j * n / m, ((j + 1) * n / m).max(j * n / m + 1).min(n));
    (0..m * m)
        .into_par_iter()
        .map(|k| {
            let ((x0, x1), (z0, z1)) = (span(k % m), span(k / m));
            let mut sum = 0.0f64;
            for z in z0..z1 {
                sum += src[z * n + x0..z * n + x1].iter().map(|v| *v as f64).sum::<f64>();
            }
            (sum / ((x1 - x0) * (z1 - z0)) as f64) as f32
        })
        .collect()
}

/// `src` (`m` a side) at fractional cell `(x, z)`, edges clamped.
#[inline]
fn sample(src: &[f32], m: usize, x: f32, z: f32) -> f32 {
    let top = (m - 1) as f32;
    let (x, z) = (x.clamp(0.0, top), z.clamp(0.0, top));
    let (i0, j0) = (x.floor() as usize, z.floor() as usize);
    let (i1, j1) = ((i0 + 1).min(m - 1), (j0 + 1).min(m - 1));
    let (tx, tz) = (x - i0 as f32, z - j0 as f32);
    let a = src[j0 * m + i0] + (src[j0 * m + i1] - src[j0 * m + i0]) * tx;
    let b = src[j1 * m + i0] + (src[j1 * m + i1] - src[j1 * m + i0]) * tx;
    a + (b - a) * tz
}

/// `src` (`m` a side) brought smoothly to `n` a side.
fn grow(src: &[f32], m: usize, n: usize) -> Vec<f32> {
    if m == n {
        return src.to_vec();
    }
    let f = m as f32 / n as f32;
    (0..n * n).into_par_iter().map(|k| sample(src, m, ((k % n) as f32 + 0.5) * f - 0.5, ((k / n) as f32 + 0.5) * f - 0.5)).collect()
}

/// `src` (`m` a side) blurred with a Gaussian of deviation `s` cells,
/// edges clamped.
fn blur(src: &[f32], m: usize, s: f32) -> Vec<f32> {
    if s < 0.3 {
        return src.to_vec();
    }
    let w = crate::filters::gaussian(s as f64);
    let r = (w.len() / 2) as i32;
    let at = |i: i32| i.clamp(0, m as i32 - 1) as usize;
    let rows: Vec<f32> = (0..m * m).into_par_iter().map(|k| (-r..=r).zip(&w).map(|(t, wt)| wt * src[(k / m) * m + at((k % m) as i32 + t)]).sum()).collect();
    (0..m * m).into_par_iter().map(|k| (-r..=r).zip(&w).map(|(t, wt)| wt * rows[at((k / m) as i32 + t) * m + k % m]).sum()).collect()
}

#[inline]
fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Cell `(i, j)` moved by `(di, dj)`, edges clamped.
#[inline]
fn at(v: &[f32], m: usize, i: usize, j: usize, di: i32, dj: i32) -> f32 {
    let x = (i as i32 + di).clamp(0, m as i32 - 1) as usize;
    let z = (j as i32 + dj).clamp(0, m as i32 - 1) as usize;
    v[z * m + x]
}

// ------------------------------------------------------------------ wind --

pub static WIND_2: NodeSpec = NodeSpec {
    id: "climate.wind",
    version: 2,
    label: "Wind",
    family: Family::Climate,
    summary: "The prevailing wind as the relief shapes it: round hills, fast along valleys that lie with it and over ridges, calm in their lee.",
    help: "Direction is where the wind blows to (0 east, 90 south): the westerlies of Europe blow to the east; Speed is how fast it blows over open flat land. Scale is the size of the relief that steers it, in blocks: hills smaller than a tenth of it hardly do. Deflection turns the wind round high ground rather than over it; Channelling lines it up with the valleys and speeds it along those that lie with it (slower in those across it); Ridges speeds it over crests; Lee calms it behind them, out to about twice Scale. It blows a fifth faster over the sea. The Wind output gives its way and speed (1 for Speed) for Rain, dunes and Wind erosion; Speed is from 0 to 1 for 150 km/h, km/h in km/h.",
    keywords: &["wind", "breeze", "prevailing", "westerlies", "airflow", "vector", "channelling", "lee", "gust", "km/h"],
    inputs: &[PortSpec::new("height", "Height", PortKind::Height, "The relief the wind crosses (flat when unconnected).").or("flat")],
    outputs: &[
        PortSpec::new("wind", "Wind", PortKind::Vector, "Where the wind blows, its length the speed (1 for the Speed setting)."),
        PortSpec::new("speed", "Speed", PortKind::Mask, "How fast it blows: 1 for 150 km/h."),
        PortSpec::new("kmh", "km/h", PortKind::Height, "How fast it blows, in km/h."),
    ],
    params: &[
        ParamSpec::float("direction", "Direction", Unit::Degrees, 0.0, -360.0, 360.0, "Where the wind blows to, in degrees (0 east, 90 south)."),
        ParamSpec::float("speed", "Speed", Unit::Speed, 30.0, 0.0, 300.0, "How fast it blows over open flat land, in km/h.").soft(0.0, 120.0),
        ParamSpec::float("scale", "Scale", Unit::Blocks, 600.0, 32.0, 16384.0, "The size of the relief that steers it, in blocks.").soft(100.0, 4000.0),
        ParamSpec::float("deflection", "Deflection", Unit::Ratio, 0.6, 0.0, 1.0, "How much it goes round high ground rather than over it."),
        ParamSpec::float("channelling", "Channelling", Unit::Ratio, 0.7, 0.0, 1.0, "How much the valleys line it up and speed it along them."),
        ParamSpec::float("ridges", "Ridges", Unit::Ratio, 0.6, 0.0, 2.0, "How much faster it blows over crests."),
        ParamSpec::float("lee", "Lee", Unit::Ratio, 0.7, 0.0, 1.0, "How calm it is behind high ground."),
    ],
    kernel: Kernel::Global { cpu: wind_cpu, gpu: None, carry: &[None, None, None] },
    ..NodeSpec::BASE
};

/// The wind over a relief, on its own grid: way (unit), and speed (1 for
/// the setting's), `m` a side.
pub struct WindField {
    pub x: Vec<f32>,
    pub z: Vec<f32>,
    pub speed: Vec<f32>,
}

/// The settings of [`WIND_2`], as numbers.
#[derive(Clone, Copy)]
pub struct WindSettings {
    pub direction: f32,
    pub scale: f32,
    pub deflection: f32,
    pub channelling: f32,
    pub ridges: f32,
    pub lee: f32,
}

impl WindSettings {
    fn of(p: &Params) -> Self {
        Self { direction: p.f("direction"), scale: p.f("scale").max(16.0), deflection: p.f("deflection"), channelling: p.f("channelling"), ridges: p.f("ridges"), lee: p.f("lee") }
    }
}

/// The wind over `h` (`m` a side, cells `cell` blocks apart).
pub fn wind_field(h: &[f32], m: usize, cell: f32, sea: f32, s: WindSettings) -> WindField {
    let (sn, cs) = s.direction.to_radians().sin_cos();
    let d0 = [cs, sn];
    // The broad relief, and the hills the wind meets over it.
    let broad = blur(h, m, s.scale / cell);
    let hills = blur(h, m, 0.25 * s.scale / cell);
    // How high a hill or how deep a valley counts as one: a tenth of the
    // scale.
    let tall = (0.1 * s.scale).max(8.0);
    let mut vx = vec![0.0f32; m * m];
    let mut vz = vec![0.0f32; m * m];
    let mut speed = vec![0.0f32; m * m];
    let rows = vx.par_chunks_mut(m).zip(vz.par_chunks_mut(m)).zip(speed.par_chunks_mut(m)).enumerate();
    rows.for_each(|(j, ((ox, oz), os))| {
        for i in 0..m {
            let k = j * m + i;
            let c = |di, dj| at(&hills, m, i, j, di, dj);
            let (gx, gz) = ((c(1, 0) - c(-1, 0)) / (2.0 * cell), (c(0, 1) - c(0, -1)) / (2.0 * cell));
            let mut d = d0;
            // Round the hills: part of the climbing way taken away.
            let g = (gx * gx + gz * gz).sqrt();
            if g > 1e-6 {
                let (ux, uz) = (gx / g, gz / g);
                let climb = d[0] * ux + d[1] * uz;
                let f = s.deflection * (g * 3.0).min(1.0);
                d = [d[0] - f * climb * ux, d[1] - f * climb * uz];
                let l = (d[0] * d[0] + d[1] * d[1]).sqrt().max(1e-6);
                d = [d[0] / l, d[1] / l];
            }
            let rel = (hills[k] - broad[k]) / tall;
            let mut v = 1.0f32;
            // Along valleys: the axis is where the ground curves least.
            let valley = (-rel).clamp(0.0, 1.0);
            if valley > 0.0 && s.channelling > 0.0 {
                let c2 = cell * cell;
                let (hxx, hzz) = ((c(1, 0) - 2.0 * c(0, 0) + c(-1, 0)) / c2, (c(0, 1) - 2.0 * c(0, 0) + c(0, -1)) / c2);
                let hxz = (c(1, 1) - c(-1, 1) - c(1, -1) + c(-1, -1)) / (4.0 * c2);
                let half = ((hxx - hzz) * (hxx - hzz) * 0.25 + hxz * hxz).sqrt();
                let mid = (hxx + hzz) * 0.5;
                let (l1, l2) = (mid + half, mid - half);
                let aniso = ((l1 - l2) / (l1.abs() + l2.abs() + 1e-12)).clamp(0.0, 1.0);
                // The eigenvector of the smaller curvature.
                let axis = if hxz.abs() > 1e-12 {
                    let (ax, az) = (l2 - hzz, hxz);
                    let l = (ax * ax + az * az).sqrt().max(1e-12);
                    [ax / l, az / l]
                } else if hxx <= hzz {
                    [1.0, 0.0]
                } else {
                    [0.0, 1.0]
                };
                let w = s.channelling * valley * aniso;
                let along = (d0[0] * axis[0] + d0[1] * axis[1]).abs();
                let sign = if d[0] * axis[0] + d[1] * axis[1] < 0.0 { -1.0 } else { 1.0 };
                let turn = (1.5 * w).min(1.0);
                d = [d[0] * (1.0 - turn) + sign * axis[0] * turn, d[1] * (1.0 - turn) + sign * axis[1] * turn];
                let l = (d[0] * d[0] + d[1] * d[1]).sqrt().max(1e-6);
                d = [d[0] / l, d[1] / l];
                // A valley with the wind funnels it; one across it shelters.
                v *= 1.0 + w * (0.8 * along - 0.5 * (1.0 - along));
            }
            // Over crests.
            v *= 1.0 + s.ridges * 0.6 * rel.clamp(0.0, 2.0);
            // Smoother over the sea.
            if h[k] < sea {
                v *= 1.2;
            }
            // In the lee: the steepest rise upwind, out to twice the scale.
            if s.lee > 0.0 {
                let reach = 2.0 * s.scale / cell;
                let steps = reach.ceil().clamp(1.0, 48.0) as usize;
                let stride = reach / steps as f32;
                let mut rise = 0.0f32;
                for t in 1..=steps {
                    let back = t as f32 * stride;
                    let up = sample(h, m, i as f32 - d0[0] * back, j as f32 - d0[1] * back);
                    rise = rise.max((up - h[k]) / (back * cell));
                }
                v *= 1.0 - s.lee * 0.8 * smoothstep(0.03, 0.25, rise);
            }
            ox[i] = d[0] * v;
            oz[i] = d[1] * v;
            os[i] = v;
        }
    });
    // The air does not turn or change speed from one cell to the next.
    let soft = 0.06 * s.scale / cell;
    let (bx, bz, speed) = (blur(&vx, m, soft), blur(&vz, m, soft), blur(&speed, m, soft));
    let (x, z): (Vec<f32>, Vec<f32>) = bx
        .iter()
        .zip(&bz)
        .map(|(a, b)| {
            let l = (a * a + b * b).sqrt();
            if l > 1e-6 { (a / l, b / l) } else { (d0[0], d0[1]) }
        })
        .unzip();
    WindField { x, z, speed }
}

/// The grid the wind is worked out on, for a terrain of `size` blocks
/// read at `n` a side.
fn wind_side(size: f64, n: usize, scale: f32) -> usize {
    work_side(size, n, scale as f64 / 24.0, 1024)
}

fn wind_cpu(ctx: &Ctx, inputs: &[Option<&Grid>], cancel: &(dyn Fn() -> bool + Sync)) -> Option<Vec<Vec<f32>>> {
    let n = ctx.rect.w as usize;
    let size = ctx.space.size as f64;
    let sea = ctx.space.sea_level;
    let s = WindSettings::of(ctx.params);
    let m = wind_side(size, n, s.scale);
    let cell = (size / m as f64) as f32;
    let h = match inputs[0] {
        Some(g) => shrink(g.plane(0), n, m),
        None => vec![sea; m * m],
    };
    if cancel() {
        return None;
    }
    let f = wind_field(&h, m, cell, sea, s);
    let kmh = ctx.params.f("speed").max(0.0);
    let (x, z, v) = (grow(&f.x, m, n), grow(&f.z, m, n), grow(&f.speed, m, n));
    let mut vector = Vec::with_capacity(2 * n * n);
    vector.extend(x.iter().zip(&v).map(|(a, s)| a * s));
    vector.extend(z.iter().zip(&v).map(|(a, s)| a * s));
    let speeds: Vec<f32> = v.iter().map(|s| s * kmh).collect();
    Some(vec![vector, speeds.iter().map(|s| (s / FASTEST).clamp(0.0, 1.0)).collect(), speeds])
}

// ----------------------------------------------------------- temperature --

/// How far apart slopes are read for the sun, in blocks.
const SLOPE_REACH: f64 = 12.0;

fn slope_halo(lod: i8) -> u32 {
    ((SLOPE_REACH / Space::spacing(lod)).ceil() as u32).max(1)
}

pub static TEMPERATURE_2: NodeSpec = NodeSpec {
    id: "climate.temperature",
    version: 2,
    label: "Temperature",
    family: Family::Climate,
    summary: "How warm each place is: warmer toward one side of the terrain, 6.5 °C colder a kilometre up, warmer on slopes facing the sun and over hot ground.",
    help: "Toward is the warm side, the equator's (90 for the south, as in the northern hemisphere): the temperature goes from Cold on the far side to Warm on that one, at the sea's level, and the sun shines from that side. Lapse takes degrees off for every kilometre over the sea, and Block height says how many metres a block of height stands for (Minecraft's mountains are low: at 8, a summit 250 blocks up is 13 °C colder). Sun warms the slopes facing the sun and cools those facing away, by about that many degrees on a slope of 30°. Connect Heat for hot ground (volcanic land, geysers, hot springs): 1 is Ground heat degrees warmer. Connect Humidity for its one feedback: dry air is warmer by day, by up to Dry warmth. Sea moderation pulls the sea toward a mild 12 °C; Variation adds slow warmer and colder patches.",
    keywords: &["temperature", "heat", "climate", "latitude", "cold", "warm", "lapse", "aspect", "sun", "geyser", "volcanic"],
    inputs: &[
        PortSpec::new("height", "Height", PortKind::Height, "The relief (flat at the sea level when unconnected).").or("flat"),
        PortSpec::new("heat", "Heat", PortKind::Mask, "Hot ground: volcanic land, geysers, hot springs (none when unconnected).").or("none"),
        PortSpec::new("humidity", "Humidity", PortKind::Mask, "The humidity, as Humidity gives it: dry air is warmer.").or("none"),
    ],
    outputs: &[PortSpec::new("temperature", "Temperature", PortKind::Mask, "0 for −30 °C, 1 for +45 °C."), PortSpec::new("celsius", "Degrees", PortKind::Height, "The temperature in °C.")],
    params: &[
        ParamSpec::float("toward", "Toward", Unit::Degrees, 90.0, -360.0, 360.0, "The warm side, in degrees (0 east, 90 south)."),
        ParamSpec::float("warm", "Warm", Unit::Celsius, 26.0, -30.0, 45.0, "The temperature at the warm edge, at the sea's level, in °C.").drivable(),
        ParamSpec::float("cold", "Cold", Unit::Celsius, 4.0, -30.0, 45.0, "The temperature at the cold edge, at the sea's level, in °C.").drivable(),
        ParamSpec::float("lapse", "Lapse", Unit::Celsius, 6.5, 0.0, 15.0, "How many degrees colder for every kilometre over the sea (6.5 in the air we breathe)."),
        ParamSpec::float("block_height", "Block height", Unit::Ratio, 8.0, 1.0, 50.0, "How many metres a block of height stands for.").soft(1.0, 20.0),
        ParamSpec::float("sun", "Sun", Unit::Celsius, 3.0, 0.0, 15.0, "How much warmer a slope of 30° facing the sun is, and colder one facing away, in °C."),
        ParamSpec::float("ground_heat", "Ground heat", Unit::Celsius, 20.0, 0.0, 80.0, "How much warmer hot ground (Heat at 1) is, in °C."),
        ParamSpec::float("dry_warmth", "Dry warmth", Unit::Celsius, 2.0, 0.0, 10.0, "How much warmer bone-dry air is than soaked air, in °C, when Humidity is connected.").section(Section::Advanced),
        ParamSpec::float("sun_height", "Sun height", Unit::Degrees, 40.0, 5.0, 90.0, "How high the sun stands, in degrees: lower, sunny and shaded slopes differ more.").section(Section::Advanced),
        ParamSpec::float("sea_moderation", "Sea moderation", Unit::Ratio, 0.3, 0.0, 1.0, "How much the sea pulls toward a mild 12 °C.").section(Section::Advanced),
        ParamSpec::float("variation", "Variation", Unit::Celsius, 1.5, 0.0, 20.0, "How much slow warmer and colder patches vary it, in °C.").section(Section::Detail),
        ParamSpec::float("variation_scale", "Variation scale", Unit::Blocks, 3000.0, 32.0, 65536.0, "The size of those patches, in blocks.").soft(200.0, 10000.0).section(Section::Detail),
        ParamSpec::seed(),
    ],
    kernel: Kernel::Local { cpu: temperature_cpu, gpu: None, footprint: |_: &Params, lod, _| Footprint { lod, halo: slope_halo(lod), map: None } },
    ..NodeSpec::BASE
};

#[allow(clippy::needless_range_loop)]
fn temperature_cpu(ctx: &Ctx, inputs: &[Option<&Grid>], out: &mut [Vec<f32>]) {
    let p = ctx.params;
    let size = ctx.space.size as f64;
    let sea = ctx.space.sea_level;
    let (s, c) = p.num("toward").to_radians().sin_cos();
    let per_block = p.f("lapse") / 1000.0 * p.f("block_height");
    let (sun, heat, dry) = (p.f("sun"), p.f("ground_heat"), p.f("dry_warmth"));
    let (moderate, var) = (p.f("sea_moderation"), p.f("variation"));
    // The sun, from the warm side.
    let (es, ec) = p.f("sun_height").clamp(5.0, 90.0).to_radians().sin_cos();
    let to_sun = [c as f32 * ec, es, s as f32 * ec];
    // A 30° slope facing the sun gets this much more light than flat land.
    let (s30, c30) = 30f32.to_radians().sin_cos();
    let gain = ((to_sun[1] * c30 + (1.0 - to_sun[1] * to_sun[1]).sqrt() * s30) / to_sun[1] - 1.0).max(1e-3);
    let patches = Fbm::new(p.num("variation_scale"), 3, 0.5, ctx.seed);
    let r = slope_halo(ctx.lod) as i32;
    let reach = 2.0 * r as f32 * ctx.spacing() as f32;
    let w = ctx.rect.w as usize;
    for k in 0..ctx.rect.area() {
        let (i, j) = (ctx.rect.x + (k % w) as i32, ctx.rect.z + (k / w) as i32);
        let (x, z) = ctx.world(i, j);
        let t = (0.5 + ((x - size * 0.5) * c + (z - size * 0.5) * s) / size).clamp(0.0, 1.0) as f32;
        let (cold, warm) = (ctx.num_at("cold", k), ctx.num_at("warm", k));
        let mut deg = cold + (warm - cold) * t + var * patches.at(x, z);
        let h = inputs[0].map_or(sea, |g| g.at(i, j));
        if h >= sea {
            deg -= per_block * (h - sea);
            if let Some(g) = inputs[0].filter(|_| sun > 0.0) {
                let (gx, gz) = ((g.at(i + r, j) - g.at(i - r, j)) / reach, (g.at(i, j + r) - g.at(i, j - r)) / reach);
                // The light on the slope over the light on flat land.
                let l = (gx * gx + 1.0 + gz * gz).sqrt();
                let lit = ((-gx * to_sun[0] + to_sun[1] - gz * to_sun[2]) / l).max(0.0) / to_sun[1];
                deg += sun * ((lit - 1.0) / gain).clamp(-1.5, 1.5);
            }
        } else {
            deg += (12.0 - deg) * moderate;
        }
        if let Some(g) = inputs[1] {
            deg += heat * g.at(i, j).clamp(0.0, 1.0);
        }
        if let Some(g) = inputs[2] {
            deg += dry * (0.5 - g.at(i, j).clamp(0.0, 1.0)) * 2.0;
        }
        out[0][k] = to_mask(deg);
        out[1][k] = deg;
    }
}

// -------------------------------------------------------------- humidity --

pub static HUMIDITY_2: NodeSpec = NodeSpec {
    id: "climate.humidity",
    version: 2,
    label: "Humidity",
    family: Family::Climate,
    summary: "How humid each place is: the wind brings moisture from the sea and the lakes, rains it out on the slopes it climbs, leaves the land behind mountains dry, and rivers keep their banks damp.",
    help: "Connect Wind for the way the air goes, bent by the relief (the Direction setting when unconnected). Moisture is how wet the air comes in from the terrain's edges; Inland how far over flat land it carries before it has rained out, in blocks. Orographic is how much rising air sheds: high, wet windward slopes and deep rain shadows behind ranges. Connect Water for lakes and rivers that give moisture back (the sea always does); Rivers is how much the banks of large rivers stay damp, from the water's flow over the relief (or the Flow input, as Erosion gives it). The result is from 0 (bone dry) to 1 (soaked): about 3,000 mm of rain a year for Biomes. Rain is where it falls, the most on slopes facing the wind.",
    keywords: &["humidity", "moisture", "rain", "rain shadow", "orographic", "damp", "dry", "precipitation", "climate"],
    inputs: &[
        PortSpec::new("height", "Height", PortKind::Height, "The relief: where it is under the sea level is sea."),
        PortSpec::new("wind", "Wind", PortKind::Vector, "Where the wind blows, as Wind gives it (the Direction setting when unconnected).").or("Direction"),
        PortSpec::new("water", "Water", PortKind::Height, "The water's surface, for lakes and rivers.").or("the sea only"),
        PortSpec::new("flow", "Flow", PortKind::Mask, "Where rivers run, as Erosion gives it (worked out from the relief when unconnected).").or("from the relief"),
    ],
    outputs: &[PortSpec::new("humidity", "Humidity", PortKind::Mask, "From 0 (dry) to 1 (soaked)."), PortSpec::new("rain", "Rain", PortKind::Mask, "Where rain falls, from 0 to 1.")],
    params: &[
        ParamSpec::float("direction", "Direction", Unit::Degrees, 0.0, -360.0, 360.0, "Where the wind blows to when Wind is unconnected, in degrees (0 east, 90 south)."),
        ParamSpec::float("moisture", "Moisture", Unit::Ratio, 0.8, 0.0, 1.0, "How wet the air comes in from the terrain's edges."),
        ParamSpec::float("inland", "Inland", Unit::Blocks, 3000.0, 50.0, 65536.0, "How far over flat land the air carries its moisture, in blocks.").soft(300.0, 12000.0),
        ParamSpec::float("orographic", "Orographic", Unit::Ratio, 1.0, 0.0, 10.0, "How much rising air sheds.").soft(0.0, 4.0),
        ParamSpec::float("rivers", "Rivers", Unit::Ratio, 0.3, 0.0, 1.0, "How damp the banks of large rivers stay."),
        ParamSpec::float("refill", "Refill", Unit::Blocks, 400.0, 10.0, 65536.0, "Over how many blocks of water the air takes its moisture back.").soft(50.0, 4000.0).section(Section::Advanced),
        ParamSpec::float("variation", "Variation", Unit::Ratio, 0.05, 0.0, 1.0, "How much slow patches vary it.").section(Section::Detail),
        ParamSpec::seed(),
    ],
    kernel: Kernel::Global { cpu: humidity_cpu, gpu: None, carry: &[None, None] },
    ..NodeSpec::BASE
};

/// The settings of [`HUMIDITY_2`] the simulation reads.
#[derive(Clone, Copy)]
pub struct Air {
    pub moisture: f32,
    pub inland: f32,
    pub orographic: f32,
    pub refill: f32,
}

/// Moisture carried by the wind `(wx, wz)` (unit ways, `m` a side) over
/// `h`, `water` where it is given back: the air's moisture and the rain
/// per block, each from 0 to 1.
#[allow(clippy::too_many_arguments)]
pub fn carry_moisture(h: &[f32], water: &[bool], wx: &[f32], wz: &[f32], m: usize, cell: f32, a: Air, cancel: &(dyn Fn() -> bool + Sync)) -> Option<(Vec<f32>, Vec<f32>)> {
    // Cells by their place along the mean wind, so that each finds the air
    // upwind mostly done; a few sweeps settle where the wind turns.
    let (mx, mz) = (wx.iter().sum::<f32>(), wz.iter().sum::<f32>());
    let ml = (mx * mx + mz * mz).sqrt().max(1e-6);
    let (mx, mz) = (mx / ml, mz / ml);
    let mut order: Vec<u32> = (0..(m * m) as u32).collect();
    let along = |k: u32| (k as usize % m) as f32 * mx + (k as usize / m) as f32 * mz;
    order.sort_by(|a, b| along(*a).total_cmp(&along(*b)).then(a.cmp(b)));
    // The relief the air feels: no finer than a few cells.
    let ground = blur(h, m, 1.5);
    let dry = 1.0 / a.inland.max(1.0);
    let oro = 0.006 * a.orographic;
    let refill = 1.0 - (-cell / a.refill.max(1.0)).exp();
    let mut q = vec![a.moisture; m * m];
    let mut rain = vec![0.0f32; m * m];
    let top = (m - 1) as f32;
    for sweep in 0..4 {
        if cancel() {
            return None;
        }
        let last = sweep == 3;
        for &k in &order {
            let k = k as usize;
            let (x, z) = ((k % m) as f32, (k / m) as f32);
            let (ux, uz) = (x - wx[k], z - wz[k]);
            let inside = ux >= 0.0 && uz >= 0.0 && ux <= top && uz <= top;
            let (q_up, g_up) = if inside { (sample(&q, m, ux, uz), sample(&ground, m, ux, uz)) } else { (a.moisture, ground[k]) };
            if water[k] {
                q[k] = q_up + (1.0 - q_up) * refill;
                if last {
                    rain[k] = q_up * dry;
                }
            } else {
                let climb = ((ground[k] - g_up) / cell).max(0.0);
                let shed = 1.0 - (-(dry + oro * climb) * cell).exp();
                q[k] = q_up * (1.0 - shed);
                if last {
                    rain[k] = q_up * shed / cell;
                }
            }
        }
    }
    // Rain from 0 to 1: four times what moist air sheds over flat land.
    let full = 4.0 * dry;
    Some((q, rain.iter().map(|r| (r / full).min(1.0)).collect()))
}

/// Where water gathers over `h` (`m` a side, cells `cell` blocks apart):
/// 0 where less than 10⁵ blocks² drain, 1 where 10⁷ blocks² or more.
fn rivers(h: &[f32], m: usize, cell: f32) -> Vec<f32> {
    let mut order: Vec<u32> = (0..(m * m) as u32).collect();
    order.sort_by(|a, b| h[*b as usize].total_cmp(&h[*a as usize]).then(a.cmp(b)));
    let mut area = vec![cell * cell; m * m];
    for &k in &order {
        let k = k as usize;
        let (i, j) = (k % m, k / m);
        let mut best = (0.0f32, usize::MAX);
        for (di, dj) in [(-1i32, -1i32), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
            let (x, z) = (i as i32 + di, j as i32 + dj);
            if x < 0 || z < 0 || x >= m as i32 || z >= m as i32 {
                continue;
            }
            let o = z as usize * m + x as usize;
            let drop = (h[k] - h[o]) / ((di * di + dj * dj) as f32).sqrt();
            if drop > best.0 {
                best = (drop, o);
            }
        }
        if best.1 != usize::MAX {
            let a = area[k];
            area[best.1] += a;
        }
    }
    let wet: Vec<f32> = area.iter().map(|a| smoothstep(5.0, 7.0, a.log10())).collect();
    blur(&wet, m, (24.0 / cell).max(0.5))
}

fn humidity_cpu(ctx: &Ctx, inputs: &[Option<&Grid>], cancel: &(dyn Fn() -> bool + Sync)) -> Option<Vec<Vec<f32>>> {
    let hg = inputs[0].expect("humidity has its relief");
    let p = ctx.params;
    let n = hg.rect.w as usize;
    let size = ctx.space.size as f64;
    let sea = ctx.space.sea_level;
    let m = work_side(size, n, 4.0, 512);
    let cell = (size / m as f64) as f32;
    let h = shrink(hg.plane(0), n, m);
    // The way the air goes.
    let (wx, wz) = match inputs[1].filter(|g| g.planes >= 2) {
        Some(g) => {
            let (x, z) = (shrink(g.plane(0), n, m), shrink(g.plane(1), n, m));
            let (sn, cs) = p.f("direction").to_radians().sin_cos();
            x.iter()
                .zip(&z)
                .map(|(a, b)| {
                    let l = (a * a + b * b).sqrt();
                    if l > 1e-6 { (a / l, b / l) } else { (cs, sn) }
                })
                .unzip()
        }
        None => {
            let (sn, cs) = p.f("direction").to_radians().sin_cos();
            (vec![cs; m * m], vec![sn; m * m])
        }
    };
    let lakes = inputs[2].map(|w| shrink(w.plane(0), n, m));
    let water: Vec<bool> = (0..m * m).map(|k| h[k] < sea || lakes.as_ref().is_some_and(|w| w[k] > h[k] + 0.5)).collect();
    let air = Air { moisture: p.f("moisture"), inland: p.f("inland"), orographic: p.f("orographic"), refill: p.f("refill") };
    let (q, rain) = carry_moisture(&h, &water, &wx, &wz, m, cell, air, cancel)?;
    // The water's nearness, whichever way the wind blows: sea breezes and
    // the mist over lakes.
    let d = crate::filters::distance(m, m, |k| water[k]);
    let breeze = 0.05 * air.inland;
    let streams = match inputs[3] {
        Some(f) => shrink(f.plane(0), n, m),
        None => rivers(&h, m, cell),
    };
    let banks = p.f("rivers");
    let var = p.f("variation");
    let patches = Fbm::new(air.inland as f64, 3, 0.5, ctx.seed);
    let hum: Vec<f32> = (0..m * m)
        .into_par_iter()
        .map(|k| {
            if water[k] {
                return 1.0;
            }
            let near = if d[k] == f32::MAX { 0.0 } else { 0.4 * (-(d[k] * cell) / breeze).exp() };
            let (x, z) = (((k % m) as f64 + 0.5) * cell as f64, ((k / m) as f64 + 0.5) * cell as f64);
            let wet = 0.6 * q[k] + 0.4 * rain[k];
            (wet + (1.0 - wet) * near + banks * streams[k].clamp(0.0, 1.0) * (1.0 - wet) + var * patches.at(x, z)).clamp(0.0, 1.0)
        })
        .collect();
    Some(vec![grow(&hum, m, n), grow(&rain, m, n)])
}

// ---------------------------------------------------------------- biomes --

pub static BIOMES_2: NodeSpec = NodeSpec {
    id: "climate.biomes",
    version: 2,
    label: "Biomes",
    family: Family::Climate,
    summary: "The game's biomes from the climate, on Whittaker's diagram of temperature against rain: tundra, taiga, steppe, forests, deserts, savanna and jungle, with oceans, beaches, rivers and peaks by height.",
    help: "Connect Temperature and Humidity (and Height, Water for oceans, beaches, rivers and peaks). Humidity is read as rain, up to 3,000 mm a year. On land, as on Whittaker's diagram: under −5 °C tundra (snowy plains); to 3 °C the boreal taiga, snowy where it freezes; to 18 °C the temperate lands, steppe where it is dry, forests where it rains, dark forests and swamps where it pours; above, deserts (badlands up high), savanna, sparse jungle and jungle. The dry limit rises with the warmth, as evaporation does. Above Peaks blocks over the sea lie frozen, jagged or stony peaks, meadows and groves just under them; within Beach blocks of the sea level, beaches. Trees is how densely trees grow, from 0 to 1, for a forest: none in deserts and tundra, the most in rainforests.",
    keywords: &["biome", "whittaker", "climate", "taiga", "tundra", "desert", "jungle", "forest", "savanna", "steppe", "minecraft"],
    inputs: &[
        PortSpec::new("temperature", "Temperature", PortKind::Mask, "The temperature, as a Temperature node gives it."),
        PortSpec::new("humidity", "Humidity", PortKind::Mask, "The humidity, from 0 to 1."),
        PortSpec::new("height", "Height", PortKind::Height, "The relief, for oceans, beaches and peaks (land everywhere when unconnected).").or("land everywhere"),
        PortSpec::new("water", "Water", PortKind::Height, "The water's surface, for rivers and lakes.").or("the sea only"),
    ],
    outputs: &[
        PortSpec::new("biome", "Biome", PortKind::Biome, "The biome of each place."),
        PortSpec::new("color", "Colour", PortKind::Color, "Each biome's colour, as maps show it."),
        PortSpec::new("trees", "Trees", PortKind::Mask, "How densely trees grow, from 0 to 1."),
    ],
    params: &[
        ParamSpec::float("peaks", "Peaks", Unit::Blocks, 170.0, 0.0, 4096.0, "How high over the sea the peaks begin, in blocks.").soft(0.0, 300.0),
        ParamSpec::float("beach", "Beach", Unit::Blocks, 3.0, 0.0, 64.0, "How high over the sea beaches reach, in blocks."),
        ParamSpec::float("wiggle", "Wiggle", Unit::Ratio, 0.5, 0.0, 1.0, "How much the borders between biomes wander instead of following the climate's smooth lines.").section(Section::Detail),
        ParamSpec::float("wiggle_scale", "Wiggle scale", Unit::Blocks, 300.0, 16.0, 16000.0, "The size of the borders' wanderings, in blocks.").soft(50.0, 2000.0).section(Section::Detail),
        ParamSpec::seed(),
    ],
    kernel: Kernel::Point { cpu: biomes_cpu, gpu: None },
    ..NodeSpec::BASE
};

/// The limits of Whittaker's diagram at `t` °C, in mm of rain a year:
/// drier is desert, then grassland or savanna, then seasonal forest, and
/// wetter rainforest.
pub fn whittaker_limits(t: f32) -> (f32, f32, f32) {
    let warm = t.max(0.0);
    ((150.0 + 15.0 * t).max(100.0), 400.0 + 35.0 * warm, 1500.0 + 50.0 * warm)
}

/// The land biome at `t` °C and `rain` mm a year; `low` and `high`: within
/// 12 blocks of the sea level, and over 60 blocks above it.
pub fn whittaker(t: f32, rain: f32, low: bool, high: bool) -> B {
    let (desert, grass, forest) = whittaker_limits(t);
    if t < -5.0 {
        return if rain > grass && t > -10.0 { B::snowy_taiga } else { B::snowy_plains };
    }
    if t < 3.0 {
        return if rain < desert {
            if t < 0.0 { B::snowy_plains } else { B::plains }
        } else if t < -1.0 {
            B::snowy_taiga
        } else if rain > forest * 0.8 {
            B::old_growth_spruce_taiga
        } else {
            B::taiga
        };
    }
    if t < 18.0 {
        return if rain < desert {
            if t >= 12.0 { B::desert } else { B::plains }
        } else if rain < grass {
            B::plains
        } else if rain < forest {
            if t < 9.0 { B::birch_forest } else { B::forest }
        } else if low {
            B::swamp
        } else {
            B::dark_forest
        };
    }
    if rain < desert {
        if high { B::badlands } else { B::desert }
    } else if rain < grass {
        B::savanna
    } else if rain < forest {
        B::sparse_jungle
    } else {
        B::jungle
    }
}

/// How densely trees grow at `t` °C and `rain` mm a year, from 0 to 1.
pub fn tree_density(t: f32, rain: f32) -> f32 {
    let (desert, _, forest) = whittaker_limits(t);
    ((rain - desert) / (forest - desert)).clamp(0.0, 1.0).powf(0.8) * smoothstep(-8.0, 0.0, t)
}

fn biomes_cpu(ctx: &Ctx, inputs: &[Option<&[f32]>], out: &mut [Vec<f32>]) {
    let p = ctx.params;
    let ids: Vec<f32> = TABLE.iter().map(|b| ctx.env.biome_id(b.id).unwrap_or(0) as f32).collect();
    let colors: Vec<[f32; 3]> = TABLE.iter().map(|b| crate::params::linear(b.color.map(|c| c as f32 / 255.0))).collect();
    let (t, hum) = (inputs[0].expect("biomes have a temperature"), inputs[1].expect("biomes have a humidity"));
    let sea = ctx.space.sea_level;
    let (peaks, beach) = (p.f("peaks"), p.f("beach"));
    let wiggle = p.f("wiggle");
    let (dt, dh) = (Fbm::new(p.num("wiggle_scale"), 3, 0.55, ctx.seed), Fbm::new(p.num("wiggle_scale"), 3, 0.55, ctx.seed ^ 0x5bd1));
    let n = ctx.rect.area();
    let w = ctx.rect.w as usize;
    for k in 0..n {
        let over = inputs[2].map(|h| h[k] - sea);
        let (x, z) = ctx.world(ctx.rect.x + (k % w) as i32, ctx.rect.z + (k / w) as i32);
        let (jt, jh) = if wiggle > 0.0 { (wiggle * 3.0 * dt.at(x, z), wiggle * 0.08 * dh.at(x, z)) } else { (0.0, 0.0) };
        let water = match (inputs[3], inputs[2]) {
            (Some(w), Some(h)) => w[k] > h[k] + 0.5 && h[k] >= sea - 0.5,
            _ => false,
        };
        let deg = to_celsius(t[k]) + jt;
        let rain = (hum[k] + jh).clamp(0.0, 1.0) * WETTEST;
        let (b, trees) = match coast_biome(deg, over, water, peaks, beach) {
            Some(b) => (b, 0.0),
            None => (whittaker(deg, rain, over.is_some_and(|h| h < 12.0), over.is_some_and(|h| h > 60.0)), tree_density(deg, rain)),
        };
        let b = b as usize;
        out[0][k] = ids[b];
        for c in 0..3 {
            out[1][c * n + k] = colors[b][c];
        }
        out[2][k] = trees;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn whittaker_reads_like_the_diagram() {
        assert_eq!(whittaker(-12.0, 300.0, false, false), B::snowy_plains);
        assert_eq!(whittaker(1.0, 800.0, false, false), B::taiga);
        assert_eq!(whittaker(10.0, 300.0, false, false), B::plains);
        assert_eq!(whittaker(12.0, 1500.0, false, false), B::forest);
        assert_eq!(whittaker(14.0, 2800.0, false, false), B::dark_forest);
        assert_eq!(whittaker(14.0, 2800.0, true, false), B::swamp);
        assert_eq!(whittaker(25.0, 200.0, false, false), B::desert);
        assert_eq!(whittaker(25.0, 200.0, false, true), B::badlands);
        assert_eq!(whittaker(25.0, 900.0, false, false), B::savanna);
        assert_eq!(whittaker(26.0, 2900.0, false, false), B::jungle);
        assert!(tree_density(25.0, 200.0) == 0.0 && tree_density(26.0, 3000.0) > 0.9 && tree_density(-15.0, 2000.0) == 0.0);
    }

    #[test]
    fn grids_shrink_and_grow_smoothly() {
        let n = 64;
        let src: Vec<f32> = (0..n * n).map(|k| (k % n) as f32).collect();
        let s = shrink(&src, n, 16);
        assert!((s[0] - 1.5).abs() < 1e-5 && (s[15] - 61.5).abs() < 1e-5);
        let g = grow(&s, 16, n);
        assert!((g[n / 2] - 32.0).abs() < 0.6, "{}", g[n / 2]);
        let b = blur(&src, n, 3.0);
        assert!((b[n * 10 + 30] - 30.0).abs() < 1e-3);
    }
}
