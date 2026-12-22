//! Volcano, version 2: stratovolcanoes worn as real ones are, with no
//! Erosion node after them: lobed outlines, ravines branching down the
//! flanks with gullies between, young lava flows standing over them, a
//! crater with a broken rim and parasitic cones. Version 1 stays in
//! `landforms.rs` for the graphs made with it.

use super::mountains::gullies as stripes;
use super::{Relief, Warp, bounds, finest, samples, smoothstep};
use crate::kernel::Ctx;
use crate::nodes::height_out;
use crate::noise::{noise1, noise2};
use crate::params::Point;
use crate::registry::{Choice, Field, Kernel, NodeSpec, ParamSpec, PortKind, PortSpec, Section, Unit};
use crate::util::mix32;
use std::f64::consts::TAU;

const MASK_OUT: PortSpec = PortSpec::new("mask", "Mask", PortKind::Mask, "1 on the landform, 0 around it.");

const FIELDS: &[Field] = &[
    Field { name: "height", label: "Height", unit: Unit::Blocks, default: 180.0, min: 0.0, max: 4096.0, help: "How high the volcano rises over Base, in blocks." },
    Field { name: "radius", label: "Radius", unit: Unit::Blocks, default: 420.0, min: 32.0, max: 32000.0, help: "How far its flanks reach, in blocks." },
];

const KINDS: &[Choice] = &[
    Choice { value: "strato", label: "Stratovolcano", help: "Steep and concave, a small crater at the top, ravines down its flanks: Fuji, Mayon, Etna." },
    Choice { value: "shield", label: "Shield", help: "Broad and gentle, its top a wide dome with a pit, lava flows down its sides: Mauna Loa." },
    Choice { value: "cinder", label: "Cinder cone", help: "A small, straight-sided cone with a deep crater." },
    Choice { value: "collapsed", label: "Collapsed caldera", help: "A caldera worn by time: an irregular, notched rim, steep walls down to a flat floor, deep gullies between sharp ridges outside." },
];

pub static VOLCANO_2: NodeSpec = NodeSpec {
    id: "mountain.volcano",
    version: 2,
    label: "Volcano",
    family: crate::registry::Family::Shape,
    summary: "Volcanoes placed by hand, worn as real ones are: ravines and gullies down their flanks, lava flows standing over them, a crater with a broken rim, smaller cones on their sides.",
    help: "Place each volcano on the viewer with its height and radius; with none placed, one stands in the middle of the terrain. The kind sets its profile. Crater is the crater's width as a share of the radius, Crater depth how far below the rim its floor lies; Breach how deeply its rim is broken on one side. Gullies is how deeply ravines cut the flanks and Gully count how many run down each volcano; Lava flows how many young flows stand over them; Cones the smaller vents on the flanks; Erosion wears the flanks further. Size scales every radius; Lake fills the crater with water, its surface out of Water. It looks worn with no Erosion node after it. On an island, take the Max with the sea floor.",
    keywords: &["volcano", "crater", "cone", "lava", "shield", "fuji", "etna", "mayon", "stratovolcano"],
    inputs: &[],
    outputs: &[height_out("The volcanoes over Base."), MASK_OUT, PortSpec::new("water", "Water", PortKind::Height, "The crater lake's surface where Lake fills it, in blocks; well under the ground elsewhere.")],
    params: &[
        ParamSpec::points("volcanoes", "Volcanoes", FIELDS, 16, "The volcanoes, placed on the viewer, each with its height and radius."),
        ParamSpec::choice("kind", "Kind", KINDS, "strato", "The kind of volcano: its profile and its crater."),
        ParamSpec::float("base", "Base", Unit::Blocks, 70.0, -2048.0, 4096.0, "The height of the ground around it, in blocks (0 to add it to another relief).").soft(-64.0, 320.0),
        ParamSpec::float("size", "Size", Unit::Ratio, 1.0, 0.05, 4.0, "How large every volcano is drawn: its radius times this.").soft(0.1, 1.5),
        ParamSpec::float("crater", "Crater", Unit::Ratio, 0.1, 0.0, 0.6, "How wide the crater is, as a share of the radius.").section(Section::Shape),
        ParamSpec::float("crater_depth", "Crater depth", Unit::Blocks, 30.0, 0.0, 1024.0, "How far below the rim the crater's floor lies, in blocks.").soft(0.0, 200.0).section(Section::Shape),
        ParamSpec::float("breach", "Breach", Unit::Ratio, 0.5, 0.0, 1.0, "How deeply the crater's rim is broken on one side, a ravine running down from the gap.").section(Section::Shape),
        ParamSpec::float("gullies", "Gullies", Unit::Ratio, 0.6, 0.0, 1.0, "How deeply ravines and gullies cut the flanks.").section(Section::Shape),
        ParamSpec::int("gully_count", "Gully count", 18, 3, 96, "How many ravines run down each volcano; finer gullies branch between them.").section(Section::Shape),
        ParamSpec::int("flows", "Lava flows", 3, 0, 16, "How many young lava flows stand over the flanks of each volcano.").section(Section::Shape),
        ParamSpec::float("erosion", "Erosion", Unit::Ratio, 0.0, 0.0, 1.0, "How worn the flanks are: deeper gullies and sharper ridges between them.").section(Section::Shape),
        ParamSpec::float("lake", "Lake", Unit::Blocks, 0.0, 0.0, 1024.0, "How deep the water stands over the crater's floor, in blocks (0: dry); its surface comes out of Water, for the Map's Water.").soft(0.0, 120.0).section(Section::Shape),
        ParamSpec::int("cones", "Cones", 4, 0, 16, "How many smaller cones stand on each volcano's flanks.").section(Section::Shape),
        ParamSpec::float("roughness", "Roughness", Unit::Ratio, 0.4, 0.0, 1.0, "How much small relief it carries.").section(Section::Detail),
        ParamSpec::seed(),
    ],
    kernel: Kernel::Point { cpu: volcano2_cpu, gpu: None },
    ..NodeSpec::BASE
};

/// A random number from 0 to 1 for item `i`, draw `k`.
fn rnd(seed: u32, i: u32, k: u32) -> f32 {
    (mix32(seed ^ mix32(i.wrapping_mul(0x9e37_79b9) ^ k.wrapping_mul(0x85eb_ca6b))) & 0xffff) as f32 / 65535.0
}

/// Noise read round a circle `cells` cells long at angle `a`: it closes on
/// itself where the angle wraps.
fn round_noise(a: f64, cells: f64, s: u32) -> f32 {
    let turn = cells / TAU;
    noise2(turn * a.cos(), turn * a.sin() + 0.37, s)
}

/// The angle from `b` to `a`, from −π to π.
fn wrap(a: f64) -> f64 {
    (a + std::f64::consts::PI).rem_euclid(TAU) - std::f64::consts::PI
}

/// One volcano's shape, in radii about its centre, its heights as shares
/// of its height.
struct Cone {
    seed: u32,
    /// The profile's power: how concave the flanks are.
    power: f32,
    /// How much of the height a broad dome holds (shields).
    dome: f32,
    crater: f32,
    /// The crater's floor under the rim, as a share of the height.
    depth: f32,
    breach: f32,
    breach_angle: f64,
    gullies: f32,
    count: f64,
    /// Flows: angle, length, width (radians at the foot), height.
    flows: Vec<(f64, f32, f32, f32)>,
    /// Cones: x, z, radius, height, the angle their breach faces.
    cones: Vec<(f32, f32, f32, f32)>,
}

impl Cone {
    #[allow(clippy::too_many_arguments)]
    fn new(kind: &str, seed: u32, crater: f32, depth: f32, breach: f32, gullies: f32, count: f64, flows: u32, cones: u32) -> Self {
        let (power, dome) = match kind {
            "shield" => (1.0, 0.75),
            "cinder" => (1.05, 0.0),
            _ => (1.75, 0.0),
        };
        let crater = match kind {
            "cinder" => crater.max(0.22),
            "shield" => crater.max(0.06),
            _ => crater,
        };
        let flows = (0..flows)
            .map(|f| {
                let a = rnd(seed, f, 11) as f64 * TAU;
                (a, 0.5 + 0.45 * rnd(seed, f, 12), 0.06 + 0.08 * rnd(seed, f, 13), 0.012 + 0.014 * rnd(seed, f, 14))
            })
            .collect();
        let cones = (0..cones)
            .map(|c| {
                let a = rnd(seed, c, 1) * std::f32::consts::TAU;
                let d = 0.3 + 0.5 * rnd(seed, c, 2);
                (d * a.cos(), d * a.sin(), 0.045 + 0.065 * rnd(seed, c, 3), 0.05 + 0.07 * rnd(seed, c, 4) * (1.2 - d))
            })
            .collect();
        Self { seed, power, dome, crater, depth, breach, breach_angle: rnd(seed, 0, 21) as f64 * TAU, gullies: if kind == "cinder" { gullies * 0.4 } else { gullies }, count, flows, cones }
    }

    /// The profile from the foot (`t` = 1) to the centre (0), before the
    /// crater.
    fn profile(&self, t: f32) -> f32 {
        let u = (1.0 - t).clamp(0.0, 1.0);
        let cone = u.powf(self.power);
        if self.dome > 0.0 {
            // A shield: a broad, gently domed top.
            let dome = 1.0 - t.clamp(0.0, 1.0).powf(1.6);
            cone * (1.0 - self.dome) + dome * u.sqrt() * self.dome
        } else {
            // The top rounded off a little into the crater's rim.
            cone - 0.04 * smoothstep(0.25, 0.0, t)
        }
    }

    /// The broad shape at `(dx, dz)` radii from the centre (lobed outline,
    /// crater, flows, cones; no gullies) and how far it is gullied there
    /// (0 on the crater and the young flows), and how far out it lies.
    fn shape(&self, dx: f64, dz: f64) -> (f32, f32, f32) {
        let s = self.seed;
        let a = dz.atan2(dx);
        let d = dx.hypot(dz) as f32;
        // Lobes and bays: the flanks reach farther on some sides.
        let lobe = 0.13 * round_noise(a, 3.0, s ^ 0x101) + 0.07 * round_noise(a, 7.0, s ^ 0x102) + 0.03 * round_noise(a, 17.0, s ^ 0x103);
        let t = d / (1.0 + lobe * smoothstep(0.1, 0.6, d));
        if t >= 1.0 {
            return (0.0, 0.0, t);
        }
        let mut v = self.profile(t);
        let mut worn = smoothstep(self.crater * 0.9, self.crater + 0.12, t);
        // The crater, its rim higher and lower round it, broken on one side.
        let cr = self.crater * (1.0 + 0.16 * round_noise(a, 5.0, s ^ 0x201) + 0.06 * round_noise(a, 13.0, s ^ 0x202));
        if cr > 0.0 {
            let facing = (wrap(a - self.breach_angle).cos() as f32).max(0.0);
            let gap = self.breach * smoothstep(0.55, 0.97, facing);
            let rim = self.profile(cr) - self.depth * (0.08 * (0.5 + 0.5 * round_noise(a, 9.0, s ^ 0x203)) + 0.75 * gap);
            let floor = self.profile(self.crater) - self.depth;
            if t < cr {
                // Inside: steep walls to a flat floor, scree at their foot.
                let q = smoothstep(cr * 0.45, cr, t);
                v = floor + (rim - floor) * q.powf(1.6);
            } else {
                // The flank just below the rim follows the rim's dips, and
                // the breach runs on down as a trough.
                let near = 1.0 - smoothstep(cr, cr + 0.12 + 0.25 * gap, t);
                v -= (self.profile(cr) - rim) * near;
                let trough = self.breach * smoothstep(0.93, 0.995, facing) * smoothstep(0.75, 0.2, t);
                v -= 0.04 * trough * v.sqrt();
            }
        }
        // Young lava flows: tongues standing over the flanks, lobed
        // snouts, levees along their sides; ravines do not cut them.
        for &(fa, len, w, fh) in &self.flows {
            let wob = 0.25 * noise1(t as f64 * 3.0, s ^ (fa * 1000.0) as u32) as f64 * w as f64;
            let da = wrap(a - fa - wob).abs() as f32;
            let width = w * (0.4 + 0.6 * t);
            let lat = da / width;
            let end = len * (1.0 - 0.12 * lat * lat);
            if lat < 1.0 && t < end && t > self.crater {
                let along = smoothstep(self.crater, self.crater + 0.1, t) * smoothstep(end, end - 0.06, t);
                let body = (1.0 - lat * lat).powf(0.6) + 0.35 * smoothstep(0.55, 0.85, lat) * smoothstep(1.0, 0.85, lat);
                v += fh * along * body;
                worn *= 1.0 - 0.8 * along * smoothstep(1.0, 0.6, lat);
            }
        }
        // Parasitic cones, a little drawn out down the slope, each with
        // its pit, breached downhill.
        for &(cx, cz, cr, ch) in &self.cones {
            let (px, pz) = (dx as f32 - cx, dz as f32 - cz);
            let len = cx.hypot(cz).max(1e-3);
            let (rx, rz) = (cx / len, cz / len);
            let along = px * rx + pz * rz;
            let across = -px * rz + pz * rx;
            let cd = (along / 1.15).hypot(across) / cr;
            if cd < 1.0 {
                let mut c = (1.0 - cd).powf(1.3) * ch;
                if cd < 0.3 {
                    let open = if along > 0.0 { 0.5 } else { 1.0 };
                    c -= ch * 0.35 * open * smoothstep(0.3, 0.1, cd);
                }
                v += c.max(0.0);
                worn *= 0.5 + 0.5 * smoothstep(0.2, 1.0, cd);
            }
        }
        (v.max(0.0), worn, t)
    }

    /// Ravines down the flanks: noise read round the circle, wandering,
    /// each octave twice as many as the last and starting nearer the rim;
    /// the finer ones gather in the coarser ravines' walls, as branches.
    fn ravines(&self, a: f64, t: f32) -> f32 {
        let s = self.seed;
        let mut cut = 0.0f32;
        let mut cells = self.count;
        let mut amp = 1.0f32;
        let mut prev = 0.5f32;
        for o in 0..4u32 {
            let so = s ^ 0x3c6e_f372u32.wrapping_mul(o + 1);
            let wob = (0.9 * noise1(t as f64 * (4.0 + 3.0 * o as f64), so ^ 0x77) + 0.35 * noise1(t as f64 * (13.0 + 9.0 * o as f64), so ^ 0x78)) as f64 / (cells / TAU);
            let n = round_noise(a + wob, cells, so);
            // V-shaped: deepest where the noise crosses 0, ridges between.
            let v = (1.0 - n.abs()).powf(1.6);
            // How far down the flank this octave runs.
            let start = self.crater + 0.01 + 0.1 / (1.0 + o as f32);
            let reach = smoothstep(start, start + 0.12, t) * (1.0 - smoothstep(0.62 + 0.06 * o as f32, 0.98, t));
            let gather = if o == 0 { 1.0 } else { 0.35 + 1.3 * prev * (1.0 - prev) * 2.0 };
            cut += amp * v * reach * gather;
            prev = v;
            cells *= 2.0;
            amp *= 0.55;
        }
        cut / 1.9
    }
}

/// Version 3: Size says how much of the terrain a volcano covers when
/// none is placed: at 1 its foot, or a collapsed caldera's rim, spans the
/// whole terrain; 0.8 by default. Its flanks are plain cone, ravines and
/// gullies unless asked: no lava flows, smaller cones or breach by default.
/// Placed volcanoes are 2's.
pub static VOLCANO_3: NodeSpec = NodeSpec {
    version: 3,
    params: &[
        ParamSpec::points("volcanoes", "Volcanoes", FIELDS, 16, "The volcanoes, placed on the viewer, each with its height and radius."),
        ParamSpec::choice("kind", "Kind", KINDS, "strato", "The kind of volcano: its profile and its crater."),
        ParamSpec::float("base", "Base", Unit::Blocks, 70.0, -2048.0, 4096.0, "The height of the ground around it, in blocks (0 to add it to another relief).").soft(-64.0, 320.0),
        ParamSpec::float("size", "Size", Unit::Ratio, 0.8, 0.05, 4.0, "How much of the terrain the volcano covers when none is placed: at 1 its foot, or a collapsed caldera's rim, spans the whole terrain. Placed volcanoes: their radius times this.").soft(0.1, 1.5),
        ParamSpec::float("crater", "Crater", Unit::Ratio, 0.1, 0.0, 0.6, "How wide the crater is, as a share of the radius.").section(Section::Shape),
        ParamSpec::float("crater_depth", "Crater depth", Unit::Blocks, 30.0, 0.0, 1024.0, "How far below the rim the crater's floor lies, in blocks.").soft(0.0, 200.0).section(Section::Shape),
        ParamSpec::float("breach", "Breach", Unit::Ratio, 0.0, 0.0, 1.0, "How deeply the crater's rim is broken on one side, a ravine running down from the gap.").section(Section::Shape),
        ParamSpec::float("gullies", "Gullies", Unit::Ratio, 0.6, 0.0, 1.0, "How deeply ravines and gullies cut the flanks.").section(Section::Shape),
        ParamSpec::int("gully_count", "Gully count", 18, 3, 96, "How many ravines run down each volcano; finer gullies branch between them.").section(Section::Shape),
        ParamSpec::int("flows", "Lava flows", 0, 0, 16, "How many young lava flows stand over the flanks of each volcano.").section(Section::Shape),
        ParamSpec::float("erosion", "Erosion", Unit::Ratio, 0.0, 0.0, 1.0, "How worn the flanks are: deeper gullies and sharper ridges between them.").section(Section::Shape),
        ParamSpec::float("lake", "Lake", Unit::Blocks, 0.0, 0.0, 1024.0, "How deep the water stands over the crater's floor, in blocks (0: dry); its surface comes out of Water, for the Map's Water.").soft(0.0, 120.0).section(Section::Shape),
        ParamSpec::int("cones", "Cones", 0, 0, 16, "How many smaller cones stand on each volcano's flanks.").section(Section::Shape),
        ParamSpec::float("roughness", "Roughness", Unit::Ratio, 0.4, 0.0, 1.0, "How much small relief it carries.").section(Section::Detail),
        ParamSpec::seed(),
    ],
    kernel: Kernel::Point { cpu: volcano3_cpu, gpu: None },
    ..VOLCANO_2
};

const KINDS_4: &[Choice] = &[KINDS[0], KINDS[1], KINDS[2]];

const FIELDS_4: &[Field] = &[
    Field { name: "height", label: "Height", unit: Unit::Blocks, default: 180.0, min: 0.0, max: 4096.0, help: "How high the volcano rises over the ground around it." },
    Field { name: "radius", label: "Radius", unit: Unit::Blocks, default: 420.0, min: 32.0, max: 32000.0, help: "How far its flanks reach." },
];

/// Version 4: a Height for the volcano that stands alone, as tall as
/// asked; Ground level says what Base did (the plain around it, not its
/// width, which is Size's); no collapsed caldera, which the Caldera
/// composite makes better (graphs set to it keep their version).
pub static VOLCANO_4: NodeSpec = NodeSpec {
    version: 4,
    help: "With none placed, one volcano stands in the middle of the terrain: Size sets how wide its foot is (at 1 it spans the terrain) and Height how high its summit rises over Ground level, the plain around it. Place volcanoes on the viewer for more, each with its own height and radius, Size scaling their radii. The kind sets its profile. Crater is the crater's width as a share of the radius, Crater depth how far below the rim its floor lies; Breach how deeply its rim is broken on one side. Gullies is how deeply ravines cut the flanks and Gully count how many run down each volcano; Lava flows how many young flows stand over them; Cones the smaller vents on the flanks; Erosion wears the flanks further. Lake fills the crater with water, its surface out of Water. On an island, take the Max with the sea floor.",
    params: &[
        ParamSpec::points("volcanoes", "Volcanoes", FIELDS_4, 16, "The volcanoes, placed on the viewer, each with its height and radius."),
        ParamSpec::choice("kind", "Kind", KINDS_4, "strato", "The kind of volcano: its profile and its crater."),
        ParamSpec::float("size", "Size", Unit::Ratio, 0.8, 0.05, 4.0, "How wide the volcano's foot is when none is placed: at 1 it spans the whole terrain. Placed volcanoes: their radius times this.").soft(0.1, 1.5),
        ParamSpec::float("height", "Height", Unit::Blocks, 180.0, 0.0, 4096.0, "How high the summit rises over the ground around it when none is placed.").soft(0.0, 1024.0),
        ParamSpec::float("base", "Ground level", Unit::Blocks, 70.0, -2048.0, 4096.0, "The height of the plain the volcano stands on: it raises or lowers the whole volcano (0 to add it to another relief).").soft(-64.0, 320.0),
        ParamSpec::float("crater", "Crater", Unit::Ratio, 0.1, 0.0, 0.6, "How wide the crater is, as a share of the radius.").section(Section::Shape),
        ParamSpec::float("crater_depth", "Crater depth", Unit::Blocks, 30.0, 0.0, 1024.0, "How far below the rim the crater's floor lies.").soft(0.0, 200.0).section(Section::Shape),
        ParamSpec::float("breach", "Breach", Unit::Ratio, 0.0, 0.0, 1.0, "How deeply the crater's rim is broken on one side, a ravine running down from the gap.").section(Section::Shape),
        ParamSpec::float("gullies", "Gullies", Unit::Ratio, 0.6, 0.0, 1.0, "How deeply ravines and gullies cut the flanks.").section(Section::Shape),
        ParamSpec::int("gully_count", "Gully count", 18, 3, 96, "How many ravines run down each volcano; finer gullies branch between them.").section(Section::Shape),
        ParamSpec::int("flows", "Lava flows", 0, 0, 16, "How many young lava flows stand over the flanks of each volcano.").section(Section::Shape),
        ParamSpec::float("erosion", "Erosion", Unit::Ratio, 0.0, 0.0, 1.0, "How worn the flanks are: deeper gullies and sharper ridges between them.").section(Section::Shape),
        ParamSpec::float("lake", "Lake", Unit::Blocks, 0.0, 0.0, 1024.0, "How deep the water stands over the crater's floor (0: dry); its surface comes out of Water, for the Map's Water.").soft(0.0, 120.0).section(Section::Shape),
        ParamSpec::int("cones", "Cones", 0, 0, 16, "How many smaller cones stand on each volcano's flanks.").section(Section::Shape),
        ParamSpec::float("roughness", "Roughness", Unit::Ratio, 0.4, 0.0, 1.0, "How much small relief it carries.").section(Section::Detail),
        ParamSpec::seed(),
    ],
    kernel: Kernel::Point { cpu: volcano4_cpu, gpu: None },
    ..VOLCANO_3
};

fn volcano4_cpu(ctx: &Ctx, inputs: &[Option<&[f32]>], out: &mut [Vec<f32>]) {
    let p = ctx.params;
    if !p.points("volcanoes").is_empty() {
        return volcano2_cpu(ctx, inputs, out);
    }
    // One volcano in the middle, its foot at Size 1 the terrain's side,
    // its summit Height over the ground.
    let one = vec![Point { x: 0.5, z: 0.5, values: vec![p.f("height") as f64, ctx.space.size as f64 * 0.5] }];
    let params = p.with_points("volcanoes", one);
    volcano2_cpu(&Ctx { params: &params, ..*ctx }, inputs, out)
}

fn volcano3_cpu(ctx: &Ctx, inputs: &[Option<&[f32]>], out: &mut [Vec<f32>]) {
    let p = ctx.params;
    if !p.points("volcanoes").is_empty() {
        return volcano2_cpu(ctx, inputs, out);
    }
    // One volcano in the middle, its radius at Size 1 half the terrain's
    // side, a collapsed caldera's (whose rim is 0.3 of its radius at
    // least) its rim's.
    let crater = if p.choice("kind") == "collapsed" { (p.f("crater") as f64).max(0.3) } else { 1.0 };
    let one = vec![Point { x: 0.5, z: 0.5, values: vec![180.0, ctx.space.size as f64 * 0.5 / crater] }];
    let params = p.with_points("volcanoes", one);
    volcano2_cpu(&Ctx { params: &params, ..*ctx }, inputs, out)
}

fn volcano2_cpu(ctx: &Ctx, inputs: &[Option<&[f32]>], out: &mut [Vec<f32>]) {
    let p = ctx.params;
    if p.choice("kind") == "collapsed" {
        // The collapsed caldera is version 1's, with the same settings.
        return super::landforms::volcano_cpu(ctx, inputs, out);
    }
    let seed = ctx.seed;
    let base = p.f("base");
    let size = ctx.space.size as f64;
    let kind = p.choice("kind");
    let given = p.points("volcanoes");
    let list: Vec<Point> = if given.is_empty() { vec![Point { x: 0.5, z: 0.5, values: vec![180.0, size * 0.42] }] } else { given.to_vec() };
    let (gullies, count) = ((p.f("gullies") * (1.0 + 2.0 * p.f("erosion"))).min(3.0), p.int("gully_count") as f64);
    let (scale, lake) = (p.f("size") as f64, p.f("lake"));
    let roughness = p.f("roughness");
    let finest = finest(ctx);
    let (x0, z0, x1, z1) = bounds(ctx);
    struct Near {
        cx: f64,
        cz: f64,
        h: f32,
        r: f64,
        cone: Cone,
        warp: Warp,
        relief: Relief,
    }
    let near: Vec<Near> = list
        .iter()
        .enumerate()
        .map(|(i, v)| (i, v.x * size, v.z * size, v.value(0) as f32, v.value(1) * scale))
        .filter(|&(_, x, z, _, r)| x + r * 1.3 >= x0 && x - r * 1.3 <= x1 && z + r * 1.3 >= z0 && z - r * 1.3 <= z1)
        .map(|(i, cx, cz, h, r)| {
            let s = mix32(seed ^ i as u32);
            let depth = p.f("crater_depth") / h.max(1.0);
            let cone = Cone::new(kind, s, p.f("crater"), depth, p.f("breach"), gullies, count, p.int("flows") as u32, p.int("cones") as u32);
            Near { cx, cz, h, r, cone, warp: Warp::new(r * 0.5, r * 0.06, s ^ 0x3a1d), relief: Relief::new(r / 7.0, 0.55, 0.35, finest, s ^ 0x7e11) }
        })
        .collect();
    for (k, x, z) in samples(ctx) {
        let (mut best, mut mask, mut surface) = (0.0f32, 0.0f32, f32::NEG_INFINITY);
        for n in &near {
            let (dx, dz) = ((x - n.cx) / n.r, (z - n.cz) / n.r);
            if dx.hypot(dz) >= 1.3 {
                continue;
            }
            let (wx, wz) = n.warp.at(x, z);
            let (ux, uz) = ((wx - n.cx) / n.r, (wz - n.cz) / n.r);
            let (v0, worn, t) = n.cone.shape(ux, uz);
            if t >= 1.0 {
                continue;
            }
            if lake > 0.0 && t < n.cone.crater * 1.2 {
                surface = surface.max(base + n.h * (n.cone.profile(n.cone.crater) - n.cone.depth).max(0.0) + lake);
            }
            // The slope, for gullies running down it, in shares of the
            // height per block.
            let e = (n.r / 300.0).max(ctx.spacing()) / n.r;
            let gx = (n.cone.shape(ux + e, uz).0 - v0) / (e * n.r) as f32;
            let gz = (n.cone.shape(ux, uz + e).0 - v0) / (e * n.r) as f32;
            let steep = smoothstep(0.0, 1.2, gx.hypot(gz) * n.r as f32);
            let mut v = v0;
            // Ravines, deepest on the steep upper and middle flanks.
            let a = uz.atan2(ux);
            let rav = n.cone.ravines(a, t);
            v -= n.cone.gullies * 0.42 * rav * worn * (0.3 + 0.7 * steep) * v0.sqrt().min(1.0);
            // Finer gullies everywhere down the slope, at every scale down
            // to the samples' spacing.
            let flat = (2.0 / n.r) as f32;
            let mut amp = 0.07f32;
            let mut cell = n.r / 9.0;
            let mut g = 0.0f32;
            for o in 0..5u32 {
                if cell < finest * 1.5 {
                    break;
                }
                let (gv, _, _) = stripes(wx, wz, gx, gz, cell, flat, n.cone.seed ^ 0x9e37u32.wrapping_mul(o + 3));
                g += amp * (gv - 1.0) * 0.5;
                cell *= 0.5;
                amp *= 0.55;
            }
            v += n.cone.gullies * g * worn * steep * (1.0 - smoothstep(0.75, 1.0, t));
            // Rough relief over it all, less on the young flows.
            v += roughness * 0.03 * (n.relief.at(wx, wz) - 0.5) * (1.6 - 0.6 * worn) * smoothstep(1.0, 0.7, t);
            // The foot eased into the ground around.
            let foot = smoothstep(1.0, 0.85, t);
            v = v.max(0.0) * (0.25 + 0.75 * foot);
            best = best.max(n.h * v * smoothstep(1.0, 0.92, t).max(foot));
            mask = mask.max(smoothstep(1.0, 0.7, t));
        }
        out[0][k] = base + best;
        out[1][k] = mask;
        // The lake over the floor, where the ground is under its surface.
        out[2][k] = if surface > out[0][k] { surface } else { out[0][k] - 64.0 };
    }
}
