//! The Forest: trees stood over the terrain as points, a species each,
//! where a density mask asks, off the water and steep slopes, and the
//! ground their crowns cover. Apply grows each species' trees with the
//! tree generator and stands them at the points (see
//! `massif_core::forest`).
//!
//! The trunks are spread by Poisson disks in blocks of the world: one
//! candidate in each square of Spacing ÷ √2 blocks, at a place and a rank
//! of its own drawn from the seed, taken in the order of their ranks where
//! no trunk taken stands within Spacing (Matérn's third process). The
//! layout follows the seed and the terrain's size alone; the masks only
//! thin it, read where each trunk stands, so the same forest grows at any
//! resolution of the terrain.

use super::climate::TABLE as BIOMES;
use crate::kernel::{Ctx, Geo, Grid};
use crate::noise::hash2;
use crate::registry::{Choice, Family, Kernel, NodeSpec, ParamSpec, Picker, PortKind, PortSpec, Section, Unit};
use massif_core::geometry::{Attrs, Point, Points};
use massif_core::species::Recipe;
use massif_core::treegen::TreeParams;
use std::sync::Arc;

pub const NODES: &[&NodeSpec] = &[&FOREST];

/// The species a Forest has room for.
pub const SPECIES: usize = 4;

macro_rules! species {
    ($n:literal, $tree:literal, $t0:literal, $t1:literal, $w0:literal, $w1:literal) => {
        [
            ParamSpec::text(concat!("species.", $n), concat!("Species ", $n), $tree, "The species of tree, by its id (oak, spruce, tall_spruces, or one of the map's own made in Grow trees); empty: none. Its trees grow as the species says, wherever the map uses it; `oak@grand`, `oak@game+detailed` make its Scale and Blocks there, and `oak@dead`, `oak@fallen`, `oak@stump` its form.").picked(Picker::Species).section(Section::Shape),
            ParamSpec::float(concat!("share.", $n), concat!("Share ", $n), Unit::Ratio, 1.0, 0.0, 1.0, "How many of the trees where it may grow are of this species, against the others that may grow there.").section(Section::Shape),
            ParamSpec::float(concat!("size.", $n), concat!("Size ", $n), Unit::Ratio, 1.0, 0.2, 3.0, "Its height, times its kind's (an oak is 22 blocks).").section(Section::Shape),
            ParamSpec::float(concat!("cold.", $n), concat!("Coldest ", $n), Unit::Celsius, $t0, -30.0, 45.0, "The coldest it grows at, when a temperature is given.").section(Section::Detail),
            ParamSpec::float(concat!("warm.", $n), concat!("Warmest ", $n), Unit::Celsius, $t1, -30.0, 45.0, "The warmest it grows at, when a temperature is given.").section(Section::Detail),
            ParamSpec::float(concat!("dry.", $n), concat!("Driest ", $n), Unit::Ratio, $w0, 0.0, 1.0, "The driest it grows at, when a humidity is given.").section(Section::Detail),
            ParamSpec::float(concat!("wet.", $n), concat!("Wettest ", $n), Unit::Ratio, $w1, 0.0, 1.0, "The wettest it grows at, when a humidity is given.").section(Section::Detail),
            ParamSpec::text(concat!("biomes.", $n), concat!("Biomes ", $n), "", "The biomes it grows in, by their names (forest, taiga…), when a biome is given; empty: any.").section(Section::Detail),
        ]
    };
}

const S1: [ParamSpec; 8] = species!("1", "oak", 4.0, 26.0, 0.3, 1.0);
const S2: [ParamSpec; 8] = species!("2", "spruce", -25.0, 12.0, 0.2, 1.0);
const S3: [ParamSpec; 8] = species!("3", "birch", 0.0, 18.0, 0.35, 1.0);
const S4: [ParamSpec; 8] = species!("4", "", -30.0, 45.0, 0.0, 1.0);

/// The floor's plants, each a ground cover by its name.
macro_rules! floor {
    ($n:literal, $plant:literal, $share:literal, $wet:literal) => {
        [
            ParamSpec::text(concat!("floor.", $n), concat!("Plant ", $n), $plant, "A plant of the forest floor: one of the ground covers Populate lays (Tall grass, Ferns, Flowers…) or a plant preset, by its name; empty: none.").picked(Picker::Plants).section(Section::Detail),
            ParamSpec::float(concat!("floor_share.", $n), concat!("Amount ", $n), Unit::Ratio, $share, 0.0, 1.0, "How much of the floor grows this plant, against the others.").section(Section::Detail),
            ParamSpec::float(concat!("floor_wet.", $n), concat!("Humidity ", $n), Unit::Ratio, $wet, 0.0, 1.0, "The humidity it likes best, when a humidity is given: ferns where it is wet, flowers where it is dry.").section(Section::Detail),
        ]
    };
}

const F1: [ParamSpec; 3] = floor!("1", "Tall grass", 1.0, 0.5);
const F2: [ParamSpec; 3] = floor!("2", "Ferns", 0.6, 0.8);
const F3: [ParamSpec; 3] = floor!("3", "Flowers", 0.3, 0.35);

/// The floor's plants a Forest has room for.
pub const FLOOR: usize = 3;

const GROUNDS: &[Choice] = &[
    Choice { value: "soil", label: "Only these blocks", help: "Trees grow only on the blocks listed in Soil blocks (grass, dirt, podzol, moss, mud… by default), never on rock or sand." },
    Choice { value: "any", label: "Any ground", help: "Trees grow on any ground, rock included, but the blocks in Never on." },
];

const PARAMS: [ParamSpec; 55] = {
    let head = [
        ParamSpec::float("spacing", "Spacing", Unit::Blocks, 8.0, 2.0, 512.0, "The least distance between two trunks, in blocks: a dense forest at 6, open woodland at 16.").soft(3.0, 48.0),
        ParamSpec::float("slope", "Max slope", Unit::Degrees, 38.0, 0.0, 90.0, "No tree stands on ground steeper than this."),
        ParamSpec::float("low", "Lowest", Unit::Blocks, -64.0, -64.0, 2048.0, "No tree stands lower than this height, in blocks.").soft(-64.0, 320.0).section(Section::Detail),
        ParamSpec::float("high", "Highest", Unit::Blocks, 320.0, -64.0, 2048.0, "No tree stands higher than this height, in blocks: the tree line.").soft(-64.0, 320.0).section(Section::Detail),
        ParamSpec::float("variation", "Size variation", Unit::Ratio, 0.25, 0.0, 0.9, "How much the trees' sizes differ, more or less than their species' size.").section(Section::Detail),
        ParamSpec::int("variants", "Variants", 12, 8, 16, "How many trees Apply grows for each species, each turned and mirrored four ways as it stands.").section(Section::Detail),
        ParamSpec::seed(),
    ];
    let mut out = [head[0]; 55];
    let mut k = 0;
    while k < 7 {
        out[k] = head[k];
        k += 1;
    }
    let all = [S1, S2, S3, S4];
    let mut s = 0;
    while s < 4 {
        let mut p = 0;
        while p < 8 {
            out[7 + s * 8 + p] = all[s][p];
            p += 1;
        }
        s += 1;
    }
    out[39] = ParamSpec::float("undergrowth", "Plants", Unit::Ratio, 0.5, 0.0, 1.0, "How much of the floor of a dense wood grows small plants (tall grass, ferns, flowers), thinning out where the trees stand apart; 0 for a bare floor. Apply lays them as ground covers around the trees.");
    out[40] = ParamSpec::float("bushes", "Bushes", Unit::Ratio, 0.2, 0.0, 1.0, "How many bushes stand under the trees, as the Bushes species' sub-canopy layer.");
    let floors = [F1, F2, F3];
    let mut f = 0;
    while f < 3 {
        let mut p = 0;
        while p < 3 {
            out[41 + f * 3 + p] = floors[f][p];
            p += 1;
        }
        f += 1;
    }
    out[50] = ParamSpec::choice("grows_on", "Grows on", GROUNDS, "soil", "The ground trees stand on, read at Apply from the block at the top of the ground where each trunk stands: only the soil blocks listed, or any ground. Forests of graphs saved before it grow on any ground.");
    out[51] = ParamSpec::text("soil", "Soil blocks", massif_core::soil::SOIL, "The blocks trees grow on with Only these blocks, by their ids (podzol, minecraft:moss_block, conquest:forest_floor), separated by commas; #soil stands for every soil: grass blocks (snowy too), dirt, coarse and rooted dirt, podzol, mycelium, moss, mud, and the mods' grounds by their names.").picked(Picker::Blocks);
    out[52] = ParamSpec::text("soil_exclude", "Never on", "", "Blocks no tree grows on, whatever Grows on says, by their ids, separated by commas.").picked(Picker::Blocks);
    out[53] = ParamSpec::float("soil_around", "Soil around", Unit::Ratio, 0.5, 0.0, 1.0, "How much of the ground around a trunk, within Soil radius, must be blocks it grows on: a lone patch of dirt in the rock grows no tree. 0: the trunk's block alone.");
    out[54] = ParamSpec::float("soil_radius", "Soil radius", Unit::Blocks, 0.0, 0.0, 32.0, "How far around the trunk Soil around looks, in blocks; 0: as far as the tree's crown reaches.").section(Section::Detail);
    out
};

/// The ground a Forest's trees grow on, as its settings say.
pub fn grows_on(params: &crate::params::Params) -> massif_core::soil::GrowsOn {
    use massif_core::soil::{GrowsOn, parse_list};
    GrowsOn { limited: params.choice("grows_on") != "any", only: parse_list(params.text("soil")), exclude: parse_list(params.text("soil_exclude")), around: params.f("soil_around").clamp(0.0, 1.0), radius: params.f("soil_radius").max(0.0) }
}

pub static FOREST: NodeSpec = NodeSpec {
    id: "points.forest",
    label: "Forest",
    family: Family::Geometry,
    summary: "Trees stood over the terrain: where a density mask asks, a species each by the climate, off the water and steep slopes; Apply grows them as blocks.",
    help: "Trunks are spread by Poisson disks, never closer than Spacing blocks, then kept where a random draw falls under the Density there (Biomes' Trees, a painted mask) and outside Exclude, on dry ground no steeper than Max slope between Lowest and Highest. Apply keeps a trunk only on the ground Grows on allows, read from the block at the top of the ground it writes (Only these blocks: Soil blocks, every soil at first; never on Never on), with Soil around that share of the ground within its crown's reach allowed too. Each takes one of up to four species, by their Shares among those whose temperature, humidity and biome ranges hold there. Trees gives the trunks (their species, size and turn) for the Map Output's Forest; Coverage is the ground under their crowns. Apply also lays the forest floor around the trees: Undergrowth of its floor plants (tall grass, ferns, flowers: ground covers, in patches, each where the humidity suits it) and Bushes under them, never in water nor on ground steeper than Max slope. Apply grows Variants trees of each species with the tree generator and stands them at their trunks on the ground as it is. The same seed gives the same forest at any resolution.",
    keywords: &["forest", "trees", "woods", "vegetation", "scatter", "poisson", "species", "plants", "jungle", "taiga"],
    inputs: &[
        PortSpec::new("density", "Density", PortKind::Mask, "How densely trees grow, from 0 to 1 (Biomes' Trees).").or("1 everywhere"),
        PortSpec::new("height", "Height", PortKind::Height, "The relief: the trees' heights, slopes, and the sea under the sea level.").or("the sea level"),
        PortSpec::new("water", "Water", PortKind::Height, "The surface of rivers and lakes: no tree where it lies over the ground.").or("the sea only"),
        PortSpec::new("temperature", "Temperature", PortKind::Mask, "The temperature, as Temperature gives it, for the species' ranges.").or("any species"),
        PortSpec::new("humidity", "Humidity", PortKind::Mask, "The humidity, from 0 to 1, for the species' ranges.").or("any species"),
        PortSpec::new("biome", "Biome", PortKind::Biome, "The biomes, as Biomes gives them, for the species' biomes.").or("any species"),
        PortSpec::new("exclude", "Exclude", PortKind::Mask, "Where no tree stands (a village's ground, a road): over a half.").or("nowhere"),
    ],
    outputs: &[
        PortSpec::new("trees", "Trees", PortKind::Points, "The trunks: each tree's species, size and turn."),
        PortSpec::new("coverage", "Coverage", PortKind::Mask, "1 under the trees' crowns."),
    ],
    params: &PARAMS,
    kernel: Kernel::Geometry { cpu: forest },
    rasterize: Some(coverage),
    ..NodeSpec::BASE
};

/// A species of a Forest, as its settings say.
#[derive(Debug, Clone)]
pub struct Species {
    /// Its place among the four, 0 to 3.
    pub slot: usize,
    /// The species itself, as the map has it.
    pub def: massif_core::species::Species,
    pub share: f32,
    pub size: f32,
    cold: f32,
    warm: f32,
    dry: f32,
    wet: f32,
    /// Ids of the biomes it grows in; empty: any.
    biomes: Vec<u16>,
}

impl Species {
    /// The tree generator's settings its trees grow from, when the
    /// generator grows them.
    pub fn params(&self) -> Option<TreeParams> {
        let Recipe::Grown(p) = &self.def.recipe else { return None };
        let mut p = p.clone();
        p.height *= self.size;
        p.trunk = (p.trunk * self.size.sqrt()).max(1.0);
        Some(p)
    }

    /// The radius of its crown in blocks, about, at a scale of 1.
    pub fn crown(&self) -> f32 {
        self.def.crown() * if self.def.is_grown() { self.size } else { 1.0 }
    }
}

/// The species a Forest's settings name, as `find` finds them (the map's
/// species, see [`crate::kernel::Env::species`]); those left empty or not
/// found are left out.
pub fn species_of(params: &crate::params::Params, find: impl Fn(&str) -> Option<massif_core::species::Species>) -> Vec<Species> {
    (0..SPECIES)
        .filter_map(|k| {
            let n = k + 1;
            let def = find(params.text(&format!("species.{n}")))?;
            let biomes = params
                .text(&format!("biomes.{n}"))
                .split([',', ' ', ';'])
                .map(str::trim)
                .filter(|w| !w.is_empty())
                .filter_map(|w| {
                    let w = w.strip_prefix("minecraft:").unwrap_or(w).to_ascii_lowercase();
                    BIOMES.iter().position(|b| b.id.strip_prefix("minecraft:") == Some(w.as_str())).map(|i| i as u16)
                })
                .collect();
            Some(Species {
                slot: k,
                def,
                share: params.f(&format!("share.{n}")),
                size: params.f(&format!("size.{n}")),
                cold: params.f(&format!("cold.{n}")),
                warm: params.f(&format!("warm.{n}")),
                dry: params.f(&format!("dry.{n}")),
                wet: params.f(&format!("wet.{n}")),
                biomes,
            })
        })
        .collect()
}

/// The species' slot a tree of the Forest carries: the two lowest bits of
/// its id.
pub fn slot_of(p: &Point) -> usize {
    (p.id & 3) as usize
}

/// A number from 0 to 1 drawn from `h` and `k`.
fn draw(h: u32, k: u32, seed: u32) -> f32 {
    hash2(h, k, seed) as f32 / u32::MAX as f32
}

fn forest(ctx: &Ctx, rasters: &[Option<&Grid>], cancel: &(dyn Fn() -> bool + Sync)) -> Result<Vec<Geo>, String> {
    let p = ctx.params;
    // The spacing is the map's blocks: a terrain stretched over the map
    // has its trees as close as at its own scale.
    let spacing = p.num("spacing").max(1.0) / ctx.space.scale;
    let species = species_of(p, |k| ctx.env.species(k));
    let size = ctx.space.size as f64;
    // One candidate a square, the square's diagonal the spacing: at most
    // one trunk in each.
    let cell = spacing / std::f64::consts::SQRT_2;
    let cells = (size / cell).ceil() as usize;
    if cells * cells > 40_000_000 {
        return Err(format!("{} candidate trees: give a larger spacing", cells * cells));
    }
    let seed = ctx.seed;
    // The candidates, each with its place and its rank.
    let mut cand: Vec<(u32, u32, f32, f32)> = Vec::with_capacity(cells * cells);
    for j in 0..cells as u32 {
        for i in 0..cells as u32 {
            let h = hash2(i, j, seed);
            let (bx, bz) = ((i as f64 + draw(h, 1, seed) as f64) * cell, (j as f64 + draw(h, 2, seed) as f64) * cell);
            if bx < size && bz < size {
                cand.push((hash2(h, 9, seed), j * cells as u32 + i, bx as f32, bz as f32));
            }
        }
    }
    if cancel() {
        return Err("cancelled".into());
    }
    // In the order of their ranks (their squares settling ties), each kept
    // where no trunk kept stands within the spacing.
    cand.sort_unstable_by_key(|c| (c.0, c.1));
    let mut taken: Vec<u32> = vec![u32::MAX; cells * cells];
    let r2 = (spacing * spacing) as f32;
    let mut kept: Vec<(u32, f32, f32)> = Vec::new();
    for &(_, k, x, z) in &cand {
        let (i, j) = ((k as usize % cells) as i64, (k as usize / cells) as i64);
        let near = (-2..=2).flat_map(|dj| (-2..=2).map(move |di| (i + di, j + dj))).filter(|&(a, b)| a >= 0 && b >= 0 && a < cells as i64 && b < cells as i64).any(|(a, b)| {
            let t = taken[b as usize * cells + a as usize];
            t != u32::MAX && {
                let o = &cand_pos(&kept, t);
                (o.0 - x).powi(2) + (o.1 - z).powi(2) < r2
            }
        });
        if !near {
            taken[k as usize] = kept.len() as u32;
            kept.push((k, x, z));
        }
    }
    drop(cand);
    if cancel() {
        return Err("cancelled".into());
    }
    // The masks, read where each trunk stands.
    let step = ctx.spacing();
    let at = |g: Option<&Grid>, x: f32, z: f32| g.map(|g| g.bilinear(x as f64 / step, z as f64 / step));
    let (max_slope, low, high, variation) = ((p.f("slope").clamp(0.0, 90.0)).to_radians().tan(), p.f("low"), p.f("high"), p.f("variation").clamp(0.0, 0.9));
    let sea = ctx.space.sea_level;
    let mut items = Vec::with_capacity(kept.len() / 2);
    for (k, x, z) in kept {
        let h = hash2(k, 0x7ee5, seed);
        if draw(h, 3, seed) >= at(rasters[0], x, z).unwrap_or(1.0) {
            continue;
        }
        if at(rasters[6], x, z).is_some_and(|e| e >= 0.5) {
            continue;
        }
        let y = at(rasters[1], x, z).unwrap_or(sea);
        if y < sea || y < low || y > high {
            continue;
        }
        if at(rasters[2], x, z).is_some_and(|w| w > y + 0.25) {
            continue;
        }
        if let Some(g) = rasters[1] {
            // The slope over a sample of the relief each way, at least two
            // blocks.
            let d = (step as f32).max(2.0);
            let run = 2.0 * d * ctx.space.scale as f32;
            let sx = (at(Some(g), x + d, z).unwrap_or(y) - at(Some(g), x - d, z).unwrap_or(y)) / run;
            let sz = (at(Some(g), x, z + d).unwrap_or(y) - at(Some(g), x, z - d).unwrap_or(y)) / run;
            if (sx * sx + sz * sz).sqrt() > max_slope {
                continue;
            }
        }
        // The species that may grow here, their edges blurred by a few
        // degrees and hundredths so that woods mingle where they meet.
        let t = at(rasters[3], x, z).map(|v| -30.0 + 75.0 * v + (draw(h, 5, seed) - 0.5) * 4.0);
        let w = at(rasters[4], x, z).map(|v| v + (draw(h, 6, seed) - 0.5) * 0.06);
        let b = rasters[5].map(|g| g.nearest(0, x as f64 / step, z as f64 / step).round() as u16);
        let fits = |s: &Species| t.is_none_or(|t| t >= s.cold && t <= s.warm) && w.is_none_or(|w| w >= s.dry && w <= s.wet) && (s.biomes.is_empty() || b.is_none_or(|b| s.biomes.contains(&b)));
        let total: f32 = species.iter().filter(|s| fits(s)).map(|s| s.share).sum();
        if total <= 0.0 {
            continue;
        }
        let mut pick = draw(h, 7, seed) * total;
        let Some(s) = species.iter().filter(|s| fits(s)).find(|s| {
            pick -= s.share;
            pick < 0.0
        }) else {
            continue;
        };
        let scale = 1.0 + (draw(h, 8, seed) * 2.0 - 1.0) * variation;
        let id = (hash2(h, 10, seed) as u64) << 2 | s.slot as u64;
        let (wx, wz) = ctx.space.world(x as f64, z as f64);
        let pos = [wx, y as f64, wz];
        // The climate where it stands, for its floor.
        let mut attrs = Attrs::new();
        if let Some(v) = at(rasters[4], x, z) {
            attrs.insert("humidity".into(), v.clamp(0.0, 1.0) as f64);
        }
        if let Some(v) = at(rasters[3], x, z) {
            attrs.insert("temperature".into(), (-30.0 + 75.0 * v) as f64);
        }
        items.push(Point { pos, turn: draw(h, 4, seed) * 360.0, scale, id, kind: s.def.id.clone(), attrs });
    }
    // North to south, then west to east: the coverage finds a tile's trees
    // by their rows.
    items.sort_by(|a, b| a.pos[2].total_cmp(&b.pos[2]).then(a.pos[0].total_cmp(&b.pos[0])));
    Ok(vec![Geo::Points(Points { items })])
}

/// Where a trunk kept as number `t` stands.
fn cand_pos(kept: &[(u32, f32, f32)], t: u32) -> (f32, f32) {
    let k = &kept[t as usize];
    (k.1, k.2)
}

/// The ground under the trees' crowns: 1 within each crown, its edge
/// smoothed over a sample.
fn coverage(ctx: &Ctx, own: &[Arc<Geo>], out: &mut [Vec<f32>]) {
    let Some(points) = own.first().and_then(|g| g.points()) else { return };
    let crowns: Vec<f32> = {
        let mut c = vec![0.0; SPECIES];
        for s in species_of(ctx.params, |k| ctx.env.species(k)) {
            c[s.slot] = s.crown();
        }
        c
    };
    let widest = crowns.iter().copied().fold(0.0, f32::max) as f64 * 2.0;
    // Trees stand in the map's blocks.
    let step = ctx.spacing() * ctx.space.scale;
    let r = ctx.rect;
    let (x0, z0) = (ctx.space.x0 as f64 + r.x as f64 * step, ctx.space.z0 as f64 + r.z as f64 * step);
    let (x1, z1) = (x0 + r.w as f64 * step, z0 + r.h as f64 * step);
    let o = &mut out[1];
    let first = points.items.partition_point(|p| p.pos[2] < z0 - widest);
    for p in &points.items[first..] {
        let [px, _, pz] = p.pos;
        if pz > z1 + widest {
            break;
        }
        let radius = (crowns[slot_of(p)] * p.scale) as f64;
        let reach = radius + step;
        if px + reach < x0 || px - reach > x1 || pz + reach < z0 || pz - reach > z1 {
            continue;
        }
        let i0 = ((px - reach - x0) / step).floor().max(0.0) as usize;
        let i1 = ((px + reach - x0) / step).ceil().clamp(0.0, r.w as f64) as usize;
        let j0 = ((pz - reach - z0) / step).floor().max(0.0) as usize;
        let j1 = ((pz + reach - z0) / step).ceil().clamp(0.0, r.h as f64) as usize;
        for j in j0..j1 {
            for i in i0..i1 {
                let (bx, bz) = (x0 + i as f64 * step, z0 + j as f64 * step);
                let d = ((bx - px).powi(2) + (bz - pz).powi(2)).sqrt();
                let v = ((radius - d) / step.max(1.0) + 0.5).clamp(0.0, 1.0) as f32;
                let s = &mut o[j * r.w as usize + i];
                *s = s.max(v);
            }
        }
    }
}
