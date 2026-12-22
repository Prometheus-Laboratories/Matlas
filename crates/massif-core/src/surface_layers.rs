//! Ground covers of layer blocks turned into the ground's own layers.
//!
//! A WorldPainter map made for a mod such as Conquest Reforged often lays
//! the layers of a block over the land as a custom ground cover
//! (`conquest:grass_block_layer[layers=3]` over its grass): an eighth of a
//! block at a time, the land as high as it looks. In Massif that is the
//! land's own height and Smooth terrain's Layers ([`crate::shapes`]): the
//! layers in place of the ground's top, its top block the full block those
//! layers are of, at the ground's precise height, and the whole map
//! smoothed with layers, so that ground with a cover and ground without
//! one meet level, as one layered terrain with no seam where a cover was
//! painted (WorldPainter lays a cover over the ground, a block higher than
//! the ground beside it). [`surface_covers`] finds the covers that are such
//! layers; [`to_ground`] turns those chosen into ground.

use crate::coords::TilePos;
use crate::registry::{Registry, Stratum, TerrainDef, TerrainId};
use crate::shapes::{Known, Shape};
use crate::world::{Dimension, WorldMeta};
use rayon::prelude::*;
use std::collections::HashMap;

/// A ground cover whose every block is the layers of a full block.
#[derive(Debug, Clone, PartialEq)]
pub struct SurfaceCover {
    /// Its number.
    pub cover: u16,
    pub name: String,
    /// For each of its plants, the full block its layers are of and how
    /// many eighths of a block they are; `None` for a plant that is not
    /// layers (small stones among the layers of forest floor), which stays
    /// a cover where it grows.
    pub plants: Vec<Option<(String, u8)>>,
}

impl SurfaceCover {
    /// Whether all its plants are layers: turned into ground, nothing is
    /// left of it.
    pub fn all_layers(&self) -> bool {
        self.plants.iter().all(Option::is_some)
    }

    /// The full blocks of its layers, each once.
    pub fn blocks(&self) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        for (b, _) in self.plants.iter().flatten() {
            if !out.contains(&b.as_str()) {
                out.push(b);
            }
        }
        out
    }
}

/// The full block a layer block state is of, and its eighths: the block
/// whose layers or slab ([`crate::shapes::family`]) it is, as the mods'
/// recipes or the names say (Conquest's `grass_block_layer` is the game's
/// grass block's, its `limestone_slab[layers=3]` three eighths of stone). A
/// block of layers with no full block of its own is whole at eight of them
/// (`dark_mud_slab[layers=8,type=bottom]`). `None` for anything else.
pub fn full_block_of(state: &str, known: &Known) -> Option<(String, u8)> {
    let (name, props) = state.split_once('[').map_or((state, ""), |(n, p)| (n, p.trim_end_matches(']')));
    let prop = |k: &str| props.split(',').find_map(|kv| kv.trim().strip_prefix(k).and_then(|r| r.strip_prefix('=')));
    if name == "minecraft:snow" {
        let eighths = prop("layers").and_then(|v| v.parse::<u8>().ok()).unwrap_or(1).clamp(1, 8);
        return Some(("minecraft:snow_block".into(), eighths));
    }
    let (shape, stem) = crate::block_families::shape_of(name)?;
    // Leaves, branches and wood laid as slabs or layers on the ground (a
    // forest's fallen leaves, Jack's `dead_cypress_leaves_slab` in an
    // undergrowth) lie on it: their full block is no ground.
    if !lies_as_ground(stem) {
        return None;
    }
    let layered = prop("layers").is_some() || known.has_property(name, "layers");
    let eighths = match (shape, prop("layers").and_then(|v| v.parse::<u8>().ok()), prop("type")) {
        (Shape::Layers, n, _) => n.unwrap_or(1),
        (Shape::Slab, _, Some("top")) => return None,
        (Shape::Slab, _, Some("double")) => 8,
        (Shape::Slab, Some(n), _) if layered => n,
        (Shape::Slab, None, _) if layered => 8,
        (Shape::Slab, _, _) => 4,
        _ => return None,
    }
    .clamp(1, 8);
    let ns = name.split_once(':').map_or("minecraft", |p| p.0);
    let own = |c: &str| known.exists(c) && crate::shapes::family(c, known).get(shape) == Some(name);
    if let Some(full) = known.families.full_block_of(name).filter(|c| known.exists(c)) {
        return Some((full.to_owned(), eighths));
    }
    let candidates = [format!("{ns}:{stem}"), format!("{ns}:{stem}_block"), format!("{ns}:{stem}s"), format!("minecraft:{stem}"), format!("minecraft:{stem}_block"), format!("minecraft:{stem}s")];
    if let Some(full) = candidates.into_iter().find(|c| own(c)) {
        return Some((full, eighths));
    }
    // Layers with no full block of their own (Conquest's grass and sand,
    // its dark mud's slab): eight of them are one.
    match shape {
        Shape::Layers if known.exists(name) => Some((format!("{name}[layers=8]"), eighths)),
        Shape::Slab if layered && known.exists(name) => Some((format!("{name}[layers=8,type=bottom]"), eighths)),
        _ => None,
    }
}

/// Whether layers or slabs of `stem` can be the ground's own: not those
/// of leaves, branches, wood, straw or wool, which lie on it.
fn lies_as_ground(stem: &str) -> bool {
    const LYING: [&str; 12] = ["leaves", "leaf", "branch", "twig", "log", "wood", "planks", "thatch", "hay", "straw", "wool", "carpet"];
    !LYING.iter().any(|w| stem.contains(w))
}

/// The map's ground covers whose plants are layers of full blocks, all or
/// some of them, in their order. The mods' blocks the map uses count as
/// known, the mod read or not.
pub fn surface_covers(reg: &Registry, known: &Known) -> Vec<SurfaceCover> {
    let merged = crate::shapes::with_map_blocks(reg, known.mods);
    let known = Known { vanilla: known.vanilla, mods: merged.as_ref().unwrap_or(known.mods), families: known.families };
    let mut out = Vec::new();
    for (k, def) in reg.covers.iter().enumerate() {
        if def.removed || def.changes_water() || def.underwater || def.on_water || def.plants.is_empty() {
            continue;
        }
        let plants: Vec<Option<(String, u8)>> = def.plants.iter().map(|(s, _)| full_block_of(s, &known)).collect();
        if plants.iter().any(Option::is_some) {
            out.push(SurfaceCover { cover: k as u16 + 1, name: def.name.clone(), plants });
        }
    }
    out
}

/// What [`to_ground`] made.
#[derive(Debug)]
pub struct Grounded {
    pub dimension: Dimension,
    pub meta: WorldMeta,
    pub registry: Registry,
    /// Columns raised.
    pub columns: usize,
}

/// Dimension `dim` of the map with the covers `chosen` turned into ground:
/// on each column one grows on, the ground at its own precise height, its
/// terrain one whose top block is the full block: the column's own when its
/// top already has the cover's blocks, else one terrain made for the cover
/// (its blocks over the strata of the terrain it lies on most), one a
/// cover however many terrains it lies on; the cover gone. The whole map is smoothed
/// with layers (a block's slab where it has none), every terrain allowed
/// them, so that the ground with no
/// cover meets it level. The covers are removed from the map's layers. Returned with the
/// map's settings and registry as they become, to replace as one step.
pub fn to_ground(dimension: &Dimension, meta: &WorldMeta, registry: &Registry, chosen: &[SurfaceCover]) -> Grounded {
    let mut reg = registry.clone();
    let mut meta = meta.clone();
    let mut dim = dimension.clone();
    let seed = meta.seed as u64;
    let by_cover: HashMap<u16, &SurfaceCover> = chosen.iter().map(|c| (c.cover, c)).collect();
    // The covers chosen on a column, from the ground up, each with whether
    // its layers grow there (not its other plants, nor bare ground), into
    // `out`.
    let on = |tile: &crate::tile::Tile, reg: &Registry, i: usize, x: i32, z: i32, out: &mut Vec<(u16, bool)>| {
        out.clear();
        let plane = tile.cover.get(i);
        let stacked = tile.stacked.has(i);
        if !stacked && !by_cover.contains_key(&plane) {
            return;
        }
        let under = if stacked { tile.stacked.covers_under(i) } else { Vec::new() };
        for c in under.into_iter().chain(std::iter::once(plane)) {
            if let Some(cover) = by_cover.get(&c) {
                let layers = reg.cover(cover.cover).and_then(|d| d.growth(x, z, seed)).is_some_and(|g| matches!(cover.plants.get(g.plant), Some(Some(_))));
                out.push((cover.cover, layers));
            }
        }
    };
    let holds = |t: &crate::tile::Tile| {
        by_cover.keys().any(|&c| t.stacked.holds(crate::layer_stack::Kind::Cover, c))
            || match t.cover.uniform_value() {
                Some(v) => by_cover.contains_key(&v),
                None => t.cover.dense().iter().any(|v| by_cover.contains_key(v)),
            }
    };
    let positions: Vec<TilePos> = dim.ground().positions().collect();
    let positions: Vec<TilePos> = positions.into_par_iter().filter(|&p| dim.ground().view(p).is_some_and(|t| holds(&t))).collect();
    // The terrains each cover lies on, by columns, the tiles read in
    // parallel. The cover of a column is the last laid of those whose
    // layers grow there (the highest of the stack), as WorldPainter's last
    // cover wins.
    let under: HashMap<(u16, u16), usize> = positions
        .par_iter()
        .fold(HashMap::new, |mut counts: HashMap<(u16, u16), usize>, &pos| {
            let Some(tile) = dim.ground().view(pos) else { return counts };
            let (ox, oz) = pos.origin();
            let mut here = Vec::new();
            for i in 0..crate::TILE_AREA {
                on(&tile, &reg, i, ox + (i & 127) as i32, oz + (i >> 7) as i32, &mut here);
                if let Some(&(c, _)) = here.iter().rev().find(|c| c.1) {
                    *counts.entry((c, tile.terrain.get(i))).or_default() += 1;
                }
            }
            counts
        })
        .reduce(HashMap::new, |mut a, b| {
            for (k, n) in b {
                *a.entry(k).or_default() += n;
            }
            a
        });
    // A terrain already topped with all a cover's blocks stays as it is;
    // elsewhere the cover makes one terrain of its own (never one for each
    // terrain it lies on): its blocks, in its weights, over the strata of
    // the terrain it lies on most.
    let tops_with = |reg: &Registry, cover: &SurfaceCover, base: u16| {
        let tops: Vec<&str> = reg.terrain(TerrainId(base)).strata.first().map(|s| s.blocks.iter().map(|b| reg.block(b.0).name()).collect()).unwrap_or_default();
        cover.blocks().iter().all(|b| tops.contains(b))
    };
    let mut made: HashMap<u16, u16> = HashMap::new();
    for cover in chosen {
        let most = under.iter().filter(|((c, base), _)| *c == cover.cover && !tops_with(&reg, cover, *base)).max_by_key(|((_, base), n)| (**n, std::cmp::Reverse(*base))).map(|((_, base), _)| *base);
        let Some(most) = most else { continue };
        let Some(def) = reg.cover(cover.cover) else { continue };
        let color = def.color;
        let weights: Vec<u32> = def.plants.iter().map(|p| p.1 as u32).collect();
        // The cover's full blocks, weighed as its plants.
        let mut mix: Vec<(String, u32)> = Vec::new();
        for ((full, _), w) in cover.plants.iter().zip(&weights).filter_map(|(p, w)| p.as_ref().map(|p| (p, *w))) {
            match mix.iter_mut().find(|(b, _)| b == full) {
                Some(m) => m.1 += w.max(1),
                None => mix.push((full.clone(), w.max(1))),
            }
        }
        let below = reg.terrain(TerrainId(most)).clone();
        let blocks = mix.iter().map(|(b, w)| (reg.intern_block(b, color), (*w).min(u16::MAX as u32) as u16)).collect();
        let mut strata = vec![Stratum { blocks, depth: (1, 1), mix: Default::default() }];
        strata.extend(below.strata.iter().skip(1).cloned());
        let name = unique_name(&reg, &cover.name);
        reg.terrains.push(TerrainDef { name, group: below.group.clone(), color, strata, submerged_top: None, biome_hint: below.biome_hint });
        made.insert(cover.cover, (reg.terrains.len() - 1) as u16);
    }
    // Each cover's terrain over each terrain, worked out once.
    let terrain_of: HashMap<(u16, u16), u16> = under.keys().map(|&(c, base)| ((c, base), if tops_with(&reg, by_cover[&c], base) { base } else { made[&c] })).collect();
    // The tiles turned, a batch at a time taken out of the map and worked
    // on in parallel.
    let mut columns = 0;
    for batch in positions.chunks(512) {
        let out: Vec<(TilePos, crate::level::CheckedOut)> = batch.iter().filter_map(|&pos| dim.ground_mut().check_out(pos, false).map(|t| (pos, t))).collect();
        let done: Vec<(TilePos, Box<crate::tile::Tile>, usize)> = out
            .into_par_iter()
            .map(|(pos, taken)| {
                let mut tile = taken.into_tile();
                let (ox, oz) = pos.origin();
                let mut here = Vec::new();
                let mut n = 0;
                for i in 0..crate::TILE_AREA {
                    on(&tile, &reg, i, ox + (i & 127) as i32, oz + (i >> 7) as i32, &mut here);
                    if here.is_empty() {
                        continue;
                    }
                    // The cover's layers become the top of the land where
                    // it is: the ground keeps its precise height, its top
                    // block the full block, smoothed with layers as the
                    // land around it, so that ground with a cover and
                    // ground without one meet level.
                    if let Some(&(cover, _)) = here.iter().rev().find(|c| c.1) {
                        let base = tile.terrain.get(i);
                        tile.terrain.set(i, terrain_of[&(cover, base)]);
                        tile.slabs.set(i, crate::shapes::value(None, false));
                        n += 1;
                    }
                    // Every chosen cover goes from the column, but where
                    // one that is not all layers grows its other plants
                    // (its stones stay).
                    for &(cover, layers) in &here {
                        if !layers && !by_cover[&cover].all_layers() {
                            continue;
                        }
                        if tile.cover.get(i) == cover {
                            let next = tile.stacked.pop_cover(i).unwrap_or(0);
                            tile.cover.set(i, next);
                        } else {
                            tile.stacked.remove(i, crate::layer_stack::Kind::Cover, cover);
                        }
                    }
                }
                tile.compact();
                (pos, tile, n)
            })
            .collect();
        for (pos, tile, n) in done {
            dim.ground_mut().check_in(pos, tile);
            columns += n;
        }
    }
    dim.ground_mut().take_dirty();
    dim.ground_mut().freeze();
    // The whole map is smoothed with layers, the ground with no cover too,
    // so that the land is one layered terrain with no seam where a cover
    // ended: every terrain may lay layers (those whose block has none lay
    // nothing), with the shapes it had when the map was smoothed already.
    for t in 0..reg.terrains.len() {
        let name = reg.terrains[t].name.clone();
        let mut shapes = match meta.smooth.terrains.get(&name) {
            Some(s) => *s,
            None if meta.smooth.on => meta.smooth.shapes_of(&reg, TerrainId(t as u16)),
            None => crate::shapes::ShapeSet::NONE,
        };
        // Layers, and the slab of a block that has no layers (Jack's green
        // terracotta of steep slopes, its deepslate): by halves rather
        // than whole steps.
        if !shapes.has(Shape::Layers) || !shapes.has(Shape::Slab) || !meta.smooth.terrains.contains_key(&name) {
            shapes.set(Shape::Layers, true);
            shapes.set(Shape::Slab, true);
            meta.smooth.terrains.insert(name, shapes);
        }
    }
    meta.smooth.on = true;
    // A cover all of layers is gone; one with other plants stays where
    // those grow.
    for c in chosen.iter().filter(|c| c.all_layers()) {
        if let Some(def) = reg.covers.get_mut(c.cover as usize - 1) {
            def.removed = true;
        }
    }
    Grounded { dimension: dim, meta, registry: reg, columns }
}

/// `name`, or `name 2`, `name 3`… if a terrain has it.
fn unique_name(reg: &Registry, name: &str) -> String {
    let taken = |n: &str| reg.terrains.iter().any(|t| t.name == n);
    if !taken(name) {
        return name.to_owned();
    }
    (2..).map(|k| format!("{name} {k}")).find(|n| !taken(n)).expect("a free name")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::CoverDef;
    use crate::tile::{NO_FLUID, Tile};

    fn known(mods: &HashMap<String, Vec<String>>) -> Known<'_> {
        Known { vanilla: &|id: &str| matches!(id, "minecraft:grass_block" | "minecraft:snow_block" | "minecraft:snow" | "minecraft:dirt" | "minecraft:stone"), mods, families: crate::block_families::none() }
    }

    fn mods() -> HashMap<String, Vec<String>> {
        [("conquest:grass_block_layer", vec!["layers"]), ("conquest:sand_layer", vec!["layers"]), ("conquest:sand", vec![]), ("conquest:small_stones", vec![]), ("conquest:dead_cypress_leaves_slab", vec!["layers", "type"])].into_iter().map(|(k, v)| (k.to_owned(), v.into_iter().map(str::to_owned).collect())).collect()
    }

    #[test]
    fn layer_blocks_know_their_full_block() {
        let mods = mods();
        let k = known(&mods);
        assert_eq!(full_block_of("conquest:grass_block_layer[layers=3]", &k), Some(("minecraft:grass_block".into(), 3)));
        assert_eq!(full_block_of("conquest:sand_layer[layers=8]", &k), Some(("conquest:sand".into(), 8)));
        assert_eq!(full_block_of("minecraft:snow[layers=2]", &k), Some(("minecraft:snow_block".into(), 2)));
        assert_eq!(full_block_of("conquest:small_stones", &k), None);
        assert_eq!(full_block_of("conquest:dead_cypress_leaves_slab[layers=8,type=bottom]", &k), None, "fallen leaves lie on the ground (Jack's G24 Undergrowth)");
        assert_eq!(full_block_of("minecraft:water", &k), None);
    }

    /// Two covers of grass layers (one over grass, one over dirt) and one of
    /// small stones: the first two are found; turned into ground, their
    /// columns keep their height and the map is smoothed with layers, grass
    /// keeps its terrain, dirt gets a terrain of grass over it, and the
    /// covers are gone; the stones stay a cover.
    #[test]
    fn layer_covers_become_the_grounds_own_layers() {
        let mods = mods();
        let k = known(&mods);
        let mut world = crate::generate::generate(&crate::generate::GenParams { tiles_x: 1, tiles_z: 1, ..Default::default() });
        let reg = &mut world.registry;
        let grass = reg.terrain_by_name("Grass").unwrap().0;
        let dirt = reg.terrain_by_name("Dirt").unwrap().0;
        let mut def = |name: &str, state: &str| {
            let mut c = CoverDef::new(name, [90, 140, 60], &[(state, 1)], 1.0);
            c.soil_only = false;
            reg.add_cover(c)
        };
        let (thin, full, stones) = (def("Grass layers", "conquest:grass_block_layer[layers=3]"), def("Thick grass", "conquest:grass_block_layer[layers=6]"), def("Small stones", "conquest:small_stones"));
        let found = surface_covers(&world.registry, &k);
        let names: Vec<&str> = found.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["Snow", "Grass layers", "Thick grass"], "the map's own snow is layers too");
        let found: Vec<SurfaceCover> = found.into_iter().filter(|c| c.cover == thin || c.cover == full).collect();
        let pos = world.dims[0].ground().positions().next().unwrap();
        let mut tile = Tile::ground(70.0, grass, NO_FLUID);
        for i in 0..crate::TILE_AREA {
            let row = i / 128;
            tile.terrain.set(i, if row >= 48 { dirt } else { grass });
            tile.cover.set(i, [thin, full, stones, 0][row / 32]);
        }
        world.dims[0].ground_mut().insert(pos, tile);
        let before = world.registry.terrains.len();
        let g = to_ground(&world.dims[0], &world.meta, &world.registry, &found);
        assert_eq!(g.columns, 64 * 128);
        let t = g.dimension.ground().view(pos).unwrap();
        assert_eq!((t.top.get(0), t.terrain.get(0), t.cover.get(0)), (70.0, grass, 0), "level with the ground beside it");
        assert_eq!(crate::shapes::decode(t.slabs.get(0)), Some(Some((None, false))), "smoothed");
        assert_eq!((t.top.get(40 * 128), t.cover.get(40 * 128)), (70.0, 0));
        assert_eq!((t.top.get(70 * 128), t.cover.get(70 * 128)), (70.0, stones), "the stones stay");
        assert_eq!(g.registry.terrains.len(), before + 1, "grass over grass needs no terrain, grass over dirt one");
        assert_eq!(t.terrain.get(50 * 128), before as u16);
        let made = &g.registry.terrains[before];
        assert_eq!((made.name.as_str(), g.registry.block(made.strata[0].blocks[0].0).name()), ("Thick grass", "minecraft:grass_block"));
        assert!(g.registry.covers[thin as usize - 1].removed && g.registry.covers[full as usize - 1].removed && !g.registry.covers[stones as usize - 1].removed);
        assert!(g.meta.smooth.on, "the whole map smoothed");
        assert!((0..g.registry.terrains.len()).all(|t| g.meta.smooth.shapes_of(&g.registry, TerrainId(t as u16)) == crate::shapes::ShapeSet::of(&[Shape::Layers, Shape::Slab])), "every terrain with layers, or its slab where it has none");
    }

    /// Jack's "Mixed Upland Layer": one cover of the layers of several
    /// blocks (and small stones) over a terrain. Turned into ground it makes
    /// one terrain of those blocks in their weights, not one a block, and no
    /// other for a second terrain it lies on; a cover whose blocks the
    /// terrain's top already has makes none.
    #[test]
    fn a_cover_of_several_blocks_makes_one_terrain() {
        let mods = mods();
        let k = known(&mods);
        let mut world = crate::generate::generate(&crate::generate::GenParams { tiles_x: 1, tiles_z: 1, ..Default::default() });
        let reg = &mut world.registry;
        let grass = reg.terrain_by_name("Grass").unwrap().0;
        let dirt = reg.terrain_by_name("Dirt").unwrap().0;
        let mut def = |name: &str, plants: &[(&str, u16)]| {
            let mut c = CoverDef::new(name, [90, 140, 60], plants, 1.0);
            c.soil_only = false;
            reg.add_cover(c)
        };
        let upland = def("Upland Layer", &[("conquest:grass_block_layer[layers=3]", 2), ("conquest:sand_layer[layers=2]", 1), ("minecraft:snow[layers=1]", 1), ("conquest:small_stones", 1)]);
        let plain = def("Grass layers", &[("conquest:grass_block_layer[layers=5]", 1)]);
        let found: Vec<SurfaceCover> = surface_covers(&world.registry, &k).into_iter().filter(|c| c.cover == upland || c.cover == plain).collect();
        let pos = world.dims[0].ground().positions().next().unwrap();
        let mut tile = Tile::ground(70.0, grass, NO_FLUID);
        for i in 0..crate::TILE_AREA {
            let row = i / 128;
            tile.terrain.set(i, if row >= 112 { dirt } else { grass });
            tile.cover.set(i, if row < 16 { plain } else { upland });
        }
        world.dims[0].ground_mut().insert(pos, tile);
        let before = world.registry.terrains.len();
        let g = to_ground(&world.dims[0], &world.meta, &world.registry, &found);
        let made: Vec<&TerrainDef> = g.registry.terrains[before..].iter().collect();
        let names: Vec<&str> = made.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(names, ["Upland Layer"], "one terrain for the cover, not one a block nor one a terrain under it (Jack's thousands of \"… on …\")");
        let main = made[0];
        let top: Vec<(&str, u16)> = main.strata[0].blocks.iter().map(|&(b, w)| (g.registry.block(b).name(), w)).collect();
        assert_eq!(top, [("minecraft:grass_block", 2), ("conquest:sand", 1), ("minecraft:snow_block", 1)]);
        assert_eq!(main.strata[1..], g.registry.terrains[grass as usize].strata[1..], "over the grass's own strata");
        let t = g.dimension.ground().view(pos).unwrap();
        assert!((0..16 * 128).all(|i| t.terrain.get(i) == grass && t.cover.get(i) == 0), "grass layers over grass: the grass itself");
        let stones = (16 * 128..crate::TILE_AREA).filter(|&i| t.cover.get(i) == upland).count();
        assert!(stones > 1500 && (16 * 128..crate::TILE_AREA).all(|i| (t.cover.get(i) == upland) == (t.terrain.get(i) == grass || t.terrain.get(i) == dirt)), "the stones stay a cover over the terrain: {stones}");
    }

    /// Jack's "Mixed Upland Layers" left beside the terrain it made: two
    /// covers of layers laid on the same columns. The last laid (the
    /// highest) makes the ground, as in WorldPainter, and neither is left.
    #[test]
    fn stacked_covers_of_layers_all_go() {
        use crate::layer_stack::{Entry, Kind};
        let mods = mods();
        let k = known(&mods);
        let mut world = crate::generate::generate(&crate::generate::GenParams { tiles_x: 1, tiles_z: 1, ..Default::default() });
        let reg = &mut world.registry;
        let dirt = reg.terrain_by_name("Dirt").unwrap().0;
        let mut def = |name: &str, state: &str| {
            let mut c = CoverDef::new(name, [90, 140, 60], &[(state, 1)], 1.0);
            c.soil_only = false;
            reg.add_cover(c)
        };
        let (upland, sand) = (def("Mixed Upland Layers", "conquest:grass_block_layer[layers=3]"), def("Sand Layers", "conquest:sand_layer[layers=2]"));
        let found: Vec<SurfaceCover> = surface_covers(&world.registry, &k).into_iter().filter(|c| c.cover == upland || c.cover == sand).collect();
        let pos = world.dims[0].ground().positions().next().unwrap();
        let mut tile = Tile::ground(70.0, dirt, NO_FLUID);
        for i in 0..crate::TILE_AREA {
            tile.cover.set(i, sand);
            tile.stacked.set(i, &[Entry::new(Kind::Cover, upland, 255)]);
        }
        world.dims[0].ground_mut().insert(pos, tile);
        let g = to_ground(&world.dims[0], &world.meta, &world.registry, &found);
        let t = g.dimension.ground().view(pos).unwrap();
        assert!((0..crate::TILE_AREA).all(|i| t.cover.get(i) == 0 && t.stacked.covers_under(i).is_empty()), "no cover of layers left");
        let top = crate::shapes::top_block(&g.registry, TerrainId(t.terrain.get(0))).unwrap();
        assert_eq!(g.registry.block(top).name(), "conquest:sand", "the last laid wins");
    }

    /// A WorldPainter map of Conquest Reforged, the mod not read: its covers
    /// of layers are found by the blocks the map uses itself. A cover mixing
    /// layers and small stones is offered, and turned into ground where its
    /// layers grow, the stones staying a cover; layers with no full block
    /// of their own use eight of them; a cover lying under plants is turned
    /// into ground, the plants staying on top.
    #[test]
    fn covers_of_layers_are_found_without_the_mod_mixed_and_stacked() {
        use crate::layer_stack::{Entry, Kind};
        let none = HashMap::new();
        let k = Known { vanilla: &|id: &str| matches!(id, "minecraft:grass_block" | "minecraft:snow_block" | "minecraft:snow" | "minecraft:dirt"), mods: &none, families: crate::block_families::none() };
        let mut world = crate::generate::generate(&crate::generate::GenParams { tiles_x: 1, tiles_z: 1, ..Default::default() });
        let reg = &mut world.registry;
        let grass = reg.terrain_by_name("Grass").unwrap().0;
        let mut def = |name: &str, plants: &[(&str, u16)]| {
            let mut c = CoverDef::new(name, [90, 140, 60], plants, 1.0);
            c.soil_only = false;
            reg.add_cover(c)
        };
        let mixed = def("Forest floor", &[("conquest:grass_block_layer[layers=2]", 1), ("conquest:small_stones", 1)]);
        let sand = def("Grass and sand", &[("conquest:grass_and_sand_layer[layers=4]", 1)]);
        let flowers = def("Flowers", &[("minecraft:poppy", 1)]);
        let found = surface_covers(&world.registry, &k);
        let get = |n: u16| found.iter().find(|c| c.cover == n).unwrap_or_else(|| panic!("cover {n} found: {found:?}"));
        assert!(!get(mixed).all_layers() && get(mixed).blocks() == ["minecraft:grass_block"]);
        assert_eq!(get(sand).blocks(), ["conquest:grass_and_sand_layer[layers=8]"]);
        assert!(found.iter().all(|c| c.cover != flowers));
        let pos = world.dims[0].ground().positions().next().unwrap();
        let mut tile = Tile::ground(70.0, grass, NO_FLUID);
        for i in 0..crate::TILE_AREA {
            if i / 128 < 64 {
                tile.cover.set(i, mixed);
            } else {
                // Grass and sand under flowers.
                tile.cover.set(i, flowers);
                tile.stacked.set(i, &[Entry::new(Kind::Cover, sand, 255)]);
            }
        }
        world.dims[0].ground_mut().insert(pos, tile);
        let chosen: Vec<SurfaceCover> = found.into_iter().filter(|c| c.cover == mixed || c.cover == sand).collect();
        let g = to_ground(&world.dims[0], &world.meta, &world.registry, &chosen);
        let t = g.dimension.ground().view(pos).unwrap();
        let (layered, stones) = (0..64 * 128).partition::<Vec<usize>, _>(|&i| t.cover.get(i) == 0);
        assert!(layered.len() > 2000 && stones.len() > 2000, "{} {}", layered.len(), stones.len());
        assert!(layered.iter().all(|&i| t.top.get(i) == 70.0) && stones.iter().all(|&i| t.top.get(i) == 70.0 && t.cover.get(i) == mixed));
        let i = 100 * 128;
        assert_eq!((t.top.get(i), t.cover.get(i), t.stacked.covers_under(i)), (70.0, flowers, vec![]), "the flowers stay on the ground");
        let top = crate::shapes::top_block(&g.registry, TerrainId(t.terrain.get(i))).unwrap();
        assert_eq!(g.registry.block(top).state, "conquest:grass_and_sand_layer[layers=8]");
        assert!(!g.registry.covers[mixed as usize - 1].removed && g.registry.covers[sand as usize - 1].removed);
    }

    /// Jack's ArdaCraft covers, as WorldPainter lays them smooth: whole
    /// layers (the import's `layers=8`) over the ground's precise height.
    /// Turned into ground they keep that precise height, by eighths, level
    /// with the ground with no cover beside them (no seam a block high, as
    /// there was when the ground rose by the cover's thickness).
    /// A cover of Conquest slabs by eighths (`brown_moss_slab`) is found too,
    /// and a shape the mod's recipes give another name (`limestone_slab` is
    /// stone's) knows its full block by them.
    #[test]
    fn covers_keep_their_precise_height_and_slabs_count() {
        let mut mods = mods();
        mods.insert("conquest:brown_moss".into(), vec![]);
        mods.insert("conquest:brown_moss_slab".into(), vec!["layers".into(), "type".into()]);
        mods.insert("conquest:dark_mud_slab".into(), vec!["layers".into(), "type".into()]);
        mods.insert("conquest:limestone_slab".into(), vec!["layers".into(), "type".into()]);
        let name_of = |id: &str| (id == "minecraft:stone").then(|| "Limestone".to_owned());
        let families = crate::block_families::BlockFamilies::from_recipes([("minecraft:stone", "conquest:limestone_slab")], &name_of);
        let k = Known { families: &families, ..known(&mods) };
        assert_eq!(full_block_of("conquest:brown_moss_slab[layers=3,type=bottom]", &k), Some(("conquest:brown_moss".into(), 3)));
        assert_eq!(full_block_of("conquest:brown_moss_slab[layers=8,type=top]", &k), None, "a slab hanging from the block over it");
        assert_eq!(full_block_of("conquest:limestone_slab[layers=8,type=bottom]", &k), Some(("minecraft:stone".into(), 8)));
        assert_eq!(full_block_of("conquest:dark_mud_slab[layers=2,type=bottom]", &k), Some(("conquest:dark_mud_slab[layers=8,type=bottom]".into(), 2)), "no full block of its own");
        let mut world = crate::generate::generate(&crate::generate::GenParams { tiles_x: 1, tiles_z: 1, ..Default::default() });
        let grass = world.registry.terrain_by_name("Grass").unwrap().0;
        let mut c = CoverDef::new("Forest floor", [90, 140, 60], &[("conquest:grass_block_layer[layers=8]", 1)], 1.0);
        c.soil_only = false;
        let floor = world.registry.add_cover(c);
        let found: Vec<SurfaceCover> = surface_covers(&world.registry, &k).into_iter().filter(|c| c.cover == floor).collect();
        let pos = world.dims[0].ground().positions().next().unwrap();
        let mut tile = Tile::ground(70.0, grass, NO_FLUID);
        for i in 0..crate::TILE_AREA {
            // WorldPainter heights 68.7 and 69.3: tops at 69.7 and 70.3,
            // both on the top block at 69.
            tile.top.set(i, if i % 2 == 0 { 69.7 } else { 70.3 });
            tile.cover.set(i, floor);
        }
        world.dims[0].ground_mut().insert(pos, tile);
        let g = to_ground(&world.dims[0], &world.meta, &world.registry, &found);
        let t = g.dimension.ground().view(pos).unwrap();
        assert_eq!((t.top.get(0), t.top.get(1)), (69.7, 70.3), "the precise height kept");
    }
}
