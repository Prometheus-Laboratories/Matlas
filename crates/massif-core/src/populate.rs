//! Edit ▸ Populate whole map: what the game would grow on the land, laid by
//! Massif as ordinary layers, so that all of it can be painted over, rubbed
//! out or painted again afterwards.
//!
//! Each column is read as the automatic biomes read it (its biome painted,
//! else the one its land calls for; its height, slope and water), and is
//! given, as the game decorates that biome:
//!
//! - *trees*: an object layer of the [tree pack](crate::treepack) — oaks and
//!   birches in a forest, spruces in a taiga, acacias in a savanna —, in
//!   patches as large as the biome's woods, bushes under some of them;
//! - *ground plants*: a ground cover — grass, flowers in patches, ferns,
//!   mushrooms, dead bushes and cacti on sand, snow in snowy biomes;
//! - *water plants*: seagrass and kelp, coral in warm seas, sugar cane on
//!   the banks.
//!
//! Ores are the map's settings of Edit ▸ Ores (laid by Massif's export), and
//! villages are placed by the village brush (see the app); this module finds
//! the sites the game would choose for them ([`village_sites`]).
//!
//! What is painted already stays, unless [`Settings::replace`]; locked
//! layers always do. Everything depends on the seed alone: the same seed
//! over the same map lays the same layers.

use crate::auto::{Ground, Reader, Survey};
use crate::coords::{BlockRect, TILE_AREA, TILE_SIZE, TilePos, local_index};
use crate::history::Edit;
use crate::noise::Noise;
use crate::registry::{Locks, Registry, Slot};
use crate::selection::Selection;
use crate::treepack::TreeKind;
use crate::world::Dimension;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// One family of what Populate lays: whether it is laid, and how much of
/// it, 1 being as the game has it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Family {
    pub on: bool,
    /// From 0 to [`MAX_DENSITY`].
    pub density: f32,
}

/// The most a family's density goes to: half as much again as the game.
pub const MAX_DENSITY: f32 = 2.0;

impl Family {
    pub const fn new(on: bool) -> Self {
        Self { on, density: 1.0 }
    }

    fn amount(&self) -> f32 {
        if self.on { self.density.clamp(0.0, MAX_DENSITY) } else { 0.0 }
    }
}

/// What Populate lays, and how.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub trees: Family,
    pub plants: Family,
    pub water: Family,
    pub ores: Family,
    pub villages: Family,
    /// Lay over what is painted already (the families ticked repainted
    /// from scratch); otherwise painted columns are left as they are.
    pub replace: bool,
    /// In the selection alone (by its weight), rather than over the whole
    /// map.
    pub selection_only: bool,
    pub seed: u64,
    /// Lay nothing near these blocks, layers or structures (a village's
    /// fences and paths): see [`crate::keep_away`].
    pub keep_away: Option<crate::keep_away::KeepAway>,
    /// How each family of biomes is decorated, in the order of
    /// [`Group::ALL`] (one missing: its defaults).
    pub biomes: Vec<Tuning>,
}

/// A family of biomes, decorated alike and tuned together in the dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Group {
    /// Plains, sunflower plains, meadows.
    Plains,
    /// Forests, birch, dark, flower and cherry forests, pale gardens.
    Forest,
    Taiga,
    /// Snowy plains, taigas and slopes, groves, frozen peaks.
    Snowy,
    Jungle,
    /// Swamps and mangrove swamps.
    Swamp,
    Savanna,
    Desert,
    Badlands,
    /// Windswept hills and forests.
    Hills,
}

impl Group {
    pub const ALL: [Group; 10] = [Group::Plains, Group::Forest, Group::Taiga, Group::Snowy, Group::Jungle, Group::Swamp, Group::Savanna, Group::Desert, Group::Badlands, Group::Hills];

    pub fn name(self) -> &'static str {
        match self {
            Group::Plains => "Plains and meadows",
            Group::Forest => "Forests",
            Group::Taiga => "Taigas",
            Group::Snowy => "Snowy lands",
            Group::Jungle => "Jungles",
            Group::Swamp => "Swamps",
            Group::Savanna => "Savannas",
            Group::Desert => "Deserts",
            Group::Badlands => "Badlands",
            Group::Hills => "Windswept hills",
        }
    }

    /// What [`Tuning::extra`] sets for it: the share of the plants that
    /// are cacti in a desert, the bushes under the trees elsewhere.
    pub fn extra(self) -> &'static str {
        if self == Group::Desert { "Cacti" } else { "Bushes" }
    }

    /// The family of the biome `id` (`minecraft:forest`).
    pub fn of(id: &str) -> Option<Group> {
        let name = id.strip_prefix("minecraft:").unwrap_or(id);
        Some(match name {
            "plains" | "sunflower_plains" | "meadow" => Group::Plains,
            "forest" | "flower_forest" | "birch_forest" | "old_growth_birch_forest" | "dark_forest" | "pale_garden" | "cherry_grove" => Group::Forest,
            "taiga" | "old_growth_pine_taiga" | "old_growth_spruce_taiga" => Group::Taiga,
            "jungle" | "sparse_jungle" | "bamboo_jungle" => Group::Jungle,
            "swamp" | "mangrove_swamp" => Group::Swamp,
            "savanna" | "savanna_plateau" | "windswept_savanna" => Group::Savanna,
            "desert" => Group::Desert,
            "badlands" | "eroded_badlands" | "wooded_badlands" => Group::Badlands,
            "windswept_hills" | "windswept_gravelly_hills" | "windswept_forest" => Group::Hills,
            _ if name.starts_with("snowy") || name.starts_with("frozen") || name == "grove" || name == "ice_spikes" || name == "jagged_peaks" => Group::Snowy,
            _ => return None,
        })
    }
}

/// How a family of biomes is decorated, over what the game does.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tuning {
    /// How many trees, 1 being the game's (0 to [`MAX_DENSITY`]).
    pub trees: f32,
    /// From 0 (trees one by one, scattered) to 1 (in woods with wide
    /// clearings).
    pub clumping: f32,
    /// How much of the ground grows plants, 1 being the game's.
    pub plants: f32,
    /// How many of the plants are flowers, 1 being the game's (0 to 3).
    pub flowers: f32,
    /// The bushes under the trees, 1 being the game's; in a desert, the
    /// share of its plants that are cacti (see [`Group::extra`]).
    pub extra: f32,
    /// A tree layer of the map's own (an imported schematic of palms) to
    /// grow in place of the tree pack's: its name, empty for the pack's.
    pub layer: String,
    /// A species to grow in place of the tree pack's (see
    /// [`crate::species`]), by its id: its layer is added to the map. Before
    /// [`Tuning::layer`].
    #[serde(skip_serializing_if = "String::is_empty")]
    pub species: String,
    /// The vegetation groups it grows besides (see [`crate::vegetation`]),
    /// each over a share of its land: patches of a cherry grove in a
    /// forest; a group near water only by the water.
    pub groups: Vec<GroupUse>,
}

/// A vegetation group a family of biomes grows, by its name, and the
/// share of the family's land it grows over (0 to 1).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GroupUse {
    pub name: String,
    pub weight: f32,
}

impl Default for Tuning {
    fn default() -> Self {
        Self { trees: 1.0, clumping: 0.5, plants: 1.0, flowers: 1.0, extra: 1.0, layer: String::new(), species: String::new(), groups: Vec::new() }
    }
}

impl Tuning {
    /// The family's defaults.
    pub fn of(group: Group) -> Self {
        let clumping = match group {
            Group::Plains => 0.15,
            Group::Forest | Group::Taiga => 0.6,
            Group::Jungle => 0.7,
            Group::Snowy | Group::Swamp | Group::Hills => 0.35,
            Group::Savanna | Group::Badlands => 0.05,
            Group::Desert => 0.2,
        };
        let extra = if group == Group::Desert { 0.3 } else { 1.0 };
        let groups = match group {
            Group::Desert => vec![GroupUse { name: "Desert oasis".into(), weight: 0.5 }],
            _ => Vec::new(),
        };
        Self { clumping, extra, groups, ..Self::default() }
    }

    /// The blocks across of the patches its trees grow in.
    fn scale(&self) -> f64 {
        3.0 + 80.0 * self.clumping.clamp(0.0, 1.0) as f64
    }
}

/// Every family's defaults, in the order of [`Group::ALL`].
pub fn default_tunings() -> Vec<Tuning> {
    Group::ALL.iter().map(|g| Tuning::of(*g)).collect()
}

impl Settings {
    /// How the family `group` is decorated.
    pub fn tuning(&self, group: Group) -> Tuning {
        let k = Group::ALL.iter().position(|g| *g == group).unwrap_or(0);
        self.biomes.get(k).cloned().unwrap_or_else(|| Tuning::of(group))
    }

    pub fn tuning_mut(&mut self, group: Group) -> &mut Tuning {
        let k = Group::ALL.iter().position(|g| *g == group).unwrap_or(0);
        while self.biomes.len() <= k {
            let g = Group::ALL[self.biomes.len()];
            self.biomes.push(Tuning::of(g));
        }
        &mut self.biomes[k]
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            trees: Family::new(true),
            plants: Family::new(true),
            water: Family::new(true),
            ores: Family::new(true),
            villages: Family::new(false),
            replace: false,
            selection_only: false,
            seed: 1,
            keep_away: None,
            biomes: default_tunings(),
        }
    }
}

/// Whether column `(x, z)`, at weight `w` (0 to 255) of "Keep away
/// from…", is left as it is: always at 0, never at 255, in between as
/// often as the weight is low, the same columns each time.
fn kept_away(w: u8, x: i32, z: i32, seed: u64) -> bool {
    if w == 255 {
        return false;
    }
    let mut h = (x as u32 as u64) << 32 ^ z as u32 as u64 ^ seed.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    h ^= h >> 33;
    h = h.wrapping_mul(0xff51_afd7_ed55_8ccd);
    h ^= h >> 33;
    (h & 255) as u8 >= w
}

impl Settings {
    /// The weights of "Keep away from…" over the columns of `rect`
    /// (row-major), when it is on.
    fn kept(&self, dim: &Dimension, rect: BlockRect) -> Option<Vec<u8>> {
        self.keep_away.as_ref().filter(|k| k.is_active()).map(|k| k.weights(dim, rect))
    }

    /// Whether it lays anything on the land's columns.
    pub fn lays_layers(&self) -> bool {
        self.trees.on || self.plants.on || self.water.on
    }
}

// ------------------------------------------------------------- recipes --

/// The trees of a biome: one kind of the pack, or a mix of kinds under a
/// name of its own.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TreeSet {
    pub name: &'static str,
    pub kinds: &'static [(TreeKind, u16)],
    /// Whether its trees stand on soil only (not on the snow of snowy
    /// biomes, painted as a terrain of snow).
    pub soil_only: bool,
}

const fn one(kind: TreeKind) -> TreeSet {
    TreeSet { name: kind.name(), kinds: one_kind(kind), soil_only: true }
}

const fn one_kind(kind: TreeKind) -> &'static [(TreeKind, u16)] {
    match kind {
        TreeKind::BigOak => &[(TreeKind::BigOak, 1)],
        TreeKind::Birch => &[(TreeKind::Birch, 1)],
        TreeKind::PaleOak => &[(TreeKind::PaleOak, 1)],
        TreeKind::Cherry => &[(TreeKind::Cherry, 1)],
        TreeKind::Acacia => &[(TreeKind::Acacia, 1)],
        TreeKind::Willow => &[(TreeKind::Willow, 1)],
        TreeKind::Rainforest => &[(TreeKind::Rainforest, 1)],
        TreeKind::SlenderSpruce => &[(TreeKind::SlenderSpruce, 1)],
        TreeKind::Fir => &[(TreeKind::Fir, 1)],
        TreeKind::Dead => &[(TreeKind::Dead, 1)],
        _ => &[(TreeKind::Bush, 1)],
    }
}

/// The tree sets, in the order they are added to a map.
pub const TREE_SETS: [TreeSet; 14] = [
    one(TreeKind::BigOak),
    TreeSet { name: "Oak and birch forest", kinds: &[(TreeKind::BigOak, 4), (TreeKind::Birch, 1)], soil_only: true },
    one(TreeKind::Birch),
    TreeSet { name: "Dark forest", kinds: &[(TreeKind::BigOak, 3), (TreeKind::PaleOak, 1)], soil_only: true },
    one(TreeKind::PaleOak),
    one(TreeKind::Cherry),
    TreeSet { name: "Taiga forest", kinds: &[(TreeKind::TallSpruce, 2), (TreeKind::Fir, 2)], soil_only: true },
    TreeSet { name: "Old-growth taiga", kinds: &[(TreeKind::Redwood, 1), (TreeKind::TallSpruce, 2)], soil_only: true },
    TreeSet { name: "Snowy firs", kinds: &[(TreeKind::Fir, 1)], soil_only: false },
    one(TreeKind::SlenderSpruce),
    one(TreeKind::Acacia),
    one(TreeKind::Rainforest),
    one(TreeKind::Willow),
    TreeSet { name: "Sparse acacias", kinds: &[(TreeKind::Acacia, 3), (TreeKind::Dead, 1)], soil_only: false },
];
const OAKS: u8 = 0;
const OAK_BIRCH: u8 = 1;
const BIRCHES: u8 = 2;
const DARK: u8 = 3;
const PALE: u8 = 4;
const CHERRY: u8 = 5;
const TAIGA: u8 = 6;
const OLD_TAIGA: u8 = 7;
const SNOWY_FIRS: u8 = 8;
const SLENDER: u8 = 9;
const ACACIA: u8 = 10;
const JUNGLE: u8 = 11;
const WILLOW: u8 = 12;
const DRY_ACACIA: u8 = 13;

/// The ground covers Populate paints, by name: a new map's own, or one of
/// the plant presets (see [`crate::packs`]), in the order they are added.
pub const COVERS: [&str; 18] = [
    "Grass",
    "Tall grass",
    "Flowers",
    "Ferns",
    "Mushrooms",
    "Dead bushes",
    "Snow",
    "Seagrass",
    "Sunflower field",
    "Flower mix",
    "Pink petals",
    "Swamp flowers",
    "Pale garden",
    "Dry grass",
    "Desert plants",
    "Seagrass and kelp",
    "Sugar cane",
    "Cacti",
];
const GRASS: u8 = 0;
const TALL_GRASS: u8 = 1;
const FLOWERS: u8 = 2;
const FERNS: u8 = 3;
const MUSHROOMS: u8 = 4;
const DEAD_BUSHES: u8 = 5;
const SNOW: u8 = 6;
const SEAGRASS: u8 = 7;
const SUNFLOWERS: u8 = 8;
const FLOWER_MIX: u8 = 9;
const PETALS: u8 = 10;
const SWAMP_FLOWERS: u8 = 11;
const PALE_GARDEN: u8 = 12;
const DRY_GRASS: u8 = 13;
const KELP: u8 = 15;
const CANE: u8 = 16;
const CACTI: u8 = 17;
/// The covers that are mostly flowers, made more or fewer by
/// [`Tuning::flowers`].
const FLOWERY: [u8; 5] = [FLOWERS, SUNFLOWERS, FLOWER_MIX, PETALS, SWAMP_FLOWERS];
const CORAL: &str = "Coral garden";

/// What lies under a biome's water.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Water {
    /// Seagrass and kelp, as the game's oceans and cold oceans.
    Kelp,
    /// Coral, as in warm oceans.
    Coral,
    /// Seagrass, as in rivers, lakes and lukewarm seas.
    Seagrass,
    /// Nothing (frozen seas).
    Bare,
}

/// How the game decorates a biome.
#[derive(Debug, Clone, Copy)]
struct Recipe {
    /// Its trees, and the share of its land they stand on.
    trees: Option<(u8, f32)>,
    /// Bushes under the trees, and the share of the woods they grow in.
    bushes: f32,
    /// Its ground covers, with weights: each patch grows one.
    plants: &'static [(u8, u16)],
    /// The share of its ground that grows something.
    plant_share: f32,
    /// Plants on any ground (sand, snow), not on soil alone.
    any_ground: bool,
    water: Water,
    /// No sugar cane on its banks (snowy, frozen).
    cold: bool,
    /// Trees by the water, and the share of the land within
    /// [`BY_WATER`] blocks of it they stand on: willows on a swamp's
    /// banks (a desert's oasis is a vegetation group).
    by_water: Option<(u8, f32)>,
    /// Some of its plants are cacti, as [`Tuning::extra`] says.
    cacti: bool,
}

const NONE: Recipe = Recipe { trees: None, bushes: 0.0, plants: &[], plant_share: 0.0, any_ground: false, water: Water::Seagrass, cold: false, by_water: None, cacti: false };

/// Blocks from the water within which trees of [`Recipe::by_water`] grow.
const BY_WATER: f32 = 7.0;

/// Land is arid, a desert or a badlands for Populate whatever its biome,
/// where this share of the dry ground around is sand, red sand or
/// terracotta (see [`crate::auto::Facts::arid`]).
const ARID_SHARE: f32 = 0.5;

/// The recipe of a biome, by its id (`minecraft:forest`). A biome the
/// game does not have (a mod's) grows grass, as a plain.
fn recipe(id: &str) -> Recipe {
    let name = id.strip_prefix("minecraft:").unwrap_or(id);
    let snowy = Recipe { plants: &[(SNOW, 1)], plant_share: 1.0, any_ground: true, cold: true, water: Water::Bare, ..NONE };
    match name {
        "plains" => Recipe { trees: Some((OAK_BIRCH, 0.035)), bushes: 0.1, plants: &[(GRASS, 6), (TALL_GRASS, 3), (FLOWERS, 2), (FLOWER_MIX, 1)], plant_share: 1.0, ..NONE },
        "sunflower_plains" => Recipe { trees: Some((OAKS, 0.02)), plants: &[(GRASS, 5), (TALL_GRASS, 2), (SUNFLOWERS, 3), (FLOWERS, 1)], plant_share: 1.0, ..NONE },
        "meadow" => Recipe { plants: &[(TALL_GRASS, 3), (FLOWERS, 3), (FLOWER_MIX, 2), (GRASS, 2)], plant_share: 1.0, ..NONE },
        "forest" => Recipe { trees: Some((OAK_BIRCH, 1.0)), bushes: 0.25, plants: &[(GRASS, 6), (FERNS, 2), (FLOWERS, 1), (MUSHROOMS, 1)], plant_share: 0.9, ..NONE },
        "flower_forest" => Recipe { trees: Some((OAK_BIRCH, 0.45)), bushes: 0.15, plants: &[(FLOWER_MIX, 4), (FLOWERS, 3), (GRASS, 2)], plant_share: 1.0, ..NONE },
        "birch_forest" | "old_growth_birch_forest" => Recipe { trees: Some((BIRCHES, 1.0)), bushes: 0.15, plants: &[(GRASS, 5), (FLOWERS, 1), (FERNS, 1)], plant_share: 0.9, ..NONE },
        "dark_forest" => Recipe { trees: Some((DARK, 1.0)), bushes: 0.4, plants: &[(GRASS, 3), (MUSHROOMS, 2), (FERNS, 1)], plant_share: 0.8, ..NONE },
        "pale_garden" => Recipe { trees: Some((PALE, 1.0)), plants: &[(PALE_GARDEN, 1)], plant_share: 0.9, ..NONE },
        "cherry_grove" => Recipe { trees: Some((CHERRY, 0.7)), plants: &[(PETALS, 3), (GRASS, 2)], plant_share: 1.0, ..NONE },
        "taiga" => Recipe { trees: Some((TAIGA, 0.85)), bushes: 0.15, plants: &[(FERNS, 3), (GRASS, 2), (MUSHROOMS, 1)], plant_share: 0.9, ..NONE },
        "old_growth_pine_taiga" | "old_growth_spruce_taiga" => Recipe { trees: Some((OLD_TAIGA, 0.95)), bushes: 0.2, plants: &[(FERNS, 4), (MUSHROOMS, 1), (GRASS, 1)], plant_share: 0.9, ..NONE },
        "snowy_taiga" => Recipe { trees: Some((SNOWY_FIRS, 0.55)), ..snowy },
        "grove" => Recipe { trees: Some((SNOWY_FIRS, 0.45)), ..snowy },
        "snowy_plains" | "ice_spikes" => Recipe { trees: Some((SNOWY_FIRS, 0.015)), ..snowy },
        "snowy_slopes" | "frozen_peaks" | "jagged_peaks" | "snowy_beach" | "frozen_river" => snowy,
        "windswept_hills" | "windswept_gravelly_hills" => Recipe { trees: Some((SLENDER, 0.12)), plants: &[(GRASS, 1)], plant_share: 0.7, ..NONE },
        "windswept_forest" => Recipe { trees: Some((SLENDER, 0.6)), plants: &[(GRASS, 3), (FERNS, 1)], plant_share: 0.8, ..NONE },
        "savanna" | "savanna_plateau" | "windswept_savanna" => Recipe { trees: Some((ACACIA, 0.08)), bushes: 0.15, plants: &[(TALL_GRASS, 4), (DRY_GRASS, 3), (GRASS, 2)], plant_share: 1.0, ..NONE },
        // Sand: dead bushes and cacti, no grass; palms at an oasis.
        "desert" => Recipe { plants: &[(DEAD_BUSHES, 1)], cacti: true, plant_share: 1.0, any_ground: true, ..NONE },
        "badlands" | "eroded_badlands" => Recipe { trees: Some((DRY_ACACIA, 0.012)), plants: &[(DEAD_BUSHES, 1)], plant_share: 1.0, any_ground: true, ..NONE },
        "wooded_badlands" => Recipe { trees: Some((OAKS, 0.25)), plants: &[(DEAD_BUSHES, 2), (DRY_GRASS, 1)], plant_share: 1.0, any_ground: true, ..NONE },
        "jungle" => Recipe { trees: Some((JUNGLE, 1.0)), bushes: 0.6, plants: &[(FERNS, 3), (GRASS, 2), (TALL_GRASS, 2)], plant_share: 1.0, ..NONE },
        "sparse_jungle" => Recipe { trees: Some((JUNGLE, 0.3)), bushes: 0.3, plants: &[(FERNS, 2), (GRASS, 3)], plant_share: 1.0, ..NONE },
        "bamboo_jungle" => Recipe { trees: Some((JUNGLE, 0.4)), bushes: 0.4, plants: &[(FERNS, 3), (GRASS, 2)], plant_share: 1.0, ..NONE },
        "swamp" => Recipe { trees: Some((WILLOW, 0.25)), by_water: Some((WILLOW, 0.6)), plants: &[(GRASS, 3), (SWAMP_FLOWERS, 1), (MUSHROOMS, 1)], plant_share: 0.9, ..NONE },
        "mangrove_swamp" => Recipe { trees: Some((WILLOW, 0.5)), by_water: Some((WILLOW, 0.85)), bushes: 0.3, plants: &[(GRASS, 1)], plant_share: 0.7, ..NONE },
        "mushroom_fields" => Recipe { plants: &[(MUSHROOMS, 1)], plant_share: 1.0, any_ground: true, ..NONE },
        "beach" | "stony_shore" | "stony_peaks" | "river" => NONE,
        "warm_ocean" => Recipe { water: Water::Coral, ..NONE },
        "lukewarm_ocean" | "deep_lukewarm_ocean" => NONE,
        "ocean" | "deep_ocean" | "cold_ocean" | "deep_cold_ocean" => Recipe { water: Water::Kelp, ..NONE },
        "frozen_ocean" | "deep_frozen_ocean" => Recipe { water: Water::Bare, cold: true, ..NONE },
        _ if name.starts_with("snowy") || name.starts_with("frozen") => snowy,
        _ => Recipe { plants: &[(GRASS, 1)], plant_share: 1.0, ..NONE },
    }
}

// ------------------------------------------------------------ the layers --

/// The layers Populate may paint, by their numbers in a registry: the ones
/// of the map, or added to it.
#[derive(Debug, Clone)]
struct Kit {
    trees: Vec<u16>,
    bushes: u16,
    covers: Vec<u16>,
    coral: u16,
    /// The vegetation groups the families grow: each one's object layer
    /// and cover.
    groups: Vec<(crate::vegetation::VegetationGroup, Option<u16>, Option<u16>)>,
}

/// The vegetation groups `settings` grows, each once, in the order of the
/// families: the map's, else Massif's.
fn groups_of(settings: &Settings, reg: &Registry) -> Vec<crate::vegetation::VegetationGroup> {
    let mut out: Vec<crate::vegetation::VegetationGroup> = Vec::new();
    for g in Group::ALL {
        for u in settings.tuning(g).groups.iter().filter(|u| u.weight > 0.0) {
            if !out.iter().any(|o| o.name == u.name)
                && let Some(group) = crate::vegetation::find(reg, &u.name)
            {
                out.push(group);
            }
        }
    }
    out
}

/// Install everything Populate may paint into `reg`, in a fixed order.
fn install_all(reg: &mut Registry, settings: &Settings) -> Kit {
    let trees = TREE_SETS.iter().map(|set| install_set(set, reg)).collect();
    let bushes = TreeKind::Bush.install(reg);
    let covers = COVERS.iter().map(|name| install_cover(name, reg)).collect();
    let coral = install_cover(CORAL, reg);
    let groups = groups_of(settings, reg)
        .into_iter()
        .map(|g| {
            let (layer, cover) = crate::vegetation::install(&g, reg);
            (g, layer, cover)
        })
        .collect();
    Kit { trees, bushes, covers, coral, groups }
}

/// The object layer of `set` in `reg`, added if it has none.
fn install_set(set: &TreeSet, reg: &mut Registry) -> u16 {
    if let [(kind, _)] = set.kinds
        && set.soil_only
        && set.name == kind.name()
    {
        return kind.install(reg);
    }
    let before = reg.object_layers.len();
    let n = crate::treepack::install_mix(set.name, set.kinds, reg);
    if reg.object_layers.len() > before {
        let layer = &mut reg.object_layers[n as usize - 1];
        layer.soil_only = set.soil_only;
        if set.kinds.len() > 1 {
            layer.color = mix_color(set.kinds);
        }
    }
    n
}

fn mix_color(kinds: &[(TreeKind, u16)]) -> [u8; 3] {
    let total: u32 = kinds.iter().map(|k| k.1 as u32).sum::<u32>().max(1);
    std::array::from_fn(|c| (kinds.iter().map(|k| k.0.color()[c] as u32 * k.1 as u32).sum::<u32>() / total) as u8)
}

/// The plants a forest's floor may grow, by name: Populate's ground covers
/// of dry land, then the plant presets it does not lay.
pub fn floor_plants() -> Vec<&'static str> {
    let wet_or_bare = ["Snow", "Seagrass", "Seagrass and kelp", "Sugar cane", "Cacti", "Grass"];
    let mut out: Vec<&str> = COVERS.iter().copied().filter(|c| !wet_or_bare.contains(c)).collect();
    for p in crate::packs::PLANT_PRESETS {
        if !out.contains(&p.name) && !wet_or_bare.contains(&p.name) {
            out.push(p.name);
        }
    }
    out
}

/// The cover named `name` in `reg`, added as Populate adds it if the map
/// has none; none if no cover nor preset has that name.
pub fn cover_named(name: &str, reg: &mut Registry) -> Option<u16> {
    let name = name.trim();
    if name.is_empty() {
        return None;
    }
    let known = reg.cover_by_name(name).is_some() || COVERS.contains(&name) || crate::registry::vanilla_covers().iter().any(|c| c.name == name) || crate::packs::PLANT_PRESETS.iter().any(|p| p.name == name);
    known.then(|| install_cover(name, reg))
}

/// The cover named `name` in `reg`: the map's, a new map's own, or a plant
/// preset's, added if it has none.
fn install_cover(name: &str, reg: &mut Registry) -> u16 {
    if let Some(n) = reg.cover_by_name(name) {
        return n;
    }
    if let Some(def) = crate::registry::vanilla_covers().into_iter().find(|c| c.name == name) {
        return reg.add_cover(def);
    }
    if name == COVERS[CACTI as usize] {
        let mut cacti = crate::registry::CoverDef::new(name, [86, 130, 52], &[("minecraft:cactus", 1)], 0.012);
        cacti.soil_only = false;
        cacti.height = [1, 3];
        return reg.add_cover(cacti);
    }
    let preset = crate::packs::PLANT_PRESETS.iter().find(|p| p.name == name).expect("Populate's covers are a new map's or presets");
    preset.install(reg)
}

// ---------------------------------------------------------- vegetation --

/// The palette of the Layers panel the vegetation annotations are sorted
/// into.
pub const VEGETATION_PALETTE: &str = "Vegetation";

/// The vegetation layers: annotation layers that say how much grows on a
/// column (a real place's land cover writes them, see
/// [`crate::landcover`]); Populate grows that share of what it
/// would, the plants a little more. Their names, how much grows, colours.
pub const VEGETATION: [(&str, f32, f32, [u8; 3]); 5] = [
    ("Dense vegetation", 1.0, 1.0, [34, 110, 52]),
    ("Open vegetation", 0.35, 1.0, [104, 150, 60]),
    ("Grassland", 0.04, 1.0, [170, 196, 96]),
    ("Sparse vegetation", 0.0, 0.3, [206, 188, 130]),
    ("No vegetation", 0.0, 0.0, [150, 150, 150]),
];

/// The annotation numbers of the vegetation layers in `reg`, added if it
/// has none, in the order of [`VEGETATION`].
pub fn install_vegetation(reg: &mut Registry) -> [u16; 5] {
    let pal = &mut reg.annotations;
    VEGETATION.map(|(name, _, _, rgb)| {
        if let Some(k) = pal.custom.iter().position(|c| c.name == name && !c.removed) {
            return (k + crate::annotations::PRESETS as usize + 1) as u16;
        }
        let mut c = crate::annotations::CustomColor::new(rgb);
        c.name = name.to_owned();
        c.palette = VEGETATION_PALETTE.to_owned();
        c.opacity = 45;
        pal.custom.push(c);
        (pal.custom.len() + crate::annotations::PRESETS as usize) as u16
    })
}

/// The share of trees and of plants that grows under each annotation
/// number of `reg` (`None`: not a vegetation layer).
fn vegetation_of(reg: &Registry) -> Vec<Option<(f32, f32)>> {
    let pal = &reg.annotations;
    let mut out = vec![None; pal.custom.len() + crate::annotations::PRESETS as usize + 1];
    for (k, c) in pal.custom.iter().enumerate() {
        if c.removed {
            continue;
        }
        if let Some(v) = VEGETATION.iter().find(|v| v.0 == c.name) {
            out[k + crate::annotations::PRESETS as usize + 1] = Some((v.1, v.2));
        }
    }
    out
}

// ------------------------------------------------------------- the noise --

/// Noise in patches, made even: a share `s` of the land is under `s`,
/// whatever the share.
struct Patches {
    noise: Noise,
    sorted: Vec<f64>,
}

impl Patches {
    fn new(seed: u64, salt: u64) -> Self {
        let noise = Noise::new(seed).derive(salt);
        let mut sorted: Vec<f64> = (0..4096).map(|i| fbm(&noise, i as f64 * 7.318_712_3 + 0.37, i as f64 * 3.143_915_1 + 0.71)).collect();
        sorted.sort_unstable_by(f64::total_cmp);
        Self { noise, sorted }
    }

    /// The patches at `(x, z)`, `scale` blocks across, from 0 to 1, even.
    fn at(&self, x: i32, z: i32, scale: f64) -> f32 {
        let v = fbm(&self.noise, x as f64 / scale, z as f64 / scale);
        self.sorted.partition_point(|&s| s < v) as f32 / self.sorted.len() as f32
    }
}

fn fbm(noise: &Noise, x: f64, z: f64) -> f64 {
    noise.get(x, z) + 0.5 * noise.get(x * 2.03 + 11.1, z * 2.03 - 5.3)
}

/// A number from 0 to 1 for column `(x, z)`, its own.
fn grain(seed: u64, x: i32, z: i32, salt: u64) -> f32 {
    let mut h = seed ^ salt.wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ (x as u32 as u64).wrapping_mul(0xbf58_476d_1ce4_e5b9) ^ (z as u32 as u64).wrapping_mul(0x94d0_49bb_1331_11eb);
    h ^= h >> 31;
    h = h.wrapping_mul(0xd6e8_feb8_6659_fd93);
    h ^= h >> 32;
    (h >> 40) as f32 / (1u64 << 24) as f32
}

// -------------------------------------------------------------- deciding --

/// A plane value meaning "leave the column as it is".
const LEAVE: u16 = u16::MAX;

/// The planes Populate paints: cover, base object layer, sub-canopy.
const PLANES: usize = 3;

/// A biome's recipe as tuned in the dialog, its layers numbered.
#[derive(Debug, Clone)]
struct Rule {
    r: Recipe,
    /// Its trees: their layer, the share of the land they stand on, and
    /// whether on soil alone.
    trees: Option<(u16, f32, bool)>,
    by_water: Option<(u16, f32, bool)>,
    bushes: f32,
    /// Its covers, with their weights summed up to 1.
    plants: Vec<(u16, f32)>,
    /// The share of its ground that grows plants.
    plant_share: f32,
    /// Its vegetation groups: their share, object layer, cover, and
    /// whether by the water only.
    groups: Vec<(f32, Option<u16>, Option<u16>, bool)>,
    /// The blocks across of the patches its trees grow in.
    scale: f64,
}

impl Rule {
    fn new(r: Recipe, group: Option<Group>, settings: &Settings, kit: &Kit, reg: &Registry) -> Self {
        let t = group.map_or_else(Tuning::default, |g| settings.tuning(g));
        // A tree layer of the map's own, picked for the family, in place
        // of the pack's.
        let own = (!t.layer.is_empty()).then(|| reg.object_layers.iter().position(|l| l.name == t.layer).map(|k| (k as u16 + 1, reg.object_layers[k].soil_only))).flatten();
        let set = |(set, share): (u8, f32)| {
            let (layer, soil) = own.unwrap_or((kit.trees[set as usize], TREE_SETS[set as usize].soil_only));
            (layer, share * t.trees.clamp(0.0, MAX_DENSITY), soil)
        };
        let mut plants: Vec<(u16, f32)> = Vec::new();
        let total: f32 = r.plants.iter().map(|p| p.1 as f32).sum();
        for &(c, w) in r.plants {
            let w = w as f32 / total.max(1.0) * if FLOWERY.contains(&c) { t.flowers.clamp(0.0, 3.0) } else { 1.0 };
            plants.push((kit.covers[c as usize], w));
        }
        if r.cacti {
            let cacti = t.extra.clamp(0.0, 1.0);
            for p in &mut plants {
                p.1 *= 1.0 - cacti;
            }
            plants.push((kit.covers[CACTI as usize], cacti));
        }
        plants.retain(|p| p.1 > 0.0);
        let sum: f32 = plants.iter().map(|p| p.1).sum();
        if sum > 0.0 {
            for p in &mut plants {
                p.1 /= sum;
            }
        } else {
            plants.clear();
        }
        let bushes = if r.cacti { 0.0 } else { r.bushes * t.extra.clamp(0.0, MAX_DENSITY) };
        let groups = t.groups.iter().filter_map(|u| kit.groups.iter().find(|g| g.0.name == u.name).map(|g| (u.weight.clamp(0.0, 1.0), g.1, g.2, g.0.near_water))).collect();
        // Patches as large as the woods: sparse trees in small clumps.
        let share = r.trees.map_or(0.0, |t| t.1);
        let scale = t.scale() * if share < 0.2 { 0.35 } else { 1.0 };
        Self { r, trees: r.trees.map(set), by_water: r.by_water.map(set), bushes, plants, plant_share: r.plant_share * t.plants.clamp(0.0, MAX_DENSITY), scale: scale.max(3.0), groups }
    }
}

/// Everything a column's choice needs, read once for a pass.
struct Chooser<'a> {
    reader: &'a Reader<'a>,
    settings: &'a Settings,
    sea: f32,
    /// The rule of each biome of the registry, by its number.
    rules: Vec<Rule>,
    /// A desert's and a badlands' rules, for arid land whatever its biome.
    arid: [Rule; 2],
    grounds: Vec<Ground>,
    kit: Kit,
    /// The trees and plants a column's annotation lets grow, by its number
    /// (see [`VEGETATION`]).
    vegetation: Vec<Option<(f32, f32)>>,
    /// Where structures stand: no trees nor plants there.
    taken: Vec<BlockRect>,
    woods: Patches,
    clumps: Patches,
    kinds: Patches,
    bush: Patches,
    canes: Patches,
    /// Where each vegetation group grows.
    stands: Patches,
    /// The heights of the hills, mountains and peaks over the sea.
    mountains: f32,
    peaks: f32,
}

impl<'a> Chooser<'a> {
    fn new(reader: &'a Reader<'a>, rules: &crate::auto::AutoRules, reg: &Registry, sea: i32, settings: &'a Settings, kit: Kit, dim: &Dimension) -> Self {
        let seed = settings.seed;
        let rule = |id: &str| Rule::new(recipe(id), Group::of(id), settings, &kit, reg);
        Self {
            reader,
            settings,
            sea: sea as f32,
            rules: reg.biomes.iter().map(|b| rule(&b.id)).collect(),
            arid: [rule("minecraft:desert"), rule("minecraft:badlands")],
            grounds: Ground::of_terrains(reg),
            vegetation: vegetation_of(reg),
            kit,
            taken: dim.structures.iter().map(|s| BlockRect::new(s.min[0] - 2, s.min[2] - 2, s.max[0] + 3, s.max[2] + 3)).collect(),
            woods: Patches::new(seed, 1),
            clumps: Patches::new(seed, 2),
            kinds: Patches::new(seed, 3),
            bush: Patches::new(seed, 4),
            canes: Patches::new(seed, 5),
            stands: Patches::new(seed, 6),
            mountains: rules.land.mountains,
            peaks: rules.land.peaks,
        }
    }

    /// The trees and plants annotation `n` lets grow, all where it says
    /// nothing.
    fn vegetation(&self, n: u16) -> Option<(f32, f32)> {
        self.vegetation.get(n as usize).copied().flatten()
    }

    /// What column `(x, z)` is given, plane by plane ([`LEAVE`]: left as
    /// it is; 0: nothing, where a family ticked has it), its vegetation
    /// annotation being `veg` (see [`VEGETATION`]).
    fn choose(&self, s: &Survey, x: i32, z: i32, veg: u16) -> [u16; PLANES] {
        let mut out = [LEAVE; PLANES];
        let Some(f) = s.facts(x, z) else { return out };
        let biome = if f.biome != 0 { f.biome } else { self.reader.biome(s, x, z).map_or(0, |b| b.0) };
        let Some(rule) = self.rules.get(biome as usize) else { return out };
        // Land mostly of sand, red sand and terracotta around is a desert
        // or a badlands whatever biome it was painted (a Terrain graph's
        // savanna on the coarse dirt of a canyon, a jungle by its river):
        // what the game grows there, no trees.
        let rule = if f.arid >= ARID_SHARE { &self.arid[f.red as usize] } else { rule };
        let r = &rule.r;
        if self.taken.iter().any(|t| t.contains(x, z)) {
            return out;
        }
        let layer = self.vegetation(veg);
        let veg = layer.unwrap_or((1.0, 1.0));
        let st = self.settings;
        let seed = st.seed;
        let (trees, plants, water) = (st.trees.amount() * veg.0, st.plants.amount() * veg.1, st.water.amount());
        if f.depth > 0.0 {
            if st.water.on {
                let cover = match r.water {
                    _ if f.depth < 1.5 || f.slope > 60.0 => None,
                    Water::Bare => None,
                    Water::Coral if f.depth <= 12.0 => Some(self.kit.coral),
                    Water::Kelp if f.depth >= 6.0 => Some(self.kit.covers[KELP as usize]),
                    _ => Some(self.kit.covers[SEAGRASS as usize]),
                };
                // Meadows of seagrass, kelp forests: in patches.
                out[0] = cover.filter(|_| self.clumps.at(x, z, 40.0) < 0.6 * water).unwrap_or(0);
            }
            if st.trees.on {
                out[1] = 0;
                out[2] = 0;
            }
            return out;
        }
        let ground = self.grounds.get(f.terrain as usize).copied().unwrap_or(Ground::Grass);
        let soil = matches!(ground, Ground::Grass | Ground::ForestFloor | Ground::Moss | Ground::Mud | Ground::Mycelium);
        // The vegetation group the column grows, if any: by the water, one
        // near water only, as much less as it is further; elsewhere the
        // others, each over its share of the land, in patches.
        let group = {
            // (Land the vegetation layer says is wooded counts as by the
            // water: a desert's palm groves.)
            let wet = if layer.is_some_and(|v| v.0 >= 0.9) { 0.0 } else { f.water };
            let near = rule.groups.iter().filter(|g| g.3 && wet <= BY_WATER).find(|g| grain(seed, x, z, 21) < g.0 * (1.0 - wet / (BY_WATER + 1.0)) * 2.0);
            near.or_else(|| {
                let at = self.stands.at(x, z, 48.0);
                let mut sum = 0.0;
                rule.groups.iter().filter(|g| !g.3).find(|g| {
                    sum += g.0;
                    at < sum
                })
            })
        };
        // Sugar cane: on a bank, by water at its foot.
        let bank = st.water.on && !r.cold && f.slope < 40.0 && matches!(ground, Ground::Grass | Ground::Sand | Ground::RedSand | Ground::Mud | Ground::ForestFloor | Ground::Moss) && {
            [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|&(dx, dz)| s.facts(x + dx, z + dz).is_some_and(|n| n.depth > 0.0 && (n.level - f.height).abs() < 0.5))
        };
        if bank && self.canes.at(x, z, 12.0) < 0.35 * water {
            out[0] = self.kit.covers[CANE as usize];
        } else if st.plants.on {
            let grows = (soil || r.any_ground) && f.slope < 50.0 && !(r.any_ground && r.plants == [(SNOW, 1)] && ground == Ground::Snow);
            let share = rule.plant_share * plants;
            let group_cover = group.and_then(|g| g.2);
            let grows = grows || (group_cover.is_some() && f.slope < 50.0);
            out[0] = if let Some(c) = group_cover.filter(|_| grows && (plants >= 1.0 || grain(seed, x, z, 11) < plants)) {
                c
            } else if grows && !rule.plants.is_empty() && (share >= 1.0 || grain(seed, x, z, 11) < share) {
                let mut at = self.kinds.at(x, z, 18.0);
                let mut cover = rule.plants[rule.plants.len() - 1].0;
                for &(c, w) in &rule.plants {
                    if at < w {
                        cover = c;
                        break;
                    }
                    at -= w;
                }
                cover
            } else {
                0
            };
        }
        if st.trees.on {
            out[1] = 0;
            out[2] = 0;
            let over = f.height - self.sea;
            // Thinning out towards the tree line, none on the peaks.
            let high = if over >= self.peaks {
                0.0
            } else if over >= self.mountains {
                1.0 - (over - self.mountains) / (self.peaks - self.mountains).max(1.0)
            } else {
                1.0
            };
            let stands = |soil_only: bool| f.slope < 38.0 && (soil || (!soil_only && ground != Ground::Rock));
            // By the water first (palms at an oasis, willows on a bank),
            // thinning out away from it.
            let near = rule.by_water.filter(|_| f.water <= BY_WATER).map(|(layer, share, soil_only)| (layer, share * (1.0 - f.water / (BY_WATER + 1.0)), soil_only));
            // A group's trees in its patches, by the water for one near
            // water, at the family's share (half of it at least).
            let own = group.and_then(|g| g.1.map(|layer| (layer, if g.3 { 1.0 } else { rule.trees.map_or(0.5, |t| t.1.max(0.5)) }, !g.3)));
            let choice = [own, near, rule.trees].into_iter().flatten().find(|&(_, share, soil_only)| {
                let share = share * trees * high;
                stands(soil_only) && share > 0.0 && self.woods.at(x, z, rule.scale) < share
            });
            if let Some((layer, _, _)) = choice {
                out[1] = layer;
                if rule.bushes > 0.0 && self.bush.at(x, z, 24.0) < rule.bushes * trees.min(1.0) {
                    out[2] = self.kit.bushes;
                }
            }
        }
        out
    }
}

/// What a column becomes on a plane: `want` (or [`LEAVE`]) where it is
/// `now`. A painted layer stays unless `replace`; a locked one always does.
#[inline]
fn decide(now: u16, want: u16, replace: bool, locks: &Locks, slot: Slot) -> Option<u16> {
    if want == LEAVE || want == now || (now != 0 && (!replace || locks.holds(slot, now))) {
        return None;
    }
    Some(want)
}

// -------------------------------------------------------------- the pass --

/// How far a pass is, and how to stop it (the automatic tools' own).
pub use crate::auto::Steps;

/// What Populate laid on the land.
#[derive(Debug, Default)]
pub struct Laid {
    /// The tiles it changed.
    pub tiles: Vec<TilePos>,
    /// Columns given a cover, trees, bushes (0: cleared, with Replace).
    pub covers: usize,
    pub trees: usize,
    pub bushes: usize,
    /// The map's registry with the layers it added, if it added any.
    pub registry: Option<Registry>,
    /// The names of the layers it painted, and on how many columns.
    pub layers: Vec<(String, usize)>,
    pub cancelled: bool,
}

/// Tiles read together, as squares this many tiles on a side.
const BLOCK: i32 = 4;
/// Squares worked on together, between two coolings of the map.
const BATCH: usize = 32;
const KEEP_HOT: usize = 2048;

/// Lay trees, plants and water plants over the ground of the dimension
/// `edit` works on — within `area` by its weight, when given — as
/// `settings` asks, its land read with `rules`. The registry `reg` is the
/// map's: the layers it needs are added to a copy of it, returned in
/// [`Laid::registry`], which the map must take with the tiles.
pub fn lay(edit: &mut Edit, reg: &Registry, rules: &crate::auto::AutoRules, sea: i32, settings: &Settings, area: Option<&Arc<Selection>>, steps: &Steps) -> Laid {
    let mut laid = Laid::default();
    if !settings.lays_layers() {
        return laid;
    }
    let original = reg;
    let (with, settings) = with_species(reg, settings);
    let (reg, settings) = (&with, &settings);
    let mut all = reg.clone();
    let kit = install_all(&mut all, settings);
    let base = crate::auto::base_terrain(edit.dim(), reg);
    let reader = Reader::new(rules, reg, sea).with_base(base);
    let chooser = Chooser::new(&reader, rules, reg, sea, settings, kit.clone(), edit.dim());
    let locks = Locks::of(reg);
    // The tiles by squares, the squares row by row (see `auto`).
    let mut squares: HashMap<(i32, i32), Vec<TilePos>> = HashMap::new();
    for pos in edit.dim().ground().positions().filter(|p| area.is_none_or(|s| s.tile(*p).is_some())) {
        squares.entry((pos.x.div_euclid(BLOCK), pos.z.div_euclid(BLOCK))).or_default().push(pos);
    }
    let mut squares: Vec<((i32, i32), Vec<TilePos>)> = squares.into_iter().collect();
    squares.sort_unstable_by_key(|((x, z), _)| (*z, *x));
    steps.total.store(squares.iter().map(|s| s.1.len()).sum(), Ordering::Relaxed);
    steps.done.store(0, Ordering::Relaxed);
    let everywhere = BlockRect::new(i32::MIN, i32::MIN, i32::MAX, i32::MAX);
    // Columns painted with each value of each plane, to name the layers
    // and to drop those added but not used.
    let used: [Vec<AtomicUsize>; PLANES] = [
        (0..=all.covers.len()).map(|_| AtomicUsize::new(0)).collect(),
        (0..=all.object_layers.len()).map(|_| AtomicUsize::new(0)).collect(),
        (0..=all.object_layers.len()).map(|_| AtomicUsize::new(0)).collect(),
    ];
    let reach = (reader.margin() + TILE_SIZE - 1) / TILE_SIZE;
    for batch in squares.chunks(BATCH) {
        if steps.cancel.load(Ordering::Relaxed) {
            laid.cancelled = true;
            break;
        }
        let mut wanted: Vec<TilePos> = Vec::new();
        for ((sx, sz), _) in batch {
            for z in sz * BLOCK - reach..(sz + 1) * BLOCK + reach {
                for x in sx * BLOCK - reach..(sx + 1) * BLOCK + reach {
                    wanted.push(TilePos::new(x, z));
                }
            }
        }
        wanted.sort_unstable_by_key(|p| (p.z, p.x));
        wanted.dedup();
        edit.warm(&wanted);
        let chosen: HashMap<TilePos, Vec<[u16; PLANES]>> = batch
            .par_iter()
            .flat_map_iter(|((sx, sz), tiles)| {
                let (x0, z0) = (sx * BLOCK * TILE_SIZE, sz * BLOCK * TILE_SIZE);
                let side = BLOCK * TILE_SIZE;
                let square = BlockRect::new(x0, z0, x0 + side, z0 + side);
                let survey = reader.survey(edit.dim(), square);
                let kept = settings.kept(edit.dim(), square);
                let out: Vec<(TilePos, Vec<[u16; PLANES]>)> = tiles
                    .iter()
                    .map(|&pos| {
                        let rect = pos.rect();
                        let view = edit.dim().ground().view(pos);
                        let mut out = vec![[LEAVE; PLANES]; TILE_AREA];
                        for z in rect.z0..rect.z1 {
                            for x in rect.x0..rect.x1 {
                                if let Some(k) = &kept
                                    && kept_away(k[((z - z0) * side + x - x0) as usize], x, z, settings.seed)
                                {
                                    continue;
                                }
                                let i = local_index(x, z);
                                out[i] = chooser.choose(&survey, x, z, view.as_ref().map_or(0, |t| t.annotations.get(i)));
                            }
                        }
                        (pos, out)
                    })
                    .collect();
                steps.done.fetch_add(tiles.len(), Ordering::Relaxed);
                out
            })
            .collect();
        let positions: Vec<TilePos> = batch.iter().flat_map(|s| s.1.iter().copied()).collect();
        let edited = std::sync::Mutex::new(Vec::new());
        let counts = [AtomicUsize::new(0), AtomicUsize::new(0), AtomicUsize::new(0)];
        edit.par_tiles(positions, everywhere, false, |pos, _, tile| {
            let Some(values) = chosen.get(&pos) else { return };
            let cells = area.and_then(|s| s.tile(pos));
            let (ox, oz) = pos.origin();
            let mut n = 0;
            for (i, want) in values.iter().enumerate() {
                if let Some(c) = cells
                    && !crate::selection::lets(c.get(i), ox + (i % TILE_SIZE as usize) as i32, oz + (i / TILE_SIZE as usize) as i32)
                {
                    continue;
                }
                if !tile.present(i) {
                    continue;
                }
                for (k, plane) in [&mut tile.cover, &mut tile.objects, &mut tile.understory].into_iter().enumerate() {
                    let slot = if k == 0 { Slot::Cover } else { Slot::Objects };
                    if let Some(v) = decide(plane.get(i), want[k], settings.replace, &locks, slot) {
                        plane.set(i, v);
                        counts[k].fetch_add(1, Ordering::Relaxed);
                        if let Some(u) = used[k].get(v as usize) {
                            u.fetch_add(1, Ordering::Relaxed);
                        }
                        n += 1;
                    }
                }
            }
            if n > 0 {
                tile.compact();
                edited.lock().expect("no panic while held").push(pos);
            }
        });
        laid.covers += counts[0].load(Ordering::Relaxed);
        laid.trees += counts[1].load(Ordering::Relaxed);
        laid.bushes += counts[2].load(Ordering::Relaxed);
        laid.tiles.extend(edited.into_inner().expect("no panic while held"));
        edit.cool(KEEP_HOT);
    }
    if laid.cancelled {
        return laid;
    }
    // The layers it added and used, added again to the map's registry in
    // the same order: numbers taken by those not used are given to the
    // next, and the tiles told.
    let count = |k: usize, n: u16| used[k].get(n as usize).map_or(0, |u| u.load(Ordering::Relaxed));
    let mut fin = reg.clone();
    let mut covers: Vec<u16> = (0..=all.covers.len() as u16).collect();
    let mut objects: Vec<u16> = (0..=all.object_layers.len() as u16).collect();
    let fin_kit = {
        let mut trees = Vec::new();
        for (set, &n) in TREE_SETS.iter().zip(&kit.trees) {
            let used = count(1, n) + count(2, n) > 0;
            trees.push(if (n as usize) <= reg.object_layers.len() || !used { n } else { install_set(set, &mut fin) });
        }
        let bushes = if (kit.bushes as usize) <= reg.object_layers.len() || count(1, kit.bushes) + count(2, kit.bushes) == 0 { kit.bushes } else { TreeKind::Bush.install(&mut fin) };
        let mut cov = Vec::new();
        for (name, &n) in COVERS.iter().zip(&kit.covers) {
            cov.push(if (n as usize) <= reg.covers.len() || count(0, n) == 0 { n } else { install_cover(name, &mut fin) });
        }
        let coral = if (kit.coral as usize) <= reg.covers.len() || count(0, kit.coral) == 0 { kit.coral } else { install_cover(CORAL, &mut fin) };
        // A group used: its layers, and the group kept in the map.
        let mut groups = Vec::new();
        for (g, layer, cover) in &kit.groups {
            let used_layer = layer.is_some_and(|n| count(1, n) + count(2, n) > 0);
            let used_cover = cover.is_some_and(|n| count(0, n) > 0);
            if !used_layer && !used_cover {
                groups.push((g.clone(), *layer, *cover));
                continue;
            }
            let (l, c) = crate::vegetation::install(g, &mut fin);
            let keep = |was: Option<u16>, now: Option<u16>, used: bool, len: usize| match was {
                Some(n) if (n as usize) <= len || !used => Some(n),
                _ => now,
            };
            groups.push((g.clone(), keep(*layer, l, used_layer, reg.object_layers.len()), keep(*cover, c, used_cover, reg.covers.len())));
        }
        Kit { trees, bushes, covers: cov, coral, groups }
    };
    let group_objects = kit.groups.iter().zip(&fin_kit.groups).filter_map(|(a, b)| a.1.zip(b.1));
    for (from, to) in kit.trees.iter().copied().zip(fin_kit.trees.iter().copied()).chain(std::iter::once((kit.bushes, fin_kit.bushes))).chain(group_objects) {
        objects[from as usize] = to;
    }
    let group_covers = kit.groups.iter().zip(&fin_kit.groups).filter_map(|(a, b)| a.2.zip(b.2));
    for (from, to) in kit.covers.iter().copied().zip(fin_kit.covers.iter().copied()).chain(std::iter::once((kit.coral, fin_kit.coral))).chain(group_covers) {
        covers[from as usize] = to;
    }
    let moved = covers.iter().enumerate().any(|(k, &v)| k as u16 != v) || objects.iter().enumerate().any(|(k, &v)| k as u16 != v);
    if moved {
        let tiles = laid.tiles.clone();
        for batch in tiles.chunks(BATCH * 16) {
            edit.warm(batch);
            edit.par_tiles(batch.iter().copied(), everywhere, false, |_, _, tile| {
                for plane in [&mut tile.objects, &mut tile.understory] {
                    if plane.dense().iter().any(|&v| objects.get(v as usize).is_some_and(|&to| to != v)) {
                        for i in 0..TILE_AREA {
                            let v = plane.get(i);
                            plane.set(i, objects.get(v as usize).copied().unwrap_or(v));
                        }
                    }
                }
                if tile.cover.dense().iter().any(|&v| covers.get(v as usize).is_some_and(|&to| to != v)) {
                    for i in 0..TILE_AREA {
                        let v = tile.cover.get(i);
                        tile.cover.set(i, covers.get(v as usize).copied().unwrap_or(v));
                    }
                }
                tile.compact();
            });
            edit.cool(KEEP_HOT);
        }
    }
    for (k, plane) in used.iter().enumerate() {
        for (n, c) in plane.iter().enumerate() {
            let c = c.load(Ordering::Relaxed);
            if c == 0 || n == 0 {
                continue;
            }
            let name = if k == 0 { all.covers.get(n - 1).map(|d| d.name.clone()) } else { all.object_layers.get(n - 1).map(|d| d.name.clone()) };
            if let Some(name) = name {
                match laid.layers.iter_mut().find(|l| l.0 == name) {
                    Some(l) => l.1 += c,
                    None => laid.layers.push((name, c)),
                }
            }
        }
    }
    laid.layers.sort_by_key(|l| std::cmp::Reverse(l.1));
    if fin != *original {
        laid.registry = Some(fin);
    }
    laid
}

/// `reg` and `settings` with the species the families grow added as
/// layers of the map, and named as their tree layers.
fn with_species(reg: &Registry, settings: &Settings) -> (Registry, Settings) {
    let (mut reg, mut settings) = (reg.clone(), settings.clone());
    for t in settings.biomes.iter_mut().filter(|t| !t.species.is_empty()) {
        if let Some(s) = crate::species::find(&reg.species, &t.species) {
            let n = crate::species::install(&s, &mut reg);
            t.layer = reg.object_layer(n).map_or_else(String::new, |l| l.name.clone());
        }
        t.species.clear();
    }
    (reg, settings)
}

/// The ores of the map once populated, if they change: the game's for the
/// map's depth, as rich as `settings` asks; a map's own ores kept (made
/// laid, as rich as asked) unless [`Settings::replace`].
pub fn ores(now: &crate::ores::OreSettings, settings: &Settings, min_y: i32) -> Option<crate::ores::OreSettings> {
    if !settings.ores.on {
        return None;
    }
    let richness = settings.ores.density.clamp(0.0, MAX_DENSITY);
    let mut next = if settings.replace || !now.on || now.preset().is_some() { crate::ores::Preset::for_floor(min_y).settings() } else { now.clone() };
    next.on = true;
    next.richness = richness;
    (next != *now).then_some(next)
}

// ------------------------------------------------------------ a preview --

/// What Populate would lay, from a sample of the map's tiles.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Preview {
    /// Columns of the land sampled.
    pub columns: usize,
    /// The shares of them given trees, ground plants and water plants.
    pub trees: f32,
    pub plants: f32,
    pub water: f32,
    /// The layers it would paint, the most painted first.
    pub layers: Vec<String>,
}

/// What one tile of a preview found: columns sampled, with trees, plants
/// and water plants; and the columns of each layer.
type Sampled = ([usize; 4], HashMap<(usize, u16), usize>);

/// What [`lay`] would do, from up to `tiles` of the map's tiles evenly
/// spread, every fourth column read.
pub fn preview(dim: &Dimension, reg: &Registry, rules: &crate::auto::AutoRules, sea: i32, settings: &Settings, area: Option<&Arc<Selection>>, tiles: usize) -> Preview {
    let mut positions: Vec<TilePos> = dim.ground().positions().filter(|p| area.is_none_or(|s| s.tile(*p).is_some())).collect();
    positions.sort_unstable_by_key(|p| (p.z, p.x));
    let step = (positions.len() / tiles.max(1)).max(1);
    let sample: Vec<TilePos> = positions.into_iter().step_by(step).take(tiles.max(1)).collect();
    let mut all = reg.clone();
    let kit = install_all(&mut all, settings);
    let base = crate::auto::base_terrain(dim, reg);
    let reader = Reader::new(rules, reg, sea).with_base(base);
    let chooser = Chooser::new(&reader, rules, reg, sea, settings, kit, dim);
    let locks = Locks::of(reg);
    let found: Vec<Sampled> = sample
        .par_iter()
        .map(|&pos| {
            let mut n = [0usize; 4];
            let mut names = HashMap::new();
            let Some(tile) = dim.ground().view(pos) else { return (n, names) };
            let rect = pos.rect();
            let survey = reader.survey(dim, rect);
            let cells = area.and_then(|s| s.tile(pos));
            let kept = settings.kept(dim, rect);
            for z in (rect.z0..rect.z1).step_by(4) {
                for x in (rect.x0..rect.x1).step_by(4) {
                    let i = local_index(x, z);
                    if cells.is_some_and(|c| !crate::selection::lets(c.get(i), x, z)) {
                        continue;
                    }
                    if kept.as_ref().is_some_and(|k| kept_away(k[i], x, z, settings.seed)) {
                        continue;
                    }
                    n[0] += 1;
                    let want = chooser.choose(&survey, x, z, tile.annotations.get(i));
                    let wet = survey.facts(x, z).is_some_and(|f| f.depth > 0.0);
                    for (k, now) in [tile.cover.get(i), tile.objects.get(i)].into_iter().enumerate() {
                        let slot = if k == 0 { Slot::Cover } else { Slot::Objects };
                        let v = decide(now, want[k], settings.replace, &locks, slot).unwrap_or(now);
                        if v != 0 && v != LEAVE {
                            n[if k == 1 { 1 } else if wet || v == chooser.kit.covers[CANE as usize] { 3 } else { 2 }] += 1;
                            *names.entry((k, v)).or_default() += 1;
                        }
                    }
                }
            }
            (n, names)
        })
        .collect();
    let mut n = [0usize; 4];
    let mut names: HashMap<(usize, u16), usize> = HashMap::new();
    for (m, found) in found {
        for k in 0..4 {
            n[k] += m[k];
        }
        for (key, c) in found {
            *names.entry(key).or_default() += c;
        }
    }
    let mut names: Vec<((usize, u16), usize)> = names.into_iter().collect();
    names.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
    let share = |c: usize| if n[0] == 0 { 0.0 } else { c as f32 / n[0] as f32 };
    Preview {
        columns: n[0],
        trees: share(n[1]),
        plants: share(n[2]),
        water: share(n[3]),
        layers: names
            .into_iter()
            .filter_map(|((k, v), _)| if k == 0 { all.cover(v).map(|c| c.name.clone()) } else { all.object_layer(v).map(|l| l.name.clone()) })
            .collect(),
    }
}

// ------------------------------------------------------------ villages --

/// Where a village would stand: the middle of its square, its side, and
/// the game's theme of its biome (`Plains`, `Desert`, `Savanna`, `Taiga`,
/// `Snowy`).
#[derive(Debug, Clone, PartialEq)]
pub struct Site {
    pub centre: (i32, i32),
    pub side: i32,
    pub theme: &'static str,
    /// Its village's seed.
    pub seed: u64,
}

/// The side of a village's square, as the village brush's medium size.
pub const VILLAGE_SIDE: i32 = 192;
/// The game's villages: one in each square of 34 chunks, at least 8
/// chunks from the next one's.
const VILLAGE_SPACING: f32 = 544.0;

/// The game's theme of a village in biome `id`, if villages grow there.
pub fn village_theme(id: &str) -> Option<&'static str> {
    Some(match id.strip_prefix("minecraft:").unwrap_or(id) {
        "plains" | "sunflower_plains" | "meadow" => "Plains",
        "desert" => "Desert",
        "savanna" | "savanna_plateau" => "Savanna",
        "taiga" => "Taiga",
        "snowy_plains" => "Snowy",
        _ => return None,
    })
}

/// The sites the game would choose for villages over the map — within
/// `area` when given —: one in each square of the game's spacing (closer
/// together for a density over 1), on flat dry land, in a biome villages
/// grow in, clear of the structures standing.
pub fn village_sites(dim: &Dimension, reg: &Registry, rules: &crate::auto::AutoRules, sea: i32, settings: &Settings, area: Option<&Arc<Selection>>) -> Vec<Site> {
    if !settings.villages.on || settings.villages.density <= 0.0 {
        return Vec::new();
    }
    let Some((lo, hi)) = dim.bounds() else { return Vec::new() };
    let map = BlockRect::new(lo.x * TILE_SIZE, lo.z * TILE_SIZE, (hi.x + 1) * TILE_SIZE, (hi.z + 1) * TILE_SIZE);
    let bounds = area.and_then(|a| a.bounds()).map_or(map, |b| BlockRect::new(b.x0.max(map.x0), b.z0.max(map.z0), b.x1.min(map.x1), b.z1.min(map.z1)));
    let spacing = (VILLAGE_SPACING / settings.villages.density.clamp(0.1, MAX_DENSITY).sqrt()).clamp(VILLAGE_SIDE as f32 * 1.25, 4096.0) as i32;
    let free = spacing - VILLAGE_SIDE;
    let base = crate::auto::base_terrain(dim, reg);
    let reader = Reader::new(rules, reg, sea).with_base(base);
    let taken: Vec<BlockRect> = dim.structures.iter().map(|s| BlockRect::new(s.min[0] - 16, s.min[2] - 16, s.max[0] + 17, s.max[2] + 17)).collect();
    let cells: Vec<(i32, i32)> = (bounds.z0.div_euclid(spacing)..=(bounds.z1 - 1).div_euclid(spacing)).flat_map(|cz| (bounds.x0.div_euclid(spacing)..=(bounds.x1 - 1).div_euclid(spacing)).map(move |cx| (cx, cz))).collect();
    let mut sites: Vec<Site> = cells
        .par_iter()
        .filter_map(|&(cx, cz)| {
            let cell_seed = settings.seed ^ (cx as u32 as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15) ^ (cz as u32 as u64).wrapping_mul(0xc2b2_ae3d_27d4_eb4f);
            for attempt in 0..6u64 {
                let ox = (grain(cell_seed, cx, cz, 100 + attempt * 2) * free.max(1) as f32) as i32;
                let oz = (grain(cell_seed, cx, cz, 101 + attempt * 2) * free.max(1) as f32) as i32;
                let (x0, z0) = (cx * spacing + ox, cz * spacing + oz);
                let square = BlockRect::new(x0, z0, x0 + VILLAGE_SIDE, z0 + VILLAGE_SIDE);
                if square.x0 < bounds.x0 || square.z0 < bounds.z0 || square.x1 > bounds.x1 || square.z1 > bounds.z1 || taken.iter().any(|t| t.x0 < square.x1 && square.x0 < t.x1 && t.z0 < square.z1 && square.z0 < t.z1) {
                    continue;
                }
                if let Some(theme) = site_fits(dim, reg, &reader, square, area) {
                    let centre = (x0 + VILLAGE_SIDE / 2, z0 + VILLAGE_SIDE / 2);
                    return Some(Site { centre, side: VILLAGE_SIDE, theme, seed: cell_seed.wrapping_add(attempt) & 0xffff_ffff });
                }
            }
            None
        })
        .collect();
    sites.sort_by_key(|s| (s.centre.1, s.centre.0));
    sites
}

/// Whether a village fits in `square`: in the area, on dry land flat
/// enough, in a biome villages grow in; its theme if it does.
fn site_fits(dim: &Dimension, reg: &Registry, reader: &Reader, square: BlockRect, area: Option<&Arc<Selection>>) -> Option<&'static str> {
    // Nine by nine points of the square, tile by tile, each tile read once.
    const N: i32 = 9;
    let points: Vec<(i32, i32)> = (0..N).flat_map(|j| (0..N).map(move |i| (square.x0 + 8 + i * (square.width() - 16) / (N - 1), square.z0 + 8 + j * (square.depth() - 16) / (N - 1)))).collect();
    if let Some(a) = area
        && points.iter().filter(|&&(x, z)| crate::selection::lets(a.get(x, z), x, z)).count() < points.len() * 95 / 100
    {
        return None;
    }
    let mut by_tile: HashMap<TilePos, Vec<(i32, i32)>> = HashMap::new();
    for &(x, z) in &points {
        by_tile.entry(TilePos::new(x.div_euclid(TILE_SIZE), z.div_euclid(TILE_SIZE))).or_default().push((x, z));
    }
    let mut heights = Vec::with_capacity(points.len());
    let mut wet = 0;
    for (pos, pts) in by_tile {
        let tile = dim.ground().view(pos)?;
        for (x, z) in pts {
            let i = local_index(x, z);
            let top = tile.top.get(i);
            let fluid = tile.fluid.get(i);
            if fluid != crate::tile::NO_FLUID && fluid as f32 > top {
                wet += 1;
            }
            heights.push(top);
        }
    }
    if wet * 20 > points.len() {
        return None;
    }
    heights.sort_unstable_by(f32::total_cmp);
    let (p10, p90) = (heights[heights.len() / 10], heights[heights.len() * 9 / 10]);
    if p90 - p10 > 10.0 {
        return None;
    }
    // The biome at its middle, as the land calls for it.
    let (cx, cz) = ((square.x0 + square.x1) / 2, (square.z0 + square.z1) / 2);
    let survey = reader.survey(dim, BlockRect::new(cx - 8, cz - 8, cx + 8, cz + 8));
    let mut themes: HashMap<&'static str, usize> = HashMap::new();
    for (x, z) in [(cx, cz), (cx - 6, cz - 6), (cx + 6, cz - 6), (cx - 6, cz + 6), (cx + 6, cz + 6)] {
        let f = survey.facts(x, z)?;
        let biome = if f.biome != 0 { Some(crate::registry::BiomeId(f.biome)) } else { reader.biome(&survey, x, z) };
        if let Some(theme) = biome.and_then(|b| reg.biomes.get(b.0 as usize)).map(|b| b.id.as_str()).and_then(village_theme) {
            *themes.entry(theme).or_default() += 1;
        }
    }
    themes.into_iter().filter(|t| t.1 >= 3).max_by_key(|t| (t.1, t.0)).map(|t| t.0)
}

#[cfg(test)]
mod tests;
