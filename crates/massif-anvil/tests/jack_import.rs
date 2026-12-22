//! Jack's Middle-earth WorldPainter map, imported as the app imports it,
//! against what he reported: only when asked, with his `.world` and a
//! Conquest Reforged instance:
//! `MASSIF_JACK_WORLD=<.world> MASSIF_CONQUEST_INSTANCE=<instance dir>`
//! `cargo test --release -p massif-anvil --test jack_import -- --nocapture`.

use massif_core::shapes::Known;
use massif_core::surface_layers::{surface_covers, to_ground};
use std::collections::HashMap;

#[derive(Clone)]
struct Mods {
    mods: HashMap<String, Vec<String>>,
    families: massif_core::block_families::BlockFamilies,
    target: massif_anvil::Target,
}

fn mods(inst: &str) -> Mods {
    let inst = massif_assets::instance::Instance::read(std::path::Path::new(inst)).expect("an instance");
    let version = inst.minecraft.clone().unwrap_or_else(|| "1.20.1".to_owned());
    let jar = massif_assets::find_jars().into_iter().find(|j| j.version == version).expect("the game's jar");
    let cat = massif_assets::load_with_mods(&jar.path, &jar.version, &inst.files()).expect("the catalogue");
    let names: HashMap<&str, &str> = cat.blocks.iter().map(|b| (b.id.as_str(), b.name.as_str())).collect();
    let name_of = |id: &str| names.get(id).map(|n| (*n).to_owned());
    let families = massif_core::block_families::BlockFamilies::from_recipes(cat.stonecutting.iter().map(|(a, b)| (a.as_str(), b.as_str())), &name_of);
    let props = |id: &str| cat.definitions.get(id).map(|d| d.properties.iter().map(|p| p.name.clone()).collect()).or_else(|| cat.state_properties.get(id).cloned()).unwrap_or_default();
    let mut mods: HashMap<String, Vec<String>> = cat.blocks.iter().filter(|b| !b.id.starts_with("minecraft:")).map(|b| (b.id.clone(), props(&b.id))).collect();
    for id in cat.definitions.keys().filter(|id| !id.starts_with("minecraft:")) {
        mods.entry(id.clone()).or_insert_with(|| props(id));
    }
    Mods { mods, families, target: massif_anvil::Target::release(&version).unwrap() }
}

/// Columns of each terrain on the ground.
fn terrain_columns(dim: &massif_core::world::Dimension) -> HashMap<u16, usize> {
    let mut counts: HashMap<u16, usize> = HashMap::new();
    for pos in dim.ground().positions() {
        if let Some(tile) = dim.ground().view(pos) {
            match tile.terrain.uniform_value() {
                Some(v) => *counts.entry(v).or_default() += massif_core::TILE_AREA,
                None => tile.terrain.dense().iter().for_each(|v| *counts.entry(*v).or_default() += 1),
            }
        }
    }
    counts
}

#[test]
fn jacks_world_imports_as_he_painted_it() {
    let (Ok(path), Ok(inst)) = (std::env::var("MASSIF_JACK_WORLD"), std::env::var("MASSIF_CONQUEST_INSTANCE")) else {
        eprintln!("MASSIF_JACK_WORLD and MASSIF_CONQUEST_INSTANCE not set: skipping");
        return;
    };
    let t = std::time::Instant::now();
    // Jack's file is a download cut short: read as far as it goes.
    let progress = massif_legacy::worldpainter::ImportProgress::default();
    progress.salvage.store(true, std::sync::atomic::Ordering::Relaxed);
    let (world, report) = massif_legacy::worldpainter::import_world(std::path::Path::new(&path), Some(&progress)).expect("the world");
    eprintln!("imported in {:.1} s: {} tiles, {} terrains, {} covers, cut short {}", t.elapsed().as_secs_f32(), report.tiles, world.registry.terrains.len(), world.registry.covers.len(), report.cut_short);
    let m = mods(&inst);
    let vanilla = |id: &str| id.strip_prefix("minecraft:").is_some_and(|s| m.target.has_block(s));
    let known = Known { vanilla: &vanilla, mods: &m.mods, families: &m.families };
    let reg = &world.registry;

    // The custom terrains and how their blocks are mixed.
    for t in reg.terrains.iter().filter(|t| t.group == "Imported" || t.strata.first().is_some_and(|s| s.blocks.len() > 1)) {
        let Some(s) = t.strata.first() else {
            eprintln!("terrain {:<36} (no definition: after the cut)", t.name);
            continue;
        };
        eprintln!("terrain {:<36} {:?} {:?}", t.name, s.mix, s.blocks.iter().map(|b| (reg.block(b.0).name(), b.1)).take(5).collect::<Vec<_>>());
    }
    // His blob terrains seen from above, as imported before (patches of
    // the same size) and now (blobs), into MASSIF_JACK_SHOTS as PPM, and
    // the registry for the app's renders of their settings.
    if let Some(dir) = std::env::var_os("MASSIF_JACK_SHOTS").map(std::path::PathBuf::from) {
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("registry.json"), serde_json::to_vec(reg).unwrap()).unwrap();
        for t in reg.terrains.iter().filter(|t| matches!(t.strata.first().map(|s| s.mix), Some(massif_core::registry::Mix::Blobs { .. }))) {
            let s = &t.strata[0];
            let massif_core::registry::Mix::Blobs { size, .. } = s.mix else { continue };
            let before = massif_core::registry::Stratum { mix: massif_core::registry::Mix::Patches { size }, ..s.clone() };
            const N: usize = 160;
            let mut ppm = format!("P6 {} {N} 255\n", 2 * N + 8).into_bytes();
            for z in 0..N {
                for half in 0..2 {
                    for x in 0..N {
                        let st = if half == 0 { &before } else { s };
                        let b = massif_core::compose::stratum_block(st, x as i32, 64, z as i32, world.meta.seed as u64);
                        ppm.extend_from_slice(&reg.block(b).color);
                    }
                    if half == 0 {
                        ppm.extend(std::iter::repeat_n(255u8, 8 * 3));
                    }
                }
            }
            std::fs::write(dir.join(format!("blobs-{}.ppm", t.name.replace([' ', '/'], "-"))), ppm).unwrap();
        }
    }
    // The covers, those of layers marked.
    let found = surface_covers(reg, &known);
    for (k, def) in reg.covers.iter().enumerate().filter(|(_, d)| !d.removed) {
        let layered = found.iter().any(|c| c.cover == k as u16 + 1);
        eprintln!("cover {:>3} {:<40} {} {:?}", k + 1, def.name, if layered { "LAYERS" } else { "      " }, def.plants.iter().map(|p| p.0.as_str()).take(4).collect::<Vec<_>>());
    }
    for c in &found {
        let plants: Vec<String> = reg.covers[c.cover as usize - 1].plants.iter().zip(&c.plants).map(|(p, f)| format!("{} -> {:?}", p.0, f.as_ref().map(|f| &f.0))).collect();
        eprintln!("layers of {}: {plants:?}", c.name);
    }
    assert!(reg.terrains.iter().all(|t| !t.name.contains(" on ")), "no terrain of a cover on a terrain at import");

    // Every cover of layers made the ground's own, as the import report
    // offers by default.
    // What the conversion made before 1.3: a terrain for each cover and
    // terrain under it whose top lacks the cover's blocks.
    let mut pairs = std::collections::HashSet::new();
    let seed = world.meta.seed as u64;
    for pos in world.dims[0].ground().positions() {
        let Some(tile) = world.dims[0].ground().view(pos) else { continue };
        let (ox, oz) = pos.origin();
        for i in 0..massif_core::TILE_AREA {
            let Some(c) = tile.stacked.covers_under(i).iter().chain(std::iter::once(&tile.cover.get(i))).find_map(|c| found.iter().find(|f| f.cover == *c)) else { continue };
            let Some(g) = reg.covers[c.cover as usize - 1].growth(ox + (i & 127) as i32, oz + (i >> 7) as i32, seed) else { continue };
            if !matches!(c.plants.get(g.plant), Some(Some(_))) {
                continue;
            }
            let base = tile.terrain.get(i);
            let tops: Vec<&str> = reg.terrain(massif_core::TerrainId(base)).strata.first().map(|s| s.blocks.iter().map(|b| reg.block(b.0).name()).collect()).unwrap_or_default();
            if !c.blocks().iter().all(|b| tops.contains(b)) {
                pairs.insert((c.cover, base));
            }
        }
    }
    eprintln!("terrains the conversion made before (one a cover and terrain under it): {}", pairs.len());
    let before = reg.terrains.len();
    let t = std::time::Instant::now();
    let g = to_ground(&world.dims[0], &world.meta, reg, &found);
    let made: Vec<&str> = g.registry.terrains[before..].iter().map(|t| t.name.as_str()).collect();
    eprintln!("to ground in {:.1} s: {} columns, {} covers, {} terrains made: {:?}", t.elapsed().as_secs_f32(), g.columns, found.len(), made.len(), &made[..made.len().min(40)]);
    let counts = terrain_columns(&g.dimension);
    let on = made.iter().filter(|n| n.contains(" on ")).count();
    eprintln!("terrains named \"… on …\": {on}");
    assert!(made.len() <= found.len(), "one terrain a cover at most, not one a cover and terrain: {} for {} covers", made.len(), found.len());
    // Covers of layers left on the ground beside the terrain they made.
    let mut left: HashMap<u16, usize> = HashMap::new();
    for pos in g.dimension.ground().positions() {
        let Some(tile) = g.dimension.ground().view(pos) else { continue };
        for i in 0..massif_core::TILE_AREA {
            for c in tile.stacked.covers_under(i).into_iter().chain(std::iter::once(tile.cover.get(i))) {
                if found.iter().any(|f| f.cover == c && f.all_layers()) {
                    *left.entry(c).or_default() += 1;
                }
            }
        }
    }
    for (c, n) in &left {
        eprintln!("left: {} on {n} columns", g.registry.covers[*c as usize - 1].name);
    }
    let _ = counts;

    // Steep slopes (Jack: "still stepped"): the columns of the converted
    // map that rise or fall half a block or more to a neighbour, and those
    // of them left a whole block (no piece of their own height), by
    // terrain; every 7th tile.
    use massif_core::shapes::{Shape, ShapeSet, choose, family, surface_block, usable};
    let (dim, reg2, meta) = (&g.dimension, &g.registry, &g.meta);
    let mut steep: HashMap<String, (usize, usize)> = HashMap::new();
    let mut stages = [0usize; 4];
    let mut fam_cache: HashMap<massif_core::BlockId, massif_core::shapes::Family> = HashMap::new();
    for (n, pos) in dim.ground().positions().enumerate() {
        if n % 7 != 0 {
            continue;
        }
        let Some(tile) = dim.ground().view(pos) else { continue };
        let (ox, oz) = pos.origin();
        for c in massif_core::shapes::plan_tile(dim, &meta.smooth, pos) {
            stages[0] += 1;
            let i = c.cell as usize;
            let (lx, lz) = (i % 128, i / 128);
            if lx == 0 || lz == 0 || lx == 127 || lz == 127 || tile.fluid.get(i) as f32 > tile.top.get(i) {
                continue;
            }
            stages[1] += 1;
            let h = tile.top.get(i);
            let rise = [i - 1, i + 1, i - 128, i + 128].iter().map(|&j| (tile.top.get(j) - h).abs()).fold(0f32, f32::max);
            if !(0.5..3.0).contains(&rise) {
                continue;
            }
            stages[2] += 1;
            let Some(b) = surface_block(reg2, c.terrain, ox + lx as i32, c.y1 - 1, oz + lz as i32, meta.seed as u64) else { continue };
            let f = fam_cache.entry(b).or_insert_with(|| family(reg2.block(b).name(), &known));
            let may = usable(meta.smooth.shapes_of(reg2, c.terrain), f);
            let piece = choose(&c, may, f.slab_layers);
            let e = steep.entry(format!("{} ({})", reg2.terrain(c.terrain).name, reg2.block(b).name())).or_default();
            e.0 += 1;
            if piece.is_none() && c.eighths != 8 {
                e.1 += 1;
            }
            let _ = (Shape::Layers, ShapeSet::NONE);
        }
    }
    let mut steep: Vec<(String, (usize, usize))> = steep.into_iter().collect();
    steep.sort_by_key(|s| std::cmp::Reverse(s.1.0));
    let (all, whole) = steep.iter().fold((0, 0), |a, s| (a.0 + s.1.0, a.1 + s.1.1));
    eprintln!("stages {stages:?}, smooth on {}", meta.smooth.on);
    eprintln!("steep columns: {all}, left whole blocks: {whole} ({:.1} %)", whole as f64 * 100.0 / all.max(1) as f64);
    for (name, (n, w)) in steep.iter().take(30) {
        eprintln!("  {n:>8} steep, {w:>8} whole  {name}");
    }
    let mut world = world;
    let massif_core::surface_layers::Grounded { dimension, meta, registry, .. } = g;
    (world.dims[0], world.meta, world.registry) = (dimension, meta, registry);
    objects_keep_the_layers(&mut world, &m);
    streams_stay_under_their_banks(&mut world);
    assert!(left.is_empty(), "covers all of layers are gone from the ground");
}

/// Jack: "trees turn the layered ground around them into full blocks".
/// Tiles with trees painted, exported with their objects and without:
/// the columns whose top is a piece of layers or slab without the objects
/// and a whole block with them, where the objects left the ground block
/// as it was (no block of theirs sunk into it).
fn objects_keep_the_layers(world: &mut massif_core::world::World, m: &Mods) {
    let dim = &world.dims[0];
    let mut by_objects: Vec<(usize, massif_core::coords::TilePos)> = dim.ground().positions().map(|p| (dim.ground().view(p).map_or(0, |t| (0..massif_core::TILE_AREA).filter(|&i| t.objects.get(i) != 0).count()), p)).collect();
    by_objects.sort_by_key(|b| (std::cmp::Reverse(b.0), b.1.x, b.1.z));
    let (mut partial, mut lost) = (0usize, 0usize);
    let mut why: HashMap<String, usize> = HashMap::new();
    for &(_, pos) in by_objects.iter().step_by(40).take(8) {
        let with = export_tile(world, m, pos, "with");
        let removed: Vec<bool> = world.registry.object_layers.iter().map(|l| l.removed).collect();
        world.registry.object_layers.iter_mut().for_each(|l| l.removed = true);
        let without = export_tile(world, m, pos, "without");
        world.registry.object_layers.iter_mut().zip(&removed).for_each(|(l, r)| l.removed = *r);
        for (k, (a, b)) in without.iter().zip(&with).enumerate() {
            // The top of each column: its piece, if a partial block.
            let Some((y, top)) = a else { continue };
            if !is_partial(top) {
                continue;
            }
            partial += 1;
            let Some((_, top2)) = b else { continue };
            let below_same = with.get(k).and_then(|w| w.as_ref()).is_some_and(|w| w.0 >= *y);
            if !is_partial(top2) && below_same {
                lost += 1;
                *why.entry(top2.clone()).or_default() += 1;
            }
        }
    }
    eprintln!("columns with a piece of layers without the objects: {partial}, a whole block with them: {lost} ({:.2} %)", lost as f64 * 100.0 / partial.max(1) as f64);
    let mut why: Vec<(String, usize)> = why.into_iter().collect();
    why.sort_by_key(|w| std::cmp::Reverse(w.1));
    eprintln!("their top with the objects: {:?}", &why[..why.len().min(15)]);
}

/// A brook painted across the most layered land of the map: the columns
/// whose water stands over a dry neighbour's land.
fn streams_stay_under_their_banks(world: &mut massif_core::world::World) {
    use massif_core::streams::StreamDef;
    world.registry.streams = vec![StreamDef { name: "Brook".into(), cut: 0.5, max_depth: 1.5, ..Default::default() }];
    let defs = world.registry.streams.clone();
    let dim = &world.dims[0];
    // The tile with the most dry columns between whole blocks, the first
    // in order among equals.
    let pos = dim.ground().positions().max_by_key(|&p| (dim.ground().view(p).map_or(0, |t| (0..massif_core::TILE_AREA).filter(|&i| (t.fluid.get(i) as i32) <= massif_core::ops::wet_top(t.top.get(i)) && (t.top.get(i) - t.top.get(i).round()).abs() > 0.05).count()), std::cmp::Reverse((p.x, p.z)))).unwrap();
    let (ox, oz) = pos.origin();
    let count = |world: &massif_core::world::World| {
        let g = world.dims[0].ground();
        let at = |x: i32, z: i32| g.view(massif_core::coords::TilePos::containing(x, z)).map(|t| {
            let i = massif_core::coords::local_index(x, z);
            (t.top.get(i), t.fluid.get(i), t.streams.get(i))
        });
        let (mut wet, mut over, mut brook, mut brook_over) = (0, 0, 0, 0);
        for z in oz - 8..oz + 136 {
            for x in ox - 8..ox + 136 {
                // Water in its top block at least; over a bank where it
                // fills a block that is air beside it.
                let Some((h, f, n)) = at(x, z) else { continue };
                if (f as i32) <= massif_core::ops::wet_top(h) {
                    continue;
                }
                let o = [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|d| at(x + d.0, z + d.1).is_some_and(|(nh, nf, _)| (nf as i32) <= massif_core::ops::wet_top(nh) && f as i32 > massif_core::ops::wet_top(nh) + 1)) as usize;
                wet += 1;
                over += o;
                if n != 0 {
                    brook += 1;
                    brook_over += o;
                }
            }
        }
        (wet, over, brook, brook_over)
    };
    let before = count(world);
    let mut history = massif_core::History::default();
    history.begin("stream", 0);
    {
        let mut edit = history.edit(world, 0);
        let brush = massif_core::Brush { radius: 3.0, ..Default::default() };
        for k in 0..128 {
            let (x, z) = (ox as f32 + k as f32, oz as f32 + 64.0 + 20.0 * (k as f32 / 20.0).sin());
            massif_core::streams::paint(&mut edit, &brush, x, z, 1, 0);
        }
    }
    // Made as the export makes them.
    let mut baked = world.clone();
    massif_core::streams::bake(&mut baked.dims[0], &defs);
    let after = count(&baked);
    eprintln!("a brook across tile {pos:?}: water columns, over a dry bank, of the brook, of the brook over a dry bank: before {before:?}, after {after:?}");
}

fn is_partial(b: &str) -> bool {
    b.contains("_layer") || b.contains("_slab") || b == "minecraft:snow" || b.contains("stairs")
}

/// Tile `pos` exported: of each column, the highest ground block under
/// its objects and plants (the first from Y 320 down that is not air, a
/// plant, leaves or wood) and its height.
fn export_tile(world: &massif_core::world::World, m: &Mods, pos: massif_core::coords::TilePos, name: &str) -> Vec<Option<(i32, String)>> {
    let dir = std::env::temp_dir().join(format!("massif-jack-objects-{name}"));
    let _ = std::fs::remove_dir_all(&dir);
    let options = massif_anvil::ExportOptions { area: Some((pos, pos)), target: m.target.clone(), mod_blocks: std::sync::Arc::new(m.mods.clone()), families: std::sync::Arc::new(m.families.clone()), ..Default::default() };
    massif_anvil::export(world, &dir, &options, &Default::default()).expect("the export");
    let (ox, oz) = pos.origin();
    let tile = world.dims[0].ground().view(pos).unwrap();
    let mut out = Vec::with_capacity(massif_core::TILE_AREA);
    let mut chunks: HashMap<(i32, i32), fastanvil::JavaChunk> = HashMap::new();
    for i in 0..massif_core::TILE_AREA {
        let (x, z) = (ox + (i % 128) as i32, oz + (i / 128) as i32);
        let (cx, cz) = (x >> 4, z >> 4);
        let chunk = chunks.entry((cx, cz)).or_insert_with(|| {
            let file = std::fs::File::open(dir.join("region").join(format!("r.{}.{}.mca", cx >> 5, cz >> 5))).unwrap();
            let data = fastanvil::Region::from_stream(file).unwrap().read_chunk((cx & 31) as usize, (cz & 31) as usize).unwrap().unwrap();
            fastanvil::JavaChunk::from_bytes(&data).unwrap()
        });
        use fastanvil::Chunk;
        // From a little over the ground down.
        let top = massif_core::compose::block_top(tile.top.get(i));
        let mut found = None;
        for y in (top - 3..top + 2).rev() {
            let name = chunk.block((x & 15) as usize, y as isize, (z & 15) as usize).map_or_else(String::new, |b| b.name().to_owned());
            let skip = name.is_empty() || name.ends_with("air") || name == "minecraft:water" || ["leaves", "log", "wood", "branch", "twig", "reed", "grass", "fern", "sedge", "rush", "flower", "bush", "sapling", "fallen", "carpet"].iter().any(|w| name.contains(w)) && !name.contains("_layer") && !name.contains("grass_block");
            if !skip {
                found = Some((y, name));
                break;
            }
        }
        out.push(found);
    }
    out
}

/// Jack and Alexei: bands on slopes smoothed with layers. Jack's map as
/// saved by Massif (`MASSIF_JACK_MASSIF`, with `MASSIF_CONQUEST_INSTANCE`):
/// a few of its sloping tiles exported, and on them, per hundred columns,
/// the sides of whole blocks that show beside air, water or fewer than
/// eight layers, and the columns whose surface is off the land's height by
/// more than half an eighth.
#[test]
fn jacks_slopes_show_no_bands() {
    let (Ok(path), Ok(inst)) = (std::env::var("MASSIF_JACK_MASSIF"), std::env::var("MASSIF_CONQUEST_INSTANCE")) else {
        eprintln!("MASSIF_JACK_MASSIF and MASSIF_CONQUEST_INSTANCE not set: skipping");
        return;
    };
    let mut world = massif_format::load(std::path::Path::new(&path)).expect("the map");
    let m = mods(&inst);
    // His covers of layers made the ground's own, as the app offers.
    let vanilla = |id: &str| id.strip_prefix("minecraft:").is_some_and(|s| m.target.has_block(s));
    let known = Known { vanilla: &vanilla, mods: &m.mods, families: &m.families };
    let found = surface_covers(&world.registry, &known);
    let g = to_ground(&world.dims[0], &world.meta, &world.registry, &found);
    (world.dims[0], world.meta, world.registry) = (g.dimension, g.meta, g.registry);
    world.meta.smooth.on = true;
    let dim = &world.dims[0];
    // The tiles with the most columns smoothed with layers beside a step,
    // every 5th tile.
    use massif_core::shapes::Shape;
    let layered: Vec<bool> = (0..world.registry.terrains.len()).map(|t| world.meta.smooth.shapes_of(&world.registry, massif_core::registry::TerrainId(t as u16)).has(Shape::Layers)).collect();
    let mut tiles: Vec<(usize, massif_core::coords::TilePos)> = dim.ground().positions().step_by(5).map(|p| (massif_core::shapes::plan_tile(dim, &world.meta.smooth, p).iter().filter(|c| c.up != 0 && layered.get(c.terrain.index()) == Some(&true)).count(), p)).collect();
    tiles.sort_by_key(|t| (std::cmp::Reverse(t.0), t.1.x, t.1.z));
    let (mut faces, mut off, mut columns) = (0usize, 0usize, 0usize);
    let mut by: HashMap<String, usize> = HashMap::new();
    // MASSIF_LAYERS_KEEP=<dir>: the first tile's export kept there, its
    // layered columns' blocks listed in probes.txt for the game.
    let keep = std::env::var_os("MASSIF_LAYERS_KEEP").map(std::path::PathBuf::from);
    for (n, &(_, pos)) in tiles.iter().take(3).enumerate() {
        let kept = keep.as_ref().filter(|_| n == 0);
        let dir = kept.cloned().unwrap_or_else(|| std::env::temp_dir().join(format!("massif-jack-bands-{}-{}", pos.x, pos.z)));
        let mut probes = String::new();
        let _ = std::fs::remove_dir_all(&dir);
        let options = massif_anvil::ExportOptions { area: Some((pos, pos)), target: m.target.clone(), mod_blocks: std::sync::Arc::new(m.mods.clone()), families: std::sync::Arc::new(m.families.clone()), ..Default::default() };
        massif_anvil::export(&world, &dir, &options, &Default::default()).expect("the export");
        let mut chunks: HashMap<(i32, i32), fastanvil::JavaChunk> = HashMap::new();
        let mut state = |x: i32, y: i32, z: i32| -> String {
            use fastanvil::Chunk;
            let (cx, cz) = (x >> 4, z >> 4);
            let chunk = chunks.entry((cx, cz)).or_insert_with(|| {
                let file = std::fs::File::open(dir.join("region").join(format!("r.{}.{}.mca", cx >> 5, cz >> 5))).unwrap();
                let data = fastanvil::Region::from_stream(file).unwrap().read_chunk((cx & 31) as usize, (cz & 31) as usize).unwrap().unwrap();
                fastanvil::JavaChunk::from_bytes(&data).unwrap()
            });
            chunk.block((x & 15) as usize, y as isize, (z & 15) as usize).map_or_else(String::new, |b| b.encoded_description().to_owned())
        };
        let tile = world.dims[0].ground().view(pos).unwrap();
        let (ox, oz) = pos.origin();
        let ground = |s: &str| !s.is_empty() && !s.starts_with("minecraft:air") && !s.starts_with("minecraft:water") && !s.contains("leaves") && !s.contains("log");
        let open = |s: &str| s.is_empty() || s.starts_with("minecraft:air") || s.starts_with("minecraft:water") || (s.contains("layers=") && !s.contains("layers=8"));
        for i in 0..massif_core::TILE_AREA {
            let (lx, lz) = ((i % 128) as i32, (i / 128) as i32);
            if lx == 0 || lz == 0 || lx == 127 || lz == 127 || tile.fluid.get(i) as f32 > tile.top.get(i) || tile.objects.get(i) != 0 || tile.cover.get(i) != 0 {
                continue;
            }
            let (x, z) = (ox + lx, oz + lz);
            let h = tile.top.get(i);
            let top = h.floor() as i32;
            // Its surface: its highest block of the ground, by its layers.
            let Some((y, s)) = (top - 2..=top + 1).rev().map(|y| (y, state(x, y, z))).find(|(_, s)| ground(s)) else { continue };
            // Only the columns smoothed with layers.
            if !(top - 2..=top + 1).any(|y| state(x, y, z).contains("layers=")) || !s.contains("_layer") && !s.starts_with("minecraft:snow") && !(top - 2..=top).any(|y| state(x, y, z).contains("_layer")) {
                continue;
            }
            columns += 1;
            if kept.is_some() {
                for y in top - 2..=top + 1 {
                    let s = state(x, y, z);
                    let (name, props) = s.split_once('|').unwrap_or((&s, ""));
                    probes.push_str(&format!("{x} {y} {z} {}\n", if props.is_empty() { name.to_owned() } else { format!("{name}[{props}]") }));
                }
            }
            let n = s.split(['|', ',']).find_map(|p| p.strip_prefix("layers=")).and_then(|n| n.parse::<f32>().ok()).filter(|_| !s.contains("_slab") || s.contains("type=bottom"));
            let surface = y as f32 + n.map_or(1.0, |n| n / 8.0);
            off += ((surface - h).abs() > 1.0 / 16.0 + 1e-3) as usize;
            for y in top - 2..=top {
                let s = state(x, y, z);
                if ground(&s) && !s.contains("layers=") {
                    for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                        if open(&state(x + dx, y, z + dz)) {
                            faces += 1;
                            let j = (lz + dz) as usize * 128 + (lx + dx) as usize;
                            let drop = (h - tile.top.get(j)).floor() as i32;
                            *by.entry(format!("{} (drop {})", s.split('|').next().unwrap_or(""), drop.min(3))).or_default() += 1;
                        }
                    }
                }
            }
        }
        if kept.is_some() {
            std::fs::write(dir.join("probes.txt"), probes).unwrap();
        } else {
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
    let mut by: Vec<_> = by.into_iter().collect();
    by.sort_by_key(|b| std::cmp::Reverse(b.1));
    for (k, n) in by.iter().take(15) {
        eprintln!("  {n:>6} {k}");
    }
    eprintln!("Jack's slopes: {columns} columns; sides of whole blocks showing {:.1} per 100 columns; surface off the land {:.1} %", faces as f64 * 100.0 / columns.max(1) as f64, off as f64 * 100.0 / columns.max(1) as f64);
}

/// Jack: Conquest Reforged's trees on layered ground. Jack's map as saved
/// by Massif (`MASSIF_JACK_MASSIF`, with `MASSIF_CONQUEST_INSTANCE`): the
/// wooded tile with the most layered columns beside a step and some water
/// exported, and the feet of its Conquest trunks (down=true) counted: on
/// layers, on a whole block, or sunk into the ground. With
/// `MASSIF_JACK_SHOW=<dir>`, the 3 × 3 tiles around it are kept there as a
/// world for the game, and the trunks on layers are listed in trunks.txt.
#[test]
fn jacks_trunks_stand_on_the_layers() {
    let (Ok(path), Ok(inst)) = (std::env::var("MASSIF_JACK_MASSIF"), std::env::var("MASSIF_CONQUEST_INSTANCE")) else {
        eprintln!("MASSIF_JACK_MASSIF and MASSIF_CONQUEST_INSTANCE not set: skipping");
        return;
    };
    let mut world = massif_format::load(std::path::Path::new(&path)).expect("the map");
    let m = mods(&inst);
    let vanilla = |id: &str| id.strip_prefix("minecraft:").is_some_and(|s| m.target.has_block(s));
    let known = Known { vanilla: &vanilla, mods: &m.mods, families: &m.families };
    let found = surface_covers(&world.registry, &known);
    let g = to_ground(&world.dims[0], &world.meta, &world.registry, &found);
    (world.dims[0], world.meta, world.registry) = (g.dimension, g.meta, g.registry);
    world.meta.smooth.on = true;
    let dim = &world.dims[0];
    use massif_core::shapes::Shape;
    let layered: Vec<bool> = (0..world.registry.terrains.len()).map(|t| world.meta.smooth.shapes_of(&world.registry, massif_core::registry::TerrainId(t as u16)).has(Shape::Layers)).collect();
    // Wooded (a quarter of its columns under a tree layer), with water;
    // every 3rd tile in a fixed order (the map keeps its tiles unordered).
    let mut all: Vec<massif_core::coords::TilePos> = dim.ground().positions().collect();
    all.sort_by_key(|p| (p.z, p.x));
    let pos = all
        .into_iter()
        .step_by(3)
        .filter(|&p| {
            dim.ground().view(p).is_some_and(|t| {
                let trees = (0..massif_core::TILE_AREA).filter(|&i| t.objects.get(i) != 0).count();
                let wet = (0..massif_core::TILE_AREA).filter(|&i| t.fluid.get(i) as f32 > t.top.get(i)).count();
                trees > massif_core::TILE_AREA / 4 && wet > 50
            })
        })
        .max_by_key(|&p| (massif_core::shapes::plan_tile(dim, &world.meta.smooth, p).iter().filter(|c| c.up != 0 && layered.get(c.terrain.index()) == Some(&true)).count(), std::cmp::Reverse((p.x, p.z))))
        .expect("a wooded tile with water");
    let mut lifts: HashMap<(i16, u16, bool), usize> = HashMap::new();
    for l in world.registry.object_layers.iter().filter(|l| !l.removed) {
        for o in &l.objects {
            let def = &world.registry.objects[o.0 as usize];
            *lifts.entry((def.rules.as_ref().map_or(0, |r| r.offset), def.anchor[1], def.rules.as_ref().is_some_and(|r| r.fixed_height))).or_insert(0) += 1;
        }
    }
    eprintln!("Jack's objects by (offset, anchor y, fixed height): {lifts:?}; sinks {:?}", world.registry.object_layers.iter().map(|l| l.sink).collect::<std::collections::BTreeSet<_>>());
    let show = std::env::var_os("MASSIF_JACK_SHOW").map(std::path::PathBuf::from);
    let dir = show.clone().unwrap_or_else(|| std::env::temp_dir().join("massif-jack-trunks"));
    let _ = std::fs::remove_dir_all(&dir);
    let area = if show.is_some() { (massif_core::coords::TilePos::new(pos.x - 1, pos.z - 1), massif_core::coords::TilePos::new(pos.x + 1, pos.z + 1)) } else { (pos, pos) };
    let options = massif_anvil::ExportOptions { area: Some(area), target: m.target.clone(), mod_blocks: std::sync::Arc::new(m.mods.clone()), families: std::sync::Arc::new(m.families.clone()), ..Default::default() };
    massif_anvil::export(&world, &dir, &options, &Default::default()).expect("the export");
    let mut chunks: HashMap<(i32, i32), fastanvil::JavaChunk> = HashMap::new();
    let mut state = |x: i32, y: i32, z: i32| -> String {
        use fastanvil::Chunk;
        let (cx, cz) = (x >> 4, z >> 4);
        let chunk = chunks.entry((cx, cz)).or_insert_with(|| {
            let file = std::fs::File::open(dir.join("region").join(format!("r.{}.{}.mca", cx >> 5, cz >> 5))).unwrap();
            let data = fastanvil::Region::from_stream(file).unwrap().read_chunk((cx & 31) as usize, (cz & 31) as usize).unwrap().unwrap();
            fastanvil::JavaChunk::from_bytes(&data).unwrap()
        });
        chunk.block((x & 15) as usize, y as isize, (z & 15) as usize).map_or_else(String::new, |b| b.encoded_description().to_owned())
    };
    let (ox, oz) = pos.origin();
    let tile = dim.ground().view(pos).unwrap();
    let (mut on_layers, mut whole, mut sunk) = (0, 0, 0);
    let mut list = String::new();
    let mut why: HashMap<String, usize> = HashMap::new();
    for i in 0..massif_core::TILE_AREA {
        let (x, z) = (ox + (i % 128) as i32, oz + (i / 128) as i32);
        let y1 = massif_core::compose::block_top(tile.top.get(i));
        // The lowest block reaching down over the ground's top, from a
        // block under it to two over.
        for y in y1 - 1..=y1 + 1 {
            let s = state(x, y, z);
            let wood = ["_log", "stump", "_wood", "trunk"].iter().any(|w| s.split('|').next().unwrap_or("").contains(w));
            if s.starts_with("minecraft:") || !s.contains("down=true") || !wood {
                continue;
            }
            let under = state(x, y - 1, z);
            let name = under.split('|').next().unwrap_or("").to_owned();
            if y < y1 {
                sunk += 1;
            } else if name.contains("_layer") || name == "minecraft:snow" {
                on_layers += 1;
                list.push_str(&format!("{x} {y} {z} {s} on {under}\n"));
            } else if !name.ends_with("air") {
                whole += 1;
                let e = ((tile.top.get(i) - (y1 - 1) as f32) * 8.0).round() as i32;
                *why.entry(format!("{} e{}", name, if e < 8 { "<8" } else if e == 8 { "=8" } else { ">8" })).or_insert(0) += 1;
            }
            break;
        }
    }
    eprintln!("Jack's trunks on tile {pos:?} (origin {ox}, {oz}): Conquest feet (down=true) on layers {on_layers}, on a whole block {whole}, sunk {sunk}");
    let mut why: Vec<_> = why.into_iter().collect();
    why.sort_by_key(|w| std::cmp::Reverse(w.1));
    for (w, n) in why.iter().take(12) {
        eprintln!("  {n:5} on {w}");
    }
    // The water over the layered ground: each block from the top block to
    // the water's surface is water or a piece waterlogged; a piece left dry
    // under the surface is counted.
    let (mut wet, mut dry, mut water) = (0, 0, 0);
    let mut probes = String::new();
    for i in 0..massif_core::TILE_AREA {
        let (x, z) = (ox + (i % 128) as i32, oz + (i / 128) as i32);
        let f = tile.fluid.get(i) as i32;
        let y1 = massif_core::compose::block_top(tile.top.get(i));
        if f == massif_core::NO_FLUID as i32 || f < y1 - 1 || !layered.get(tile.terrain.get(i) as usize).copied().unwrap_or(false) {
            continue;
        }
        for y in y1 - 1..=f.min(y1 + 1) {
            let s = state(x, y, z);
            let (name, props) = s.split_once('|').unwrap_or((s.as_str(), ""));
            if name == "minecraft:water" {
                water += 1;
                probes.push_str(&format!("{x} {y} {z} minecraft:water\n"));
            } else if props.contains("waterlogged=true") {
                wet += 1;
                probes.push_str(&format!("{x} {y} {z} {name}[waterlogged=true]\n"));
            } else if props.contains("waterlogged=false") && y < f {
                dry += 1;
            }
        }
    }
    eprintln!("Jack's water on layers: blocks of water {water}, pieces waterlogged {wet}, pieces dry under the surface {dry}");
    if show.is_some() {
        std::fs::write(dir.join("trunks.txt"), list).unwrap();
        std::fs::write(dir.join("water.txt"), probes).unwrap();
    }
}
