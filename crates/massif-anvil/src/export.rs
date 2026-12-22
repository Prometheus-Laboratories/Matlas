//! Exporting a dimension as a Minecraft Java world folder.

use crate::chunk::{ExportContext, Scratch, build_chunk, tile_placements};
use crate::level_dat::{Difficulty, GameMode, LevelSettings, Surroundings, WorldBorder, world_files};
use crate::region::{Compressor, RegionBuilder};
use crate::version::{Era, Target};
use massif_core::TilePos;
use massif_core::compose::TileStack;
use massif_core::world::World;
use rayon::prelude::*;
use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// A region file covers 4×4 tiles (512×512 blocks).
const TILES_PER_REGION: i32 = 4;
/// A tile covers 8×8 chunks.
const CHUNKS_PER_TILE: usize = 8;

#[derive(Debug, thiserror::Error)]
pub enum ExportError {
    #[error("{0}")]
    Io(#[from] io::Error),
    #[error("{} already exists and is not empty", .0.display())]
    Exists(PathBuf),
    #[error("the export was cancelled")]
    Cancelled,
    #[error("{0}")]
    Hook(String),
    #[error("this world cannot be exported: {0}")]
    Unsupported(String),
    #[error("the map is empty: there is nothing to export")]
    Empty,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ExportOptions {
    /// Index of the dimension to export.
    pub dimension: usize,
    /// World name shown in Minecraft; defaults to the world's own name.
    pub level_name: Option<String>,
    pub game_mode: GameMode,
    pub allow_commands: bool,
    pub surroundings: Surroundings,
    pub generate_structures: bool,
    /// Replace an existing export in the target folder. Region files already
    /// there are deleted first; everything else is left alone.
    pub overwrite: bool,
    /// zlib level for chunk data (1 = fastest, 9 = smallest).
    pub compression: u32,
    pub difficulty: Difficulty,
    pub hardcore: bool,
    pub border: WorldBorder,
    /// Data packs (folders or zip files) copied into the world and enabled.
    pub datapacks: Vec<PathBuf>,
    /// The game rules, the weather and the time of day.
    pub rules: massif_core::rules::GameRules,
    /// Where players appear; `None`: the world's own spawn point.
    pub spawn: Option<[i32; 3]>,
    /// Only export the tiles in this rectangle (inclusive), for a quick test.
    pub area: Option<(TilePos, TilePos)>,
    /// Only export the tiles the dimension's selection holds (all of the
    /// map when it has none), for testing a part of it.
    pub selection_only: bool,
    /// Only export these region files, by their coordinates (`r.x.z.mca`),
    /// for testing whole regions.
    pub regions: Option<std::collections::BTreeSet<(i32, i32)>>,
    /// Only export these tiles: what changed of a map, sent again
    /// (Minecraft's live link). Each is written as an export of the whole
    /// map writes it, the objects of its neighbours included, when the
    /// water is not settled.
    pub tiles: Option<std::collections::BTreeSet<TilePos>>,
    /// Settle the water so that the game leaves it as it is (see
    /// [`massif_core::water::steady_of`]): off, it is written as the map
    /// holds it, and a part of the map is written without reading the
    /// tiles around it, ten times as fast.
    pub settle_water: bool,
    /// The version of Minecraft the world is written for.
    pub target: Target,
    /// The blocks of the mods read, by id, with the names of their
    /// properties: Smooth terrain's partial blocks are found among them and
    /// the game's.
    pub mod_blocks: std::sync::Arc<std::collections::HashMap<String, Vec<String>>>,
    /// The shapes the mods' recipes link to full blocks: Smooth terrain
    /// finds a block's layers and slabs among them too.
    pub families: std::sync::Arc<massif_core::block_families::BlockFamilies>,
    /// Code run on every chunk written (the extensions' export hooks):
    /// only for the versions that store chunks as 1.18 does.
    pub hooks: crate::hooks::Hooks,
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self {
            dimension: 0,
            level_name: None,
            game_mode: GameMode::Creative,
            allow_commands: true,
            surroundings: Surroundings::Vanilla,
            generate_structures: true,
            overwrite: false,
            compression: 3,
            difficulty: Difficulty::Normal,
            hardcore: false,
            border: WorldBorder::default(),
            datapacks: Vec::new(),
            rules: Default::default(),
            spawn: None,
            area: None,
            selection_only: false,
            regions: None,
            tiles: None,
            settle_water: true,
            target: Target::default(),
            mod_blocks: Default::default(),
            families: Default::default(),
            hooks: Default::default(),
        }
    }
}

/// Shared progress and cancellation state of a running export.
#[derive(Debug, Default)]
pub struct Progress {
    /// Tiles exported so far.
    pub done: AtomicUsize,
    /// Tiles to export.
    pub total: AtomicUsize,
    pub cancel: AtomicBool,
}

impl Progress {
    pub fn fraction(&self) -> f32 {
        let total = self.total.load(Ordering::Relaxed);
        if total == 0 {
            0.0
        } else {
            self.done.load(Ordering::Relaxed) as f32 / total as f32
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ExportStats {
    pub regions: usize,
    pub chunks: usize,
    pub bytes: u64,
    pub elapsed: Duration,
    /// The tiles written.
    pub tiles: Vec<TilePos>,
}

fn dir_is_empty(dir: &Path) -> io::Result<bool> {
    match std::fs::read_dir(dir) {
        Ok(mut entries) => Ok(entries.next().is_none()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(true),
        Err(e) => Err(e),
    }
}

/// Export one dimension of `world` to the world folder `dir`.
///
/// Reads tiles through [`massif_core::Level::view`], so it works on a live
/// world as well as on a snapshot; pass a snapshot to export in the
/// background while editing continues.
pub fn export(
    world: &World,
    dir: &Path,
    options: &ExportOptions,
    progress: &Progress,
) -> Result<ExportStats, ExportError> {
    let started = Instant::now();
    // The streams painted are made into the land, its water and its bed's
    // terrain on a copy: the map keeps only their layer.
    let baked;
    let world = if world.dims.get(options.dimension).is_some() && massif_core::streams::live(&world.registry.streams) {
        let mut copy = world.clone();
        massif_core::streams::bake(&mut copy.dims[options.dimension], &world.registry.streams);
        baked = copy;
        &baked
    } else {
        world
    };
    let dim = world
        .dims
        .get(options.dimension)
        .ok_or_else(|| ExportError::Unsupported("no such dimension".into()))?;
    let mut ctx = ExportContext::with_mods(world, dim, &options.target, &options.mod_blocks, &options.families).map_err(ExportError::Unsupported)?;
    let hooks = !options.hooks.is_empty() && options.target.era() == Era::Modern;
    ctx.round_water_up = hooks && options.hooks.round_water_up();

    // Group the map's tiles by region file.
    let mut regions: HashMap<(i32, i32), Vec<TilePos>> = HashMap::new();
    let in_area = |p: TilePos| options.area.is_none_or(|(lo, hi)| p.x >= lo.x && p.x <= hi.x && p.z >= lo.z && p.z <= hi.z);
    let selected = options.selection_only.then_some(dim.selection.as_deref()).flatten();
    let in_selection = |p: TilePos| selected.is_none_or(|s| s.tile(p).is_some());
    let in_tiles = |p: TilePos| options.tiles.as_ref().is_none_or(|t| t.contains(&p));
    for pos in dim.ground().positions().filter(|p| in_area(*p) && in_selection(*p) && in_tiles(*p)) {
        let key = (
            pos.x.div_euclid(TILES_PER_REGION),
            pos.z.div_euclid(TILES_PER_REGION),
        );
        if options.regions.as_ref().is_none_or(|only| only.contains(&key)) {
            regions.entry(key).or_default().push(pos);
        }
    }
    if regions.is_empty() {
        return Err(ExportError::Empty);
    }
    let total: usize = regions.values().map(Vec::len).sum();
    // The water of the tiles that need it settled, so that the game leaves
    // it as it is, the tiles agreeing along their seams: of the whole map,
    // or, for a part of it, of the tiles it writes and those around them
    // that their water depends on (a test of a few tiles of a huge map
    // starts at once, and writes them as the whole map's export would).
    let steady = options.settle_water && !world.meta.lava && std::env::var_os("MASSIF_NO_STEADY").is_none();
    let part = options.area.is_some() || options.regions.is_some() || selected.is_some() || options.tiles.is_some();
    let around: Vec<TilePos> = if !steady {
        Vec::new()
    } else if part {
        let reach = massif_core::water::SEAM_ROUNDS;
        let ground = dim.ground();
        let near: HashSet<TilePos> = regions.values().flatten().flat_map(|p| (-reach..=reach).flat_map(move |dz| (-reach..=reach).map(move |dx| p.offset(dx, dz)))).filter(|&p| ground.contains(p)).collect();
        near.into_iter().collect()
    } else {
        dim.ground().positions().collect()
    };
    // The water counts in the progress, tile for tile, so that it moves
    // from the start.
    progress.done.store(0, Ordering::Relaxed);
    progress.total.store(total + around.len(), Ordering::Relaxed);

    if !dir_is_empty(dir)? && !options.overwrite {
        return Err(ExportError::Exists(dir.to_owned()));
    }
    let region_dir = dir.join(options.target.region_dir());
    std::fs::create_dir_all(&region_dir)?;
    if options.overwrite {
        for entry in std::fs::read_dir(&region_dir)? {
            let path = entry?.path();
            if path.extension().is_some_and(|e| e == "mca") {
                std::fs::remove_file(path)?;
            }
        }
        // The entities of the export before, which stood on its land.
        if let Ok(read) = std::fs::read_dir(dir.join(entity_dir(&options.target))) {
            for entry in read {
                let path = entry?.path();
                if path.extension().is_some_and(|e| e == "mca") {
                    std::fs::remove_file(path)?;
                }
            }
        }
    }

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    let timestamp = now.as_secs() as u32;
    let chunks = AtomicUsize::new(0);
    let bytes = AtomicU64::new(0);
    let level = options.compression.clamp(1, 9);

    let mut written: Vec<TilePos> = regions.values().flatten().copied().collect();
    written.sort_unstable_by_key(|p| (p.z, p.x));
    let regions: Vec<((i32, i32), Vec<TilePos>)> = regions.into_iter().collect();
    let settled = if steady {
        let planner = if part { massif_core::water::Planner::within(dim, &around) } else { massif_core::water::Planner::new(dim) };
        // Each tile counted once its water is worked out, or passed over.
        let counted = AtomicUsize::new(0);
        let step = || {
            if counted.fetch_add(1, Ordering::Relaxed) < around.len() {
                progress.done.fetch_add(1, Ordering::Relaxed);
            }
            !progress.cancel.load(Ordering::Relaxed)
        };
        let settled = massif_core::water::steady_of(dim, &planner, &around, &step).ok_or(ExportError::Cancelled)?;
        progress.done.store(around.len(), Ordering::Relaxed);
        settled
    } else {
        HashMap::new()
    };
    regions
        .par_iter()
        .try_for_each(|((rx, rz), tiles)| -> Result<(), ExportError> {
            // The objects of the tiles within their reach of each tile:
            // those of the region's edges stand on its neighbours too.
            let ring = (ctx.reach + 127) / 128;
            let placed: HashMap<TilePos, Vec<massif_core::objects::Placement>> = if ctx.reach > 0 {
                let near: HashSet<TilePos> = tiles
                    .iter()
                    .flat_map(|p| (p.z - ring..=p.z + ring).flat_map(move |tz| (p.x - ring..=p.x + ring).map(move |tx| TilePos::new(tx, tz))))
                    .collect();
                near.into_par_iter().map(|t| (t, tile_placements(&ctx, world, dim, t))).collect()
            } else {
                HashMap::new()
            };
            // The region's tiles side by side, each its chunks built and
            // compressed: the threads that ran out of regions help with
            // those left, whatever their size.
            let records: Vec<Vec<(usize, usize, Vec<u8>)>> = tiles
                .par_iter()
                .map_init(
                    || (Scratch::new(&ctx), Compressor::new(level)),
                    |(scratch, compressor), &pos| -> Result<Vec<(usize, usize, Vec<u8>)>, ExportError> {
                        if progress.cancel.load(Ordering::Relaxed) {
                            return Err(ExportError::Cancelled);
                        }
                        let Some(stack) = TileStack::new(dim, pos, true) else {
                            return Ok(Vec::new());
                        };
                        let mut objects = Vec::new();
                        if ctx.reach > 0 {
                            let area = pos.rect().expand(ctx.reach);
                            for tz in pos.z - ring..=pos.z + ring {
                                for tx in pos.x - ring..=pos.x + ring {
                                    if let Some(here) = placed.get(&TilePos::new(tx, tz)) {
                                        objects.extend(here.iter().filter(|p| area.x0 <= p.x && p.x < area.x1 && area.z0 <= p.z && p.z < area.z1).copied());
                                    }
                                }
                            }
                            objects.sort_unstable_by_key(|p| (p.layer, p.x, p.z));
                        }
                        scratch.lay_ores(&ctx, &stack, pos);
                        let steady: &[massif_core::water::Steady] = settled.get(&pos).map_or(&[], |s| s.as_slice());
                        let slabs = massif_core::shapes::plan_tile(dim, &world.meta.smooth, pos);
                        let caves = crate::chunk::CaveWork::of(world, dim, pos, true);
                        let mut out = Vec::with_capacity(CHUNKS_PER_TILE * CHUNKS_PER_TILE);
                        for cz in 0..CHUNKS_PER_TILE {
                            for cx in 0..CHUNKS_PER_TILE {
                                let mut nbt = build_chunk(&ctx, &stack, pos, cx, cz, &objects, steady, &slabs, &caves, scratch);
                                if hooks {
                                    let view = crate::hooks::ChunkView::of(&ctx, &stack, pos, cx, cz, scratch.chunk());
                                    options.hooks.apply(&view, &mut nbt).map_err(ExportError::Hook)?;
                                }
                                let chunk_x = pos.x * CHUNKS_PER_TILE as i32 + cx as i32;
                                let chunk_z = pos.z * CHUNKS_PER_TILE as i32 + cz as i32;
                                out.push((chunk_x.rem_euclid(32) as usize, chunk_z.rem_euclid(32) as usize, compressor.record(&nbt)?));
                            }
                        }
                        progress.done.fetch_add(1, Ordering::Relaxed);
                        Ok(out)
                    },
                )
                .collect::<Result<_, _>>()?;
            let mut region = RegionBuilder::new();
            for (x, z, record) in records.into_iter().flatten() {
                region.put_record(x, z, record);
            }
            let path = region_dir.join(format!("r.{rx}.{rz}.mca"));
            // Whole or not at all: a full disk leaves a region file of the
            // export before, never half of one. Not synced, as the
            // export can be made again.
            let written = massif_core::atomic::write_with(&path, false, |out| region.write(out, timestamp))?;
            bytes.fetch_add(written, Ordering::Relaxed);
            chunks.fetch_add(region.chunk_count(), Ordering::Relaxed);
            // The structures' villagers and animals: from 1.17, in files of
            // their own beside the region's.
            if ctx.has_structures() && options.target.data_version >= crate::chunk::ENTITY_FILES {
                let mut entities = RegionBuilder::new();
                for pos in tiles {
                    for cz in 0..CHUNKS_PER_TILE as i32 {
                        for cx in 0..CHUNKS_PER_TILE as i32 {
                            let (ox, oz) = pos.origin();
                            let (x0, z0) = (ox + cx * 16, oz + cz * 16);
                            let list = ctx.entities(x0, z0);
                            if list.is_empty() {
                                continue;
                            }
                            let nbt = crate::chunk::entity_chunk(&ctx, &list, x0 >> 4, z0 >> 4);
                            entities.put((x0 >> 4).rem_euclid(32) as usize, (z0 >> 4).rem_euclid(32) as usize, &nbt, level)?;
                        }
                    }
                }
                if entities.chunk_count() > 0 {
                    let dir = dir.join(entity_dir(&options.target));
                    std::fs::create_dir_all(&dir)?;
                    massif_core::atomic::write_with(&dir.join(format!("r.{rx}.{rz}.mca")), false, |out| entities.write(out, timestamp))?;
                }
            }
            Ok(())
        })?;

    // Data packs: copied into the world's datapacks folder and enabled.
    let mut packs = Vec::new();
    if !options.datapacks.is_empty() {
        let target = dir.join("datapacks");
        std::fs::create_dir_all(&target)?;
        for pack in &options.datapacks {
            let Some(name) = pack.file_name() else { continue };
            copy_recursively(pack, &target.join(name))?;
            packs.push(format!("file/{}", name.to_string_lossy()));
        }
    }
    // Build limits past the game's own: a data pack gives the world that
    // height.
    if let Some(name) = height_pack(dir, &options.target, ctx.min_y, ctx.max_y)? {
        packs.push(name);
    }
    let settings = LevelSettings {
        name: options
            .level_name
            .clone()
            .unwrap_or_else(|| world.meta.name.clone()),
        seed: world.meta.seed,
        spawn: options.spawn.unwrap_or(world.meta.spawn),
        game_mode: options.game_mode,
        allow_commands: options.allow_commands,
        surroundings: options.surroundings,
        generate_structures: options.generate_structures,
        last_played: now.as_millis() as i64,
        difficulty: options.difficulty,
        hardcore: options.hardcore,
        border: options.border,
        datapacks: packs,
        rules: options.rules,
    };
    // The saved data first and level.dat last: a world is whole once its
    // level.dat is there.
    let mut files = world_files(&settings, &options.target)?;
    files.sort_by_key(|(path, _)| path == "level.dat");
    for (path, bytes) in files {
        let path = dir.join(path);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        massif_core::atomic::write(&path, &bytes, true)?;
    }
    // On a drive formatted for Windows (exFAT, FAT), macOS keeps a file's
    // extended attributes in a "._" file beside it: the game reads
    // `._overworld.json` in a data pack as an entry, fails on it and opens
    // the world without the pack. None is left in the world.
    strip_apple_double(dir)?;

    Ok(ExportStats {
        regions: regions.len(),
        chunks: chunks.load(Ordering::Relaxed),
        bytes: bytes.load(Ordering::Relaxed),
        elapsed: started.elapsed(),
        tiles: written,
    })
}

/// Where the entities of the regions go: beside their `region` folder.
fn entity_dir(target: &crate::version::Target) -> String {
    let region = target.region_dir();
    format!("{}entities", region.strip_suffix("region").unwrap_or(""))
}

/// The data pack that gives the overworld the build limits of a map that
/// goes past the game's own (below −64 or above 320): the folder it is
/// written to and enabled as. `None` when the limits are the game's.
fn height_pack(dir: &Path, target: &Target, min_y: i32, max_y: i32) -> io::Result<Option<String>> {
    if target.era() != Era::Modern || (min_y >= -64 && max_y <= 320) {
        return Ok(None);
    }
    // The land around the map is generated between −64 and 320: the world
    // holds that too.
    let (bottom, top) = (min_y.min(-64), max_y.max(320));
    let height = top - bottom;
    let name = "massif_build_limits";
    let pack = dir.join("datapacks").join(name);
    let types = pack.join("data").join("minecraft").join("dimension_type");
    std::fs::create_dir_all(&types)?;
    let format = target.pack_format();
    let mcmeta = format!(
        r#"{{
  "pack": {{
    "description": "The build limits of this map: Y {bottom} to {top}. Made by Massif.",
    "pack_format": {format},
    "supported_formats": {{ "min_inclusive": 8, "max_inclusive": 1000 }},
    "min_format": 8,
    "max_format": 1000
  }}
}}
"#
    );
    std::fs::write(pack.join("pack.mcmeta"), mcmeta)?;
    // The overworld's own type, as the version has it, with the map's
    // limits.
    std::fs::write(types.join("overworld.json"), overworld_type(target, bottom, height))?;
    Ok(Some(format!("file/{name}")))
}

/// The overworld's dimension type, as `target` has it, its build limits
/// `bottom` and `bottom + height`. The version's own type: one that lacks
/// a field the version wants (26.1 wants `has_ender_dragon_fight`) fails to
/// load, and the game opens the world without the data pack, cut at its
/// own limits; one that leaves out what the version moved into attributes
/// (1.21.11: the sky, the fog, the music, the beds…) loses them.
pub fn overworld_type(target: &Target, bottom: i32, height: i32) -> String {
    // From 1.21.11 and 26.1 on, the game's own file, its limits changed.
    let own = match target.data_version {
        5136.. => Some(include_str!("dimension_type/overworld-26.4.json")),
        5023.. => Some(include_str!("dimension_type/overworld-26.3.json")),
        4786.. => Some(include_str!("dimension_type/overworld-26.1.json")),
        4671.. => Some(include_str!("dimension_type/overworld-1.21.11.json")),
        _ => None,
    };
    if let Some(own) = own {
        return own
            .replace(r#""min_y": -64,"#, &format!(r#""min_y": {bottom},"#))
            .replace(r#""height": 384,"#, &format!(r#""height": {height},"#))
            .replace(r#""logical_height": 384,"#, &format!(r#""logical_height": {height},"#));
    }
    // What 1.19 added; the way 1.20.5 writes a range; 1.21.6's clouds.
    let monsters = match target.data_version {
        ..3105 => String::new(),
        3105..3837 => r#",
  "monster_spawn_light_level": { "type": "minecraft:uniform", "value": { "min_inclusive": 0, "max_inclusive": 7 } },
  "monster_spawn_block_light_limit": 0"#
            .to_owned(),
        _ => r#",
  "monster_spawn_light_level": { "type": "minecraft:uniform", "min_inclusive": 0, "max_inclusive": 7 },
  "monster_spawn_block_light_limit": 0"#
            .to_owned(),
    };
    let clouds = if target.data_version >= 4435 { ",\n  \"cloud_height\": 192" } else { "" };
    format!(
        r##"{{
  "ultrawarm": false,
  "natural": true,
  "coordinate_scale": 1.0,
  "has_skylight": true,
  "has_ceiling": false,
  "ambient_light": 0.0,
  "piglin_safe": false,
  "bed_works": true,
  "respawn_anchor_works": false,
  "has_raids": true,
  "min_y": {bottom},
  "height": {height},
  "logical_height": {height},
  "infiniburn": "#minecraft:infiniburn_overworld",
  "effects": "minecraft:overworld"{monsters}{clouds}
}}
"##
    )
}

/// The first bytes of an AppleDouble file.
const APPLE_DOUBLE: [u8; 4] = [0x00, 0x05, 0x16, 0x07];

/// Remove the AppleDouble files ("._" and a name, holding another file's
/// extended attributes, which macOS writes on drives without them) from the
/// folder `dir` and everything in it. A file whose name starts with "._" but
/// is no AppleDouble file is kept. How many were removed.
pub fn strip_apple_double(dir: &Path) -> io::Result<usize> {
    let mut removed = 0;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(folder) = stack.pop() {
        let entries = match std::fs::read_dir(&folder) {
            Ok(entries) => entries,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e),
        };
        for entry in entries {
            let entry = entry?;
            let kind = entry.file_type()?;
            let path = entry.path();
            if entry.file_name().to_string_lossy().starts_with("._") && kind.is_file() {
                let mut head = [0u8; 4];
                let is_apple_double = std::fs::File::open(&path).and_then(|mut f| io::Read::read_exact(&mut f, &mut head)).is_ok() && head == APPLE_DOUBLE;
                if is_apple_double {
                    std::fs::remove_file(&path)?;
                    removed += 1;
                }
            } else if kind.is_dir() {
                stack.push(path);
            }
        }
    }
    Ok(removed)
}

/// Copy a file, or a folder and everything in it.
fn copy_recursively(from: &Path, to: &Path) -> io::Result<()> {
    if from.is_dir() {
        std::fs::create_dir_all(to)?;
        for entry in std::fs::read_dir(from)? {
            let entry = entry?;
            copy_recursively(&entry.path(), &to.join(entry.file_name()))?;
        }
        Ok(())
    } else {
        std::fs::copy(from, to).map(|_| ())
    }
}

/// A folder name inside `parent` that does not exist yet: `name`, or
/// `name (2)`, `name (3)`, ...
pub fn unique_dir(parent: &Path, name: &str) -> PathBuf {
    let clean: String = name
        .chars()
        .map(|c| if matches!(c, '/' | '\\' | ':' | '\0') { '_' } else { c })
        .collect();
    let clean = clean.trim().trim_matches('.');
    let base = if clean.is_empty() { "World" } else { clean };
    let mut candidate = parent.join(base);
    let mut n = 2;
    while candidate.exists() {
        candidate = parent.join(format!("{base} ({n})"));
        n += 1;
    }
    candidate
}

/// Minecraft's `saves` folder for the current user, if it exists.
pub fn default_saves_dir() -> Option<PathBuf> {
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
    let home = PathBuf::from(home);
    let candidates = [
        home.join("Library/Application Support/minecraft/saves"),
        std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join("AppData/Roaming"))
            .join(".minecraft/saves"),
        home.join(".minecraft/saves"),
    ];
    candidates.into_iter().find(|p| p.is_dir())
}
