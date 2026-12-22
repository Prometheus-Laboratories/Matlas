//! Turning the columns of one chunk into chunk NBT.
//!
//! The blocks of a chunk are worked out once, then written the way the
//! target version stores them (see [`crate::version`]):
//!
//! - 1.18 and later: 16³ sections holding a block-state palette with
//!   bit-packed indices (Y, Z, X order, entries never straddle a `long`)
//!   and a 4³ biome palette;
//! - 1.14 to 1.17: the same palettes under a `Level` compound, biomes as
//!   numbers, the world 256 blocks high;
//! - up to 1.12: numbered blocks, with the light of the sky worked out.
//!
//! From 1.14 on, light is left for the game to compute (`isLightOn: 0`).
//!
//! Every chunk carries the data version of the version written for, so the
//! game loads it as its own, without upgrading it. From 1.18 on it holds
//! what the game itself writes for a finished chunk but for what the game
//! works out exactly when it is missing: the heightmaps (made on load, as
//! `primeHeightmaps` does for any a chunk lacks), the light and the lists of
//! blocks to update after loading. Blending data and the `UpgradeData` are
//! only for chunks of older versions, and are left out as the game does.

use crate::nbt::{NbtWriter, TagType};
use std::collections::HashMap;
use crate::version::{Era, Target};
use massif_core::compose::{AutoBiomes, BiomeColumn, Materializer, Span, TileStack};
use massif_core::coords::{BlockRect, TilePos, cell_index};
use massif_core::objects::Placement;
use massif_core::registry::{BlockDef, Registry, is_soil, is_tall_plant};
use massif_core::structures::Structure;
use massif_core::world::{Dimension, World};
use std::sync::Arc;

const SECTION_VOLUME: usize = 4096;
/// The data version from which the entities are kept in files of their
/// own (`entities/r.x.z.mca`): 1.17.
pub const ENTITY_FILES: i32 = 2724;
const UNSET: u16 = u16::MAX;
/// A block of an object the version has nothing like: left out.
const SKIP: u16 = u16::MAX;

/// How far, in blocks, the objects a map places reach from where they
/// stand: what a change of a tile changes around it. At least 1 with
/// objects: 0 means none, and an object one block wide reaches no further
/// than its anchor.
pub fn object_reach(reg: &Registry) -> i32 {
    let placed = reg.object_layers.iter().any(|l| !l.removed && !l.objects.is_empty());
    if placed { massif_core::objects::max_reach(reg).max(1) } else { 0 }
}

/// Everything that stays constant while a dimension is exported.
pub struct ExportContext<'a> {
    reg: &'a Registry,
    mat: Materializer<'a>,
    /// Cover steep terrain (see [`massif_core::world::WorldMeta::cover_steep`]).
    cover_steep: bool,
    /// Some cover floats on the water (see [`float`]).
    floats: bool,
    pub min_y: i32,
    pub max_y: i32,
    sea_level: i32,
    /// Block states split into name and properties, by `BlockId`.
    states: Vec<(String, Vec<(String, String)>)>,
    /// Each state as an entry of a section's palette, encoded once: the
    /// inside of its compound and the end of it.
    palette_entries: Encoded,
    /// Biome identifiers by `BiomeId`.
    biomes: Vec<String>,
    /// The same, encoded as the strings of a list, then the one written
    /// for an unknown biome.
    biome_entries: Encoded,
    /// The version written for, and how it stores chunks.
    target: Target,
    era: Era,
    /// Before 1.13: the number and data of each block, by `BlockId`.
    numbered: Vec<(u8, u8)>,
    /// Before 1.18: the number of each biome, by `BiomeId`.
    biome_numbers: Vec<i32>,
    bedrock: u16,
    water: u16,
    /// The world's fluid is lava: nothing grows in it.
    lava: bool,
    /// Water and lava, for the lakes of caves, whatever the world's fluid.
    cave_fluids: [u16; 2],
    /// Whether a block part of which is water (see
    /// [`massif_core::Tile::fluid_eighths`]) is written as water: the
    /// water's surface rounded up to whole blocks rather than down, for an
    /// export hook that writes the eighths for a mod (see
    /// [`crate::hooks::ChunkHook::round_water_up`]).
    pub round_water_up: bool,
    /// Ice, for the water under a frost cover; `None` without one (or in a
    /// world of lava).
    ice: Option<u16>,
    /// Flowing water of each `level` (1 to 8), where the export settles
    /// the water so that the game leaves it as it is; empty for a world of
    /// lava.
    flowing: Vec<u16>,
    /// The blocks of objects that can stand in water, and the same in
    /// water (`waterlogged=true`), by the first.
    waterlogged: Vec<(u16, u16)>,
    seed: u64,
    /// The plants of each cover (by number − 1), as written; `None` where
    /// the version has nothing like them.
    covers: Vec<Vec<Option<Plant>>>,
    /// Whether each block of the registry is soil that plants grow on.
    soil: Vec<bool>,
    /// What frost does over each state of the covers' plants (by state,
    /// from `first_extra`): see [`Frosted`].
    frosted: Vec<Frosted>,
    /// Whether each state of the covers' plants (from `first_extra`) is a
    /// layer of snow, which a plant takes the place of (WorldPainter's
    /// plants do).
    snowy: Vec<bool>,
    /// The plants with a `layers` property (Conquest Reforged's, which sit
    /// that many eighths high, on the layers under them): of each of their
    /// states, the same with `layers` 1 to 8.
    plant_layers: HashMap<u16, [u16; 8]>,
    /// The plants of covers that grow on land and in water, waterlogged
    /// where they stand in it: by their state on land.
    plant_wet: HashMap<u16, u16>,
    /// The states of the mods' plants with no `layers` property (Conquest
    /// Reforged's reeds): on layers, they stand on them all the same, the
    /// layers kept under them, as WorldPainter lays them.
    perched: std::collections::HashSet<u16>,
    /// The blocks of layers of smooth covers (see
    /// [`massif_core::registry::CoverDef::smooth`]): of each of their
    /// states, the same with `layers` 1 to 8.
    cover_layers: HashMap<u16, [u16; 8]>,
    /// Every state a smooth cover lays: the ground under it stays whole,
    /// its height in the cover's eighths.
    smooth_covers: std::collections::HashSet<u16>,
    /// The objects' states that lie on the ground rather than stand on it
    /// (leaves, fallen leaves, carpets, plants, layers, branches): Smooth
    /// terrain's layers win over them.
    lying: std::collections::HashSet<u16>,
    /// The objects' states whose model reaches down into the block under
    /// them (a mod's `down=true`, as Conquest Reforged's trunks' feet; not
    /// the game's, whose `down` is a face): standing on the top, they keep
    /// the layers under them.
    reaching: std::collections::HashSet<u16>,
    /// How many eighths high each state is when it is a block of layers or
    /// a bottom slab (snow's, a mod's `*_layer[layers=3]`); 0 for a whole
    /// block or anything else.
    eighths: Vec<u8>,
    /// The states of each object's palette as it stands each way: index
    /// `turn + 4` when mirrored, `turn` otherwise; [`SKIP`] for a block the
    /// version has nothing like. Empty for objects no layer uses.
    objects: Vec<Vec<Vec<u16>>>,
    /// The first state that is not a block of the registry: plants of
    /// covers and blocks of objects, which objects may take the place of.
    /// Objects as their own rules place them (see
    /// [`massif_core::objects::ObjectDef::shaped`]), by index; `None` for
    /// those placed as they are.
    shaped: Vec<Option<massif_core::objects::ObjectDef>>,
    first_extra: u16,
    /// The first state of an object's block (after the plants of covers):
    /// a sub-canopy object never takes the place of one.
    first_object: u16,
    /// How far any object reaches from its anchor; 0 without objects.
    pub reach: i32,
    /// The block state of each decoration of caves (see
    /// [`massif_core::caves::decorate`]), [`SKIP`] where the version has
    /// nothing like it; empty before 1.13.
    decos: HashMap<massif_core::caves::decorate::Deco, u16>,
    /// The ores laid in the rock, if any.
    ores: Option<massif_core::ores::Placer>,
    /// The game's large veins, if laid: their blocks' states by
    /// [`massif_core::ores::VeinBlock::ALL`] ([`SKIP`] where the version has
    /// nothing like them).
    veins: Option<(massif_core::ores::Veins, [u16; 6])>,
    /// Of each ore of the settings, its states in stone and in deepslate
    /// ([`SKIP`] where the version has nothing like it).
    ore_states: Vec<[u16; 2]>,
    /// The first state of an ore: ores are ground, which objects do not
    /// take the place of.
    first_ore: u16,
    /// The underground pockets: blocks of the registry, written as the
    /// terrains' are.
    pockets: Option<massif_core::pockets::Pockets<'a>>,
    /// What each state is to an ore: 0 nothing, 1 rock of stone, 2 rock of
    /// deepslate.
    hosts: Vec<u8>,
    /// The heights where the substrate is one block in every column, and
    /// those where it is drawn block by block.
    bands: [(i32, i32, Option<u16>); 4],
    /// The biomes of columns left on automatic.
    auto: AutoBiomes,
    /// Smooth terrain: of each block of the registry (by `BlockId`), its
    /// partial blocks as written (see [`Pieces`]); `None` for a block with
    /// none, all `None` when nothing is smoothed.
    pieces: Vec<Option<Pieces>>,
    /// The shapes each terrain may use, by `TerrainId`.
    terrain_shapes: Vec<massif_core::shapes::ShapeSet>,
    /// The structures placed, each with the state each entry of its palette
    /// is written as (0: air; [`SKIP`]: a block the version has nothing
    /// like) and the biome it brings, if any.
    structures: Vec<(Arc<Structure>, Vec<u16>, Option<u16>)>,
}

/// The partial blocks of one block, as states: of each piece, dry and in
/// water (the same state twice for a block that holds no water).
#[derive(Debug, Clone)]
struct Pieces {
    family: massif_core::shapes::Family,
    states: HashMap<massif_core::shapes::Kind, [u16; 2]>,
}

impl<'a> ExportContext<'a> {
    /// The lowest and highest heights `dim` is exported with, or why it
    /// cannot be: what [`Self::new`] checks first, without its tables (the
    /// Diorama asks on the interface's thread, where they took a second on
    /// a huge map).
    pub fn heights(world: &World, dim: &Dimension, target: &Target) -> Result<(i32, i32), String> {
        let reg = &world.registry;
        if target.era() == Era::Modern && (dim.min_y % 16 != 0 || dim.max_y % 16 != 0 || dim.max_y <= dim.min_y) {
            return Err(format!(
                "build limits {}..{} are not multiples of 16",
                dim.min_y, dim.max_y
            ));
        }
        if dim.min_y < -2032 || dim.max_y > 2032 || dim.max_y - dim.min_y > 4064 {
            return Err(format!(
                "build limits {}..{} exceed what Minecraft allows (−2032 to 2032, 4064 blocks at most)",
                dim.min_y, dim.max_y
            ));
        }
        if reg.blocks.is_empty() || reg.blocks.len() >= UNSET as usize {
            return Err("the block registry is empty or too large".into());
        }
        Ok(target.heights(dim.min_y, dim.max_y))
    }

    /// Fails with a description if the registry or the build limits cannot be
    /// exported.
    pub fn new(world: &'a World, dim: &Dimension, target: &Target) -> Result<Self, String> {
        Self::with_mods(world, dim, target, &HashMap::new(), massif_core::block_families::none())
    }

    /// [`Self::new`], knowing the blocks of the mods read (`mods`, by id)
    /// and the shapes their recipes link to full blocks (`families`): the
    /// layers, slabs and stairs that smooth the land are found among them
    /// and the version's own.
    pub fn with_mods(world: &'a World, dim: &Dimension, target: &Target, mods: &HashMap<String, Vec<String>>, families: &massif_core::block_families::BlockFamilies) -> Result<Self, String> {
        let reg = &world.registry;
        let era = target.era();
        let (min_y, max_y) = Self::heights(world, dim, target)?;
        let n = reg.blocks.len();
        let wk = reg.well_known;
        for id in [wk.stone, wk.deepslate, wk.bedrock, wk.water, wk.lava] {
            if id.index() >= n {
                return Err("the registry's well-known blocks are out of range".into());
            }
        }
        for t in &reg.terrains {
            let blocks = t.strata.iter().flat_map(|s| s.blocks.iter().map(|b| b.0));
            if blocks.chain(t.submerged_top).any(|b| b.index() >= n) {
                return Err(format!("terrain \"{}\" uses an unknown block", t.name));
            }
        }
        // Blocks the version does not have yet become the closest it has.
        let mut states: Vec<(String, Vec<(String, String)>)> = reg
            .blocks
            .iter()
            .map(|b| {
                // The ground cannot have holes: stone for a block the
                // version has nothing like.
                let (name, kept) = target.block_or(b.name(), "minecraft:stone");
                let props = if kept { b.properties().map(|(k, v)| (k.to_owned(), v.to_owned())).collect() } else { Vec::new() };
                (name.to_owned(), props)
            })
            .collect();
        let mut numbered = match era {
            Era::Numbered => reg.blocks.iter().map(|b| target.numbered(b.name())).collect(),
            _ => Vec::new(),
        };
        // The plants of the covers come after the registry's blocks.
        let mut covers = Vec::with_capacity(reg.covers.len());
        let first_plant = states.len();
        let mut frosted = Vec::new();
        let mut snowy = Vec::new();
        let mut plant_layers: HashMap<u16, [u16; 8]> = HashMap::new();
        let mut plant_wet: HashMap<u16, u16> = HashMap::new();
        let mut perched = std::collections::HashSet::new();
        let mut cover_layers: HashMap<u16, [u16; 8]> = HashMap::new();
        let mut smooth_covers = std::collections::HashSet::new();
        for def in &reg.covers {
            // A cover of blocks laid on the ground (a custom ground cover)
            // is solid, its own colour on the map.
            let laid = def.is_laid();
            let mut plants = Vec::with_capacity(def.plants.len());
            for (state, _) in &def.plants {
                let block = BlockDef { state: state.clone(), color: [0; 3] };
                let (name, kept) = target.block(block.name());
                let number = match era {
                    Era::Numbered => target.numbered_known(name),
                    _ => Some((0, 0)),
                };
                if name == "minecraft:air" || !name.contains(':') || number.is_none() {
                    plants.push(None);
                    continue;
                }
                // A tall plant is written in two halves.
                // (A mod's tall plant is given as its lower half.)
                let tall = is_tall_plant(name) || kept && is_tall_plant(state);
                let props: Vec<(String, String)> = if kept { block.properties().filter(|(k, _)| !tall || *k != "half").map(|(k, v)| (k.to_owned(), v.to_owned())).collect() } else { Vec::new() };
                let mut add = |half: Option<&str>, number: Option<(u8, u8)>| {
                    let mut props = props.clone();
                    props.extend(half.map(|h| ("half".to_owned(), h.to_owned())));
                    states.push((name.to_owned(), props));
                    if era == Era::Numbered {
                        numbered.push(number.unwrap_or((0, 0)));
                    }
                    (states.len() - 1) as u16
                };
                let lower = add(tall.then_some("lower"), number);
                // Before 1.13 the top half of every tall plant is 175:8.
                let upper = tall.then(|| add(Some("upper"), number.map(|(id, _)| (id, 8))));
                // A plant of land and water, waterlogged in the water when
                // it may be (a mod's whose properties are not known: as
                // the game's shapes).
                let waterloggable = props.iter().any(|(k, _)| k == "waterlogged") || mods.get(name).is_some_and(|ps| ps.is_empty() || ps.iter().any(|p| p == "waterlogged"));
                if def.underwater && def.on_land && era != Era::Numbered && waterloggable {
                    let mut wet: Vec<(String, String)> = props.iter().filter(|(k, _)| k != "waterlogged").cloned().collect();
                    wet.push(("waterlogged".to_owned(), "true".to_owned()));
                    wet.extend(tall.then(|| ("half".to_owned(), "lower".to_owned())));
                    states.push((name.to_owned(), wet));
                    plant_wet.insert(lower, (states.len() - 1) as u16);
                }
                let short = name.split_once(':').map_or(name, |p| p.1);
                let frost = if laid || short.ends_with("_layer") || short.ends_with("_layers") || short == "snow" {
                    Frosted::Over
                } else if matches!(short, "short_grass" | "grass" | "fern" | "tall_grass" | "large_fern") {
                    Frosted::Buries
                } else {
                    Frosted::Spares
                };
                frosted.resize(states.len() - first_plant, frost);
                snowy.resize(states.len() - first_plant, short == "snow");
                // A plant that sits on layers (not a block of layers itself):
                // each height, for the layers under it.
                let layer_block = short.ends_with("_layer") || short.ends_with("_layers") || short.ends_with("_slab") || short == "snow";
                if era != Era::Numbered && !layer_block && props.iter().any(|(k, _)| k == "layers") {
                    for (half, state) in [(tall.then_some("lower"), Some(lower)), (Some("upper"), upper)] {
                        let Some(state) = state else { continue };
                        let heights = std::array::from_fn(|n| {
                            let mut p: Vec<(String, String)> = props.iter().map(|(k, v)| (k.clone(), if k == "layers" { (n + 1).to_string() } else { v.clone() })).collect();
                            p.extend(half.map(|h| ("half".to_owned(), h.to_owned())));
                            states.push((name.to_owned(), p));
                            (states.len() - 1) as u16
                        });
                        plant_layers.insert(state, heights);
                    }
                } else if !layer_block && !laid && !name.starts_with("minecraft:") {
                    perched.extend([Some(lower), upper].into_iter().flatten());
                }
                // A block of layers of a smooth cover: each height, for the
                // eighths of the ground's precise height (a slab's, bottom).
                let by_eighths = short.ends_with("_layer") || short.ends_with("_layers") || short == "snow" || short.ends_with("_slab") && props.iter().any(|(k, v)| k == "type" && v == "bottom");
                if def.smooth && era != Era::Numbered && !tall && by_eighths && props.iter().any(|(k, _)| k == "layers") {
                    let heights = std::array::from_fn(|n| {
                        let layers = (n + 1).to_string();
                        if props.iter().any(|(k, v)| k == "layers" && *v == layers) {
                            return lower;
                        }
                        let p: Vec<(String, String)> = props.iter().map(|(k, v)| (k.clone(), if k == "layers" { layers.clone() } else { v.clone() })).collect();
                        states.push((name.to_owned(), p));
                        (states.len() - 1) as u16
                    });
                    frosted.resize(states.len() - first_plant, Frosted::Over);
                    snowy.resize(states.len() - first_plant, short == "snow");
                    cover_layers.insert(lower, heights);
                    smooth_covers.extend(heights);
                }
                if def.smooth {
                    smooth_covers.insert(lower);
                }
                plants.push(Some(Plant { lower, upper }));
            }
            covers.push(plants);
        }
        // The objects of the layers, each way they may stand.
        let first_object = states.len().min(SKIP as usize - 1) as u16;
        let used: std::collections::HashSet<u32> = reg.object_layers.iter().filter(|l| !l.removed).flat_map(|l| l.objects.iter().map(|o| o.0)).collect();
        let mut known: std::collections::HashMap<String, u16> = std::collections::HashMap::new();
        let mut waterlogged: Vec<(u16, u16)> = Vec::new();
        let mut lying: std::collections::HashSet<u16> = std::collections::HashSet::new();
        let mut reaching: std::collections::HashSet<u16> = std::collections::HashSet::new();
        let lies = |state: &str| {
            let name = state.split('[').next().unwrap_or(state);
            massif_core::registry::plant_color(state).is_some() || ["leaves", "carpet", "_layer", "fallen", "branch", "twig", "moss_clump", "pebble", "small_stones"].iter().any(|w| name.contains(w))
        };
        let mut objects = Vec::with_capacity(reg.objects.len());
        // Objects whose own rules change their blocks, as placed.
        let shaped: Vec<Option<massif_core::objects::ObjectDef>> = reg.objects.iter().enumerate().map(|(k, def)| if used.contains(&(k as u32)) { def.shaped() } else { None }).collect();
        for (k, def) in reg.objects.iter().enumerate() {
            let def = shaped[k].as_ref().unwrap_or(def);
            if !used.contains(&(k as u32)) {
                objects.push(Vec::new());
                continue;
            }
            let mut ways = Vec::with_capacity(8);
            for way in 0..8u8 {
                let ids = def
                    .palette
                    .iter()
                    .enumerate()
                    .map(|(i, state)| {
                        if i == 0 {
                            return SKIP;
                        }
                        let state = massif_core::objects::transform_state(state, way & 3, way >= 4);
                        if let Some(&id) = known.get(&state) {
                            return id;
                        }
                        let block = BlockDef { state: state.clone(), color: [0; 3] };
                        let (name, kept) = target.block(block.name());
                        let number = match era {
                            // Logs lie along their axis, leaves stay.
                            Era::Numbered => target.numbered_known(name).map(|(id, data)| {
                                let axis = block.properties().find(|p| p.0 == "axis").map(|p| p.1);
                                let bits = match (name.ends_with("_log"), axis) {
                                    (true, Some("x")) => 4,
                                    (true, Some("z")) => 8,
                                    _ if name.ends_with("_leaves") => 4,
                                    _ => 0,
                                };
                                (id, data | bits)
                            }),
                            _ => Some((0, 0)),
                        };
                        let id = match number {
                            Some(number) if name != "minecraft:air" && name.contains(':') => {
                                let props: Vec<(String, String)> = if kept { block.properties().map(|(k, v)| (k.to_owned(), v.to_owned())).collect() } else { Vec::new() };
                                let dry = props.iter().any(|(k, v)| k == "waterlogged" && v == "false");
                                states.push((name.to_owned(), props.clone()));
                                if era == Era::Numbered {
                                    numbered.push(number);
                                }
                                let id = (states.len() - 1).min(SKIP as usize - 1) as u16;
                                let lie = lies(&state);
                                if lie {
                                    lying.insert(id);
                                }
                                let reach = !name.starts_with("minecraft:") && block.properties().any(|p| p == ("down", "true"));
                                if reach {
                                    reaching.insert(id);
                                }
                                // The same in water, for where it stands in it.
                                if dry && era != Era::Numbered {
                                    let wet = props.into_iter().map(|(k, v)| if k == "waterlogged" { (k, "true".to_owned()) } else { (k, v) }).collect();
                                    states.push((name.to_owned(), wet));
                                    let wet = (states.len() - 1).min(SKIP as usize - 1) as u16;
                                    waterlogged.push((id, wet));
                                    if lie {
                                        lying.insert(wet);
                                    }
                                    if reach {
                                        reaching.insert(wet);
                                    }
                                }
                                id
                            }
                            _ => SKIP,
                        };
                        known.insert(state, id);
                        id
                    })
                    .collect();
                ways.push(ids);
            }
            objects.push(ways);
        }
        // The structures' blocks, as they stand.
        let mut structures = Vec::with_capacity(dim.structures.len());
        for s in &dim.structures {
            let ids: Vec<u16> = s
                .palette
                .iter()
                .map(|state| {
                    let name = state.split('[').next().unwrap_or(state);
                    if matches!(name, "minecraft:air" | "minecraft:cave_air" | "minecraft:void_air") {
                        return 0;
                    }
                    if let Some(&id) = known.get(state) {
                        return id;
                    }
                    let block = BlockDef { state: state.clone(), color: [0; 3] };
                    let (name, kept) = target.block(block.name());
                    let number = match era {
                        Era::Numbered => target.numbered_known(name),
                        _ => Some((0, 0)),
                    };
                    let id = match number {
                        Some(number) if name != "minecraft:air" && name.contains(':') => {
                            let props: Vec<(String, String)> = if kept { block.properties().map(|(k, v)| (k.to_owned(), v.to_owned())).collect() } else { Vec::new() };
                            let dry = props.iter().any(|(k, v)| k == "waterlogged" && v == "false");
                            states.push((name.to_owned(), props.clone()));
                            if era == Era::Numbered {
                                numbered.push(number);
                            }
                            let id = (states.len() - 1).min(SKIP as usize - 1) as u16;
                            if dry && era != Era::Numbered {
                                let wet = props.into_iter().map(|(k, v)| if k == "waterlogged" { (k, "true".to_owned()) } else { (k, v) }).collect();
                                states.push((name.to_owned(), wet));
                                waterlogged.push((id, (states.len() - 1).min(SKIP as usize - 1) as u16));
                            }
                            id
                        }
                        _ => SKIP,
                    };
                    known.insert(state.clone(), id);
                    id
                })
                .collect();
            let biome = s.biome.as_deref().and_then(|b| reg.biome_by_id(b)).map(|b| b.0);
            structures.push((s.clone(), ids, biome));
        }
        // Flowing water, of each level.
        let flowing: Vec<u16> = if world.meta.lava {
            Vec::new()
        } else {
            (1..=8u8)
                .map(|level| {
                    states.push(("minecraft:water".to_owned(), vec![("level".to_owned(), level.to_string())]));
                    if era == Era::Numbered {
                        numbered.push((8, level));
                    }
                    (states.len() - 1).min(SKIP as usize - 1) as u16
                })
                .collect()
        };
        // Ice, for the water a frost cover freezes.
        let ice = (!world.meta.lava && reg.covers.iter().any(|c| c.frost && !c.removed)).then(|| {
            states.push(("minecraft:ice".to_owned(), Vec::new()));
            if era == Era::Numbered {
                numbered.push((79, 0));
            }
            (states.len() - 1).min(SKIP as usize - 1) as u16
        });
        // The decorations of caves: after the ice, before the ores (they
        // are neither rock an ore takes nor solid ground over one).
        let decos: HashMap<massif_core::caves::decorate::Deco, u16> = if era == Era::Numbered {
            HashMap::new()
        } else {
            massif_core::caves::decorate::Deco::all()
                .into_iter()
                .map(|d| {
                    if d == massif_core::caves::decorate::Deco::PoolWater {
                        return (d, wk.water.0);
                    }
                    let block = BlockDef { state: d.state(), color: [0; 3] };
                    let (name, kept) = target.block(block.name());
                    if name == "minecraft:air" || !name.contains(':') || !kept {
                        return (d, SKIP);
                    }
                    states.push((name.to_owned(), block.properties().map(|(k, v)| (k.to_owned(), v.to_owned())).collect()));
                    (d, (states.len() - 1).min(SKIP as usize - 1) as u16)
                })
                .collect()
        };
        // The ores, after everything else: in stone and in deepslate.
        let first_ore = states.len().min(SKIP as usize - 1) as u16;
        let ore_states = world
            .meta
            .ores
            .ores
            .iter()
            .map(|rule| {
                let (stone, deep) = rule.blocks();
                [stone, deep].map(|state| {
                    let block = BlockDef { state: state.to_owned(), color: [0; 3] };
                    let (name, kept) = target.block(block.name());
                    let number = match era {
                        Era::Numbered => target.numbered_known(name),
                        _ => Some((0, 0)),
                    };
                    match number {
                        Some(number) if name != "minecraft:air" && name.contains(':') => {
                            let props = if kept { block.properties().map(|(k, v)| (k.to_owned(), v.to_owned())).collect() } else { Vec::new() };
                            states.push((name.to_owned(), props));
                            if era == Era::Numbered {
                                numbered.push(number);
                            }
                            (states.len() - 1).min(SKIP as usize - 1) as u16
                        }
                        _ => SKIP,
                    }
                })
            })
            .collect();
        // Smooth terrain: the partial blocks of the blocks that may top a
        // column (of the terrains, and slabs chosen by hand), after the ores
        // (the ground, which objects do not take the place of). Only by
        // name, from 1.13 on.
        let smooth = &world.meta.smooth;
        let terrain_shapes: Vec<massif_core::shapes::ShapeSet> = (0..reg.terrains.len()).map(|t| smooth.shapes_of(reg, massif_core::TerrainId(t as u16))).collect();
        let pieces: Vec<Option<Pieces>> = if era == Era::Numbered {
            Vec::new()
        } else {
            use massif_core::shapes::{Kind, Side, StairShape, family};
            let vanilla = |id: &str| id.strip_prefix("minecraft:").is_some_and(|short| target.has_block(short));
            // The mods' blocks the map uses are known, read or not.
            let merged = massif_core::shapes::with_map_blocks(reg, mods);
            let known = massif_core::shapes::Known { vanilla: &vanilla, mods: merged.as_ref().unwrap_or(mods), families };
            let mut tops: std::collections::HashSet<usize> = reg.terrains.iter().flat_map(|t| t.strata.iter().flat_map(|s| s.blocks.iter().map(|b| b.0.index())).chain(t.submerged_top.map(|b| b.index()))).collect();
            tops.extend(reg.blocks.iter().enumerate().filter(|(_, b)| b.name().ends_with("_slab")).map(|(k, _)| k));
            let mut add = |name: &str, props: Vec<(String, String)>| {
                let (name, kept) = target.block(name);
                states.push((name.to_owned(), if kept { props } else { Vec::new() }));
                (states.len() - 1).min(SKIP as usize - 1) as u16
            };
            (0..reg.blocks.len())
                .map(|k| {
                    if !tops.contains(&k) {
                        return None;
                    }
                    let f = family(reg.blocks[k].name(), &known);
                    let shapes = f.shapes();
                    if shapes.is_empty() {
                        return None;
                    }
                    let mut kinds: Vec<Kind> = Vec::new();
                    if f.layers.is_some() {
                        // Eight: a whole block of them, the top block wrapped
                        // where a side of it shows (shapes::sheathed).
                        kinds.extend((1..=8).map(Kind::Layers));
                    }
                    if f.slab.is_some() {
                        if f.slab_layers { kinds.extend((1..8).map(Kind::Slab)) } else { kinds.push(Kind::Slab(4)) }
                    }
                    for side in Side::ALL {
                        if f.stairs.is_some() {
                            kinds.extend([StairShape::Straight, StairShape::InnerRight, StairShape::OuterRight].map(|sh| Kind::Stairs(side, sh)));
                        }
                        if f.vertical_slab.is_some() {
                            kinds.push(Kind::VerticalSlab(side));
                        }
                        if f.corner.is_some() {
                            kinds.push(Kind::Corner(side));
                        }
                    }
                    let mut out = HashMap::new();
                    for kind in kinds {
                        let Some(name) = f.get(kind.shape()) else { continue };
                        let s = |a: &str, b: &str| (a.to_owned(), b.to_owned());
                        let mut props: Vec<(String, String)> = match kind {
                            Kind::Layers(n) => vec![s("layers", &n.to_string())],
                            Kind::Slab(n) if f.slab_layers => vec![s("layers", &n.to_string()), s("type", "bottom")],
                            Kind::Slab(_) => vec![s("type", "bottom")],
                            Kind::Stairs(side, sh) => vec![s("facing", side.id()), s("half", "bottom"), s("shape", sh.id())],
                            // Conquest Reforged's vertical slab faces away from the
                            // half it fills (facing=north lies along the block's
                            // south side, its models show), and its `layer` is its
                            // thickness: 1 to 4 for 2, 4, 8 and 12 sixteenths. Against
                            // the land on `side`: facing the other way, 3 for half a
                            // block (2, a quarter, stood as a thin plate).
                            Kind::VerticalSlab(side) => {
                                let mut v = vec![s("facing", side.opposite().id())];
                                if known.has_property(name, "layer") {
                                    v.push(s("layer", "3"));
                                }
                                v
                            }
                            Kind::Corner(side) => vec![s("facing", side.id()), s("type", "bottom")],
                        };
                        let wet = known.has_property(name, "waterlogged");
                        let dry_props = {
                            let mut p = props.clone();
                            if wet {
                                p.push(s("waterlogged", "false"));
                            }
                            p
                        };
                        let dry = add(name, dry_props);
                        let in_water = if wet {
                            props.push(s("waterlogged", "true"));
                            add(name, props)
                        } else {
                            UNSET
                        };
                        out.insert(kind, [dry, in_water]);
                    }
                    Some(Pieces { family: f, states: out })
                })
                .collect()
        };
        if states.len() >= UNSET as usize {
            return Err("the covers and objects use too many blocks".into());
        }
        // The large veins of copper and iron, from 1.17's blocks on: after the
        // ores, ground as they are (solid over an ore), never rock one takes.
        let veins = (world.meta.ores.on && world.meta.ores.veins && era != Era::Numbered).then(|| {
            let ids = massif_core::ores::VeinBlock::ALL.map(|b| {
                let (name, kept) = target.block(b.state());
                if name == "minecraft:air" || !kept || name != b.state() {
                    return SKIP;
                }
                states.push((name.to_owned(), Vec::new()));
                (states.len() - 1).min(SKIP as usize - 1) as u16
            });
            (massif_core::ores::Veins::new(world.meta.seed), ids)
        });
        let mut hosts: Vec<u8> = massif_core::ores::hosts(reg).into_iter().map(|h| h.map_or(0, |h| 1 + (h == massif_core::ores::Host::Deepslate) as u8)).collect();
        hosts.resize(states.len(), 0);
        let reach = object_reach(reg);
        let soil = reg.blocks.iter().map(|b| is_soil(b.name())).collect();
        let biomes: Vec<String> = reg
            .biomes
            .iter()
            .map(|b| {
                if b.id.is_empty() {
                    "minecraft:plains".to_owned()
                } else {
                    target.biome(&b.id).to_owned()
                }
            })
            .collect();
        let biome_numbers = match era {
            Era::Modern => Vec::new(),
            _ => reg.biomes.iter().map(|b| target.biome_number(if b.id.is_empty() { "minecraft:plains" } else { &b.id })).collect(),
        };
        let (name_key, properties_key) = target.state_keys();
        let palette_entries = Encoded::of(states.iter().map(|(name, props)| {
            let mut w = NbtWriter::fragment();
            w.string(name_key, name);
            if !props.is_empty() {
                w.compound(properties_key);
                for (k, v) in props {
                    w.string(k, v);
                }
                w.end();
            }
            w.end();
            w.into_bytes()
        }));
        let biome_entries = Encoded::of(biomes.iter().map(String::as_str).chain(["minecraft:plains"]).map(|name| {
            let mut w = NbtWriter::fragment();
            w.item_string(name);
            w.into_bytes()
        }));
        let mat = Materializer::new(reg, world.meta.seed, dim.min_y).with_smooth(&world.meta.smooth);
        let bands = mat.substrate_bands().map(|(y0, y1, b)| (y0, y1, b.map(|b| b.0)));
        let eighths = states.iter().map(|(name, props)| state_eighths(name, props)).collect();
        Ok(Self {
            eighths,
            reg,
            mat,
            bands,
            min_y,
            max_y,
            sea_level: world.meta.sea_level,
            states,
            palette_entries,
            biomes,
            biome_entries,
            target: target.clone(),
            era,
            numbered,
            biome_numbers,
            bedrock: wk.bedrock.0,
            water: if world.meta.lava { wk.lava.0 } else { wk.water.0 },
            lava: world.meta.lava,
            cave_fluids: [wk.water.0, wk.lava.0],
            round_water_up: false,
            ice,
            flowing,
            waterlogged: {
                waterlogged.sort_unstable();
                waterlogged
            },
            seed: world.meta.seed as u64,
            covers,
            soil,
            frosted,
            snowy,
            plant_layers,
            plant_wet,
            perched,
            cover_layers,
            smooth_covers,
            lying,
            reaching,
            objects,
            shaped,
            first_extra: reg.blocks.len() as u16,
            first_object,
            reach,
            ores: massif_core::ores::Placer::new(&world.meta.ores, world.meta.seed),
            ore_states,
            decos,
            veins,
            first_ore,
            pockets: massif_core::pockets::Pockets::new(reg, world.meta.seed as u64, dim.min_y),
            hosts,
            auto: AutoBiomes::new(reg, world.meta.sea_level, min_y),
            pieces,
            terrain_shapes,
            structures,
            cover_steep: world.meta.cover_steep,
            floats: reg.covers.iter().any(|c| c.on_water && !c.removed),
        })
    }

    /// The name and properties of state `id` (a block of [`chunk_blocks`]).
    pub fn state(&self, id: u16) -> Option<(&str, &[(String, String)])> {
        self.states.get(id as usize).map(|(n, p)| (n.as_str(), p.as_slice()))
    }

    /// How many states there are.
    pub fn state_count(&self) -> usize {
        self.states.len()
    }

    /// Whether structures are placed: their blocks, block entities and
    /// entities are written.
    pub fn has_structures(&self) -> bool {
        !self.structures.is_empty()
    }

    /// The structures placed whose columns meet the chunk at block
    /// `(x0, z0)`.
    fn structures_in(&self, x0: i32, z0: i32) -> impl Iterator<Item = &(Arc<Structure>, Vec<u16>, Option<u16>)> {
        let chunk = BlockRect::new(x0, z0, x0 + 16, z0 + 16);
        self.structures.iter().filter(move |(s, _, _)| !s.columns().intersect(&chunk).is_empty())
    }

    /// The block entities of the structures in the chunk at block `(x0,
    /// z0)`, within the heights written: each its compound's entries and
    /// its place, the later structure's where two meet.
    fn block_entities(&self, x0: i32, z0: i32) -> Vec<(&[u8], [i32; 3])> {
        let mut out: Vec<(&[u8], [i32; 3])> = Vec::new();
        for (s, _, _) in self.structures_in(x0, z0) {
            for be in &s.block_entities {
                let [x, y, z] = be.pos;
                if x >> 4 == x0 >> 4 && z >> 4 == z0 >> 4 && y >= self.min_y && y < self.max_y
                    && let Some(body) = compound_body(&be.nbt)
                {
                    out.retain(|(_, p)| *p != be.pos);
                    out.push((body, be.pos));
                }
            }
        }
        out
    }

    /// The entities of the structures standing in the chunk at block `(x0,
    /// z0)`: each its compound's entries.
    pub fn entities(&self, x0: i32, z0: i32) -> Vec<&[u8]> {
        let mut out = Vec::new();
        for (s, _, _) in self.structures_in(x0, z0) {
            for e in &s.entities {
                let (x, y, z) = (e.pos[0].floor() as i32, e.pos[1].floor() as i32, e.pos[2].floor() as i32);
                if x >> 4 == x0 >> 4 && z >> 4 == z0 >> 4 && y >= self.min_y && y < self.max_y
                    && let Some(body) = compound_body(&e.nbt)
                {
                    out.push(body);
                }
            }
        }
        out
    }

    pub fn sections(&self) -> usize {
        ((self.max_y - self.min_y) / 16) as usize
    }

    /// Leave the structures out: their blocks, block entities and
    /// entities are not laid.
    pub fn drop_structures(&mut self) {
        self.structures.clear();
    }

    /// The block entities of the structures whose place is in `rect`,
    /// within the heights written: each its NBT as a file holds it (with its
    /// `id`) and its place, the later structure's where two meet.
    pub fn block_entities_in(&self, rect: BlockRect) -> Vec<(&[u8], [i32; 3])> {
        let mut out: Vec<(&[u8], [i32; 3])> = Vec::new();
        for (s, _, _) in self.structures.iter().filter(|(s, _, _)| !s.columns().intersect(&rect).is_empty()) {
            for be in &s.block_entities {
                let [x, y, z] = be.pos;
                if rect.x0 <= x && x < rect.x1 && rect.z0 <= z && z < rect.z1 && y >= self.min_y && y < self.max_y {
                    out.retain(|(_, p)| *p != be.pos);
                    out.push((&be.nbt, be.pos));
                }
            }
        }
        out
    }

    /// The identifier of biome `id`.
    pub fn biome_name(&self, id: u16) -> &str {
        self.biomes.get(id as usize).map_or("minecraft:plains", String::as_str)
    }


    pub fn materializer(&self) -> &Materializer<'a> {
        &self.mat
    }

    /// The biome `id` encoded as an item of a list of strings.
    fn biome_entry(&self, id: u16) -> &[u8] {
        self.biome_entries.get((id as usize).min(self.biomes.len()))
    }

    /// The number of a biome, for the versions that number them.
    fn biome_number(&self, id: u16) -> i32 {
        self.biome_numbers.get(id as usize).copied().unwrap_or(1)
    }
}

/// Pieces of NBT encoded once, one after the other, by number.
struct Encoded {
    bytes: Vec<u8>,
    ends: Vec<usize>,
}

impl Encoded {
    fn of(pieces: impl Iterator<Item = Vec<u8>>) -> Self {
        let (mut bytes, mut ends) = (Vec::new(), Vec::new());
        for piece in pieces {
            bytes.extend_from_slice(&piece);
            ends.push(bytes.len());
        }
        Self { bytes, ends }
    }

    fn get(&self, i: usize) -> &[u8] {
        let start = if i == 0 { 0 } else { self.ends[i - 1] };
        &self.bytes[start..self.ends[i]]
    }
}

/// What frost does over a block a cover put, as WorldPainter's: lays its
/// snow on a block of the ground (a custom ground cover's), buries short
/// grass and ferns, and leaves other plants unfrosted.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Frosted {
    Over,
    Buries,
    Spares,
}

/// One plant of a cover, as written: its block and, for a tall plant, the
/// block of its upper half (indices into the exported states).
#[derive(Debug, Clone, Copy)]
struct Plant {
    lower: u16,
    upper: Option<u16>,
}

/// Grow the cover numbered `cover` on the column whose topmost block is at
/// `y - 1`: in the air above it, or in the water for a cover that grows
/// under water. Nothing grows where the whole plant has no room.
/// Grow the plant of `cover` on the top of a column, at `y`, the ground's
/// precise height being `precise`. Returns the height above the last block
/// it put (`y` if none).
#[allow(clippy::too_many_arguments)]
fn grow(ctx: &ExportContext, cover: u16, x: i32, y: i32, z: i32, precise: f32, blocks: &mut [u16], column: usize) -> i32 {
    let (min_y, max_y) = (ctx.min_y, ctx.max_y);
    let (Some(def), Some(plants)) = (ctx.reg.cover(cover), ctx.covers.get(cover as usize - 1)) else { return y };
    // A cover that floats grows once the water has settled (see [`float`]).
    if y <= min_y || y >= max_y || def.on_water {
        return y;
    }
    let at = |y: i32| (((y - min_y) as usize) << 8) | column;
    // Frost freezes the top of the water; under lava, the water is lava.
    if def.changes_water() && !ctx.lava && blocks[at(y)] == ctx.water {
        let mut t = y;
        while t + 1 < max_y && blocks[at(t + 1)] == ctx.water {
            t += 1;
        }
        if def.lava {
            let lava = ctx.cave_fluids[1];
            for k in y..=t {
                blocks[at(k)] = lava;
            }
        } else if let Some(ice) = ctx.ice {
            blocks[at(t)] = ice;
        }
        return t + 1;
    }
    let Some(growth) = def.growth(x, z, ctx.seed) else { return y };
    let Some(&Some(mut plant)) = plants.get(growth.plant) else { return y };
    if def.soil_only && !ctx.soil.get(blocks[at(y - 1)] as usize).copied().unwrap_or(false) {
        return y;
    }
    // A plant of land and water: in the air on dry ground.
    let both = def.underwater && def.on_land;
    let medium = match (def.underwater, ctx.lava) {
        _ if both && blocks[at(y)] == 0 => 0,
        (false, _) => 0,
        (true, false) => ctx.water,
        (true, true) => return y,
    };
    let mut height = if plant.upper.is_some() { 2 } else { growth.height as i32 };
    // A smooth cover, as WorldPainter lays it: its thickness over the
    // ground's precise height, in eighths from the top block; whole blocks
    // under the last, which a block of layers ends with the eighths left
    // (another block of a mix stays whole).
    let mut last = None;
    if def.smooth && plant.upper.is_none() && y == massif_core::compose::block_top(precise) {
        let eighths = (((precise + growth.height as f32 - y as f32) * 8.0).round() as i32).max(1);
        height = (eighths + 7) / 8;
        if let Some(heights) = ctx.cover_layers.get(&plant.lower) {
            last = Some(heights[((eighths - 1) % 8) as usize]);
            plant.lower = heights[7];
        }
    }
    // In the water, a plant of land and water rises out of it, or reaches
    // its top: no deeper than it is high.
    let depth = if both && medium == ctx.water { (0..height).take_while(|&k| blocks[at(y + k)] == ctx.water).count() as i32 } else { height };
    if y + height > max_y || (0..height).any(|k| blocks[at(y + k)] != if k < depth { medium } else { 0 }) || (both && medium == ctx.water && depth == height && y + height < max_y && blocks[at(y + height)] == ctx.water) {
        return y;
    }
    // On a block of layers (a cover's, a terrain's): a plant that sits on
    // layers as high as they are; a mod's that cannot stands on them, as
    // WorldPainter lays it; the game's do not grow there (they would
    // float). Blocks laid and snow lie on it as they are.
    let below = ctx.eighths.get(blocks[at(y - 1)] as usize).copied().unwrap_or(0);
    if below > 0 {
        match ctx.plant_layers.get(&plant.lower) {
            Some(heights) => {
                plant.lower = heights[below as usize - 1];
                plant.upper = plant.upper.map(|u| ctx.plant_layers.get(&u).map_or(u, |h| h[below as usize - 1]));
            }
            None if !def.is_laid() && !def.changes_water() && !ctx.perched.contains(&plant.lower) && ctx.frosted.get((plant.lower - ctx.first_extra) as usize) != Some(&Frosted::Over) => return y,
            None => {}
        }
    }
    for k in 0..height {
        blocks[at(y + k)] = match plant.upper {
            Some(upper) if k == 1 => upper,
            _ if both && k < depth && medium == ctx.water => ctx.plant_wet.get(&plant.lower).copied().unwrap_or(plant.lower),
            _ => plant.lower,
        };
    }
    if let Some(last) = last {
        blocks[at(y + height - 1)] = last;
    }
    y + height
}

/// Float the topmost cover that floats among `covers` (lily pads,
/// duckweed) on the water of a column whose ground is at `y - 1`: in the
/// air just over its top block, when that block is still water (a source,
/// not the flowing water of an edge or a fall, nor ice or lava). Returns the
/// height above the block it put (`y` if none).
#[allow(clippy::too_many_arguments)]
fn float(ctx: &ExportContext, covers: &[u16], x: i32, y: i32, z: i32, blocks: &mut [u16], column: usize) -> i32 {
    let (min_y, max_y) = (ctx.min_y, ctx.max_y);
    if ctx.lava || y <= min_y || y >= max_y {
        return y;
    }
    let Some(&cover) = covers.iter().rev().find(|&&c| c != 0 && ctx.reg.cover(c).is_some_and(|d| d.on_water)) else { return y };
    let (Some(def), Some(plants)) = (ctx.reg.cover(cover), ctx.covers.get(cover as usize - 1)) else { return y };
    let at = |y: i32| (((y - min_y) as usize) << 8) | column;
    let mut t = y;
    while t + 1 < max_y && blocks[at(t + 1)] == ctx.water {
        t += 1;
    }
    if blocks[at(t)] != ctx.water || t + 1 >= max_y || blocks[at(t + 1)] != 0 {
        return y;
    }
    let Some(growth) = def.growth(x, z, ctx.seed) else { return y };
    let Some(&Some(plant)) = plants.get(growth.plant) else { return y };
    blocks[at(t + 1)] = plant.lower;
    t + 2
}

/// How many eighths high a state is when it is a block of layers or a
/// bottom slab (1 to 7), else 0.
fn state_eighths(name: &str, props: &[(String, String)]) -> u8 {
    let short = name.rsplit(':').next().unwrap_or(name);
    let prop = |k: &str| props.iter().find(|p| p.0 == k).map(|p| p.1.as_str());
    let layers = prop("layers").and_then(|v| v.parse::<u8>().ok());
    let n = if short.ends_with("_layer") || short.ends_with("_layers") || short == "snow" {
        layers.unwrap_or(1)
    } else if short.ends_with("_slab") {
        match (prop("type"), layers) {
            (Some("top" | "double"), _) => 8,
            (_, Some(n)) => n,
            (Some("bottom"), None) => 4,
            _ => 8,
        }
    } else {
        8
    };
    if n < 8 { n } else { 0 }
}

/// Grow a stack of covers (see `massif_core::cover_stack`) on the top of a
/// column, at `y`: each over the last, bottom to top, `top` last, as
/// WorldPainter lays its layers. Frost and lava come last whatever their
/// place: frost lays its snow where short grass or ferns grew (WorldPainter
/// buries them), not over other plants. Returns the height above the last
/// block put.
#[allow(clippy::too_many_arguments)]
fn grow_stack(ctx: &ExportContext, under: &[u16], top: u16, x: i32, y: i32, z: i32, precise: f32, blocks: &mut [u16], column: usize) -> i32 {
    let changes_water = |c: u16| ctx.reg.cover(c).is_some_and(|d| d.changes_water());
    // Custom ground covers lie on the ground, each in the place of the one
    // under it (WorldPainter writes them at the same height, the last
    // one staying).
    let laid = |c: u16| ctx.reg.cover(c).is_some_and(|d| d.is_laid());
    // What floats grows once the water has settled (see [`float`]).
    let floats = |c: u16| ctx.reg.cover(c).is_some_and(|d| d.on_water);
    let all: Vec<u16> = under.iter().copied().chain(std::iter::once(top)).filter(|&c| c != 0 && !changes_water(c) && !floats(c)).collect();
    // A cover of snow layers lies only where nothing solid does.
    let snow_cover = |c: u16| ctx.reg.cover(c).is_some_and(|d| !d.plants.is_empty() && d.plants.iter().all(|p| p.0.starts_with("minecraft:snow[") || p.0 == "minecraft:snow"));
    let mut h = y;
    for solid in [true, false] {
        for &c in all.iter().rev().filter(|&&c| laid(c) && snow_cover(c) != solid) {
            h = grow(ctx, c, x, y, z, precise, blocks, column);
            if h > y {
                break;
            }
        }
        if h > y {
            break;
        }
    }
    // One plant a column, as WorldPainter's plant layers each take the
    // place of the plant before them: the topmost cover's, on what lies
    // under it (on a custom ground cover's blocks, only a plant that needs
    // no soil grows).
    if let Some(&c) = all.iter().rev().find(|&&c| !laid(c)) {
        let at = |y: i32| (((y - ctx.min_y) as usize) << 8) | column;
        // A layer of snow gives its place to the plant.
        let snow = h == y + 1 && blocks[at(y)] >= ctx.first_extra && ctx.snowy.get((blocks[at(y)] - ctx.first_extra) as usize).copied().unwrap_or(false);
        if snow {
            blocks[at(y)] = 0;
            h = grow(ctx, c, x, y, z, precise, blocks, column).max(y);
            // No plant could grow: the snow stays.
            if h == y
                && let Some(&l) = all.iter().rev().find(|&&c| laid(c))
            {
                h = grow(ctx, l, x, y, z, precise, blocks, column);
            }
        } else {
            h = grow(ctx, c, x, h, z, precise, blocks, column);
        }
    }
    let at = |y: i32| (((y - ctx.min_y) as usize) << 8) | column;
    let frosted = |b: u16| if b >= ctx.first_extra { ctx.frosted.get((b - ctx.first_extra) as usize).copied() } else { None };
    for &c in under.iter().chain(std::iter::once(&top)).filter(|&&c| c != 0 && changes_water(c)) {
        // Over water, the water's top freezes; on land, the snow lies on
        // what the covers put.
        let mut base = if h == y || blocks[at(y)] == ctx.water { y } else { h };
        if base > y {
            match frosted(blocks[at(base - 1)]) {
                Some(Frosted::Spares) => continue,
                Some(Frosted::Buries) => {
                    while base > y && frosted(blocks[at(base - 1)]) == Some(Frosted::Buries) {
                        base -= 1;
                        blocks[at(base)] = 0;
                    }
                }
                _ => {}
            }
        }
        h = h.max(grow(ctx, c, x, base, z, precise, blocks, column));
    }
    h
}

/// Whether every block of a section is the same: compared 64 at a time,
/// without stopping inside a run (which the compiler turns into wide
/// comparisons).
fn uniform(section: &[u16]) -> bool {
    let first = section[0];
    let (runs, rest) = section.as_chunks::<64>();
    runs.iter().all(|run| run.iter().fold(true, |same, &b| same & (b == first))) && rest.iter().all(|&b| b == first)
}

/// Fill a column of `blocks` with the substrate from `y0` to `y1`: a band
/// at a time, a constant where it is one block everywhere. Below `laid`, the
/// constant bands are in already (see [`lay_substrate`]).
fn fill_substrate(ctx: &ExportContext, x: i32, z: i32, (y0, y1): (i32, i32), laid: i32, blocks: &mut [u16], column: usize) {
    let at = |y: i32| (((y - ctx.min_y) as usize) << 8) | column;
    for &(b0, b1, block) in &ctx.bands {
        let (lo, hi) = (b0.max(y0), b1.min(y1));
        if lo >= hi {
            continue;
        }
        match block {
            Some(b) => {
                let lo = lo.max(laid);
                if lo >= hi {
                    continue;
                }
                for v in blocks[at(lo)..].iter_mut().step_by(256).take((hi - lo) as usize) {
                    *v = b;
                }
            }
            None => {
                let substrate = ctx.mat.substrate_column(x, z);
                for y in lo..hi {
                    blocks[at(y)] = substrate.at(y).0;
                }
            }
        }
    }
}

/// Lay the constant bands of the substrate from the floor of the world up
/// to `laid`, where every column of the chunk has it: whole layers of the
/// chunk at a time, rather than a column at a time across them.
fn lay_substrate(ctx: &ExportContext, laid: i32, blocks: &mut [u16]) {
    for &(b0, b1, block) in &ctx.bands {
        let (lo, hi) = (b0.max(ctx.min_y), b1.min(laid));
        if let Some(b) = block
            && lo < hi
        {
            blocks[((lo - ctx.min_y) as usize) << 8..((hi - ctx.min_y) as usize) << 8].fill(b);
        }
    }
}

/// Reusable buffers for [`build_chunk`]; keep one per worker thread.
pub struct Scratch {
    blocks: Vec<u16>,
    /// How much of `blocks` the last chunk may have written (the rest is
    /// air): what the next one clears.
    dirty: usize,
    lookup: Vec<u16>,
    /// The place in the palette of each block of a section.
    indices: Vec<u16>,
    palette: Vec<u16>,
    packed: Vec<i64>,
    spans: Vec<Span>,
    /// The spans of every column of the chunk, one after the other, and
    /// where each column's begin (and the last ends).
    column_spans: Vec<Span>,
    span_starts: Vec<usize>,
    /// The recipe depth of each column's lowest span.
    recipes: [u32; 256],
    fluids: Vec<(i32, i32)>,
    cave_fluids: Vec<(i32, i32, massif_core::voxel::Fluid)>,
    biome_columns: Vec<BiomeColumn>,
    /// The ore blocks of each chunk of the tile being exported (see
    /// [`Scratch::lay_ores`]), row by row.
    ores: Vec<Vec<massif_core::ores::OreBlock>>,
}

impl Scratch {
    pub fn new(ctx: &ExportContext) -> Self {
        Self {
            blocks: vec![0; ctx.sections() * SECTION_VOLUME],
            dirty: 0,
            lookup: vec![UNSET; ctx.states.len()],
            indices: vec![0; SECTION_VOLUME],
            palette: Vec::with_capacity(64),
            packed: Vec::with_capacity(512),
            spans: Vec::with_capacity(8),
            column_spans: Vec::with_capacity(512),
            span_starts: vec![0; 257],
            recipes: [0; 256],
            fluids: Vec::with_capacity(4),
            cave_fluids: Vec::new(),
            biome_columns: vec![BiomeColumn::default(); 16],
            ores: Vec::new(),
        }
    }

    /// The blocks of the chunk [`chunk_blocks`] built last, as it gave
    /// them.
    pub fn chunk(&self) -> &[u16] {
        &self.blocks[..self.dirty]
    }

    /// The biomes of the chunk built last: of each 4 × 4 cell of its
    /// columns, `(z / 4) * 4 + x / 4`.
    pub fn chunk_biomes(&self) -> &[BiomeColumn] {
        &self.biome_columns
    }

    /// Draw the veins of the chunks of tile `tile`, whose levels are
    /// `stack` (each vein once, however many of its chunks it reaches; none
    /// up in the sky), before its chunks are built.
    pub fn lay_ores(&mut self, ctx: &ExportContext, stack: &TileStack, tile: TilePos) {
        self.ores = match &ctx.ores {
            Some(placer) => {
                let n = massif_core::TILE_SIZE / 16;
                let heights = massif_core::ores::stack_heights(stack, ctx.min_y, ctx.max_y);
                placer.chunks(tile.x * n, tile.z * n, n, n, heights)
            }
            None => Vec::new(),
        };
    }
}

#[inline]
fn bits_for(palette_len: usize) -> usize {
    (usize::BITS - (palette_len - 1).leading_zeros()) as usize
}

/// Pack `map` of each of `values` into longs, `bits` per entry, never
/// crossing a long. The width is a constant inside the loop (one copy per
/// width), so that each long is put together in a register.
fn pack(values: &[u16], map: impl Fn(u16) -> u64 + Copy, bits: usize, out: &mut Vec<i64>) {
    macro_rules! widths {
        ($($n:literal)*) => {
            match bits {
                $($n => pack_as::<$n>(values, map, out),)*
                _ => panic!("{bits} bits an entry"),
            }
        };
    }
    widths!(1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16)
}

#[inline(always)]
fn pack_as<const BITS: usize>(values: &[u16], map: impl Fn(u16) -> u64, out: &mut Vec<i64>) {
    out.clear();
    out.extend(values.chunks(64 / BITS).map(|run| run.iter().enumerate().fold(0u64, |word, (k, &v)| word | (map(v) << (k * BITS))) as i64));
}

/// The objects standing with their anchor in tile `pos` (see
/// [`massif_core::objects::tile_placements`]).
pub fn tile_placements(ctx: &ExportContext, world: &World, dim: &Dimension, pos: TilePos) -> Vec<Placement> {
    if ctx.reach == 0 {
        return Vec::new();
    }
    match TileStack::new(dim, pos, true) {
        Some(stack) => massif_core::objects::tile_placements(ctx.reg, &ctx.mat, world.meta.seed as u64, world.meta.lava, &stack, pos),
        None => Vec::new(),
    }
}

/// The entries of an NBT compound kept as a file holds it (a root tag with
/// its name, then the entries, then the end of the compound): what a list
/// of compounds holds of it.
fn compound_body(nbt: &[u8]) -> Option<&[u8]> {
    if nbt.len() < 4 || nbt[0] != 10 {
        return None;
    }
    let name = u16::from_be_bytes([nbt[1], nbt[2]]) as usize;
    let body = nbt.get(3 + name..nbt.len() - 1)?;
    (nbt.last() == Some(&0)).then_some(body)
}

/// Write `list` (entries of compounds) as a list named `name`, each with
/// its coordinates when it has some.
fn write_compounds(w: &mut NbtWriter, name: &str, list: &[(&[u8], Option<[i32; 3]>)]) {
    w.list(name, TagType::Compound, list.len());
    for (body, pos) in list {
        w.item_compound();
        w.raw(body);
        if let Some([x, y, z]) = pos {
            w.int("x", *x);
            w.int("y", *y);
            w.int("z", *z);
            w.byte("keepPacked", 0);
        }
        w.end();
    }
}

/// Lay the structures' blocks over the chunk whose corner is `(x0, z0)`;
/// returns the height above the highest block they set.
fn lay_structures(ctx: &ExportContext, x0: i32, z0: i32, blocks: &mut [u16]) -> i32 {
    let (min_y, max_y) = (ctx.min_y, ctx.max_y);
    let mut top = min_y;
    for (s, ids, _) in ctx.structures_in(x0, z0) {
        for sec in s.sections_at(x0 >> 4, z0 >> 4) {
            let y0 = sec.pos[1] * 16;
            if y0 + 16 <= min_y || y0 >= max_y {
                continue;
            }
            for &(i, k) in &sec.blocks {
                let y = y0 + (i >> 8) as i32;
                if y < min_y || y >= max_y {
                    continue;
                }
                let state = ids.get(k as usize).copied().unwrap_or(SKIP);
                if state == SKIP {
                    continue;
                }
                let at = (((y - min_y) as usize) << 8) | (i & 255) as usize;
                // A block that can hold water does, set in still water.
                let wet = if s.waterlog && blocks[at] == ctx.water && !ctx.lava { ctx.waterlogged.binary_search_by_key(&state, |w| w.0).ok().map(|k| ctx.waterlogged[k].1) } else { None };
                blocks[at] = wet.unwrap_or(state);
                if state != 0 {
                    top = top.max(y + 1);
                }
            }
        }
    }
    top
}

/// The NBT of a chunk of an entity file (1.17 and later): the entities
/// `list` holds (each its compound's entries).
pub fn entity_chunk(ctx: &ExportContext, list: &[&[u8]], chunk_x: i32, chunk_z: i32) -> Vec<u8> {
    let mut w = NbtWriter::with_capacity(4 * 1024);
    w.int("DataVersion", ctx.target.data_version);
    w.int_array("Position", &[chunk_x, chunk_z]);
    let list: Vec<(&[u8], Option<[i32; 3]>)> = list.iter().map(|b| (*b, None)).collect();
    write_compounds(&mut w, "Entities", &list);
    w.finish()
}

/// Stand objects in the blocks of the chunk whose corner is `(x0, z0)`.
fn stand_objects(ctx: &ExportContext, objects: &[Placement], x0: i32, z0: i32, blocks: &mut [u16]) {
    use massif_core::objects::{Collision, Underground};
    let (min_y, max_y) = (ctx.min_y, ctx.max_y);
    // The base layers' objects first; the sub-canopy ones then grow in
    // the air they leave.
    for p in objects.iter().filter(|p| !p.under).chain(objects.iter().filter(|p| p.under)) {
        let (Some(def), Some(ways)) = (ctx.reg.objects.get(p.object as usize), ctx.objects.get(p.object as usize)) else { continue };
        let def = ctx.shaped.get(p.object as usize).and_then(Option::as_ref).unwrap_or(def);
        let Some(states) = ways.get((p.turn & 3) as usize + if p.mirror { 4 } else { 0 }) else { continue };
        let replace = ctx.reg.object_layer(p.layer).is_some_and(|l| l.replace);
        let rules = def.rules.as_deref();
        // Its own rules: the block it places as air, and which of its
        // blocks are solid (for Replace underground blocks: solid).
        let carve = rules.and_then(|r| r.replace_with_air.as_deref()).map(massif_core::objects::canonical).and_then(|air| def.palette.iter().position(|s| *s == air)).map(|k| k as u16);
        let solid = |k: u16| {
            let state = &def.palette[k as usize];
            massif_core::registry::plant_color(state).is_none() && !state.split('[').next().unwrap_or(state).ends_with("leaves")
        };
        let [w, h, l] = def.size.map(|s| s as i32);
        let base = p.y - def.anchor[1] as i32;
        // A grown tree's roots and root ground, under its foot, go into the
        // ground only: never into the air where a slope falls away.
        let rooted = def.source == massif_core::treegen::SOURCE;
        // Its fallen leaves and petals lie on the ground only: never in the
        // air where a slope falls away.
        let fallen: Vec<bool> = if rooted { def.palette.iter().map(|s| s.starts_with("minecraft:leaf_litter") || s.starts_with("minecraft:pink_petals")).collect() } else { Vec::new() };
        for bz in 0..l {
            for bx in 0..w {
                let (x, _, z) = p.world(def, bx, 0, bz);
                let (lx, lz) = (x - x0, z - z0);
                if !(0..16).contains(&lx) || !(0..16).contains(&lz) {
                    continue;
                }
                let column = ((lz << 4) | lx) as usize;
                for by in 0..h {
                    let y = base + by;
                    if y < min_y || y >= max_y {
                        continue;
                    }
                    let k = def.at(bx as usize, by as usize, bz as usize);
                    if k == 0 {
                        continue;
                    }
                    let hollow = carve == Some(k);
                    let state = if hollow { 0 } else { states.get(k as usize).copied().unwrap_or(SKIP) };
                    if state == SKIP {
                        continue;
                    }
                    let i = (((y - min_y) as usize) << 8) | column;
                    let old = blocks[i];
                    // Unless it replaces the ground, an object only takes
                    // the place of air, water, plants and other objects; a
                    // sub-canopy one, of air, water and plants.
                    let free = old == 0 || old == ctx.water || (old >= ctx.first_extra && old < if p.under { ctx.first_object } else { ctx.first_ore });
                    let place = match rules {
                        None if rooted && by < def.anchor[1] as i32 => !(old == 0 || old == ctx.water || (old >= ctx.first_extra && old < ctx.first_ore)),
                        None => (replace && !p.under) || free,
                        Some(_) if hollow => true,
                        Some(r) => {
                            let ground = !(old == 0 || old == ctx.water || (old >= ctx.first_extra && old < ctx.first_ore));
                            if ground {
                                (r.on_water && !r.collide_with_floor)
                                    || match r.underground {
                                        Underground::All => true,
                                        Underground::Solid => solid(k),
                                        Underground::None => false,
                                    }
                            } else {
                                match r.collision {
                                    Collision::All => old == 0,
                                    Collision::Solid => free,
                                    Collision::Nothing => !p.under || free,
                                }
                            }
                        }
                    };
                    if !place {
                        continue;
                    }
                    if fallen.get(k as usize).copied().unwrap_or(false) {
                        let below = if y > min_y { blocks[i - 256] } else { 0 };
                        if below == 0 || below == ctx.water || (below >= ctx.first_extra && below < ctx.first_ore) {
                            continue;
                        }
                    }
                    // In still water, a block that can hold water does.
                    let manage = rules.is_none_or(|r| r.manage_waterlogged);
                    let wet = if manage && old == ctx.water && !ctx.lava { ctx.waterlogged.binary_search_by_key(&state, |w| w.0).ok().map(|k| ctx.waterlogged[k].1) } else { None };
                    let state = wet.unwrap_or(state);
                    blocks[i] = state;
                    // Its lowest blocks go on down to the ground.
                    if by == 0 && !hollow && rules.is_some_and(|r| r.extend_foundation) {
                        let mut y = y - 1;
                        while y >= min_y {
                            let i = (((y - min_y) as usize) << 8) | column;
                            let old = blocks[i];
                            if !(old == 0 || old == ctx.water || (old >= ctx.first_extra && old < ctx.first_object)) {
                                break;
                            }
                            blocks[i] = state;
                            y -= 1;
                        }
                    }
                }
            }
        }
    }
}

/// Build the NBT of the chunk at chunk position `(cx, cz)` *within* the tile
/// (both in `0..8`), with the objects of `objects` that reach into it (in
/// the same order for every chunk, so that where two meet, the same one
/// wins).
#[allow(clippy::too_many_arguments)]
pub fn build_chunk(
    ctx: &ExportContext,
    stack: &TileStack,
    tile: TilePos,
    cx: usize,
    cz: usize,
    objects: &[Placement],
    steady: &[massif_core::water::Steady],
    smooth: &[massif_core::shapes::Column],
    caves: &CaveWork,
    scratch: &mut Scratch,
) -> Vec<u8> {
    fill_chunk(ctx, stack, tile, cx, cz, objects, steady, smooth, caves, scratch, true)
}

/// The blocks of the chunk at `(cx, cz)` within the tile, as
/// [`build_chunk`] lays them before writing them out: the states (see
/// [`ExportContext::state`]) of its sections from the world's floor up,
/// `(y * 16 + z) * 16 + x` in each, those past the end being air. Only for
/// versions that store chunks as 1.18 does.
#[allow(clippy::too_many_arguments)]
pub fn chunk_blocks<'s>(
    ctx: &ExportContext,
    stack: &TileStack,
    tile: TilePos,
    cx: usize,
    cz: usize,
    objects: &[Placement],
    steady: &[massif_core::water::Steady],
    smooth: &[massif_core::shapes::Column],
    caves: &CaveWork,
    scratch: &'s mut Scratch,
) -> &'s [u16] {
    fill_chunk(ctx, stack, tile, cx, cz, objects, steady, smooth, caves, scratch, false);
    &scratch.blocks[..scratch.dirty]
}

#[allow(clippy::too_many_arguments)]
fn fill_chunk(
    ctx: &ExportContext,
    stack: &TileStack,
    tile: TilePos,
    cx: usize,
    cz: usize,
    objects: &[Placement],
    steady: &[massif_core::water::Steady],
    smooth: &[massif_core::shapes::Column],
    caves: &CaveWork,
    scratch: &mut Scratch,
    nbt: bool,
) -> Vec<u8> {
    let (ox, oz) = tile.origin();
    let (bx0, bz0) = (ox + cx as i32 * 16, oz + cz as i32 * 16);
    let (min_y, max_y) = (ctx.min_y, ctx.max_y);
    let sections = ctx.sections();
    let Scratch {
        blocks,
        dirty,
        lookup,
        indices,
        palette,
        packed,
        spans,
        column_spans,
        span_starts,
        recipes,
        fluids,
        cave_fluids,
        biome_columns,
        ores,
    } = scratch;

    // The block entities of the chunk: sculk sensors, shriekers, catalysts.
    let mut entities: Vec<(&'static str, i32, i32, i32)> = Vec::new();
    // ---- blocks ------------------------------------------------------------
    // What the last chunk wrote is cleared (above it, all is air already);
    // `top` follows the highest block this one writes.
    blocks[..*dirty].fill(0);
    // The spans of every column first: up to the lowest height where a
    // column's substrate ends (when every column has its ground from the
    // floor of the world), the substrate's constant bands are laid for the
    // whole chunk at once.
    column_spans.clear();
    let mut laid = max_y;
    for column in 0..256usize {
        let (lx, lz) = (column & 15, column >> 4);
        span_starts[column] = column_spans.len();
        stack.spans(cell_index(cx * 16 + lx, cz * 16 + lz), spans);
        column_spans.extend_from_slice(spans);
        laid = match spans.first() {
            Some(span) => {
                let cover = if ctx.cover_steep { stack.steep_cover(cell_index(cx * 16 + lx, cz * 16 + lz), span) } else { 0 };
                let recipe = ctx.mat.recipe_depth(span.terrain, bx0 + lx as i32, bz0 + lz as i32).max(cover);
                recipes[column] = recipe;
                let split = if recipe >= (span.y1 - span.y0) as u32 { span.y0 } else { span.y1 - recipe as i32 };
                if span.y0 <= min_y { laid.min(split) } else { min_y }
            }
            None => min_y,
        };
    }
    span_starts[256] = column_spans.len();
    let laid = laid.clamp(min_y, max_y);
    lay_substrate(ctx, laid, blocks);
    let mut top = min_y;
    for lz in 0..16usize {
        for lx in 0..16usize {
            let cell = cell_index(cx * 16 + lx, cz * 16 + lz);
            let (x, z) = (bx0 + lx as i32, bz0 + lz as i32);
            let column = (lz << 4) | lx;
            let at = |y: i32| (((y - min_y) as usize) << 8) | column;
            let spans = &column_spans[span_starts[column]..span_starts[column + 1]];
            stack.fluids(cell, spans, fluids);
            for (k, span) in spans.iter().enumerate() {
                let submerged = fluids.iter().any(|f| f.0 == span.y1);
                // Cover steep terrain: the terrain on down the column's
                // sides, to the lowest column around.
                let cover = if ctx.cover_steep { stack.steep_cover(cell, span) } else { 0 };
                let recipe = if k == 0 { recipes[column] } else { ctx.mat.recipe_depth(span.terrain, x, z).max(cover) };
                let split = if recipe >= (span.y1 - span.y0) as u32 {
                    span.y0
                } else {
                    span.y1 - recipe as i32
                };
                // What lies outside the version's heights is left out.
                fill_substrate(ctx, x, z, (span.y0.max(min_y), split.min(max_y)), laid, blocks, column);
                let (lo, hi) = (split.max(min_y), span.y1.min(max_y));
                if lo < hi {
                    ctx.mat.recipe_column(span, x, z, submerged, (lo, hi), cover, |y, b| blocks[at(y)] = b.0);
                }
                top = top.max(span.y1);
            }
            // Underground pockets, in the rock of the ground under its
            // strata, between the layer's heights.
            if let Some(col) = ctx.pockets.as_ref().and_then(|p| p.column(stack.ground().pockets.get(cell), spans, stack.cave_ground(cell), &ctx.mat, x, z)) {
                for y in col.low.max(min_y)..=col.high.min(max_y - 1) {
                    // Not in the air of a cave.
                    if let Some(b) = col.at(x, y, z)
                        && blocks[at(y)] != 0
                    {
                        blocks[at(y)] = b.0;
                    }
                }
            }
            for &(y0, y1) in fluids.iter() {
                for y in y0.max(min_y)..y1.min(max_y) {
                    blocks[at(y)] = ctx.water;
                }
                top = top.max(y1);
            }
            if ctx.round_water_up && !ctx.lava {
                let ground = stack.ground();
                let level = ground.fluid.get(cell);
                if level != massif_core::tile::NO_FLUID && ground.fluid_eighths.get(cell) > 0 && (min_y..max_y).contains(&(level as i32)) && blocks[at(level as i32)] == 0 {
                    blocks[at(level as i32)] = ctx.water;
                    top = top.max(level as i32 + 1);
                }
            }
            // The lakes of caves hold their own fluid: those of sculpted
            // chunks, and the aquifers of the cave layers.
            if stack.is_sculpted() || stack.caves().is_some_and(|c| c.has_fluid()) {
                stack.cave_fluids(cell, cave_fluids);
                for &(y0, y1, fluid) in cave_fluids.iter() {
                    let block = ctx.cave_fluids[fluid as usize];
                    for y in y0.max(min_y)..y1.min(max_y) {
                        blocks[at(y)] = block;
                    }
                }
            }
            // Rock where a fluid would still run (see caves::seal_tile).
            for y in caves.seals.column(cell) {
                if (min_y..max_y).contains(&y) {
                    blocks[at(y)] = ctx.mat.substrate(x, y, z).0;
                }
            }
            // What grows and forms in the caves (see caves::decorate).
            for (y, deco) in caves.decorations.column(cell) {
                let state = ctx.decos.get(&deco).copied().unwrap_or(SKIP);
                if state == SKIP || !(min_y..max_y).contains(&y) {
                    continue;
                }
                blocks[at(y)] = state;
                if let Some(id) = deco.entity() {
                    entities.push((id, x, y, z));
                }
            }
            // What grows on the top of the column.
            if !ctx.covers.is_empty()
                && let Some(surface) = spans.last()
            {
                let cover = stack.surface_cover(cell, surface);
                let under = stack.surface_under(cell, surface);
                let precise = stack.surface_height(cell, surface);
                if under.is_empty() {
                    if cover != 0 {
                        top = top.max(grow(ctx, cover, x, surface.y1, z, precise, blocks, column));
                    }
                } else {
                    top = top.max(grow_stack(ctx, &under, cover, x, surface.y1, z, precise, blocks, column));
                }
            }
            // The water as the game leaves it: flowing at the edges of its
            // steps and falls.
            if !ctx.flowing.is_empty() && !steady.is_empty() {
                let at_cell = steady.partition_point(|s| (s.cell as usize) < cell);
                for s in steady[at_cell..].iter().take_while(|s| s.cell as usize == cell) {
                    // Ice and lava under a cover stay as they are.
                    if s.y < min_y || s.y >= max_y || ctx.ice.is_some_and(|ice| blocks[at(s.y)] == ice) || blocks[at(s.y)] == ctx.cave_fluids[1] {
                        continue;
                    }
                    // The block a part of which is water, written whole for
                    // a mod (round_water_up): the game's flow, which knows
                    // whole blocks only, takes none of it away.
                    if ctx.round_water_up && !s.block.is_water() && s.y as i16 == stack.ground().fluid.get(cell) && stack.ground().fluid_eighths.get(cell) > 0 {
                        continue;
                    }
                    blocks[at(s.y)] = match s.block.level() {
                        _ if !s.block.is_water() => 0,
                        0 => ctx.water,
                        level => ctx.flowing[level as usize - 1],
                    };
                    top = top.max(s.y + 1);
                }
            }
            // What floats on the water, once it has settled.
            if ctx.floats
                && let Some(surface) = spans.last()
            {
                let mut covers = stack.surface_under(cell, surface);
                covers.push(stack.surface_cover(cell, surface));
                top = top.max(float(ctx, &covers, x, surface.y1, z, blocks, column));
            }
            // A world cut at 0 gets its floor of bedrock there.
            if ctx.era != Era::Modern && blocks[at(min_y)] != 0 {
                blocks[at(min_y)] = ctx.bedrock;
            }
        }
    }

    // ---- biomes: one sample per 4×4 column ---------------------------------
    for bz in 0..4usize {
        for bx in 0..4usize {
            let cell = cell_index(cx * 16 + bx * 4 + 2, cz * 16 + bz * 4 + 2);
            let top = || {
                stack.spans(cell, spans);
                spans.last().map(|s| (s.y1, s.terrain))
            };
            stack.biome_column(cell, ctx.reg, &ctx.auto, top, &mut biome_columns[bz * 4 + bx]);
            // The biome a structure brings (an Ancient City's deep dark),
            // from its bottom to its top.
            let (x, z) = (bx0 + bx as i32 * 4 + 2, bz0 + bz as i32 * 4 + 2);
            for (s, _, biome) in ctx.structures_in(bx0, bz0) {
                if let Some(biome) = biome
                    && s.columns().contains(x, z)
                {
                    biome_columns[bz * 4 + bx].overrides.push((s.min[1], s.max[1] + 1, *biome));
                }
            }
        }
    }

    // ---- the large veins ----------------------------------------------------
    // In the stone and the deepslate only, before the ores (which take the
    // rock the veins leave).
    if let Some((veins, ids)) = &ctx.veins {
        veins.chunk(bx0, bz0, (min_y, max_y), |x, y, z, b| {
            let i = (((y - min_y) as usize) << 8) | ((((z - bz0) << 4) | (x - bx0)) as usize);
            let id = ids[massif_core::ores::VeinBlock::ALL.iter().position(|&v| v == b).unwrap_or(0)];
            if id != SKIP && ctx.hosts.get(blocks[i] as usize).is_some_and(|&h| h != 0) {
                blocks[i] = id;
            }
        });
    }

    // ---- ores --------------------------------------------------------------
    // In the rock, where solid ground lies right above, and in a biome the
    // ore keeps to; the first vein to reach a block keeps it (the next finds
    // ore there, not rock).
    let keeps = ctx.ores.as_ref().is_some_and(|p| p.keeps_to_biomes());
    if let Some(chunk) = ores.get(cz * 8 + cx) {
        for b in chunk {
            if b.y < min_y || b.y + 1 >= max_y {
                continue;
            }
            let i = (((b.y - min_y) as usize) << 8) | ((((b.z - bz0) << 4) | (b.x - bx0)) as usize);
            let above = blocks[i + 256];
            let solid = above != 0 && above != ctx.water && !ctx.cave_fluids.contains(&above) && (above < ctx.first_extra || above >= ctx.first_ore);
            let host = ctx.hosts.get(blocks[i] as usize).copied().unwrap_or(0);
            if !solid || host == 0 {
                continue;
            }
            if keeps && let Some(placer) = &ctx.ores {
                let column = &biome_columns[(((b.z - bz0) >> 2) * 4 + ((b.x - bx0) >> 2)) as usize];
                // The biome the version stores for the block: by columns
                // up to 1.14, by cells of 4 × 4 × 4 after.
                let biome = if matches!(ctx.era, Era::Numbered | Era::Flat14) { column.at(ctx.sea_level) } else { column.of_block(b.y) };
                if !placer.allows(b.ore, biome) {
                    continue;
                }
            }
            let state = ctx.ore_states[b.ore as usize][host as usize - 1];
            if state != SKIP {
                blocks[i] = state;
            }
        }
    }

    // ---- objects -----------------------------------------------------------
    if !objects.is_empty() {
        let chunk = BlockRect::new(bx0, bz0, bx0 + 16, bz0 + 16);
        let near: Vec<Placement> = objects
            .iter()
            .filter(|p| ctx.reg.objects.get(p.object as usize).is_some_and(|def| !p.bounds(def).intersect(&chunk).is_empty()))
            .copied()
            .collect();
        stand_objects(ctx, &near, bx0, bz0, blocks);
        for p in &near {
            if let Some(def) = ctx.reg.objects.get(p.object as usize) {
                top = top.max(p.y - def.anchor[1] as i32 + def.size[1] as i32);
            }
        }
    }
    // ---- smooth terrain ----------------------------------------------------
    // The top of the land in partial blocks, last: only in the air or the
    // still water over the top block (or in place of it, with air or water
    // over it), so never under what stands there. Where a cover's plants
    // grow on the top, the land keeps its height in layers or slabs, the
    // plants on them (as WorldPainter lays plants on its layers).
    if !smooth.is_empty() && !ctx.pieces.is_empty() {
        use massif_core::shapes::{Shape, ShapeSet, choose, usable};
        let grown = |b: u16| b >= ctx.first_extra && b < ctx.first_object;
        for c in smooth {
            let (lx, lz) = (c.cell as usize % massif_core::TILE_SIZE as usize, c.cell as usize / massif_core::TILE_SIZE as usize);
            if lx / 16 != cx || lz / 16 != cz || c.y1 - 1 <= min_y || c.y1 + 1 >= max_y {
                continue;
            }
            let column = ((lz & 15) << 4) | (lx & 15);
            let at = |y: i32| (((y - min_y) as usize) << 8) | column;
            let top_block = blocks[at(c.y1 - 1)];
            // The slab chosen by hand, or the pieces of the top block.
            let source = c.block.map_or(top_block, |b| b.0);
            let Some(Some(pieces)) = ctx.pieces.get(source as usize) else { continue };
            let mut may = usable(
                match c.block {
                    Some(_) => ShapeSet::of(&[Shape::Slab, Shape::Stairs]),
                    None => ctx.terrain_shapes.get(c.terrain.index()).copied().unwrap_or_default(),
                },
                &pieces.family,
            );
            // Plants on the top: its height only, under them, the mods'
            // plants with no `layers` standing on it as WorldPainter lays
            // them (Jack); under the game's, which would float, the top
            // stays whole.
            let on_top = blocks[at(c.y1)];
            if ctx.smooth_covers.contains(&on_top) {
                continue;
            }
            let plants = grown(on_top);
            if plants {
                let fixed = !ctx.plant_layers.contains_key(&on_top) && !ctx.perched.contains(&on_top) && ctx.frosted.get((on_top - ctx.first_extra) as usize) != Some(&Frosted::Over);
                if fixed {
                    continue;
                }
                may = may.and(ShapeSet::of(&[Shape::Layers, Shape::Slab]));
            }
            // A side of the top block shows: a whole block of its layers in
            // its place, so the layers wrap the step (dry: no water stands
            // in a whole block).
            if let Some(&[full, _]) = pieces.states.get(&massif_core::shapes::Kind::Layers(8))
                && full != UNSET
            {
                for y in massif_core::shapes::sheath(c, may).into_iter().flatten() {
                    // Of the ground only, never what stands in it.
                    if y > min_y && (y == c.y1 - 1 && blocks[at(y)] == top_block || y < c.y1 - 1 && blocks[at(y)] != 0 && blocks[at(y)] != ctx.water && blocks[at(y)] < ctx.first_extra) {
                        blocks[at(y)] = full;
                    }
                }
            }
            let Some(piece) = choose(c, may, pieces.family.slab_layers) else { continue };
            let Some(states) = pieces.states.get(&piece.kind) else { continue };
            // Where it goes must be air or still water; in place of the top,
            // with air, water or plants over it; on the top under plants,
            // they rise a block (into the air).
            let over = blocks[at(piece.y + 1)];
            let here = blocks[at(piece.y)];
            let free = |b: u16| b == 0 || (b == ctx.water && !ctx.lava);
            // An object's block lying on the ground (fallen leaves, a
            // tree's lowest leaves) gives way to the layers: they win over
            // objects, but for a full block of one sunk into the ground (the
            // top is then not the ground's) or standing on it (a trunk).
            let lies = |b: u16| ctx.lying.contains(&b);
            // A trunk whose foot reaches down into the block under it
            // (Conquest Reforged's down=true) stands on the layers in place
            // of the top block, its model meeting them.
            let ok = if piece.replaces {
                here == top_block && (free(over) || grown(over) || lies(over) || ctx.reaching.contains(&over))
            } else if lies(here) {
                true
            } else if plants {
                let mut t = c.y1;
                while t < max_y && grown(blocks[at(t)]) {
                    t += 1;
                }
                // A plant under the foot of a trunk reaching down into it
                // gives way to the layers the trunk stands on.
                if t == c.y1 + 1 && ctx.reaching.contains(&blocks[at(t)]) {
                    blocks[at(c.y1)] = 0;
                    true
                } else if t + 1 >= max_y || !(blocks[at(t)] == 0 || lies(blocks[at(t)])) {
                    continue;
                } else {
                    for y in (c.y1..t).rev() {
                        blocks[at(y + 1)] = blocks[at(y)];
                    }
                    top = top.max(t + 1);
                    true
                }
            } else {
                free(here)
            };
            if !ok {
                continue;
            }
            // In the water, or a piece in place of the top under the
            // waterline of the water around (layered ground at a shore).
            // Water of a part of a block, written whole for a mod (Water
            // Levels), in the block of a piece in place of the top: the
            // piece is waterlogged when the water's eighths are over its
            // own (a bank of layers under a pond's surface), the mod then
            // told how high the water stands in it.
            let partial = ctx.round_water_up && c.water as i32 == piece.y && piece.replaces && {
                let cell = c.cell as usize;
                let e = stack.ground().fluid_eighths.get(cell).min(7) as u8;
                e > 0 && e > piece.kind.eighths() && free(over)
            };
            let wet = (if piece.replaces { over == ctx.water } else { here == ctx.water } || (c.water != massif_core::NO_FLUID && c.water as i32 > piece.y && free(over)) || partial) && !ctx.lava;
            let state = states[wet as usize];
            if state == UNSET {
                continue;
            }
            blocks[at(piece.y)] = state;
            top = top.max(piece.y + 1);
            // Plants that sit on layers, on this piece: as high as it is.
            if plants && let massif_core::shapes::Kind::Layers(n) | massif_core::shapes::Kind::Slab(n) = piece.kind {
                let mut y = piece.y + 1;
                while y < max_y && let Some(heights) = ctx.plant_layers.get(&blocks[at(y)]) {
                    blocks[at(y)] = heights[n.clamp(1, 8) as usize - 1];
                    y += 1;
                }
            }
        }
    }

    // ---- structures ---------------------------------------------------------
    // Over everything: their air carves their halls out of the rock.
    if ctx.has_structures() {
        top = top.max(lay_structures(ctx, bx0, bz0, blocks));
    }
    // The sections that hold something; those above are air.
    let filled = (((top.min(max_y) - min_y).max(0) as usize).div_ceil(16)).min(sections);
    *dirty = filled * SECTION_VOLUME;

    // ---- NBT ---------------------------------------------------------------
    if !nbt {
        return Vec::new();
    }
    match ctx.era {
        Era::Modern => {}
        Era::Numbered => return numbered_chunk(ctx, blocks, biome_columns, bx0 >> 4, bz0 >> 4),
        _ => return flat_chunk(ctx, blocks, biome_columns, lookup, palette, packed, bx0, bz0),
    }
    let mut w = NbtWriter::with_capacity(32 * 1024);
    w.int("DataVersion", ctx.target.chunk_data_version());
    w.int("xPos", bx0 >> 4);
    w.int("yPos", min_y >> 4);
    w.int("zPos", bz0 >> 4);
    w.string("Status", ctx.target.full_status());
    w.long("LastUpdate", 0);
    w.long("InhabitedTime", 0);
    w.bool("isLightOn", false);

    w.list("sections", TagType::Compound, sections);
    let mut biome_ids = [0u16; 64];
    let mut biome_palette: Vec<u16> = Vec::with_capacity(4);
    for s in 0..sections {
        let section = &blocks[s * SECTION_VOLUME..(s + 1) * SECTION_VOLUME];
        w.item_compound();
        w.byte("Y", ((min_y >> 4) + s as i32) as i8);

        // Block states.
        palette.clear();
        let first = section[0];
        if s >= filled {
            palette.push(0);
        } else if uniform(section) {
            palette.push(first);
        } else {
            // In the order they first appear; a block like the one before
            // it (most of them, in runs along x) is in already.
            // Each block's place in the palette as it goes, for packing: read
            // for every block, which beats guessing whether it is the one
            // before (the guess fails too often on mixed ground).
            for (&b, slot) in section.iter().zip(indices.iter_mut()) {
                let mut index = lookup[b as usize];
                if index == UNSET {
                    index = palette.len() as u16;
                    lookup[b as usize] = index;
                    palette.push(b);
                }
                *slot = index;
            }
        }
        w.compound("block_states");
        w.list("palette", TagType::Compound, palette.len());
        for &b in palette.iter() {
            w.item_compound();
            w.raw(ctx.palette_entries.get(b as usize));
        }
        if palette.len() > 1 {
            let bits = bits_for(palette.len()).max(4);
            pack(indices, |i| i as u64, bits, packed);
            w.long_array("data", packed);
            for &b in palette.iter() {
                lookup[b as usize] = UNSET;
            }
        }
        w.end();

        // Biomes: 4×4×4 cells, sampled at each cell's centre.
        biome_palette.clear();
        let section_y = min_y + s as i32 * 16;
        for by in 0..4usize {
            let y = section_y + by as i32 * 4 + 2;
            for (c, column) in biome_columns.iter().enumerate() {
                let id = column.at(y);
                let index = match biome_palette.iter().position(|&p| p == id) {
                    Some(i) => i,
                    None => {
                        biome_palette.push(id);
                        biome_palette.len() - 1
                    }
                };
                biome_ids[(by << 4) | c] = index as u16;
            }
        }
        w.compound("biomes");
        w.list("palette", TagType::String, biome_palette.len());
        for &id in &biome_palette {
            w.raw(ctx.biome_entry(id));
        }
        if biome_palette.len() > 1 {
            let bits = bits_for(biome_palette.len());
            pack(&biome_ids, |i| i as u64, bits, packed);
            w.long_array("data", packed);
        }
        w.end();

        w.end(); // section
    }

    // Only those still standing: an object, an ore or a structure may have
    // taken their place; a structure's own block entities come after.
    entities.retain(|&(id, x, y, z)| {
        let i = (((y - min_y) as usize) << 8) | ((((z - bz0) << 4) | (x - bx0)) as usize);
        ctx.decos.iter().any(|(d, &s)| d.entity() == Some(id) && s == blocks[i])
    });
    let placed = ctx.block_entities(bx0, bz0);
    entities.retain(|&(_, x, y, z)| !placed.iter().any(|(_, p)| *p == [x, y, z]));
    w.list("block_entities", TagType::Compound, entities.len() + placed.len());
    for &(id, x, y, z) in &entities {
        w.item_compound();
        w.string("id", id);
        w.int("x", x);
        w.int("y", y);
        w.int("z", z);
        w.byte("keepPacked", 0);
        w.end();
    }
    for (body, [x, y, z]) in &placed {
        w.item_compound();
        w.raw(body);
        w.int("x", *x);
        w.int("y", *y);
        w.int("z", *z);
        w.byte("keepPacked", 0);
        w.end();
    }
    w.list("block_ticks", TagType::Compound, 0);
    w.list("fluid_ticks", TagType::Compound, 0);
    w.compound("Heightmaps");
    w.end();
    w.compound("structures");
    w.compound("References");
    w.end();
    w.compound("starts");
    w.end();
    w.end();
    w.finish()
}

/// What a tile's caves add to its chunks: the blocks made rock so that no
/// fluid runs, and the decorations of their surfaces.
#[derive(Debug, Default)]
pub struct CaveWork {
    pub seals: massif_core::caves::Seals,
    pub decorations: massif_core::caves::decorate::Decorations,
}

impl CaveWork {
    /// The work of the tile at `pos` of `dim` (`hidden`: hidden levels are
    /// exported); none for a dimension without caves.
    pub fn of(world: &World, dim: &Dimension, pos: TilePos, hidden: bool) -> Self {
        // No cave of any kind: nothing to read twice.
        if dim.caves.is_empty() && dim.voxels.is_empty() && dim.levels.len() == 1 {
            return Self::default();
        }
        let seals = massif_core::caves::seal_tile(dim, pos, hidden);
        let decorations = massif_core::caves::decorate::decorate_tile(dim, &world.registry, pos, hidden, &seals);
        Self { seals, decorations }
    }
}

/// Pack `values` into longs, `bits` per entry, end to end: an entry may
/// begin in one long and end in the next (1.14 and 1.15).
fn pack_spanning(values: impl Iterator<Item = u64>, count: usize, bits: usize, out: &mut Vec<i64>) {
    out.clear();
    out.resize((count * bits).div_ceil(64), 0);
    for (i, v) in values.enumerate() {
        let (word, shift) = (i * bits / 64, i * bits % 64);
        out[word] |= (v << shift) as i64;
        if shift + bits > 64 {
            out[word + 1] |= (v >> (64 - shift)) as i64;
        }
    }
}

/// The biome of the 4-block cell `c` (of the chunk's 16) at height `y`.
fn biome_at(columns: &[BiomeColumn], c: usize, y: i32) -> u16 {
    columns[c].at(y)
}

/// A chunk as 1.14 to 1.17 store it: everything under `Level`, sections
/// with a palette of block states, biomes as numbers, 256 blocks high.
#[allow(clippy::too_many_arguments)]
fn flat_chunk(
    ctx: &ExportContext,
    blocks: &[u16],
    biome_columns: &[BiomeColumn],
    lookup: &mut [u16],
    palette: &mut Vec<u16>,
    packed: &mut Vec<i64>,
    x0: i32,
    z0: i32,
) -> Vec<u8> {
    let (chunk_x, chunk_z) = (x0 >> 4, z0 >> 4);
    let mut w = NbtWriter::with_capacity(32 * 1024);
    w.int("DataVersion", ctx.target.data_version);
    w.compound("Level");
    w.int("xPos", chunk_x);
    w.int("zPos", chunk_z);
    w.string("Status", "full");
    w.long("LastUpdate", 0);
    w.long("InhabitedTime", 0);
    w.bool("isLightOn", false);

    // Biomes: a number per column in 1.14, per 4×4×4 cell after.
    let biomes: Vec<i32> = if ctx.era == Era::Flat14 {
        (0..256).map(|i| ctx.biome_number(biome_at(biome_columns, ((i >> 4) / 4) * 4 + (i & 15) / 4, ctx.sea_level))).collect()
    } else {
        (0..1024)
            .map(|i| {
                let (y4, z4, x4) = (i >> 4, (i >> 2) & 3, i & 3);
                ctx.biome_number(biome_at(biome_columns, z4 * 4 + x4, ctx.min_y + y4 as i32 * 4 + 2))
            })
            .collect()
    };
    w.int_array("Biomes", &biomes);

    let sections: Vec<usize> = (0..ctx.sections()).filter(|s| blocks[s * SECTION_VOLUME..(s + 1) * SECTION_VOLUME].iter().any(|&b| b != 0)).collect();
    w.list("Sections", TagType::Compound, sections.len());
    for s in sections {
        let section = &blocks[s * SECTION_VOLUME..(s + 1) * SECTION_VOLUME];
        w.item_compound();
        w.byte("Y", ((ctx.min_y >> 4) + s as i32) as i8);
        palette.clear();
        for &b in section {
            if lookup[b as usize] == UNSET {
                lookup[b as usize] = palette.len() as u16;
                palette.push(b);
            }
        }
        w.list("Palette", TagType::Compound, palette.len());
        for &b in palette.iter() {
            w.item_compound();
            w.raw(ctx.palette_entries.get(b as usize));
        }
        let bits = bits_for(palette.len().max(2)).max(4);
        if ctx.era == Era::Flat16 {
            pack(section, |b| lookup[b as usize] as u64, bits, packed);
        } else {
            pack_spanning(section.iter().map(|&b| lookup[b as usize] as u64), SECTION_VOLUME, bits, packed);
        }
        w.long_array("BlockStates", packed);
        for &b in palette.iter() {
            lookup[b as usize] = UNSET;
        }
        w.end();
    }

    // From 1.17 the entities have files of their own.
    let entities: Vec<(&[u8], Option<[i32; 3]>)> = if ctx.target.data_version < ENTITY_FILES { ctx.entities(x0, z0).into_iter().map(|b| (b, None)).collect() } else { Vec::new() };
    write_compounds(&mut w, "Entities", &entities);
    let block_entities: Vec<(&[u8], Option<[i32; 3]>)> = ctx.block_entities(x0, z0).into_iter().map(|(b, p)| (b, Some(p))).collect();
    write_compounds(&mut w, "TileEntities", &block_entities);
    w.list("TileTicks", TagType::Compound, 0);
    w.list("LiquidTicks", TagType::Compound, 0);
    w.compound("Heightmaps");
    w.end();
    w.compound("Structures");
    w.compound("References");
    w.end();
    w.compound("Starts");
    w.end();
    w.end();
    w.end(); // Level
    w.finish()
}

/// How much of the sky's light a numbered block lets through: all of it
/// (air), some (water and ice dim it by three), none.
fn sky_dimming(id: u8) -> u8 {
    match id {
        // Air, and the plants and snow that let the light through.
        0 | 6 | 31 | 32 | 37..=40 | 78 | 81 | 83 | 106 | 111 | 171 | 175 => 0,
        18 | 161 => 1,
        8 | 9 | 79 => 3,
        _ => 15,
    }
}

/// A chunk as the versions up to 1.12 store it: numbered blocks with four
/// bits of data, a biome per column, and the light of the sky falling
/// straight down (the game spreads it sideways when it loads the chunk).
fn numbered_chunk(ctx: &ExportContext, blocks: &[u16], biome_columns: &[BiomeColumn], chunk_x: i32, chunk_z: i32) -> Vec<u8> {
    let height = (ctx.max_y - ctx.min_y) as usize;
    let numbered = |i: usize| ctx.numbered.get(blocks[i] as usize).copied().unwrap_or((1, 0));
    // Light of the sky and height of every column, from the top down.
    let mut sky = vec![0u8; height * 256];
    let mut heights = [0i32; 256];
    for (column, top) in heights.iter_mut().enumerate() {
        let mut light = 15u8;
        for y in (0..height).rev() {
            let i = (y << 8) | column;
            let dim = sky_dimming(numbered(i).0);
            if dim > 0 && *top == 0 {
                *top = y as i32 + 1;
            }
            light = light.saturating_sub(dim);
            sky[i] = light;
        }
    }

    let mut w = NbtWriter::with_capacity(48 * 1024);
    if ctx.target.data_version > 0 {
        w.int("DataVersion", ctx.target.data_version);
    }
    w.compound("Level");
    w.int("xPos", chunk_x);
    w.int("zPos", chunk_z);
    w.long("LastUpdate", 0);
    w.long("InhabitedTime", 0);
    w.bool("TerrainPopulated", true);
    w.bool("LightPopulated", false);
    let biomes: Vec<u8> = (0..256).map(|i| ctx.biome_number(biome_at(biome_columns, ((i >> 4) / 4) * 4 + (i & 15) / 4, ctx.sea_level)) as u8).collect();
    w.byte_array("Biomes", &biomes);
    w.int_array("HeightMap", &heights);

    let sections: Vec<usize> = (0..ctx.sections()).filter(|s| blocks[s * SECTION_VOLUME..(s + 1) * SECTION_VOLUME].iter().any(|&b| b != 0)).collect();
    w.list("Sections", TagType::Compound, sections.len());
    let mut ids = vec![0u8; SECTION_VOLUME];
    let mut data = vec![0u8; SECTION_VOLUME / 2];
    let mut sky_light = vec![0u8; SECTION_VOLUME / 2];
    let block_light = vec![0u8; SECTION_VOLUME / 2];
    for s in sections {
        data.fill(0);
        sky_light.fill(0);
        for k in 0..SECTION_VOLUME {
            let i = s * SECTION_VOLUME + k;
            let (id, d) = numbered(i);
            ids[k] = id;
            // Two blocks to a byte, the first in the low half.
            data[k / 2] |= (d & 15) << ((k & 1) * 4);
            sky_light[k / 2] |= sky[i] << ((k & 1) * 4);
        }
        w.item_compound();
        w.byte("Y", s as i8);
        w.byte_array("Blocks", &ids);
        w.byte_array("Data", &data);
        w.byte_array("BlockLight", &block_light);
        w.byte_array("SkyLight", &sky_light);
        w.end();
    }
    w.list("Entities", TagType::Compound, 0);
    w.list("TileEntities", TagType::Compound, 0);
    w.end(); // Level
    w.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spanning_packing_runs_end_to_end() {
        for bits in [4usize, 5, 6, 7, 9, 13] {
            let mask = (1u64 << bits) - 1;
            let values: Vec<u64> = (0..4096u64).map(|i| (i * 2_654_435_761) & mask).collect();
            let mut out = Vec::new();
            pack_spanning(values.iter().copied(), 4096, bits, &mut out);
            assert_eq!(out.len(), (4096 * bits).div_ceil(64), "{bits} bits");
            let read = |i: usize| {
                let (word, shift) = (i * bits / 64, i * bits % 64);
                let mut v = (out[word] as u64) >> shift;
                if shift + bits > 64 {
                    v |= (out[word + 1] as u64) << (64 - shift);
                }
                v & mask
            };
            assert!((0..4096).all(|i| read(i) == values[i]), "{bits} bits");
        }
    }

    fn unpack(longs: &[i64], count: usize, bits: usize) -> Vec<u64> {
        let per_long = 64 / bits;
        let mask = (1u64 << bits) - 1;
        (0..count)
            .map(|i| ((longs[i / per_long] as u64) >> ((i % per_long) * bits)) & mask)
            .collect()
    }

    #[test]
    fn bit_widths() {
        assert_eq!(bits_for(2), 1);
        assert_eq!(bits_for(3), 2);
        assert_eq!(bits_for(4), 2);
        assert_eq!(bits_for(5), 3);
        assert_eq!(bits_for(16), 4);
        assert_eq!(bits_for(17), 5);
        assert_eq!(bits_for(256), 8);
        assert_eq!(bits_for(257), 9);
    }

    #[test]
    fn packing_never_straddles_a_long() {
        for bits in [1usize, 2, 3, 4, 5, 6, 7, 9, 13] {
            let mask = (1u64 << bits) - 1;
            let values: Vec<u64> = (0..4096u64).map(|i| (i * 2_654_435_761) & mask).collect();
            let small: Vec<u16> = values.iter().map(|&v| v as u16).collect();
            let mut out = Vec::new();
            pack(&small, |v| v as u64, bits, &mut out);
            assert_eq!(out.len(), 4096usize.div_ceil(64 / bits), "{bits} bits");
            assert_eq!(unpack(&out, 4096, bits), values, "{bits} bits");
        }
        // Minecraft's own sizes: 4 bits -> 256 longs, 5 bits -> 342 longs.
        let mut out = Vec::new();
        pack(&[1; 4096], |v| v as u64, 4, &mut out);
        assert_eq!(out.len(), 256);
        pack(&[1; 4096], |v| v as u64, 5, &mut out);
        assert_eq!(out.len(), 342);
        pack(&[1; 64], |v| v as u64, 3, &mut out);
        assert_eq!(out.len(), 4);
    }
}
