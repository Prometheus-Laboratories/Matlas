//! Caves, as a layer painted on the map and carved as the columns are
//! composed, the way Minecraft carves them since 1.18.
//!
//! A cave layer ([`CaveDef`]) says what its caves are: large chambers with
//! pillars standing in them (the game's "cheese" caves), long winding
//! tunnels ("spaghetti"), thin ones ("noodles") and ravines, each with its
//! density, size and the heights it keeps to, a roof of rock kept under the
//! ground's surface save where caves open to the sky, and aquifers — water
//! and lava lakes at their own levels, sealed from each other by walls of
//! rock as the game seals them. The dimension holds its layers
//! ([`CaveLayers`]); the ground's tiles hold, per column, the layer painted
//! there (see [`crate::tile::Tile::caves`]).
//!
//! Nothing is stored per block: [`TileStack`](crate::compose::TileStack)
//! asks [`tile_caves`] for the caves of a tile — runs of air, water and
//! lava per column, worked out from the layers, the mask and the ground,
//! kept in a cache while their inputs stay the same — and cuts them out of
//! the ground before the levels over it apply. Settings changed later
//! change the caves everywhere they are painted; a cube sculpted in 3D
//! keeps the caves it was sculpted from.

mod aquifer;
mod biomes;
pub mod decorate;
pub mod noise;
mod ravines;
mod seal;
mod tile;

pub use noise::noise3;
pub use biomes::{CELLS, CaveBiomes};
pub use seal::{Seals, seal_tile};
pub use tile::{Fill, Run, TileCaves, cache_bytes, tile_caves};

use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// One kind of cave of a layer: whether it is carved, how much of the rock
/// it takes, how large, and between which heights.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Feature {
    pub on: bool,
    /// 0 to 1: the share of the rock it takes, from none to the most.
    pub density: f32,
    /// 0.5 to 2: how wide and long (1: as the game carves them).
    pub size: f32,
    /// The heights it keeps to, `low..=high`.
    pub low: i32,
    pub high: i32,
}

impl Feature {
    pub const fn new(on: bool, density: f32, size: f32, low: i32, high: i32) -> Self {
        Self { on, density, size, low, high }
    }

    /// Whether it carves anything.
    pub fn carves(&self) -> bool {
        self.on && self.density > 0.0 && self.high > self.low
    }
}

/// Underground water and lava: the rock is cut into zones some tens of
/// blocks across, each dry or holding water (deep down, lava) up to a level
/// of its own; where zones of different levels meet, a wall of rock stays.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Aquifers {
    pub on: bool,
    /// The share of zones holding water or lava, 0 to 1.
    pub density: f32,
    /// How large a zone is, 0.5 to 2 (1: 48 blocks across, 24 high).
    pub size: f32,
    /// The heights zones may hold fluid between.
    pub low: i32,
    pub high: i32,
    /// The share of the zones holding fluid under `lava_under` that hold
    /// lava rather than water, 0 to 1.
    pub lava: f32,
    pub lava_under: i32,
    /// Caves under this height are full of lava, whatever their zone (the
    /// game's lava under y −54); `None`: no such floor.
    pub lava_floor: Option<i32>,
}

/// A layer of caves.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CaveDef {
    pub name: String,
    /// Its colour in the lists, and over the map while it is painted.
    pub color: [u8; 3],
    pub seed: u32,
    /// Large chambers with pillars of rock standing in them.
    pub cheese: Feature,
    /// Long winding tunnels.
    pub spaghetti: Feature,
    /// Thin tunnels, many of them.
    pub noodles: Feature,
    /// Long, deep, narrow cuts.
    pub ravines: Feature,
    /// Blocks of rock kept over the caves, under the ground's surface,
    /// save where they open to the sky.
    pub roof: u8,
    /// The share of the land where caves may open to the sky, 0 to 1.
    pub openings: f32,
    pub aquifers: Aquifers,
    /// Removed: no longer offered, and no cave where it was painted.
    #[serde(default)]
    pub removed: bool,
    /// Locked: brushes leave where it is painted as it is.
    #[serde(default, skip_serializing_if = "crate::registry::is_false")]
    pub locked: bool,
    /// Its place among the cave layers in the Layers panel.
    #[serde(default, skip_serializing_if = "crate::registry::is_zero")]
    pub order: u32,
    /// The terrain graph node that made it (its id), when a graph's Cave
    /// Layer did: a re-Apply updates it, and never touches layers painted
    /// by hand.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub graph: Option<String>,
}

impl CaveDef {
    /// Caves as the game carves them, for a dimension from `min_y` to
    /// `max_y` whose sea is at `sea`.
    pub fn vanilla(name: &str, seed: u32, min_y: i32, max_y: i32, sea: i32) -> Self {
        let deep = min_y + 8;
        let top = max_y - 1;
        Self {
            name: name.to_owned(),
            color: [196, 120, 60],
            seed,
            cheese: Feature::new(true, 0.5, 1.0, deep, (sea - 8).max(deep + 16)),
            spaghetti: Feature::new(true, 0.5, 1.0, deep, top),
            noodles: Feature::new(true, 0.5, 1.0, min_y + 4, top),
            ravines: Feature::new(true, 0.3, 1.0, deep, (sea - 4).max(deep + 16)),
            roof: 6,
            openings: 0.15,
            aquifers: Aquifers {
                on: true,
                density: 0.35,
                size: 1.0,
                low: min_y,
                high: sea - 6,
                lava: 0.35,
                lava_under: min_y + 64,
                lava_floor: Some(min_y + 10),
            },
            removed: false,
            locked: false,
            order: 0,
            graph: None,
        }
    }

    /// Whether it carves anything at all.
    pub fn carves(&self) -> bool {
        !self.removed && [&self.cheese, &self.spaghetti, &self.noodles, &self.ravines].iter().any(|f| f.carves())
    }

    /// The lowest and highest heights its caves reach.
    pub fn span(&self) -> (i32, i32) {
        let on = [&self.cheese, &self.spaghetti, &self.noodles, &self.ravines].into_iter().filter(|f| f.carves());
        on.fold((i32::MAX, i32::MIN), |(lo, hi), f| (lo.min(f.low), hi.max(f.high)))
    }
}

/// A box of blocks, `min..max` (max exclusive).
pub type CaveBox = ([i32; 3], [i32; 3]);

/// The boxes of the structures placed over tile `pos` of `dim`, or within
/// [`STRUCTURE_MARGIN`] and a block of its edges, which bring their own
/// air: no water nor lava of a cave comes within a block of them and of the
/// ragged edge they carve around them (a shell of rock stays), and no
/// decoration of caves goes in them. Sorted, so that the caves' cache key
/// changes with them and only with them.
pub fn kept_dry(dim: &crate::world::Dimension, pos: crate::coords::TilePos) -> Vec<CaveBox> {
    if dim.structures.is_empty() {
        return Vec::new();
    }
    let reach = STRUCTURE_MARGIN + 1;
    let (x0, z0) = pos.origin();
    let (x1, z1) = (x0 + crate::coords::TILE_SIZE, z0 + crate::coords::TILE_SIZE);
    let mut out: Vec<CaveBox> = Vec::new();
    for dz in -1..=1 {
        for dx in -1..=1 {
            let near = crate::coords::TilePos::new(pos.x + dx, pos.z + dz);
            out.extend(dim.structure_boxes(near).into_iter().filter(|(a, b)| b[0] + reach > x0 && a[0] - reach < x1 && b[2] + reach > z0 && a[2] - reach < z1));
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// How far around its pieces' boxes a structure carves its own air: the
/// ragged edge of the game's `beard_box` (up to 4 blocks). No cave fluid
/// comes within a block of that.
pub const STRUCTURE_MARGIN: i32 = 4;

/// Whether block `(x, y, z)` lies in one of `boxes` grown by `margin`.
pub fn in_boxes(boxes: &[CaveBox], x: i32, y: i32, z: i32, margin: i32) -> bool {
    boxes.iter().any(|(a, b)| x >= a[0] - margin && x < b[0] + margin && y >= a[1] - margin && y < b[1] + margin && z >= a[2] - margin && z < b[2] + margin)
}

/// The cave layers of a dimension, numbered from 1 (0 in a tile: none).
/// Shared: a dimension cloned for a job keeps the same.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CaveLayers(Arc<Vec<CaveDef>>);

impl CaveLayers {
    pub fn new(defs: Vec<CaveDef>) -> Self {
        Self(Arc::new(defs))
    }

    /// The layer numbered `n` in a tile's caves plane; `None` for 0, for a
    /// number past the list, and for a removed layer.
    pub fn get(&self, n: u16) -> Option<&CaveDef> {
        self.0.get((n as usize).checked_sub(1)?).filter(|d| !d.removed)
    }

    pub fn defs(&self) -> &[CaveDef] {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.iter().all(|d| d.removed)
    }

    /// The list, to change: the layers numbered as before (a removed one
    /// keeps its place).
    pub fn to_vec(&self) -> Vec<CaveDef> {
        self.0.as_ref().clone()
    }

    /// The layers as JSON, as the file keeps them.
    pub fn encode(&self) -> Vec<u8> {
        serde_json::to_vec(self.0.as_ref()).unwrap_or_default()
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        serde_json::from_slice::<Vec<CaveDef>>(bytes).map(Self::new).map_err(|e| format!("the cave layers cannot be read: {e}"))
    }

    /// The same list (not merely equal ones).
    pub fn same(&self, other: &CaveLayers) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}
