//! End-to-end export checks. The exported region files are read back with
//! `fastanvil`, an independent Anvil implementation, and compared block by
//! block with what the world model says each column contains.

use fastanvil::biome::Biome;
use fastanvil::{Chunk, JavaChunk, Region};
use massif_anvil::{Era, ExportError, ExportOptions, Progress, Target, export};
use massif_core::compose::{Materializer, TileStack};
use massif_core::coords::local_index;
use massif_core::generate::{GenParams, Landform, generate};
use massif_core::history::History;
use massif_core::level::LevelKind;
use massif_core::ops::{self, Anchor, Surface};
use massif_core::objects::{ObjectDef, ObjectLayerDef, transform_state};
use massif_core::registry::{BiomeId, CoverDef, TerrainId};
use massif_core::{Brush, BrushShape, Profile, TilePos, World};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

fn hard(radius: f32) -> Brush {
    Brush {
        shape: BrushShape::Circle,
        radius,
        profile: Profile::Constant,
        strength: 1.0,
        rotation: 0.0,
        mask: None,
        filter: None,
        repeat: 1.0,
    }
}

/// A 256×256 map around the origin with one of everything:
/// a grass plateau at (-40, -40), a sandy basin under water at (40, 40),
/// a floating sand slab at (-40, 40) and a mossy cave at (40, -40).
fn build_world() -> World {
    let mut w = generate(&GenParams {
        tiles_x: 2,
        tiles_z: 2,
        landform: Landform::Hills,
        seed: 7,
        ..GenParams::default()
    });
    // Block for block as the world model says: no ores (see
    // `ores_are_laid_in_the_rock`).
    w.meta.ores.on = false;
    let terrain = |w: &World, name: &str| w.registry.terrain_by_name(name).unwrap();
    let (grass, sand, moss) = (terrain(&w, "Grass"), terrain(&w, "Sand"), terrain(&w, "Moss"));
    let lush = w.registry.biome_by_id("minecraft:lush_caves").unwrap();
    let mut h = History::default();

    h.begin("ground", 0);
    {
        let mut e = h.edit(&mut w, 0);
        ops::set_height(&mut e, &hard(12.0), -40.0, -40.0, 100.0, Surface::Top);
        ops::paint_terrain(&mut e, &hard(12.0), -40.0, -40.0, grass, 1);
        ops::set_height(&mut e, &hard(12.0), 40.0, 40.0, 50.0, Surface::Top);
        ops::paint_terrain(&mut e, &hard(12.0), 40.0, 40.0, sand, 2);
        // Dug land stays dry: the basin filled as the user would, with Flood.
        ops::flood_fill(&mut e, 40, 40, ops::Flood::Fill(63), usize::MAX).unwrap();
        ops::set_height(&mut e, &hard(12.0), 40.0, -40.0, 80.0, Surface::Top);
        ops::paint_terrain(&mut e, &hard(12.0), 40.0, -40.0, grass, 3);
        ops::set_height(&mut e, &hard(12.0), -40.0, 40.0, 70.0, Surface::Top);
    }
    h.commit();

    h.begin("levels", 0);
    let island = h.edit(&mut w, 0).structure().add_level("Island", LevelKind::Solid);
    let cave = h.edit(&mut w, 0).structure().add_level("Cave", LevelKind::Carve);
    h.commit();

    h.begin("slabs", 0);
    {
        let mut e = h.edit(&mut w, island);
        ops::stamp_slab(&mut e, &hard(8.0), -40.0, 40.0, Anchor::Absolute(150.0), 10.0);
        ops::paint_terrain(&mut e, &hard(20.0), -40.0, 40.0, sand, 4);
    }
    {
        let mut e = h.edit(&mut w, cave);
        ops::stamp_slab(&mut e, &hard(8.0), 40.0, -40.0, Anchor::Ground(-20.0), 8.0);
        ops::paint_terrain(&mut e, &hard(20.0), 40.0, -40.0, moss, 5);
        ops::paint_biome(&mut e, &hard(20.0), 40.0, -40.0, lush, 6);
    }
    h.commit();

    // A round cave sculpted in 3D inside the plateau, and a ball built high
    // over the hills (an overhang all around).
    h.begin("sculpt", 0);
    massif_core::voxel::sculpt(&mut h.edit(&mut w, 0), &hard(6.0), [-40.5, 70.5, -40.5], 1.0, massif_core::voxel::SculptMode::Remove);
    massif_core::voxel::sculpt(&mut h.edit(&mut w, 0), &hard(5.0), [10.5, 150.5, 60.5], 1.0, massif_core::voxel::SculptMode::Add);
    h.commit();
    w
}

fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("massif-anvil-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

/// The folder of the overworld's regions: `region`, or where 26.1 keeps it.
fn region_dir(dir: &Path) -> PathBuf {
    let split = dir.join("dimensions/minecraft/overworld/region");
    if split.is_dir() { split } else { dir.join("region") }
}

/// A chunk as fastanvil reads it: the block states of 26.3 (`id` and
/// `properties`) under the names they had before (`Name` and `Properties`),
/// which fastanvil knows.
fn as_fastanvil_reads(data: &[u8]) -> Vec<u8> {
    use fastnbt::Value;
    let mut root: Value = fastnbt::from_bytes(data).unwrap();
    let Value::Compound(chunk) = &mut root else { panic!("a chunk is a compound") };
    if !matches!(chunk.get("DataVersion"), Some(Value::Int(v)) if *v >= 5006) {
        return data.to_vec();
    }
    if let Some(Value::List(sections)) = chunk.get_mut("sections") {
        for section in sections {
            let Value::Compound(section) = section else { continue };
            let Some(Value::Compound(states)) = section.get_mut("block_states") else { continue };
            let Some(Value::List(palette)) = states.get_mut("palette") else { continue };
            for entry in palette {
                let Value::Compound(entry) = entry else { continue };
                if let Some(id) = entry.remove("id") {
                    entry.insert("Name".into(), id);
                }
                if let Some(props) = entry.remove("properties") {
                    entry.insert("Properties".into(), props);
                }
            }
        }
    }
    fastnbt::to_bytes(&root).unwrap()
}

/// Reads blocks back from an exported world folder.
struct Reader {
    dir: PathBuf,
    chunks: HashMap<(i32, i32), JavaChunk>,
    /// Chunks of older versions are read too.
    any_version: bool,
}

impl Reader {
    fn new(dir: &Path) -> Self {
        Self {
            dir: dir.to_owned(),
            chunks: HashMap::new(),
            any_version: false,
        }
    }

    fn chunk(&mut self, x: i32, z: i32) -> &JavaChunk {
        let (cx, cz) = (x >> 4, z >> 4);
        let dir = self.dir.clone();
        self.chunks.entry((cx, cz)).or_insert_with(|| {
            let path = region_dir(&dir).join(format!("r.{}.{}.mca", cx >> 5, cz >> 5));
            let file = std::fs::File::open(&path).unwrap_or_else(|e| panic!("{path:?}: {e}"));
            let mut region = Region::from_stream(file).unwrap();
            let data = region
                .read_chunk((cx & 31) as usize, (cz & 31) as usize)
                .unwrap()
                .unwrap_or_else(|| panic!("chunk ({cx}, {cz}) is missing"));
            match JavaChunk::from_bytes(&as_fastanvil_reads(&data)).unwrap() {
                chunk @ JavaChunk::Post18(_) => chunk,
                chunk if self.any_version => chunk,
                _ => panic!("chunk ({cx}, {cz}) was not read as a 1.18+ chunk"),
            }
        })
    }

    fn block(&mut self, x: i32, y: i32, z: i32) -> String {
        let chunk = self.chunk(x, z);
        chunk
            .block((x & 15) as usize, y as isize, (z & 15) as usize)
            .unwrap_or_else(|| panic!("no block at ({x}, {y}, {z})"))
            .name()
            .to_owned()
    }

    /// The block with its properties: `minecraft:tall_grass|half=upper`.
    fn state(&mut self, x: i32, y: i32, z: i32) -> String {
        let chunk = self.chunk(x, z);
        chunk.block((x & 15) as usize, y as isize, (z & 15) as usize).unwrap_or_else(|| panic!("no block at ({x}, {y}, {z})")).encoded_description().to_owned()
    }

    fn biome(&mut self, x: i32, y: i32, z: i32) -> Biome {
        let chunk = self.chunk(x, z);
        chunk
            .biome((x & 15) as usize, y as isize, (z & 15) as usize)
            .unwrap_or_else(|| panic!("no biome at ({x}, {y}, {z})"))
    }
}

/// What the world model says column `(x, z)` contains, bottom to top.
fn expected_column(world: &World, x: i32, z: i32) -> Vec<String> {
    let dim = &world.dims[0];
    let reg = &world.registry;
    let mat = Materializer::new(reg, world.meta.seed, dim.min_y);
    let stack = TileStack::new(dim, TilePos::containing(x, z), true).unwrap();
    let cell = local_index(x, z);
    let (mut spans, mut fluids) = (Vec::new(), Vec::new());
    stack.spans(cell, &mut spans);
    stack.fluids(cell, &spans, &mut fluids);
    (dim.min_y..dim.max_y)
        .map(|y| {
            if let Some(span) = spans.iter().find(|s| y >= s.y0 && y < s.y1) {
                let submerged = fluids.iter().any(|f| f.0 == span.y1);
                reg.block(mat.block(span, x, y, z, submerged)).name().to_owned()
            } else if fluids.iter().any(|f| y >= f.0 && y < f.1) {
                "minecraft:water".to_owned()
            } else {
                "minecraft:air".to_owned()
            }
        })
        .collect()
}

#[test]
fn exported_blocks_match_the_world_model() {
    let mut world = build_world();
    let dir = temp_dir("blocks");
    let progress = Progress::default();
    let stats = export(&world.snapshot(), &dir, &ExportOptions::default(), &progress).unwrap();

    // 2×2 tiles around the origin: four regions of 8×8 chunks each.
    assert_eq!((stats.regions, stats.chunks), (4, 256));
    // Each tile's water, then each tile.
    assert_eq!(progress.done.load(Ordering::Relaxed), 8);
    assert_eq!(progress.fraction(), 1.0);
    for name in ["r.-1.-1.mca", "r.0.-1.mca", "r.-1.0.mca", "r.0.0.mca"] {
        assert!(dir.join("region").join(name).is_file(), "{name}");
    }
    assert!(dir.join("level.dat").is_file());

    let mut reader = Reader::new(&dir);
    {
        let chunk = reader.chunk(0, 0);
        assert_eq!(chunk.status(), "full");
        assert_eq!(chunk.y_range(), -64..320);
    }

    // The landmarks, spelled out.
    let b = |r: &mut Reader, x, y, z| r.block(x, y, z);
    // Grass plateau at 100.
    assert_eq!(b(&mut reader, -40, 100, -40), "minecraft:air");
    assert_eq!(b(&mut reader, -40, 99, -40), "minecraft:grass_block");
    assert_eq!(b(&mut reader, -40, 98, -40), "minecraft:dirt");
    assert_eq!(b(&mut reader, -40, 60, -40), "minecraft:stone");
    assert_eq!(b(&mut reader, -40, -30, -40), "minecraft:deepslate");
    assert_eq!(b(&mut reader, -40, -64, -40), "minecraft:bedrock");
    // Sandy basin under 13 blocks of water.
    assert_eq!(b(&mut reader, 40, 49, 40), "minecraft:sand");
    assert_eq!(b(&mut reader, 40, 50, 40), "minecraft:water");
    assert_eq!(b(&mut reader, 40, 62, 40), "minecraft:water");
    assert_eq!(b(&mut reader, 40, 63, 40), "minecraft:air");
    // Floating slab: 145..155, sand on top, nothing but air around it.
    assert_eq!(b(&mut reader, -40, 155, 40), "minecraft:air");
    assert_eq!(b(&mut reader, -40, 154, 40), "minecraft:sand");
    assert_eq!(b(&mut reader, -40, 145, 40), "minecraft:stone");
    assert_eq!(b(&mut reader, -40, 144, 40), "minecraft:air");
    assert_eq!(b(&mut reader, -40, 71, 40), "minecraft:air");
    // Cave 20 blocks under ground level 80: air in 56..64, moss on the floor,
    // the roof and the surface above it intact.
    assert_eq!(b(&mut reader, 40, 79, -40), "minecraft:grass_block");
    assert_eq!(b(&mut reader, 40, 64, -40), "minecraft:stone");
    assert_eq!(b(&mut reader, 40, 63, -40), "minecraft:air");
    assert_eq!(b(&mut reader, 40, 56, -40), "minecraft:air");
    assert_eq!(b(&mut reader, 40, 55, -40), "minecraft:moss_block");
    assert_eq!(b(&mut reader, 40, 54, -40), "minecraft:dirt");

    // The sculpted cave: air inside, rock around it, the plateau's top
    // untouched; the built ball floats over the water.
    assert_eq!(b(&mut reader, -41, 70, -41), "minecraft:air");
    assert_eq!(b(&mut reader, -41, 64, -41), "minecraft:air");
    assert_eq!(b(&mut reader, -41, 78, -41), "minecraft:stone");
    assert_eq!(b(&mut reader, -40, 99, -40), "minecraft:grass_block");
    assert_ne!(b(&mut reader, 10, 150, 60), "minecraft:air");
    assert_eq!(b(&mut reader, 10, 144, 60), "minecraft:air");

    // Biomes: automatic on the ground, painted inside the cave only.
    assert_eq!(reader.biome(-40, 99, -40), Biome::Plains);
    assert_eq!(reader.biome(40, 55, 40), Biome::Ocean);
    assert_eq!(reader.biome(40, 60, -40), Biome::LushCaves);
    assert_eq!(reader.biome(40, 100, -40), Biome::Plains);

    // And 300 arbitrary columns, every block from bedrock to the build limit.
    let mut s = 0x1234_5678u64;
    let mut columns = vec![(-40, -40), (40, 40), (-40, 40), (40, -40), (-128, -128), (127, 127), (0, 0), (-1, -1), (-41, -41), (-36, -43), (10, 60), (13, 62)];
    for _ in 0..300 {
        s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        columns.push((((s >> 33) % 256) as i32 - 128, ((s >> 45) % 256) as i32 - 128));
    }
    for (x, z) in columns {
        let expected = expected_column(&world, x, z);
        for (i, want) in expected.iter().enumerate() {
            let y = -64 + i as i32;
            let got = reader.block(x, y, z);
            assert_eq!(&got, want, "block at ({x}, {y}, {z})");
        }
    }

    std::fs::remove_dir_all(&dir).unwrap();
}

/// The biome the export writes at block `(x, y, z)`, as the Ores window
/// and the survival check read it.
fn biome_of_block(world: &World, x: i32, y: i32, z: i32) -> u16 {
    let dim = &world.dims[0];
    let auto = massif_core::compose::AutoBiomes::new(&world.registry, world.meta.sea_level, dim.min_y);
    let (sx, sz) = ((x & !3) + 2, (z & !3) + 2);
    let stack = TileStack::new(dim, TilePos::containing(sx, sz), true).unwrap();
    let cell = local_index(sx, sz);
    let (mut spans, mut column) = (Vec::new(), massif_core::compose::BiomeColumn::default());
    stack.spans(cell, &mut spans);
    stack.biome_column(cell, &world.registry, &auto, || spans.last().map(|s| (s.y1, s.terrain)), &mut column);
    column.of_block(y)
}

/// What column `(x, z)` holds with its underground pockets: the world
/// model's blocks, and the pockets' blocks in the rock where the survival
/// check and the cut of the Ores window find them.
fn expected_with_pockets(world: &World, x: i32, z: i32) -> Vec<String> {
    let mut column = expected_column(world, x, z);
    let dim = &world.dims[0];
    let reg = &world.registry;
    let Some(pockets) = massif_core::pockets::Pockets::new(reg, world.meta.seed as u64, dim.min_y) else { return column };
    let mat = Materializer::new(reg, world.meta.seed, dim.min_y);
    let stack = TileStack::new(dim, TilePos::containing(x, z), true).unwrap();
    let cell = local_index(x, z);
    let mut spans = Vec::new();
    stack.spans(cell, &mut spans);
    if let Some(col) = pockets.column(stack.ground().pockets.get(cell), &spans, stack.cave_ground(cell), &mat, x, z) {
        for y in col.low..=col.high {
            if let Some(b) = col.at(x, y, z)
                && spans.iter().any(|s| s.y0 <= y && y < s.y1)
            {
                column[(y - dim.min_y) as usize] = reg.block(b).name().to_owned();
            }
        }
    }
    column
}

/// What column `(x, z)` holds once the ores are laid: the world model's
/// blocks with its pockets, and the ores where the survival check counts
/// them (over the runs of the columns, as [`massif_core::ores::rock_at`]
/// reads them, in the biomes each ore keeps to).
fn expected_with_ores(world: &World, x: i32, z: i32) -> Vec<String> {
    let mut column = expected_with_pockets(world, x, z);
    let dim = &world.dims[0];
    let reg = &world.registry;
    let mat = Materializer::new(reg, world.meta.seed, dim.min_y);
    let hosts = massif_core::ores::hosts(reg);
    let pockets = massif_core::pockets::Pockets::new(reg, world.meta.seed as u64, dim.min_y);
    let placer = massif_core::ores::Placer::new(&world.meta.ores, world.meta.seed).unwrap();
    let (cx, cz) = (x >> 4, z >> 4);
    // The large veins first, in the rock an ore could take.
    let rock: std::collections::HashSet<&str> = reg.blocks.iter().zip(&hosts).filter(|(_, h)| h.is_some()).map(|(b, _)| b.name()).collect();
    let mut veined = std::collections::HashSet::new();
    if world.meta.ores.veins {
        massif_core::ores::Veins::new(world.meta.seed).chunk(cx * 16, cz * 16, (dim.min_y, dim.max_y), |bx, by, bz, b| {
            let i = (by - dim.min_y) as usize;
            if (bx, bz) == (x, z) && rock.contains(column[i].as_str()) {
                column[i] = b.state().to_owned();
                veined.insert(by);
            }
        });
    }
    let mut runs: HashMap<(i32, i32), (Vec<massif_core::Span>, u16)> = HashMap::new();
    for bz in cz * 16..cz * 16 + 16 {
        for bx in cx * 16..cx * 16 + 16 {
            let stack = TileStack::new(dim, TilePos::containing(bx, bz), true).unwrap();
            let mut spans = Vec::new();
            stack.spans(local_index(bx, bz), &mut spans);
            runs.insert((bx, bz), (spans, stack.ground().pockets.get(local_index(bx, bz))));
        }
    }
    placer.chunk_over(
        cx,
        cz,
        |bx, by, bz| {
            let (spans, n) = &runs[&(bx, bz)];
            let col = pockets.as_ref().and_then(|p| p.column(*n, spans, None, &mat, bx, bz));
            massif_core::ores::rock_at(spans, &mat, &hosts, col.as_ref(), bx, by, bz, dim.max_y)
        },
        |bx, by, bz| biome_of_block(world, bx, by, bz),
        |b, (_, host)| {
            // Not in a vein's block: no longer rock an ore takes.
            if (b.x, b.z) == (x, z) && !veined.contains(&b.y) {
                let (stone, deep) = world.meta.ores.ores[b.ore as usize].blocks();
                let name = if host == massif_core::ores::Host::Deepslate { deep } else { stone };
                column[(b.y - dim.min_y) as usize] = name.split('[').next().unwrap().to_owned();
            }
        },
    );
    column
}

/// With ores on, as a new map has them: every block of 200 columns is the
/// world model's or the ore the survival check counts there; ores are
/// found at their heights, never at the top of a column.
#[test]
fn ores_are_laid_in_the_rock() {
    let mut world = build_world();
    world.meta.ores = Default::default();
    let dir = temp_dir("ores");
    export(&world.snapshot(), &dir, &ExportOptions::default(), &Progress::default()).unwrap();
    let mut reader = Reader::new(&dir);
    let mut s = 0x9e37_79b9u64;
    let (mut ores, mut deep_diamonds) = (0, 0);
    for _ in 0..200 {
        s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let (x, z) = (((s >> 33) % 256) as i32 - 128, ((s >> 45) % 256) as i32 - 128);
        let expected = expected_with_ores(&world, x, z);
        for (i, want) in expected.iter().enumerate() {
            let y = -64 + i as i32;
            let got = reader.block(x, y, z);
            assert_eq!(&got, want, "block at ({x}, {y}, {z})");
            if got.ends_with("_ore") {
                ores += 1;
                assert_ne!(reader.block(x, y + 1, z), "minecraft:air", "an ore in the open at ({x}, {y}, {z})");
                deep_diamonds += (got == "minecraft:deepslate_diamond_ore") as u32;
            }
        }
    }
    assert!(ores > 200 && deep_diamonds > 0, "{ores} ores, {deep_diamonds} diamonds in deepslate");
    std::fs::remove_dir_all(&dir).unwrap();

    // Before deepslate (1.16): plain ores where deepslate ones would be.
    let dir = temp_dir("ores-old");
    let options = ExportOptions { target: Target::release("1.16.5").unwrap(), ..ExportOptions::default() };
    export(&world.snapshot(), &dir, &options, &Progress::default()).unwrap();
    let mut reader = Reader::new(&dir);
    reader.any_version = true;
    let names: std::collections::HashSet<String> = (-128..128).step_by(7).flat_map(|x| (-128..128).step_by(7).map(move |z| (x, z))).flat_map(|(x, z)| (0..60).map(move |y| (x, y, z))).map(|(x, y, z)| reader.block(x, y, z)).collect();
    assert!(names.iter().any(|n| n.ends_with("_ore")), "{names:?}");
    assert!(!names.iter().any(|n| n.contains("deepslate")), "{names:?}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// An ore of a mod's blocks, added in Edit ▸ Ores, is laid as the game's
/// are: its own block in stone, its deepslate one in deepslate, in its band
/// only, where the survival check expects it; the game's ores keep theirs.
#[test]
fn ores_of_any_block_are_laid() {
    let mut world = build_world();
    world.meta.ores = Default::default();
    let mut tin = massif_core::ores::OreRule::custom("examplemod:tin_ore", Some("examplemod:deepslate_tin_ore"), [200, 200, 210]);
    tin.bands = vec![massif_core::ores::Band::new(-40, [0, 0], 40, 30.0, 10)];
    world.meta.ores.insert(tin);
    let dir = temp_dir("ores-custom");
    export(&world.snapshot(), &dir, &ExportOptions::default(), &Progress::default()).unwrap();
    let mut reader = Reader::new(&dir);
    let mut s = 0x51ed_270bu64;
    let (mut tin, mut deep_tin, mut diamonds) = (0, 0, 0);
    for _ in 0..160 {
        s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let (x, z) = (((s >> 33) % 256) as i32 - 128, ((s >> 45) % 256) as i32 - 128);
        let expected = expected_with_ores(&world, x, z);
        for (i, want) in expected.iter().enumerate() {
            let y = -64 + i as i32;
            let got = reader.block(x, y, z);
            assert_eq!(&got, want, "block at ({x}, {y}, {z})");
            match got.as_str() {
                "examplemod:tin_ore" | "examplemod:deepslate_tin_ore" => {
                    assert!((-46..=46).contains(&y), "tin out of its band at ({x}, {y}, {z})");
                    tin += 1;
                    deep_tin += got.contains("deepslate") as u32;
                }
                n if n.ends_with("diamond_ore") => diamonds += 1,
                _ => {}
            }
        }
    }
    assert!(tin > 50 && deep_tin > 0 && deep_tin < tin && diamonds > 0, "{tin} tin, {deep_tin} in deepslate, {diamonds} diamonds");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Ores kept to some biomes, or out of some, are laid only where the
/// biome written there lets them in, and where the Ores window and the
/// survival check expect them; a choice that lets every biome in writes
/// the same bytes as none.
/// A region file's bytes but for its table of the times its chunks were
/// written: two exports a second apart differ there.
fn region_bytes(path: &std::path::Path) -> Vec<u8> {
    let mut bytes = std::fs::read(path).unwrap();
    bytes[4096..8192].fill(0);
    bytes
}

#[test]
fn ores_keep_to_their_biomes() {
    let mut world = build_world();
    world.meta.ores = Default::default();
    let desert = world.registry.biome_by_id("minecraft:desert").unwrap();
    // Desert painted over the west of the map, the rest on automatic.
    let mut h = History::default();
    h.begin("desert", 0);
    ops::paint_biome(&mut h.edit(&mut world, 0), &hard(110.0), -128.0, 0.0, desert, 1);
    h.commit();
    let ore = |w: &World, m: massif_core::analysis::Mineral| w.meta.ores.ores.iter().position(|o| o.mineral == m).unwrap();
    let (diamond, coal) = (ore(&world, massif_core::analysis::Mineral::Diamond), ore(&world, massif_core::analysis::Mineral::Coal));

    let plain = temp_dir("ores-biomes-plain");
    export(&world.snapshot(), &plain, &ExportOptions::default(), &Progress::default()).unwrap();
    let mut open = world.clone();
    open.meta.ores.ores[diamond].biomes.except = Some(Vec::new());
    let open_dir = temp_dir("ores-biomes-open");
    export(&open.snapshot(), &open_dir, &ExportOptions::default(), &Progress::default()).unwrap();
    for entry in std::fs::read_dir(plain.join("region")).unwrap() {
        let name = entry.unwrap().file_name();
        assert!(region_bytes(&plain.join("region").join(&name)) == region_bytes(&open_dir.join("region").join(&name)), "{name:?} differs");
    }
    std::fs::remove_dir_all(&open_dir).unwrap();
    std::fs::remove_dir_all(&plain).unwrap();

    world.meta.ores.ores[diamond].biomes.only = Some(vec![desert.0]);
    world.meta.ores.ores[coal].biomes.except = Some(vec![desert.0]);
    let dir = temp_dir("ores-biomes");
    export(&world.snapshot(), &dir, &ExportOptions::default(), &Progress::default()).unwrap();
    let mut reader = Reader::new(&dir);
    let mut s = 0x2545_f491u64;
    let mut found = HashMap::new();
    for _ in 0..240 {
        s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        let (x, z) = (((s >> 33) % 256) as i32 - 128, ((s >> 45) % 256) as i32 - 128);
        let expected = expected_with_ores(&world, x, z);
        for (i, want) in expected.iter().enumerate() {
            let y = -64 + i as i32;
            let got = reader.block(x, y, z);
            assert_eq!(&got, want, "block at ({x}, {y}, {z})");
            let in_desert = reader.biome(x, y, z) == Biome::Desert;
            assert_eq!(in_desert, biome_of_block(&world, x, y, z) == desert.0, "the biome at ({x}, {y}, {z})");
            if got.ends_with("diamond_ore") {
                assert!(in_desert, "a diamond out of the desert at ({x}, {y}, {z})");
            }
            if got.ends_with("coal_ore") {
                assert!(!in_desert, "coal in the desert at ({x}, {y}, {z})");
            }
            if got.ends_with("_ore") {
                *found.entry((got, in_desert)).or_insert(0) += 1;
            }
        }
    }
    let count = |name: &str, desert: bool| found.iter().filter(|((n, d), _)| n.ends_with(name) && *d == desert).map(|(_, c)| *c).sum::<u32>();
    assert!(count("diamond_ore", true) > 0 && count("coal_ore", false) > 0, "{found:?}");
    assert!(count("iron_ore", true) > 0 && count("iron_ore", false) > 0, "iron everywhere: {found:?}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The same world, written for versions of every era: each is read back
/// as that era's chunks, with the blocks the version has.
#[test]
fn every_era_gets_its_own_chunks() {
    let mut world = build_world();
    let snapshot = world.snapshot();
    for name in ["26.3", "1.21.4", "1.19.2", "1.17.1", "1.16.5", "1.15.2", "1.14.4", "1.12.2", "1.8.9"] {
        let target = Target::release(name).unwrap();
        let dir = temp_dir(&format!("era-{name}"));
        let options = ExportOptions {
            target: target.clone(),
            ..ExportOptions::default()
        };
        let stats = export(&snapshot, &dir, &options, &Progress::default()).unwrap();
        assert_eq!((stats.regions, stats.chunks), (4, 256), "{name}");
        let mut reader = Reader::new(&dir);
        reader.any_version = true;
        let era = target.era();
        {
            let chunk = reader.chunk(0, 0);
            match (era, chunk) {
                (Era::Modern, JavaChunk::Post18(_)) => {
                    assert_eq!(chunk.status(), target.full_status(), "{name}");
                    assert_eq!(chunk.y_range(), -64..320, "{name}");
                }
                // Sections of air are left out: the range is what is there.
                (Era::Flat14 | Era::Flat15 | Era::Flat16, JavaChunk::Pre18(_)) => assert_eq!(chunk.y_range().start, 0, "{name}"),
                (Era::Numbered, JavaChunk::Pre13(_)) => {}
                _ => panic!("{name}: the chunk was not read as its era's"),
            }
        }
        let mut b = |x, y, z| reader.block(x, y, z);
        // The grass plateau at 100, down to the bedrock: at −64 from 1.18,
        // at 0 before.
        // (Before 1.13 the block of grass was plainly called grass.)
        let grass = if era == Era::Numbered { "minecraft:grass" } else { "minecraft:grass_block" };
        assert_eq!(b(-40, 100, -40), "minecraft:air", "{name}");
        assert_eq!(b(-40, 99, -40), grass, "{name}");
        assert_eq!(b(-40, 98, -40), "minecraft:dirt", "{name}");
        assert_eq!(b(-40, 60, -40), "minecraft:stone", "{name}");
        if era == Era::Modern {
            assert_eq!(b(-40, -30, -40), "minecraft:deepslate", "{name}");
            assert_eq!(b(-40, -64, -40), "minecraft:bedrock", "{name}");
        } else {
            assert_eq!(b(-40, 0, -40), "minecraft:bedrock", "{name}");
            // Just above it, deepslate where the version has it (1.17),
            // stone before.
            let rock = b(-40, 1, -40);
            assert!(rock == "minecraft:stone" || (target.data_version >= 2724 && rock == "minecraft:deepslate"), "{name}: {rock}");
        }
        // The sandy basin under its water, the floating slab over the void.
        assert_eq!(b(40, 49, 40), "minecraft:sand", "{name}");
        assert_eq!(b(40, 62, 40), "minecraft:water", "{name}");
        assert_eq!(b(40, 63, 40), "minecraft:air", "{name}");
        assert_eq!(b(-40, 154, 40), "minecraft:sand", "{name}");
        assert_eq!(b(-40, 145, 40), "minecraft:stone", "{name}");
        assert_eq!(b(-40, 144, 40), "minecraft:air", "{name}");
        // Moss came with 1.17: grass stands in for it before.
        let moss = if target.data_version >= 2724 { "minecraft:moss_block" } else { grass };
        assert_eq!(b(40, 55, -40), moss, "{name}");
        assert_eq!(reader.biome(-40, 99, -40), Biome::Plains, "{name}");
        assert_eq!(reader.biome(40, 55, 40), Biome::Ocean, "{name}");

        // level.dat says which version it is for, and how the world goes on.
        let mut raw = Vec::new();
        std::io::Read::read_to_end(&mut flate2::read::GzDecoder::new(std::fs::File::open(dir.join("level.dat")).unwrap()), &mut raw).unwrap();
        let level: fastnbt::Value = fastnbt::from_bytes(&raw).unwrap();
        let fastnbt::Value::Compound(root) = &level else { panic!("{name}: level.dat") };
        let fastnbt::Value::Compound(data) = &root["Data"] else { panic!("{name}: Data") };
        if target.data_version > 0 {
            // Every version's own.
            assert_eq!(data["DataVersion"], fastnbt::Value::Int(target.data_version), "{name}");
        } else {
            assert!(!data.contains_key("DataVersion"), "{name}: versions before 1.9 have no data version");
        }
        match era {
            // From 26.1, in a file of its own.
            Era::Modern if target.splits_level() => {
                assert!(!data.contains_key("WorldGenSettings"), "{name}");
                assert!(dir.join("data/minecraft/world_gen_settings.dat").is_file(), "{name}");
                assert!(!dir.join("region").exists(), "{name}");
            }
            Era::Modern | Era::Flat16 => assert!(data.contains_key("WorldGenSettings"), "{name}"),
            _ => assert_eq!(data["generatorName"], fastnbt::Value::String("default".into()), "{name}"),
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

#[test]
fn test_exports_datapacks_and_settings() {
    let mut world = build_world();
    let dir = temp_dir("test-area");
    // A data pack folder to copy in.
    let pack = temp_dir("pack");
    std::fs::create_dir_all(pack.join("data")).unwrap();
    std::fs::write(pack.join("pack.mcmeta"), r#"{"pack":{"pack_format":9,"description":"test"}}"#).unwrap();
    let options = ExportOptions {
        area: Some((TilePos::new(0, 0), TilePos::new(0, 0))),
        datapacks: vec![pack.clone()],
        spawn: Some([5, 90, 6]),
        difficulty: massif_anvil::Difficulty::Peaceful,
        border: massif_anvil::WorldBorder {
            center: [64.0, 64.0],
            size: 256.0,
        },
        ..ExportOptions::default()
    };
    let stats = export(&world.snapshot(), &dir, &options, &Progress::default()).unwrap();
    // One tile: 8 × 8 chunks in one region.
    assert_eq!((stats.regions, stats.chunks), (1, 64));
    assert!(dir.join("region/r.0.0.mca").is_file());
    assert!(!dir.join("region/r.-1.-1.mca").exists());
    let name = pack.file_name().unwrap();
    assert!(dir.join("datapacks").join(name).join("pack.mcmeta").is_file());
    let raw = {
        use std::io::Read;
        let bytes = std::fs::read(dir.join("level.dat")).unwrap();
        let mut raw = Vec::new();
        flate2::read::GzDecoder::new(&bytes[..]).read_to_end(&mut raw).unwrap();
        raw
    };
    let root: HashMap<String, fastnbt::Value> = fastnbt::from_bytes(&raw).unwrap();
    let fastnbt::Value::Compound(data) = &root["Data"] else { panic!() };
    assert_eq!(data["SpawnY"], fastnbt::Value::Int(90));
    assert_eq!(data["Difficulty"], fastnbt::Value::Byte(0));
    assert_eq!(data["BorderSize"], fastnbt::Value::Double(256.0));
    std::fs::remove_dir_all(&dir).unwrap();
    std::fs::remove_dir_all(&pack).unwrap();
}

#[test]
fn export_refuses_to_clobber_and_can_be_cancelled() {
    let mut world = build_world();
    let snapshot = world.snapshot();
    let dir = temp_dir("guard");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("precious.txt"), "do not delete").unwrap();

    let options = ExportOptions::default();
    let err = export(&snapshot, &dir, &options, &Progress::default()).unwrap_err();
    assert!(matches!(err, ExportError::Exists(_)), "{err}");
    assert!(!dir.join("region").exists());

    // Overwriting replaces the regions but leaves unrelated files alone.
    let overwrite = ExportOptions {
        overwrite: true,
        ..options.clone()
    };
    std::fs::create_dir_all(dir.join("region")).unwrap();
    std::fs::write(dir.join("region/r.9.9.mca"), "stale").unwrap();
    export(&snapshot, &dir, &overwrite, &Progress::default()).unwrap();
    assert!(dir.join("precious.txt").is_file());
    assert!(!dir.join("region/r.9.9.mca").exists());
    assert!(dir.join("region/r.0.0.mca").is_file());

    let progress = Progress::default();
    progress.cancel.store(true, Ordering::Relaxed);
    let err = export(&snapshot, &dir, &overwrite, &progress).unwrap_err();
    assert!(matches!(err, ExportError::Cancelled), "{err}");

    std::fs::remove_dir_all(&dir).unwrap();
}

/// A map taller than the game's limits: its sections go as high as it does,
/// and a data pack gives the world that height.
/// The world of [`build_world`] with covers painted: tall grass all over
/// the plateau, and under the floating slab where it cannot grow; grass
/// and seagrass in the basin; sugar cane 1 to 3 high on the slab's sand;
/// grass over the cave.
fn covered_world() -> World {
    let mut w = build_world();
    let reg = &mut w.registry;
    let (grass, seagrass) = (reg.cover_by_name("Grass").unwrap(), reg.cover_by_name("Seagrass").unwrap());
    let tall = reg.add_cover(CoverDef::new("Tall grass only", [0; 3], &[("minecraft:tall_grass", 1)], 1.0));
    let mut cane = CoverDef::new("Cane", [0; 3], &[("minecraft:sugar_cane", 1)], 1.0);
    cane.height = [1, 3];
    cane.soil_only = false;
    let cane = reg.add_cover(cane);
    let mut h = History::default();
    h.begin("covers", 0);
    {
        let mut e = h.edit(&mut w, 0);
        ops::paint_cover(&mut e, &hard(6.0), -40.0, -40.0, tall, 1);
        ops::paint_cover(&mut e, &hard(6.0), -40.0, 40.0, tall, 2);
        ops::paint_cover(&mut e, &hard(6.0), 40.0, 40.0, seagrass, 3);
        ops::paint_cover(&mut e, &hard(2.0), 44.0, 40.0, grass, 4);
        ops::paint_cover(&mut e, &hard(5.0), 40.0, -40.0, grass, 6);
    }
    ops::paint_cover(&mut h.edit(&mut w, 1), &hard(6.0), -40.0, 40.0, cane, 5);
    h.commit();
    w
}

/// A mod's plant two blocks high (as the Blocks panel keeps it, its lower
/// half) is written as both halves, its other properties on each, as the
/// game's tall grass is.
#[test]
fn a_mods_tall_plant_grows_both_halves() {
    let mut world = covered_world();
    let reg = &mut world.registry;
    let tall = reg.cover_by_name("Tall grass only").unwrap();
    reg.covers[tall as usize - 1].plants = vec![("vinery:tall_reed[age=2,half=lower]".to_owned(), 1)];
    let dir = temp_dir("mod-tall");
    let options = ExportOptions { target: Target::release("1.21.1").unwrap(), ..ExportOptions::default() };
    export(&world.snapshot(), &dir, &options, &Progress::default()).unwrap();
    let mut r = Reader::new(&dir);
    assert_eq!(r.block(-40, 99, -40), "minecraft:grass_block");
    assert_eq!(r.state(-40, 100, -40), "vinery:tall_reed|age=2,half=lower");
    assert_eq!(r.state(-40, 101, -40), "vinery:tall_reed|age=2,half=upper");
    assert_eq!(r.block(-40, 102, -40), "minecraft:air");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Underground pockets lie in the rock under the ground's strata, between
/// their heights, about as much of it as their share. With ores on, every
/// block of the columns painted is the one the survival check and the cut
/// of the Ores window count there: the pockets' blocks, and the ores in
/// the rock, also in pockets of rock an ore takes (andesite), never in
/// gravel.
#[test]
fn underground_pockets_lie_in_the_rock() {
    let mut world = build_world();
    let reg = &mut world.registry;
    let (gravel, andesite) = (reg.intern_block("minecraft:gravel", [136, 126, 118]), reg.intern_block("minecraft:andesite", [136, 136, 136]));
    let loose = reg.add_pocket(massif_core::pockets::PocketDef::new("Gravel", [0; 3], &[(gravel, 1)], 0.3, 4.0, 40, 90));
    let rock = reg.add_pocket(massif_core::pockets::PocketDef::new("Andesite", [0; 3], &[(andesite, 1)], 0.5, 6.0, -64, 90));
    let mut h = History::default();
    h.begin("pockets", 0);
    ops::paint_pockets(&mut h.edit(&mut world, 0), &hard(8.0), -40.0, -40.0, loose, 1);
    ops::paint_pockets(&mut h.edit(&mut world, 0), &hard(8.0), 40.0, 40.0, rock, 2);
    h.commit();
    let dir = temp_dir("pockets");
    let options = ExportOptions { target: Target::release("1.21.11").unwrap(), ..ExportOptions::default() };
    export(&world.snapshot(), &dir, &options, &Progress::default()).unwrap();
    let mut r = Reader::new(&dir);
    let (mut pockets, mut stone) = (0, 0);
    for x in -45..=-35 {
        for z in -45..=-35 {
            for y in 30..100 {
                match r.block(x, y, z).as_str() {
                    "minecraft:gravel" => {
                        assert!((40..=90).contains(&y), "gravel at {y}, out of its heights");
                        pockets += 1;
                    }
                    "minecraft:stone" if (40..=90).contains(&y) => stone += 1,
                    _ => {}
                }
            }
            // The strata of the ground stay: grass on top.
            assert_eq!(r.block(x, 99, z), "minecraft:grass_block");
        }
    }
    // About its share: the window is small for blobs of four blocks (the
    // share over a large volume is checked in massif-core).
    let share = pockets as f32 / (pockets + stone) as f32;
    assert!((0.12..0.48).contains(&share), "{pockets} gravel, {stone} stone: {share}");
    // Outside what is painted, the rock is whole.
    assert!((40..90).all(|y| r.block(-40, y, -55) != "minecraft:gravel"));
    std::fs::remove_dir_all(&dir).unwrap();

    // With ores on: block for block as the survival check counts them.
    world.meta.ores = Default::default();
    let dir = temp_dir("pockets-ores");
    export(&world.snapshot(), &dir, &options, &Progress::default()).unwrap();
    let mut r = Reader::new(&dir);
    let mut in_andesite = 0;
    for (x0, z0) in [(-40, -40), (40, 40)] {
        for x in x0 - 6..=x0 + 6 {
            for z in z0 - 6..=z0 + 6 {
                let (bare, expected) = (expected_with_pockets(&world, x, z), expected_with_ores(&world, x, z));
                for (i, want) in expected.iter().enumerate() {
                    let y = -64 + i as i32;
                    let got = r.block(x, y, z);
                    assert_eq!(&got, want, "block at ({x}, {y}, {z})");
                    if got.ends_with("_ore") {
                        assert_ne!(bare[i], "minecraft:gravel", "an ore in gravel at ({x}, {y}, {z})");
                        in_andesite += (bare[i] == "minecraft:andesite") as u32;
                    }
                }
            }
        }
    }
    assert!(in_andesite > 0, "ores take pockets of andesite too");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A sub-canopy layer grows in the air the base layer leaves: painted over
/// the same blocks as oaks, hazels change none of the oaks' blocks, and
/// stand in the air between them. A tree size painted chooses the objects
/// written: small oaks where small trees are marked.
#[test]
fn sub_canopy_grows_under_the_canopy() {
    let pole = |name: &str, h: u16, state: &str| ObjectDef::new(name, [1, h, 1], vec!["minecraft:air".into(), state.into()], vec![1; h as usize]);
    let bush = ObjectDef::new("Hazel", [3, 2, 3], vec!["minecraft:air".into(), "minecraft:azalea_leaves[distance=1,persistent=true,waterlogged=false]".into()], vec![1; 18]);
    let mut world = build_world();
    let first = world.registry.objects.len() as u32;
    world.registry.objects.extend([pole("Oak", 10, "minecraft:oak_log[axis=y]"), pole("Small oak", 4, "minecraft:birch_log[axis=y]"), bush]);
    let mut oaks = ObjectLayerDef::new("Oaks", &[first, first + 1], &world.registry);
    (oaks.soil_only, oaks.density, oaks.spacing, oaks.rotate, oaks.mirror) = (false, 1.0, 4, false, false);
    let oaks = world.registry.add_object_layer(oaks);
    let mut hazel = ObjectLayerDef::new("Hazel", &[first + 2], &world.registry);
    (hazel.soil_only, hazel.density, hazel.spacing, hazel.understory) = (false, 1.0, 3, true);
    let hazel = world.registry.add_object_layer(hazel);
    let mut only_oaks = world.clone();
    let paint = |w: &mut World, under: bool| {
        let mut h = History::default();
        h.begin("forest", 0);
        {
            let mut e = h.edit(w, 0);
            ops::paint_objects(&mut e, &hard(10.0), -40.0, -40.0, oaks, 1);
            if under {
                ops::paint_understory(&mut e, &hard(10.0), -40.0, -40.0, hazel, 2);
            }
        }
        h.commit();
    };
    paint(&mut only_oaks, false);
    paint(&mut world, true);
    let export_to = |w: &mut World, name: &str| {
        let dir = temp_dir(name);
        let options = ExportOptions { target: Target::release("1.21.11").unwrap(), ..ExportOptions::default() };
        export(&w.snapshot(), &dir, &options, &Progress::default()).unwrap();
        dir
    };
    let (a, b) = (export_to(&mut only_oaks, "canopy-oaks"), export_to(&mut world, "canopy-hazel"));
    let (mut ra, mut rb) = (Reader::new(&a), Reader::new(&b));
    let (mut logs, mut leaves) = (0, 0);
    for x in -50..=-30 {
        for z in -50..=-30 {
            for y in 100..112 {
                let (was, is) = (ra.block(x, y, z), rb.block(x, y, z));
                if was != "minecraft:air" {
                    assert_eq!(is, was, "the oaks' block at ({x}, {y}, {z})");
                    logs += 1;
                } else if is == "minecraft:azalea_leaves" {
                    leaves += 1;
                }
            }
        }
    }
    assert!(logs > 100 && leaves > 100, "{logs} blocks of oaks, {leaves} of hazels");
    std::fs::remove_dir_all(&a).unwrap();
    std::fs::remove_dir_all(&b).unwrap();

    // Small trees marked: the small oak only (4 high, birch logs here).
    let mut h = History::default();
    h.begin("sizes", 0);
    ops::paint_tree_size(&mut h.edit(&mut world, 0), &hard(12.0), -40.0, -40.0, massif_core::tile::SIZE_BUSHES, 3);
    h.commit();
    let c = export_to(&mut world, "canopy-small");
    let mut r = Reader::new(&c);
    let (mut small, mut tall) = (0, 0);
    for x in -48..=-32 {
        for z in -48..=-32 {
            if r.block(x, 100, z) == "minecraft:birch_log" {
                small += 1;
            }
            if r.block(x, 100, z) == "minecraft:oak_log" {
                tall += 1;
            }
        }
    }
    assert!(small > 5 && tall == 0, "{small} small oaks, {tall} tall ones");
    std::fs::remove_dir_all(&c).unwrap();
}

/// Frost and Lava come with every new map: unpainted, they change nothing,
/// and the map exports the same bytes as one made before them, which has
/// neither. Annotations are never exported.
#[test]
fn unpainted_frost_and_annotations_leave_the_export_unchanged() {
    let mut world = build_world();
    let (grass, seagrass) = (world.registry.cover_by_name("Grass").unwrap(), world.registry.cover_by_name("Seagrass").unwrap());
    let mut h = History::default();
    h.begin("covers", 0);
    {
        let mut e = h.edit(&mut world, 0);
        ops::paint_cover(&mut e, &hard(6.0), -40.0, -40.0, grass, 1);
        ops::paint_cover(&mut e, &hard(6.0), 40.0, 40.0, seagrass, 2);
    }
    h.commit();
    let mut before = world.clone();
    before.registry.covers.retain(|c| !c.frost && !c.lava);
    assert_eq!(before.registry.covers.len() + 2, world.registry.covers.len());
    let plain = temp_dir("frost-unpainted-before");
    export(&before.snapshot(), &plain, &ExportOptions::default(), &Progress::default()).unwrap();
    h.begin("marks", 0);
    ops::paint_annotation(&mut h.edit(&mut world, 0), &hard(30.0), -40.0, -40.0, 14, 3);
    ops::paint_annotation(&mut h.edit(&mut world, 0), &hard(30.0), 40.0, 40.0, 4, 4);
    h.commit();
    let dir = temp_dir("frost-unpainted-marked");
    export(&world.snapshot(), &dir, &ExportOptions::default(), &Progress::default()).unwrap();
    let mut regions = 0;
    for entry in std::fs::read_dir(plain.join("region")).unwrap() {
        let name = entry.unwrap().file_name();
        assert!(region_bytes(&plain.join("region").join(&name)) == region_bytes(&dir.join("region").join(&name)), "{name:?} differs");
        regions += 1;
    }
    assert!(regions > 0);
    std::fs::remove_dir_all(&dir).unwrap();
    std::fs::remove_dir_all(&plain).unwrap();
}

/// Frost, as WorldPainter's: snow on the ground, and the top of the water
/// frozen, in the game as on the map; and Lava, the water turned to lava.
#[test]
fn frost_lays_snow_and_freezes_the_water() {
    let mut world = build_world();
    let frost = world.registry.cover_by_name("Frost").unwrap();
    assert!(world.registry.cover(frost).unwrap().frost);
    let lava = world.registry.cover_by_name("Lava").unwrap();
    assert!(world.registry.cover(lava).unwrap().lava);
    let mut h = History::default();
    h.begin("frost", 0);
    {
        let mut e = h.edit(&mut world, 0);
        ops::paint_cover(&mut e, &hard(6.0), -40.0, -40.0, frost, 1);
        ops::paint_cover(&mut e, &hard(6.0), 40.0, 40.0, frost, 2);
        ops::paint_cover(&mut e, &hard(1.5), 31.0, 40.0, lava, 3);
    }
    h.commit();
    let dir = temp_dir("frost");
    let options = ExportOptions {
        target: Target::release("1.21.11").unwrap(),
        ..ExportOptions::default()
    };
    export(&world.snapshot(), &dir, &options, &Progress::default()).unwrap();
    let mut r = Reader::new(&dir);
    // Snow on the plateau.
    assert_eq!(r.block(-40, 99, -40), "minecraft:grass_block");
    assert_eq!(r.state(-40, 100, -40), "minecraft:snow|layers=1");
    // The basin's water frozen at its top only, the sand under it bare.
    for x in 37..=43 {
        for z in 37..=43 {
            assert_eq!(r.block(x, 49, z), "minecraft:sand");
            assert_eq!(r.block(x, 50, z), "minecraft:water", "at ({x}, 50, {z})");
            assert_eq!(r.block(x, 61, z), "minecraft:water");
            assert_eq!(r.block(x, 62, z), "minecraft:ice", "at ({x}, 62, {z})");
            assert_eq!(r.block(x, 63, z), "minecraft:air");
        }
    }
    // Beyond the brush, the water is open.
    assert_eq!(r.block(40, 62, 50), "minecraft:water");
    // Under the lava, the whole of the water is lava, the sand under it.
    assert_eq!(r.block(31, 49, 40), "minecraft:sand");
    for y in 50..63 {
        assert_eq!(r.block(31, y, 40), "minecraft:lava", "at (31, {y}, 40)");
    }
    assert_eq!(r.block(31, 63, 40), "minecraft:air");
    std::fs::remove_dir_all(&dir).unwrap();

    // Before 1.13, ice is block 79.
    let dir = temp_dir("frost-old");
    let old = ExportOptions {
        target: Target::release("1.12.2").unwrap(),
        ..ExportOptions::default()
    };
    export(&world.snapshot(), &dir, &old, &Progress::default()).unwrap();
    let mut r = Reader::new(&dir);
    r.any_version = true;
    assert_eq!(r.block(40, 62, 40), "minecraft:ice");
    assert_eq!(r.block(40, 61, 40), "minecraft:water");
    assert_eq!(r.block(-40, 100, -40), "minecraft:snow");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Lily pads float on the basin's still water, in the air over its top
/// block, the water and the sand under them as they were; on dry ground
/// they grow nowhere.
#[test]
fn floating_covers_grow_on_the_water() {
    let mut world = build_world();
    let lily = massif_core::packs::PLANT_PRESETS.iter().find(|p| p.name == "Lily pads").unwrap().install(&mut world.registry);
    world.registry.covers[lily as usize - 1].density = 1.0;
    let mut h = History::default();
    h.begin("lily pads", 0);
    {
        let mut e = h.edit(&mut world, 0);
        ops::paint_cover(&mut e, &hard(6.0), 40.0, 40.0, lily, 1);
        ops::paint_cover(&mut e, &hard(6.0), -40.0, -40.0, lily, 2);
    }
    h.commit();
    let dir = temp_dir("lily-pads");
    let options = ExportOptions {
        target: Target::release("1.21.11").unwrap(),
        ..ExportOptions::default()
    };
    export(&world.snapshot(), &dir, &options, &Progress::default()).unwrap();
    let mut r = Reader::new(&dir);
    for x in 37..=43 {
        for z in 37..=43 {
            assert_eq!(r.block(x, 49, z), "minecraft:sand");
            for y in 50..=62 {
                assert_eq!(r.block(x, y, z), "minecraft:water", "at ({x}, {y}, {z})");
            }
            assert_eq!(r.block(x, 63, z), "minecraft:lily_pad", "at ({x}, 63, {z})");
            assert_eq!(r.block(x, 64, z), "minecraft:air");
        }
    }
    // Beyond the brush, open water; on the plateau, nothing.
    assert_eq!(r.block(40, 63, 50), "minecraft:air");
    assert_eq!(r.block(-40, 99, -40), "minecraft:grass_block");
    assert_eq!(r.block(-40, 100, -40), "minecraft:air");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A plant of land and water (reeds by a river) grows on dry ground and
/// in water as shallow as it is high, waterlogged there; not in deep water.
#[test]
fn plants_of_land_and_water_grow_in_the_shallows() {
    let mut world = build_world();
    let mut def = CoverDef::new("Reeds", [90, 140, 60], &[("minecraft:mangrove_propagule[waterlogged=false]", 1)], 1.0);
    (def.soil_only, def.underwater, def.on_land) = (false, true, true);
    let reeds = world.registry.add_cover(def);
    let mut h = History::default();
    h.begin("reeds", 0);
    {
        let mut e = h.edit(&mut world, 0);
        // A shelf one block deep, one two deep, in the basin flooded to 63.
        ops::set_height(&mut e, &hard(2.0), 36.0, 40.0, 62.0, Surface::Top);
        ops::set_height(&mut e, &hard(2.0), 44.0, 40.0, 61.0, Surface::Top);
        ops::paint_cover(&mut e, &hard(7.0), 40.0, 40.0, reeds, 1);
        ops::paint_cover(&mut e, &hard(6.0), -40.0, -40.0, reeds, 2);
    }
    h.commit();
    let dir = temp_dir("reeds");
    let options = ExportOptions {
        target: Target::release("1.21.11").unwrap(),
        ..ExportOptions::default()
    };
    export(&world.snapshot(), &dir, &options, &Progress::default()).unwrap();
    let mut r = Reader::new(&dir);
    // On the plateau, dry.
    assert_eq!(r.block(-40, 99, -40), "minecraft:grass_block");
    assert_eq!(r.block(-40, 100, -40), "minecraft:mangrove_propagule");
    assert_eq!(waterlogged(&dir, -40, -40, "minecraft:mangrove_propagule"), ["false"]);
    // On the shelf one deep, in the water's top block, waterlogged (which
    // fastanvil does not read: from the chunk's palette).
    assert_eq!(r.block(36, 62, 40), "minecraft:mangrove_propagule");
    assert_eq!(waterlogged(&dir, 36, 40, "minecraft:mangrove_propagule"), ["true"]);
    assert_eq!(r.block(36, 63, 40), "minecraft:air");
    // Two deep, and in the deep basin: water only.
    assert_eq!(r.block(44, 61, 40), "minecraft:water");
    assert_eq!(r.block(44, 62, 40), "minecraft:water");
    assert_eq!(r.block(40, 50, 40), "minecraft:water");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn covers_grow_where_they_are_painted() {
    let mut world = covered_world();
    let dir = temp_dir("covers");
    let options = ExportOptions {
        target: Target::release("1.21.11").unwrap(),
        ..ExportOptions::default()
    };
    export(&world.snapshot(), &dir, &options, &Progress::default()).unwrap();
    let mut r = Reader::new(&dir);
    // Tall grass on the plateau, in two halves.
    assert_eq!(r.block(-40, 99, -40), "minecraft:grass_block");
    assert_eq!(r.state(-40, 100, -40), "minecraft:tall_grass|half=lower");
    assert_eq!(r.state(-40, 101, -40), "minecraft:tall_grass|half=upper");
    assert_eq!(r.block(-40, 102, -40), "minecraft:air");
    // Not under the slab, whose top is the column's: cane grows there, 1
    // to 3 high, on sand.
    assert_eq!(r.block(-40, 71, 40), "minecraft:air");
    let mut heights = std::collections::BTreeSet::new();
    for x in -43..=-37 {
        for z in 37..=43 {
            assert_eq!(r.block(x, 154, z), "minecraft:sand");
            let h = (155..160).take_while(|&y| r.block(x, y, z) == "minecraft:sugar_cane").count();
            assert!((1..=3).contains(&h), "cane {h} high at ({x}, {z})");
            heights.insert(h);
        }
    }
    assert_eq!(heights.len(), 3, "{heights:?}");
    // Seagrass grows in the basin, under the water; grass does not.
    let mut seagrass = 0;
    for x in 36..=44 {
        for z in 36..=44 {
            assert_eq!(r.block(x, 49, z), "minecraft:sand");
            match r.block(x, 50, z).as_str() {
                "minecraft:seagrass" => seagrass += 1,
                "minecraft:tall_seagrass" => {
                    seagrass += 1;
                    assert_eq!(r.state(x, 51, z), "minecraft:tall_seagrass|half=upper");
                }
                other => assert_eq!(other, "minecraft:water", "at ({x}, 50, {z})"),
            }
        }
    }
    assert!(seagrass > 8, "{seagrass} seagrass");
    // Grass over the cave: about half the columns, short grass mostly.
    let over_cave: Vec<String> = (37..=43).flat_map(|x| (-43..=-37).map(move |z| (x, z))).map(|(x, z)| r.block(x, 80, z)).collect();
    let short = over_cave.iter().filter(|b| *b == "minecraft:short_grass").count();
    let bare = over_cave.iter().filter(|b| *b == "minecraft:air").count();
    assert!(short > 10 && bare > 10 && short + bare + 12 > over_cave.len(), "{over_cave:?}");
    // Nothing else changed: the plateau around and the cave below.
    assert_eq!(r.block(-48, 100, -40), "minecraft:air");
    assert_eq!(r.block(40, 55, -40), "minecraft:moss_block");
    assert_eq!(r.block(40, 56, -40), "minecraft:air");
    std::fs::remove_dir_all(&dir).unwrap();

    // Versions without some of the plants: short grass of old was grass,
    // and before 1.13 plants were numbered, tall ones as double plants
    // (and the reader calls block 31, grass the plant, tall grass).
    for (name, tall, short) in [("1.19.2", "minecraft:tall_grass", "minecraft:grass"), ("1.12.2", "minecraft:double_plant", "minecraft:tall_grass")] {
        let target = Target::release(name).unwrap();
        let dir = temp_dir(&format!("covers-{name}"));
        let options = ExportOptions {
            target,
            ..ExportOptions::default()
        };
        export(&world.snapshot(), &dir, &options, &Progress::default()).unwrap();
        let mut r = Reader::new(&dir);
        r.any_version = true;
        assert_eq!(r.block(-40, 100, -40), tall, "{name}");
        assert_eq!(r.block(-40, 101, -40), tall, "{name}");
        let over_cave = (37..=43).flat_map(|x| (-43..=-37).map(move |z| (x, z))).filter(|&(x, z)| r.block(x, 80, z) == short).count();
        assert!(over_cave > 10, "{name}: {over_cave} of {short}");
        assert_eq!(r.block(-40, 155, 40), if name == "1.12.2" { "minecraft:reeds" } else { "minecraft:sugar_cane" }, "{name}");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

/// A little oak: a trunk 3 high on a block of dirt, leaves around its
/// top, a vine on the east of its trunk.
fn little_oak() -> ObjectDef {
    let (w, h, l) = (5usize, 6usize, 5usize);
    let palette = vec![
        "minecraft:air".to_owned(),
        "minecraft:dirt".to_owned(),
        "minecraft:oak_log[axis=x]".to_owned(),
        "minecraft:oak_leaves[distance=1,persistent=true,waterlogged=false]".to_owned(),
        "minecraft:vine[east=false,north=false,south=false,up=false,west=true]".to_owned(),
    ];
    let mut blocks = vec![0u16; w * h * l];
    let at = |x: usize, y: usize, z: usize| x + z * w + y * w * l;
    blocks[at(2, 0, 2)] = 1;
    for y in 1..4 {
        blocks[at(2, y, 2)] = 2;
    }
    for y in 3..6 {
        for z in 1..4 {
            for x in 0..5 {
                if blocks[at(x, y, z)] == 0 {
                    blocks[at(x, y, z)] = 3;
                }
            }
        }
    }
    blocks[at(3, 2, 2)] = 4;
    ObjectDef::new("Little oak", [w as u16, h as u16, l as u16], palette, blocks)
}

/// `minecraft:vine[east=true,…]` and `minecraft:vine|east=true,…` (as the
/// reader gives it, leaving out whether a block is waterlogged) name the
/// same block.
fn same_state(want: &str, got: &str) -> bool {
    let parse = |s: &str, sep: char| {
        let (name, props) = s.split_once(sep).unwrap_or((s, ""));
        let mut props: Vec<String> = props.trim_end_matches(']').split(',').filter(|p| !p.is_empty() && !p.starts_with("waterlogged=")).map(str::to_owned).collect();
        props.sort();
        (name.to_owned(), props)
    };
    parse(want, '[') == parse(got, '|')
}

/// An object of its own rules, as WorldPainter's attributes say: raised
/// three blocks, its foundation goes down to the ground; its trunk, the
/// block placed as air, is a hollow; its leaves decay; the export of the
/// same map without rules is as before.
#[test]
fn objects_are_placed_by_their_own_rules() {
    use massif_core::objects::{Leaves, Mirroring, ObjectRules, Turning};
    let mut w = generate(&GenParams { tiles_x: 2, tiles_z: 2, seed: 7, ..GenParams::default() });
    let k = w.registry.objects.len() as u32;
    w.registry.objects.push(little_oak());
    let mut layer = ObjectLayerDef::new("Oaks", &[k], &w.registry);
    (layer.spacing, layer.density, layer.soil_only) = (12, 1.0, false);
    let n = w.registry.add_object_layer(layer);
    let mut h = History::default();
    h.begin("oaks", 0);
    {
        let mut e = h.edit(&mut w, 0);
        ops::set_height(&mut e, &hard(60.0), 0.0, 0.0, 90.0, Surface::Top);
        ops::paint_objects(&mut e, &hard(30.0), 0.0, 0.0, n, 1);
    }
    h.commit();
    w.registry.objects[k as usize].rules = Some(Box::new(ObjectRules {
        turning: Turning::Fixed(0),
        mirroring: Mirroring::Never,
        offset: 3,
        extend_foundation: true,
        leaves: Leaves::Decay,
        replace_with_air: Some("minecraft:oak_log[axis=x]".into()),
        ..ObjectRules::default()
    }));
    let snapshot = w.snapshot();
    let dim = &w.dims[0];
    let mat = Materializer::new(&w.registry, w.meta.seed, dim.min_y);
    let mut placements = Vec::new();
    for pos in [TilePos::new(-1, -1), TilePos::new(0, -1), TilePos::new(-1, 0), TilePos::new(0, 0)] {
        let stack = TileStack::new(dim, pos, true).unwrap();
        placements.extend(massif_core::objects::tile_placements(&w.registry, &mat, w.meta.seed as u64, false, &stack, pos));
    }
    assert!(placements.len() >= 8, "{} oaks", placements.len());
    let dir = temp_dir("object-rules");
    let options = ExportOptions { target: Target::release("1.21.11").unwrap(), ..ExportOptions::default() };
    export(&snapshot, &dir, &options, &Progress::default()).unwrap();
    let mut r = Reader::new(&dir);
    for p in &placements {
        assert_eq!((p.y, p.turn, p.mirror), (93, 0, false), "{p:?}");
        // The dirt under the trunk, and on down to the grass.
        for y in 90..=92 {
            assert_eq!(r.block(p.x, y, p.z), "minecraft:dirt", "{p:?} at {y}");
        }
        assert_eq!(r.block(p.x, 89, p.z), "minecraft:grass_block");
        // The trunk a hollow; leaves that decay.
        for y in 93..=94 {
            assert_eq!(r.block(p.x, y, p.z), "minecraft:air", "{p:?} at {y}");
        }
        let leaf = r.state(p.x - 2, p.y + 2, p.z - 1);
        assert!(leaf.starts_with("minecraft:oak_leaves") && leaf.contains("persistent=false"), "{p:?}: {leaf}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Objects of a layer painted across the border of two tiles stand whole,
/// turned and mirrored, in every chunk they reach.
#[test]
fn objects_stand_across_chunks_and_tiles() {
    let mut w = generate(&GenParams {
        tiles_x: 4,
        tiles_z: 2,
        landform: Landform::Hills,
        seed: 7,
        ..GenParams::default()
    });
    let k = w.registry.objects.len() as u32;
    w.registry.objects.push(little_oak());
    let mut layer = ObjectLayerDef::new("Oaks", &[k], &w.registry);
    layer.spacing = 12;
    layer.density = 1.0;
    layer.soil_only = false;
    let n = w.registry.add_object_layer(layer);
    let mut h = History::default();
    h.begin("oaks", 0);
    {
        let mut e = h.edit(&mut w, 0);
        ops::set_height(&mut e, &hard(40.0), 128.0, -40.0, 90.0, Surface::Top);
        ops::paint_objects(&mut e, &hard(30.0), 128.0, -40.0, n, 1);
    }
    h.commit();
    let snapshot = w.snapshot();
    let def = &w.registry.objects[k as usize];
    let dim = &w.dims[0];
    let mat = Materializer::new(&w.registry, w.meta.seed, dim.min_y);
    let mut placements = Vec::new();
    for pos in [TilePos::new(0, -1), TilePos::new(1, -1)] {
        let stack = TileStack::new(dim, pos, true).unwrap();
        placements.extend(massif_core::objects::tile_placements(&w.registry, &mat, w.meta.seed as u64, false, &stack, pos));
    }
    assert!(placements.len() >= 12, "{} oaks", placements.len());
    // Some across the two tiles, some across two chunks, every way round.
    assert!(placements.iter().any(|p| p.bounds(def).x0 < 128 && p.bounds(def).x1 > 128), "{placements:?}");
    assert!(placements.iter().any(|p| {
        let b = p.bounds(def);
        b.x0.div_euclid(16) != (b.x1 - 1).div_euclid(16) && (b.x0 >= 128 || b.x1 <= 128)
    }));
    assert!(placements.iter().any(|p| p.mirror) && placements.iter().any(|p| p.turn % 2 == 1));

    let dir = temp_dir("objects");
    let options = ExportOptions {
        target: Target::release("1.21.11").unwrap(),
        ..ExportOptions::default()
    };
    export(&snapshot, &dir, &options, &Progress::default()).unwrap();
    let mut r = Reader::new(&dir);
    for p in &placements {
        assert_eq!(p.y, 90, "{p:?}");
        for by in 0..6 {
            for bz in 0..5 {
                for bx in 0..5 {
                    let k = def.at(bx, by, bz);
                    let (x, y, z) = p.world(def, bx as i32, by as i32, bz as i32);
                    let got = r.state(x, y, z);
                    if by == 0 {
                        // The dirt goes into the ground, which it leaves as
                        // it is.
                        assert_eq!(r.block(x, y, z), "minecraft:grass_block", "{p:?}");
                        continue;
                    }
                    let want = if k == 0 { "minecraft:air".to_owned() } else { transform_state(&def.palette[k as usize], p.turn, p.mirror) };
                    assert!(same_state(&want, &got), "{p:?} block {bx} {by} {bz} at ({x}, {y}, {z}): want {want}, got {got}");
                }
            }
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();

    // Before 1.13, numbered: the crowns are there. (The reader cannot
    // name logs lying along x or z before 1.13: axis bits 4 and 8, as the
    // game writes them, are beyond what it expects.)
    let dir = temp_dir("objects-1.12");
    let options = ExportOptions {
        target: Target::release("1.12.2").unwrap(),
        ..ExportOptions::default()
    };
    export(&snapshot, &dir, &options, &Progress::default()).unwrap();
    let mut r = Reader::new(&dir);
    r.any_version = true;
    for p in &placements {
        let (x, y, z) = p.world(def, 2, 5, 2);
        assert_eq!(r.block(x, y, z), "minecraft:oak_leaves", "{p:?}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn tall_maps_get_their_build_limits() {
    let mut world = generate(&GenParams {
        tiles_x: 1,
        tiles_z: 1,
        landform: Landform::Mountains,
        relief: 1200.0,
        min_y: -64,
        max_y: 1024,
        seed: 3,
        ..GenParams::default()
    });
    assert_eq!((world.dims[0].min_y, world.dims[0].max_y), (-64, 1024));
    let tallest = world.dims[0].ground().view(TilePos::new(0, 0)).map(|t| (0..128 * 128).map(|i| t.top.get(i)).fold(0.0f32, f32::max)).unwrap();
    assert!(tallest > 400.0, "mountains past 320: {tallest}");
    world.meta.spawn = [0, 200, 0];
    let dir = temp_dir("tall");
    let options = ExportOptions {
        target: Target::release("1.21.11").unwrap(),
        ..ExportOptions::default()
    };
    export(&world.snapshot(), &dir, &options, &Progress::default()).unwrap();
    let json = std::fs::read_to_string(dir.join("datapacks/massif_build_limits/data/minecraft/dimension_type/overworld.json")).unwrap();
    assert!(json.contains("\"min_y\": -64") && json.contains("\"height\": 1088"), "{json}");
    assert!(dir.join("datapacks/massif_build_limits/pack.mcmeta").exists());
    // The highest column is written up there.
    let mut reader = Reader::new(&dir);
    let top = (-64..1024).rev().find(|&y| (0..128).step_by(4).any(|x| (0..128).step_by(4).any(|z| reader.block(x, y, z) != "minecraft:air")));
    assert!(top.is_some_and(|y| y > 320), "blocks above 320: {top:?}");
    // The game's own limits need no pack.
    let mut plain = generate(&GenParams {
        tiles_x: 1,
        tiles_z: 1,
        ..GenParams::default()
    });
    let dir2 = temp_dir("plain");
    export(&plain.snapshot(), &dir2, &options, &Progress::default()).unwrap();
    assert!(!dir2.join("datapacks/massif_build_limits").exists());
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&dir2);
}

/// The overworld's type in the height pack is each version's own, its
/// limits changed: 26.1 wants `has_ender_dragon_fight` (without it the
/// game would not load the pack, and the world would open cut at 320),
/// 1.21.11 has the sky, fog, music and beds in attributes, 1.21.6 has the
/// clouds' height. Every one is JSON with the limits asked.
#[test]
fn the_height_pack_has_each_versions_overworld() {
    use massif_anvil::export::overworld_type;
    for (name, wants, lacks) in [
        ("1.18.2", &["ultrawarm", "effects", "bed_works"][..], &["monster_spawn_light_level", "cloud_height", "attributes"][..]),
        ("1.20.4", &["monster_spawn_light_level", "effects"][..], &["cloud_height", "attributes"][..]),
        ("1.21.8", &["cloud_height", "effects"][..], &["attributes"][..]),
        ("1.21.11", &["attributes", "timelines"][..], &["has_ender_dragon_fight", "effects", "ultrawarm"][..]),
        ("26.1", &["attributes", "has_ender_dragon_fight", "default_clock"][..], &["effects"][..]),
        ("26.2", &["has_ender_dragon_fight"][..], &[][..]),
        ("26.3", &["has_ender_dragon_fight", "minecraft:gameplay/straw_bed_rule"][..], &[][..]),
    ] {
        let json = overworld_type(&Target::release(name).unwrap(), -128, 1152);
        let value: serde_json::Value = serde_json::from_str(&json).unwrap_or_else(|e| panic!("{name}: {e}\n{json}"));
        assert_eq!((value["min_y"].as_i64(), value["height"].as_i64(), value["logical_height"].as_i64()), (Some(-128), Some(1152), Some(1152)), "{name}");
        for key in wants {
            assert!(json.contains(&format!("\"{key}\"")), "{name} wants {key}");
        }
        for key in lacks {
            assert!(!json.contains(&format!("\"{key}\"")), "{name} has no {key}");
        }
    }
}

/// On a drive formatted for Windows, macOS writes "._" files beside every
/// file it writes, holding their extended attributes; the game reads
/// `._overworld.json` in a data pack as an entry, fails, and opens the world
/// without the pack. The export leaves none: neither the ones the drive
/// adds, nor those in a data pack copied in. A file named "._" that is no
/// AppleDouble file stays.
#[test]
fn the_export_leaves_no_apple_double_files() {
    let apple_double = |path: &std::path::Path| {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, [0x00, 0x05, 0x16, 0x07, 0x00, 0x02, 0x00, 0x00, b'M', b'a', b'c']).unwrap();
    };
    // A data pack carried on such a drive: its "._" files come with it.
    let pack = temp_dir("pack-with-apple-double").join("my_pack");
    std::fs::create_dir_all(pack.join("data/minecraft/dimension_type")).unwrap();
    std::fs::write(pack.join("pack.mcmeta"), r#"{"pack": {"pack_format": 48, "description": "x"}}"#).unwrap();
    apple_double(&pack.join("._pack.mcmeta"));
    apple_double(&pack.join("data/._minecraft"));
    std::fs::write(pack.join("._notes.txt"), "not an AppleDouble file").unwrap();
    let mut world = generate(&GenParams { tiles_x: 1, tiles_z: 1, min_y: -64, max_y: 512, ..GenParams::default() });
    world.meta.spawn = [0, 100, 0];
    let dir = temp_dir("apple-double");
    // What the drive added to an export before.
    apple_double(&dir.join("datapacks/massif_build_limits/data/minecraft/dimension_type/._overworld.json"));
    apple_double(&dir.join("._level.dat"));
    let options = ExportOptions { target: Target::release("26.3").unwrap(), datapacks: vec![pack.clone()], overwrite: true, ..ExportOptions::default() };
    export(&world.snapshot(), &dir, &options, &Progress::default()).unwrap();
    let mut left = Vec::new();
    let mut stack = vec![dir.clone()];
    while let Some(folder) = stack.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let entry = entry.unwrap();
            if entry.file_type().unwrap().is_dir() {
                stack.push(entry.path());
            } else if entry.file_name().to_string_lossy().starts_with("._") {
                left.push(entry.path());
            }
        }
    }
    assert_eq!(left, vec![dir.join("datapacks/my_pack/._notes.txt")], "only the file that is no AppleDouble file is left");
    assert!(dir.join("datapacks/my_pack/pack.mcmeta").exists() && dir.join("datapacks/massif_build_limits/data/minecraft/dimension_type/overworld.json").exists());
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(pack.parent().unwrap());
}

#[test]
fn unusual_worlds_are_handled() {
    // An empty map has nothing to export.
    let empty = World::new(Default::default());
    let dir = temp_dir("empty");
    let err = export(&empty, &dir, &ExportOptions::default(), &Progress::default()).unwrap_err();
    assert!(matches!(err, ExportError::Empty), "{err}");

    // A terrain pointing at a block that does not exist is reported, not
    // exported as garbage.
    let mut world = build_world();
    world.registry.terrains[1].strata[0].blocks[0].0 = massif_core::BlockId(9999);
    let err = export(&world.snapshot(), &dir, &ExportOptions::default(), &Progress::default())
        .unwrap_err();
    assert!(matches!(err, ExportError::Unsupported(_)), "{err}");

    // Unknown terrain and biome ids in tiles fall back instead of panicking.
    let mut world = build_world();
    let mut h = History::default();
    h.begin("junk", 0);
    {
        let mut e = h.edit(&mut world, 0);
        ops::paint_terrain(&mut e, &hard(6.0), 0.0, 0.0, TerrainId(60_000), 1);
        ops::paint_biome(&mut e, &hard(6.0), 0.0, 0.0, BiomeId(60_000), 1);
    }
    h.commit();
    export(&world.snapshot(), &dir, &ExportOptions::default(), &Progress::default()).unwrap();
    let mut reader = Reader::new(&dir);
    let top = (-64..320).rev().find(|&y| reader.block(0, y, 0) != "minecraft:air").unwrap();
    assert!(reader.block(0, top, 0).starts_with("minecraft:"));
    assert_eq!(reader.biome(0, top, 0), Biome::Plains);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A map dressed from the packs: cherry trees of the tree pack, a mix of
/// rock in beds and a preset of flowers, exported for today's game and for
/// 1.19.2, which has no cherry trees: there they are birches, their axis
/// and their leaves' persistence kept.
#[test]
fn packs_are_exported() {
    use massif_core::packs::{MATERIAL_MIXES, PLANT_PRESETS};
    use massif_core::treepack::TreeKind;
    let mut w = generate(&GenParams {
        tiles_x: 4,
        tiles_z: 2,
        landform: Landform::Hills,
        seed: 7,
        ..GenParams::default()
    });
    let trees = TreeKind::Cherry.install(&mut w.registry);
    let beds = MATERIAL_MIXES.iter().find(|m| m.name == "Grey cliff strata").unwrap().install(&mut w.registry);
    let flowers = PLANT_PRESETS.iter().find(|p| p.name == "Tulip field").unwrap().install(&mut w.registry);
    let mut h = History::default();
    h.begin("packs", 0);
    {
        let mut e = h.edit(&mut w, 0);
        ops::set_height(&mut e, &hard(60.0), 128.0, -40.0, 90.0, Surface::Top);
        ops::paint_objects(&mut e, &hard(30.0), 128.0, -40.0, trees, 1);
        ops::paint_cover(&mut e, &hard(30.0), 128.0, -40.0, flowers, 2);
        ops::paint_terrain(&mut e, &hard(12.0), 180.0, -40.0, beds, 3);
    }
    h.commit();
    let snapshot = w.snapshot();
    let dim = &w.dims[0];
    let mat = Materializer::new(&w.registry, w.meta.seed, dim.min_y);
    let mut placements = Vec::new();
    for pos in [TilePos::new(0, -1), TilePos::new(1, -1)] {
        let stack = TileStack::new(dim, pos, true).unwrap();
        placements.extend(massif_core::objects::tile_placements(&w.registry, &mat, w.meta.seed as u64, false, &stack, pos));
    }
    assert!(placements.len() >= 4, "{} trees", placements.len());
    let rock: Vec<String> = MATERIAL_MIXES.iter().find(|m| m.name == "Grey cliff strata").unwrap().blocks.iter().map(|b| format!("minecraft:{}", b.0)).collect();
    for (version, log, leaves) in [("1.21.11", "minecraft:cherry_log", "minecraft:cherry_leaves"), ("1.19.2", "minecraft:birch_log", "minecraft:birch_leaves")] {
        let dir = temp_dir(&format!("packs-{version}"));
        let options = ExportOptions {
            target: Target::release(version).unwrap(),
            ..ExportOptions::default()
        };
        export(&snapshot, &dir, &options, &Progress::default()).unwrap();
        let mut r = Reader::new(&dir);
        let mut leaves_seen = 0;
        for p in &placements {
            let def = &w.registry.objects[p.object as usize];
            let [ax, _, az] = def.anchor.map(|a| a as i32);
            let (x, y, z) = p.world(def, ax, 0, az);
            let foot = r.state(x, y, z);
            assert!(foot.starts_with(log) && foot.contains("axis=y"), "{version}: {foot}");
            for by in 0..def.size[1] as usize {
                for bz in 0..def.size[2] as usize {
                    for bx in 0..def.size[0] as usize {
                        let k = def.at(bx, by, bz);
                        if k != 0 && def.palette[k as usize].contains("_leaves") {
                            let (x, y, z) = p.world(def, bx as i32, by as i32, bz as i32);
                            let got = r.state(x, y, z);
                            if got.starts_with(leaves) {
                                assert!(got.contains("persistent=true"), "{version}: {got}");
                                leaves_seen += 1;
                            }
                        }
                    }
                }
            }
        }
        assert!(leaves_seen > 100, "{version}: {leaves_seen} leaves");
        // The beds: every block down the column is of the mix.
        for y in 70..90 {
            let b = r.block(180, y, -40);
            assert!(rock.contains(&b), "{version}: {b} at {y}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

/// A selection changes nothing in an export unless it is asked to keep to
/// it; asked, only the tiles the selection holds are written.
#[test]
fn an_export_can_keep_to_the_selection() {
    use massif_core::selection::{Selection, Shape};
    let mut world = build_world();
    let plain = temp_dir("sel-plain");
    export(&world.snapshot(), &plain, &ExportOptions::default(), &Progress::default()).unwrap();
    let mut h = History::default();
    let shape = Selection::shape(&Shape::Rect(massif_core::BlockRect::new(-60, 10, 60, 60))).feather(6);
    assert!(h.select(&mut world, 0, "Select", Some(shape)));
    let ignored = temp_dir("sel-ignored");
    export(&world.snapshot(), &ignored, &ExportOptions::default(), &Progress::default()).unwrap();
    let mut names: Vec<_> = std::fs::read_dir(plain.join("region")).unwrap().map(|e| e.unwrap().file_name()).collect();
    names.sort();
    assert!(!names.is_empty());
    for name in &names {
        assert!(region_bytes(&plain.join("region").join(name)) == region_bytes(&ignored.join("region").join(name)), "{name:?}");
    }
    let only = temp_dir("sel-only");
    let options = ExportOptions {
        selection_only: true,
        ..ExportOptions::default()
    };
    let stats = export(&world.snapshot(), &only, &options, &Progress::default()).unwrap();
    // The rectangle lies across tiles (-1, 0) and (0, 0): two tiles of
    // 8 × 8 chunks, of the map's four.
    assert_eq!(stats.chunks, 2 * 64);
    for dir in [plain, ignored, only] {
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

/// A room sculpted in 3D under the hills, half full of lava in a world of
/// water: its air and its lake are exported as such, every block of it,
/// and the columns through it as the model composes them, the lake aside.
#[test]
fn sculpted_cave_lakes_are_exported() {
    use massif_core::voxel::{ChunkPos, Fluid, densities_of};
    let mut world = build_world();
    let pos = ChunkPos::containing(-90, 0, -90);
    let (ox, oy, oz) = pos.origin();
    let mut chunk = densities_of(&world.dims[0], &[pos]).pop().unwrap().1;
    for ly in 2..12 {
        for lz in 2..14 {
            for lx in 2..14 {
                chunk.set(lx, ly, lz, 0);
                if ly < 6 {
                    chunk.set_fluid(lx, ly, lz, Some(Fluid::Lava));
                }
            }
        }
    }
    let mut h = History::default();
    h.begin("room", 0);
    h.edit(&mut world, 0).set_voxels(vec![(pos, std::sync::Arc::new(chunk.clone()))]);
    h.commit();
    let dir = temp_dir("sculpted-lakes");
    export(&world.snapshot(), &dir, &ExportOptions::default(), &Progress::default()).unwrap();
    let mut reader = Reader::new(&dir);
    let (mut air, mut lava) = (0, 0);
    for ly in 2..12 {
        for lz in 2..14 {
            for lx in 2..14 {
                let got = reader.block(ox + lx, oy + ly, oz + lz);
                if ly < 6 {
                    assert_eq!(got, "minecraft:lava", "({}, {}, {})", ox + lx, oy + ly, oz + lz);
                    lava += 1;
                } else {
                    assert!(got == "minecraft:air" || got == "minecraft:cave_air", "({}, {}, {}): {got}", ox + lx, oy + ly, oz + lz);
                    air += 1;
                }
            }
        }
    }
    assert_eq!((lava, air), (4 * 144, 6 * 144));
    for (x, z) in [(ox + 5, oz + 9), (ox + 2, oz + 13), (ox, oz)] {
        let expected = expected_column(&world, x, z);
        for (i, want) in expected.iter().enumerate() {
            let y = -64 + i as i32;
            let got = reader.block(x, y, z);
            if got != "minecraft:lava" {
                assert_eq!(&got, want, "block at ({x}, {y}, {z})");
            }
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The block entities of the chunk holding `(x, z)`: their ids and places.
/// The `waterlogged` values of block `name` in the palettes of the chunk
/// holding `(x, z)`.
fn waterlogged(dir: &Path, x: i32, z: i32, name: &str) -> Vec<String> {
    use fastnbt::Value;
    let (cx, cz) = (x >> 4, z >> 4);
    let path = region_dir(dir).join(format!("r.{}.{}.mca", cx >> 5, cz >> 5));
    let mut region = Region::from_stream(std::fs::File::open(path).unwrap()).unwrap();
    let data = region.read_chunk((cx & 31) as usize, (cz & 31) as usize).unwrap().unwrap();
    let Value::Compound(root) = fastnbt::from_bytes::<Value>(&data).unwrap() else { panic!("a chunk is a compound") };
    let Some(Value::List(sections)) = root.get("sections") else { return Vec::new() };
    let mut out = Vec::new();
    for section in sections {
        let Value::Compound(section) = section else { continue };
        let Some(Value::Compound(states)) = section.get("block_states") else { continue };
        let Some(Value::List(palette)) = states.get("palette") else { continue };
        for entry in palette {
            let Value::Compound(entry) = entry else { continue };
            if entry.get("Name") != Some(&Value::String(name.to_owned())) {
                continue;
            }
            if let Some(Value::Compound(props)) = entry.get("Properties")
                && let Some(Value::String(v)) = props.get("waterlogged")
            {
                out.push(v.clone());
            }
        }
    }
    out
}

fn block_entities(dir: &Path, x: i32, z: i32) -> Vec<(String, i32, i32, i32)> {
    use fastnbt::Value;
    let (cx, cz) = (x >> 4, z >> 4);
    let path = region_dir(dir).join(format!("r.{}.{}.mca", cx >> 5, cz >> 5));
    let mut region = Region::from_stream(std::fs::File::open(path).unwrap()).unwrap();
    let data = region.read_chunk((cx & 31) as usize, (cz & 31) as usize).unwrap().unwrap();
    let root: Value = fastnbt::from_bytes(&data).unwrap();
    let Value::Compound(root) = root else { panic!("a chunk is a compound") };
    let Some(Value::List(list)) = root.get("block_entities") else { return Vec::new() };
    list.iter()
        .filter_map(|e| {
            let Value::Compound(e) = e else { return None };
            let int = |k: &str| match e.get(k) {
                Some(Value::Int(v)) => *v,
                _ => panic!("{k} of a block entity"),
            };
            let Some(Value::String(id)) = e.get("id") else { return None };
            Some((id.clone(), int("x"), int("y"), int("z")))
        })
        .collect()
}

/// Caves of a layer painted over the whole map, with cave biomes painted in
/// three of its tiles: the caves come out as air, their aquifers as water
/// and lava that never runs (no air beside or under them), the cave biomes
/// as the game's, each decorated as the game's own (moss and vines,
/// stalactites thickening toward their base, sculk with its sensors and
/// their block entities).
#[test]
fn cave_layers_are_exported() {
    use massif_core::caves::{CaveDef, CaveLayers};
    let mut world = generate(&GenParams { tiles_x: 2, tiles_z: 2, landform: Landform::Hills, seed: 5, ..GenParams::default() });
    world.meta.ores.on = false;
    let (min_y, max_y, sea) = (world.dims[0].min_y, world.dims[0].max_y, world.meta.sea_level);
    world.dims[0].caves = CaveLayers::new(vec![CaveDef::vanilla("Caves", 9, min_y, max_y, sea)]);
    let id = |w: &World, b: &str| w.registry.biome_by_id(b).unwrap().0;
    let (lush, drip, dark) = (id(&world, "minecraft:lush_caves"), id(&world, "minecraft:dripstone_caves"), id(&world, "minecraft:deep_dark"));
    let mut h = History::default();
    h.begin("caves", 0);
    {
        let mut e = h.edit(&mut world, 0);
        ops::fill_caves(&mut e, 1);
        ops::paint_cave_biome_box(&mut e, [-128, -20, -128], [0, 64, 0], lush);
        ops::paint_cave_biome_box(&mut e, [0, -30, -128], [128, 60, 0], drip);
        ops::paint_cave_biome_box(&mut e, [-128, -64, 0], [0, 10, 128], dark);
    }
    h.commit();
    for release in ["26.3", "1.19"] {
        caves_of_release(&mut world, release);
    }
}

/// The checks of [`cave_layers_are_exported`], for one release.
fn caves_of_release(world: &mut World, release: &str) {
    let min_y = world.dims[0].min_y;
    let dir = temp_dir(&format!("cave-layers-{release}"));
    let options = ExportOptions { target: Target::release(release).unwrap(), ..ExportOptions::default() };
    export(&world.snapshot(), &dir, &options, &Progress::default()).unwrap();
    let mut reader = Reader::new(&dir);
    let dim = &world.dims[0];
    // Blocks water flowing out would carry off or run into.
    let open = |b: &str| {
        b == "minecraft:air"
            || b == "minecraft:cave_air"
            || ["carpet", "grass", "azalea", "vines", "lichen", "vein", "dripleaf", "pointed_dripstone", "roots", "blossom"].iter().any(|k| b.contains(k))
    };
    let mut counts: HashMap<String, usize> = HashMap::new();
    let (mut air, mut fluid) = (0, 0);
    for (x0, z0) in [(-100, -100), (20, -100), (-100, 20), (20, 20)] {
        for z in (z0..z0 + 64).step_by(2) {
            for x in x0..x0 + 64 {
                let stack = TileStack::new(dim, TilePos::containing(x, z), true).unwrap();
                let mut spans = Vec::new();
                stack.spans(local_index(x, z), &mut spans);
                let top = spans.last().unwrap().y1;
                for y in min_y + 1..top - 1 {
                    let b = reader.block(x, y, z);
                    if b == "minecraft:air" || b == "minecraft:cave_air" {
                        air += 1;
                    }
                    if b == "minecraft:water" || b == "minecraft:lava" {
                        fluid += 1;
                        for (dx, dy, dz) in [(1, 0, 0), (-1, 0, 0), (0, 0, 1), (0, 0, -1), (0, -1, 0)] {
                            let n = reader.block(x + dx, y + dy, z + dz);
                            assert!(!open(&n), "{b} at ({x}, {y}, {z}) beside {n} ({dx}, {dy}, {dz})");
                        }
                    }
                    *counts.entry(b).or_insert(0) += 1;
                }
            }
        }
    }
    assert!(air > 20_000 && fluid > 500, "{air} air, {fluid} water and lava underground");
    let count = |k: &str| counts.get(k).copied().unwrap_or(0);
    for block in ["moss_block", "moss_carpet", "cave_vines", "dripstone_block", "pointed_dripstone", "sculk", "sculk_vein", "glow_lichen"] {
        assert!(count(&format!("minecraft:{block}")) > 0, "some {block}: {counts:?}");
    }
    // Stalactites thicken toward the ceiling, from tip to base.
    let mut checked = 0;
    for z in -128..0 {
        for x in (0..128).step_by(3) {
            for y in -30..60 {
                let s = reader.state(x, y, z);
                if !s.contains("pointed_dripstone") || !s.contains("vertical_direction=down") || !s.contains("thickness=tip") || s.contains("tip_merge") {
                    continue;
                }
                // Up from the tip: frustum, middles, base, then rock.
                let mut n = 1;
                while reader.state(x, y + n, z).contains("vertical_direction=down") {
                    n += 1;
                }
                let want = massif_core::caves::decorate::column(n, false);
                for k in 0..n {
                    let got = reader.state(x, y + n - 1 - k, z);
                    assert!(got.contains(&format!("thickness={}", want[k as usize].name())), "{got} at {k} of {n} over ({x}, {y}, {z})");
                }
                checked += 1;
            }
        }
    }
    assert!(checked > 0, "stalactites were checked");
    // The cave biomes, as the game names them.
    assert_eq!(reader.biome(-60, 30, -60), Biome::LushCaves);
    assert_eq!(reader.biome(60, 10, -60), Biome::DripstoneCaves);
    assert_eq!(reader.biome(-60, -40, 60), Biome::DeepDark);
    // Every sculk sensor, shrieker and catalyst has its block entity.
    let mut entities = 0;
    for cz in (0..128).step_by(16) {
        for cx in (-128..0).step_by(16) {
            for (id, x, y, z) in block_entities(&dir, cx, cz) {
                assert!(id.starts_with("minecraft:sculk"), "{id}");
                assert_eq!(reader.block(x, y, z), id, "the block of the entity at ({x}, {y}, {z})");
                entities += 1;
            }
        }
    }
    assert!(entities > 0, "sculk sensors, shriekers or catalysts");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A map painted with a pack someone shared exports the very same blocks
/// as one painted with the layers the pack was made of: cherry trees, a mix
/// of rock in beds and a preset of flowers, written to a .massifpack,
/// read back, installed into a new map and painted the same way.
#[test]
fn a_shared_pack_exports_as_the_original() {
    use massif_core::pack_file::Pack;
    use massif_core::packs::{MATERIAL_MIXES, PLANT_PRESETS};
    use massif_core::treepack::TreeKind;
    let params = GenParams {
        tiles_x: 4,
        tiles_z: 2,
        landform: Landform::Hills,
        seed: 11,
        ..GenParams::default()
    };
    let paint = |w: &mut World, trees: u16, beds: TerrainId, flowers: u16| {
        let mut h = History::default();
        h.begin("pack", 0);
        {
            let mut e = h.edit(w, 0);
            ops::paint_objects(&mut e, &hard(40.0), 128.0, -40.0, trees, 1);
            ops::paint_cover(&mut e, &hard(40.0), 200.0, -40.0, flowers, 2);
            ops::paint_terrain(&mut e, &hard(30.0), 330.0, -40.0, beds, 3);
        }
        h.commit();
    };
    let mut original = generate(&params);
    let trees = TreeKind::Cherry.install(&mut original.registry);
    let beds = MATERIAL_MIXES.iter().find(|m| m.name == "Grey cliff strata").unwrap().install(&mut original.registry);
    let flowers = PLANT_PRESETS.iter().find(|p| p.name == "Tulip field").unwrap().install(&mut original.registry);
    paint(&mut original, trees, beds, flowers);

    let content = Pack::gather(&original.registry, &[flowers], &[beds.0], &[trees]);
    let pack = Pack { name: "Shared".into(), author: "Tester".into(), description: String::new(), made_with: "0.6.0".into(), preview: None, content };
    let pack = Pack::from_bytes(&pack.to_bytes()).unwrap();
    let mut shared = generate(&params);
    let trees = pack.install_layer(0, &mut shared.registry);
    let beds = pack.install_terrain(0, &mut shared.registry);
    let flowers = pack.install_cover(0, &mut shared.registry);
    paint(&mut shared, trees, beds, flowers);

    let options = ExportOptions {
        target: Target::release("1.21.11").unwrap(),
        ..ExportOptions::default()
    };
    let (a, b) = (temp_dir("pack-original"), temp_dir("pack-shared"));
    export(&original.snapshot(), &a, &options, &Progress::default()).unwrap();
    export(&shared.snapshot(), &b, &options, &Progress::default()).unwrap();
    let regions = |dir: &Path| {
        let mut files: Vec<PathBuf> = std::fs::read_dir(dir.join("region")).unwrap().map(|e| e.unwrap().path()).collect();
        files.sort();
        files
    };
    let (ra, rb) = (regions(&a), regions(&b));
    assert!(!ra.is_empty());
    assert_eq!(ra.iter().map(|p| p.file_name()).collect::<Vec<_>>(), rb.iter().map(|p| p.file_name()).collect::<Vec<_>>());
    for (x, y) in ra.iter().zip(&rb) {
        assert!(region_bytes(x) == region_bytes(y), "{} differs", x.display());
    }
    // And the pack's things are in it: cherry logs where the trees stand.
    let mut r = Reader::new(&b);
    let dim = &shared.dims[0];
    let mat = Materializer::new(&shared.registry, shared.meta.seed, dim.min_y);
    let mut placements = Vec::new();
    for pos in [TilePos::new(0, -1), TilePos::new(1, -1)] {
        let stack = TileStack::new(dim, pos, true).unwrap();
        placements.extend(massif_core::objects::tile_placements(&shared.registry, &mat, shared.meta.seed as u64, false, &stack, pos));
    }
    let logs = placements
        .iter()
        .filter(|p| {
            let def = &shared.registry.objects[p.object as usize];
            let [ax, _, az] = def.anchor.map(|v| v as i32);
            let (x, y, z) = p.world(def, ax, 0, az);
            r.state(x, y, z).starts_with("minecraft:cherry_log")
        })
        .count();
    assert!(logs >= 3, "{logs} of {} trees", placements.len());
    std::fs::remove_dir_all(&a).unwrap();
    std::fs::remove_dir_all(&b).unwrap();
}

/// Save points are not exported: the map with points of earlier states of
/// it, one of them restored and undone, exports the same bytes as without.
#[test]
fn save_points_leave_the_export_unchanged() {
    use massif_core::versions::SavePoint;
    let mut world = build_world();
    let plain = temp_dir("points-plain");
    export(&world.snapshot(), &plain, &ExportOptions::default(), &Progress::default()).unwrap();

    let mut with = world.clone();
    let mut h = History::default();
    let point = SavePoint::new(&mut with, "before", 1);
    with.points.push(point);
    h.begin("raise", 0);
    ops::raise(&mut h.edit(&mut with, 0), &hard(20.0), 0.0, 0.0, 9.0, Surface::Top);
    h.commit();
    let point = SavePoint::new(&mut with, "after", 2);
    with.points.push(point);
    h.undo(&mut with);
    let then = with.points[1].world.clone();
    h.restore_point(&mut with, &then, "Restore");
    h.undo(&mut with);
    assert_eq!(with.points.len(), 2);
    let dir = temp_dir("points-with");
    export(&with.snapshot(), &dir, &ExportOptions::default(), &Progress::default()).unwrap();
    let mut regions = 0;
    for entry in std::fs::read_dir(plain.join("region")).unwrap() {
        let name = entry.unwrap().file_name();
        assert!(region_bytes(&plain.join("region").join(&name)) == region_bytes(&dir.join("region").join(&name)), "{name:?} differs");
        regions += 1;
    }
    assert!(regions > 0);
    assert_eq!(std::fs::read_dir(dir.join("region")).unwrap().count(), regions);
    std::fs::remove_dir_all(&dir).unwrap();
    std::fs::remove_dir_all(&plain).unwrap();
}

/// A map of things later versions added or renamed: ground of mud (1.19),
/// tuff bricks (1.21), pale moss (1.21.4) and sulfur (26.2); plants under
/// grass's old name, pink petals (1.20), leaf litter (1.21.5) and golden
/// dandelions (26.1); posts of chain (renamed iron chain in 1.21.9), cherry
/// planks and poplar logs (26.3); cherry groves and pale gardens.
fn newer_world() -> World {
    let mut w = generate(&GenParams {
        tiles_x: 2,
        tiles_z: 2,
        landform: Landform::Hills,
        seed: 7,
        ..GenParams::default()
    });
    w.meta.ores.on = false;
    let reg = &mut w.registry;
    let ground: Vec<_> = ["minecraft:mud", "minecraft:tuff_bricks", "minecraft:pale_moss_block", "minecraft:sulfur"].iter().map(|b| (reg.intern_block(b, [90; 3]), 1)).collect();
    let mut terrain = reg.terrains[reg.terrain_by_name("Grass").unwrap().index()].clone();
    terrain.name = "Newer ground".into();
    terrain.strata = vec![massif_core::registry::Stratum { blocks: ground, depth: (3, 3), mix: Default::default() }];
    terrain.submerged_top = None;
    reg.terrains.push(terrain);
    let terrain = TerrainId((reg.terrains.len() - 1) as _);
    let mut plants = CoverDef::new(
        "Newer plants",
        [0; 3],
        &[("minecraft:grass", 1), ("minecraft:pink_petals[facing=north,flower_amount=2]", 1), ("minecraft:leaf_litter[facing=east,segment_amount=1]", 1), ("minecraft:golden_dandelion", 1)],
        1.0,
    );
    plants.soil_only = false;
    let plants = reg.add_cover(plants);
    let k = reg.objects.len() as u32;
    let palette = ["minecraft:air", "minecraft:chain[axis=y,waterlogged=false]", "minecraft:cherry_planks", "minecraft:poplar_log[axis=y]"].map(str::to_owned).to_vec();
    reg.objects.push(ObjectDef::new("Posts", [1, 3, 1], palette, vec![2, 1, 3]));
    let mut layer = ObjectLayerDef::new("Posts", &[k], reg);
    layer.spacing = 6;
    layer.density = 1.0;
    layer.soil_only = false;
    let posts = reg.add_object_layer(layer);
    let (cherry, pale) = (reg.biome_by_id("minecraft:cherry_grove").unwrap(), reg.biome_by_id("minecraft:pale_garden").unwrap());
    let mut h = History::default();
    h.begin("newer", 0);
    {
        let mut e = h.edit(&mut w, 0);
        ops::set_height(&mut e, &hard(200.0), 0.0, 0.0, 90.0, Surface::Top);
        ops::paint_terrain(&mut e, &hard(200.0), 0.0, 0.0, terrain, 1);
        ops::paint_cover(&mut e, &hard(200.0), 0.0, 0.0, plants, 2);
        ops::paint_objects(&mut e, &hard(40.0), 0.0, 0.0, posts, 3);
        ops::paint_biome(&mut e, &hard(40.0), -64.0, -64.0, cherry, 4);
        ops::paint_biome(&mut e, &hard(40.0), 64.0, 64.0, pale, 5);
    }
    h.commit();
    w
}

/// Every chunk's NBT as fastnbt reads it, every region read whole.
fn chunk_values(dir: &Path) -> Vec<HashMap<String, fastnbt::Value>> {
    let mut chunks = Vec::new();
    for entry in std::fs::read_dir(region_dir(dir)).unwrap() {
        let mut region = Region::from_stream(std::fs::File::open(entry.unwrap().path()).unwrap()).unwrap();
        for c in region.iter() {
            let c = c.unwrap();
            // An independent reader takes it as a chunk of today's shape.
            assert!(matches!(JavaChunk::from_bytes(&as_fastanvil_reads(&c.data)).unwrap(), JavaChunk::Post18(_)));
            let fastnbt::Value::Compound(root) = fastnbt::from_bytes(&c.data).unwrap() else { panic!("a chunk is a compound") };
            chunks.push(root);
        }
    }
    chunks
}

/// From 1.18.2 to 26.3, each version gets chunks as it writes them itself:
/// its own data version and status, the keys it reads, and only blocks and
/// biomes it has, under the names it gives them, so the game loads them
/// without upgrading anything.
#[test]
fn chunks_are_each_versions_own() {
    let mut world = newer_world();
    let snapshot = world.snapshot();
    let versions = ["1.18.2", "1.19.2", "1.19.4", "1.20.1", "1.20.4", "1.20.6", "1.21.1", "1.21.4", "1.21.5", "1.21.8", "1.21.11", "26.1.2", "26.2", "26.3"];
    for name in versions {
        let target = Target::release(name).unwrap();
        let dir = temp_dir(&format!("native-{name}"));
        let options = ExportOptions { target: target.clone(), ..ExportOptions::default() };
        export(&snapshot, &dir, &options, &Progress::default()).unwrap();
        let chunks = chunk_values(&dir);
        assert_eq!(chunks.len(), 256, "{name}");
        let mut blocks: HashMap<String, String> = HashMap::new();
        let mut biomes = std::collections::BTreeSet::new();
        for chunk in &chunks {
            let mut keys: Vec<&str> = chunk.keys().map(String::as_str).collect();
            keys.sort();
            assert_eq!(
                keys,
                ["DataVersion", "Heightmaps", "InhabitedTime", "LastUpdate", "Status", "block_entities", "block_ticks", "fluid_ticks", "isLightOn", "sections", "structures", "xPos", "yPos", "zPos"],
                "{name}"
            );
            assert_eq!(chunk["DataVersion"], fastnbt::Value::Int(target.data_version), "{name}");
            assert_eq!(chunk["Status"], fastnbt::Value::String(target.full_status().into()), "{name}");
            let fastnbt::Value::List(sections) = &chunk["sections"] else { panic!("{name}: sections") };
            for section in sections {
                let fastnbt::Value::Compound(section) = section else { panic!() };
                let (fastnbt::Value::Compound(states), fastnbt::Value::Compound(biome)) = (&section["block_states"], &section["biomes"]) else { panic!() };
                let fastnbt::Value::List(palette) = &states["palette"] else { panic!() };
                for entry in palette {
                    let fastnbt::Value::Compound(entry) = entry else { panic!() };
                    let (name_key, properties_key) = target.state_keys();
                    assert!(!entry.keys().any(|k| k != name_key && k != properties_key), "{name}: {entry:?}");
                    let fastnbt::Value::String(id) = &entry[name_key] else { panic!() };
                    let props = match entry.get(properties_key) {
                        Some(fastnbt::Value::Compound(p)) => {
                            let mut p: Vec<String> = p.iter().map(|(k, v)| format!("{k}={}", match v { fastnbt::Value::String(s) => s.as_str(), _ => panic!() })).collect();
                            p.sort();
                            p.join(",")
                        }
                        _ => String::new(),
                    };
                    blocks.insert(id.clone(), props);
                }
                let fastnbt::Value::List(palette) = &biome["palette"] else { panic!() };
                for id in palette {
                    let fastnbt::Value::String(id) = id else { panic!() };
                    biomes.insert(id.clone());
                }
            }
        }
        // Nothing the version lacks.
        for id in blocks.keys() {
            let short = id.strip_prefix("minecraft:").unwrap_or_else(|| panic!("{name}: {id}"));
            assert!(target.has_block(short), "{name} has no {id}");
        }
        for id in &biomes {
            assert_eq!(target.biome(id), id, "{name} has no {id}");
        }
        // Each thing as the version knows it.
        let has = |id: &str| blocks.contains_key(&format!("minecraft:{id}"));
        let at_least = |since: &str| target.data_version >= Target::release(since).unwrap().data_version;
        assert_eq!(has("mud"), at_least("1.19"), "{name}");
        assert_eq!(has("coarse_dirt"), !at_least("1.19"), "{name}: mud before 1.19");
        assert_eq!(has("tuff_bricks"), at_least("1.21"), "{name}");
        assert_eq!(has("pale_moss_block"), at_least("1.21.4"), "{name}");
        assert_eq!(has("moss_block"), !at_least("1.21.4"), "{name}: pale moss before 1.21.4");
        assert_eq!(has("sulfur"), at_least("26.2"), "{name}");
        assert!(has("stone"), "{name}");
        assert_eq!(has("short_grass"), at_least("1.20.3"), "{name}");
        assert_eq!(has("grass"), !at_least("1.20.3"), "{name}");
        assert_eq!(has("pink_petals"), at_least("1.20"), "{name}");
        assert_eq!(has("leaf_litter"), at_least("1.21.5"), "{name}");
        assert_eq!(has("golden_dandelion"), at_least("26.1"), "{name}");
        assert_eq!(has("dandelion"), !at_least("26.1"), "{name}");
        let chain = if at_least("1.21.9") { "iron_chain" } else { "chain" };
        assert_eq!(blocks.get(&format!("minecraft:{chain}")).map(String::as_str), Some("axis=y,waterlogged=false"), "{name}: {chain}");
        assert_eq!(has("cherry_planks"), at_least("1.20"), "{name}");
        assert_eq!(has("birch_planks"), !at_least("1.20"), "{name}: cherry before 1.20");
        assert_eq!(has("poplar_log"), at_least("26.3"), "{name}");
        if !at_least("26.3") {
            assert_eq!(blocks.get("minecraft:birch_log").map(String::as_str), Some("axis=y"), "{name}: poplar before 26.3");
        }
        assert_eq!(biomes.contains("minecraft:cherry_grove"), at_least("1.20"), "{name}");
        assert_eq!(biomes.contains("minecraft:meadow"), !at_least("1.20"), "{name}");
        assert_eq!(biomes.contains("minecraft:pale_garden"), at_least("1.21.4"), "{name}");
        assert_eq!(biomes.contains("minecraft:dark_forest"), !at_least("1.21.4"), "{name}");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

/// The biome ids written in the palettes of a chunk's sections.
fn biome_ids(dir: &Path, x: i32, z: i32) -> std::collections::BTreeSet<String> {
    use fastnbt::Value;
    let (cx, cz) = (x >> 4, z >> 4);
    let file = std::fs::File::open(region_dir(dir).join(format!("r.{}.{}.mca", cx >> 5, cz >> 5))).unwrap();
    let data = Region::from_stream(file).unwrap().read_chunk((cx & 31) as usize, (cz & 31) as usize).unwrap().unwrap();
    let root: Value = fastnbt::from_bytes(&data).unwrap();
    let Value::Compound(chunk) = root else { panic!("a chunk is a compound") };
    let Some(Value::List(sections)) = chunk.get("sections") else { panic!("no sections") };
    let mut out = std::collections::BTreeSet::new();
    for section in sections {
        let Value::Compound(section) = section else { continue };
        let Some(Value::Compound(biomes)) = section.get("biomes") else { continue };
        let Some(Value::List(palette)) = biomes.get("palette") else { continue };
        out.extend(palette.iter().filter_map(|v| if let Value::String(s) = v { Some(s.clone()) } else { None }));
    }
    out
}

/// A mod's biomes, and a biome typed by hand, go out by their ids into the
/// chunks' biome palettes, as the game reads them with the mod installed:
/// painted, and from a terrain whose biome its mod's profile names, where
/// the biome is left on automatic.
#[test]
fn modded_biomes_are_exported_by_their_ids() {
    let mut world = build_world();
    let reg = &mut world.registry;
    let bayou = reg.intern_biome(massif_core::registry::BiomeDef { group: "Regions Unexplored".into(), grass: Some([90, 110, 60]), ..massif_core::registry::BiomeDef::of_id("regions_unexplored:bayou") });
    let typed = reg.intern_biome(massif_core::registry::BiomeDef::of_id("mypack:misty_glade"));
    assert_eq!(reg.intern_biome(massif_core::registry::BiomeDef::of_id("mypack:misty_glade")), typed, "added once");
    // A terrain calling for a mod's biome, painted on the plateau.
    let grass = reg.terrain_by_name("Grass").unwrap();
    let mut fen = reg.terrain(grass).clone();
    fen.name = "Fen".into();
    fen.biome_hint = Some(reg.intern_biome(massif_core::registry::BiomeDef::of_id("regions_unexplored:fen")));
    reg.terrains.push(fen);
    let fen = TerrainId((reg.terrains.len() - 1) as u16);
    let mut h = History::default();
    h.begin("biomes", 0);
    {
        let mut e = h.edit(&mut world, 0);
        ops::paint_biome(&mut e, &hard(10.0), 100.0, 100.0, bayou, 1);
        ops::paint_biome(&mut e, &hard(10.0), -100.0, 100.0, typed, 2);
        ops::paint_terrain(&mut e, &hard(6.0), -40.0, -40.0, fen, 3);
    }
    h.commit();
    let dir = temp_dir("modded-biomes");
    export(&world.snapshot(), &dir, &ExportOptions::default(), &Progress::default()).unwrap();
    assert!(biome_ids(&dir, 100, 100).contains("regions_unexplored:bayou"), "{:?}", biome_ids(&dir, 100, 100));
    assert!(biome_ids(&dir, -100, 100).contains("mypack:misty_glade"), "{:?}", biome_ids(&dir, -100, 100));
    assert!(biome_ids(&dir, -40, -40).contains("regions_unexplored:fen"), "{:?}", biome_ids(&dir, -40, -40));
    assert!(!biome_ids(&dir, 0, 0).iter().any(|b| !b.starts_with("minecraft:")), "the rest of the map keeps the game's");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The palettes of an export's chunks: each state as `name[k=v,…]`, its
/// properties sorted (fastanvil leaves some out).
fn palette_set(dir: &Path) -> std::collections::BTreeSet<String> {
    let mut states = std::collections::BTreeSet::new();
    for chunk in chunk_values(dir) {
        let Some(fastnbt::Value::List(sections)) = chunk.get("sections") else { continue };
        for section in sections {
            let fastnbt::Value::Compound(section) = section else { continue };
            let Some(fastnbt::Value::Compound(bs)) = section.get("block_states") else { continue };
            let Some(fastnbt::Value::List(palette)) = bs.get("palette") else { continue };
            for entry in palette {
                let fastnbt::Value::Compound(entry) = entry else { continue };
                let Some(fastnbt::Value::String(name)) = entry.get("Name") else { continue };
                let mut props: Vec<String> = match entry.get("Properties") {
                    Some(fastnbt::Value::Compound(p)) => p.iter().map(|(k, v)| format!("{k}={}", match v { fastnbt::Value::String(s) => s.as_str(), _ => "?" })).collect(),
                    _ => Vec::new(),
                };
                props.sort();
                states.insert(format!("{name}[{}]", props.join(",")));
            }
        }
    }
    states
}

/// Smooth terrain: the top of the land in partial blocks of the block at
/// the surface, by its precise height and its steps — slabs and stairs of
/// the game's stone, a mod's layers for the game's grass, a mod's rock's
/// whole range — waterlogged in water, and nothing for a block without
/// them; a slab chosen by hand with the brush, whatever the block.
#[test]
fn smooth_terrain_follows_the_painted_terrain() {
    use massif_core::registry::{Mix, Stratum, TerrainDef, TerrainId};
    use massif_core::shapes;
    let mut world = generate(&GenParams { tiles_x: 2, tiles_z: 2, landform: Landform::Hills, seed: 3, ..GenParams::default() });
    world.meta.ores.on = false;
    world.meta.smooth.on = true;
    let stone = world.registry.terrain_by_name("Stone").unwrap();
    let grass = world.registry.terrain_by_name("Grass").unwrap();
    let glow = {
        let reg = &mut world.registry;
        let b = reg.intern_block("minecraft:glowstone", [200, 180, 90]);
        reg.terrains.push(TerrainDef { name: "Glow".into(), group: "Test".into(), color: [200, 180, 90], strata: vec![Stratum { blocks: vec![(b, 1)], depth: (3, 5), mix: Mix::Grain }], submerged_top: None, biome_hint: None });
        TerrainId((reg.terrains.len() - 1) as u16)
    };
    let rock = {
        let reg = &mut world.registry;
        let b = reg.intern_block("conquest:gray_limestone", [128, 128, 128]);
        reg.terrains.push(TerrainDef { name: "Gray limestone".into(), group: "Conquest Reforged".into(), color: [128, 128, 128], strata: vec![Stratum { blocks: vec![(b, 1)], depth: (3, 5), mix: Mix::Grain }], submerged_top: None, biome_hint: None });
        TerrainId((reg.terrains.len() - 1) as u16)
    };
    let positions: Vec<TilePos> = world.dims[0].ground().positions().collect();
    for pos in positions {
        let (ox, oz) = pos.origin();
        let tile = world.dims[0].ground_mut().tile_mut(pos).unwrap();
        for i in 0..massif_core::TILE_AREA {
            let (x, z) = (ox + (i % 128) as i32, oz + (i / 128) as i32);
            // A step up east of x = 0, a notch north of (-1, -5); a pool
            // west of x = -30 level with the land; west of x = -60, a
            // slope whose precise height is 63.6 (five eighths over the
            // top block's bottom at 63).
            let high = x >= 0 || (x, z) == (-1, -6);
            let pool = (-60..-30).contains(&x);
            let h = if high { 65.0 } else if pool { 63.0 } else if x < -60 { 63.6 } else { 64.0 };
            tile.top.set(i, h);
            tile.fluid.set(i, if pool { 64 } else { massif_core::NO_FLUID });
            let t = match z {
                ..0 => stone,
                0..20 => rock,
                20..40 => grass,
                _ => glow,
            };
            tile.terrain.set(i, t.0);
            tile.cover.set(i, 0);
            tile.objects.set(i, 0);
        }
    }
    let props = |p: &str| p.split(',').map(String::from).collect::<Vec<_>>();
    let mods: std::collections::HashMap<String, Vec<String>> = [
        ("conquest:gray_limestone", ""),
        ("conquest:gray_limestone_slab", "layers,type,waterlogged"),
        ("conquest:gray_limestone_stairs", "facing,half,shape,waterlogged"),
        ("conquest:gray_limestone_vertical_slab", "extension_toggle,facing,layer,waterlogged"),
        ("conquest:gray_limestone_corner_slab", "facing,type,waterlogged"),
        ("conquest:grass_block_layer", "layers"),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), if v.is_empty() { Vec::new() } else { props(v) }))
    .collect();
    let options = ExportOptions { target: Target::release("1.20.1").unwrap(), mod_blocks: std::sync::Arc::new(mods), ..ExportOptions::default() };
    let dir = temp_dir("smooth");
    export(&world.snapshot(), &dir, &options, &Progress::default()).unwrap();
    let mut r = Reader::new(&dir);
    let has = |s: &str, parts: &[&str]| parts.iter().all(|p| s.contains(p));
    // Stone at the foot of the step: a stair facing it.
    let s = r.state(-1, 64, -10);
    assert!(has(&s, &["minecraft:stone_stairs", "facing=east", "half=bottom", "shape=straight"]), "{s}");
    // In the inner corner, steps up north and east: an inner stair.
    let s = r.state(-1, 64, -5);
    assert!(has(&s, &["minecraft:stone_stairs", "facing=north", "shape=inner_right"]), "{s}");
    // On top of the step and away from it: nothing.
    assert_eq!(r.block(0, 65, -10), "minecraft:air");
    assert_eq!(r.block(-5, 64, -10), "minecraft:air");
    // Five eighths of stone: a slab in place of the top block.
    assert_eq!(r.block(-70, 63, -10), "minecraft:stone_slab");
    assert_eq!(r.block(-70, 62, -10), "minecraft:stone");
    // At the pool's edge, under water: a stair, waterlogged (see below).
    assert_eq!(r.block(-31, 63, -10), "minecraft:stone_stairs");
    // At its west edge the land only five eighths higher: no stair there.
    assert_eq!(r.block(-60, 63, -10), "minecraft:water", "no stair against land five eighths higher");
    // The game's grass, with the mod's layers: five layers in its place.
    let s = r.state(-70, 63, 25);
    assert!(has(&s, &["conquest:grass_block_layer", "layers=5"]), "{s}");
    assert_ne!(r.block(-1, 64, 25), "conquest:grass_block_layer", "no half block of layers at the step's foot: the land's own height");
    // The mod's rock: its slab by eighths, its stairs.
    let s = r.state(-70, 63, 5);
    assert!(has(&s, &["conquest:gray_limestone_slab", "layers=5", "type=bottom"]), "{s}");
    assert_eq!(r.block(-1, 64, 5), "conquest:gray_limestone_stairs");
    // Glowstone has none: whole blocks.
    assert_eq!(r.block(-70, 63, 50), "minecraft:glowstone");
    assert_eq!(r.block(-1, 64, 50), "minecraft:air");
    let states = palette_set(&dir);
    for want in ["minecraft:stone_stairs[facing=east,half=bottom,shape=straight,waterlogged=true]", "minecraft:stone_slab[type=bottom,waterlogged=false]", "conquest:grass_block_layer[layers=5]"] {
        assert!(states.contains(want), "{want} in {:?}", states.iter().filter(|s| s.contains("slab") || s.contains("stairs") || s.contains("layer")).collect::<Vec<_>>());
    }
    std::fs::remove_dir_all(&dir).unwrap();

    // The map's switch off: nothing; the brush on here and a slab chosen
    // by hand: that slab at the step, whatever the block.
    world.meta.smooth.on = false;
    let oak = world.registry.intern_block("minecraft:oak_slab", [160, 130, 80]);
    let mut h = History::default();
    h.begin("oak", 0);
    ops::paint_slabs(&mut h.edit(&mut world, 0), &hard(30.0), 0.0, 25.0, shapes::value(Some(oak), false), 1);
    h.commit();
    let dir = temp_dir("smooth-oak");
    export(&world.snapshot(), &dir, &options, &Progress::default()).unwrap();
    let mut r = Reader::new(&dir);
    assert_eq!(r.block(-1, 64, 25), "minecraft:oak_stairs", "the chosen slab's stairs at the step");
    assert_eq!(r.block(-1, 64, -10), "minecraft:air", "elsewhere, the map is not smoothed");
    assert_eq!(r.block(-70, 63, -10), "minecraft:stone");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A mod's rock smoothed with every piece (its slab by eighths, stairs,
/// vertical slabs, corners), on ramps of half a block, a block and three
/// blocks a column and a diagonal one: a step's piece only where it
/// carries the surface on, never standing more than half a block over the
/// land around it, and no vertical slab at a cliff's foot (Conquest's
/// stood as thin plates over a mountain's slopes, and its steps as a
/// checker). A vertical slab, of a rock without stairs, lies against the
/// step: Conquest's faces away from the half it fills, half a block thick.
#[test]
fn smooth_rock_pieces_carry_the_slope_on() {
    use massif_core::registry::{Mix, Stratum, TerrainDef, TerrainId};
    let mut world = generate(&GenParams { tiles_x: 1, tiles_z: 1, landform: Landform::Hills, seed: 3, ..GenParams::default() });
    world.meta.ores.on = false;
    world.meta.smooth.on = true;
    let mut rock = |name: &str| {
        let reg = &mut world.registry;
        let b = reg.intern_block(name, [128, 128, 128]);
        reg.terrains.push(TerrainDef { name: name.into(), group: "Conquest Reforged".into(), color: [128, 128, 128], strata: vec![Stratum { blocks: vec![(b, 1)], depth: (3, 5), mix: Mix::Grain }], submerged_top: None, biome_hint: None });
        TerrainId((reg.terrains.len() - 1) as u16)
    };
    let (limestone, chalk) = (rock("conquest:gray_limestone"), rock("conquest:white_chalk"));
    let pos = world.dims[0].ground().positions().next().unwrap();
    let (ox, oz) = pos.origin();
    // Bands of 25 rows: ramps up and down x (a triangle wave) of 0.5, 1
    // and 3 blocks a column, a diagonal one of half a block a column each
    // way, and the chalk (no stairs) on the ramp of a block.
    let tri = |v: i32, p: i32| {
        let m = v.rem_euclid(2 * p);
        m.min(2 * p - m) as f32
    };
    let height = |x: i32, z: i32| -> f32 {
        let (x, z) = (x - ox, z - oz);
        match z / 25 {
            0 => 60.0 + 0.5 * tri(x, 40),
            1 | 4 => 60.0 + tri(x, 24),
            2 => 60.0 + 3.0 * tri(x, 8),
            _ => 60.0 + 0.5 * tri(x + z, 40),
        }
    };
    let tile = world.dims[0].ground_mut().tile_mut(pos).unwrap();
    for i in 0..massif_core::TILE_AREA {
        let (x, z) = (ox + (i % 128) as i32, oz + (i / 128) as i32);
        tile.top.set(i, height(x, z));
        tile.fluid.set(i, massif_core::NO_FLUID);
        tile.terrain.set(i, if (z - oz) / 25 == 4 { chalk.0 } else { limestone.0 });
        tile.cover.set(i, 0);
        tile.objects.set(i, 0);
    }
    let props = |p: &str| p.split(',').map(String::from).collect::<Vec<_>>();
    let mods: HashMap<String, Vec<String>> = [
        ("conquest:gray_limestone", ""),
        ("conquest:gray_limestone_slab", "layers,type,waterlogged"),
        ("conquest:gray_limestone_stairs", "facing,half,shape,waterlogged"),
        ("conquest:gray_limestone_vertical_slab", "extension_toggle,facing,layer,waterlogged"),
        ("conquest:gray_limestone_corner_slab", "facing,type,waterlogged"),
        ("conquest:white_chalk", ""),
        ("conquest:white_chalk_slab", "layers,type,waterlogged"),
        ("conquest:white_chalk_vertical_slab", "extension_toggle,facing,layer,waterlogged"),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), if v.is_empty() { Vec::new() } else { props(v) }))
    .collect();
    let options = ExportOptions { target: Target::release("1.20.1").unwrap(), mod_blocks: std::sync::Arc::new(mods), ..ExportOptions::default() };
    let dir = temp_dir("smooth-rock-ramps");
    export(&world.snapshot(), &dir, &options, &Progress::default()).unwrap();
    let mut r = Reader::new(&dir);
    // Each column's top: its piece, the height of the ground it stands on
    // (a step's piece on a whole block) and the height of its top.
    #[derive(Debug, Clone, PartialEq)]
    enum Top {
        Whole,
        Slab,
        Step(String),
    }
    let mut tops: HashMap<(i32, i32), (Top, f32, f32, String)> = HashMap::new();
    for z in oz..oz + 128 {
        for x in ox..ox + 128 {
            let y = (40..120).rev().find(|&y| r.block(x, y, z) != "minecraft:air").unwrap();
            let s = r.state(x, y, z);
            let layers = s.split(['|', ',', '[', ']']).find_map(|p| p.strip_prefix("layers=")).map(|n| n.parse::<f32>().unwrap());
            let facing = s.split(['|', ',', '[', ']']).find_map(|p| p.strip_prefix("facing=")).unwrap_or("").to_owned();
            let top = if s.contains("_vertical_slab") || s.contains("_stairs") {
                (Top::Step(facing), y as f32, y as f32 + 1.0)
            } else if s.contains("_corner_slab") {
                (Top::Step(facing), y as f32, y as f32 + 0.5)
            } else if s.contains("_slab") {
                let n = layers.unwrap_or(4.0) / 8.0;
                (Top::Slab, y as f32 + n, y as f32 + n)
            } else {
                (Top::Whole, y as f32 + 1.0, y as f32 + 1.0)
            };
            tops.insert((x, z), (top.0, top.1, top.2, s));
        }
    }
    let step = |dir: &str| match dir {
        "north" => (0, -1),
        "south" => (0, 1),
        "east" => (1, 0),
        _ => (-1, 0),
    };
    let mut count: HashMap<(i32, &str), usize> = HashMap::new();
    for z in oz + 1..oz + 127 {
        let band = (z - oz) / 25;
        if (z - oz) % 25 == 0 || (z - oz) % 25 == 24 {
            continue;
        }
        for x in ox + 1..ox + 127 {
            let (top, _, high, s) = &tops[&(x, z)];
            let Top::Step(facing) = top else { continue };
            let around: Vec<f32> = [(0, -1), (1, 0), (0, 1), (-1, 0)].iter().map(|(dx, dz)| tops[&(x + dx, z + dz)].1).collect();
            let highest = around.iter().copied().fold(f32::MIN, f32::max);
            let kind = if s.contains("_vertical_slab") { "vertical slab" } else if s.contains("_stairs") { "stairs" } else { "corner" };
            *count.entry((band, kind)).or_default() += 1;
            assert!(*high <= highest + 0.5 + 1e-3, "a {kind} at ({x}, {z}) stands {} over the land around it {around:?}: {s}", high - highest);
            assert!(around.iter().all(|&a| a < high + 1.0 - 1e-3), "a {kind} at ({x}, {z}) at a cliff's foot {around:?}: {s}");
            // The land it leans on a block higher, to the eighth.
            let land = if kind == "vertical slab" {
                assert!(s.contains("layer=3"), "half a block thick: {s}");
                let (dx, dz) = step(facing);
                (-dx, -dz)
            } else if kind == "stairs" {
                step(facing)
            } else {
                continue;
            };
            let beside = tops[&(x + land.0, z + land.1)].1;
            assert!((beside - high).abs() <= 0.125 + 1e-3, "a {kind} at ({x}, {z}) against land at {beside}, its top at {high}: {s}");
        }
    }
    eprintln!("pieces by band (0.5, 1, 3, diagonal, chalk): {count:?}");
    assert!(count.get(&(1, "stairs")).copied().unwrap_or(0) > 100, "a staircase on the ramp of a block: {count:?}");
    assert!(count.get(&(4, "vertical slab")).copied().unwrap_or(0) > 100, "the chalk's vertical slabs against its steps: {count:?}");
    for band in [0, 2] {
        assert!(["stairs", "vertical slab", "corner"].iter().all(|k| !count.contains_key(&(band, *k))), "no step's piece on band {band}: {count:?}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The NBT of the chunk holding column `(x, z)`, from the region files in
/// `dir` (`region` or `entities`).
fn raw_chunk(dir: &Path, kind: &str, x: i32, z: i32) -> Option<fastnbt::Value> {
    let (cx, cz) = (x >> 4, z >> 4);
    let folder = if kind == "region" { region_dir(dir) } else { region_dir(dir).with_file_name(kind) };
    let file = std::fs::File::open(folder.join(format!("r.{}.{}.mca", cx >> 5, cz >> 5))).ok()?;
    let mut region = Region::from_stream(file).ok()?;
    let data = region.read_chunk((cx & 31) as usize, (cz & 31) as usize).ok()??;
    fastnbt::from_bytes(&data).ok()
}

fn list<'a>(v: &'a fastnbt::Value, path: &[&str]) -> &'a [fastnbt::Value] {
    let mut v = v;
    for k in path {
        let fastnbt::Value::Compound(c) = v else { return &[] };
        match c.get(*k) {
            Some(x) => v = x,
            None => return &[],
        }
    }
    match v {
        fastnbt::Value::List(l) => l,
        _ => &[],
    }
}

#[test]
fn structures_are_written_with_their_chests_and_villagers() {
    use massif_structures::build::{Builder, loot};
    use massif_structures::ground::Flat;
    let mut w = generate(&GenParams { tiles_x: 2, tiles_z: 2, landform: Landform::Hills, seed: 3, ..GenParams::default() });
    // A hall carved in the rock at y 30 to 33, a loot chest in it, a
    // villager on its floor, a stair in a lake on the surface.
    let ground = Flat { height: 200, water: None };
    let mut b = Builder::new(&ground, 5);
    for y in 30..34 {
        for z in -40..-30 {
            for x in 10..30 {
                b.set([x, y, z], "minecraft:cave_air", None);
            }
        }
    }
    let mut rng = massif_structures::rng::Rng::new(1);
    b.set([12, 30, -35], "minecraft:chest[facing=north,type=single,waterlogged=false]", Some(loot("minecraft:chest", "minecraft:chests/ancient_city", &mut rng)));
    let mut villager = massif_structures::nbt::Compound::new();
    villager.insert("id".into(), fastnbt::Value::String("minecraft:villager".into()));
    b.add_entity([14.5, 30.0, -34.5], villager);
    let mut s = b.finish(1, "Hall", "minecraft:ancient_city", true, 4671);
    s.biome = Some("minecraft:deep_dark".into());
    if w.registry.biome_by_id("minecraft:deep_dark").is_none() {
        w.registry.biomes.push(massif_core::registry::BiomeDef { id: "minecraft:deep_dark".into(), ..w.registry.biomes[0].clone() });
    }
    let mut h = History::default();
    h.begin("structure", 0);
    h.edit(&mut w, 0).structures_mut().push(std::sync::Arc::new(s));
    h.commit();
    let snapshot = w.snapshot();

    let dir = temp_dir("structures");
    export(&snapshot, &dir, &ExportOptions { target: Target::release("1.21.11").unwrap(), ..ExportOptions::default() }, &Progress::default()).unwrap();
    let mut r = Reader::new(&dir);
    assert_eq!(r.block(20, 31, -35), "minecraft:air", "the hall is carved");
    assert_ne!(r.block(20, 29, -35), "minecraft:air", "its floor is the rock");
    assert_eq!(r.block(12, 30, -35), "minecraft:chest");
    let chunk = raw_chunk(&dir, "region", 12, -35).unwrap();
    let bes = list(&chunk, &["block_entities"]);
    assert_eq!(bes.len(), 1);
    let fastnbt::Value::Compound(be) = &bes[0] else { panic!() };
    assert_eq!(be.get("LootTable"), Some(&fastnbt::Value::String("minecraft:chests/ancient_city".into())));
    assert_eq!((be.get("x"), be.get("y"), be.get("z")), (Some(&fastnbt::Value::Int(12)), Some(&fastnbt::Value::Int(30)), Some(&fastnbt::Value::Int(-35))));
    let ents = raw_chunk(&dir, "entities", 14, -35).expect("an entity file");
    let list_e = list(&ents, &["Entities"]);
    assert_eq!(list_e.len(), 1);
    let fastnbt::Value::Compound(v) = &list_e[0] else { panic!() };
    assert_eq!(v.get("id"), Some(&fastnbt::Value::String("minecraft:villager".into())));
    assert!(matches!(r.biome(20, 31, -35), fastanvil::biome::Biome::DeepDark | fastanvil::biome::Biome::Unknown), "{:?}", r.biome(20, 31, -35));
    std::fs::remove_dir_all(&dir).unwrap();

    // 1.16: the entities and block entities in the chunk itself.
    let dir = temp_dir("structures-1.16");
    export(&snapshot, &dir, &ExportOptions { target: Target::release("1.16.5").unwrap(), ..ExportOptions::default() }, &Progress::default()).unwrap();
    let chunk = raw_chunk(&dir, "region", 12, -35).unwrap();
    assert_eq!(list(&chunk, &["Level", "TileEntities"]).len(), 1);
    let chunk = raw_chunk(&dir, "region", 14, -35).unwrap();
    assert_eq!(list(&chunk, &["Level", "Entities"]).len(), 1);
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A Test Export of one region file of a map with coasts settles the
/// water of the tiles around it alone, not of the whole map (Jack's test
/// of a few tiles of a huge map stayed at 0 % for as long as the whole
/// map's water took), and writes the region file byte for byte as the
/// whole map's export does. The water counts in the progress.
#[test]
fn a_test_export_writes_its_regions_as_the_whole_export() {
    let mut world = generate(&GenParams { tiles_x: 16, tiles_z: 16, landform: Landform::Islands, seed: 3, ..GenParams::default() });
    world.meta.ores.on = false;
    let dim = &world.dims[0];
    let planner = massif_core::water::Planner::new(dim);
    // The region of the map with the most tiles whose water is settled.
    let mut wet: HashMap<(i32, i32), usize> = HashMap::new();
    for p in dim.ground().positions().filter(|&p| planner.needs(p)) {
        *wet.entry((p.x.div_euclid(4), p.z.div_euclid(4))).or_default() += 1;
    }
    let (&key, &count) = wet.iter().max_by_key(|&(k, n)| (*n, *k)).unwrap();
    assert!(count >= 4, "{wet:?}");

    let whole = temp_dir("test-whole");
    let whole_progress = Progress::default();
    export(&world, &whole, &ExportOptions::default(), &whole_progress).unwrap();
    let tiles = dim.ground().positions().count();
    assert_eq!(whole_progress.total.load(Ordering::Relaxed), 2 * tiles, "every tile's water, then every tile");
    assert_eq!(whole_progress.done.load(Ordering::Relaxed), 2 * tiles);

    let part = temp_dir("test-part");
    let progress = Progress::default();
    let options = ExportOptions { regions: Some([key].into_iter().collect()), ..ExportOptions::default() };
    let stats = export(&world, &part, &options, &progress).unwrap();
    assert_eq!(stats.regions, 1);
    // The 16 tiles written, and their water worked out within 4 tiles of
    // them: 12 × 12 tiles at most, of the map's 256.
    let total = progress.total.load(Ordering::Relaxed);
    assert!(total > 16 && total <= 16 + 144, "{total}");
    assert_eq!(progress.done.load(Ordering::Relaxed), total);
    let name = format!("r.{}.{}.mca", key.0, key.1);
    assert!(region_bytes(&region_dir(&part).join(&name)) == region_bytes(&region_dir(&whole).join(&name)), "{name} differs from the whole map's");
    assert_eq!(std::fs::read_dir(region_dir(&part)).unwrap().count(), 1);

    // Cancelled while the water is worked out.
    let cancelled = Progress::default();
    cancelled.cancel.store(true, Ordering::Relaxed);
    let err = export(&world, &temp_dir("test-cancel"), &options, &cancelled).unwrap_err();
    assert!(matches!(err, ExportError::Cancelled), "{err}");

    let _ = std::fs::remove_dir_all(&whole);
    let _ = std::fs::remove_dir_all(&part);
    let _ = std::fs::remove_dir_all(temp_dir("test-cancel"));
}

/// The chunk records of a region file, by their place in it.
fn chunk_records(path: &Path) -> HashMap<usize, Vec<u8>> {
    let bytes = std::fs::read(path).unwrap();
    (0..1024)
        .filter_map(|i| {
            let at = (u32::from_be_bytes([0, bytes[i * 4], bytes[i * 4 + 1], bytes[i * 4 + 2]]) as usize) * 4096;
            let len = (at > 0).then(|| u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap()) as usize)?;
            Some((i, bytes[at..at + 4 + len].to_vec()))
        })
        .collect()
}

/// What changed of a map, sent again to the game linked: the tiles asked
/// for alone, their water written as the map holds it, each chunk byte for
/// byte as an export of the whole map without settling its water writes
/// it, whatever the other tiles written with it.
#[test]
fn a_send_writes_its_tiles_as_the_whole_export() {
    let mut world = generate(&GenParams { tiles_x: 8, tiles_z: 4, landform: Landform::Islands, seed: 3, ..GenParams::default() });
    world.meta.ores.on = false;
    let quick = ExportOptions { settle_water: false, ..ExportOptions::default() };
    let whole = temp_dir("send-whole");
    let all = export(&world, &whole, &quick, &Progress::default()).unwrap();
    assert_eq!(all.tiles.len(), 32);

    // A column of the map, and a tile of its own.
    let corner = all.tiles[0];
    let tiles: Vec<TilePos> = all.tiles.iter().copied().filter(|p| p.x == corner.x + 1 || *p == corner.offset(6, 2)).collect();
    assert_eq!(tiles.len(), 5);
    let part = temp_dir("send-part");
    let options = ExportOptions { tiles: Some(tiles.iter().copied().collect()), ..quick };
    let stats = export(&world, &part, &options, &Progress::default()).unwrap();
    assert_eq!(stats.tiles, tiles);
    assert_eq!(stats.chunks, tiles.len() * 64);
    for name in std::fs::read_dir(region_dir(&part)).unwrap().map(|e| e.unwrap().file_name()) {
        let (mine, theirs) = (chunk_records(&region_dir(&part).join(&name)), chunk_records(&region_dir(&whole).join(&name)));
        assert!(!mine.is_empty());
        for (i, record) in &mine {
            assert!(theirs.get(i) == Some(record), "{name:?}: chunk {i} differs from the whole map's");
        }
    }
    let _ = std::fs::remove_dir_all(&whole);
    let _ = std::fs::remove_dir_all(&part);
}

/// Smooth terrain with Conquest Reforged's families, as its recipes link
/// them: the game's stone is smoothed by eighths with the mod's
/// `limestone_slab` (the mod's name for stone), black terracotta with its
/// `black_hardened_clay_slab`, the mod's brown moss (which has a slab by
/// eighths and no layers) by its slab's eighths; Conquest's meadow grass
/// keeps the layers under it and sits on them, its giant reeds (which have
/// no `layers`) keep them too and stand on them, as WorldPainter lays them
/// (Jack), the game's ferns (which cannot) keep a whole block under them.
#[test]
fn smooth_terrain_uses_the_mods_block_families() {
    use massif_core::registry::{CoverDef, Mix, Stratum, TerrainDef, TerrainId};
    let mut world = generate(&GenParams { tiles_x: 1, tiles_z: 1, landform: Landform::Hills, seed: 3, ..GenParams::default() });
    world.meta.ores.on = false;
    world.meta.smooth.on = true;
    let terrain = |world: &mut massif_core::World, name: &str, block: &str| {
        let reg = &mut world.registry;
        let b = reg.intern_block(block, [128, 128, 128]);
        reg.terrains.push(TerrainDef { name: name.into(), group: "Test".into(), color: [128, 128, 128], strata: vec![Stratum { blocks: vec![(b, 1)], depth: (3, 5), mix: Mix::Grain }], submerged_top: None, biome_hint: None });
        TerrainId((reg.terrains.len() - 1) as u16)
    };
    let stone = world.registry.terrain_by_name("Stone").unwrap();
    let grass = world.registry.terrain_by_name("Grass").unwrap();
    let clay = terrain(&mut world, "Black terracotta", "minecraft:black_terracotta");
    let moss = terrain(&mut world, "Brown moss", "conquest:brown_moss");
    let ferns = world.registry.add_cover(CoverDef::new("Ferns", [60, 120, 40], &[("minecraft:fern", 1)], 1.0));
    let meadow = world.registry.add_cover(CoverDef::new("Meadow grass", [60, 120, 40], &[("conquest:common_meadow_grass[layers=8]", 1)], 1.0));
    let reeds = world.registry.add_cover(CoverDef::new("Reeds", [90, 120, 40], &[("conquest:giant_wild_reeds[height=1]", 1)], 1.0));
    let pos = world.dims[0].ground().positions().next().unwrap();
    let (ox, oz) = pos.origin();
    let tile = world.dims[0].ground_mut().tile_mut(pos).unwrap();
    for i in 0..massif_core::TILE_AREA {
        let (x, z) = (ox + (i % 128) as i32, oz + (i / 128) as i32);
        // Five eighths over the top block's bottom at 63 everywhere.
        tile.top.set(i, 63.6);
        tile.fluid.set(i, massif_core::NO_FLUID);
        let t = match z - oz {
            ..20 => stone,
            20..40 => clay,
            40..60 => moss,
            _ => grass,
        };
        tile.terrain.set(i, t.0);
        tile.cover.set(i, match z - oz {
            ..80 => 0,
            80..104 => ferns,
            104..116 => meadow,
            _ => reeds,
        });
        tile.objects.set(i, 0);
        let _ = x;
    }
    let props = |p: &str| p.split(',').map(String::from).collect::<Vec<_>>();
    let mods: std::collections::HashMap<String, Vec<String>> = [
        ("conquest:limestone_slab", "layers,type,waterlogged"),
        ("conquest:black_hardened_clay_slab", "layers,type,waterlogged"),
        ("conquest:brown_moss", ""),
        ("conquest:brown_moss_slab", "layers,type,waterlogged"),
        ("conquest:grass_block_layer", "layers"),
        ("conquest:common_meadow_grass", "layers"),
        ("conquest:giant_wild_reeds", "height"),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_owned(), if v.is_empty() { Vec::new() } else { props(v) }))
    .collect();
    let names = [("minecraft:stone", "Limestone"), ("minecraft:black_terracotta", "Black Hardened Clay")];
    let name_of = |id: &str| names.iter().find(|n| n.0 == id).map(|n| n.1.to_owned());
    let recipes = [("minecraft:stone", "conquest:limestone_slab"), ("minecraft:black_terracotta", "conquest:black_hardened_clay_slab"), ("conquest:brown_moss", "conquest:brown_moss_slab"), ("minecraft:grass_block", "conquest:grass_block_layer")];
    let families = massif_core::block_families::BlockFamilies::from_recipes(recipes, &name_of);
    let options = ExportOptions { target: Target::release("1.20.1").unwrap(), mod_blocks: std::sync::Arc::new(mods), families: std::sync::Arc::new(families), ..ExportOptions::default() };
    let dir = temp_dir("smooth-families");
    export(&world.snapshot(), &dir, &options, &Progress::default()).unwrap();
    let mut r = Reader::new(&dir);
    let (x, z) = (ox + 64, oz);
    let has = |s: &str, parts: &[&str]| parts.iter().all(|p| s.contains(p));
    let s = r.state(x, 63, z + 10);
    assert!(has(&s, &["conquest:limestone_slab", "layers=5", "type=bottom"]), "stone by eighths: {s}");
    let s = r.state(x, 63, z + 30);
    assert!(has(&s, &["conquest:black_hardened_clay_slab", "layers=5"]), "black terracotta: {s}");
    let s = r.state(x, 63, z + 50);
    assert!(has(&s, &["conquest:brown_moss_slab", "layers=5"]), "brown moss by its slab's eighths: {s}");
    let s = r.state(x, 63, z + 70);
    assert!(has(&s, &["conquest:grass_block_layer", "layers=5"]), "grass: {s}");
    // Under the game's ferns, which cannot sit on layers: a whole block.
    assert_eq!(r.block(x, 63, z + 90), "minecraft:grass_block", "grass under ferns stays whole");
    assert_eq!(r.block(x, 64, z + 90), "minecraft:fern");
    // Conquest's plants sit as high as the layers under them.
    let s = r.state(x, 64, z + 110);
    assert!(has(&s, &["conquest:common_meadow_grass", "layers=5"]), "meadow grass on five eighths: {s}");
    // Under the mod's reeds, which have no layers: the layers all the same.
    let s = r.state(x, 63, z + 120);
    assert!(has(&s, &["conquest:grass_block_layer", "layers=5"]), "the layers kept under the reeds: {s}");
    assert_eq!(r.block(x, 64, z + 120), "conquest:giant_wild_reeds", "the reeds on the layers");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Jack: Flood on layered terrain. A lake filled to y 63 over ground
/// smoothed by eighths (Conquest's limestone slabs): the water reaches the
/// shallowest step, the piece in place of the top block under the
/// waterline (five eighths at y 62, the land at 62.7) waterlogged, as the
/// piece lying in the water (at 62.3); the shore above it stays dry.
#[test]
fn flood_waterlogs_the_layers_under_its_waterline() {
    use massif_core::registry::{Mix, Stratum, TerrainDef, TerrainId};
    let mut world = generate(&GenParams { tiles_x: 1, tiles_z: 1, landform: Landform::Hills, seed: 3, ..GenParams::default() });
    world.meta.ores.on = false;
    world.meta.smooth.on = true;
    let stone = {
        let reg = &mut world.registry;
        let b = reg.intern_block("minecraft:stone", [128, 128, 128]);
        reg.terrains.push(TerrainDef { name: "Limestone".into(), group: "Test".into(), color: [128, 128, 128], strata: vec![Stratum { blocks: vec![(b, 1)], depth: (3, 5), mix: Mix::Grain }], submerged_top: None, biome_hint: None });
        TerrainId((reg.terrains.len() - 1) as u16)
    };
    let pos = world.dims[0].ground().positions().next().unwrap();
    let (ox, oz) = pos.origin();
    let tile = world.dims[0].ground_mut().tile_mut(pos).unwrap();
    for i in 0..massif_core::TILE_AREA {
        let (lx, lz) = ((i % 128) as i32, (i / 128) as i32);
        // A basin walled at 64: deep at its west end, then two steps of
        // layers under the waterline, then a shore of layers over it.
        let h = match lx {
            _ if !(4..124).contains(&lz) || !(4..60).contains(&lx) => 64.0,
            ..20 => 61.0,
            20..30 => 62.25,
            30..40 => 62.75,
            40..50 => 63.25,
            _ => 64.0,
        };
        tile.top.set(i, h);
        tile.fluid.set(i, massif_core::NO_FLUID);
        tile.terrain.set(i, stone.0);
        tile.cover.set(i, 0);
        tile.objects.set(i, 0);
    }
    let mut history = massif_core::History::new(4);
    history.begin("flood", 0);
    let filled = massif_core::ops::flood_fill(&mut history.edit(&mut world, 0), ox + 10, oz + 64, massif_core::ops::Flood::Fill(63), 1 << 20).unwrap();
    history.commit();
    assert_eq!(filled, 36 * 120, "the deep part and both steps under the waterline");
    let mods: std::collections::HashMap<String, Vec<String>> = [("conquest:limestone_slab".to_owned(), vec!["layers".to_owned(), "type".to_owned(), "waterlogged".to_owned()])].into_iter().collect();
    let names = [("minecraft:stone", "Limestone")];
    let name_of = |id: &str| names.iter().find(|n| n.0 == id).map(|n| n.1.to_owned());
    let families = massif_core::block_families::BlockFamilies::from_recipes([("minecraft:stone", "conquest:limestone_slab")], &name_of);
    let options = ExportOptions { target: Target::release("1.20.1").unwrap(), mod_blocks: std::sync::Arc::new(mods), families: std::sync::Arc::new(families), ..ExportOptions::default() };
    let dir = temp_dir("flood-layers");
    export(&world.snapshot(), &dir, &options, &Progress::default()).unwrap();
    let mut r = Reader::new(&dir);
    let z = oz + 64;
    assert_eq!(r.block(ox + 10, 62, z), "minecraft:water");
    // The reader leaves out whether a block is waterlogged: the states
    // written say it (layers=6 only at the shallowest step, layers=2 in
    // the water and on the dry shore).
    assert!(r.state(ox + 25, 62, z).contains("layers=2"));
    assert!(r.state(ox + 35, 62, z).contains("layers=6"));
    assert_eq!(r.block(ox + 35, 63, z), "minecraft:air");
    assert!(r.state(ox + 45, 63, z).contains("layers=2"));
    let states = palette_set(&dir);
    let slab = |n: u8, wet: bool| format!("conquest:limestone_slab[layers={n},type=bottom,waterlogged={wet}]");
    assert!(states.contains(&slab(2, true)), "a piece lying in the water: {states:?}");
    assert!(states.contains(&slab(6, true)) && !states.contains(&slab(6, false)), "the shallowest step, under the waterline: {states:?}");
    assert!(states.contains(&slab(2, false)), "the shore over the waterline stays dry: {states:?}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A stream painted on flat land of Conquest's grass (its layers by
/// eighths): the map's land stays as it is, and the export cuts its bed,
/// fills it with water at the banks' height, lays its bed of layers
/// waterlogged under the water, and wraps its banks in layers where a side
/// of a whole block would show; rubbed out, the export writes the land as
/// it was, without water.
#[test]
fn a_stream_is_cut_on_export_only() {
    use massif_core::registry::{Mix, Stratum, TerrainDef, TerrainId};
    use massif_core::streams::StreamDef;
    let mut world = generate(&GenParams { tiles_x: 1, tiles_z: 1, landform: Landform::Hills, seed: 3, ..GenParams::default() });
    world.meta.ores.on = false;
    let stone = {
        let reg = &mut world.registry;
        let b = reg.intern_block("minecraft:grass_block", [90, 140, 60]);
        reg.terrains.push(TerrainDef { name: "Meadow".into(), group: "Test".into(), color: [128, 128, 128], strata: vec![Stratum { blocks: vec![(b, 1)], depth: (3, 5), mix: Mix::Grain }], submerged_top: None, biome_hint: None });
        TerrainId((reg.terrains.len() - 1) as u16)
    };
    world.registry.streams = vec![StreamDef { name: "Brook".into(), cut: 0.5, max_depth: 1.5, ..StreamDef::default() }];
    let pos = world.dims[0].ground().positions().next().unwrap();
    let (ox, oz) = pos.origin();
    let paint = |world: &mut massif_core::world::World, n: u16| {
        let tile = world.dims[0].ground_mut().tile_mut(pos).unwrap();
        for i in 0..massif_core::TILE_AREA {
            let (lx, lz) = ((i % 128) as i32, (i / 128) as i32);
            if (10..110).contains(&lx) && (60..69).contains(&lz) {
                tile.streams.set(i, n);
            }
        }
    };
    {
        let tile = world.dims[0].ground_mut().tile_mut(pos).unwrap();
        for i in 0..massif_core::TILE_AREA {
            tile.top.set(i, 64.0);
            tile.fluid.set(i, massif_core::NO_FLUID);
            tile.terrain.set(i, stone.0);
            tile.cover.set(i, 0);
            tile.objects.set(i, 0);
        }
    }
    paint(&mut world, 1);
    let mods: std::collections::HashMap<String, Vec<String>> = [("conquest:grass_block_layer".to_owned(), vec!["layers".to_owned(), "waterlogged".to_owned()])].into_iter().collect();
    let families = massif_core::block_families::BlockFamilies::from_recipes([("minecraft:grass_block", "conquest:grass_block_layer")], &|_: &str| None);
    let options = ExportOptions { target: Target::release("1.20.1").unwrap(), mod_blocks: std::sync::Arc::new(mods), families: std::sync::Arc::new(families), ..ExportOptions::default() };
    let dir = temp_dir("stream-export");
    export(&world.snapshot(), &dir, &options, &Progress::default()).unwrap();
    let top = |world: &massif_core::world::World, x: i32, z: i32| world.dims[0].ground().view(pos).unwrap().top.get(massif_core::coords::local_index(x, z));
    assert_eq!(top(&world, ox + 60, oz + 64), 64.0, "the map's land left as it is");
    let mut r = Reader::new(&dir);
    let (x, z) = (ox + 60, oz + 64);
    // Nine wide: five blocks in at its middle, a block and a half deep, its
    // bed at 62.5 (half a block of layers in block 62), its water to 64.
    assert_eq!(r.block(x, 63, z), "minecraft:water");
    assert!(r.state(x, 62, z).contains("layers=4"), "its bed of layers: {}", r.state(x, 62, z));
    assert_eq!(r.block(x, 61, z), "minecraft:grass_block");
    // Beside it, the land as it was.
    assert_eq!(r.block(x, 63, oz + 72), "minecraft:grass_block");
    assert_eq!(r.block(x, 64, oz + 72), "minecraft:air");
    let states = palette_set(&dir);
    assert!(states.iter().any(|s| s.starts_with("conquest:grass_block_layer") && s.contains("waterlogged=true")), "its bed waterlogged: {states:?}");
    assert!(!states.iter().any(|s| s.starts_with("conquest:grass_block_layer") && s.contains("waterlogged=false") && !s.contains("layers=8")), "no dry piece under the water: {states:?}");
    std::fs::remove_dir_all(&dir).unwrap();
    // Its water a block lower: the bank's top block, whose side would show
    // over the bed's half block beside it, wrapped in layers, as smoothed
    // land is.
    world.registry.streams[0].water_drop = 1.0;
    export(&world.snapshot(), &dir, &options, &Progress::default()).unwrap();
    let mut r = Reader::new(&dir);
    // (The reader leaves out whether a block is waterlogged.)
    assert!(r.state(x, 62, z).contains("layers=4"), "its bed under the water, a block lower: {}", r.state(x, 62, z));
    assert_eq!(r.block(x, 63, z), "minecraft:air");
    assert!(r.state(x, 63, oz + 59).contains("layers=8"), "the bank wrapped: {}", r.state(x, 63, oz + 59));
    assert!(r.state(x, 63, oz + 60).contains("layers=4"), "the bed's edge, half a block over the water: {}", r.state(x, 63, oz + 60));
    std::fs::remove_dir_all(&dir).unwrap();
    world.registry.streams[0].water_drop = 0.0;
    // Rubbed out: the land as it was, no water.
    paint(&mut world, 0);
    export(&world.snapshot(), &dir, &options, &Progress::default()).unwrap();
    let mut r = Reader::new(&dir);
    assert_eq!(r.block(x, 63, z), "minecraft:grass_block");
    assert_eq!(r.block(x, 64, z), "minecraft:air");
    assert!(!palette_set(&dir).iter().any(|s| s.contains("water")), "no water left");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Fenrir's case: Smoothing painted "A slab" (stone slab, with its stairs)
/// over a stream, then the stream rubbed out. The export cuts the stream
/// and the slabs follow its banks; rubbed out, the land is as it was, flat,
/// and no slab or stair is left where the stream was. The same from a map
/// of 1.5.0, whose stream was cut into its land when it was saved.
#[test]
fn smoothing_over_a_stream_rubbed_out_leaves_no_steps() {
    use massif_core::registry::{Mix, Stratum, TerrainDef, TerrainId};
    use massif_core::streams::StreamDef;
    let mut world = generate(&GenParams { tiles_x: 1, tiles_z: 1, landform: Landform::Hills, seed: 3, ..GenParams::default() });
    world.meta.ores.on = false;
    let (meadow, slab) = {
        let reg = &mut world.registry;
        let b = reg.intern_block("minecraft:grass_block", [90, 140, 60]);
        reg.terrains.push(TerrainDef { name: "Meadow".into(), group: "Test".into(), color: [128, 128, 128], strata: vec![Stratum { blocks: vec![(b, 1)], depth: (3, 5), mix: Mix::Grain }], submerged_top: None, biome_hint: None });
        (TerrainId((reg.terrains.len() - 1) as u16), reg.intern_block("minecraft:stone_slab", [120, 120, 120]))
    };
    world.registry.streams = vec![StreamDef { name: "Brook".into(), cut: 0.5, max_depth: 1.5, ..StreamDef::default() }];
    let pos = world.dims[0].ground().positions().next().unwrap();
    let (ox, oz) = pos.origin();
    let smoothing = massif_core::shapes::value(Some(slab), true);
    {
        let tile = world.dims[0].ground_mut().tile_mut(pos).unwrap();
        for i in 0..massif_core::TILE_AREA {
            let (lx, lz) = ((i % 128) as i32, (i / 128) as i32);
            tile.top.set(i, 64.0);
            tile.fluid.set(i, massif_core::NO_FLUID);
            tile.terrain.set(i, meadow.0);
            tile.cover.set(i, 0);
            tile.objects.set(i, 0);
            // Smoothing painted wide over the stream.
            if (5..115).contains(&lx) && (50..79).contains(&lz) {
                tile.slabs.set(i, smoothing);
            }
            if (10..110).contains(&lx) && (60..69).contains(&lz) {
                tile.streams.set(i, 1);
            }
        }
    }
    let options = ExportOptions { target: Target::release("1.21.1").unwrap(), ..ExportOptions::default() };
    let steps = |dir: &Path| palette_set(dir).into_iter().filter(|s| s.contains("_slab") || s.contains("_stairs")).collect::<Vec<_>>();
    let dir = temp_dir("smooth-stream");
    // With the stream, its banks are smoothed.
    export(&world.snapshot(), &dir, &options, &Progress::default()).unwrap();
    assert!(!steps(&dir).is_empty(), "the stream's banks smoothed");
    std::fs::remove_dir_all(&dir).unwrap();
    // Rubbed out: flat land, nothing to smooth.
    let mut erased = world.clone();
    {
        let tile = erased.dims[0].ground_mut().tile_mut(pos).unwrap();
        for i in 0..massif_core::TILE_AREA {
            tile.streams.set(i, 0);
        }
    }
    export(&erased.snapshot(), &dir, &options, &Progress::default()).unwrap();
    assert_eq!(steps(&dir), Vec::<String>::new(), "no slab or stair left");
    let mut r = Reader::new(&dir);
    for z in oz + 50..oz + 79 {
        assert_eq!((r.block(ox + 60, 63, z).as_str(), r.block(ox + 60, 64, z).as_str()), ("minecraft:grass_block", "minecraft:air"), "the land as it was at z {z}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
    // A map of 1.5.0: the stream cut into its land (1.5 blocks, in the
    // 64ths it counted in), read again, then rubbed out.
    let mut old = world.clone();
    {
        let tile = old.dims[0].ground_mut().tile_mut(pos).unwrap();
        for i in 0..massif_core::TILE_AREA {
            if tile.streams.get(i) != 0 {
                tile.top.set(i, 62.5);
                tile.stream_cut.set(i, 96);
                tile.stream_was.set(i, meadow.0 + 1);
            }
        }
    }
    assert_eq!(massif_core::streams::migrate(&mut old.dims[0], &old.registry.streams), 1);
    {
        let tile = old.dims[0].ground_mut().tile_mut(pos).unwrap();
        for i in 0..massif_core::TILE_AREA {
            tile.streams.set(i, 0);
        }
    }
    export(&old.snapshot(), &dir, &options, &Progress::default()).unwrap();
    assert_eq!(steps(&dir), Vec::<String>::new(), "no slab or stair left from 1.5.0");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Plants on a block of layers that is the terrain's own top (a cover of
/// layers made the ground's, `ochre_soil_slab[layers=5]`): Conquest's
/// meadow grass sits on its five eighths (`layers=5`), its reeds (no
/// `layers`) stand on them as WorldPainter lays them, the game's ferns,
/// which would float, do not grow there.
#[test]
fn plants_sit_on_the_layers_under_them() {
    use massif_core::registry::{CoverDef, Mix, Stratum, TerrainDef, TerrainId};
    let mut world = generate(&GenParams { tiles_x: 1, tiles_z: 1, landform: Landform::Hills, seed: 3, ..GenParams::default() });
    world.meta.ores.on = false;
    let soil = {
        let reg = &mut world.registry;
        let b = reg.intern_block("conquest:ochre_soil_slab[layers=5,type=bottom]", [150, 110, 60]);
        reg.terrains.push(TerrainDef { name: "Ochre soil".into(), group: "Test".into(), color: [150, 110, 60], strata: vec![Stratum { blocks: vec![(b, 1)], depth: (1, 1), mix: Mix::Grain }], submerged_top: None, biome_hint: None });
        TerrainId((reg.terrains.len() - 1) as u16)
    };
    let cover = |world: &mut massif_core::World, name: &str, plant: &str| {
        let mut c = CoverDef::new(name, [60, 120, 40], &[(plant, 1)], 1.0);
        c.soil_only = false;
        world.registry.add_cover(c)
    };
    let meadow = cover(&mut world, "Meadow grass", "conquest:common_meadow_grass[layers=8]");
    let ferns = cover(&mut world, "Ferns", "minecraft:fern");
    let reeds = cover(&mut world, "Reeds", "conquest:giant_wild_reeds[height=1]");
    let pos = world.dims[0].ground().positions().next().unwrap();
    let (ox, oz) = pos.origin();
    let tile = world.dims[0].ground_mut().tile_mut(pos).unwrap();
    for i in 0..massif_core::TILE_AREA {
        tile.top.set(i, 64.0);
        tile.fluid.set(i, massif_core::NO_FLUID);
        tile.terrain.set(i, soil.0);
        tile.cover.set(i, match i / 128 {
            ..64 => meadow,
            64..112 => ferns,
            _ => reeds,
        });
        tile.objects.set(i, 0);
    }
    let options = ExportOptions { target: Target::release("1.20.1").unwrap(), ..ExportOptions::default() };
    let dir = temp_dir("plants-on-layers");
    export(&world.snapshot(), &dir, &options, &Progress::default()).unwrap();
    let mut r = Reader::new(&dir);
    let s = r.state(ox + 10, 64, oz + 10);
    assert!(s.contains("conquest:common_meadow_grass") && s.contains("layers=5"), "meadow grass on five eighths: {s} over {}", r.state(ox + 10, 63, oz + 10));
    assert_eq!(r.block(ox + 10, 64, oz + 100), "minecraft:air", "no fern floating over the layers");
    assert!(r.state(ox + 10, 63, oz + 120).contains("conquest:ochre_soil_slab"), "the layers under the reeds");
    assert_eq!(r.block(ox + 10, 64, oz + 120), "conquest:giant_wild_reeds", "the reeds on the layers");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Jack: trees turned the layered ground around them into whole blocks.
/// A tree whose lowest blocks are leaves lying on the ground, on land
/// smoothed with layers: the layers win under its leaves, and the ground
/// stays whole under its trunk, which stands on it.
#[test]
fn layers_win_over_objects_lying_on_the_ground() {
    use massif_core::registry::{Mix, Stratum, TerrainDef};
    use massif_core::shapes::{Shape, ShapeSet};
    let mut w = generate(&GenParams { tiles_x: 1, tiles_z: 1, seed: 5, ..GenParams::default() });
    w.meta.ores.on = false;
    let snow = w.registry.intern_block("minecraft:snow_block", [240, 240, 240]);
    w.registry.terrains.push(TerrainDef { name: "Snowfield".into(), group: "Test".into(), color: [240, 240, 240], strata: vec![Stratum { blocks: vec![(snow, 1)], depth: (3, 3), mix: Mix::Grain }], submerged_top: None, biome_hint: None });
    let terrain = (w.registry.terrains.len() - 1) as u16;
    w.meta.smooth.on = true;
    w.meta.smooth.terrains.insert("Snowfield".into(), ShapeSet::of(&[Shape::Layers]));
    // A trunk of two logs in leaves lying on the ground around it.
    let k = w.registry.objects.len() as u32;
    let palette = ["minecraft:air", "minecraft:oak_log[axis=y]", "minecraft:oak_leaves[distance=1,persistent=true,waterlogged=false]"].map(str::to_owned).to_vec();
    let mut blocks = vec![2u16; 9];
    blocks[4] = 1;
    blocks.extend([0, 0, 0, 0, 1, 0, 0, 0, 0]);
    w.registry.objects.push(ObjectDef::new("Low tree", [3, 2, 3], palette, blocks));
    let mut layer = ObjectLayerDef::new("Low trees", &[k], &w.registry);
    (layer.spacing, layer.density, layer.soil_only) = (8, 1.0, false);
    let n = w.registry.add_object_layer(layer);
    let pos = w.dims[0].ground().positions().next().unwrap();
    let (ox, oz) = pos.origin();
    {
        let tile = w.dims[0].ground_mut().tile_mut(pos).unwrap();
        for i in 0..massif_core::TILE_AREA {
            // Five eighths over the top block at 63.
            tile.top.set(i, 63.625);
            tile.fluid.set(i, massif_core::NO_FLUID);
            tile.terrain.set(i, terrain);
            tile.cover.set(i, 0);
            tile.objects.set(i, n);
        }
    }
    let options = ExportOptions { target: Target::release("1.20.1").unwrap(), ..ExportOptions::default() };
    let dir = temp_dir("layers-over-objects");
    export(&w.snapshot(), &dir, &options, &Progress::default()).unwrap();
    let mut r = Reader::new(&dir);
    let (mut leaves, mut trunks) = (0, 0);
    for z in oz + 4..oz + 124 {
        for x in ox + 4..ox + 124 {
            match r.block(x, 64, z).as_str() {
                "minecraft:oak_leaves" => {
                    leaves += 1;
                    assert_eq!(r.state(x, 63, z), "minecraft:snow|layers=5", "layers under leaves lying on the ground at ({x}, {z})");
                }
                "minecraft:oak_log" => {
                    trunks += 1;
                    assert_eq!(r.block(x, 63, z), "minecraft:snow_block", "the ground whole under a trunk at ({x}, {z})");
                }
                _ => {}
            }
        }
    }
    assert!(leaves > 100 && trunks > 20, "{leaves} leaves, {trunks} trunks");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Jack: Conquest Reforged's trees stand on the layers, the foot of their
/// trunk (down=true) reaching down into the block under it. On land
/// smoothed with layers, the layers stay under such a trunk; under a trunk
/// of the game's, the ground stays whole as before.
#[test]
fn conquest_trunks_stand_on_the_layers() {
    use massif_core::registry::{Mix, Stratum, TerrainDef};
    use massif_core::shapes::{Shape, ShapeSet};
    let mut w = generate(&GenParams { tiles_x: 1, tiles_z: 1, seed: 5, ..GenParams::default() });
    w.meta.ores.on = false;
    let snow = w.registry.intern_block("minecraft:snow_block", [240, 240, 240]);
    w.registry.terrains.push(TerrainDef { name: "Snowfield".into(), group: "Test".into(), color: [240, 240, 240], strata: vec![Stratum { blocks: vec![(snow, 1)], depth: (3, 3), mix: Mix::Grain }], submerged_top: None, biome_hint: None });
    let terrain = (w.registry.terrains.len() - 1) as u16;
    w.meta.smooth.on = true;
    w.meta.smooth.terrains.insert("Snowfield".into(), ShapeSet::of(&[Shape::Layers]));
    // A Conquest trunk, its foot reaching down, and a trunk of the game's.
    let k = w.registry.objects.len() as u32;
    let trunk = |name: &str, foot: &str, log: &str| ObjectDef::new(name, [1, 3, 1], ["minecraft:air", foot, log].map(str::to_owned).to_vec(), vec![1, 2, 2]);
    w.registry.objects.push(trunk("Alder", "conquest:alder_log_pillar[down=true,layer=3]", "conquest:alder_log[axis=y]"));
    w.registry.objects.push(trunk("Oak", "minecraft:oak_log[axis=y]", "minecraft:oak_log[axis=y]"));
    // Raised by one, as WorldPainter's Conquest trees stand over a layer:
    // on ground laid in layers, it stands on them all the same.
    w.registry.objects.push(trunk("Raised alder", "conquest:alder_log_pillar[down=true,layer=3]", "conquest:alder_log[axis=y]"));
    w.registry.objects[k as usize + 2].rules = Some(Box::new(massif_core::objects::ObjectRules { offset: 1, ..massif_core::objects::ObjectRules::default() }));
    let mut layer = ObjectLayerDef::new("Trunks", &[k, k + 1, k + 2], &w.registry);
    (layer.spacing, layer.density, layer.soil_only) = (6, 1.0, false);
    let n = w.registry.add_object_layer(layer);
    let pos = w.dims[0].ground().positions().next().unwrap();
    let (ox, oz) = pos.origin();
    {
        let tile = w.dims[0].ground_mut().tile_mut(pos).unwrap();
        for i in 0..massif_core::TILE_AREA {
            // Five eighths over the top block at 63.
            tile.top.set(i, 63.625);
            tile.fluid.set(i, massif_core::NO_FLUID);
            tile.terrain.set(i, terrain);
            tile.cover.set(i, 0);
            tile.objects.set(i, n);
        }
    }
    let options = ExportOptions { target: Target::release("1.20.1").unwrap(), ..ExportOptions::default() };
    let dir = temp_dir("conquest-trunks");
    export(&w.snapshot(), &dir, &options, &Progress::default()).unwrap();
    let mut r = Reader::new(&dir);
    let (mut conquest, mut oaks) = (0, 0);
    for z in oz + 4..oz + 124 {
        for x in ox + 4..ox + 124 {
            match r.block(x, 64, z).as_str() {
                "conquest:alder_log_pillar" => {
                    conquest += 1;
                    assert_eq!(r.state(x, 63, z), "minecraft:snow|layers=5", "the layers under a Conquest trunk at ({x}, {z})");
                }
                "minecraft:oak_log" => {
                    oaks += 1;
                    assert_eq!(r.block(x, 63, z), "minecraft:snow_block", "the ground whole under the game's trunk at ({x}, {z})");
                }
                _ => {}
            }
        }
    }
    assert!(conquest > 40 && oaks > 20, "{conquest} Conquest trunks, {oaks} oaks");
    // None floats a block up.
    for z in oz + 4..oz + 124 {
        for x in ox + 4..ox + 124 {
            assert_ne!(r.block(x, 65, z), "conquest:alder_log_pillar", "a raised trunk a block over the layers at ({x}, {z})");
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A smooth ground cover of WorldPainter's (Jack's Conquest Reforged
/// "Forest Floor": a mix of layers and small stones, one block thick) on a
/// slope is laid as WorldPainter lays it: from the top block, the precise
/// height plus its thickness in eighths, its layers ending in them and its
/// stones whole, the ground under it whole, so that the slope is a ramp
/// of eighths rather than steps of whole blocks. The same cover not smooth
/// stays whole blocks, as before.
#[test]
fn smooth_covers_follow_the_slope_by_eighths() {
    let mut world = generate(&GenParams { tiles_x: 1, tiles_z: 1, landform: Landform::Hills, seed: 3, ..GenParams::default() });
    world.meta.ores.on = false;
    world.meta.smooth.on = true;
    let grass = world.registry.terrain_by_name("Grass").unwrap();
    let mut c = CoverDef::new("Forest Floor", [60, 120, 40], &[("conquest:grass_block_layer[layers=8]", 3), ("conquest:small_stones", 1)], 1.0);
    (c.soil_only, c.height, c.smooth) = (false, [1, 1], true);
    let floor = world.registry.add_cover(c);
    let mut c = CoverDef::new("Shrubs", [40, 90, 30], &[("minecraft:fern", 1)], 0.3);
    c.soil_only = false;
    let shrubs = world.registry.add_cover(c);
    let pos = world.dims[0].ground().positions().next().unwrap();
    let (ox, oz) = pos.origin();
    // A slope of 0.37 of a block a column, from 60.2.
    let height = |x: i32| 60.2 + 0.37 * (x - ox) as f32;
    let tile = world.dims[0].ground_mut().tile_mut(pos).unwrap();
    for i in 0..massif_core::TILE_AREA {
        tile.top.set(i, height(ox + (i % 128) as i32));
        tile.fluid.set(i, massif_core::NO_FLUID);
        tile.terrain.set(i, grass.0);
        // Past row 64, under shrubs: the floor stacked under another cover.
        if i / 128 < 64 {
            tile.cover.set(i, floor);
        } else {
            tile.cover.set(i, shrubs);
            tile.stacked.set(i, &[massif_core::layer_stack::Entry::new(massif_core::layer_stack::Kind::Cover, floor, 255)]);
        }
        tile.objects.set(i, 0);
    }
    let mods: HashMap<String, Vec<String>> = [("conquest:grass_block_layer", vec!["layers".to_owned()]), ("conquest:small_stones", vec![])].into_iter().map(|(k, v)| (k.to_owned(), v)).collect();
    let options = ExportOptions { target: Target::release("1.20.1").unwrap(), mod_blocks: std::sync::Arc::new(mods), ..ExportOptions::default() };
    let dir = temp_dir("smooth-cover");
    export(&world.snapshot(), &dir, &options, &Progress::default()).unwrap();
    let mut r = Reader::new(&dir);
    let def = world.registry.cover(floor).unwrap().clone();
    let (mut layered, mut stones) = (0, 0);
    let mut seen = std::collections::BTreeSet::new();
    for z in [oz + 10, oz + 77] {
        for x in ox + 1..ox + 127 {
            let h = height(x);
            let y1 = massif_core::compose::block_top(h);
            // WorldPainter: round((height + thickness − intHeight) / ⅛) eighths
            // from intHeight + 1, at least one.
            let eighths = (((h + 1.0 - y1 as f32) * 8.0).round() as i32).max(1);
            let blocks = (eighths + 7) / 8;
            assert_eq!(r.block(x, y1 - 1, z), "minecraft:grass_block", "the ground whole under the cover at {x}");
            let plant = def.growth(x, z, world.meta.seed as u64).unwrap().plant;
            for k in 0..blocks {
                let s = r.state(x, y1 + k, z);
                if plant == 1 {
                    assert!(s.starts_with("conquest:small_stones"), "stones whole at {x} {}: {s}", y1 + k);
                    stones += 1;
                } else {
                    let want = if k + 1 < blocks || eighths % 8 == 0 { 8 } else { eighths % 8 };
                    assert!(s.starts_with("conquest:grass_block_layer") && s.contains(&format!("layers={want}")), "at {x} {}: {eighths} eighths, {s}", y1 + k);
                    seen.insert(want);
                    layered += 1;
                }
            }
            if z < oz + 64 {
                assert_eq!(r.block(x, y1 + blocks, z), "minecraft:air", "nothing over the cover at {x}");
            }
        }
    }
    assert!(layered > 100 && stones > 20, "{layered} {stones}");
    assert_eq!(seen.len(), 8, "every height of layers on the slope: {seen:?}");
    std::fs::remove_dir_all(&dir).unwrap();

    // Not smooth (nor the terrain): whole blocks, a block thick.
    world.registry.covers[floor as usize - 1].smooth = false;
    world.meta.smooth.on = false;
    let dir = temp_dir("whole-cover");
    export(&world.snapshot(), &dir, &options, &Progress::default()).unwrap();
    let mut r = Reader::new(&dir);
    for x in ox + 1..ox + 127 {
        let y1 = massif_core::compose::block_top(height(x));
        if def.growth(x, oz + 10, world.meta.seed as u64).unwrap().plant == 0 {
            let s = r.state(x, y1, oz + 10);
            assert!(s.starts_with("conquest:grass_block_layer") && s.contains("layers=8"), "{s}");
            assert_eq!(r.block(x, y1 + 1, oz + 10), "minecraft:air");
        }
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Jack's Conquest Reforged map (issue 004): a smooth cover of grass
/// layers painted on half of a slope, made the ground's own, meets the
/// ground with no cover level, the whole slope one ramp of eighths with no
/// seam a block high at the cover's border. The cover's ground keeps its
/// precise height, and the ground beside it is smoothed with the same
/// layers.
#[test]
fn layer_covers_made_ground_meet_the_bare_ground_level() {
    let mut world = generate(&GenParams { tiles_x: 1, tiles_z: 1, landform: Landform::Hills, seed: 3, ..GenParams::default() });
    world.meta.ores.on = false;
    let grass = world.registry.terrain_by_name("Grass").unwrap();
    let mut c = CoverDef::new("Grass Layer", [60, 120, 40], &[("conquest:grass_block_layer[layers=8]", 1)], 1.0);
    (c.soil_only, c.height, c.smooth) = (false, [1, 1], true);
    let layer = world.registry.add_cover(c);
    let pos = world.dims[0].ground().positions().next().unwrap();
    let (ox, oz) = pos.origin();
    // A gentle slope of 0.23 of a block a column, from 60.2; the cover on
    // the rows under 64.
    let height = |x: i32| 60.2 + 0.23 * (x - ox) as f32;
    let tile = world.dims[0].ground_mut().tile_mut(pos).unwrap();
    for i in 0..massif_core::TILE_AREA {
        tile.top.set(i, height(ox + (i % 128) as i32));
        tile.fluid.set(i, massif_core::NO_FLUID);
        tile.terrain.set(i, grass.0);
        tile.cover.set(i, if i / 128 < 64 { layer } else { 0 });
        tile.objects.set(i, 0);
    }
    let mods: HashMap<String, Vec<String>> = [("conquest:grass_block_layer".to_owned(), vec!["layers".to_owned()])].into_iter().collect();
    let target = Target::release("1.20.1").unwrap();
    let vanilla = |id: &str| id.strip_prefix("minecraft:").is_some_and(|s| target.has_block(s));
    let known = massif_core::shapes::Known { vanilla: &vanilla, mods: &mods, families: massif_core::block_families::none() };
    let found: Vec<_> = massif_core::surface_layers::surface_covers(&world.registry, &known).into_iter().filter(|c| c.cover == layer).collect();
    assert_eq!(found.len(), 1);
    let g = massif_core::surface_layers::to_ground(&world.dims[0], &world.meta, &world.registry, &found);
    (world.dims[0], world.meta, world.registry) = (g.dimension, g.meta, g.registry);
    let options = ExportOptions { target, mod_blocks: std::sync::Arc::new(mods), ..ExportOptions::default() };
    let dir = temp_dir("layer-seam");
    export(&world.snapshot(), &dir, &options, &Progress::default()).unwrap();
    let mut r = Reader::new(&dir);
    // The height of the land's surface, in eighths: the top block's top, or
    // its layers'.
    let mut surface = |x: i32, z: i32| {
        let mut y = 120;
        while r.block(x, y, z) == "minecraft:air" {
            y -= 1;
        }
        let s = r.state(x, y, z);
        let layers = s.split_once("layers=").map_or(8, |(_, n)| n.chars().take_while(char::is_ascii_digit).collect::<String>().parse::<i32>().unwrap());
        y * 8 + layers
    };
    let mut seen = std::collections::BTreeSet::new();
    for x in ox + 1..ox + 127 {
        let want = (height(x) * 8.0).round() as i32;
        let (covered, bare) = (surface(x, oz + 63), surface(x, oz + 64));
        assert_eq!(covered, bare, "a seam at {x}: {covered} eighths where the cover was, {bare} beside it");
        // Within half a block of the land (the foot of a step takes four
        // layers, as Smooth terrain lays it).
        assert!((covered - want).abs() <= 4, "at {x}: {covered} eighths, the land {want}");
        seen.insert(covered % 8);
    }
    assert!(seen.len() >= 6, "the slope a ramp of layers: {seen:?}");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// For the check in the game itself (`tools/minecraft_check.py`): the map
/// of [`layer_covers_made_ground_meet_the_bare_ground_level`] in the game's
/// own blocks, a smooth cover of snow layers on half of a slope of snow
/// blocks, made ground, written to `MASSIF_SEAM_WORLD`.
#[test]
fn seam_world_for_the_game() {
    let Ok(out) = std::env::var("MASSIF_SEAM_WORLD") else { return };
    let mut world = generate(&GenParams { tiles_x: 1, tiles_z: 1, landform: Landform::Hills, seed: 3, ..GenParams::default() });
    world.meta.ores.on = false;
    let grass = world.registry.terrain_by_name("Grass").unwrap();
    let mut c = CoverDef::new("Snow Layer", [240, 240, 250], &[("minecraft:snow[layers=8]", 1)], 1.0);
    (c.soil_only, c.height, c.smooth) = (false, [1, 1], true);
    let layer = world.registry.add_cover(c);
    let pos = world.dims[0].ground().positions().next().unwrap();
    let (ox, _) = pos.origin();
    let height = |x: i32| 60.2 + 0.23 * (x - ox) as f32;
    let tile = world.dims[0].ground_mut().tile_mut(pos).unwrap();
    for i in 0..massif_core::TILE_AREA {
        tile.top.set(i, height(ox + (i % 128) as i32));
        tile.fluid.set(i, massif_core::NO_FLUID);
        tile.terrain.set(i, grass.0);
        tile.cover.set(i, if i / 128 < 64 { layer } else { 0 });
        tile.objects.set(i, 0);
    }
    let mods = HashMap::new();
    let target = Target::release("1.20.1").unwrap();
    let vanilla = |id: &str| id.strip_prefix("minecraft:").is_some_and(|s| target.has_block(s));
    let known = massif_core::shapes::Known { vanilla: &vanilla, mods: &mods, families: massif_core::block_families::none() };
    let found: Vec<_> = massif_core::surface_layers::surface_covers(&world.registry, &known).into_iter().filter(|c| c.cover == layer).collect();
    let g = massif_core::surface_layers::to_ground(&world.dims[0], &world.meta, &world.registry, &found);
    (world.dims[0], world.meta, world.registry) = (g.dimension, g.meta, g.registry);
    // The bare half of snow blocks too, so that both lay snow's layers.
    let snow = (world.registry.terrains.len() - 1) as u16;
    let tile = world.dims[0].ground_mut().tile_mut(pos).unwrap();
    for i in 64 * 128..massif_core::TILE_AREA {
        tile.terrain.set(i, snow);
    }
    massif_format::save(&world.snapshot(), Path::new(&out)).unwrap();
    eprintln!("columns across the border, as x,z: {}", (1..127).step_by(5).map(|x| format!("{},{} {},{}", ox + x, pos.origin().1 + 63, ox + x, pos.origin().1 + 64)).collect::<Vec<_>>().join(" "));
}

/// A part of the map taken out as a schematic holds, block for block, what
/// the world's export writes in those columns, oaks across two tiles and
/// their water included; the columns the selection leaves out are air;
/// written and read back, it holds the same blocks.
#[test]
fn selections_are_extracted_as_the_export_writes_them() {
    use massif_anvil::extract::{Bottom, ExtractOptions, extract};
    use massif_core::coords::BlockRect;
    use massif_core::selection::{Selection, Shape, lets};
    let mut w = generate(&GenParams { tiles_x: 4, tiles_z: 2, landform: Landform::Hills, seed: 7, ..GenParams::default() });
    let k = w.registry.objects.len() as u32;
    w.registry.objects.push(little_oak());
    let mut layer = ObjectLayerDef::new("Oaks", &[k], &w.registry);
    (layer.spacing, layer.density, layer.soil_only) = (12, 1.0, false);
    let n = w.registry.add_object_layer(layer);
    let mut h = History::default();
    h.begin("oaks", 0);
    {
        let mut e = h.edit(&mut w, 0);
        ops::set_height(&mut e, &hard(40.0), 128.0, -40.0, 90.0, Surface::Top);
        ops::paint_objects(&mut e, &hard(30.0), 128.0, -40.0, n, 1);
    }
    h.commit();
    let snapshot = w.snapshot();
    let target = Target::release("1.21.11").unwrap();
    let dir = temp_dir("extract");
    export(&snapshot, &dir, &ExportOptions { target: target.clone(), ..ExportOptions::default() }, &Progress::default()).unwrap();
    let mut r = Reader::new(&dir);

    let rect = BlockRect::new(100, -75, 160, -5);
    let selection = Selection::shape(&Shape::Ellipse(rect));
    let options = ExtractOptions { dimension: 0, target, mod_blocks: Default::default(), families: Default::default(), bottom: Bottom::BelowGround(6), objects: true, structures: true, biomes: true };
    let t = std::time::Instant::now();
    let got = extract(&snapshot, &selection, &options, &Progress::default()).unwrap();
    eprintln!("extracted {:?} in {:?}", got.volume.size, t.elapsed());
    let v = &got.volume;
    let [sw, sh, sl] = v.size.map(|s| s as usize);
    assert!((56..=60).contains(&sw) && (66..=70).contains(&sl), "{sw} × {sl}");
    let rect = BlockRect::new(got.corner[0], got.corner[2], got.corner[0] + sw as i32, got.corner[2] + sl as i32);
    assert_eq!(got.corner[1], got.lowest_ground - 6);
    let trees: usize = got.objects.iter().map(|o| o.count).sum();
    assert!(trees >= 4 && got.objects.iter().all(|o| o.layer == "Oaks" && o.object == "Little oak"), "{:?}", got.objects);
    let mut seen = 0;
    for z in 0..sl {
        for x in 0..sw {
            let (wx, wz) = (rect.x0 + x as i32, rect.z0 + z as i32);
            let inside = lets(selection.get(wx, wz), wx, wz);
            for y in 0..sh {
                let state = &v.palette[v.blocks[x + z * sw + y * sw * sl] as usize];
                if !inside {
                    assert_eq!(state, "minecraft:air", "({wx}, {wz}) is not selected");
                    continue;
                }
                let wy = got.corner[1] + y as i32;
                let want = r.state(wx, wy, wz);
                assert!(same_state(state, &want), "({wx}, {wy}, {wz}): the schematic holds {state}, the export {want}");
                seen += 1;
            }
            // Above the box, nothing.
            if inside {
                assert_eq!(r.block(wx, got.corner[1] + sh as i32, wz), "minecraft:air");
            }
        }
    }
    assert!(seen > 2000 * sh);
    // Its leaves reach the top of the box.
    assert!(v.palette.iter().any(|s| s.starts_with("minecraft:oak_leaves")));
    for format in [massif_objects::write::Format::Sponge3, massif_objects::write::Format::Sponge2, massif_objects::write::Format::Litematic] {
        let bytes = massif_objects::write::write(v, format).unwrap();
        let back = massif_objects::read_bytes("x", &bytes).unwrap();
        assert_eq!(back.object.count(), v.count(), "{format:?}");
        assert_eq!(back.object.size.map(|s| s as usize), [sw, sh, sl], "{format:?}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The height of the land's surface in column `(x, z)` as exported: the
/// top of its highest block, a block of layers as high as its layers.
fn surface_at(r: &mut Reader, x: i32, z: i32, from: i32) -> f32 {
    for y in (0..from).rev() {
        let s = r.state(x, y, z);
        if s.starts_with("minecraft:air") {
            continue;
        }
        let n = s.split(['|', ',', '[', ']']).find_map(|p| p.strip_prefix("layers=")).and_then(|n| n.parse::<f32>().ok());
        return y as f32 + n.map_or(1.0, |n| n / 8.0);
    }
    f32::NAN
}

/// Testers (Alexei, Jack): a slope smoothed with Conquest's grass layers
/// showed bands. On a ramp, the surface as exported follows the land's
/// height to the nearest eighth and rises one eighth at a time.
#[test]
fn a_layered_slope_rises_by_eighths_with_no_bands() {
    let mut world = generate(&GenParams { tiles_x: 1, tiles_z: 1, landform: Landform::Hills, seed: 3, ..GenParams::default() });
    world.meta.ores.on = false;
    world.meta.smooth.on = true;
    let grass = world.registry.terrain_by_name("Grass").unwrap();
    let snow = {
        use massif_core::registry::{Mix, Stratum, TerrainDef};
        let reg = &mut world.registry;
        let b = reg.intern_block("minecraft:snow_block", [250, 250, 250]);
        reg.terrains.push(TerrainDef { name: "Deep snow".into(), group: "Test".into(), color: [250, 250, 250], strata: vec![Stratum { blocks: vec![(b, 1)], depth: (3, 5), mix: Mix::Grain }], submerged_top: None, biome_hint: None });
        TerrainId((reg.terrains.len() - 1) as u16)
    };
    let pos = world.dims[0].ground().positions().next().unwrap();
    let (ox, oz) = pos.origin();
    // Rows of ramps: 1 block over 20 columns, then 0.37 of a block a
    // column (a steep one under snow), then a ramp across both axes.
    let height = |x: i32, z: i32| match z {
        ..40 => 61.03 + 0.05 * x as f32,
        40..60 => 50.2 + 0.37 * (x as f32 * 0.5),
        60..80 => 40.2 + 0.37 * x as f32,
        _ => 58.0 + 0.031 * x as f32 + 0.047 * (z - 80) as f32,
    };
    let tile = world.dims[0].ground_mut().tile_mut(pos).unwrap();
    for i in 0..massif_core::TILE_AREA {
        let (x, z) = ((i % 128) as i32, (i / 128) as i32);
        tile.top.set(i, height(x, z));
        tile.fluid.set(i, massif_core::NO_FLUID);
        tile.terrain.set(i, if (60..80).contains(&z) { snow.0 } else { grass.0 });
        tile.cover.set(i, 0);
        tile.objects.set(i, 0);
    }
    let mods: HashMap<String, Vec<String>> = [("conquest:grass_block_layer", vec!["layers".to_owned()])].into_iter().map(|(k, v)| (k.to_owned(), v)).collect();
    let families = massif_core::block_families::BlockFamilies::from_recipes([("minecraft:grass_block", "conquest:grass_block_layer")], &|_: &str| None);
    let options = ExportOptions { target: Target::release("1.20.1").unwrap(), mod_blocks: std::sync::Arc::new(mods), families: std::sync::Arc::new(families), ..ExportOptions::default() };
    // MASSIF_LAYERS_KEEP=<dir>: the export kept there, with the blocks
    // of the slope's surface listed in probes.txt (x y z state), for the
    // game to confirm.
    let keep = std::env::var_os("MASSIF_LAYERS_KEEP").map(PathBuf::from);
    let dir = keep.clone().unwrap_or_else(|| temp_dir("layered-slope"));
    export(&world.snapshot(), &dir, &options, &Progress::default()).unwrap();
    let mut r = Reader::new(&dir);
    let (mut worst, mut worst_jump, mut report) = (0f32, 0f32, String::new());
    for z in [10, 50, 70, 100] {
        let mut last: Option<f32> = None;
        for x in 2..126 {
            let h = height(x, z);
            let s = surface_at(&mut r, ox + x, oz + z, 90);
            let off = (s - h).abs();
            if off > worst {
                worst = off;
            }
            if let Some(l) = last {
                let step = (s - l) - (h - height(x - 1, z));
                worst_jump = worst_jump.max(step.abs());
            }
            if std::env::var("MASSIF_LAYERS_PROFILE").is_ok() {
                report.push_str(&format!("z {z} x {x}: h {h:.3} surface {s:.3} off {:+.3}\n", s - h));
            }
            last = Some(s);
        }
    }
    // The sides of whole blocks that show on the slope (beside air, water
    // or fewer than eight layers), along it, per hundred columns: the
    // bands testers saw at every whole block.
    let full = |s: &str| !s.starts_with("minecraft:air") && !s.starts_with("minecraft:water") && !s.contains("layers=");
    let open = |s: &str| s.starts_with("minecraft:air") || s.starts_with("minecraft:water") || (s.contains("layers=") && !s.contains("layers=8"));
    let (mut faces, mut columns) = (0usize, 0usize);
    for z in [10, 50, 70, 100] {
        for x in 2..126 {
            columns += 1;
            let top = height(x, z).floor() as i32;
            for y in top - 2..=top + 1 {
                if full(&r.state(ox + x, y, oz + z)) {
                    faces += [-1, 1].iter().filter(|&&d| open(&r.state(ox + x + d, y, oz + z))).count();
                }
            }
        }
    }
    eprint!("{report}");
    eprintln!("worst offset {worst:.3}, worst jump beyond the slope {worst_jump:.3}, sides of whole blocks showing {:.1} per 100 columns", faces as f32 * 100.0 / columns as f32);
    let snowy = (40..80).any(|x| r.state(ox + x, height(x, 70) as i32, oz + 70).starts_with("minecraft:snow|"));
    if keep.is_some() {
        let mut probes = String::new();
        for z in [10, 50, 70].into_iter().chain(84..100) {
            for x in 2..126 {
                let top = height(x, z).floor() as i32;
                for y in top - 2..=top + 1 {
                    let s = r.state(ox + x, y, oz + z);
                    let (name, props) = s.split_once('|').unwrap_or((&s, ""));
                    let state = if props.is_empty() { name.to_owned() } else { format!("{name}[{props}]") };
                    probes.push_str(&format!("{} {y} {} {state}\n", ox + x, oz + z));
                }
            }
        }
        std::fs::write(dir.join("probes.txt"), probes).unwrap();
    } else {
        std::fs::remove_dir_all(&dir).unwrap();
    }
    assert!(snowy, "the steep ramp under snow is of snow layers");
    // To the nearest eighth, and never more than an eighth past the land's
    // own rise from one column to the next.
    assert!(worst <= 1.0 / 16.0 + 3e-3, "the surface is off the land by {worst} blocks");
    assert!(worst_jump <= 1.0 / 8.0 + 3e-3, "the surface jumps {worst_jump} blocks past the slope");
    assert_eq!(faces, 0, "no side of a whole block shows on the slope");
}

/// Water Levels (water to an eighth of a block, written whole for the mod)
/// on a bank smoothed by eighths (Conquest's limestone slabs, which may be
/// waterlogged): a piece in the block the pond's surface lies in is
/// waterlogged where the water stands over it, dry where it stands over the
/// water, and the game's flow takes none of that water away.
#[test]
fn a_layered_bank_under_water_of_eighths_is_waterlogged() {
    struct Round;
    impl massif_anvil::hooks::ChunkHook for Round {
        fn name(&self) -> &str {
            "round"
        }
        fn round_water_up(&self) -> bool {
            true
        }
        fn chunk(&self, _: &massif_anvil::hooks::ChunkView) -> Result<Vec<(String, massif_anvil::hooks::Tag)>, String> {
            Ok(Vec::new())
        }
    }
    let mut world = generate(&GenParams { tiles_x: 1, tiles_z: 1, landform: Landform::Hills, seed: 3, ..GenParams::default() });
    world.meta.ores.on = false;
    world.meta.smooth.on = true;
    let stone = {
        use massif_core::registry::{Mix, Stratum, TerrainDef};
        let reg = &mut world.registry;
        let b = reg.intern_block("minecraft:stone", [128, 128, 128]);
        reg.terrains.push(TerrainDef { name: "Limestone".into(), group: "Test".into(), color: [128, 128, 128], strata: vec![Stratum { blocks: vec![(b, 1)], depth: (3, 5), mix: Mix::Grain }], submerged_top: None, biome_hint: None });
        TerrainId((reg.terrains.len() - 1) as u16)
    };
    let pos = world.dims[0].ground().positions().next().unwrap();
    let (ox, oz) = pos.origin();
    // A pond whose surface is at 62 and six eighths, two blocks deep, then
    // a bank rising from 62.3 by a tenth of a block a column.
    let height = |x: i32| if x < 10 { 60.0 } else { 62.2 + 0.1 * (x - 9) as f32 };
    let tile = world.dims[0].ground_mut().tile_mut(pos).unwrap();
    for i in 0..massif_core::TILE_AREA {
        tile.top.set(i, height((i % 128) as i32).min(66.0));
        tile.fluid.set(i, 62);
        tile.fluid_eighths.set(i, 6);
        tile.terrain.set(i, stone.0);
        tile.cover.set(i, 0);
        tile.objects.set(i, 0);
    }
    let mods: HashMap<String, Vec<String>> = [("conquest:limestone_slab", vec!["layers".to_owned(), "type".to_owned(), "waterlogged".to_owned()])].into_iter().map(|(k, v)| (k.to_owned(), v)).collect();
    let families = massif_core::block_families::BlockFamilies::from_recipes([("minecraft:stone", "conquest:limestone_slab")], &|id: &str| (id == "minecraft:stone").then(|| "Limestone".to_owned()));
    let options = ExportOptions { target: Target::release("1.20.1").unwrap(), mod_blocks: std::sync::Arc::new(mods), families: std::sync::Arc::new(families), hooks: massif_anvil::hooks::Hooks(vec![std::sync::Arc::new(Round)]), ..ExportOptions::default() };
    let dir = temp_dir("layered-bank");
    export(&world.snapshot(), &dir, &options, &Progress::default()).unwrap();
    let mut r = Reader::new(&dir);
    let z = oz + 20;
    let mut seen = String::new();
    for x in 10..17 {
        let h = height(x);
        let s = r.state(ox + x, 62, z);
        seen.push_str(&format!("x {x}: h {h:.2}, block 62 {s}\n"));
    }
    eprint!("{seen}");
    assert!(r.block(ox + 5, 62, z) == "minecraft:water", "the pond's top block is water");
    for x in 10..17 {
        let h = height(x);
        let s = r.state(ox + x, 62, z);
        let n = s.split(['|', ',']).find_map(|p| p.strip_prefix("layers=")).and_then(|n| n.parse::<u8>().ok()).unwrap_or_else(|| panic!("layers in the bank's block at {x}: {s}"));
        assert_eq!(n, ((h - 62.0) * 8.0).round() as u8, "its height at {x}");
    }
    // The reader leaves out whether a block is waterlogged: the states
    // written say it (the bank's heights come again dry higher up, but no
    // piece over the water's six eighths is ever waterlogged).
    let states = palette_set(&dir);
    let slab = |n: u8, wet: bool| format!("conquest:limestone_slab[layers={n},type=bottom,waterlogged={wet}]");
    for n in 2..=7 {
        assert_eq!(states.contains(&slab(n, true)), n < 6, "{n} eighths under the water's six: waterlogged; {states:?}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Cover steep terrain, as WorldPainter's: a cliff's columns are their
/// terrain (its last layer, dirt under grass) down to the lowest column
/// beside them, not the stone under the terrain's top layers; across the
/// edge of a tile too. Off, the export is what it was.
#[test]
fn cover_steep_terrain_paints_the_cliffs() {
    let mut w = World::new(massif_core::world::WorldMeta::default());
    w.meta.ores.on = false;
    let grass = w.registry.terrain_by_name("Grass").unwrap();
    for z in 0..2 {
        for x in 0..2 {
            w.dims[0].ground_mut().insert(TilePos::new(x, z), massif_core::tile::Tile::ground(64.0, grass.0, massif_core::NO_FLUID));
        }
    }
    // A plateau at 100 whose east cliff is the last column of the first
    // tile, x = 127.
    let mut h = History::default();
    h.begin("plateau", 0);
    ops::set_height(&mut h.edit(&mut w, 0), &hard(12.0), 116.0, 64.0, 100.0, Surface::Top);
    h.commit();
    let top = |w: &World, x: i32| ops::height_at(&w.dims[0], 0, x, 64, Surface::Top).unwrap();
    let east = (100..140).filter(|&x| top(&w, x) > 99.0).max().unwrap();
    let west = (100..140).filter(|&x| top(&w, x) > 99.0).min().unwrap();
    assert_eq!((east, top(&w, east + 1)), (127, 64.0), "the cliff on the tile's edge");
    let blocks = |w: &mut World, name: &str| {
        let dir = temp_dir(name);
        export(&w.snapshot(), &dir, &ExportOptions::default(), &Progress::default()).unwrap();
        let mut r = Reader::new(&dir);
        let got: Vec<String> = [(east, 70), (east, 64), (east, 63), (west, 80), (116, 70), (116, 99), (116, 98)].iter().map(|&(x, y)| r.block(x, y, 64)).collect();
        let _ = std::fs::remove_dir_all(&dir);
        got
    };
    let off = blocks(&mut w, "steep-off");
    assert_eq!(off, ["minecraft:stone", "minecraft:stone", "minecraft:stone", "minecraft:stone", "minecraft:stone", "minecraft:grass_block", "minecraft:dirt"]);
    w.meta.cover_steep = true;
    let on = blocks(&mut w, "steep-on");
    // The cliffs' faces dirt down to the ground beside them (its top block
    // at 63), the plateau's middle as before.
    assert_eq!(on, ["minecraft:dirt", "minecraft:dirt", "minecraft:stone", "minecraft:dirt", "minecraft:stone", "minecraft:grass_block", "minecraft:dirt"]);
}

/// Cover steep terrain for any terrain, as WorldPainter's: a plateau of a
/// terrain of one block (Jack's Blue Schist, here blue terracotta) is that
/// block down its cliffs to the ground beside them, stone without it.
#[test]
fn cover_steep_terrain_paints_any_terrain() {
    let mut w = World::new(massif_core::world::WorldMeta::default());
    w.meta.ores.on = false;
    let block = w.registry.intern_block("minecraft:blue_terracotta", [74, 60, 91]);
    w.registry.terrains.push(massif_core::registry::TerrainDef {
        name: "Blue Schist".into(),
        group: "Blocks".into(),
        color: [74, 60, 91],
        strata: vec![massif_core::registry::Stratum { blocks: vec![(block, 1)], depth: (3, 5), mix: Default::default() }],
        submerged_top: None,
        biome_hint: None,
    });
    let schist = massif_core::TerrainId((w.registry.terrains.len() - 1) as u16);
    w.dims[0].ground_mut().insert(TilePos::new(0, 0), massif_core::tile::Tile::ground(64.0, schist.0, massif_core::NO_FLUID));
    let mut h = History::default();
    h.begin("plateau", 0);
    ops::set_height(&mut h.edit(&mut w, 0), &hard(12.0), 64.0, 64.0, 100.0, Surface::Top);
    h.commit();
    let top = |w: &World, x: i32| ops::height_at(&w.dims[0], 0, x, 64, Surface::Top).unwrap();
    let east = (60..90).filter(|&x| top(&w, x) > 99.0).max().unwrap();
    let blocks = |w: &mut World, name: &str| {
        let dir = temp_dir(name);
        export(&w.snapshot(), &dir, &ExportOptions::default(), &Progress::default()).unwrap();
        let mut r = Reader::new(&dir);
        let got: Vec<String> = [(east, 99), (east, 80), (east, 64), (east, 63), (64, 80)].iter().map(|&(x, y)| r.block(x, y, 64)).collect();
        let _ = std::fs::remove_dir_all(&dir);
        got
    };
    let blue = "minecraft:blue_terracotta";
    assert_eq!(blocks(&mut w, "steep-any-off"), [blue, "minecraft:stone", "minecraft:stone", "minecraft:stone", "minecraft:stone"]);
    w.meta.cover_steep = true;
    assert_eq!(blocks(&mut w, "steep-any-on"), [blue, blue, blue, "minecraft:stone", "minecraft:stone"]);
}
