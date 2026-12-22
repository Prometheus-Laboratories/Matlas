//! The tree generator: trees grown from a few settings rather than drawn
//! by hand. A trunk grows up, tapering and flaring at its foot; limbs
//! leave it in a spiral, each bending down under its weight and up towards
//! the sun, and carry smaller branches, up to three levels; leaves gather
//! in clumps where the twigs end. The skeleton is then laid in blocks:
//! thick parts as logs along their axis, thin ones as fences, the flare
//! smoothed with stairs and slabs, and every leaf persistent and within
//! reach of wood. A "survival" tree keeps to logs and leaves, the blocks a
//! tree of the game has. The result is an [`ObjectDef`], as the tree pack's
//! trees are, so object layers, tree sizes and canopies take it as it is.

use crate::blockset::{BlockSet, Cell, Role, SIDES};
use crate::objects::ObjectDef;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet, VecDeque};
use std::f32::consts::PI;

mod growth;
mod plant;
mod tubes;
pub use plant::{Card, Joint, Leaf, Plant, plant};

/// What the generator's trees say they were read from.
pub const SOURCE: &str = "Massif tree generator";

/// The shape of the crown: how long the limbs are along the trunk, and how
/// the leaves hang.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Crown {
    /// Long limbs below, short ones above: firs and spruces.
    Cone,
    /// Longest in the middle.
    Round,
    /// Limbs reaching out at the top under flat clumps of leaves.
    Umbrella,
    /// Round, with curtains of leaves hanging from it.
    Weeping,
    /// A bare trunk with fronds of leaves at its top.
    Palm,
}

impl Crown {
    pub const ALL: [Crown; 5] = [Crown::Cone, Crown::Round, Crown::Umbrella, Crown::Weeping, Crown::Palm];

    pub const fn name(self) -> &'static str {
        match self {
            Crown::Cone => "Cone",
            Crown::Round => "Round",
            Crown::Umbrella => "Umbrella",
            Crown::Weeping => "Weeping",
            Crown::Palm => "Palm",
        }
    }
}

/// The settings a tree grows from: plain data and a seed, so that anything
/// may grow trees from them (a dialog today; a brush or a node later).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TreeParams {
    /// Its height in blocks, about (each tree varies a little).
    pub height: f32,
    /// The width of its trunk at the foot, in blocks.
    pub trunk: f32,
    /// How much the trunk widens at its foot, 0 to 1.
    pub flare: f32,
    /// How far up the trunk goes before it ends in its limbs, as a share of
    /// the height: 1 for a trunk to the top.
    pub trunk_share: f32,
    /// Levels of branches, 1 to 4.
    pub levels: u8,
    /// How many limbs leave the trunk.
    pub branches: u8,
    /// Where on the trunk the first limb leaves, as a share of its length.
    pub start: f32,
    /// The angle between a branch and what it grows from, in degrees.
    pub angle: f32,
    /// The length of the longest limbs, as a share of the height.
    pub length: f32,
    /// Each level of branches as long as this share of the one before.
    pub falloff: f32,
    /// How much branches bend down under their weight, 0 to 1.
    pub gravity: f32,
    /// How much branches turn up towards the sun, 0 to 1.
    pub sun: f32,
    /// How crooked the wood grows, 0 to 1.
    pub crook: f32,
    pub crown: Crown,
    /// The radius of a clump of leaves, in blocks.
    pub leaf_size: f32,
    /// How full the clumps are, 0 to 1; 0 for a bare tree.
    pub leaf_density: f32,
    /// The wood, as the game names it: `oak` for `oak_log`, `oak_fence`…
    pub wood: String,
    /// The leaves, as the game names them: `oak` for `oak_leaves`.
    pub leaves: String,
    /// Only the blocks a tree of the game has: logs and leaves (and root
    /// ground). On in every preset. Shown as Blocks: Survival (on) or
    /// Detailed (off: thin branches as fences, walls and slabs, flared
    /// trunks).
    pub survival: bool,
    /// The sizes these settings were made at: the game's or grand ones.
    /// Settings saved before the choice existed were all grand.
    #[serde(default = "grand")]
    pub scale: TreeScale,
    /// The blocks its parts are laid in, when not the game's: a mod's set
    /// (see [`crate::blockset`]), kept whole so that the species grows the
    /// same anywhere. `None`: the game's, Survival or Detailed as
    /// `survival` says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block_set: Option<Box<BlockSet>>,
    /// Alive, or dead standing, fallen, a stump.
    #[serde(default, skip_serializing_if = "Form::is_alive")]
    pub form: Form,
    /// How far the wind has bent it, 0 to 1: the trunk leans and the crown
    /// reaches out downwind, always towards the east (+x); where it stands
    /// turns it to the wind.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub lean: f32,
    /// How thin the rims of its clumps of leaves are, 0 to 1.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub edge: f32,
    /// How much moss grows over its old wood, 0 to 1: on a fallen trunk or
    /// a stump most, low on a standing one.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub moss: f32,
    /// How its wood and leaves grow: by the first generator's rules, or
    /// towards the light (see [`Engine`]).
    #[serde(default, skip_serializing_if = "Engine::is_rules")]
    pub engine: Engine,
    /// The leaves' colour, -1 to 1: below 0 yellower (some of them of the
    /// block set's warmer kind, a birch's in the game), above 0 greener
    /// (of its darker kind, dark oak's); in patches, more of them the
    /// further from 0.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub foliage: f32,
    /// Snow on it, 0 to 1: layers of snow on the tops of its leaves and
    /// limbs open to the sky, more of them and deeper as it rises.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub snow: f32,
    pub seed: u64,
}

/// How a tree's wood and leaves are grown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum Engine {
    /// Limbs laid along the trunk by rules, branches forking from them, the
    /// leaves in clumps at their ends: the trees of before 1.5.2.
    #[default]
    Rules,
    /// Grown towards the light: buds reach for the open space of the crown
    /// (space colonisation), each branch as thick as the twigs it carries
    /// (the pipe model), shaded twigs bare, the leaves in small tufts along
    /// the twigs (see the `growth` module).
    Growth,
}

impl Engine {
    pub const ALL: [Engine; 2] = [Engine::Rules, Engine::Growth];

    pub const fn name(self) -> &'static str {
        match self {
            Engine::Rules => "Rules",
            Engine::Growth => "Growth",
        }
    }

    /// Its id in species keys: `oak@growth`.
    pub const fn id(self) -> &'static str {
        match self {
            Engine::Rules => "rules",
            Engine::Growth => "growth",
        }
    }

    fn is_rules(&self) -> bool {
        *self == Engine::Rules
    }
}

fn is_zero(v: &f32) -> bool {
    *v == 0.0
}

/// What has become of a tree. Any species grows in any form, the same tree
/// for the same seed: an oak, that oak dead, fallen, cut.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum Form {
    #[default]
    Alive,
    /// Dead and standing: broken high on its trunk, its limbs broken short,
    /// bare.
    Dead,
    /// Fallen: its trunk lying on the ground, its root plate standing up at
    /// its foot, the limbs underneath broken off.
    Fallen,
    /// A stump: a block or a few of the trunk on its roots.
    Stump,
}

impl Form {
    pub const ALL: [Form; 4] = [Form::Alive, Form::Dead, Form::Fallen, Form::Stump];

    pub const fn name(self) -> &'static str {
        match self {
            Form::Alive => "Alive",
            Form::Dead => "Dead",
            Form::Fallen => "Fallen",
            Form::Stump => "Stump",
        }
    }

    /// How a script and the Forest node write it.
    pub const fn id(self) -> &'static str {
        match self {
            Form::Alive => "alive",
            Form::Dead => "dead",
            Form::Fallen => "fallen",
            Form::Stump => "stump",
        }
    }

    pub fn is_alive(&self) -> bool {
        *self == Form::Alive
    }
}

impl TreeParams {
    /// The block set its trees are laid in.
    pub fn blocks(&self) -> &BlockSet {
        match &self.block_set {
            Some(b) => b,
            None => BlockSet::vanilla(self.survival),
        }
    }

    /// Whether its wood thins below a block (twigs, the flare at the foot,
    /// a palm's bulb): its block set has blocks for it.
    pub fn fine(&self) -> bool {
        self.blocks().fine
    }

    /// `q`'s shape with this one's look: its wood, leaves, blocks, form,
    /// wind, rims, moss, engine, leaf colour, snow and seed.
    pub fn look_on(&self, q: TreeParams) -> TreeParams {
        TreeParams { wood: self.wood.clone(), leaves: self.leaves.clone(), survival: self.survival, block_set: self.block_set.clone(), form: self.form, lean: self.lean, edge: self.edge, moss: self.moss, engine: self.engine, foliage: self.foliage, snow: self.snow, seed: self.seed, ..q }
    }
}

fn grand() -> TreeScale {
    TreeScale::Grand
}

/// The sizes a species of tree grows at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum TreeScale {
    /// As the game's trees: an oak 5 to 8 blocks tall on a trunk of one,
    /// its leaves within a player's reach.
    Game,
    /// Trees of a grand landscape, two to four times the game's: what
    /// every tree of Massif was before 1.5.1.
    Grand,
}

impl TreeScale {
    pub const ALL: [TreeScale; 2] = [TreeScale::Game, TreeScale::Grand];

    pub const fn name(self) -> &'static str {
        match self {
            TreeScale::Game => "Game",
            TreeScale::Grand => "Grand",
        }
    }

    /// How a script writes it.
    pub const fn id(self) -> &'static str {
        match self {
            TreeScale::Game => "game",
            TreeScale::Grand => "grand",
        }
    }
}

/// Kinds of trees to start from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TreePreset {
    Oak,
    Spruce,
    Birch,
    Cherry,
    Palm,
    Willow,
    Acacia,
    Dead,
    GiantSequoia,
    GreatOak,
    Pine,
    Fir,
    Poplar,
    Beech,
    Bush,
}

impl TreePreset {
    pub const ALL: [TreePreset; 15] = [TreePreset::Oak, TreePreset::Spruce, TreePreset::Birch, TreePreset::Cherry, TreePreset::Palm, TreePreset::Willow, TreePreset::Acacia, TreePreset::Dead, TreePreset::GiantSequoia, TreePreset::GreatOak, TreePreset::Pine, TreePreset::Fir, TreePreset::Poplar, TreePreset::Beech, TreePreset::Bush];

    /// The presets of before 1.5.2: the ones a map of before may use.
    pub const BEFORE_1_5_2: [TreePreset; 10] = [TreePreset::Oak, TreePreset::Spruce, TreePreset::Birch, TreePreset::Cherry, TreePreset::Palm, TreePreset::Willow, TreePreset::Acacia, TreePreset::Dead, TreePreset::GiantSequoia, TreePreset::GreatOak];

    pub const fn name(self) -> &'static str {
        match self {
            TreePreset::Oak => "Oak",
            TreePreset::Spruce => "Spruce",
            TreePreset::Birch => "Birch",
            TreePreset::Cherry => "Cherry",
            TreePreset::Palm => "Palm",
            TreePreset::Willow => "Willow",
            TreePreset::Acacia => "Acacia",
            TreePreset::Dead => "Dead tree",
            TreePreset::GiantSequoia => "Giant sequoia",
            TreePreset::GreatOak => "Great oak",
            TreePreset::Pine => "Pine",
            TreePreset::Fir => "Fir",
            TreePreset::Poplar => "Poplar",
            TreePreset::Beech => "Beech",
            TreePreset::Bush => "Bush",
        }
    }

    /// Its settings at grand sizes, as every preset was before 1.5.1.
    pub fn params(self) -> TreeParams {
        self.params_at(TreeScale::Grand)
    }

    /// The preset whose settings at `scale` are `p`'s, its wood, leaves,
    /// blocks and seed aside.
    pub fn of(p: &TreeParams) -> Option<TreePreset> {
        TreePreset::ALL.into_iter().find(|t| {
            let q = t.params_at(p.scale);
            p.look_on(q) == *p
        })
    }

    /// Its settings at `scale`.
    pub fn params_at(self, scale: TreeScale) -> TreeParams {
        let p = |height, trunk, flare, trunk_share, levels, branches, start, angle, length, falloff, gravity, sun, crook, crown, leaf_size, leaf_density, wood: &str, leaves: &str| TreeParams {
            height,
            trunk,
            flare,
            trunk_share,
            levels,
            branches,
            start,
            angle,
            length,
            falloff,
            gravity,
            sun,
            crook,
            crown,
            leaf_size,
            leaf_density,
            wood: wood.to_owned(),
            leaves: leaves.to_owned(),
            // Logs and leaves only unless asked: trees a player can cut
            // down as the game's.
            survival: true,
            scale,
            block_set: None,
            form: Form::Alive,
            lean: 0.0,
            edge: 0.0,
            moss: 0.0,
            engine: Engine::Rules,
            foliage: 0.0,
            snow: 0.0,
            seed: 1,
        };
        if scale == TreeScale::Game {
            // The game's proportions: a trunk of one (two by two for the
            // giants, as the game's dark oak and mega spruce), crowns five
            // to seven blocks across, their lowest leaves within reach.
            return match self {
                TreePreset::Oak => p(5.5, 1.0, 0.0, 1.0, 1, 5, 0.55, 70.0, 0.32, 0.5, 0.05, 0.3, 0.2, Crown::Round, 2.0, 0.95, "oak", "oak"),
                TreePreset::Spruce => p(8.5, 1.0, 0.0, 1.0, 1, 24, 0.2, 95.0, 0.3, 0.35, 0.1, 0.05, 0.0, Crown::Cone, 1.2, 1.0, "spruce", "spruce"),
                TreePreset::Birch => p(5.5, 1.0, 0.0, 1.0, 1, 5, 0.6, 55.0, 0.28, 0.5, 0.05, 0.3, 0.05, Crown::Round, 2.0, 0.95, "birch", "birch"),
                TreePreset::Cherry => p(6.0, 1.0, 0.0, 0.6, 2, 3, 0.85, 50.0, 0.55, 0.5, 0.15, 0.3, 0.25, Crown::Umbrella, 2.2, 0.9, "cherry", "cherry"),
                TreePreset::Palm => p(8.0, 1.0, 0.0, 1.0, 1, 7, 0.98, 62.0, 0.45, 0.5, 0.9, 0.0, 0.25, Crown::Palm, 1.0, 1.0, "jungle", "jungle"),
                TreePreset::Willow => p(7.5, 1.0, 0.0, 0.7, 2, 5, 0.6, 60.0, 0.45, 0.5, 0.4, 0.2, 0.25, Crown::Weeping, 1.8, 0.9, "oak", "oak"),
                TreePreset::Acacia => p(6.5, 1.0, 0.0, 0.55, 2, 2, 0.75, 45.0, 0.55, 0.45, 0.0, 0.15, 0.4, Crown::Umbrella, 2.0, 0.9, "acacia", "acacia"),
                TreePreset::Dead => p(6.5, 1.0, 0.0, 0.7, 2, 3, 0.45, 45.0, 0.45, 0.5, 0.15, 0.3, 0.5, Crown::Round, 0.0, 0.0, "oak", ""),
                TreePreset::GiantSequoia => p(20.0, 2.0, 0.0, 1.0, 1, 28, 0.4, 95.0, 0.22, 0.35, 0.1, 0.05, 0.0, Crown::Cone, 1.3, 1.0, "spruce", "spruce"),
                TreePreset::GreatOak => p(7.0, 2.0, 0.0, 0.75, 2, 5, 0.6, 60.0, 0.45, 0.5, 0.1, 0.3, 0.2, Crown::Round, 2.4, 0.95, "dark_oak", "dark_oak"),
                // A Scots pine: a long bare trunk under a flat, ragged crown.
                TreePreset::Pine => p(10.5, 1.0, 0.0, 1.0, 2, 9, 0.62, 80.0, 0.24, 0.55, 0.15, 0.35, 0.35, Crown::Umbrella, 1.5, 0.9, "spruce", "spruce"),
                // A fir: a dense, even cone down to the ground.
                TreePreset::Fir => p(9.5, 1.0, 0.0, 1.0, 1, 32, 0.12, 92.0, 0.3, 0.35, 0.05, 0.05, 0.0, Crown::Cone, 1.3, 1.0, "spruce", "spruce"),
                // A Lombardy poplar: a narrow column, its limbs straight up.
                TreePreset::Poplar => p(9.0, 1.0, 0.0, 1.0, 1, 14, 0.22, 22.0, 0.14, 0.5, 0.0, 0.6, 0.1, Crown::Round, 1.5, 0.95, "oak", "birch"),
                // A beech: a broad dense dome on smooth grey bark.
                TreePreset::Beech => p(7.0, 1.0, 0.0, 0.8, 2, 6, 0.4, 55.0, 0.42, 0.55, 0.08, 0.35, 0.15, Crown::Round, 2.1, 1.0, "pale_oak", "oak"),
                // A bush: stems from the foot under a low mound of leaves.
                TreePreset::Bush => p(3.0, 1.0, 0.0, 0.25, 2, 5, 0.3, 55.0, 0.7, 0.5, 0.1, 0.4, 0.4, Crown::Round, 1.4, 1.0, "oak", "oak"),
            };
        }
        match self {
            TreePreset::Oak => p(20.0, 2.0, 0.6, 0.5, 2, 5, 0.7, 45.0, 0.5, 0.6, 0.12, 0.5, 0.45, Crown::Round, 2.6, 0.7, "oak", "oak"),
            TreePreset::Spruce => p(28.0, 1.5, 0.35, 1.0, 1, 36, 0.25, 95.0, 0.17, 0.35, 0.12, 0.08, 0.05, Crown::Cone, 1.4, 0.95, "spruce", "spruce"),
            TreePreset::Birch => p(20.0, 1.0, 0.15, 0.92, 1, 9, 0.62, 38.0, 0.14, 0.55, 0.1, 0.5, 0.15, Crown::Round, 2.0, 0.45, "birch", "birch"),
            TreePreset::Cherry => p(14.0, 1.5, 0.4, 0.4, 3, 4, 0.85, 50.0, 0.55, 0.55, 0.3, 0.3, 0.3, Crown::Umbrella, 2.8, 0.8, "cherry", "cherry"),
            TreePreset::Palm => p(15.0, 1.0, 0.25, 1.0, 1, 9, 0.98, 62.0, 0.5, 0.5, 0.9, 0.0, 0.25, Crown::Palm, 1.0, 1.0, "jungle", "jungle"),
            TreePreset::Willow => p(16.0, 2.0, 0.5, 0.5, 2, 7, 0.7, 55.0, 0.5, 0.5, 0.45, 0.25, 0.3, Crown::Weeping, 2.4, 0.75, "oak", "oak"),
            TreePreset::Acacia => p(13.0, 1.0, 0.2, 0.5, 2, 3, 0.75, 42.0, 0.6, 0.45, 0.1, 0.25, 0.4, Crown::Umbrella, 3.0, 0.8, "acacia", "acacia"),
            TreePreset::GiantSequoia => p(100.0, 7.0, 0.7, 1.0, 2, 16, 0.58, 80.0, 0.16, 0.5, 0.3, 0.45, 0.25, Crown::Round, 3.0, 0.85, "mangrove", "spruce"),
            TreePreset::GreatOak => p(60.0, 7.0, 0.9, 0.4, 3, 6, 0.75, 55.0, 0.6, 0.45, 0.3, 0.3, 0.3, Crown::Round, 3.2, 0.6, "dark_oak", "dark_oak"),
            TreePreset::Dead => p(17.0, 1.0, 0.3, 0.7, 2, 4, 0.4, 45.0, 0.5, 0.5, 0.2, 0.3, 0.6, Crown::Round, 0.0, 0.0, "oak", ""),
            TreePreset::Pine => p(26.0, 1.5, 0.3, 1.0, 2, 12, 0.6, 75.0, 0.22, 0.55, 0.15, 0.35, 0.35, Crown::Umbrella, 2.0, 0.85, "spruce", "spruce"),
            TreePreset::Fir => p(32.0, 1.5, 0.35, 1.0, 1, 44, 0.12, 92.0, 0.2, 0.35, 0.08, 0.08, 0.03, Crown::Cone, 1.5, 1.0, "spruce", "spruce"),
            TreePreset::Poplar => p(28.0, 1.5, 0.3, 1.0, 2, 18, 0.2, 20.0, 0.12, 0.5, 0.0, 0.6, 0.15, Crown::Round, 1.8, 0.85, "oak", "birch"),
            TreePreset::Beech => p(24.0, 2.0, 0.6, 0.55, 3, 6, 0.45, 50.0, 0.55, 0.55, 0.1, 0.4, 0.2, Crown::Round, 2.8, 0.85, "pale_oak", "oak"),
            TreePreset::Bush => p(5.0, 1.0, 0.2, 0.2, 2, 6, 0.3, 55.0, 0.7, 0.5, 0.1, 0.4, 0.4, Crown::Round, 1.8, 1.0, "oak", "oak"),
        }
    }
}

type V = [f32; 3];

fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn mul(a: V, s: f32) -> V {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V, b: V) -> V {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn norm(a: V) -> V {
    let l = dot(a, a).sqrt();
    if l < 1e-6 { [0.0, 0.0, 1.0] } else { mul(a, 1.0 / l) }
}

/// A direction at `angle` (radians) from `d`, turned `azimuth` around it.
fn turn(d: V, angle: f32, azimuth: f32) -> V {
    let helper = if d[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] };
    let u = norm(cross(d, helper));
    let w = cross(d, u);
    let side = add(mul(u, azimuth.cos()), mul(w, azimuth.sin()));
    norm(add(mul(d, angle.cos()), mul(side, angle.sin())))
}

/// SplitMix64: the same numbers for the same seed, everywhere.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    /// In [0, 1).
    fn f(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }
    /// In [-1, 1).
    fn s(&mut self) -> f32 {
        self.f() * 2.0 - 1.0
    }
}

/// A value in [0, 1) for a block, the same whatever order blocks are made in.
fn hash3(x: i32, y: i32, z: i32, seed: u64) -> f32 {
    let mut h = seed ^ (x as u64).wrapping_mul(0x9E37_79B1) ^ (y as u64).wrapping_mul(0x85EB_CA77).rotate_left(21) ^ (z as u64).wrapping_mul(0xC2B2_AE3D).rotate_left(42);
    h = (h ^ (h >> 33)).wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    h = (h ^ (h >> 33)).wrapping_mul(0xC4CE_B9FE_1A85_EC53);
    ((h ^ (h >> 33)) >> 40) as f32 / (1u64 << 24) as f32
}

/// Smooth noise in [0, 1): [`hash3`] on the whole lattice, blended between
/// its points, so that it changes gently from block to block.
fn vnoise(x: f32, y: f32, z: f32, seed: u64) -> f32 {
    let (fx, fy, fz) = (x.floor(), y.floor(), z.floor());
    let s = |t: f32| t * t * (3.0 - 2.0 * t);
    let (sx, sy, sz) = (s(x - fx), s(y - fy), s(z - fz));
    let (ix, iy, iz) = (fx as i32, fy as i32, fz as i32);
    let mut acc = 0.0;
    for (dx, wx) in [(0, 1.0 - sx), (1, sx)] {
        for (dy, wy) in [(0, 1.0 - sy), (1, sy)] {
            for (dz, wz) in [(0, 1.0 - sz), (1, sz)] {
                acc += wx * wy * wz * hash3(ix + dx, iy + dy, iz + dz, seed);
            }
        }
    }
    acc
}

/// A piece of wood between two points, as wide as its radii there.
struct Segment {
    a: V,
    b: V,
    ra: f32,
    rb: f32,
    /// The branch it is part of: 0 the trunk.
    branch: u32,
    /// 0 the trunk, 1 a limb, 2 its branches…
    level: u8,
    /// How far along its branch it ends, and the branch's length.
    along: f32,
    length: f32,
}

/// The skeleton of a tree: its wood and where its leaves gather.
#[derive(Default)]
struct Skeleton {
    wood: Vec<Segment>,
    /// Clumps of leaves: their centre and radius.
    clumps: Vec<(V, f32)>,
    /// Fronds: lines of leaves.
    fronds: Vec<Vec<V>>,
    /// Roots: their way out (radians), their reach past the bark and their
    /// height against it, in blocks.
    roots: Vec<(f32, f32, f32)>,
    /// The trunk's axis and radius, from its foot up.
    trunk: Vec<(V, f32)>,
    /// Small tufts of leaves along the twigs (the Growth engine's).
    tufts: Vec<growth::Tuft>,
}

struct Grower<'a> {
    p: &'a TreeParams,
    /// Whether the wood thins below a block ([`TreeParams::fine`]).
    fine: bool,
    /// The last branch's number.
    branches: u32,
    rng: Rng,
    sk: Skeleton,
    height: f32,
}

impl Grower<'_> {
    /// Grow a branch of `level` (1 = a limb from the trunk) from `start`
    /// along `dir`, `length` long and `radius` wide where it starts.
    fn branch(&mut self, start: V, dir: V, length: f32, radius: f32, level: u8) {
        let p = self.p;
        if p.crown == Crown::Palm && level == 1 {
            return self.frond(start, dir, length);
        }
        self.branches += 1;
        let id = self.branches;
        let steps = length.ceil().max(1.0) as usize;
        let step = length / steps as f32;
        let tip = if self.fine { 0.25 } else { 0.5 };
        let (mut pos, mut d) = (start, dir);
        let mut path = Vec::with_capacity(steps + 1);
        path.push((pos, radius));
        for i in 0..steps {
            let t = (i as f32 + 1.0) / steps as f32;
            // Heavier the further out; the sun draws the tips most.
            let bend = [p.lean * 0.1, 0.0, p.sun * 0.16 - p.gravity * 0.14 * (0.25 + t) * (level as f32).sqrt()];
            let wobble = [self.rng.s(), self.rng.s(), self.rng.s() * 0.5];
            d = norm(add(add(d, bend), mul(wobble, p.crook * 0.22)));
            pos = add(pos, mul(d, step));
            let r = (radius * (1.0 - t * 0.8)).max(tip);
            path.push((pos, r));
        }
        let leafy = p.leaf_density > 0.0 && p.leaf_size > 0.0;
        // The last twigs' wood stops short of their tips, which their
        // leaves hide: no log ends out of the foliage.
        let wood = if level >= p.levels && leafy && !matches!(p.crown, Crown::Cone | Crown::Palm) { ((steps as f32 * 0.6).ceil() as usize).max(1) } else { steps };
        for (i, w) in path[..=wood].windows(2).enumerate() {
            self.sk.wood.push(Segment { a: w[0].0, b: w[1].0, ra: w[0].1, rb: w[1].1, branch: id, level, along: step * (i + 1) as f32, length });
        }
        if level < p.levels {
            // Twigs along its outer part, in a spiral.
            let n = ((length / 2.2).round() as usize).clamp(2, 10);
            let mut azimuth = self.rng.f() * PI * 2.0;
            for k in 0..n {
                let t = 0.45 + 0.55 * (k as f32 + 0.5 + self.rng.s() * 0.3) / n as f32;
                let i = ((t * steps as f32) as usize).min(steps);
                let (at, r) = path[i];
                let along = norm(sub(path[(i + 1).min(steps)].0, path[i.saturating_sub(1)].0));
                azimuth += 2.4 + self.rng.s() * 0.4;
                let angle = (p.angle * 0.9 + self.rng.s() * 10.0).to_radians();
                let child = length * p.falloff * (1.0 - 0.45 * t) * (0.85 + self.rng.f() * 0.3);
                if child >= 1.0 {
                    self.branch(at, turn(along, angle, azimuth), child, r * 0.7, level + 1);
                }
            }
            if leafy && p.crown == Crown::Cone {
                self.leaves_along(&path, 0.4);
            }
        } else if leafy {
            // The outer part of the last twigs bears the leaves.
            if matches!(p.crown, Crown::Cone | Crown::Weeping) {
                self.leaves_along(&path, if p.crown == Crown::Cone { 0.0 } else { 0.7 });
            }
        }
        if leafy {
            let end = path[steps].0;
            let r = p.leaf_size * (0.85 + self.rng.f() * 0.3);
            // (Blown downwind.)
            self.sk.clumps.push((add(end, [p.lean * r * 0.4, 0.0, 0.0]), r));
            // A long last twig leafy along its outer half too.
            if level >= p.levels && steps >= 3 && matches!(p.crown, Crown::Round | Crown::Umbrella) {
                self.sk.clumps.push((path[steps / 2].0, p.leaf_size * (0.6 + self.rng.f() * 0.2)));
            }
        }
    }

    /// Clumps of leaves along the part of `path` beyond `from` (a share of
    /// its length).
    fn leaves_along(&mut self, path: &[(V, f32)], from: f32) {
        let n = path.len() - 1;
        let gap = if self.p.crown == Crown::Cone { 1 } else { (self.p.leaf_size * 2.2).max(1.0) as usize };
        let mut i = ((n as f32 * from) as usize).max(1);
        while i < n {
            let r = self.p.leaf_size * (0.7 + self.rng.f() * 0.3);
            self.sk.clumps.push((path[i].0, r));
            i += gap;
        }
    }

    /// A palm frond: a drooping line of leaves.
    fn frond(&mut self, start: V, dir: V, length: f32) {
        let p = self.p;
        let steps = length.ceil().clamp(2.0, 8.0) as usize;
        // Two blocks of wood at its root, so that the leaves reach further.
        let stub = add(start, mul(dir, 1.5));
        self.branches += 1;
        self.sk.wood.push(Segment { a: start, b: stub, ra: 0.5, rb: 0.5, branch: self.branches, level: 1, along: 1.5, length: 1.5 });
        let (mut pos, mut d) = (stub, dir);
        let mut line = vec![pos];
        for i in 0..steps {
            let t = (i as f32 + 1.0) / steps as f32;
            d = norm(add(d, [self.rng.s() * 0.05, self.rng.s() * 0.05, -p.gravity * 0.55 * t]));
            pos = add(pos, d);
            line.push(pos);
        }
        self.sk.fronds.push(line);
    }

    fn grow(mut self) -> Skeleton {
        let p = self.p;
        let h = self.height;
        let r0 = (p.trunk * 0.5).max(0.5);
        let centre = if (p.trunk.round() as i32).max(1) % 2 == 0 { 0.0 } else { 0.5 };
        // The trunk, leaning and curving a little (a palm's much more).
        let length = (h * p.trunk_share.clamp(0.1, 1.0)).max(2.0);
        let steps = length.ceil() as usize;
        let lean_angle = self.rng.f() * PI * 2.0;
        let lean = [lean_angle.cos(), lean_angle.sin(), 0.0];
        let curve = match p.crown {
            Crown::Palm => 0.02 + p.crook * 0.04,
            // A conifer's leader grows straight.
            Crown::Cone => 0.0,
            // A tall trunk bends no more than a short one.
            _ => p.crook * 0.015 * (20.0 / h).min(1.0),
        };
        let sway = if p.crown == Crown::Cone { 0.0 } else { p.crook * 0.03 };
        let flare_height = 2.0 + r0 * 1.5;
        let (mut pos, mut d) = ([centre, centre, 0.0], [0.0, 0.0, 1.0]);
        let mut trunk = vec![(pos, r0 * (1.0 + p.flare * 1.3))];
        let top_r = if p.trunk_share >= 0.99 { 0.5 } else { r0 * 0.7 };
        // Bends: the trunk wanders off its line and back, a little more
        // the more crooked the wood, nothing at its foot (a conifer's and a
        // palm's grow on their own line).
        let wander = match p.crown {
            Crown::Cone | Crown::Palm => 0.0,
            _ => p.crook * 0.1 * h.min(30.0),
        };
        let (phase, phase2, waves) = (self.rng.f() * PI * 2.0, self.rng.f() * PI * 2.0, 1.0 + self.rng.f() * 1.5);
        for i in 0..steps {
            let t = (i as f32 + 1.0) / steps as f32;
            let (lx, ly) = (self.rng.s() * sway, self.rng.s() * sway);
            // Straight out of the ground: no hook at the foot.
            if pos[2] >= 2.0 {
                d = norm(add(add(d, mul(lean, curve)), [lx, ly, 0.0]));
                if p.lean > 0.0 {
                    // Bent by the wind, more the higher.
                    d = norm(add(d, [p.lean * 2.4 * t / steps as f32, 0.0, 0.0]));
                }
            }
            pos = add(pos, mul(d, length / steps as f32));
            let z = pos[2];
            let flare = if z < flare_height { p.flare * 1.3 * (1.0 - z / flare_height).powi(2) } else { 0.0 };
            let r = (r0 + (top_r - r0) * t) * (1.0 + flare);
            let off = [(phase + t * waves * PI).sin() - phase.sin(), (phase2 + t * waves * 0.8 * PI).sin() - phase2.sin(), 0.0];
            trunk.push((add(pos, mul(off, wander * t * 0.5)), r.max(0.5)));
        }
        for w in trunk.windows(2) {
            self.sk.wood.push(Segment { a: w[0].0, b: w[1].0, ra: w[0].1, rb: w[1].1, branch: 0, level: 0, along: 0.0, length: 0.0 });
        }
        // Roots, on a trunk of two blocks or more (not a palm's): short
        // buttresses against its foot that sink into the ground, so that
        // on a slope they hold to it rather than float. A thin trunk stands
        // straight in the ground.
        if p.crown != Crown::Palm && r0 >= 1.0 {
            let n = 3 + (self.rng.f() * 2.0) as usize + (r0 as usize).saturating_sub(1).min(4);
            let a0 = self.rng.f() * PI * 2.0;
            for k in 0..n {
                let a = a0 + k as f32 * PI * 2.0 / n as f32 + self.rng.s() * 0.35;
                // How far out past the bark, and how high against it.
                let reach = 1.0 + r0 * (0.5 + p.flare * 0.5) + self.rng.f();
                let rise = (r0 * 0.8 + p.flare).min(4.0);
                self.sk.roots.push((a, reach, rise));
            }
        }
        self.sk.trunk = trunk.clone();
        // The limbs, in a spiral up the trunk.
        // A conifer's limbs in whorls of four, the others one by one.
        let n = p.branches.max(1) as usize;
        let whorl = if p.crown == Crown::Cone { 4 } else { 1 };
        let whorls = n.div_ceil(whorl);
        let mut base = self.rng.f() * PI * 2.0;
        for k in 0..n {
            let (wk, j) = (k / whorl, k % whorl);
            let u = if whorls == 1 { 1.0 } else { wk as f32 / (whorls - 1) as f32 };
            let t = p.start + (1.0 - p.start) * u;
            let t = (t + self.rng.s() * 0.03 * (1.0 - p.start)).clamp(0.0, 1.0);
            let i = ((t * steps as f32).round() as usize).min(steps);
            let (at, r) = trunk[i];
            let along = norm(sub(trunk[(i + 1).min(steps)].0, trunk[i.saturating_sub(1)].0));
            // Fronds spread around the sky, however the trunk leans.
            let along = if p.crown == Crown::Palm { norm(add(along, [0.0, 0.0, 2.0])) } else { along };
            let azimuth = if whorl > 1 {
                if j == 0 {
                    base += 2.4;
                }
                base + j as f32 * PI * 2.0 / whorl as f32 + self.rng.s() * 0.3
            } else {
                base += 2.4 + self.rng.s() * 0.35;
                base
            };
            let shape = match p.crown {
                Crown::Cone => 0.1 + 0.9 * (1.0 - u),
                Crown::Round | Crown::Weeping => 0.55 + 0.45 * (PI * (0.25 + 0.6 * u)).sin(),
                Crown::Umbrella => 0.75 + 0.25 * u,
                Crown::Palm => 0.85 + self.rng.f() * 0.3,
            };
            let length = h * p.length * shape * (0.85 + self.rng.f() * 0.3);
            let angle = match p.crown {
                // The top limbs of a decurrent tree go up as the trunk ends.
                _ if p.trunk_share < 0.99 && i == steps => p.angle * (0.85 + self.rng.f() * 0.4),
                Crown::Palm => p.angle + self.rng.s() * 15.0,
                _ => p.angle + self.rng.s() * 8.0,
            };
            let mut dir = turn(along, angle.to_radians(), azimuth);
            let mut length = length;
            if p.lean > 0.0 && p.crown != Crown::Palm {
                // Longer downwind, shorter upwind, and swept along.
                length *= 1.0 + p.lean * 0.6 * dir[0];
                dir = norm(add(dir, [p.lean * 0.6, 0.0, 0.0]));
            }
            if length >= 1.0 {
                // Limbs of a single block on a trunk under four blocks wide:
                // chains of wood rather than walls of bark.
                let limb = if r0 < 2.0 { 0.5 } else { (r * 0.65).min(r0 * 0.75).max(0.5) };
                self.branch(at, dir, length, limb, 1);
            }
        }
        // Leaves at the top of a trunk that goes all the way.
        if p.leaf_density > 0.0 && p.leaf_size > 0.0 && p.trunk_share >= 0.99 {
            let top = trunk[steps].0;
            match p.crown {
                Crown::Palm => self.sk.clumps.push((top, 1.3)),
                // A conifer's leader: a spike of needles over the top whorl.
                Crown::Cone => {
                    for k in 0..3 {
                        self.sk.clumps.push((add(top, [0.0, 0.0, k as f32 - 1.0]), 1.15 - k as f32 * 0.15));
                    }
                }
                _ => {
                    self.sk.clumps.push((add(top, [0.0, 0.0, 1.0]), p.leaf_size * 0.9));
                    // And round the upper trunk within the crown, every
                    // other block: no hollow chimney up its middle.
                    let from = ((p.start + (1.0 - p.start) * 0.3) * steps as f32) as usize;
                    for i in (from..steps).step_by(2) {
                        // (Negative: kept whole near the trunk.)
                        self.sk.clumps.push((trunk[i].0, -p.leaf_size * 0.75));
                    }
                }
            }
        }
        self.sk
    }
}

/// A block of the tree as it is laid.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum B {
    /// A log along an axis: 0 x, 1 y, 2 up.
    Log(u8),
    /// Wood with bark on every face: the thick of a limb, a leaning
    /// trunk.
    Bark,
    /// A branch a block wide.
    Branch,
    /// The thin top of a trunk, standing: of the set's thinner widths, the
    /// one at this index (0 the thinnest, 4 the thickest).
    Pillar(u8),
    /// A root.
    Root,
    /// A wall, between logs and fences as branches thin.
    Wall,
    Fence,
    Leaves,
    /// A stair whose high side faces (dx, dy).
    Stair(i8, i8),
    Slab,
    /// Ground at the foot: rooted dirt, or coarse dirt.
    Ground(bool),
    /// Moss lying over wood.
    Moss,
    /// A vine on the face of the block east (0), west (1), south (2) or
    /// north (3) of it.
    Vine(u8),
    /// Fallen leaves (0) or petals (1): how many of them, 1 to 4, and
    /// which way they face, 0 to 3.
    Litter(u8, u8, u8),
    /// Snow lying on what is under it: how many layers, 1 to 8.
    Snow(u8),
}

impl B {
    fn wood(self) -> bool {
        matches!(self, B::Log(_) | B::Bark | B::Branch | B::Pillar(_) | B::Root | B::Wall | B::Fence)
    }

    /// Wood a block thick or more.
    fn solid(self) -> bool {
        matches!(self, B::Log(_) | B::Bark | B::Branch | B::Root)
    }

    /// Its role.
    fn role(self) -> Role {
        match self {
            B::Log(_) => Role::Trunk,
            B::Bark => Role::Bark,
            B::Branch => Role::Branch,
            B::Pillar(_) => Role::TrunkThin,
            B::Root => Role::Root,
            B::Wall => Role::BranchThin,
            B::Fence => Role::Twig,
            B::Leaves => Role::Leaves,
            B::Stair(..) => Role::Flare,
            B::Slab => Role::FlareSlab,
            B::Ground(true) => Role::Ground,
            B::Ground(false) => Role::GroundLight,
            B::Vine(_) => Role::Vine,
            B::Litter(0, ..) => Role::Litter,
            B::Litter(..) => Role::Petals,
            B::Moss => Role::Moss,
            B::Snow(_) => Role::Snow,
        }
    }
}

/// Snow on the tops open to the sky of the leaves and the whole blocks of
/// wood (a fence's or a wall's top holds none): on more of them the more
/// snow, and the higher up the deeper, 1 to 3 layers.
fn lay_snow(v: &mut Voxels, p: &TreeParams) {
    let tall = v.m.keys().map(|&(_, _, z)| z + 1).max().unwrap_or(1).max(1) as f32;
    let mut tops: Vec<(i32, i32, i32)> = v.m.iter().filter(|((x, y, z), b)| matches!(b, B::Leaves | B::Log(_) | B::Bark | B::Branch) && *z >= 1 && !v.m.contains_key(&(*x, *y, z + 1))).map(|(k, _)| *k).collect();
    tops.sort_unstable();
    for (x, y, z) in tops {
        let h = hash3(x, y, z, p.seed ^ 0x5_0A0);
        if h < p.snow * 1.2 {
            let up = z as f32 / tall;
            let layers = 1 + (p.snow * (1.0 + up) * hash3(x, y, z, p.seed ^ 0x5_0A1) * 1.6) as u8;
            v.m.insert((x, y, z + 1), B::Snow(layers.min(3)));
        }
    }
}

/// How deep a tree's roots and root ground go under its foot.
const DEPTH: i32 = 3;


struct Voxels {
    m: HashMap<(i32, i32, i32), B>,
    /// Roles finer than the blocks say: a conifer's needles and leader, the
    /// top of a broken trunk.
    over: HashMap<(i32, i32, i32), Role>,
    /// Leaves at the rim of their clump.
    edge: HashSet<(i32, i32, i32)>,
    /// Wood moss has grown over.
    mossy: HashSet<(i32, i32, i32)>,
    /// The way a needle plate reaches out, where it is not away from the
    /// trunk.
    face: HashMap<(i32, i32, i32), (i8, i8)>,
}

impl Voxels {
    fn get(&self, x: i32, y: i32, z: i32) -> Option<B> {
        self.m.get(&(x, y, z)).copied()
    }

    /// Lay `b`: wood over leaves, the thicker over the thinner.
    fn put(&mut self, x: i32, y: i32, z: i32, b: B) {
        if z < -DEPTH {
            return;
        }
        let rank = |b: B| match b {
            B::Log(_) | B::Bark | B::Branch | B::Root => 3,
            B::Wall | B::Pillar(_) => 2,
            B::Fence => 1,
            _ => 0,
        };
        if self.m.get(&(x, y, z)).is_none_or(|&old| rank(b) > rank(old) || (rank(old) == 0 && rank(b) == 0)) {
            self.m.insert((x, y, z), b);
        }
    }

    /// Lay `block` on the line from `a` to `b`.
    fn line(&mut self, a: V, b: V, block: B) {
        for (x, y, z) in line_cells(a, b) {
            self.put(x, y, z, block);
        }
    }
}

/// The blocks on the line from `a` to `b`, each touching the one before by
/// a face.
fn line_cells(a: V, b: V) -> Vec<(i32, i32, i32)> {
    let mut out = Vec::new();
    {
        let mut c = [a[0].floor() as i32, a[1].floor() as i32, a[2].floor() as i32];
        let end = [b[0].floor() as i32, b[1].floor() as i32, b[2].floor() as i32];
        let d = sub(b, a);
        let step = [d[0].signum() as i32, d[1].signum() as i32, d[2].signum() as i32];
        let next = |i: usize| -> f32 {
            if d[i].abs() < 1e-6 {
                f32::INFINITY
            } else {
                let edge = if step[i] > 0 { c[i] as f32 + 1.0 } else { c[i] as f32 };
                (edge - a[i]) / d[i]
            }
        };
        let mut t_max = [next(0), next(1), next(2)];
        let t_delta = [1.0 / d[0].abs().max(1e-6), 1.0 / d[1].abs().max(1e-6), 1.0 / d[2].abs().max(1e-6)];
        out.push((c[0], c[1], c[2]));
        for _ in 0..256 {
            if c == end {
                break;
            }
            let i = if t_max[0] < t_max[1] { if t_max[0] < t_max[2] { 0 } else { 2 } } else if t_max[1] < t_max[2] { 1 } else { 2 };
            if t_max[i] > 1.0 {
                break;
            }
            c[i] += step[i];
            t_max[i] += t_delta[i];
            out.push((c[0], c[1], c[2]));
        }
    }
    out
}

/// The axis a piece of wood along `d` lies on.
fn axis(d: V) -> u8 {
    let a = [d[0].abs(), d[1].abs(), d[2].abs()];
    if a[2] >= a[0] * 0.8 && a[2] >= a[1] * 0.8 {
        2
    } else if a[0] >= a[1] {
        0
    } else {
        1
    }
}

/// Grow a tree. The same settings and seed give the same tree.
pub fn grow(p: &TreeParams, name: &str) -> ObjectDef {
    let fine = p.fine();
    // A tree of another form grows bare, then withers.
    let bare;
    let p = if p.form.is_alive() {
        p
    } else {
        bare = TreeParams { leaf_density: 0.0, ..p.clone() };
        &bare
    };
    // A grown tree standing, in a set with pieces laid by their shape: as a
    // builder of the mod lays one, its crown starting low on the trunk and
    // taller than wide.
    if p.engine == Engine::Growth && p.crown != Crown::Palm && p.form.is_alive() {
        let set = p.blocks().resolve(&p.wood, &p.leaves);
        if let Some(t) = set.tubes() {
            let (sk, height, _, _) = skeleton(&TreeParams { start: p.start * 0.75, length: p.length * 0.8, ..p.clone() });
            return tubes::lay(&sk, p, height, &set, t, name);
        }
    }
    let (mut sk, height, top, growth) = skeleton(p);
    let fallen = p.form == Form::Fallen;
    // (A grown conifer's trunk stands plumb, as a pine's or a fir's does.)
    if growth && matches!(p.crown, Crown::Umbrella | Crown::Cone) && !fallen {
        plumb(&mut sk);
    }
    let mut v = Voxels { m: HashMap::new(), over: HashMap::new(), edge: HashSet::new(), mossy: HashSet::new(), face: HashMap::new() };

    // A pad of needles' blocks, with the middle of its pad.
    let mut pads: HashMap<(i32, i32, i32), [f32; 2]> = HashMap::new();
    // A grown conifer's sprays are needles, not a lattice of twigs under
    // them: plates of them where the set has (a mod's), as hand-built
    // conifers are.
    let sprays = growth && p.crown == Crown::Cone && p.leaf_density > 0.0;

    // Wood: thick parts filled round, thin ones as a line. The trunk is
    // logs standing up; branches are wood, bark on every face, so that no
    // log end shows across the crown.
    for s in &sk.wood {
        if sprays && s.level >= 2 {
            // (Wood laid there stays: leaves never cover it.)
            for (x, y, z) in line_cells(s.a, s.b) {
                v.put(x, y, z, B::Leaves);
                pads.entry((x, y, z)).or_insert([s.a[0], s.a[1]]);
            }
            continue;
        }
        let dir = sub(s.b, s.a);
        let ax = axis(dir);
        let r = s.ra.max(s.rb);
        // (A trunk's piece that leans more than it stands, as a palm's or an
        // acacia's, is bark too: its log ends would show.)
        // (A fallen trunk lies as logs: its broken end shows its rings.)
        let trunk = s.branch == 0;
        let solid = if trunk && (ax == 2 || fallen) { B::Log(ax) } else { B::Bark };
        // Then thinner branches and twigs as the wood thins (the game's
        // Survival lays them a block thick all the same).
        let mean = (s.ra + s.rb) * 0.5;
        let line_block = if growth {
            // Grown wood thins down to its twigs, the trunk's top too:
            // standing, in the set's thinner widths (2 to 12 pixels).
            match mean {
                _ if r >= 0.7 || mean >= 0.45 => solid,
                m if trunk && ax == 2 => {
                    let px = m * 32.0;
                    B::Pillar([2.0f32, 4.0, 6.0, 8.0, 12.0].iter().enumerate().min_by(|a, b| (a.1 - px).abs().total_cmp(&(b.1 - px).abs())).map_or(0, |(k, _)| k as u8))
                }
                // (The game's Survival has no thin wood: a twig a block of
                // bark each would lay the crown's lattice as walls of wood;
                // leaves it is.)
                m if m < 0.3 && !fine => B::Leaves,
                m if m < 0.18 => B::Fence,
                m if m < 0.3 => B::Wall,
                _ => B::Branch,
            }
        } else {
            match mean {
                _ if trunk || r >= 0.7 => solid,
                m if m < 0.3 => B::Fence,
                m if m < 0.42 => B::Wall,
                _ => B::Branch,
            }
        };
        v.line(s.a, s.b, line_block);
        if r >= 0.7 {
            let len2 = dot(dir, dir).max(1e-6);
            let lo = [s.a[0].min(s.b[0]) - r, s.a[1].min(s.b[1]) - r, s.a[2].min(s.b[2]) - r];
            let hi = [s.a[0].max(s.b[0]) + r, s.a[1].max(s.b[1]) + r, s.a[2].max(s.b[2]) + r];
            for x in lo[0].floor() as i32..=hi[0].floor() as i32 {
                for y in lo[1].floor() as i32..=hi[1].floor() as i32 {
                    for z in lo[2].floor() as i32..=hi[2].floor() as i32 {
                        let c = [x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5];
                        let t = (dot(sub(c, s.a), dir) / len2).clamp(0.0, 1.0);
                        let rr = s.ra + (s.rb - s.ra) * t;
                        let q = sub(c, add(s.a, mul(dir, t)));
                        // Trunks are round in plan, whatever their slope.
                        if dot(q, q) <= rr * rr {
                            v.put(x, y, z, solid);
                        }
                    }
                }
            }
        }
    }
    // Roots: buttresses of bark against the foot, lower further out, that
    // go on into the ground.
    if let Some(&(c0, rb)) = sk.trunk.first() {
        for &(a, reach, rise) in &sk.roots {
            let out = [a.cos(), a.sin()];
            let mut cells: Vec<(i32, i32)> = Vec::new();
            let mut d = rb - 0.6;
            while d <= rb + reach {
                let cell = ((c0[0] + out[0] * d).floor() as i32, (c0[1] + out[1] * d).floor() as i32);
                if let Some(&last) = cells.last()
                    && last != cell && last.0 != cell.0 && last.1 != cell.1 {
                    // Face to face: the step across the corner.
                    cells.push((cell.0, last.1));
                }
                if cells.last() != Some(&cell) {
                    cells.push(cell);
                }
                d += 0.25;
            }
            for (x, y) in cells {
                let past = ((x as f32 + 0.5 - c0[0]).hypot(y as f32 + 0.5 - c0[1]) - rb).max(0.0);
                let top = (rise * (1.0 - past / reach)).round() as i32 - 1;
                for z in -2..=top.max(-1) {
                    v.put(x, y, z, B::Root);
                }
            }
        }
    }
    if fallen {
        // The limbs underneath broke off on the ground.
        v.m.retain(|k, _| k.2 >= 0);
        root_plate(&mut v, &sk, p.seed);
    }
    if let Some(top) = top {
        broken_top(&mut v, top, p);
    }
    // Whether a block lies within the trunk (and a little more): no
    // leaves there.
    let bare = sk.clumps.iter().map(|(c, r)| c[2] - r.abs()).fold(f32::MAX, f32::min);
    let inside = |x: i32, y: i32, z: i32| -> bool {
        let zc = z as f32 + 0.5;
        let t = &sk.trunk;
        if t.is_empty() || zc > t[t.len() - 1].0[2] + 0.5 {
            return false;
        }
        let i = t.partition_point(|(c, _)| c[2] < zc).min(t.len() - 1);
        let (c, r) = t[i];
        // Under the crown, round a thick trunk a little more, so that no
        // leaf shows on its bare bark; in the crown, leaves may hug it
        // (a sleeve of air round it would show through).
        (x as f32 + 0.5 - c[0]).hypot(y as f32 + 0.5 - c[1]) < r + if r >= 0.9 && zc < bare { 0.35 } else { 0.0 }
    };

    // A conifer's branches under a coat of needles (not its roots).
    if p.crown == Crown::Cone && p.leaf_density > 0.0 && !growth {
        let reach = p.trunk * 0.5 + 0.6;
        let tops: Vec<(i32, i32, i32)> = v.m.iter().filter(|(k, b)| b.wood() && k.2 as f32 > height * p.start * 0.8 && ((k.0 as f32 + 0.5).powi(2) + (k.1 as f32 + 0.5).powi(2)).sqrt() > reach).map(|(k, _)| *k).collect();
        for (x, y, z) in tops {
            // Needles over each branch and along its sides: a plate.
            for (dx, dy, dz) in [(0, 0, 1), (1, 0, 0), (-1, 0, 0), (0, 1, 0), (0, -1, 0)] {
                v.put(x + dx, y + dy, z + dz, B::Leaves);
                v.over.entry((x + dx, y + dy, z + dz)).or_insert(Role::Needles);
            }
        }
        // And the leader at the top of the crown, all round; lower, the
        // layers of branches stand apart.
        let leader: Vec<(i32, i32, i32)> = v.m.iter().filter(|(k, b)| b.wood() && k.2 as f32 > height * (0.75 + 0.15 * p.start) && ((k.0 as f32 + 0.5).powi(2) + (k.1 as f32 + 0.5).powi(2)).sqrt() <= reach).map(|(k, _)| *k).collect();
        for (x, y, z) in leader {
            for (dx, dy, _) in &SIDES[..4] {
                v.put(x + dx, y + dy, z, B::Leaves);
                v.over.insert((x + dx, y + dy, z), Role::Top);
            }
        }
    }

    // Leaves: lumpy clumps, flatter under an umbrella; fronds.
    let squash = match p.crown {
        Crown::Umbrella => 0.6,
        Crown::Cone => 0.5,
        _ => 0.85,
    };
    let seed = p.seed;
    // Holes as large as the clumps make them: wider in a giant's crown.
    let cell = (p.leaf_size * 0.75).max(1.6);
    let holes = 0.12 + 0.3 * (1.0 - p.leaf_density.clamp(0.0, 1.0));
    // Clumps smaller near the trunk, so that the limbs show under the crown.
    let spread = sk.clumps.iter().map(|(c, _)| c[0].hypot(c[1])).fold(1.0f32, f32::max);
    // (A clump of negative radius is one kept whole near the trunk.)
    // A conifer's needles in plain plates; the others' clumps in lobes,
    // rough with noise: round, uneven, with no flat face.
    let lobed = !matches!(p.crown, Crown::Cone | Crown::Palm);
    let mut lobes: Vec<(V, f32)> = Vec::new();
    for (ci, &(c, r)) in sk.clumps.iter().enumerate() {
        // (A narrow crown keeps its clumps whole.)
        let whole = r < 0.0;
        let r = r.abs();
        let r = if p.crown == Crown::Palm || spread < 5.0 || whole { r } else { r * (0.45 + 0.55 * (c[0].hypot(c[1]) / (spread * 0.7)).min(1.0)) }.max(0.8);
        lobes.clear();
        lobes.push((c, if lobed { r * 0.8 } else { r }));
        if lobed {
            let n = 2 + (r as usize).min(4);
            for k in 0..n {
                let h = |salt: u64| hash3(ci as i32, k as i32, salt as i32, seed ^ 0x10B);
                let dir = norm([h(1) * 2.0 - 1.0, h(2) * 2.0 - 1.0, (h(3) * 2.0 - 1.0) * 0.6 + 0.15]);
                lobes.push((add(c, mul(dir, r * (0.4 + 0.3 * h(4)))), r * (0.45 + 0.25 * h(5))));
            }
        }
        let n = (r * 1.3).ceil() as i32 + 1;
        let (cx, cy, cz) = (c[0].floor() as i32, c[1].floor() as i32, c[2].floor() as i32);
        for x in cx - n..=cx + n {
            for y in cy - n..=cy + n {
                for z in cz - n..=cz + n {
                    let at = [x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5];
                    // How deep inside the clump: 1 at a lobe's heart, 0 at its rim.
                    let mut f = f32::MIN;
                    for &(lc, lr) in &lobes {
                        let hz = (lr * squash).max(0.8);
                        let q = [(at[0] - lc[0]) / lr, (at[1] - lc[1]) / lr, (at[2] - lc[2]) / hz];
                        f = f.max(1.0 - dot(q, q));
                    }
                    if f < -0.6 {
                        continue;
                    }
                    if lobed {
                        f += (vnoise(at[0] * 0.6, at[1] * 0.6, at[2] * 0.6, seed ^ 0x77) - 0.5) * 1.1;
                        // Thinner underneath, where the light does not reach.
                        if at[2] < c[2] - r * 0.25 {
                            f -= 0.12;
                        }
                    }
                    if f <= 0.0 {
                        continue;
                    }
                    // Round holes the wood shows through (not in a
                    // conifer's needles).
                    let hole = lobed && vnoise(at[0] / cell, at[1] / cell, at[2] / cell, seed ^ 0x51) < holes;
                    // The rim, thinner as Rims asks.
                    let rim = lobed && f < 0.3;
                    if rim && p.edge > 0.0 && hash3(x, y, z, seed ^ 0xED6E) < p.edge * 0.7 {
                        continue;
                    }
                    if !hole && !inside(x, y, z) && (f > 0.45 || hash3(x, y, z, seed) < p.leaf_density * (0.35 + f * 1.6)) {
                        v.put(x, y, z, B::Leaves);
                        if rim {
                            v.edge.insert((x, y, z));
                        }
                    }
                }
            }
        }
    }
    // The Growth engine's tufts: small, ragged at the rim, a conifer's flat.
    for (ti, t) in sk.tufts.iter().enumerate() {
        let rz = (t.r * t.flat).max(0.55);
        let n = t.r.ceil() as i32 + 1;
        let (cx, cy, cz) = (t.c[0].floor() as i32, t.c[1].floor() as i32, t.c[2].floor() as i32);
        for x in cx - n..=cx + n {
            for y in cy - n..=cy + n {
                for z in cz - n..=cz + n {
                    let at = [x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5];
                    let q = [(at[0] - t.c[0]) / t.r, (at[1] - t.c[1]) / t.r, (at[2] - t.c[2]) / rz];
                    let f = 1.0 - dot(q, q) + (vnoise(at[0] * 0.8, at[1] * 0.8, at[2] * 0.8, seed ^ 0x7F7) - 0.5) * 0.7;
                    if (f <= 0.0 && (x, y, z) != (cx, cy, cz)) || inside(x, y, z) {
                        continue;
                    }
                    // (The block it grows from is always there.)
                    let rim = f < 0.3 && (x, y, z) != (cx, cy, cz);
                    if rim && hash3(x, y, z, seed ^ (0xED6E + ti as u64 % 7)) < 0.3 + p.edge * 0.5 {
                        continue;
                    }
                    v.put(x, y, z, B::Leaves);
                    if t.needles {
                        pads.entry((x, y, z)).or_insert([t.c[0], t.c[1]]);
                    } else if rim {
                        v.edge.insert((x, y, z));
                    }
                }
            }
        }
    }
    // A pad's rim is needle plates reaching out of it, its top tips of
    // needles; its middle stays a block of needles.
    for (&(x, y, z), c) in &pads {
        let away = [x as f32 + 0.5 - c[0], y as f32 + 0.5 - c[1]];
        let open = SIDES[..4].iter().filter(|(dx, dy, _)| !v.m.contains_key(&(x + dx, y + dy, z))).max_by(|a, b| (a.0 as f32 * away[0] + a.1 as f32 * away[1]).total_cmp(&(b.0 as f32 * away[0] + b.1 as f32 * away[1])));
        if let Some(&(dx, dy, _)) = open {
            v.over.insert((x, y, z), Role::Needles);
            v.face.insert((x, y, z), (dx as i8, dy as i8));
        } else if !v.m.contains_key(&(x, y, z + 1)) {
            v.over.insert((x, y, z), Role::Top);
        }
    }
    for line in &sk.fronds {
        for w in line.windows(2) {
            v.line(w[0], w[1], B::Leaves);
        }
        // Wider in the middle of the frond.
        let n = line.len();
        for (i, &q) in line.iter().enumerate().skip(1) {
            let t = i as f32 / n as f32;
            if (0.15..0.65).contains(&t) && hash3(i as i32, n as i32, q[2] as i32, seed) < 0.7 {
                let d = norm(sub(line[i], line[i - 1]));
                let side = norm(cross(d, [0.0, 0.0, 1.0]));
                for s in [-1.0, 1.0] {
                    let b = add(q, mul(side, s));
                    v.put(b[0].floor() as i32, b[1].floor() as i32, b[2].floor() as i32, B::Leaves);
                }
            }
        }
    }

    // A weeping crown's curtains, from the underside of its rim.
    if p.crown == Crown::Weeping && p.leaf_density > 0.0 {
        let mut starts: Vec<(i32, i32, i32)> = v.m.iter().filter(|(_, b)| **b == B::Leaves).map(|(k, _)| *k).filter(|&(x, y, z)| v.get(x, y, z - 1).is_none()).collect();
        starts.sort_unstable();
        let reach = starts.iter().map(|&(x, y, _)| ((x * x + y * y) as f32).sqrt()).fold(0.0f32, f32::max);
        for (x, y, z) in starts {
            let out = ((x * x + y * y) as f32).sqrt() / reach.max(1.0);
            // Strands a block apart, longer towards the rim.
            if growth {
                // In veils, with the sky between them; each strand drifts
                // out a little as it falls.
                let veil = vnoise(x as f32 * 0.35, y as f32 * 0.35, 0.0, seed ^ 0x7E11) > 0.42;
                if out > 0.35 && veil && (x + y).rem_euclid(2) == 0 && hash3(x, y, z, seed ^ 7) < 0.55 {
                    let length = 2 + (hash3(x, y, z, seed ^ 11) * height * 0.5 * out.powf(1.5)) as i32;
                    let (dx, dy) = if x.abs() >= y.abs() { (x.signum(), 0) } else { (0, y.signum()) };
                    let (mut sx, mut sy) = (x, y);
                    for k in 1..=length {
                        let zz = z - k;
                        if zz < 1 {
                            break;
                        }
                        if k % 4 == 0 {
                            (sx, sy) = (sx + dx, sy + dy);
                        }
                        if v.get(sx, sy, zz).is_none() {
                            v.put(sx, sy, zz, B::Leaves);
                        }
                    }
                }
            } else if out > 0.3 && (x + y).rem_euclid(2) == 0 && hash3(x, y, z, seed ^ 7) < 0.6 {
                let length = 2 + (hash3(x, y, z, seed ^ 11) * height * 0.55 * out) as i32;
                for zz in (z - length).max(1)..z {
                    if v.get(x, y, zz).is_none() {
                        v.put(x, y, zz, B::Leaves);
                    }
                }
            }
        }
    }

    // Branches tucked into the foliage: the end of a log (its rings) that
    // looks out into the crown gets a leaf over it.
    if p.leaf_density > 0.0 && p.leaf_size > 0.0 && p.crown != Crown::Palm {
        let crown = (height * p.start * 0.6).max(3.0) as i32;
        let mut ends: Vec<(i32, i32, i32)> = Vec::new();
        for (&(x, y, z), &b) in &v.m {
            let B::Log(a) = b else { continue };
            if z < crown {
                continue;
            }
            let s = match a {
                0 => [(1, 0, 0), (-1, 0, 0)],
                1 => [(0, 1, 0), (0, -1, 0)],
                _ => [(0, 0, 1), (0, 0, 1)],
            };
            for (dx, dy, dz) in s {
                if v.get(x + dx, y + dy, z + dz).is_none() && !inside(x + dx, y + dy, z + dz) {
                    ends.push((x + dx, y + dy, z + dz));
                }
            }
        }
        ends.sort_unstable();
        for (x, y, z) in ends {
            v.put(x, y, z, B::Leaves);
        }
    }

    // The flare smoothed: stairs on its steps, slabs on its root tips.
    if fine && p.flare > 0.0 && !fallen {
        let flare_top = (2.0 + p.trunk * 1.2).ceil() as i32;
        let mut stairs = Vec::new();
        let mut slabs = Vec::new();
        for (&(x, y, z), &b) in &v.m {
            if !b.solid() || z < 0 || z > flare_top || v.get(x, y, z + 1).is_some() {
                continue;
            }
            let (cx, cy) = (x as f32 + 0.5 - p.trunk * 0.25, y as f32 + 0.5 - p.trunk * 0.25);
            let (dx, dy) = if cx.abs() >= cy.abs() { (-(cx.signum() as i8), 0) } else { (0, -(cy.signum() as i8)) };
            if v.get(x + dx as i32, y + dy as i32, z + 1).is_some_and(B::solid) {
                stairs.push(((x, y, z + 1), B::Stair(dx, dy)));
            } else if z == 0 && SIDES[..4].iter().filter(|s| v.get(x + s.0, y + s.1, z).is_some_and(B::wood)).count() == 1 {
                slabs.push((x, y, z));
            }
        }
        for (k, b) in stairs {
            v.m.insert(k, b);
        }
        for k in slabs {
            v.m.insert(k, B::Slab);
        }
    }

    // Leaves within reach of wood (the game's seven blocks), and nothing
    // left floating.
    let mut dist: HashMap<(i32, i32, i32), u8> = HashMap::new();
    let mut queue: VecDeque<(i32, i32, i32)> = VecDeque::new();
    let mut keys: Vec<_> = v.m.keys().copied().collect();
    keys.sort_unstable();
    for &k in &keys {
        if v.m[&k].wood() {
            dist.insert(k, 0);
            queue.push_back(k);
        }
    }
    while let Some((x, y, z)) = queue.pop_front() {
        let d = dist[&(x, y, z)];
        if d >= reach(p.crown) {
            continue;
        }
        for s in SIDES {
            let n = (x + s.0, y + s.1, z + s.2);
            if v.m.get(&n) == Some(&B::Leaves) && !dist.contains_key(&n) {
                dist.insert(n, d + 1);
                queue.push_back(n);
            }
        }
    }
    v.m.retain(|k, b| *b != B::Leaves || dist.contains_key(k));
    let mut seen: HashMap<(i32, i32, i32), ()> = HashMap::new();
    for &k in &keys {
        if k.2 <= 0 && v.m.get(&k).is_some_and(|b| b.wood() || matches!(b, B::Slab)) {
            seen.insert(k, ());
            queue.push_back(k);
        }
    }
    while let Some((x, y, z)) = queue.pop_front() {
        for s in SIDES {
            let n = (x + s.0, y + s.1, z + s.2);
            if v.m.contains_key(&n) && !seen.contains_key(&n) {
                seen.insert(n, ());
                queue.push_back(n);
            }
        }
    }
    v.m.retain(|k, _| seen.contains_key(k));

    // The ground at the foot turned by the roots: rooted dirt, some coarse
    // dirt, under the trunk and its roots and around them. A palm's foot
    // keeps its sand; it has a small bulb instead.
    let r0 = (p.trunk * 0.5).max(0.5);
    let centre = if (p.trunk.round() as i32).max(1) % 2 == 0 { 0.0 } else { 0.5 };
    if fallen {
        // Its foot is the root plate.
    } else if p.crown == Crown::Palm {
        if fine {
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                if v.get(dx, dy, 0).is_none() {
                    v.m.insert((dx, dy, 0), B::Stair(-dx as i8, -dy as i8));
                }
            }
        }
    } else {
        let feet: Vec<(i32, i32)> = v.m.iter().filter(|(k, b)| k.2 == 0 && !matches!(b, B::Leaves)).map(|(k, _)| (k.0, k.1)).collect();
        let reach = r0 + 1.0 + p.flare * r0;
        let n = reach.ceil() as i32 + 1;
        let mut ground: HashMap<(i32, i32), bool> = HashMap::new();
        for x in -n..=n {
            for y in -n..=n {
                let d = (x as f32 + 0.5 - centre).hypot(y as f32 + 0.5 - centre);
                if d <= reach {
                    ground.insert((x, y), d <= r0 + 0.5);
                }
            }
        }
        for &(x, y) in &feet {
            ground.insert((x, y), true);
            for (dx, dy, _) in &SIDES[..4] {
                ground.entry((x + dx, y + dy)).or_insert(false);
            }
        }
        let mut cells: Vec<_> = ground.into_iter().collect();
        cells.sort_unstable();
        for ((x, y), under) in cells {
            if v.get(x, y, -1).is_some() {
                continue;
            }
            let h = hash3(x, y, -1, seed ^ 0x700);
            let b = if under {
                Some(B::Ground(h < 0.8))
            } else if h < 0.45 {
                Some(B::Ground(true))
            } else if h < 0.65 {
                Some(B::Ground(false))
            } else {
                None
            };
            if let Some(b) = b {
                v.m.insert((x, y, -1), b);
            }
        }
    }

    // Vines hanging from the rim of a damp tree's crown.
    let leafy = p.leaf_density > 0.0 && p.leaf_size > 0.0;
    if leafy && vines(p) {
        let mut leaves: Vec<(i32, i32, i32)> = v.m.iter().filter(|(_, b)| **b == B::Leaves).map(|(k, _)| *k).collect();
        leaves.sort_unstable();
        let share = if p.crown == Crown::Weeping { 0.04 } else { 0.012 };
        for (x, y, z) in leaves {
            for (k, (dx, dy)) in [(1, 0), (-1, 0), (0, 1), (0, -1)].into_iter().enumerate() {
                let (vx, vy) = (x + dx, y + dy);
                if hash3(vx, vy, z, seed ^ (0x51E + k as u64)) >= share || v.get(vx, vy, z).is_some() || v.get(vx, vy, z - 1).is_some() {
                    continue;
                }
                // The vine faces back to the leaf it hangs from.
                let face = [1u8, 0, 3, 2][k];
                let length = 2 + (hash3(vx, vy, z, seed ^ 0xF1) * (3.0 + height * 0.12)) as i32;
                for zz in ((z - length).max(2)..=z).rev() {
                    if v.get(vx, vy, zz).is_some() {
                        break;
                    }
                    v.m.insert((vx, vy, zz), B::Vine(face));
                }
            }
        }
    }
    // Leaves fallen on the ground under a broad-leaved crown.
    if leafy && let Some(litter) = litter(p) {
        let under: std::collections::HashSet<(i32, i32)> = v.m.iter().filter(|(k, b)| **b == B::Leaves && k.2 > 1).map(|(k, _)| (k.0, k.1)).collect();
        let mut cells: Vec<(i32, i32)> = under.into_iter().collect();
        cells.sort_unstable();
        for (x, y) in cells {
            let h = hash3(x, y, 0, seed ^ 0x1177E5);
            if h < 0.1 && v.get(x, y, 0).is_none() && (x as f32 + 0.5 - centre).hypot(y as f32 + 0.5 - centre) > r0 + 0.8 {
                v.m.insert((x, y, 0), B::Litter(litter, 1 + (h * 40.0) as u8 % 4, (hash3(x, y, 1, seed) * 4.0) as u8));
            }
        }
    }

    if p.moss > 0.0 {
        grow_moss(&mut v, p, fallen);
    }
    if p.snow > 0.0 {
        lay_snow(&mut v, p);
    }

    build(&v, &dist, p, name)
}

/// What becomes of a tree of another form than alive, from its skeleton
/// grown whole and bare: the trunk broken or cut, the limbs broken short,
/// a fallen one laid along the ground (towards +x). Gives where a standing
/// trunk now ends.
fn wither(sk: &mut Skeleton, p: &TreeParams, height: f32, growth: bool) -> Option<f32> {
    let mut rng = Rng(p.seed ^ 0xDEAD_7EE5);
    let top = match p.form {
        Form::Alive => return None,
        Form::Dead => height * (0.45 + 0.45 * rng.f()),
        Form::Fallen => height * (0.6 + 0.4 * rng.f()),
        Form::Stump => (1.2 + p.trunk * 0.6 + rng.f() * 1.5).min(height * 0.5).max(1.0),
    };
    sk.clumps.clear();
    sk.fronds.clear();
    sk.tufts.clear();
    let h = |branch: u32, salt: i32| hash3(branch as i32, salt, 0, p.seed ^ 0xB4A);
    // A grown tree has many limbs: a dead one keeps its thickest, longer,
    // not a stub of each.
    let mut thick: HashMap<u32, f32> = HashMap::new();
    for s in sk.wood.iter().filter(|s| s.level == 1) {
        let r = thick.entry(s.branch).or_insert(0.0);
        *r = r.max(s.ra);
    }
    let mut radii: Vec<f32> = thick.values().copied().collect();
    radii.sort_by(|a, b| b.total_cmp(a));
    let stout = radii.get(radii.len() * 2 / 5).copied().unwrap_or(0.0);
    let wood = std::mem::take(&mut sk.wood);
    for mut s in wood {
        if s.branch == 0 {
            if s.a[2] >= top {
                continue;
            }
            if s.b[2] > top {
                let t = (top - s.a[2]) / (s.b[2] - s.a[2]).max(1e-6);
                s.b = add(s.a, mul(sub(s.b, s.a), t));
                s.rb = s.ra + (s.rb - s.ra) * t;
            }
            sk.wood.push(s);
            continue;
        }
        // How much of a branch is left.
        let keep = match (p.form, s.level) {
            (Form::Stump, _) => 0.0,
            (_, 1) if growth && thick.get(&s.branch).copied().unwrap_or(0.0) < stout => 0.0,
            (_, 1) if growth => 0.4 + 0.5 * h(s.branch, 1),
            (_, 2) if growth => if h(s.branch, 2) < 0.25 { 0.6 } else { 0.0 },
            (Form::Fallen, 1) => 0.35 + 0.5 * h(s.branch, 1),
            (_, 1) => 0.2 + 0.55 * h(s.branch, 1),
            (_, 2) if h(s.branch, 2) < 0.35 => 0.5,
            _ => 0.0,
        };
        if keep > 0.0 && s.along <= (keep * s.length).max(1.0) {
            sk.wood.push(s);
        }
    }
    sk.trunk.retain(|(c, _)| c[2] <= top);
    if p.form != Form::Fallen {
        return Some(top);
    }
    // Laid down: what stood up lies along +x, the trunk's axis as high as
    // the trunk is thick there, so that it rests on the ground.
    sk.roots.clear();
    let trunk = sk.trunk.clone();
    let at = |z: f32| -> (V, f32) {
        if trunk.is_empty() {
            return ([0.0, 0.0, z], 0.5);
        }
        let i = trunk.partition_point(|(c, _)| c[2] < z).min(trunk.len() - 1);
        trunk[i]
    };
    let lay = |q: V| -> V {
        let (c, r) = at(q[2]);
        [q[2], q[1], c[0] - q[0] + r.max(0.5)]
    };
    for s in &mut sk.wood {
        s.a = lay(s.a);
        s.b = lay(s.b);
    }
    for t in &mut sk.trunk {
        t.0 = lay(t.0);
    }
    None
}

/// A fallen tree's root plate: a disc of roots and earth standing up at
/// its foot, ragged at its rim.
fn root_plate(v: &mut Voxels, sk: &Skeleton, seed: u64) {
    let Some(&(c, r)) = sk.trunk.first() else { return };
    let big = 1.6 * r + 1.2 + hash3(1, 2, 3, seed ^ 0x9A7E) * 0.8;
    let n = big.ceil() as i32 + 1;
    for y in c[1].floor() as i32 - n..=c[1].floor() as i32 + n {
        for z in 0..=(c[2] + big).ceil() as i32 {
            let d = (y as f32 + 0.5 - c[1]).hypot(z as f32 + 0.5 - c[2]);
            let rim = big * (0.8 + 0.35 * hash3(y, z, 0, seed ^ 0x7A7E));
            if d > rim {
                continue;
            }
            let h = hash3(y, z, -1, seed ^ 0x9007);
            // The broken roots on its face, the earth they hold between.
            let b = if d <= r + 0.3 || h < 0.4 { B::Root } else { B::Ground(h < 0.75) };
            v.put(-1, y, z, b);
            if d <= rim * 0.7 && hash3(y, z, -2, seed ^ 0x9008) < 0.3 {
                v.put(-2, y, z, B::Root);
            }
        }
    }
}

/// The top of a trunk broken or cut at `top`: ragged on a thick trunk, its
/// highest wood the stump's.
fn broken_top(v: &mut Voxels, top: f32, p: &TreeParams) {
    let highest = v.m.iter().filter(|(_, b)| matches!(b, B::Log(2))).map(|(k, _)| k.2).max();
    let Some(zt) = highest.filter(|&z| z as f32 >= top - 1.5) else { return };
    let mut cols: Vec<(i32, i32)> = v.m.iter().filter(|(k, b)| k.2 == zt && matches!(b, B::Log(2))).map(|(k, _)| (k.0, k.1)).collect();
    cols.sort_unstable();
    for (x, y) in cols {
        let mut z = zt;
        // Splinters a block or two lower here and there.
        if p.trunk >= 2.0 {
            let drop = (hash3(x, y, zt, p.seed ^ 0x5717) * 2.6) as i32;
            for k in 0..drop.min(zt) {
                v.m.remove(&(x, y, zt - k));
            }
            z = zt - drop.min(zt);
        }
        if matches!(v.get(x, y, z), Some(B::Log(2))) && v.get(x, y, z + 1).is_none() {
            v.over.insert((x, y, z), Role::Stump);
        }
    }
}

/// Moss over old wood: patches on the wood low down (on all of a fallen
/// trunk), and carpets on what lies open to the sky near the ground.
fn grow_moss(v: &mut Voxels, p: &TreeParams, fallen: bool) {
    let mut wood: Vec<(i32, i32, i32)> = v.m.iter().filter(|(_, b)| b.solid()).map(|(k, _)| *k).collect();
    wood.sort_unstable();
    let low = if fallen || p.form == Form::Stump { i32::MAX } else { 4 };
    for (x, y, z) in wood {
        let near = z <= low;
        let patch = vnoise(x as f32 * 0.35, y as f32 * 0.35, z as f32 * 0.35, p.seed ^ 0x3055);
        if patch < p.moss * if near { 0.9 } else { 0.35 } {
            v.mossy.insert((x, y, z));
        }
        if (near || p.form != Form::Alive) && z <= 6 && v.get(x, y, z + 1).is_none() && hash3(x, y, z, p.seed ^ 0xCA2) < p.moss * 0.6 {
            v.m.insert((x, y, z + 1), B::Moss);
        }
    }
}

/// Whether a tree of `p` has vines: a weeping one, or one of damp woods.
fn vines(p: &TreeParams) -> bool {
    p.crown == Crown::Weeping || (p.crown != Crown::Palm && matches!(p.leaves.as_str(), "jungle" | "dark_oak" | "mangrove"))
}

/// What falls from a tree of `p` onto the ground under it: the game's leaf
/// litter (0) under broad leaves, pink petals (1) under a cherry.
fn litter(p: &TreeParams) -> Option<u8> {
    match p.leaves.as_str() {
        "oak" | "dark_oak" | "birch" | "pale_oak" if p.crown != Crown::Palm => Some(0),
        "cherry" => Some(1),
        _ => None,
    }
}

/// How far leaves may be from wood, counted through leaves: a little past
/// the game's reach, so that the reach does not cut a crown flat (the
/// leaves are persistent, and the farthest say 7), and further for a
/// palm's long fronds.
pub fn reach(crown: Crown) -> u8 {
    if crown == Crown::Palm { 12 } else { 8 }
}

/// The block state of each block, as the tree's block set says its role
/// is laid, and the object they make.
fn build(v: &Voxels, dist: &HashMap<(i32, i32, i32), u8>, p: &TreeParams, name: &str) -> ObjectDef {
    let set = p.blocks().resolve(&p.wood, &p.leaves);
    let centre = if (p.trunk.round() as i32).max(1) % 2 == 0 { 0.0 } else { 0.5 };
    // (How tall it stands, for a role's lower part.)
    let tall = v.m.keys().map(|&(_, _, z)| z + 1).max().unwrap_or(1).max(1) as f32;
    // (A grown tree's trunk shows its bark where it steps in, not the
    // rings of a log's top, which read as pale stone at its foot.)
    let growth = p.engine == Engine::Growth && p.crown != Crown::Palm;
    let state = |k: (i32, i32, i32), b: B| -> Option<String> {
        let (x, y, z) = k;
        // (A log's top, or a lying log's either end, open to the air.)
        let open_end = |b: B| {
            let B::Log(a) = b else { return false };
            let d = [(a == 0) as i32, (a == 1) as i32, (a == 2) as i32];
            !v.get(x + d[0], y + d[1], z + d[2]).is_some_and(B::solid) || (a != 2 && !v.get(x - d[0], y - d[1], z - d[2]).is_some_and(B::solid))
        };
        let role = match v.over.get(&k) {
            Some(&o) if (o.leaves() && b == B::Leaves) || (o == Role::Stump && b.solid()) => o,
            _ if b == B::Leaves && v.edge.contains(&k) => Role::LeavesEdge,
            _ if growth && open_end(b) => Role::Bark,
            _ => b.role(),
        };
        // Which way out from the trunk.
        let out = || {
            let (fx, fy) = (x as f32 + 0.5 - centre, y as f32 + 0.5 - centre);
            if fx.abs() >= fy.abs() { (fx.signum() as i8, 0) } else { (0, fy.signum() as i8) }
        };
        let mut cell = match b {
            B::Log(a) => Cell { axis: a, ..Cell::default() },
            B::Pillar(k) => Cell { thickness: k as f32 / 4.0, ..Cell::default() },
            B::Leaves => Cell { distance: dist.get(&k).copied().unwrap_or(1), ..Cell::default() },
            B::Stair(dx, dy) => Cell { facing: (dx, dy), ..Cell::default() },
            B::Vine(face) => Cell { count: face, ..Cell::default() },
            // (Facing north, east, south, west.)
            B::Litter(_, n, f) => Cell { count: n, facing: [(0, -1), (1, 0), (0, 1), (-1, 0)][f as usize % 4], ..Cell::default() },
            B::Snow(n) => Cell { count: n, ..Cell::default() },
            _ => Cell::default(),
        };
        // Patches of the set's yellower or darker leaves.
        if p.foliage != 0.0 && role.leaves() && vnoise(x as f32 * 0.3, y as f32 * 0.3, z as f32 * 0.3, p.seed ^ 0x70E) < p.foliage.abs() * 0.9 {
            cell.tone = p.foliage.signum() as i8;
        }
        if matches!(role, Role::Needles | Role::LeavesEdge) {
            cell.facing = v.face.get(&k).copied().unwrap_or_else(out);
        }
        cell.mossy = v.mossy.contains(&k);
        let beside = |side: usize| {
            let (dx, dy, dz) = SIDES[side];
            v.get(x + dx, y + dy, z + dz).map(B::role)
        };
        let patch = set.mix(role).is_some_and(|(_, above, scale, below)| {
            if below > 0.0 {
                // The lower part, its edge ragged.
                z as f32 / tall + (vnoise(x as f32 * 0.7, y as f32 * 0.7, z as f32 * 0.25, p.seed ^ 0x314) - 0.5) * 0.16 < below
            } else {
                vnoise(x as f32 * scale, y as f32 * scale, z as f32 * scale, p.seed ^ 0x313) > above
            }
        });
        set.state(role, cell, &beside, patch)
    };
    let reach = v.m.keys().map(|&(x, y, _)| x.abs().max(y.abs())).max().unwrap_or(0);
    // Roots and root ground go under the foot, the anchor.
    let depth = -v.m.keys().map(|&(_, _, z)| z).min().unwrap_or(0).min(0);
    let height = v.m.keys().map(|&(_, _, z)| z + 1 + depth).max().unwrap_or(1).max(1);
    let width = 2 * reach + 1;
    let mut palette = vec!["minecraft:air".to_owned()];
    let mut index: HashMap<String, u16> = HashMap::new();
    let mut data = vec![0u16; (width * width * height) as usize];
    let mut keys: Vec<_> = v.m.keys().copied().collect();
    keys.sort_unstable();
    for k in keys {
        let Some(s) = state(k, v.m[&k]) else { continue };
        let n = *index.entry(s.clone()).or_insert_with(|| {
            palette.push(s);
            (palette.len() - 1) as u16
        });
        let (bx, bz, by) = ((k.0 + reach) as usize, (k.1 + reach) as usize, (k.2 + depth) as usize);
        data[bx + bz * width as usize + by * (width * width) as usize] = n;
    }
    let mut def = ObjectDef::new(name, [width as u16, height as u16, width as u16], palette, data);
    def.anchor = [reach as u16, depth as u16, reach as u16];
    def.source = SOURCE.to_owned();
    def
}

/// The skeleton `p` grows (bare already when not alive), withered to its
/// form: it, its height, where a dead tree is broken and whether the Growth
/// engine grew it.
/// A conifer's trunk stood plumb: what is at each height moved across by
/// how far the trunk's axis there stands from over its foot, so that the
/// trunk rises as one straight column and its limbs keep to it.
fn plumb(sk: &mut Skeleton) {
    let Some(&(foot, _)) = sk.trunk.first() else { return };
    // (The standing part of the trunk.)
    let mut stand: Vec<V> = vec![foot];
    for w in sk.trunk.windows(2) {
        let d = sub(w[1].0, w[0].0);
        let l = dot(d, d).sqrt();
        if l > 1e-4 && d[2] / l < 0.6 {
            break;
        }
        stand.push(w[1].0);
    }
    if stand.len() < 2 {
        return;
    }
    let (lo, hi) = (stand[0][2], stand[stand.len() - 1][2]);
    let shift = |v: V| -> V {
        let z = v[2].clamp(lo, hi);
        let at = stand.windows(2).find(|w| w[0][2] <= z && z <= w[1][2]).map_or(stand[stand.len() - 1], |w| {
            let t = if (w[1][2] - w[0][2]).abs() < 1e-4 { 0.0 } else { (z - w[0][2]) / (w[1][2] - w[0][2]) };
            add(w[0], mul(sub(w[1], w[0]), t))
        });
        [v[0] - (at[0] - foot[0]), v[1] - (at[1] - foot[1]), v[2]]
    };
    for s in &mut sk.wood {
        (s.a, s.b) = (shift(s.a), shift(s.b));
    }
    for c in &mut sk.clumps {
        c.0 = shift(c.0);
    }
    for f in &mut sk.fronds {
        for v in f.iter_mut() {
            *v = shift(*v);
        }
    }
    for t in &mut sk.trunk {
        t.0 = shift(t.0);
    }
    for t in &mut sk.tufts {
        t.c = shift(t.c);
    }
}

fn skeleton(p: &TreeParams) -> (Skeleton, f32, Option<f32>, bool) {
    let mut rng = Rng(p.seed.wrapping_mul(0x2545_F491_4F6C_DD1D) ^ 0x5EED);
    let height = (p.height * (0.88 + rng.f() * 0.24)).max(4.0);
    let fine = p.fine();
    // (A palm grows by the rules either way: a trunk and its fronds.)
    let growth = p.engine == Engine::Growth && p.crown != Crown::Palm;
    let mut sk = if growth { growth::grow(p, fine, rng, height) } else { Grower { p, fine, branches: 0, rng, sk: Skeleton::default(), height }.grow() };
    let top = wither(&mut sk, p, height, growth);
    (sk, height, top, growth)
}

/// `n` trees of the same settings, each of its own seed: `seed`, `seed + 1`…
pub fn variants(p: &TreeParams, name: &str, n: usize) -> Vec<ObjectDef> {
    (0..n)
        .map(|k| {
            let mut q = p.clone();
            q.seed = p.seed.wrapping_add(k as u64);
            grow(&q, &format!("{name} {}", k + 1))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blocks(def: &ObjectDef) -> Vec<((usize, usize, usize), &str)> {
        let [w, h, l] = def.size.map(|s| s as usize);
        let mut out = Vec::new();
        for y in 0..h {
            for z in 0..l {
                for x in 0..w {
                    let k = def.at(x, y, z);
                    if k != 0 {
                        out.push(((x, y, z), def.palette[k as usize].as_str()));
                    }
                }
            }
        }
        out
    }

    /// The height of a tree over its foot, and the width of its crown.
    fn measure(def: &ObjectDef) -> (usize, usize) {
        (def.size[1] as usize - def.anchor[1] as usize, def.size[0].max(def.size[2]) as usize)
    }

    #[test]
    fn leaf_colour_and_snow_lay_their_blocks() {
        let blocks_of = |p: &TreeParams| -> Vec<String> { blocks(&grow(p, "t")).into_iter().map(|(_, b)| b.split('[').next().unwrap_or(b).to_owned()).collect() };
        let count = |all: &[String], id: &str| all.iter().filter(|b| *b == id).count();
        let oak = TreePreset::Oak.params();
        let plain = blocks_of(&oak);
        assert_eq!(count(&plain, "minecraft:birch_leaves") + count(&plain, "minecraft:snow"), 0, "none at their defaults");
        let warm = blocks_of(&TreeParams { foliage: -1.0, ..oak.clone() });
        let (birch, own) = (count(&warm, "minecraft:birch_leaves"), count(&warm, "minecraft:oak_leaves"));
        assert!(birch * 2 > own, "yellower: most of the leaves birch's ({birch} to {own})");
        let dark = blocks_of(&TreeParams { foliage: 0.5, ..oak.clone() });
        assert!(count(&dark, "minecraft:dark_oak_leaves") > count(&plain, "minecraft:dark_oak_leaves"), "greener: more dark oak leaves");
        let snowy = grow(&TreeParams { snow: 0.8, ..oak.clone() }, "t");
        let snow: Vec<_> = blocks(&snowy).into_iter().filter(|(_, b)| b.starts_with("minecraft:snow[")).collect();
        assert!(snow.len() > 20, "snow on the crown ({})", snow.len());
        let [w, _, l] = snowy.size.map(|s| s as usize);
        for ((x, y, z), b) in &snow {
            let under = snowy.palette[snowy.at(*x, *y - 1, *z) as usize].as_str();
            assert!(under.contains("leaves") || under.contains("_log") || under.contains("_wood"), "{b} lies on {under}");
            assert!(*x < w && *z < l);
        }
        // Spruce's leaves have a colour of their own: no other kind.
        let spruce = blocks_of(&TreeParams { foliage: -1.0, ..TreePreset::Spruce.params() });
        assert_eq!(count(&spruce, "minecraft:birch_leaves"), 0);
    }

    #[test]
    fn game_trees_are_the_game_s_size() {
        // The game's: oak and birch 5 to 8 (a fancy oak to 12), spruce 7 to
        // 11, cherry and acacia 5 to 8, jungle and palm 6 to 10, willow 6
        // to 9, a dead tree 5 to 8, dark oak 7 to 10, mega spruce 15 to
        // 25; a block or two more for the leaves over the trunk.
        let mut wrong = Vec::new();
        for preset in TreePreset::ALL {
            let (lo, hi, wide) = match preset {
                TreePreset::Oak | TreePreset::Birch | TreePreset::Cherry | TreePreset::Acacia | TreePreset::Dead => (5, 9, 11),
                TreePreset::Spruce => (7, 12, 9),
                TreePreset::Palm => (6, 11, 13),
                TreePreset::Willow => (6, 10, 11),
                TreePreset::GreatOak => (7, 11, 13),
                TreePreset::GiantSequoia => (15, 26, 15),
                TreePreset::Pine => (8, 14, 13),
                TreePreset::Fir => (7, 13, 11),
                TreePreset::Poplar => (8, 13, 9),
                TreePreset::Beech => (6, 10, 13),
                TreePreset::Bush => (3, 7, 9),
            };
            for seed in 1..=24 {
                let mut p = preset.params_at(TreeScale::Game);
                p.seed = seed;
                for survival in [true, false] {
                    p.survival = survival;
                    let (h, w) = measure(&grow(&p, "t"));
                    if !(lo..=hi).contains(&h) || w > wide {
                        wrong.push(format!("{} seed {seed}: {h} tall ({lo} to {hi}), {w} wide (to {wide})", preset.name()));
                    }
                }
            }
            // Grand trees are what they were: two to five times as tall.
            let (g, _) = measure(&grow(&preset.params(), "t"));
            assert!(g as f32 >= 1.5 * hi as f32 || matches!(preset, TreePreset::Palm | TreePreset::Bush), "{}: grand {g}", preset.name());
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    #[test]
    fn a_preset_is_found_from_its_settings_at_either_scale() {
        for preset in TreePreset::ALL {
            for scale in TreeScale::ALL {
                let mut p = preset.params_at(scale);
                p.seed = 9;
                p.survival = false;
                p.wood = "birch".into();
                assert_eq!(TreePreset::of(&p), Some(preset));
                p.height += 1.0;
                assert_eq!(TreePreset::of(&p), None);
            }
        }
    }

    #[test]
    fn settings_of_before_are_grand() {
        let mut json = serde_json::to_value(TreePreset::Oak.params_at(TreeScale::Game)).unwrap();
        assert_eq!(json["scale"], "Game");
        json.as_object_mut().unwrap().remove("scale");
        let p: TreeParams = serde_json::from_value(json).unwrap();
        assert_eq!(p.scale, TreeScale::Grand);
    }

    #[test]
    fn the_same_seed_grows_the_same_tree() {
        for preset in TreePreset::ALL {
            let p = preset.params();
            let (a, b) = (grow(&p, "a"), grow(&p, "a"));
            assert_eq!(a.blocks, b.blocks, "{}", preset.name());
            assert_eq!(a.palette, b.palette);
            let mut q = p.clone();
            q.seed += 1;
            assert_ne!(grow(&q, "a").blocks, a.blocks, "{}: another seed, another tree", preset.name());
        }
    }

    #[test]
    fn every_block_holds_to_the_foot_and_leaves_stay_near_wood() {
        for preset in TreePreset::ALL {
            for seed in 0..if preset.params().height > 50.0 { 2 } else { 6 } {
                for survival in [false, true] {
                    let mut p = preset.params();
                    p.seed = seed;
                    p.survival = survival;
                    let def = grow(&p, "t");
                    let all = blocks(&def);
                    assert!(all.len() > 20, "{}: a tree", preset.name());
                    let set: HashMap<(i32, i32, i32), &str> = all.iter().map(|&((x, y, z), s)| ((x as i32, y as i32, z as i32), s)).collect();
                    // Connected by faces to the blocks on the ground.
                    let foot = def.anchor[1] as i32;
                    let mut seen: Vec<(i32, i32, i32)> = set.keys().copied().filter(|k| k.1 <= foot).collect();
                    assert!(!seen.is_empty());
                    let mut done: std::collections::HashSet<(i32, i32, i32)> = seen.iter().copied().collect();
                    while let Some((x, y, z)) = seen.pop() {
                        for s in SIDES {
                            let n = (x + s.0, y + s.1, z + s.2);
                            if set.contains_key(&n) && done.insert(n) {
                                seen.push(n);
                            }
                        }
                    }
                    assert_eq!(done.len(), set.len(), "{} seed {seed}: nothing floats", preset.name());
                    // Every leaf within reach of wood.
                    let r = reach(p.crown) as i32;
                    for (&(x, y, z), s) in &set {
                        if s.contains("_leaves") {
                            let near = (-r..=r).any(|dx: i32| (-r..=r).any(|dy: i32| (-r..=r).any(|dz: i32| dx.abs() + dy.abs() + dz.abs() <= r && set.get(&(x + dx, y + dy, z + dz)).is_some_and(|b| b.contains("_log") || b.contains("_wood") || b.contains("_fence") || b.contains("_wall")))));
                            assert!(near, "{} seed {seed}: a leaf far from wood", preset.name());
                        }
                    }
                    if survival {
                        for s in set.values() {
                            assert!(s.contains("_log") || s.contains("_wood") || s.contains("_leaves") || s.contains("_dirt") || s.starts_with("minecraft:vine") || s.starts_with("minecraft:leaf_litter") || s.starts_with("minecraft:pink_petals"), "{}: survival has only logs, leaves, vines, fallen leaves and root ground, not {s}", preset.name());
                            assert!(!s.contains("_wall") && !s.contains("_fence"));
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn large_trees_have_roots_into_the_ground_and_thin_ones_none() {
        for preset in TreePreset::ALL {
            for seed in 0..4 {
                let mut p = preset.params();
                p.seed = seed;
                let def = grow(&p, "t");
                let ay = def.anchor[1] as usize;
                let at = |y: usize| (0..def.size[0] as usize).flat_map(|x| (0..def.size[2] as usize).map(move |z| (x, z))).filter(|&(x, z)| def.palette[def.at(x, y, z) as usize].contains("_wood")).count();
                let ground = def.palette.iter().any(|s| s == "minecraft:rooted_dirt");
                if preset == TreePreset::Palm {
                    assert!(at(ay) == 0 && !ground, "a palm stays sober");
                    continue;
                }
                assert!(ay >= 1 && ground, "{}: root ground under the foot", preset.name());
                if p.trunk >= 2.0 {
                    assert!(at(ay) >= 2, "{} seed {seed}: buttresses at the foot", preset.name());
                    assert!(at(ay - 1) >= 2, "{} seed {seed}: roots going on into the ground", preset.name());
                } else {
                    assert_eq!(at(ay), 0, "{} seed {seed}: a thin trunk has no roots", preset.name());
                }
                // No log lies at the foot: no log end shows there.
                let lying = (0..def.size[0] as usize).flat_map(|x| (0..def.size[2] as usize).map(move |z| (x, z))).filter(|&(x, z)| {
                    let s = &def.palette[def.at(x, ay, z) as usize];
                    s.contains("_log[axis=x") || s.contains("_log[axis=z")
                }).count();
                assert_eq!(lying, 0, "{} seed {seed}", preset.name());
            }
        }
    }

    #[test]
    fn a_giant_grows_fast_and_whole() {
        let mut p = TreePreset::GiantSequoia.params();
        p.height = 120.0;
        let started = std::time::Instant::now();
        let def = grow(&p, "giant");
        let took = started.elapsed();
        println!("a {:?} giant in {took:?}", def.size);
        assert!(def.size[1] >= 100, "{:?}", def.size);
        assert!(took.as_secs_f32() < 3.0, "{took:?}");
        // A trunk of seven blocks or more at its foot.
        let [ax, ay, az] = def.anchor.map(|a| a as usize);
        let wide = (0..def.size[0] as usize).filter(|&x| def.palette[def.at(x, ay + 3, az) as usize].contains("_log")).count();
        assert!(wide >= 7, "{wide} blocks of trunk across");
        assert!(def.palette[def.at(ax, ay, az) as usize].contains("_log"));
    }

    #[test]
    fn variants_differ_and_stand_on_their_trunk() {
        let defs = variants(&TreePreset::Oak.params(), "Oak", 4);
        assert_eq!(defs.len(), 4);
        assert_eq!(defs[3].name, "Oak 4");
        assert!(defs.windows(2).all(|w| w[0].blocks != w[1].blocks));
        for d in &defs {
            assert_eq!(d.source, SOURCE);
            let [ax, ay, az] = d.anchor.map(|a| a as usize);
            assert!(d.palette[d.at(ax, ay, az) as usize].contains("_log"), "the anchor is the foot of the trunk");
        }
    }

    /// Whether every block holds by its faces to the blocks on the ground.
    fn whole(def: &ObjectDef) -> bool {
        let all = blocks(def);
        let set: HashSet<(i32, i32, i32)> = all.iter().map(|&((x, y, z), _)| (x as i32, y as i32, z as i32)).collect();
        let foot = def.anchor[1] as i32;
        let mut todo: Vec<(i32, i32, i32)> = set.iter().copied().filter(|k| k.1 <= foot).collect();
        let mut done: HashSet<(i32, i32, i32)> = todo.iter().copied().collect();
        while let Some((x, y, z)) = todo.pop() {
            for s in SIDES {
                let n = (x + s.0, y + s.2, z + s.1);
                if set.contains(&n) && done.insert(n) {
                    todo.push(n);
                }
            }
        }
        done.len() == set.len()
    }

    #[test]
    fn every_species_dies_falls_and_is_cut() {
        for preset in TreePreset::ALL {
            for scale in TreeScale::ALL {
                for seed in 0..3 {
                    for survival in [true, false] {
                        let mut p = preset.params_at(scale);
                        if p.height > 50.0 {
                            continue;
                        }
                        p.seed = seed;
                        p.survival = survival;
                        let alive = grow(&p, "t");
                        let (ah, _) = measure(&alive);
                        for form in [Form::Dead, Form::Fallen, Form::Stump] {
                            p.form = form;
                            p.moss = if seed == 1 { 0.6 } else { 0.0 };
                            let def = grow(&p, "t");
                            let what = format!("{} {} {} seed {seed}", form.name(), preset.name(), scale.name());
                            assert!(blocks(&def).len() >= 2, "{what}: something is left");
                            assert!(whole(&def), "{what}: nothing floats");
                            assert!(!def.palette.iter().any(|s| s.contains("_leaves") || s.contains("vine")), "{what}: bare");
                            let (h, w) = measure(&def);
                            match form {
                                Form::Dead => assert!(h <= ah, "{what}: {h} tall against {ah} alive"),
                                Form::Stump => assert!(h <= 6, "{what}: {h} tall"),
                                Form::Fallen => assert!(h < w && h <= (p.trunk * 2.5 + 7.0) as usize, "{what}: {h} tall, {w} long"),
                                Form::Alive => {}
                            }
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_stump_and_a_broken_trunk_end_in_their_stump() {
        let mut p = TreePreset::GreatOak.params_at(TreeScale::Game);
        p.form = Form::Stump;
        let set = BlockSet::vanilla(false).resolve(&p.wood, &p.leaves);
        // (The game's sets lay a stump as the trunk.)
        let none = |_: usize| None;
        assert_eq!(set.state(Role::Stump, Cell::default(), &none, false).as_deref(), Some("minecraft:dark_oak_log[axis=y]"));
        let mut sk = Skeleton { trunk: vec![([0.0, 0.0, 0.0], 1.0), ([0.0, 0.0, 9.0], 1.0)], ..Skeleton::default() };
        sk.wood.push(Segment { a: [0.0, 0.0, 0.0], b: [0.0, 0.0, 9.0], ra: 1.0, rb: 1.0, branch: 0, level: 0, along: 0.0, length: 0.0 });
        let top = wither(&mut sk, &p, 9.0, false).unwrap();
        assert!((1.0..=4.5).contains(&top), "{top}");
        assert!(sk.wood.iter().all(|s| s.b[2] <= top + 1e-4));
    }

    #[test]
    fn the_wind_bends_a_tree_to_the_east() {
        for preset in [TreePreset::Oak, TreePreset::Spruce, TreePreset::Pine, TreePreset::Birch] {
            let mut calm = 0.0;
            let mut windy = 0.0;
            for seed in 0..6 {
                let mut p = preset.params_at(TreeScale::Grand);
                p.seed = seed;
                // How far east the leaves reach past the foot, on average.
                let east = |def: &ObjectDef| {
                    let b = blocks(def);
                    let leaves: Vec<f32> = b.iter().filter(|(_, s)| s.contains("_leaves")).map(|&((x, _, _), _)| x as f32 - def.anchor[0] as f32).collect();
                    leaves.iter().sum::<f32>() / leaves.len().max(1) as f32
                };
                calm += east(&grow(&p, "t"));
                p.lean = 0.8;
                windy += east(&grow(&p, "t"));
            }
            assert!(windy > calm + 6.0 * 1.5, "{}: leaves {calm:.1} east calm, {windy:.1} in the wind (over 6 trees)", preset.name());
        }
    }

    #[test]
    fn rims_thin_the_clumps() {
        let mut p = TreePreset::Oak.params_at(TreeScale::Grand);
        let count = |p: &TreeParams| blocks(&grow(p, "t")).iter().filter(|(_, s)| s.contains("_leaves")).count();
        let full = count(&p);
        p.edge = 1.0;
        let thin = count(&p);
        assert!(thin * 10 < full * 9 && thin * 2 > full, "{full} leaves, {thin} with thin rims");
    }

    #[test]
    fn new_settings_are_left_out_of_old_files() {
        let p = TreePreset::Oak.params_at(TreeScale::Game);
        let json = serde_json::to_value(&p).unwrap();
        for k in ["form", "lean", "edge", "moss", "block_set", "engine", "foliage", "snow"] {
            assert!(json.get(k).is_none(), "{k}");
        }
        let mut q = p.clone();
        q.form = Form::Fallen;
        q.lean = 0.5;
        q.engine = Engine::Growth;
        let back: TreeParams = serde_json::from_value(serde_json::to_value(&q).unwrap()).unwrap();
        assert_eq!(back, q);
    }

    /// Every species grown towards the light, at both scales and in both of
    /// the game's sets: whole, about its height, leafy where it has
    /// leaves, its wood thinning to twigs in Detailed, the same for the
    /// same seed; and in every form.
    #[test]
    fn grown_trees_stand_whole_at_their_size() {
        for preset in TreePreset::ALL {
            for scale in TreeScale::ALL {
                for (seed, survival) in [(1, false), (2, false), (3, true)] {
                    let mut p = preset.params_at(scale);
                    (p.engine, p.seed, p.survival) = (Engine::Growth, seed, survival);
                    let t = grow(&p, "t");
                    let what = format!("{preset:?} {scale:?} seed {seed} survival {survival}");
                    assert!(whole(&t), "{what}: nothing floats");
                    let (h, _) = measure(&t);
                    assert!(h as f32 >= p.height * 0.6 && h as f32 <= p.height * 1.35 + 3.0, "{what}: {h} high for {}", p.height);
                    let all = blocks(&t);
                    let leaves = all.iter().filter(|(_, s)| s.contains("leaves")).count();
                    if p.leaf_density > 0.0 {
                        assert!(leaves >= 8, "{what}: {leaves} leaves");
                    }
                    if !survival && scale == TreeScale::Grand && preset != TreePreset::Palm {
                        assert!(all.iter().any(|(_, s)| s.contains("_fence") || s.contains("_wall")), "{what}: twigs");
                    }
                    assert_eq!(grow(&p, "t"), t, "{what}: the same again");
                    for form in [Form::Dead, Form::Fallen, Form::Stump] {
                        let dead = grow(&TreeParams { form, ..p.clone() }, "t");
                        assert!(whole(&dead), "{what} {form:?}: nothing floats");
                    }
                }
            }
        }
        let s = crate::species::find(&[], "oak@grand+growth").unwrap();
        let crate::species::Recipe::Grown(p) = s.recipe else { panic!() };
        assert_eq!(p.engine, Engine::Growth);
    }
}

#[cfg(test)]
mod held_wood {
    use super::*;

    /// The wood of `def` no chain of wood joins to its foot through its
    /// faces (a block touching another by an edge or a corner only floats).
    pub(super) fn loose(def: &ObjectDef) -> usize {
        let [w, h, l] = def.size.map(|s| s as i32);
        let wood = |s: &str| {
            let id = s.split('[').next().unwrap_or(s);
            !id.ends_with("roots") && (id.ends_with("_log") || id.ends_with("_wood") || id.ends_with("_fence") || id.ends_with("_wall") || id.ends_with("_stairs") || id.ends_with("_slab") || id.contains("pillar") || id.contains("branch"))
        };
        let is = |x: i32, y: i32, z: i32| x >= 0 && y >= 0 && z >= 0 && x < w && y < h && z < l && wood(&def.palette[def.at(x as usize, y as usize, z as usize) as usize]);
        let foot = def.anchor[1] as i32;
        let mut seen = std::collections::HashSet::new();
        let mut queue = std::collections::VecDeque::new();
        for y in 0..=foot.min(h - 1) {
            for z in 0..l {
                for x in 0..w {
                    if is(x, y, z) {
                        seen.insert((x, y, z));
                        queue.push_back((x, y, z));
                    }
                }
            }
        }
        while let Some((x, y, z)) = queue.pop_front() {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    for dx in -1i32..=1 {
                        let n = (x + dx, y + dy, z + dz);
                        if dx.abs() + dy.abs() + dz.abs() <= 1 && is(n.0, n.1, n.2) && seen.insert(n) {
                            queue.push_back(n);
                        }
                    }
                }
            }
        }
        let mut n = 0;
        for y in 0..h {
            for z in 0..l {
                for x in 0..w {
                    if is(x, y, z) && !seen.contains(&(x, y, z)) {
                        n += 1;
                    }
                }
            }
        }
        n
    }

    /// A grown pine or fir of the game's blocks stands on one column of
    /// logs: from its foot up, the logs standing over its foot block.
    #[test]
    fn a_grown_conifers_trunk_is_one_column() {
        for preset in [TreePreset::Pine, TreePreset::Fir, TreePreset::Spruce] {
            for scale in TreeScale::ALL {
                for seed in 1..=3 {
                    let p = TreeParams { engine: Engine::Growth, seed, ..preset.params_at(scale) };
                    if !matches!(p.crown, Crown::Umbrella | Crown::Cone) {
                        continue;
                    }
                    let def = grow(&p, "t");
                    let h = def.size[1] as usize;
                    let log = |x: usize, y: usize, z: usize| def.palette[def.at(x, y, z) as usize].contains("_log[axis=y");
                    let foot = def.anchor[1] as usize;
                    let (ax, az) = (def.anchor[0] as usize, def.anchor[2] as usize);
                    let mut top = foot;
                    while top + 1 < h && log(ax, top + 1, az) {
                        top += 1;
                    }
                    // (Over the foot, no standing log a block aside of the
                    // column while it rises: the column goes on.)
                    assert!(top >= foot + (h - foot) / 2, "{preset:?} {scale:?} {seed}: a column {} high of {}", top - foot, h - foot);
                }
            }
        }
    }

    /// No wood of a tree of the game's blocks floats: every log, branch,
    /// wall and fence holds to the trunk through wood, whatever the
    /// species, engine, scale and blocks.
    #[test]
    fn no_wood_floats() {
        // (A log on the ground holds; one touching it by an edge only, up
        // in the air, floats.)
        let mut blocks = vec![0u16; 27];
        blocks[0] = 1;
        blocks[1 + 9] = 1;
        assert_eq!(loose(&ObjectDef::new("t", [3, 3, 3], vec!["minecraft:air".into(), "minecraft:oak_log[axis=y]".into()], blocks)), 1);
        let mut wood = 0;
        let mut bad = Vec::new();
        for preset in TreePreset::ALL {
            for engine in Engine::ALL {
                for scale in TreeScale::ALL {
                    for survival in [true, false] {
                        for seed in 1..=3 {
                            let p = TreeParams { engine, seed, survival, ..preset.params_at(scale) };
                            let def = grow(&p, "t");
                            wood += def.blocks.iter().filter(|&&b| def.palette[b as usize].contains("_log")).count();
                            let n = loose(&def);
                            if n > 0 {
                                bad.push(format!("{preset:?} {engine:?} {scale:?} survival {survival} seed {seed}: {n}"));
                            }
                        }
                    }
                }
            }
        }
        assert!(wood > 1000, "the trees have logs");
        assert!(bad.is_empty(), "{} trees with wood floating:\n{}", bad.len(), bad.join("\n"));
    }
}
