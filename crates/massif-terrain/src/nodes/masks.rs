//! Masks: where something is, from 0 to 1 — by height, slope, curvature,
//! facing, light, openness, snow, wetness, distance — and their arithmetic.

use crate::filters::{self, gradient, work_lod};
use crate::kernel::{Ctx, Footprint, Grid, Uniforms};
use crate::noise::Fbm;
use crate::params::Params;
use crate::registry::{Choice, Family, Kernel, NodeSpec, ParamSpec, PortKind, PortSpec, Section, Unit};
use crate::space::Space;

/// The node types of this family, in the library's order.
pub static NODES: &[&NodeSpec] = &[&HEIGHT, &SLOPE, &CURVATURE, &FACING, &EXPOSURE, &OCCLUSION, &SNOW, &WETNESS, &DISTANCE, &REGION, &THRESHOLD, &INVERT, &EXPAND];

const RELIEF: PortSpec = PortSpec::new("height", "Height", PortKind::Height, "The relief to measure.");
const MASK_IN: PortSpec = PortSpec::new("mask", "Mask", PortKind::Mask, "The mask to work on.");

const fn mask_out(help: &'static str) -> PortSpec {
    PortSpec::new("mask", "Mask", PortKind::Mask, help)
}

pub(crate) fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    if (b - a).abs() < 1e-6 {
        return if x >= a { 1.0 } else { 0.0 };
    }
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Each sample of the kernel's tile, with its index and its absolute
/// sample coordinates.
fn tile<'a>(ctx: &'a Ctx<'a>) -> impl Iterator<Item = (usize, i32, i32)> + 'a {
    let w = ctx.rect.w as usize;
    (0..ctx.rect.area()).map(move |k| (k, ctx.rect.x + (k % w) as i32, ctx.rect.z + (k / w) as i32))
}

/// The slope in degrees of `g` at `(x, z)`.
fn slope_deg(g: &Grid, x: i32, z: i32) -> f32 {
    let (dx, dz) = gradient(g, x, z);
    (dx * dx + dz * dz).sqrt().atan().to_degrees()
}

// ---------------------------------------------------------------- height --

pub static HEIGHT: NodeSpec = NodeSpec {
    id: "mask.height",
    label: "Height",
    family: Family::Mask,
    summary: "Where the ground lies between two heights: 1 from From to To, fading over Softness on either side.",
    help: "Picks bands of altitude: the snowy summits (From high, To at the top), the low ground by the sea, a band of forest. Heights are in blocks, as the relief's; Softness fades the edges so that what is painted through it mixes.",
    keywords: &["altitude", "elevation", "band", "select", "range"],
    inputs: &[RELIEF],
    outputs: &[mask_out("1 between From and To.")],
    params: &[
        ParamSpec::float("from", "From", Unit::Blocks, 90.0, -2048.0, 4096.0, "The bottom of the band, in blocks.").soft(-64.0, 320.0),
        ParamSpec::float("to", "To", Unit::Blocks, 200.0, -2048.0, 4096.0, "The top of the band, in blocks.").soft(-64.0, 320.0),
        ParamSpec::float("softness", "Softness", Unit::Blocks, 10.0, 0.0, 1024.0, "How far the edges fade, in blocks.").soft(0.0, 60.0),
    ],
    kernel: Kernel::Point { cpu: height_cpu, gpu: Some(&HEIGHT_GPU) },
    ..NodeSpec::BASE
};

fn height_cpu(ctx: &Ctx, inputs: &[Option<&[f32]>], out: &mut [Vec<f32>]) {
    let h = inputs[0].expect("the band has its input");
    // The settings read once, not by name for every sample.
    let p = ctx.params;
    let (from, to, soft) = (p.f("from"), p.f("to"), p.f("softness").max(1e-3) * 0.5);
    for (o, &v) in out[0].iter_mut().zip(h) {
        *o = smoothstep(from - soft, from + soft, v) * (1.0 - smoothstep(to - soft, to + soft, v));
    }
}

static HEIGHT_GPU: crate::kernel::GpuKernel = crate::kernel::GpuKernel {
    name: "mask.height",
    source: include_str!("wgsl/height_band.wgsl"),
    uniforms: |ctx, _| {
        let p = ctx.params;
        let soft = p.f("softness").max(1e-3) * 0.5;
        Uniforms::default().f32(p.f("from")).f32(p.f("to")).f32(soft).finish()
    },
};

// ----------------------------------------------------------------- slope --

pub static SLOPE: NodeSpec = NodeSpec {
    id: "mask.slope",
    label: "Slope",
    family: Family::Mask,
    summary: "Where the ground is steep: 0 below From degrees, 1 above To, a smooth step between (and back to 0 above Upper, when set).",
    help: "Picks slopes by their steepness: cliffs for rock, gentle ground for grass and snow (inverted). Upper keeps only a band of slopes (scree between 30° and 40°, say). The slope is measured between neighbouring samples, so a coarse preview shows slopes a little gentler than the final build.",
    keywords: &["steep", "cliff", "gradient", "angle"],
    inputs: &[RELIEF],
    outputs: &[mask_out("1 where it is steep.")],
    params: &[
        ParamSpec::float("from", "From", Unit::Degrees, 25.0, 0.0, 90.0, "Slopes gentler than this are 0."),
        ParamSpec::float("to", "To", Unit::Degrees, 45.0, 0.0, 90.0, "Slopes steeper than this are 1."),
        ParamSpec::float("upper", "Upper", Unit::Degrees, 90.0, 0.0, 90.0, "Slopes steeper than this are 0 again (90: none).").section(Section::Advanced),
    ],
    kernel: Kernel::Local { cpu: slope_cpu, gpu: None, footprint: |_: &Params, lod, _| Footprint { lod, halo: 1, map: None } },
    ..NodeSpec::BASE
};

fn slope_cpu(ctx: &Ctx, inputs: &[Option<&Grid>], out: &mut [Vec<f32>]) {
    let h = inputs[0].expect("slope has its input");
    let p = ctx.params;
    let (from, to, upper) = (p.f("from"), p.f("to"), p.f("upper"));
    let width = (to - from).abs().max(1.0);
    for (k, x, z) in tile(ctx) {
        let deg = slope_deg(h, x, z);
        let rise = smoothstep(from, to, deg);
        out[0][k] = if upper < 90.0 { rise * (1.0 - smoothstep(upper, upper + width, deg)) } else { rise };
    }
}

// ------------------------------------------------------------- curvature --

const CURVATURE_MODES: &[Choice] = &[
    Choice { value: "convex", label: "Ridges", help: "Where the ground bulges: crests, ridges, the edges of cliffs." },
    Choice { value: "concave", label: "Hollows", help: "Where the ground hollows: valleys, gullies, the feet of slopes." },
    Choice { value: "both", label: "Both", help: "0.5 on even ground, toward 1 in hollows and toward 0 on ridges." },
];

pub static CURVATURE: NodeSpec = NodeSpec {
    id: "mask.curvature",
    label: "Curvature",
    family: Family::Mask,
    summary: "Where the ground bulges into ridges or hollows into valleys, at the scale asked for.",
    help: "Compares the relief with its own smoothing over Scale blocks: higher than its surroundings is a ridge, lower a hollow. A small scale finds gullies and crests, a large one valleys and spurs. Sensitivity says how slight a bulge or hollow reaches 1. Ridges take rock and wind, hollows soil, water and snow drifts.",
    keywords: &["convex", "concave", "ridges", "hollows", "valleys", "crests", "gullies"],
    inputs: &[RELIEF],
    outputs: &[mask_out("1 on ridges or in hollows, as the mode says.")],
    params: &[
        ParamSpec::choice("mode", "Mode", CURVATURE_MODES, "convex", "Ridges, hollows, or both."),
        ParamSpec::float("scale", "Scale", Unit::Blocks, 32.0, 2.0, 8192.0, "The size of the ridges and hollows looked for, in blocks.").soft(4.0, 512.0),
        ParamSpec::float("sensitivity", "Sensitivity", Unit::Ratio, 0.5, 0.0, 1.0, "How slight a bulge or a hollow is enough to reach 1."),
    ],
    kernel: Kernel::Local { cpu: curvature_cpu, gpu: None, footprint: curvature_footprint },
    ..NodeSpec::BASE
};

/// The Gaussian's deviation in blocks for a scale.
fn sigma_of(scale: f64) -> f64 {
    scale * 0.5
}

fn curvature_footprint(p: &Params, lod: i8, _: usize) -> Footprint {
    let s = sigma_of(p.num("scale"));
    let work = work_lod(lod, s, 6.0);
    let reach = (3.0 * s / Space::spacing(work)).ceil() as u32;
    Footprint { lod: work, halo: reach + 2, map: None }
}

/// How far below its smoothing each sample lies (hollows positive), at
/// the level `src` holds.
fn hollowness(src: &Grid, sigma_blocks: f64) -> Grid {
    let blurred = filters::blur(src, sigma_blocks / Space::spacing(src.lod));
    let rect = blurred.rect;
    let mut data = Vec::with_capacity(rect.area());
    for z in rect.z..rect.z1() {
        for x in rect.x..rect.x1() {
            data.push(blurred.at(x, z) - src.at(x, z));
        }
    }
    Grid::new(src.lod, rect, data)
}

fn curvature_cpu(ctx: &Ctx, inputs: &[Option<&Grid>], out: &mut [Vec<f32>]) {
    let src = inputs[0].expect("curvature has its input");
    let p = ctx.params;
    let scale = p.num("scale");
    let diff = hollowness(src, sigma_of(scale));
    filters::resample(ctx, &diff, &mut out[0]);
    let full = (scale * 0.1 * (1.0 - p.num("sensitivity")) + 0.5) as f32;
    let mode = p.choice("mode");
    for v in out[0].iter_mut() {
        *v = match mode {
            "concave" => smoothstep(0.0, full, *v),
            "both" => 0.5 + 0.5 * (*v / full).clamp(-1.0, 1.0),
            _ => smoothstep(0.0, full, -*v),
        };
    }
}

// ---------------------------------------------------------------- facing --

pub static FACING: NodeSpec = NodeSpec {
    id: "mask.facing",
    label: "Facing",
    family: Family::Mask,
    summary: "Where slopes face a direction: 1 on slopes turned toward it, fading within Spread degrees, 0 on flat ground.",
    help: "Direction is where the slopes look to (0 east, 90 south, 180 west, 270 north). North-facing slopes keep snow and moss in the northern hemisphere, south-facing ones are dry and sunny; slopes facing the prevailing wind take its rain. Ground flatter than Min slope counts as facing nowhere.",
    keywords: &["aspect", "orientation", "north", "south", "sunny", "shady", "exposure"],
    inputs: &[RELIEF],
    outputs: &[mask_out("1 on slopes facing Direction.")],
    params: &[
        ParamSpec::float("direction", "Direction", Unit::Degrees, 270.0, -360.0, 360.0, "Where the slopes look to, in degrees (0 east, 90 south, 270 north)."),
        ParamSpec::float("spread", "Spread", Unit::Degrees, 90.0, 1.0, 180.0, "How far from Direction a slope still counts, in degrees."),
        ParamSpec::float("min_slope", "Min slope", Unit::Degrees, 5.0, 0.0, 45.0, "Ground flatter than this faces nowhere.").section(Section::Advanced),
    ],
    kernel: Kernel::Local { cpu: facing_cpu, gpu: None, footprint: |_: &Params, lod, _| Footprint { lod, halo: 1, map: None } },
    ..NodeSpec::BASE
};

/// The angular distance between two angles, in degrees (0 to 180).
fn angle_between(a: f32, b: f32) -> f32 {
    let d = (a - b).rem_euclid(360.0);
    d.min(360.0 - d)
}

fn facing_cpu(ctx: &Ctx, inputs: &[Option<&Grid>], out: &mut [Vec<f32>]) {
    let h = inputs[0].expect("facing has its input");
    let p = ctx.params;
    let (dir, spread, min) = (p.f("direction"), p.f("spread"), p.f("min_slope"));
    for (k, x, z) in tile(ctx) {
        let (dx, dz) = gradient(h, x, z);
        let slope = (dx * dx + dz * dz).sqrt().atan().to_degrees();
        // The way the slope looks: downhill.
        let aspect = (-dz).atan2(-dx).to_degrees();
        let towards = 1.0 - smoothstep(0.0, spread, angle_between(aspect, dir));
        out[0][k] = towards * smoothstep(min * 0.5, min.max(0.01), slope);
    }
}

// -------------------------------------------------------------- exposure --

pub static EXPOSURE: NodeSpec = NodeSpec {
    id: "mask.exposure",
    label: "Sunlight",
    family: Family::Mask,
    summary: "How much sunlight the ground takes from a sun at a given direction and height: 1 facing it, 0 turned away.",
    help: "Azimuth is where the sun stands (0 east, 90 south, 180 west), Elevation how high above the horizon. Flat ground takes the sine of the elevation. Sunlit slopes dry out and lose their snow first; shaded ones keep moss, ice and forests that like the cold.",
    keywords: &["sun", "light", "shade", "insolation", "lambert", "exposure"],
    inputs: &[RELIEF],
    outputs: &[mask_out("The share of full sunlight.")],
    params: &[
        ParamSpec::float("azimuth", "Azimuth", Unit::Degrees, 90.0, -360.0, 360.0, "Where the sun stands, in degrees (0 east, 90 south)."),
        ParamSpec::float("elevation", "Elevation", Unit::Degrees, 35.0, 0.0, 90.0, "How high the sun stands above the horizon, in degrees."),
    ],
    kernel: Kernel::Local { cpu: exposure_cpu, gpu: None, footprint: |_: &Params, lod, _| Footprint { lod, halo: 1, map: None } },
    ..NodeSpec::BASE
};

fn exposure_cpu(ctx: &Ctx, inputs: &[Option<&Grid>], out: &mut [Vec<f32>]) {
    let h = inputs[0].expect("sunlight has its input");
    let p = ctx.params;
    let (az, el) = (p.f("azimuth").to_radians(), p.f("elevation").to_radians());
    let sun = [el.cos() * az.cos(), el.sin(), el.cos() * az.sin()];
    for (k, x, z) in tile(ctx) {
        let (dx, dz) = gradient(h, x, z);
        let l = (dx * dx + 1.0 + dz * dz).sqrt();
        out[0][k] = ((-dx * sun[0] + sun[1] - dz * sun[2]) / l).max(0.0);
    }
}

// ------------------------------------------------------------- occlusion --

pub static OCCLUSION: NodeSpec = NodeSpec {
    id: "mask.occlusion",
    label: "Openness",
    family: Family::Mask,
    summary: "How open to the sky the ground is: 1 on summits and plains, lower in gorges, gullies and at the feet of cliffs.",
    help: "Looks around each place in Directions directions up to Radius blocks, and takes how high the horizon rises. Narrow valleys, crevices and the feet of walls are dark; the dark is where moss, shade plants and old snow keep. Wide radii are worked at a coarser level.",
    keywords: &["ambient occlusion", "sky", "shade", "crevices", "gorges", "openness"],
    inputs: &[RELIEF],
    outputs: &[mask_out("1 open to the sky, lower where the horizon rises.")],
    params: &[
        ParamSpec::float("radius", "Radius", Unit::Blocks, 64.0, 2.0, 4096.0, "How far around each place the horizon is looked for, in blocks.").soft(4.0, 512.0),
        ParamSpec::int("directions", "Directions", 8, 4, 32, "How many directions are looked in.").section(Section::Advanced),
    ],
    kernel: Kernel::Local { cpu: occlusion_cpu, gpu: None, footprint: occlusion_footprint },
    ..NodeSpec::BASE
};

fn occlusion_footprint(p: &Params, lod: i8, _: usize) -> Footprint {
    let r = p.num("radius");
    let work = work_lod(lod, r, 24.0);
    Footprint { lod: work, halo: (r / Space::spacing(work)).ceil() as u32 + 3, map: None }
}

fn occlusion_cpu(ctx: &Ctx, inputs: &[Option<&Grid>], out: &mut [Vec<f32>]) {
    let src = inputs[0].expect("openness has its input");
    let p = ctx.params;
    let spacing = Space::spacing(src.lod) as f32;
    let steps = (p.num("radius") / Space::spacing(src.lod)).ceil().max(1.0) as i32;
    let dirs = p.int("directions").max(1) as usize;
    let rays: Vec<(f32, f32)> = (0..dirs).map(|d| (d as f32 * std::f32::consts::TAU / dirs as f32).sin_cos()).map(|(s, c)| (c, s)).collect();
    // Worked over the samples the tile covers at the working level, then
    // resampled.
    let rect = ctx.rect.at_lod(ctx.lod, src.lod).expand(2);
    let mut data = Vec::with_capacity(rect.area());
    for z in rect.z..rect.z1() {
        for x in rect.x..rect.x1() {
            let h0 = src.at(x, z);
            let mut open = 0.0f32;
            for &(cx, cz) in &rays {
                let mut horizon = 0.0f32;
                for s in 1..=steps {
                    let (u, v) = (x as f64 + (cx * s as f32) as f64, z as f64 + (cz * s as f32) as f64);
                    let rise = (src.bilinear(u, v) - h0) / (s as f32 * spacing);
                    horizon = horizon.max(rise);
                }
                // The share of the sky's half above the horizon.
                open += 1.0 - horizon.atan() / std::f32::consts::FRAC_PI_2;
            }
            data.push(open / dirs as f32);
        }
    }
    filters::resample(ctx, &Grid::new(src.lod, rect, data), &mut out[0]);
}

// ------------------------------------------------------------------ snow --

pub static SNOW: NodeSpec = NodeSpec {
    id: "mask.snow",
    label: "Snow",
    family: Family::Mask,
    summary: "Where snow lies: above a snow line, lower on slopes facing north and in hollows where it drifts, never on slopes too steep to hold it.",
    help: "Line is the height above which snow lies on open ground, Softness how gradually it fades in. North bias lowers the line on north-facing slopes (the shady side), Drift fills hollows, Breakup frays the edge into patches. Max slope keeps cliffs bare. Depth, when above 0, also raises the Height output by the snow's depth.",
    keywords: &["snow", "snowline", "ice", "winter", "glacier", "drift", "cover"],
    inputs: &[RELIEF],
    outputs: &[mask_out("1 under snow."), PortSpec::new("height", "Height", PortKind::Height, "The relief with the snow's depth on it.")],
    params: &[
        ParamSpec::float("line", "Line", Unit::Blocks, 180.0, -2048.0, 4096.0, "The height above which snow lies on open ground, in blocks.").soft(-64.0, 320.0).drivable(),
        ParamSpec::float("softness", "Softness", Unit::Blocks, 20.0, 0.0, 512.0, "How gradually the snow fades in around the line, in blocks.").soft(0.0, 100.0),
        ParamSpec::float("max_slope", "Max slope", Unit::Degrees, 40.0, 0.0, 90.0, "Slopes steeper than this stay bare."),
        ParamSpec::float("north_bias", "North bias", Unit::Blocks, 20.0, 0.0, 512.0, "How much lower the line comes on north-facing slopes, in blocks.").soft(0.0, 100.0).section(Section::Shape),
        ParamSpec::float("drift", "Drift", Unit::Ratio, 0.5, 0.0, 1.0, "How much snow gathers in hollows.").section(Section::Shape),
        ParamSpec::float("breakup", "Breakup", Unit::Ratio, 0.3, 0.0, 1.0, "How much the snow's edge frays into patches.").section(Section::Detail),
        ParamSpec::float("depth", "Depth", Unit::Blocks, 0.0, 0.0, 64.0, "How deep the snow is on the Height output, in blocks.").section(Section::Detail),
        ParamSpec::seed(),
    ],
    kernel: Kernel::Local { cpu: snow_cpu, gpu: None, footprint: |_: &Params, lod, _| Footprint { lod, halo: (24.0 / Space::spacing(lod)).ceil() as u32 + 1, map: None } },
    ..NodeSpec::BASE
};

fn snow_cpu(ctx: &Ctx, inputs: &[Option<&Grid>], out: &mut [Vec<f32>]) {
    let h = inputs[0].expect("snow has its input");
    let p = ctx.params;
    let hollow = hollowness(h, 8.0);
    let soft = p.f("softness").max(1e-3) * 0.5;
    let (max_slope, bias, drift, breakup, depth) = (p.f("max_slope"), p.f("north_bias"), p.f("drift"), p.f("breakup"), p.f("depth"));
    let fray = Fbm::new(48.0, 3, 0.5, ctx.seed);
    for (k, x, z) in tile(ctx) {
        let v = h.at(x, z);
        let (dx, dz) = gradient(h, x, z);
        let slope = (dx * dx + dz * dz).sqrt().atan().to_degrees();
        // North-facing: downhill toward −z.
        let len = (dx * dx + dz * dz).sqrt().max(1e-6);
        let north = (dz / len) * smoothstep(2.0, 10.0, slope);
        let (wx, wz) = ctx.world(x, z);
        let effective = v + bias * north.max(0.0) + drift * 2.0 * hollow.at(x, z).max(0.0) + breakup * 25.0 * fray.at(wx, wz);
        let line = ctx.num_at("line", k);
        let m = smoothstep(line - soft, line + soft, effective) * (1.0 - smoothstep(max_slope - 4.0, max_slope + 4.0, slope));
        out[0][k] = m;
        out[1][k] = v + depth * m;
    }
}

// --------------------------------------------------------------- wetness --

pub static WETNESS: NodeSpec = NodeSpec {
    id: "mask.wetness",
    label: "Wetness",
    family: Family::Mask,
    summary: "Where the ground stays wet: where much water gathers and it is flat (with a Flow mask), or in flat hollows.",
    help: "With a Flow mask from erosion connected, this is the topographic wetness index: the more water flows through a place and the flatter it is, the wetter. Without one, flat hollows of Scale blocks count as wet. Wet ground takes moss, mud, reeds, swamps and dense forest.",
    keywords: &["wet", "moisture", "twi", "swamp", "marsh", "soil", "water"],
    inputs: &[RELIEF, PortSpec::new("flow", "Flow", PortKind::Mask, "How much water flows through each place, from erosion (hollows decide when unconnected).").optional()],
    outputs: &[mask_out("1 where the ground stays wet.")],
    params: &[
        ParamSpec::float("scale", "Scale", Unit::Blocks, 32.0, 2.0, 512.0, "The size of the hollows that count, in blocks (without Flow).").soft(4.0, 256.0),
        ParamSpec::float("sensitivity", "Sensitivity", Unit::Ratio, 0.5, 0.0, 1.0, "How little water or hollowing is enough to count as wet."),
    ],
    kernel: Kernel::Local { cpu: wetness_cpu, gpu: None, footprint: wetness_footprint },
    ..NodeSpec::BASE
};

fn wetness_footprint(p: &Params, lod: i8, input: usize) -> Footprint {
    if input == 1 {
        return Footprint { lod, halo: 0, map: None };
    }
    Footprint { lod, halo: (3.0 * sigma_of(p.num("scale")) / Space::spacing(lod)).ceil() as u32 + 1, map: None }
}

fn wetness_cpu(ctx: &Ctx, inputs: &[Option<&Grid>], out: &mut [Vec<f32>]) {
    let h = inputs[0].expect("wetness has its relief");
    let p = ctx.params;
    let sensitivity = p.f("sensitivity");
    let hollow = inputs[1].is_none().then(|| hollowness(h, sigma_of(p.num("scale"))));
    let full = (p.f("scale") * 0.05 * (1.0 - sensitivity) + 0.3).max(0.1);
    for (k, x, z) in tile(ctx) {
        let slope = slope_deg(h, x, z).max(1.0);
        out[0][k] = match (inputs[1], &hollow) {
            (Some(flow), _) => {
                let twi = ((flow.at(x, z).max(0.0) * 1000.0 + 1.0) / slope.to_radians().tan()).ln();
                (twi / (11.0 - 5.0 * sensitivity)).clamp(0.0, 1.0)
            }
            (None, Some(hl)) => smoothstep(0.0, full, hl.at(x, z)) * (1.0 - smoothstep(4.0, 20.0, slope)),
            (None, None) => 0.0,
        };
    }
}

// -------------------------------------------------------------- distance --

pub static DISTANCE: NodeSpec = NodeSpec {
    id: "mask.distance",
    label: "Distance",
    family: Family::Mask,
    summary: "How far each place lies from where a mask is: 1 on the mask, fading to 0 Reach blocks away, and the distance itself in blocks.",
    help: "Feed it where something is — the sea, rivers, a road, a painted area — and get a band around it: beaches and reeds by the water, a margin along a cliff, forests thinning away from rivers. Threshold says where the mask counts as there. Worked over the whole terrain at the simulations' resolution.",
    keywords: &["distance", "proximity", "near", "far", "buffer", "margin", "shore", "band"],
    inputs: &[MASK_IN],
    outputs: &[mask_out("1 on the mask, 0 Reach blocks from it."), PortSpec::new("distance", "Distance", PortKind::Height, "The distance to the mask, in blocks.")],
    params: &[
        ParamSpec::float("threshold", "Threshold", Unit::Ratio, 0.5, 0.0, 1.0, "Where the mask counts as there."),
        ParamSpec::float("reach", "Reach", Unit::Blocks, 200.0, 1.0, 65536.0, "How far from the mask the first output fades to 0, in blocks.").soft(4.0, 2000.0),
    ],
    kernel: Kernel::Global { cpu: distance_cpu, gpu: None, carry: &[None, None] },
    ..NodeSpec::BASE
};

fn distance_cpu(ctx: &Ctx, inputs: &[Option<&Grid>], _: &(dyn Fn() -> bool + Sync)) -> Option<Vec<Vec<f32>>> {
    let m = inputs[0].expect("distance has its mask");
    let p = ctx.params;
    let t = p.f("threshold");
    let (n_x, n_z) = (m.rect.w as usize, m.rect.h as usize);
    let spacing = ctx.spacing() as f32;
    let d = filters::distance(n_x, n_z, |k| m.data[k] >= t);
    let reach = p.f("reach");
    let far = reach * 4.0;
    let blocks: Vec<f32> = d.iter().map(|v| if *v == f32::MAX { far } else { (v * spacing).min(far) }).collect();
    let near = blocks.iter().map(|b| 1.0 - (b / reach).clamp(0.0, 1.0)).collect();
    Some(vec![near, blocks])
}

// ---------------------------------------------------------------- region --

const KEEPS: &[Choice] = &[
    Choice { value: "floor", label: "Floor", help: "The bottom of the basin only, its lowest Floor share." },
    Choice { value: "inside", label: "Inside", help: "The floor and the inner walls, up to the crest." },
    Choice { value: "rim", label: "Rim", help: "A band Rim width wide along the crest, over both its walls." },
    Choice { value: "outside", label: "Outside", help: "Everything beyond the crest." },
];

pub static REGION: NodeSpec = NodeSpec {
    id: "mask.region",
    label: "Region",
    family: Family::Mask,
    summary: "The basin around its seeds, grown up to the crest that rings it: its floor, its inside, its rim or what lies outside.",
    help: "Place a seed or more on the viewer, in a crater, a caldera, a valley or a hollow: the region grows from them up to the surrounding crest, as water rising from the seeds would fill it up to the rim's lowest saddle, then up the walls to the crest, so it follows the basin's real outline rather than a circle. Gullies and notches narrower than Rim width do not cut the rim. Keep says what the mask covers; Fade softens its edge (0 sharp). Worked over the whole terrain at the simulations' resolution.",
    keywords: &["region", "basin", "watershed", "crater", "caldera", "valley", "hollow", "rim", "crest", "floor", "fill", "catchment"],
    inputs: &[RELIEF],
    outputs: &[mask_out("1 on the part of the basin kept, 0 elsewhere.")],
    params: &[
        ParamSpec::points("seeds", "Seeds", &[], 8, "Where the region grows from, placed on the viewer: one in each basin wanted."),
        ParamSpec::choice("keep", "Keep", KEEPS, "inside", "What the mask covers."),
        ParamSpec::float("fade", "Fade", Unit::Blocks, 8.0, 0.0, 4096.0, "How far the edge fades, in blocks (0 sharp).").soft(0.0, 256.0),
        ParamSpec::float("rim_width", "Rim width", Unit::Blocks, 48.0, 1.0, 4096.0, "How wide the Rim band is, across the crest, in blocks.").soft(2.0, 512.0),
        ParamSpec::float("floor", "Floor share", Unit::Ratio, 0.25, 0.0, 1.0, "How much of the basin's depth, from its bottom, counts as its Floor.").section(Section::Shape),
    ],
    kernel: Kernel::Global { cpu: region_cpu, gpu: None, carry: &[None] },
    ..NodeSpec::BASE
};

/// A height for the flood's queue, lowest first, then first come.
#[derive(PartialEq)]
struct Level(f32, u32, u32);
impl Eq for Level {}
impl PartialOrd for Level {
    fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for Level {
    fn cmp(&self, o: &Self) -> std::cmp::Ordering {
        o.0.total_cmp(&self.0).then(o.1.cmp(&self.1))
    }
}

/// Which samples of a relief `n_x` × `n_z` belong to the basins of `seeds`
/// (sample indices), `width` samples being the scale of the basin's rim
/// (the Rim width): the relief is first closed and smoothed at that scale,
/// so that gullies and notches narrower than the rim no longer cut it; the
/// water rising from each seed fills its basin up to the pour point, the
/// lowest saddle of that smoothed rim; and the basin is that lake and all
/// that rises from it without going down, so it stops at the crest that
/// rings it, its outer slopes left out. Its outline is then smoothed at the
/// rim's scale and its holes filled: one closed piece around each seed.
pub fn basin(h: &[f32], n_x: usize, n_z: usize, seeds: &[usize], width: f32) -> Vec<bool> {
    use std::collections::BinaryHeap;
    let n = n_x * n_z;
    let r = ((width * 0.5).round() as usize).clamp(1, n_x.max(n_z) / 4 + 1);
    // Closed (a gully narrower than the rim filled), then smoothed.
    let closed = running(&running(h, n_x, n_z, r, true), n_x, n_z, r, false);
    let s = box_blur(&box_blur(&closed, n_x, n_z, r.div_ceil(2)), n_x, n_z, r.div_ceil(2));
    let neighbours = |k: usize| {
        let (x, z) = (k % n_x, k / n_x);
        [(x > 0).then(|| k - 1), (x + 1 < n_x).then(|| k + 1), (z > 0).then(|| k - n_x), (z + 1 < n_z).then(|| k + n_x)].into_iter().flatten()
    };
    // Water rising from the seeds and from the terrain's edges at once,
    // each sample taken by the first to reach it at the level it fills
    // at: the lowest level where the two meet is the pour point, and the
    // lake all the seeds' water stands under below it (what spills past
    // the pour point beyond the rim is left out).
    // 0 not reached yet, 1 the seeds', 2 the edges'.
    let mut label = vec![0u8; n];
    let mut filled = vec![0.0f32; n];
    let mut queue = BinaryHeap::new();
    let mut order = 0u32;
    for &k in seeds {
        if k < n && label[k] == 0 {
            label[k] = 1;
            filled[k] = s[k];
            queue.push(Level(s[k], order, k as u32));
            order += 1;
        }
    }
    for k in 0..n {
        let (x, z) = (k % n_x, k / n_x);
        if (x == 0 || z == 0 || x + 1 == n_x || z + 1 == n_z) && label[k] == 0 {
            label[k] = 2;
            filled[k] = s[k];
            queue.push(Level(s[k], order, k as u32));
            order += 1;
        }
    }
    let mut pour = f32::INFINITY;
    while let Some(Level(level, _, k)) = queue.pop() {
        let k = k as usize;
        for m in neighbours(k) {
            if label[m] == 0 {
                label[m] = label[k];
                filled[m] = s[m].max(level);
                queue.push(Level(filled[m], order, m as u32));
                order += 1;
            } else if label[m] != label[k] {
                pour = pour.min(level.max(filled[m]));
            }
        }
    }
    let mut inside: Vec<bool> = (0..n).map(|k| label[k] == 1 && filled[k] < pour).collect();
    for &k in seeds {
        if k < n {
            inside[k] = true;
        }
    }
    let mut climb: Vec<usize> = (0..n).filter(|&k| inside[k]).collect();
    // Up from the lakes, never down: the walls, to the crest.
    while let Some(k) = climb.pop() {
        for m in neighbours(k) {
            if !inside[m] && s[m] >= s[k] {
                inside[m] = true;
                climb.push(m);
            }
        }
    }
    // The outline opened (a tongue narrower than the rim, climbing an
    // outer ridge, cut off) and smoothed at the rim's scale; a basin
    // narrower than its rim keeps its own outline.
    let hard: Vec<f32> = inside.iter().map(|&i| if i { 1.0 } else { 0.0 }).collect();
    let opened = running(&running(&hard, n_x, n_z, r, false), n_x, n_z, r, true);
    let opened = if seeds.iter().any(|&k| k < n && opened[k] > 0.5) { opened } else { hard };
    let soft = box_blur(&box_blur(&opened, n_x, n_z, r.div_ceil(2)), n_x, n_z, r.div_ceil(2));
    let smooth: Vec<bool> = soft.iter().map(|&v| v >= 0.5).collect();
    // A basin the smoothing takes away from its seeds keeps its own outline.
    let smooth = if seeds.iter().any(|&k| k < n && smooth[k]) { smooth } else { inside.clone() };
    // One piece around each seed: what the seeds reach, its holes filled
    // (what the terrain's edges do not reach).
    let mut kept = vec![false; n];
    let mut stack: Vec<usize> = seeds.iter().copied().filter(|&k| k < n && smooth[k]).collect();
    for &k in &stack {
        kept[k] = true;
    }
    while let Some(k) = stack.pop() {
        for m in neighbours(k) {
            if smooth[m] && !kept[m] {
                kept[m] = true;
                stack.push(m);
            }
        }
    }
    let mut out = vec![false; n];
    let mut stack: Vec<usize> = (0..n).filter(|&k| {
        let (x, z) = (k % n_x, k / n_x);
        (x == 0 || z == 0 || x + 1 == n_x || z + 1 == n_z) && !kept[k]
    }).collect();
    for &k in &stack {
        out[k] = true;
    }
    while let Some(k) = stack.pop() {
        for m in neighbours(k) {
            if !kept[m] && !out[m] {
                out[m] = true;
                stack.push(m);
            }
        }
    }
    out.into_iter().map(|o| !o).collect()
}

/// The highest (or lowest) of each sample's square of `2r + 1` samples a
/// side, edges held: two passes of a running extreme (van Herk), in time
/// independent of `r`.
fn running(v: &[f32], n_x: usize, n_z: usize, r: usize, max: bool) -> Vec<f32> {
    let pick = |a: f32, b: f32| if max { a.max(b) } else { a.min(b) };
    let line = |src: &[f32], len: usize, out: &mut Vec<f32>| {
        // Blocks of 2r + 1, their running extremes from either end.
        let w = 2 * r + 1;
        let at = |i: isize| src[i.clamp(0, len as isize - 1) as usize];
        let total = len + 2 * r;
        let mut fwd = vec![0.0f32; total];
        let mut bwd = vec![0.0f32; total];
        for i in 0..total {
            let v = at(i as isize - r as isize);
            fwd[i] = if i % w == 0 { v } else { pick(fwd[i - 1], v) };
        }
        for i in (0..total).rev() {
            let v = at(i as isize - r as isize);
            bwd[i] = if i % w == w - 1 || i + 1 == total { v } else { pick(bwd[i + 1], v) };
        }
        out.clear();
        out.extend((0..len).map(|i| pick(bwd[i], fwd[i + 2 * r])));
    };
    let mut rows = vec![0.0f32; v.len()];
    let mut buf = Vec::new();
    for z in 0..n_z {
        line(&v[z * n_x..][..n_x], n_x, &mut buf);
        rows[z * n_x..][..n_x].copy_from_slice(&buf);
    }
    let mut out = vec![0.0f32; v.len()];
    let mut col = vec![0.0f32; n_z];
    for x in 0..n_x {
        for z in 0..n_z {
            col[z] = rows[z * n_x + x];
        }
        line(&col, n_z, &mut buf);
        for z in 0..n_z {
            out[z * n_x + x] = buf[z];
        }
    }
    out
}

/// The mean of each sample's square of `2r + 1` samples a side, edges held.
fn box_blur(v: &[f32], n_x: usize, n_z: usize, r: usize) -> Vec<f32> {
    let line = |src: &[f32], len: usize, out: &mut Vec<f32>| {
        let mut sums = vec![0.0f64; len + 1];
        for i in 0..len {
            sums[i + 1] = sums[i] + src[i] as f64;
        }
        out.clear();
        out.extend((0..len).map(|i| {
            let (a, b) = (i as isize - r as isize, i + r);
            // Held edges: the samples beyond count as the end ones.
            let lo = a.max(0) as usize;
            let hi = b.min(len - 1);
            let extra = (-a).max(0) as f64 * src[0] as f64 + (b.saturating_sub(len - 1)) as f64 * src[len - 1] as f64;
            ((sums[hi + 1] - sums[lo] + extra) / (2 * r + 1) as f64) as f32
        }));
    };
    let mut rows = vec![0.0f32; v.len()];
    let mut buf = Vec::new();
    for z in 0..n_z {
        line(&v[z * n_x..][..n_x], n_x, &mut buf);
        rows[z * n_x..][..n_x].copy_from_slice(&buf);
    }
    let mut out = vec![0.0f32; v.len()];
    let mut col = vec![0.0f32; n_z];
    for x in 0..n_x {
        for z in 0..n_z {
            col[z] = rows[z * n_x + x];
        }
        line(&col, n_z, &mut buf);
        for z in 0..n_z {
            out[z * n_x + x] = buf[z];
        }
    }
    out
}

/// What a Region keeps of its basin: Keep's value, the Floor share, the
/// Rim width and the Fade in blocks, and the blocks between samples.
#[derive(Debug, Clone, Copy)]
pub struct Keep<'a> {
    pub keep: &'a str,
    pub floor: f32,
    pub rim: f32,
    pub fade: f32,
    pub spacing: f32,
}

/// What the Keep setting covers, from the basin.
pub fn region_keep(h: &[f32], n_x: usize, n_z: usize, inside: &[bool], k: Keep) -> Vec<f32> {
    let Keep { keep, floor, rim, fade, spacing } = k;
    let n = n_x * n_z;
    // The basin's edge: inside samples beside one outside.
    let edge = |k: usize| {
        let (x, z) = (k % n_x, k / n_x);
        inside[k] && ((x > 0 && !inside[k - 1]) || (x + 1 < n_x && !inside[k + 1]) || (z > 0 && !inside[k - n_x]) || (z + 1 < n_z && !inside[k + n_x]))
    };
    // How far inside the kept part each sample lies, in blocks (negative
    // outside it).
    let signed: Vec<f32> = if keep == "rim" {
        let d = filters::distance(n_x, n_z, edge);
        d.iter().map(|v| if *v == f32::MAX { -1e9 } else { rim * 0.5 - v * spacing }).collect()
    } else {
        let kept: Vec<bool> = match keep {
            "outside" => inside.iter().map(|i| !i).collect(),
            "floor" => {
                let low = (0..n).filter(|&k| inside[k]).map(|k| h[k]).fold(f32::MAX, f32::min);
                let mut crest: Vec<f32> = (0..n).filter(|&k| edge(k)).map(|k| h[k]).collect();
                crest.sort_by(f32::total_cmp);
                let top = crest.get(crest.len() / 2).copied().unwrap_or(low);
                let at = low + (top - low).max(0.0) * floor;
                (0..n).map(|k| inside[k] && h[k] <= at).collect()
            }
            _ => inside.to_vec(),
        };
        let to_in = filters::distance(n_x, n_z, |k| kept[k]);
        let to_out = filters::distance(n_x, n_z, |k| !kept[k]);
        (0..n)
            .map(|k| {
                let far = |v: f32| if v == f32::MAX { 1e9 } else { (v - 0.5) * spacing };
                if kept[k] { far(to_out[k]) } else { -far(to_in[k]) }
            })
            .collect()
    };
    signed.iter().map(|&s| smoothstep(-fade * 0.5, fade * 0.5, s)).collect()
}

fn region_cpu(ctx: &Ctx, inputs: &[Option<&Grid>], _: &(dyn Fn() -> bool + Sync)) -> Option<Vec<Vec<f32>>> {
    let g = inputs[0].expect("region has its relief");
    let p = ctx.params;
    let (n_x, n_z) = (g.rect.w as usize, g.rect.h as usize);
    let spacing = ctx.spacing();
    let size = ctx.space.size as f64;
    let cell = |x: f64, z: f64| {
        let i = ((x * size / spacing).floor() as i64 - g.rect.x as i64).clamp(0, n_x as i64 - 1) as usize;
        let j = ((z * size / spacing).floor() as i64 - g.rect.z as i64).clamp(0, n_z as i64 - 1) as usize;
        j * n_x + i
    };
    let mut seeds: Vec<usize> = p.points("seeds").iter().map(|s| cell(s.x, s.z)).collect();
    if seeds.is_empty() {
        seeds.push(cell(0.5, 0.5));
    }
    let h = &g.data[..n_x * n_z];
    let inside = basin(h, n_x, n_z, &seeds, p.f("rim_width") / spacing as f32);
    Some(vec![region_keep(h, n_x, n_z, &inside, Keep { keep: p.choice("keep"), floor: p.f("floor"), rim: p.f("rim_width"), fade: p.f("fade"), spacing: spacing as f32 })])
}

// ------------------------------------------------------- threshold, etc. --

pub static THRESHOLD: NodeSpec = NodeSpec {
    id: "mask.threshold",
    label: "Threshold",
    family: Family::Mask,
    summary: "A mask made sharp: 1 above At, 0 below, over Softness.",
    help: "Turns a soft mask (or any field) into a crisp one. Softness 0 gives a hard edge; a little softness keeps it from stair-stepping.",
    keywords: &["threshold", "cutoff", "step", "binary", "sharpen", "contrast"],
    inputs: &[MASK_IN],
    outputs: &[mask_out("1 above At.")],
    params: &[
        ParamSpec::float("at", "At", Unit::Ratio, 0.5, -4096.0, 4096.0, "The value where the mask turns from 0 to 1.").soft(0.0, 1.0),
        ParamSpec::float("softness", "Softness", Unit::Ratio, 0.05, 0.0, 4096.0, "How wide the turn is.").soft(0.0, 0.5),
    ],
    kernel: Kernel::Point { cpu: threshold_cpu, gpu: None },
    ..NodeSpec::BASE
};

fn threshold_cpu(ctx: &Ctx, inputs: &[Option<&[f32]>], out: &mut [Vec<f32>]) {
    let m = inputs[0].expect("threshold has its input");
    let (at, soft) = (ctx.params.f("at"), ctx.params.f("softness") * 0.5);
    for (o, &v) in out[0].iter_mut().zip(m) {
        *o = smoothstep(at - soft, at + soft, v);
    }
}

pub static INVERT: NodeSpec = NodeSpec {
    id: "mask.invert",
    label: "Invert",
    family: Family::Mask,
    summary: "A mask turned over: 1 where it was 0, 0 where it was 1.",
    help: "Everywhere the mask is not: gentle ground from a slope mask, open ground from a forest mask, land from a sea mask.",
    keywords: &["invert", "not", "reverse", "opposite", "complement"],
    inputs: &[MASK_IN],
    outputs: &[mask_out("1 − the mask.")],
    params: &[],
    kernel: Kernel::Point { cpu: invert_cpu, gpu: None },
    ..NodeSpec::BASE
};

fn invert_cpu(_: &Ctx, inputs: &[Option<&[f32]>], out: &mut [Vec<f32>]) {
    let m = inputs[0].expect("invert has its input");
    for (o, &v) in out[0].iter_mut().zip(m) {
        *o = 1.0 - v;
    }
}

pub static EXPAND: NodeSpec = NodeSpec {
    id: "mask.expand",
    label: "Grow or shrink",
    family: Family::Mask,
    summary: "A mask grown outward by Radius blocks, or shrunk inward with a negative radius.",
    help: "Grow a river mask into its banks, a road into its verges; shrink a land mask away from the shore, a forest away from its edge. Wide radii are worked at a coarser level and come back smooth.",
    keywords: &["dilate", "erode", "grow", "shrink", "expand", "contract", "morphology", "margin"],
    inputs: &[MASK_IN],
    outputs: &[mask_out("The mask grown or shrunk.")],
    params: &[ParamSpec::float("radius", "Radius", Unit::Blocks, 8.0, -4096.0, 4096.0, "How far the mask grows, in blocks (negative: shrinks).").soft(-128.0, 128.0)],
    kernel: Kernel::Local { cpu: expand_cpu, gpu: None, footprint: expand_footprint },
    ..NodeSpec::BASE
};

fn expand_footprint(p: &Params, lod: i8, _: usize) -> Footprint {
    let r = p.num("radius").abs();
    let work = work_lod(lod, r, 16.0);
    Footprint { lod: work, halo: (r / Space::spacing(work)).ceil() as u32 + 2, map: None }
}

fn expand_cpu(ctx: &Ctx, inputs: &[Option<&Grid>], out: &mut [Vec<f32>]) {
    let src = inputs[0].expect("grow has its input");
    let r = ctx.params.num("radius");
    let samples = (r.abs() / Space::spacing(src.lod)).round() as i32;
    let g = filters::extreme(src, samples, r > 0.0);
    filters::resample(ctx, &g, &mut out[0]);
}

#[cfg(test)]
mod region_tests {
    use super::*;

    /// A caldera, its crest a ring of radius 60 samples with a notch lower
    /// than the rest, and bumps on its floor: the basin reaches the crest
    /// all round, notch included, and no further.
    #[test]
    fn the_basin_reaches_the_crest() {
        let n = 200;
        let h: Vec<f32> = (0..n * n)
            .map(|k| {
                let (x, z) = ((k % n) as f32 - 100.0, (k / n) as f32 - 100.0);
                let (d, a) = (x.hypot(z), z.atan2(x));
                let crest = 200.0 - if a.abs() < 0.2 { 80.0 } else { 0.0 };
                let bumps = 6.0 * (x * 0.4).sin() * (z * 0.3).cos();
                if d < 60.0 { 40.0 + (crest - 40.0) * (d / 60.0).powi(3) + bumps } else { crest - (d - 60.0) * 3.0 }
            })
            .collect();
        let inside = basin(&h, n, n, &[100 * n + 100], 10.0);
        for (k, &is) in inside.iter().enumerate() {
            let d = ((k % n) as f32 - 100.0).hypot((k / n) as f32 - 100.0);
            if d < 56.0 {
                assert!(is, "inside at {d}");
            }
            if d > 66.0 {
                assert!(!is, "outside at {d}");
            }
        }
        // Rim: a band astride the crest; Outside: the rest.
        let rim = region_keep(&h, n, n, &inside, Keep { keep: "rim", floor: 0.25, rim: 10.0, fade: 0.0, spacing: 1.0 });
        assert_eq!(rim[100 * n + 160], 1.0);
        assert_eq!(rim[100 * n + 100], 0.0);
        let out = region_keep(&h, n, n, &inside, Keep { keep: "outside", floor: 0.25, rim: 10.0, fade: 0.0, spacing: 1.0 });
        assert_eq!((out[100 * n + 100], out[100 * n + 190]), (0.0, 1.0));
        // Floor: the bottom only.
        let floor = region_keep(&h, n, n, &inside, Keep { keep: "floor", floor: 0.25, rim: 10.0, fade: 0.0, spacing: 1.0 });
        assert_eq!((floor[100 * n + 100], floor[100 * n + 155]), (1.0, 0.0));
    }

    /// A caldera of radius 80 samples on a terrain of 256: its rim cut by a
    /// notch 60 lower and by narrow gullies right through it, gullies down
    /// its outer slopes, a valley from the notch to the terrain's edge and a
    /// plateau to the north as high as the rim's notch; a ripple of `wobble`
    /// over all of it.
    fn caldera(wobble: f32) -> Vec<f32> {
        let n = 256;
        (0..n * n)
            .map(|k| {
                let (x, z) = ((k % n) as f32 - 128.0, (k / n) as f32 - 128.0);
                let (d, a) = (x.hypot(z), z.atan2(x));
                let crest = 200.0 + 8.0 * (a * 5.0).sin();
                let mut h = if d < 80.0 { 60.0 + (crest - 60.0) * (d / 80.0).powi(3) } else { (crest - (d - 80.0) * 2.0).max(100.0) };
                // The notch, to the east, and the valley down from it.
                if a.abs() < 0.1 && d > 70.0 {
                    h = h.min(140.0 - (d - 80.0).max(0.0) * 0.6);
                }
                // Gullies 3 samples wide every 12°, through the rim and down
                // the outer slope.
                let g = (a.to_degrees().rem_euclid(12.0) - 6.0).abs();
                if g < 1.0 && d > 76.0 {
                    h -= 30.0 * (1.0 - g);
                }
                // A plateau to the north, beyond the rim.
                if z < -100.0 {
                    h = h.max(140.0);
                }
                h + wobble * (x * 0.37).sin() * (z * 0.29).cos()
            })
            .collect()
    }

    fn iou(a: &[bool], b: &[bool]) -> f64 {
        let both = a.iter().zip(b).filter(|(a, b)| **a && **b).count();
        let either = a.iter().zip(b).filter(|(a, b)| **a || **b).count();
        both as f64 / either.max(1) as f64
    }

    /// The basin is the crater, its rim's notch, its gullies and the
    /// valley beyond notwithstanding: the same, and stable under a ripple.
    #[test]
    fn the_basin_stops_at_a_notched_gullied_rim() {
        let n = 256;
        let crater: Vec<bool> = (0..n * n).map(|k| ((k % n) as f32 - 128.0).hypot((k / n) as f32 - 128.0) < 80.0).collect();
        let h = caldera(0.0);
        let inside = basin(&h, n, n, &[128 * n + 128], 24.0);
        let score = iou(&inside, &crater);
        assert!(score > 0.9, "the basin is the crater: IoU {score:.3}");
        assert!(!inside[128 * n + 250] && !inside[5 * n + 128], "the valley and the plateau are outside");
        assert_eq!(inside, basin(&h, n, n, &[128 * n + 128], 24.0), "the same twice");
        let rippled = basin(&caldera(1.5), n, n, &[128 * n + 128], 24.0);
        let moved = iou(&inside, &rippled);
        eprintln!("IoU with the crater {score:.3}, with the rippled basin {moved:.3}");
        assert!(moved > 0.97, "a ripple of 1.5 barely moves it: IoU {moved:.3}");
        // One closed piece: no hole, and nothing that touches the edges.
        let edges = (0..n).any(|i| inside[i] || inside[(n - 1) * n + i] || inside[i * n] || inside[i * n + n - 1]);
        assert!(!edges);
        let fade = region_keep(&h, n, n, &inside, Keep { keep: "inside", floor: 0.25, rim: 24.0, fade: 8.0, spacing: 1.0 });
        assert!(fade[128 * n + 128] == 1.0 && fade[128 * n + 230] == 0.0);
    }
}
