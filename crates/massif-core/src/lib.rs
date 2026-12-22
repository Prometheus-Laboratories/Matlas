//! Massif core: the world model.
//!
//! A world is a set of *dimensions*. A dimension is an ordered stack of
//! *levels* (the "multi-level surface"): every level is a sparse grid of
//! 128×128 tiles holding, per column, a top height, an optional bottom height
//! and a few categorical planes (terrain, fluid, biome).
//!
//! * the **ground** level is the classic 2.5D heightmap (bottom = world floor);
//! * a **solid** level adds a slab `[bottom, top)` — floating islands, arches,
//!   overhangs;
//! * a **carve** level removes a slab `[bottom, top)` — caves, tunnels, pits.
//!
//! Composing the levels of one column yields a short list of solid spans,
//! which is exactly a run-length encoding of that column along Y. Nothing is
//! ever stored per voxel.
//!
//! Tiles live either *hot* (decoded, editable) or *cold* (one compressed
//! blob). The cold blob is byte-for-byte what the file format stores, so
//! saving unchanged tiles is a memcpy and opening a file decodes nothing.

pub mod analysis;
pub mod areas;
pub mod animation;
pub mod annotations;
pub mod atomic;
pub mod auto;
pub mod blockset;
pub mod brush;
pub mod caves;
pub mod coast;
pub mod codec;
pub mod combined;
pub mod compose;
pub mod coords;
pub mod layer_stack;
pub mod curve;
pub mod expand;
pub mod filter;
pub mod fingerprint;
pub mod flow;
pub mod forest;
pub mod generate;
pub mod geometry;
pub mod gradient;
pub mod graph;
pub mod heightmap;
pub mod keep_away;
pub mod landcover;
pub mod history;
pub mod level;
pub mod live;
pub mod mask;
pub mod merge;
pub mod materials;
pub mod mod_profiles;
pub mod noise;
pub mod objects;
pub mod ores;
pub mod ops;
pub mod patch;
pub mod pattern;
pub mod pack_file;
pub mod paint_rules;
pub mod real;
pub mod reference;
pub mod region_map;
pub mod packs;
pub mod plane;
pub mod populate;
pub mod presence;
pub mod pockets;
pub mod registry;
pub mod river;
pub mod road;
pub mod rules;
pub mod selection;
pub mod block_families;
pub mod shapes;
pub mod soil;
pub mod species;
pub mod streams;
pub mod surface_layers;
pub mod stamps;
pub mod settlements;
pub mod structures;
pub mod thumbnail;
pub mod treegen;
pub mod treepack;
pub mod tile;
pub mod undergrowth;
pub mod vegetation;
pub mod vanilla;
pub mod versions;
pub mod voxel;
pub mod water;
pub mod world;
pub mod package;
pub mod zip;

pub use brush::{Brush, BrushMask, BrushShape, MAX_RADIUS, Profile};
pub use compose::{Span, TileStack};
pub use coords::{BlockRect, TILE_AREA, TILE_SIZE, TilePos};
pub use history::{Edit, History, Others};
pub use level::{Blob, Level, LevelId, LevelKind, TileRef};
pub use plane::Plane;
pub use registry::{BiomeId, BlockId, Registry, TerrainId};
pub use tile::{NO_FLUID, Tile};
pub use world::{Dimension, World, WorldMeta};
