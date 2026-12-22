//! Mountains: massifs of a kind (alpine, rounded), ranges along a drawn
//! spine, peaks placed by hand.

use super::{Relief, Warp, bounds, finest, samples, smoothstep};
use crate::geom::Curve;
use crate::kernel::Ctx;
use crate::nodes::height_out;
use crate::noise::{Fbm, noise1};
use crate::params::Point;
use crate::registry::{Choice, Family, Field, Kernel, NodeSpec, ParamSpec, PortKind, PortSpec, Section, Unit};

const MASK_OUT: PortSpec = PortSpec::new("mask", "Mask", PortKind::Mask, "1 on the mountains, fading to 0 at their feet.");
const AREA_IN: PortSpec = PortSpec::new("area", "Area", PortKind::Mask, "Where the mountains stand, from 0 to 1 (where Coverage says, when unconnected).").optional();

const fn height(default: f64) -> ParamSpec {
    ParamSpec::float("height", "Height", Unit::Blocks, default, 0.0, 4096.0, "How high the summits rise over Base, in blocks (a Minecraft world stops at 320 unless a data pack raises it).").soft(0.0, 600.0).drivable()
}

const BASE: ParamSpec = ParamSpec::float("base", "Base", Unit::Blocks, 70.0, -2048.0, 4096.0, "The height of the ground at the mountains' feet, in blocks (0 to add them to another relief).").soft(-64.0, 320.0);

const fn sharpness(default: f64) -> ParamSpec {
    ParamSpec::float("sharpness", "Sharpness", Unit::Ratio, default, 0.0, 1.0, "0 gives rounded crests and smooth valleys, 1 knife-edge arêtes.").section(Section::Detail)
}

const fn roughness(default: f64) -> ParamSpec {
    ParamSpec::float("roughness", "Roughness", Unit::Ratio, default, 0.0, 1.0, "How much small relief the slopes carry.").section(Section::Detail)
}

const fn detail(default: f64) -> ParamSpec {
    ParamSpec::float("detail", "Detail size", Unit::Blocks, default, 16.0, 8000.0, "The size of the largest relief on the slopes (ridges, gullies), in blocks.").soft(32.0, 2000.0).section(Section::Detail)
}

const WARP: ParamSpec = ParamSpec::float("warp", "Wander", Unit::Ratio, 0.35, 0.0, 1.0, "How far the mountains' lines wander from straight.").section(Section::Detail);

const fn profile(default: &'static [[f64; 2]]) -> ParamSpec {
    ParamSpec::profile("profile", "Profile", default, "The shape of the flanks, from the foot (left) to the crest (right).").section(Section::Shape)
}

/// Concave feet, steep middles, sharp tops.
const STEEP: &[[f64; 2]] = &[[0.0, 0.0], [0.3, 0.08], [0.65, 0.5], [1.0, 1.0]];
/// Mountains broad to the top: a range's flanks.
const FULL: &[[f64; 2]] = &[[0.0, 0.0], [0.25, 0.14], [0.6, 0.62], [1.0, 1.0]];
/// Convex, worn shoulders.
const WORN: &[[f64; 2]] = &[[0.0, 0.0], [0.3, 0.3], [0.7, 0.82], [1.0, 1.0]];

// -------------------------------------------------------------- mountain --

const STYLES: &[Choice] = &[
    Choice { value: "basic", label: "Basic", help: "A summit with ridges running down from it." },
    Choice { value: "eroded", label: "Eroded", help: "Gullies between the ridges, as water would wear them." },
    Choice { value: "old", label: "Old", help: "Worn down: a rounded top and broad shoulders." },
    Choice { value: "alpine", label: "Alpine", help: "Sharp crests and steep faces around a pointed summit." },
    Choice { value: "strata", label: "Strata", help: "Laid in beds of rock: ledges along its flanks." },
];

const BULK: &[Choice] = &[
    Choice { value: "low", label: "Low", help: "A slender peak: the flanks fall away from the summit." },
    Choice { value: "medium", label: "Medium", help: "Between the two." },
    Choice { value: "high", label: "High", help: "A massive mountain: high all the way to its edges." },
];

pub static MOUNTAIN: NodeSpec = NodeSpec {
    id: "mountain.single",
    label: "Mountain",
    family: Family::Shape,
    summary: "One mountain in the middle of the terrain, a summit with ridges running down its flanks: light, fast, and a base for erosion.",
    help: "Scale is how wide the mountain is at its foot, Height how high its summit rises; Style gives it its character and Bulk how massive it is. It stands in the middle of the terrain and rises from 0: move, turn and copy it with Transform, set several side by side with Combine (Max), and give it its valleys with erosion. Reduce details leaves out the finest relief, for a faster preview or for erosion to make it.",
    keywords: &["mountain", "peak", "summit", "hill", "massif", "gaea", "simple"],
    outputs: &[height_out("The mountain, from 0 at its foot."), PortSpec::new("mask", "Mask", PortKind::Mask, "1 on the mountain, fading to 0 at its foot.")],
    params: &[
        ParamSpec::float("scale", "Scale", Unit::Blocks, 1500.0, 32.0, 65536.0, "How wide the mountain is at its foot, in blocks.").soft(128.0, 8000.0),
        ParamSpec::float("height", "Height", Unit::Blocks, 240.0, 0.0, 4096.0, "How high its summit rises, in blocks.").soft(0.0, 600.0).drivable(),
        ParamSpec::choice("style", "Style", STYLES, "basic", "The mountain's character."),
        ParamSpec::choice("bulk", "Bulk", BULK, "medium", "How massive it is, from a slender peak to a broad massif."),
        ParamSpec::flag("reduce_details", "Reduce details", false, "Leaves out the finest relief: faster, and smoother for erosion to work on."),
        ParamSpec::seed(),
    ],
    kernel: Kernel::Point { cpu: mountain_cpu, gpu: None },
    ..NodeSpec::BASE
};

/// Version 2: Scale 2,600 blocks by default, the mountain filling about
/// two thirds of a terrain of 4,096 rather than a third.
pub static MOUNTAIN_2: NodeSpec = NodeSpec {
    version: 2,
    params: &[
        ParamSpec::float("scale", "Scale", Unit::Blocks, 2600.0, 32.0, 65536.0, "How wide the mountain is at its foot, in blocks.").soft(128.0, 8000.0),
        ParamSpec::float("height", "Height", Unit::Blocks, 240.0, 0.0, 4096.0, "How high its summit rises, in blocks.").soft(0.0, 600.0).drivable(),
        ParamSpec::choice("style", "Style", STYLES, "basic", "The mountain's character."),
        ParamSpec::choice("bulk", "Bulk", BULK, "medium", "How massive it is, from a slender peak to a broad massif."),
        ParamSpec::flag("reduce_details", "Reduce details", false, "Leaves out the finest relief: faster, and smoother for erosion to work on."),
        ParamSpec::seed(),
    ],
    ..MOUNTAIN
};

fn mountain_cpu(ctx: &Ctx, _: &[Option<&[f32]>], out: &mut [Vec<f32>]) {
    let p = ctx.params;
    let seed = ctx.seed;
    let radius = p.num("scale").max(32.0) * 0.5;
    let style = p.choice("style");
    let reduce = p.flag("reduce_details");
    let exponent = match p.choice("bulk") {
        "low" => 2.2f32,
        "high" => 0.75,
        _ => 1.35,
    };
    let middle = ctx.space.size as f64 * 0.5;
    // How far the foot wanders from a circle: a mountain, not a cone.
    let wander = radius * 0.3;
    let (x0, z0, x1, z1) = bounds(ctx);
    let reach = radius + wander;
    let (out_h, rest) = out.split_at_mut(1);
    let (out_h, out_m) = (&mut out_h[0], &mut rest[0]);
    if x1 < middle - reach || x0 > middle + reach || z1 < middle - reach || z0 > middle + reach {
        out_h.fill(0.0);
        out_m.fill(0.0);
        return;
    }
    let warp = Warp::new(radius * 1.2, wander, seed);
    let finest = if reduce { finest(ctx).max(radius / 24.0) } else { finest(ctx) };
    let ridges = Fbm::down_to(radius * 0.8, finest, 0.5, seed ^ 0xcc9e_2d51);
    let (sharp, floor, eroded) = match style {
        "alpine" => (0.95f32, 0.25f32, 0.0f32),
        "eroded" => (0.55, 0.35, 0.6),
        "old" => (0.15, 0.6, 0.4),
        "strata" => (0.45, 0.45, 0.2),
        _ => (0.6, 0.4, 0.0),
    };
    let height = |k: usize| ctx.num_at("height", k);
    for (k, x, z) in samples(ctx) {
        let (dx, dz) = (x - middle, z - middle);
        if dx.abs() > reach || dz.abs() > reach {
            out_h[k] = 0.0;
            out_m[k] = 0.0;
            continue;
        }
        let (wx, wz) = warp.at(x, z);
        let r = (((wx - middle).powi(2) + (wz - middle).powi(2)).sqrt() / radius) as f32;
        if r >= 1.0 {
            out_h[k] = 0.0;
            out_m[k] = 0.0;
            continue;
        }
        // The mass: 1 at the summit, 0 at the foot, its feet concave.
        let t = 1.0 - r;
        let mass = t.powf(exponent) * smoothstep(0.0, 0.35, t);
        out_m[k] = smoothstep(0.0, 0.25, t);
        let mut ridge = ridges.mountains(wx, wz, sharp);
        if eroded > 0.0 {
            ridge += (ridges.eroded(wx, wz, 2.0) - ridge) * eroded;
        }
        // The relief weighs more on the flanks than at the summit, which
        // stays the highest place.
        let relief = floor + (1.0 - floor) * ridge;
        let mut h = mass * (relief + (1.0 - relief) * mass * mass);
        if style == "old" {
            h = h.powf(0.8);
        } else if style == "strata" {
            // Ledges: each bed's top flat, its front steep.
            let beds = 14.0;
            let b = h * beds;
            let f = b - b.floor();
            h = (b.floor() + smoothstep(0.55, 1.0, f)) / beds * 0.7 + h * 0.3;
        }
        out_h[k] = height(k) * h.max(0.0);
    }
}

// ------------------------------------------------------------ full range --

const EDGES: &[Choice] = &[
    Choice { value: "falloff", label: "Fall off", help: "The relief eases down before the terrain's edges, as a range seen whole." },
    Choice { value: "walls", label: "Walls", help: "The relief runs on to the edges, cut there as by a wall: for a piece of a larger land." },
];

const fn edges(default: &'static str) -> ParamSpec {
    ParamSpec::choice("edges", "Edges", EDGES, default, "Whether the relief eases down before the terrain's edges or runs on to them.")
}

/// How much of the relief stands at `(x, z)`: 1 inside, easing down to 0
/// at the terrain's edges when Edges is Fall off (over the outer quarter).
fn edge_fade(ctx: &Ctx, x: f64, z: f64) -> f32 {
    if ctx.params.choice("edges") != "falloff" {
        return 1.0;
    }
    let size = ctx.space.size as f64;
    // Across x and across z apart, multiplied: no crease along the
    // diagonals as the nearest edge would draw.
    let side = |v: f64| smoothstep(0.0, 0.27, (v.min(size - v) / size).max(0.0) as f32);
    side(x) * side(z)
}

const RANGE_STYLES: &[Choice] = &[
    Choice { value: "basic", label: "Basic", help: "Ridges and summits with gullies down their flanks." },
    Choice { value: "eroded", label: "Eroded", help: "Worn by water: deep gullies and valleys between the ridges." },
    Choice { value: "stratified", label: "Stratified", help: "Laid in beds of rock: ledges and cliffs along the flanks." },
    Choice { value: "alpine", label: "Alpine", help: "Young and sharp: knife-edge crests, horns and steep faces." },
];

const RANGE_BULK: &[Choice] = &[
    Choice { value: "low", label: "Low", help: "Separate summits over broad valleys." },
    Choice { value: "medium", label: "Medium", help: "Between the two." },
    Choice { value: "high", label: "High", help: "A massive range, high almost everywhere." },
];

pub static FULL_RANGE: NodeSpec = NodeSpec {
    id: "mountain.full_range",
    label: "Mountain range",
    family: Family::Shape,
    summary: "A whole range of mountains filling the terrain: ridges and summits, gullies down every flank, rugged at every scale as if already worn a little.",
    help: "Scale is the size of the main ridges, Height how high the summits rise; Style gives the range its character and Bulk how much of it stands high. Edges eases the relief down before the terrain's edges (Fall off) or runs it on to them (Walls). It rises from 0: raise it with Add or set it beside other shapes with Combine (Max), and run erosion after it for rivers.",
    keywords: &["range", "mountains", "chain", "cordillera", "sierra", "ridges", "gaea", "simple", "whole", "fill"],
    outputs: &[height_out("The range, from 0 at its feet."), MASK_OUT],
    params: &[
        ParamSpec::float("scale", "Scale", Unit::Blocks, 600.0, 64.0, 65536.0, "The size of the main ridges, in blocks: larger for fewer, broader mountains.").soft(150.0, 6000.0),
        ParamSpec::float("height", "Height", Unit::Blocks, 200.0, 0.0, 4096.0, "How high the summits rise, in blocks.").soft(0.0, 600.0).drivable(),
        ParamSpec::choice("style", "Style", RANGE_STYLES, "basic", "The range's character."),
        ParamSpec::choice("bulk", "Bulk", RANGE_BULK, "medium", "How much of the range stands high, from separate summits to a massive block."),
        edges("falloff"),
        ParamSpec::seed(),
    ],
    kernel: Kernel::Point { cpu: full_range_cpu, gpu: None },
    ..NodeSpec::BASE
};

/// The range's character, by Style.
struct RangeStyle {
    /// How pointed the summits are: the power the heights are raised to.
    peaks: f32,
    /// How far the heights spread from the mean, before they saturate.
    contrast: f32,
    /// How deep the gullies down the flanks are, as a share of Height.
    gullies: f32,
    /// How much the finer gullies follow the coarser ones' sides.
    branching: f32,
    /// Sharp crests along the heights, as a share of Height.
    crests: f32,
    /// The thickness of the rock beds, as a share of Height (0: none).
    beds: f32,
    /// What brings the highest summits to about Height.
    gain: f32,
}

fn range_style(style: &str) -> RangeStyle {
    match style {
        "eroded" => RangeStyle { peaks: 1.5, contrast: 1.0, gullies: 0.42, branching: 0.8, crests: 0.0, beds: 0.0, gain: 0.9 },
        "stratified" => RangeStyle { peaks: 1.3, contrast: 1.1, gullies: 0.12, branching: 0.4, crests: 0.0, beds: 0.11, gain: 0.85 },
        "alpine" => RangeStyle { peaks: 2.4, contrast: 1.5, gullies: 0.22, branching: 0.5, crests: 0.35, beds: 0.0, gain: 0.64 },
        _ => RangeStyle { peaks: 1.6, contrast: 1.1, gullies: 0.2, branching: 0.5, crests: 0.0, beds: 0.0, gain: 0.86 },
    }
}

/// Gullies running down a slope: stripes across the slope's direction
/// `(gx, gz)` around points scattered one per cell of `cell` blocks,
/// blended over the cells about. From about −1 to 1, with its gradient
/// per block.
pub(super) fn gullies(x: f64, z: f64, gx: f32, gz: f32, cell: f64, flat: f32, seed: u32) -> (f32, f32, f32) {
    let len = gx.hypot(gz);
    // Where the slope fades (crests, saddles, floors) its direction turns
    // fast: the stripes fade with it, so that they never jump.
    let fade = smoothstep(0.0, flat, len);
    if fade <= 0.0 {
        return (0.0, 0.0, 0.0);
    }
    // Across the slope: the stripes vary along this, and run downhill.
    let (ax, az) = (-gz / len, gx / len);
    let (u, v) = (x / cell, z / cell);
    let (iu, iv) = (u.floor(), v.floor());
    let (fu, fv) = ((u - iu) as f32, (v - iv) as f32);
    let (cu, cv) = (iu as i64 as u32, iv as i64 as u32);
    let (mut sum, mut dx, mut dz, mut weights) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    let freq = std::f32::consts::TAU * 1.0;
    for j in -1i32..=1 {
        for i in -1i32..=1 {
            let h = crate::noise::hash2(cu.wrapping_add(i as u32), cv.wrapping_add(j as u32), seed);
            let jx = (h & 0xffff) as f32 / 65536.0;
            let jz = (h >> 16) as f32 / 65536.0;
            let (px, pz) = (fu - (i as f32 + jx), fv - (j as f32 + jz));
            let d2 = px * px + pz * pz;
            // Within a cell's width, so that the 3 × 3 cells about hold
            // every point that counts: no seam at the cells' borders.
            if d2 >= 1.0 {
                continue;
            }
            let w = (1.0 - d2).powi(3);
            let phase = freq * (px * ax + pz * az);
            let (s, c) = phase.sin_cos();
            sum += w * c;
            // The stripe's slope, back in blocks.
            dx -= w * s * freq * ax / cell as f32;
            dz -= w * s * freq * az / cell as f32;
            weights += w;
        }
    }
    // Where no point is near, the stripes fade to nothing, smoothly.
    let weights = (weights + 0.05) / fade;
    (sum / weights, dx / weights, dz / weights)
}

fn full_range_cpu(ctx: &Ctx, _: &[Option<&[f32]>], out: &mut [Vec<f32>]) {
    let p = ctx.params;
    let seed = ctx.seed;
    let scale = p.num("scale").max(64.0);
    let st = range_style(p.choice("style"));
    // Bulk: how far the broad mass is lifted and how much of it stands high.
    let (lift, spread, bulk_gain) = match p.choice("bulk") {
        "low" => (-0.1f32, 1.4f32, 1.65f32),
        "high" => (0.45, 0.6, 0.83),
        _ => (0.3, 1.0, 1.0),
    };
    let gain = st.gain * bulk_gain;
    let finest = finest(ctx);
    let warp = Warp::new(scale * 1.6, scale * 0.25, seed);
    let mass = Fbm::new(scale * 2.6, 3, 0.45, seed ^ 0x1b87_3593);
    let hills = Fbm::down_to(scale, (scale / 6.0).max(finest), 0.5, seed ^ 0xcc9e_2d51);
    let crests = Fbm::new(scale * 0.4, 3, 0.45, seed ^ 0x7f4a_7c15);
    let rough = Fbm::down_to(scale / 6.0, finest, 0.55, seed ^ 0x2545_f491);
    let beds = Fbm::new(scale * 1.5, 2, 0.5, seed ^ 0x85eb_ca6b);
    // The broad shape, from 0 to about 1: smooth summits over the mass,
    // saturating softly (no flat tops, no flat floors).
    let shape = |wx: f64, wz: f64| -> f32 {
        let m = smoothstep(0.0, 1.0, (0.5 + 0.5 * mass.at(wx, wz) * spread + lift).clamp(0.0, 1.0));
        let x = 2.0 * st.contrast * hills.at(wx, wz);
        let v = (0.5 + 0.5 * x / (1.0 + x * x).sqrt()).powf(st.peaks);
        m * (0.25 + 0.75 * m) * (0.12 + 1.6 * v)
    };
    let eps = (scale / 48.0).max(ctx.spacing());
    // A slope too gentle for gullies, per block of the broad shape.
    let flat = (4.0 / scale) as f32;
    // The gullies' cells, from a third of Scale down.
    let cells = [scale / 3.0, scale / 6.5, scale / 13.0, scale / 27.0, scale / 55.0];
    for (k, x, z) in samples(ctx) {
        let fade = edge_fade(ctx, x, z);
        let (wx, wz) = warp.at(x, z);
        let s = shape(wx, wz);
        // The broad shape's slope, for gullies running down it.
        let (mut gx, mut gz) = (((shape(wx + eps, wz) - s) / eps as f32), ((shape(wx, wz + eps) - s) / eps as f32));
        let base = gx.hypot(gz);
        let steep = smoothstep(0.0, 0.9, base * scale as f32 * 0.25);
        let (mut g, mut amp) = (0.0f32, st.gullies);
        for (o, &cell) in cells.iter().enumerate() {
            if cell < finest * 1.5 {
                break;
            }
            let (v, dx, dz) = gullies(wx, wz, gx, gz, cell, flat, seed ^ 0x3c6e_f372u32.wrapping_mul(o as u32 + 1));
            // Gullies cut down; the finer ones branch off the coarser's sides.
            g += amp * (v - 1.0) * 0.5;
            // Only the coarser gullies bend the finer ones' way, and only
            // so far, bounded by the broad slope: a stripe's phase turns
            // fast with its direction, and must never jump.
            if o >= 2 {
                amp *= 0.5;
                continue;
            }
            let (ax, az) = (st.branching * amp * dx * 0.5, st.branching * amp * dz * 0.5);
            let bound = (0.4 * base / ax.hypot(az).max(1e-9)).min(1.0);
            gx += ax * bound;
            gz += az * bound;
            amp *= 0.5;
        }
        let land = smoothstep(-0.05, 0.2, s);
        let mut h = s + g * steep * land;
        if st.crests > 0.0 {
            // Knife-edge crests along the heights.
            h += st.crests * crests.ridged(wx, wz, 0.9) * s * s;
        }
        // Rugged relief at every scale, on the heights and the foothills.
        h += 0.09 * (rough.eroded(wx, wz, 2.0) - 0.5) * (0.4 + 0.6 * land);
        h = h.max(0.0) * fade;
        if st.beds > 0.0 {
            // Ledges: each bed's top flat, its front steep, the beds
            // tilting a little.
            let tilt = 1.5 * beds.at(wx, wz);
            let b = h / st.beds + tilt;
            let f = b - b.floor();
            let stepped = (b.floor() + smoothstep(0.55, 1.0, f) - tilt) * st.beds;
            // Cliffs where the flanks are steep, gentler benches elsewhere.
            let cliff = 0.1 + 0.7 * steep * steep;
            h = stepped * cliff + h * (1.0 - cliff);
        }
        // The highest summits eased in, so that none rises far past Height.
        let mut t = (h * gain).max(0.0);
        if t > 0.9 {
            t = 0.9 + 0.2 * (1.0 - (-(t - 0.9) / 0.2).exp());
        }
        out[0][k] = ctx.num_at("height", k) * t;
        out[1][k] = smoothstep(0.08, 0.6, s) * fade;
    }
}

// --------------------------------------------------------------- massifs --

const MASSIF_HELP: &str = "Mountains over an area: summits about Peak spacing apart joined by ridges, valleys between them, and the relief of Detail size on their slopes. Connect a mask to Area to say where they stand (a painted area, a coastline's land), or let Coverage spread them. Height is the summits' height over Base; the Profile shapes the massif from its edges to its heart. Run erosion after them for valleys carved by water.";

pub static ALPINE: NodeSpec = NodeSpec {
    id: "mountain.alpine",
    label: "Alpine mountains",
    family: Family::Shape,
    summary: "Young, sharp mountains: pyramidal summits, knife-edge ridges and deep valleys, like the Alps or the Himalaya.",
    help: MASSIF_HELP,
    keywords: &["alps", "himalaya", "peaks", "sharp", "high", "massif", "ridged"],
    inputs: &[AREA_IN],
    outputs: &[height_out("The mountains over Base."), MASK_OUT],
    params: &[
        height(220.0),
        BASE,
        ParamSpec::float("peak_spacing", "Peak spacing", Unit::Blocks, 500.0, 64.0, 16000.0, "How far apart the summits stand, in blocks.").soft(200.0, 4000.0),
        ParamSpec::float("coverage", "Coverage", Unit::Ratio, 0.55, 0.0, 1.0, "How much of the terrain the mountains cover when Area is unconnected."),
        profile(STEEP),
        sharpness(0.8),
        roughness(0.55),
        detail(160.0),
        WARP,
        ParamSpec::seed(),
    ],
    kernel: Kernel::Point { cpu: massif_cpu, gpu: None },
    ..NodeSpec::BASE
};

pub static ROUNDED: NodeSpec = NodeSpec {
    id: "mountain.rounded",
    label: "Rounded mountains",
    family: Family::Shape,
    summary: "Old, worn mountains: rounded summits, broad shoulders and gentle valleys, like the Appalachians or the Vosges.",
    help: MASSIF_HELP,
    keywords: &["old", "worn", "hills", "appalachian", "vosges", "round", "massif", "highlands"],
    inputs: &[AREA_IN],
    outputs: &[height_out("The mountains over Base."), MASK_OUT],
    params: &[
        height(120.0),
        BASE,
        ParamSpec::float("peak_spacing", "Peak spacing", Unit::Blocks, 800.0, 64.0, 16000.0, "How far apart the summits stand, in blocks.").soft(200.0, 6000.0),
        ParamSpec::float("coverage", "Coverage", Unit::Ratio, 0.6, 0.0, 1.0, "How much of the terrain the mountains cover when Area is unconnected."),
        profile(WORN),
        sharpness(0.12),
        roughness(0.4),
        detail(260.0),
        WARP,
        ParamSpec::seed(),
    ],
    kernel: Kernel::Point { cpu: massif_cpu, gpu: None },
    ..NodeSpec::BASE
};

fn massif_cpu(ctx: &Ctx, inputs: &[Option<&[f32]>], out: &mut [Vec<f32>]) {
    let p = ctx.params;
    let seed = ctx.seed;
    let spacing = p.num("peak_spacing");
    let sharp = p.f("sharpness");
    let rounded = p.spec().id == "mountain.rounded";
    let warp = Warp::new(spacing * 2.0, p.num("warp") * spacing * 0.5, seed);
    let spread = Fbm::new(spacing * 5.0, 4, 0.5, seed ^ 0x1b87_3593);
    // The ridges joining the summits: a few octaves from Peak spacing down.
    let ridges = Fbm::down_to(spacing * 1.5, (spacing / 8.0).max(finest(ctx)), 0.5, seed ^ 0xcc9e_2d51);
    let summits = Fbm::new(spacing * 0.7, 2, 0.5, seed ^ 0x85eb_ca6b);
    let relief = Relief::new(p.num("detail"), p.num("roughness"), p.num("sharpness"), finest(ctx), seed);
    let roughness = p.f("roughness");
    let threshold = 0.75 - 0.5 * p.f("coverage");
    let base = p.f("base");
    for (k, x, z) in samples(ctx) {
        let (wx, wz) = warp.at(x, z);
        let m = match inputs[0] {
            Some(area) => area[k].clamp(0.0, 1.0),
            None => smoothstep(threshold - 0.12, threshold + 0.12, 0.5 + 0.5 * spread.at(wx, wz)),
        };
        out[1][k] = m;
        if m <= 0.0 {
            out[0][k] = base;
            continue;
        }
        let mass = p.profile("profile", m as f64) as f32;
        let (main, floor) = if rounded {
            (ridges.eroded(wx, wz, 0.8).powf(0.8), 0.3)
        } else {
            // Broad mountains with straight flanks, their crests sharper the
            // finer they are, and summits standing out along them.
            let r = ridges.mountains(wx, wz, sharp);
            let e = ridges.eroded(wx, wz, 1.5);
            let peaks = 0.75 + 0.25 * summits.at(wx, wz);
            ((e + (r - e) * (0.4 + 0.6 * sharp)) * peaks, 0.12)
        };
        let shape = mass * (floor + (1.0 - floor) * main);
        let d = relief.at(wx, wz);
        out[0][k] = base + ctx.num_at("height", k) * (shape * (1.0 + roughness * 0.35 * (d - 0.5) * main)).max(0.0);
    }
}

// ---------------------------------------------------------------- ranges --

const SPINE_FIELDS: &[Field] = &[
    Field { name: "height", label: "Height", unit: Unit::Ratio, default: 1.0, min: 0.0, max: 3.0, help: "How high the range is at this point, as a share of Height." },
    Field { name: "width", label: "Width", unit: Unit::Ratio, default: 1.0, min: 0.1, max: 3.0, help: "How wide the range is at this point, as a share of Width." },
];

/// The spine a new range takes before one is drawn: across the terrain.
fn default_spine() -> Vec<Point> {
    [(0.12, 0.68), (0.4, 0.42), (0.62, 0.38), (0.88, 0.22)].iter().map(|&(x, z)| Point { x, z, values: vec![1.0, 1.0] }).collect()
}

const RANGE_SPEC: NodeSpec = NodeSpec {
    id: "mountain.range",
    label: "Drawn range",
    family: Family::Shape,
    summary: "A range of mountains along a line drawn on the terrain: a crest of summits and saddles, with side ridges running down to its feet.",
    help: "Draw the Spine on the viewer: the crest follows it, summits about Peak spacing apart with saddles between (Saddles: how deep), and side ridges (Spurs) run down the flanks every Spur spacing, valleys between them. Width is the range's width from foot to foot; each point of the spine can make it higher or wider there. Asymmetry makes one side steeper (positive: the left of the way the spine runs). Edges can ease the relief down before the terrain's edges. Combine with a coastline or a plain with Max, or Add with Base 0.",
    keywords: &["ridge", "chain", "spine", "cordillera", "sierra", "curve", "line", "drawn", "mountain range"],
    inputs: &[],
    outputs: &[height_out("The range over Base."), MASK_OUT],
    params: &[
        ParamSpec::curve("spine", "Spine", SPINE_FIELDS, false, "The line the crest follows, drawn on the viewer; each point can make the range higher or wider there."),
        height(230.0),
        BASE,
        ParamSpec::float("width", "Width", Unit::Blocks, 1800.0, 64.0, 32000.0, "How wide the range is from foot to foot, in blocks.").soft(300.0, 10000.0),
        profile(FULL),
        ParamSpec::float("peak_spacing", "Peak spacing", Unit::Blocks, 450.0, 32.0, 16000.0, "How far apart the summits stand along the crest, in blocks.").soft(100.0, 4000.0).section(Section::Shape),
        ParamSpec::float("saddles", "Saddles", Unit::Ratio, 0.45, 0.0, 1.0, "How deep the crest dips between summits.").section(Section::Shape),
        ParamSpec::float("spurs", "Spurs", Unit::Ratio, 0.6, 0.0, 1.0, "How strongly side ridges run down the flanks, valleys between them.").section(Section::Shape),
        ParamSpec::float("spur_spacing", "Spur spacing", Unit::Blocks, 260.0, 32.0, 8000.0, "How far apart the side ridges are, in blocks.").soft(100.0, 2000.0).section(Section::Shape),
        ParamSpec::float("asymmetry", "Asymmetry", Unit::Ratio, 0.0, -1.0, 1.0, "Makes one flank wider and gentler, the other steeper: positive widens the left of the way the spine runs.").section(Section::Shape),
        sharpness(0.75),
        roughness(0.5),
        detail(150.0),
        WARP,
        edges("walls"),
        ParamSpec::seed(),
    ],
    kernel: Kernel::Point { cpu: range_cpu, gpu: None },
    ..NodeSpec::BASE
};

pub static RANGE: NodeSpec = RANGE_SPEC;

/// Drawn range as version 1, with no straight seams across its flanks.
pub static RANGE_2: NodeSpec = NodeSpec { version: 2, ..RANGE_SPEC };

fn range_cpu(ctx: &Ctx, _: &[Option<&[f32]>], out: &mut [Vec<f32>]) {
    let p = ctx.params;
    let seed = ctx.seed;
    let base = p.f("base");
    let width = p.num("width");
    let given = p.points("spine");
    let spine = if given.len() >= 2 { given.to_vec() } else { default_spine() };
    let widest = spine.iter().map(|pt| pt.value(1)).fold(1.0f64, f64::max);
    let asym = p.num("asymmetry");
    let wander = p.num("warp") * width * 0.2;
    let reach = width * widest * 0.5 * (1.0 + asym.abs() * 0.6) + wander * 1.5 + 1.0;
    let Some(curve) = Curve::new(&spine, ctx.space.size as f64, false, (width / 32.0).clamp(1.0, 96.0)) else {
        out[0].fill(base);
        out[1].fill(0.0);
        return;
    };
    // Version 2 reads a smooth distance to the spine (Curve::nearest_smooth),
    // the crest rounded over a few hundredths of Width: the true distance creases
    // inside each bend, and version 1's blend dropped a segment's share at
    // once, both drawing seams across the flanks.
    let eased = p.spec().version >= 2;
    let soft = width * 0.05;
    let sigma = width * 0.16;
    let more = if eased { Curve::SMOOTH_REACH * sigma } else { 0.0 };
    let (x0, z0, x1, z1) = bounds(ctx);
    let segs = curve.segments_near(x0, z0, x1, z1, reach + more);
    if segs.is_empty() {
        out[0].fill(base);
        out[1].fill(0.0);
        return;
    }
    // Candidate segments by cells of 16 × 16 samples (warped positions
    // stray by up to `wander`).
    const CELL: usize = 16;
    let step = ctx.spacing() * CELL as f64;
    let (nx, nz) = ((ctx.rect.w as usize).div_ceil(CELL), (ctx.rect.h as usize).div_ceil(CELL));
    let cells = curve.cells(&segs, x0, z0, step, nx, nz, reach + wander + more, if eased { more } else { 4.0 * soft } + 2.0 * wander);
    let warp = Warp::new(width * 0.8, wander, seed);
    let relief = Relief::new(p.num("detail"), p.num("roughness"), p.num("sharpness"), finest(ctx), seed);
    let (peak, saddles) = (p.num("peak_spacing"), p.f("saddles"));
    let summits = Fbm::new(peak, 2, 0.4, seed ^ 0x9e37_79b9);
    // The ridge network the crest and flanks are made of, in the world's
    // own space: nothing in it jumps where the spine bends.
    let sharp = p.f("sharpness");
    let net = Fbm::down_to(peak * 1.5, (peak / 8.0).max(finest(ctx)), 0.5, seed ^ 0xcc9e_2d51);
    let (spur_spacing, spurs) = (p.num("spur_spacing"), p.f("spurs"));
    let spur_bend = Fbm::new(spur_spacing * 2.0, 3, 0.5, seed ^ 0x7f4a_7c15);
    let roughness = p.f("roughness");
    for (k, x, z) in samples(ctx) {
        let (wx, wz) = warp.at(x, z);
        let (i, j) = (k % ctx.rect.w as usize / CELL, k / ctx.rect.w as usize / CELL);
        let cell = &cells[j * nx + i];
        let near = if eased { curve.nearest_smooth(cell, wx, wz, reach, sigma, width * 0.015) } else { curve.nearest_soft(cell, wx, wz, reach, soft) };
        let Some(near) = near else {
            out[0][k] = base;
            out[1][k] = 0.0;
            continue;
        };
        let half = width * near.values[1] * 0.5 * (1.0 + asym * near.side * 0.6);
        let u = (1.0 - near.dist / half.max(1.0)) as f32;
        if u <= 0.0 {
            out[0][k] = base;
            out[1][k] = 0.0;
            continue;
        }
        // Version 2 eases the foot into the ground around (its slope from
        // nothing over the outer twentieth), and rounds the spurs' crests.
        let u = if eased { ease_foot(u) } else { u };
        let cross = p.profile("profile", u as f64) as f32;
        // Side ridges down the flanks, bending as they go, valleys between.
        let q = near.along / spur_spacing + 0.45 * spur_bend.at(wx, wz) as f64;
        let n = noise1(q, seed ^ 0x3c6e);
        let ridge = (1.0 - if eased { (n * n + 0.0036).sqrt() - 0.06 } else { n.abs() }).powf(2.0);
        let flank = 4.0 * u * (1.0 - u);
        let carved = cross * (1.0 - spurs * flank.powf(0.7) * (1.0 - ridge));
        // The crest: the network pulled up along the spine, summits and saddles.
        let r = if eased { net.mountains_smooth(wx, wz, sharp) } else { net.mountains(wx, wz, sharp) };
        let main = r + (1.0 - r) * u.powi(3) * 0.3;
        let crest = 1.0 - saddles * (1.0 - (0.5 + 0.5 * summits.at(wx, wz)).powf(1.5));
        let d = relief.at(wx, wz);
        let shape = carved * (0.3 + 0.7 * main) * crest * (1.0 + roughness * 0.35 * (d - 0.5) * u);
        let fade = edge_fade(ctx, x, z);
        out[0][k] = base + ctx.num_at("height", k) * near.values[0] as f32 * shape.max(0.0) * fade;
        out[1][k] = cross * fade;
    }
}

/// `u` (0 at the foot, 1 at the crest) with its slope eased from nothing
/// over the outer twentieth, and still 1 at the crest.
fn ease_foot(u: f32) -> f32 {
    const A: f32 = 0.05;
    let e = if u < A { u * u / (2.0 * A) } else { u - A / 2.0 };
    e / (1.0 - A / 2.0)
}

// ----------------------------------------------------------------- peaks --

const PEAK_FIELDS: &[Field] = &[
    Field { name: "height", label: "Height", unit: Unit::Blocks, default: 240.0, min: 0.0, max: 4096.0, help: "The summit's height over Base, in blocks." },
    Field { name: "radius", label: "Radius", unit: Unit::Blocks, default: 700.0, min: 32.0, max: 32000.0, help: "How far its flanks reach, in blocks." },
];

fn default_peaks() -> Vec<Point> {
    vec![Point { x: 0.5, z: 0.5, values: vec![240.0, 700.0] }]
}

/// Version 2's, when none are placed: three summits around the middle,
/// together about two thirds of a terrain of 4,096 blocks.
fn default_peaks_2() -> Vec<Point> {
    vec![Point { x: 0.5, z: 0.45, values: vec![260.0, 1500.0] }, Point { x: 0.3, z: 0.63, values: vec![180.0, 1000.0] }, Point { x: 0.71, z: 0.6, values: vec![200.0, 1100.0] }]
}

/// The summits a Peaks node of `version` stands when none are placed, as
/// a graph writes them.
pub fn implicit_peaks(version: u16) -> serde_json::Value {
    let peaks = if version >= 2 { default_peaks_2() } else { default_peaks() };
    peaks.iter().map(|p| serde_json::json!({ "x": p.x, "z": p.z, "height": p.values[0], "radius": p.values[1] })).collect()
}

const PEAK_FIELDS_2: &[Field] = &[
    Field { name: "height", label: "Height", unit: Unit::Blocks, default: 240.0, min: 0.0, max: 4096.0, help: "The summit's height over Base, in blocks." },
    Field { name: "radius", label: "Radius", unit: Unit::Blocks, default: 1100.0, min: 32.0, max: 32000.0, help: "How far its flanks reach, in blocks." },
];

pub static PEAKS: NodeSpec = NodeSpec {
    id: "mountain.peaks",
    label: "Peaks",
    family: Family::Shape,
    summary: "Summits placed by hand, each with its height and reach: horns with ridges (arêtes) running down from the top.",
    help: "Place the peaks on the viewer; each has its own height and radius. Arêtes is how many main ridges run down from each summit (3 or 4 for a horn like the Matterhorn), Arête strength how deep the faces between them are cut. Where peaks meet, the higher one wins, with a saddle between. Add them to a range or a massif for the mountain everyone must recognise.",
    keywords: &["summit", "horn", "matterhorn", "point", "placed", "hand", "single", "mountain"],
    inputs: &[],
    outputs: &[height_out("The peaks over Base."), MASK_OUT],
    params: &[
        ParamSpec::points("peaks", "Peaks", PEAK_FIELDS, 64, "The summits, placed on the viewer, each with its height and radius."),
        BASE,
        profile(FULL),
        ParamSpec::int("aretes", "Arêtes", 4, 2, 8, "How many main ridges run down from each summit.").section(Section::Shape),
        ParamSpec::float("arete_strength", "Arête strength", Unit::Ratio, 0.7, 0.0, 1.0, "How deep the faces between the ridges are hollowed: 0 a round cone, 1 sharp ridges over deep cirques.").section(Section::Shape),
        sharpness(0.8),
        roughness(0.5),
        detail(120.0),
        WARP,
        ParamSpec::seed(),
    ],
    kernel: Kernel::Point { cpu: peaks_cpu, gpu: None },
    ..NodeSpec::BASE
};

/// Version 2: three summits when none are placed rather than one of 1,400
/// blocks, and a summit placed reaching 1,100 blocks.
pub static PEAKS_2: NodeSpec = NodeSpec {
    version: 2,
    params: &[
        ParamSpec::points("peaks", "Peaks", PEAK_FIELDS_2, 64, "The summits, placed on the viewer, each with its height and radius."),
        BASE,
        profile(FULL),
        ParamSpec::int("aretes", "Arêtes", 4, 2, 8, "How many main ridges run down from each summit.").section(Section::Shape),
        ParamSpec::float("arete_strength", "Arête strength", Unit::Ratio, 0.7, 0.0, 1.0, "How deep the faces between the ridges are hollowed: 0 a round cone, 1 sharp ridges over deep cirques.").section(Section::Shape),
        sharpness(0.8),
        roughness(0.5),
        detail(120.0),
        WARP,
        ParamSpec::seed(),
    ],
    kernel: Kernel::Point { cpu: peaks_2_cpu, gpu: None },
    ..PEAKS
};

fn peaks_cpu(ctx: &Ctx, inputs: &[Option<&[f32]>], out: &mut [Vec<f32>]) {
    peaks_from(ctx, inputs, out, default_peaks, false)
}

/// Version 2 also eases each summit's foot and ridges into the ground and
/// blends summits that meet, where 1 left a ring at the foot and a crease
/// between them.
fn peaks_2_cpu(ctx: &Ctx, inputs: &[Option<&[f32]>], out: &mut [Vec<f32>]) {
    peaks_from(ctx, inputs, out, default_peaks_2, true)
}

/// The larger of `a` and `b` (both from 0), rounded where they are within
/// `k` of each other; nothing added where either is 0.
fn smooth_max(a: f32, b: f32, k: f32) -> f32 {
    let k = k * ease(a.min(b), k);
    if k <= 0.0 {
        return a.max(b);
    }
    let s = (k - (a - b).abs()).max(0.0) / k;
    a.max(b) + s * s * k * 0.25
}

/// 0 at 0, 1 from `w` on, with no kink at either end.
fn ease(t: f32, w: f32) -> f32 {
    let t = (t / w).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn peaks_from(ctx: &Ctx, _: &[Option<&[f32]>], out: &mut [Vec<f32>], defaults: fn() -> Vec<Point>, smooth: bool) {
    let p = ctx.params;
    let seed = ctx.seed;
    let base = p.f("base");
    let size = ctx.space.size as f64;
    let given = p.points("peaks");
    let peaks = if given.is_empty() { defaults() } else { given.to_vec() };
    let wander = p.num("warp") * 0.12;
    let (x0, z0, x1, z1) = bounds(ctx);
    // The peaks reaching this tile.
    let near: Vec<(f64, f64, f32, f64, u32)> = peaks
        .iter()
        .enumerate()
        .map(|(i, pt)| (pt.x * size, pt.z * size, pt.value(0) as f32, pt.value(1), crate::util::mix32(seed ^ i as u32)))
        .filter(|&(px, pz, _, r, _)| {
            let reach = r * (1.0 + wander * 2.0);
            px + reach >= x0 && px - reach <= x1 && pz + reach >= z0 && pz - reach <= z1
        })
        .collect();
    if near.is_empty() {
        out[0].fill(base);
        out[1].fill(0.0);
        return;
    }
    let ridges = p.int("aretes").max(2) as usize;
    let strength = p.f("arete_strength");
    let relief = Relief::new(p.num("detail"), p.num("roughness"), p.num("sharpness"), finest(ctx), seed);
    let roughness = p.f("roughness");
    let warps: Vec<Warp> = near.iter().map(|&(_, _, _, r, s)| Warp::new(r * 0.6, wander * r, s)).collect();
    // Each peak's ridges (arêtes): their direction and length, turned and
    // spread at random.
    let arms: Vec<Vec<(f32, f32, f32)>> = near
        .iter()
        .map(|&(_, _, _, _, s)| {
            let turn = (s & 0xffff) as f32 / 65536.0 * std::f32::consts::TAU;
            (0..ridges)
                .map(|k| {
                    let r = |salt: u32| (crate::util::mix32(s ^ salt ^ (k as u32).wrapping_mul(0x2c1b_3c6d)) & 0xffff) as f32 / 65536.0;
                    let angle = turn + k as f32 * std::f32::consts::TAU / ridges as f32 + (r(1) - 0.5) * 0.6;
                    let (sin, cos) = angle.sin_cos();
                    (cos, sin, 0.95 + 0.3 * r(2))
                })
                .collect()
        })
        .collect();
    for (k, x, z) in samples(ctx) {
        let (mut best, mut mask) = (0.0f32, 0.0f32);
        for (n, &(px, pz, h, r, s)) in near.iter().enumerate() {
            let (wx, wz) = warps[n].at(x, z);
            let (dx, dz) = ((wx - px) as f32 / r as f32, (wz - pz) as f32 / r as f32);
            let dist = dx.hypot(dz);
            if dist >= 1.3 {
                continue;
            }
            // The summit: a cone, lower where the arêtes are strong, so that
            // the faces between them are hollowed into cirques.
            let mut v = p.profile("profile", (1.0 - dist).max(0.0) as f64) as f32 * (1.0 - 0.25 * strength);
            if smooth {
                v *= ease(1.0 - dist, 0.35);
            }
            for &(cx, cz, len) in &arms[n] {
                // Along the ridge, and across it; ridges broaden downhill
                // and wander as they go.
                let t = dx * cx + dz * cz;
                if t < 0.0 || t >= len {
                    continue;
                }
                let across = (dx * cz - dz * cx) + 0.12 * t * noise1(t as f64 * 3.0, s) ;
                let width = 0.1 + 0.45 * t / len;
                let mut along = p.profile("profile", (1.0 - t / len) as f64) as f32;
                if smooth {
                    along *= ease(1.0 - t / len, 0.35);
                }
                let ridge = along * (-(across / width).powi(2)).exp();
                v = if smooth { smooth_max(v, ridge, 0.06) } else { v.max(ridge) };
            }
            let cross = v.min(1.0);
            // The higher peak wins where they meet, with a saddle between
            // (blended over a tenth of the higher one's height in 2).
            best = if smooth { smooth_max(best, h * cross, 0.1 * h.max(1.0)) } else { best.max(h * cross) };
            mask = mask.max(cross);
        }
        if best <= 0.0 {
            out[0][k] = base;
            out[1][k] = 0.0;
            continue;
        }
        let d = relief.at(x, z);
        out[0][k] = base + best * (1.0 + roughness * 0.3 * (d - 0.5) * mask);
        out[1][k] = mask;
    }
}

