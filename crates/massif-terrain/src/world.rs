//! Terrain graphs and the worlds of Massif: the graph a world keeps (its
//! graph of 1.2 migrated when it has none), the square of the world a graph
//! covers over a map, the map as the graph's Map nodes read it, and what a
//! graph makes as the map's writer takes it.

use crate::compile::{Compiled, Diagnostic};
use crate::engine::{Cancel, Engine, EvalError};
use crate::files::DiskEnv;
use crate::kernel::{Env, Grid, Image, MapLayer};
use crate::migrate;
use crate::model::Graph;
use crate::space::{Rect, Space};
use massif_core::graph::{self as v1, BiomeOut, BlockPalette, ColorField, Extent, Field, LayerOut, NO_WATER, Outputs};
use massif_core::world::Dimension;
use massif_core::{BlockRect, Registry, Span, TILE_SIZE, TerrainId, TileStack, TilePos, World};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

/// The blocks a map covers: its tiles (a square around the origin while it
/// is empty).
pub fn map_rect(dim: &Dimension) -> BlockRect {
    match dim.bounds() {
        Some((lo, hi)) => BlockRect::new(lo.x * TILE_SIZE, lo.z * TILE_SIZE, (hi.x + 1) * TILE_SIZE, (hi.z + 1) * TILE_SIZE),
        None => BlockRect::new(-512, -512, 512, 512),
    }
}

/// Where `graph`'s terrain lies over `world`'s dimension `dim`: stretched
/// over the map (a square as wide as its longer side, around its middle),
/// or, the graph asking for its own scale, a block of the map a block of
/// the terrain around the map's middle, on the bounds of tiles. The
/// terrain keeps its own size either way: the map only places it.
pub fn space_of(world: &World, dim: usize, graph: &Graph) -> Space {
    let rect = map_rect(&world.dims[dim]);
    let mut space = Space { seed: world.meta.seed as u64, sea_level: world.meta.sea_level as f32, ..Space::new(graph.terrain.size) };
    place(&mut space, rect.x0, rect.z0, rect.x1, rect.z1, graph.terrain.at_scale);
    space
}

/// Puts `space` over blocks `[x0, x1) × [z0, z1)`: stretched over a square
/// as wide as their longer side around their middle, or, `at_scale`, a
/// block a block around their middle on the bounds of tiles.
pub fn place(space: &mut Space, x0: i32, z0: i32, x1: i32, z1: i32, at_scale: bool) {
    let side = (x1 - x0).max(z1 - z0).max(1);
    if at_scale {
        let half = space.size as i32 / 2;
        let corner = |mid: i32| (mid - half).div_euclid(TILE_SIZE) * TILE_SIZE;
        (space.x0, space.z0, space.scale) = (corner((x0 + x1) / 2), corner((z0 + z1) / 2), 1.0);
    } else {
        (space.x0, space.z0) = (x0 - (side - (x1 - x0)) / 2, z0 - (side - (z1 - z0)) / 2);
        space.scale = side as f64 / space.size as f64;
    }
}

/// The terrain graph `world` keeps, or its graph of 1.2 migrated, with
/// what the migration said; `None` when it has neither.
pub fn graph_of(world: &World) -> Option<(Graph, Vec<Diagnostic>)> {
    if let Some(v) = &world.meta.terrain_graph {
        return Some(match serde_json::from_value::<Graph>(v.clone()) {
            Ok(mut g) => {
                g.upgrade();
                (g, Vec::new())
            }
            Err(e) => (Graph::default(), vec![Diagnostic::error("", format!("the world's terrain graph cannot be read: {e}"))]),
        });
    }
    let old = world.meta.graph.as_ref()?;
    // A classic graph is in the map's blocks: converted once at the map's
    // side, which becomes the terrain's own size (laid a block a block).
    let side = old.size.unwrap_or_else(|| classic_side(&world.dims[0]));
    let names = |id: u16| world.registry.terrain(TerrainId(id)).name.clone();
    Some(migrate::from_v1(old, &migrate::World { side, sea_level: world.meta.sea_level as f32, terrain_name: &names }))
}

/// The side a classic graph with no size of its own was made over: the
/// map's longer side (its blocks were the map's).
fn classic_side(dim: &Dimension) -> u32 {
    let r = map_rect(dim);
    r.width().max(r.depth()).max(1) as u32
}

/// The title of the frame that holds a classic graph's nodes added beside
/// a terrain graph of the world's own.
pub const CLASSIC_FRAME: &str = "From the classic graph";

/// What converting a world's classic graph did.
#[derive(Debug, Clone, PartialEq)]
pub struct Absorbed {
    /// How many nodes the classic graph had.
    pub nodes: usize,
    /// The classic nodes made again with the same shape and settings but
    /// a new noise or method, by label: their terrain is close, not the same.
    pub approximated: Vec<String>,
    /// What could not be carried over as it was, in words.
    pub notes: Vec<String>,
    /// Whether the world had a terrain graph of its own, which still drives
    /// the map: the classic nodes were added beside it, in a frame of their
    /// own and unwired ([`CLASSIC_FRAME`]).
    pub beside: bool,
}

/// Whether the terrain graph `v` does nothing yet: no node but Map Outputs
/// with nothing linked to them.
fn is_blank(v: &serde_json::Value) -> bool {
    match serde_json::from_value::<Graph>(v.clone()) {
        Ok(g) => g.nodes.values().all(|n| n.kind == "output.map" && n.inputs.is_empty()) && g.components.is_empty(),
        Err(_) => false,
    }
}

/// Whether the node made for a classic `kind` gives the same terrain as
/// before: 1.2's own code (the `legacy.*` nodes) or plain arithmetic.
fn same_as_before(kind: &v1::NodeKind) -> bool {
    use v1::NodeKind as K;
    matches!(
        kind,
        K::Constant { .. }
            | K::MapHeight
            | K::FileInput { .. }
            | K::FloatingIslands { .. }
            | K::Rocks { .. }
            | K::Tectonic { .. }
            | K::Levels { .. }
            | K::Clamp { .. }
            | K::Normalize { .. }
            | K::InvertHeight
            | K::Overhang { .. }
            | K::Erosion { .. }
            | K::Rivers { .. }
            | K::Lakes { .. }
            | K::Sea { .. }
            | K::Flow { .. }
            | K::Combine { .. }
            | K::Blend
            | K::Invert
            | K::SolidColor { .. }
            | K::MixColors
            | K::Tint { .. }
            | K::AutoColor { .. }
            | K::HeightOutput
            | K::WaterOutput
            | K::TerrainOutput { .. }
            | K::ColorOutput { .. }
            | K::LayerOutput { .. }
            | K::BiomeOutput { .. }
    )
}

/// `graph` with every node id prefixed by `prefix`, links and places
/// following.
fn prefixed(graph: Graph, prefix: &str) -> Graph {
    let name = |id: &str| format!("{prefix}{id}");
    let source = |s: &str| {
        let src = crate::model::Source::parse(s);
        match src.output {
            Some(o) => format!("{}.{o}", name(src.node)),
            None => name(src.node),
        }
    };
    let nodes = graph
        .nodes
        .into_iter()
        .map(|(id, mut n)| {
            n.inputs = n.inputs.into_iter().map(|(k, s)| (k, source(&s))).collect();
            (name(&id), n)
        })
        .collect();
    let ui = graph.ui.into_iter().map(|(id, u)| (name(&id), u)).collect();
    Graph { nodes, ui, ..graph }
}

/// Converts `world`'s classic graph (`meta.graph`, Massif's generator
/// before the Terrain Generator) into its terrain graph, node by node, and
/// drops it: the world has one generator from now on. A world whose terrain
/// graph does nothing yet takes the converted graph as it; one with a
/// terrain graph of its own keeps it to drive the map, the converted nodes
/// added beside it, unwired, in a frame titled [`CLASSIC_FRAME`], so that
/// nothing is lost. `None` when the world had no classic graph.
pub fn absorb_classic(world: &mut World) -> Option<Absorbed> {
    let old = world.meta.graph.take()?;
    let nodes = old.nodes.len();
    let approximated = old.nodes.iter().filter(|n| !same_as_before(&n.kind)).map(|n| n.kind.label().to_owned()).collect();
    // A classic graph is in the map's blocks: converted once at the map's
    // side, which becomes the terrain's own size (laid a block a block).
    let side = old.size.unwrap_or_else(|| classic_side(&world.dims[0]));
    let names = |id: u16| world.registry.terrain(TerrainId(id)).name.clone();
    let (converted, diags) = migrate::from_v1(&old, &migrate::World { side, sea_level: world.meta.sea_level as f32, terrain_name: &names });
    let notes = diags.iter().map(|d| d.message.clone()).collect();
    let own = world.meta.terrain_graph.as_ref().filter(|v| !is_blank(v)).and_then(|v| serde_json::from_value::<Graph>(v.clone()).ok());
    let beside = own.is_some();
    let graph = match own {
        None => converted,
        Some(mut g) => {
            g.upgrade();
            let mut add = prefixed(converted, "classic_");
            // Its Map Output kept, but not the one the map takes.
            for n in add.nodes.values_mut().filter(|n| n.kind == "output.map") {
                n.params.insert("active".into(), serde_json::json!(false));
            }
            // Below the graph's own nodes, framed.
            let bottom = g.ui.values().map(|u| u.pos[1]).fold(f32::MIN, f32::max);
            let (left, top) = (add.ui.values().map(|u| u.pos[0]).fold(f32::MAX, f32::min), add.ui.values().map(|u| u.pos[1]).fold(f32::MAX, f32::min));
            let (left, top) = if add.ui.is_empty() { (0.0, 0.0) } else { (left, top) };
            let down = if g.ui.is_empty() { 0.0 } else { bottom + 400.0 - top };
            let mut far = [left, top + down];
            for u in add.ui.values_mut() {
                u.pos[1] += down;
                far = [far[0].max(u.pos[0]), far[1].max(u.pos[1])];
            }
            let members: Vec<String> = add.nodes.keys().cloned().collect();
            let pad = 60.0;
            let frame = crate::model::Frame {
                title: CLASSIC_FRAME.to_owned(),
                description: "The map's classic graph, converted. The graph above drives the map; link these nodes to it, or make their Map Output the active one, to use them.".to_owned(),
                members,
                rect: [left - pad, top + down - pad, far[0] - left + 260.0 + 2.0 * pad, far[1] - (top + down) + 200.0 + 2.0 * pad],
                ..Default::default()
            };
            let mut key = "classic".to_owned();
            while g.frames.contains_key(&key) {
                key.push('_');
            }
            g.frames.insert(key, frame);
            g.nodes.extend(add.nodes);
            g.ui.extend(add.ui);
            g
        }
    };
    world.meta.terrain_graph = serde_json::to_value(&graph).ok();
    Some(Absorbed { nodes, approximated, notes, beside })
}

/// A terrain's top stratum, and the block of its top under water.
type GroundTop = (Option<massif_core::registry::Stratum>, Option<u16>);

/// A world's map as the graph reads it: its ground, water and terrains,
/// and the files beside it.
pub struct MapEnv {
    /// None: the world's terrains only, no map to read.
    dim: Option<Arc<Dimension>>,
    revision: u64,
    /// The levels the graph writes itself, which its Map nodes do not read.
    own: Vec<String>,
    terrains: HashMap<String, u16>,
    /// The terrains made of one block, by the block's id.
    blocks: HashMap<String, u16>,
    colors: Vec<[f32; 3]>,
    files: DiskEnv,
    /// The painted layers by name: covers, object layers.
    painted: HashMap<String, u32>,
    /// The graph area applied: its weights.
    area: Option<Arc<massif_core::areas::Weights>>,
    /// The map's own species of trees.
    species: Vec<massif_core::species::Species>,
    /// Each terrain's top stratum and its block under water, and the
    /// blocks' states by id: the blocks at the top of the ground.
    tops: Arc<(Vec<GroundTop>, Vec<String>)>,
    /// The world's seed, which mixes of blocks are drawn from.
    seed: u64,
    /// The blocks at the top of the ground of the tiles asked, by block id
    /// (`u32::MAX`: none).
    ground_tops: std::sync::Mutex<HashMap<TilePos, Option<Arc<Vec<u32>>>>>,
}

/// The number [`MapLayer::Painted`] gives cover `n`, and object layer `n`.
const PAINTED_COVER: u32 = 1 << 16;
const PAINTED_OBJECTS: u32 = 2 << 16;

impl MapEnv {
    /// The map of `dim` as it is at `revision` (a number that changes with
    /// it), files read from beside the world, in `folder`. Copies the
    /// dimension: an app keeping one open passes a snapshot to [`MapEnv::of`].
    pub fn new(world: &World, dim: usize, revision: u64, folder: impl Into<PathBuf>) -> Self {
        Self::of(world.dims[dim].clone(), &world.registry, revision, folder).seeded(world.meta.seed)
    }

    /// The same in a world of seed `seed` (the blocks of the terrains'
    /// mixes each column has).
    pub fn seeded(mut self, seed: i64) -> Self {
        self.seed = seed as u64;
        self
    }

    /// The map of `dim` (a snapshot: `Dimension::snapshot`), its terrains
    /// named by `registry`.
    pub fn of(dim: Dimension, registry: &Registry, revision: u64, folder: impl Into<PathBuf>) -> Self {
        Self { dim: Some(Arc::new(dim)), revision, ..Self::named(registry, folder) }
    }

    /// The world's terrains by their names and blocks, and the files beside
    /// it, for a graph that reads no map: Terrain layers and palettes still
    /// find the world's terrains.
    pub fn named(registry: &Registry, folder: impl Into<PathBuf>) -> Self {
        let count = registry.terrains.len();
        let terrains = (0..count).map(|k| (registry.terrain(TerrainId(k as u16)).name.to_ascii_lowercase(), k as u16)).collect();
        let colors = (0..count).map(|k| registry.terrain(TerrainId(k as u16)).color.map(v1::decode_srgb)).collect();
        // A terrain of one block stands for it: the one made of it alone
        // first (a terrain of the Blocks group), then one it tops.
        let mut blocks: HashMap<String, u16> = HashMap::new();
        for alone in [true, false] {
            for (k, t) in registry.terrains.iter().enumerate() {
                let Some(first) = t.strata.first() else { continue };
                if alone && (t.strata.len() != 1 || first.blocks.len() != 1) {
                    continue;
                }
                if let Some((b, _)) = first.blocks.first() {
                    blocks.entry(registry.blocks[b.index()].name().to_owned()).or_insert(k as u16);
                }
            }
        }
        let own = (1..=4).map(|k| LayerOut::level_name("", k)).collect();
        let mut painted = HashMap::new();
        for (k, c) in registry.covers.iter().enumerate().filter(|(_, c)| !c.removed) {
            painted.insert(c.name.to_ascii_lowercase(), PAINTED_COVER | (k as u32 + 1));
        }
        for (k, o) in registry.object_layers.iter().enumerate().filter(|(_, o)| !o.removed) {
            painted.insert(o.name.to_ascii_lowercase(), PAINTED_OBJECTS | (k as u32 + 1));
        }
        let tops = registry.terrains.iter().map(|t| (t.strata.first().filter(|s| !s.blocks.is_empty()).cloned(), t.submerged_top.map(|b| b.0))).collect();
        let states = registry.blocks.iter().map(|b| b.state.clone()).collect();
        Self { dim: None, revision: 0, own, terrains, blocks, colors, files: DiskEnv::new(folder), painted, area: None, species: registry.species.clone(), tops: Arc::new((tops, states)), seed: 0, ground_tops: Default::default() }
    }

    /// The map as a graph area reads it: under the area, the ground it
    /// kept from before its first Apply (see [`massif_core::areas`]), and
    /// the area's weights for the Map node's Area output.
    pub fn in_area(mut self, area: &massif_core::areas::GraphArea, weights: Arc<massif_core::areas::Weights>) -> Self {
        if let Some(dim) = self.dim.as_mut().filter(|_| !area.base.is_empty()) {
            let dim = Arc::make_mut(dim);
            let ground = dim.ground_mut();
            for (pos, blob) in area.base.iter() {
                ground.restore(*pos, blob.clone());
            }
        }
        self.area = Some(weights);
        self
    }
}

impl Env for MapEnv {
    fn map_revision(&self) -> u64 {
        self.revision
    }

    fn species(&self, key: &str) -> Option<massif_core::species::Species> {
        massif_core::species::find(&self.species, key)
    }

    fn read_map(&self, layer: MapLayer, space: &Space, lod: i8, rect: Rect, out: &mut [f32]) -> bool {
        let Some(dim) = &self.dim else { return false };
        // A block a sample or coarser, every sample on a block; finer, each
        // sample reads the block it lies in.
        let step = Space::spacing(lod) * space.scale;
        let at = |o: i32, i: i32| (o as i64 + (i as f64 * step).floor() as i64) as i32;
        let w = rect.w as usize;
        if layer == MapLayer::Area {
            for (k, o) in out.iter_mut().enumerate().take(rect.area()) {
                let (x, z) = (at(space.x0, rect.x + (k % w) as i32), at(space.z0, rect.z + (k / w) as i32));
                *o = self.area.as_ref().map_or(1.0, |a| a.get(x, z));
            }
            return true;
        }
        let mut stacks: HashMap<TilePos, Option<TileStack>> = HashMap::new();
        let mut grounds: HashMap<TilePos, Option<massif_core::level::TileRef>> = HashMap::new();
        let (mut spans, mut fluids): (Vec<Span>, Vec<(i32, i32)>) = (Vec::new(), Vec::new());
        let ground = space.sea_level;
        for (k, o) in out.iter_mut().enumerate().take(rect.area()) {
            let (x, z) = (at(space.x0, rect.x + (k % w) as i32), at(space.z0, rect.z + (k / w) as i32));
            let pos = TilePos::new(x.div_euclid(TILE_SIZE), z.div_euclid(TILE_SIZE));
            let stack = stacks.entry(pos).or_insert_with(|| TileStack::new_with(dim, pos, |_, level| v1::reads_level(level, &self.own)));
            let cell = massif_core::coords::cell_index(x.rem_euclid(TILE_SIZE) as usize, z.rem_euclid(TILE_SIZE) as usize);
            let surface = stack.as_ref().and_then(|s| v1::surface_of(s, cell, &mut spans, &mut fluids));
            *o = match (layer, surface) {
                (MapLayer::Area, _) => self.area.as_ref().map_or(1.0, |w| w.get(x, z)),
                (MapLayer::Painted(id), _) => {
                    let n = (id & 0xffff) as u16;
                    match grounds.entry(pos).or_insert_with(|| dim.ground().view(pos)) {
                        Some(t) if id & !0xffff == PAINTED_COVER => {
                            let v = t.cover.get(cell);
                            if v == n { 1.0 } else { t.stacked.strength(cell, massif_core::layer_stack::Kind::Cover, n).map_or(0.0, |s| s as f32 / 255.0) }
                        }
                        Some(t) if id & !0xffff == PAINTED_OBJECTS => {
                            let v = t.objects.get(cell);
                            if v == n || t.understory.get(cell) == n { 1.0 } else { t.stacked.strength(cell, massif_core::layer_stack::Kind::Objects, n).map_or(0.0, |s| s as f32 / 255.0) }
                        }
                        _ => 0.0,
                    }
                }
                (MapLayer::Biome, _) => grounds.entry(pos).or_insert_with(|| dim.ground().view(pos)).as_ref().map_or(0.0, |t| t.biome.get(cell) as f32),
                (MapLayer::Height, Some((h, _, _))) => h,
                (MapLayer::Water, Some((h, level, _))) => if level > h { level } else { h },
                (MapLayer::Terrain, Some((_, _, t))) => t as f32,
                (MapLayer::Height | MapLayer::Water, None) => ground,
                (MapLayer::Terrain, None) => 0.0,
            };
        }
        true
    }

    fn file_stamp(&self, path: &str) -> u64 {
        self.files.file_stamp(path)
    }

    fn image(&self, path: &str) -> Option<Arc<Image>> {
        self.files.image(path)
    }

    fn terrain_id(&self, name: &str) -> Option<u16> {
        self.terrains.get(&name.trim().to_ascii_lowercase()).copied()
    }

    fn block_terrain(&self, block: &str) -> Option<u16> {
        self.blocks.get(block).copied()
    }

    fn terrain_color(&self, id: u16) -> Option<[f32; 3]> {
        self.colors.get(id as usize).copied()
    }

    fn painted_id(&self, name: &str) -> Option<u32> {
        self.painted.get(&name.trim().to_ascii_lowercase()).copied()
    }

    fn ground_block(&self, x: i32, z: i32) -> Option<String> {
        let dim = self.dim.as_ref()?;
        let pos = TilePos::new(x.div_euclid(TILE_SIZE), z.div_euclid(TILE_SIZE));
        let (tops, states) = &*self.tops;
        // Each tile's top blocks worked out once, the first time asked.
        let tile = {
            let mut cache = self.ground_tops.lock().unwrap_or_else(|e| e.into_inner());
            cache
                .entry(pos)
                .or_insert_with(|| {
                    let stack = TileStack::new_with(dim, pos, |_, level| v1::reads_level(level, &self.own))?;
                    let (ox, oz) = pos.origin();
                    let (mut spans, mut fluids) = (Vec::new(), Vec::new());
                    let n = TILE_SIZE as usize;
                    Some(Arc::new(
                        (0..n * n)
                            .map(|cell| {
                                let (x, z) = (ox + (cell % n) as i32, oz + (cell / n) as i32);
                                stack.spans(massif_core::coords::local_index(x, z), &mut spans);
                                let Some(top) = spans.last().copied() else { return u32::MAX };
                                stack.fluids(massif_core::coords::local_index(x, z), &spans, &mut fluids);
                                let Some((stratum, wet)) = tops.get(top.terrain.index()) else { return u32::MAX };
                                match wet.filter(|_| fluids.iter().any(|f| f.0 == top.y1)) {
                                    Some(b) => b as u32,
                                    None => stratum.as_ref().map_or(u32::MAX, |s| massif_core::compose::stratum_block(s, x, top.y1 - 1, z, self.seed).0 as u32),
                                }
                            })
                            .collect::<Vec<u32>>(),
                    ))
                })
                .clone()?
        };
        states.get(tile[massif_core::coords::local_index(x, z)] as usize).cloned()
    }
}

fn field(g: &Grid) -> Field {
    Field { n: g.rect.w as usize, data: g.data[..g.rect.area()].to_vec() }
}

fn colors(g: &Grid) -> ColorField {
    let area = g.rect.area();
    ColorField::build(g.rect.w as usize, |c| [g.data[c], g.data[area + c], g.data[2 * area + c]])
}

/// The colours blocks are matched to: smoothed over a few blocks, so that
/// the fine grain of a colouring (beds, rills, tones) does not scatter
/// blocks one by one, and areas of one block form.
fn smoothed(g: &Grid) -> ColorField {
    let (w, h) = (g.rect.w as usize, g.rect.h as usize);
    let area = g.rect.area();
    // Two blocks around, at a block a sample; less at coarser levels.
    let r = (2.0 / Space::spacing(g.lod)).round().max(0.0) as usize;
    if r == 0 {
        return colors(g);
    }
    let mut planes = vec![0.0f32; 3 * area];
    let mut row = vec![0.0f32; w.max(h)];
    for q in 0..3 {
        let src = &g.data[q * area..(q + 1) * area];
        let dst = &mut planes[q * area..(q + 1) * area];
        // Rows, then columns: box means.
        for j in 0..h {
            for (i, o) in row[..w].iter_mut().enumerate() {
                let (a, b) = (i.saturating_sub(r), (i + r).min(w - 1));
                *o = src[j * w + a..=j * w + b].iter().sum::<f32>() / (b - a + 1) as f32;
            }
            dst[j * w..(j + 1) * w].copy_from_slice(&row[..w]);
        }
        for i in 0..w {
            for (j, o) in row[..h].iter_mut().enumerate() {
                let (a, b) = (j.saturating_sub(r), (j + r).min(h - 1));
                *o = (a..=b).map(|k| dst[k * w + i]).sum::<f32>() / (b - a + 1) as f32;
            }
            for (j, v) in row[..h].iter().enumerate() {
                dst[j * w + i] = *v;
            }
        }
    }
    ColorField::build(w, |c| [planes[c], planes[area + c], planes[2 * area + c]])
}

fn palette_of(c: &Compiled) -> BlockPalette {
    let choice = c.map_output().and_then(|o| c.nodes.get(o.node)).map(|n| n.params.choice("albedo_palette").to_owned());
    match choice.as_deref() {
        Some("rock") => BlockPalette::Rock,
        Some("desert") => BlockPalette::Desert,
        Some("snowy") => BlockPalette::Snowy,
        Some("every") => BlockPalette::Everything,
        _ => BlockPalette::Natural,
    }
}

/// Where the terrains Apply lays come from: the Map Output's Terrain, or,
/// when it is left empty, the Terrain output of the node that colours its
/// Albedo (a SatMap's: its palette's blocks, a Custom one's nearest to its
/// colours), with whether it is that node's.
pub fn terrain_source(c: &Compiled) -> Option<((usize, u8), bool)> {
    if let Some(t) = c.output("terrain") {
        return Some((t, false));
    }
    let (n, _) = c.output("albedo")?;
    let node = c.nodes.get(n)?;
    let port = node.spec.outputs.iter().position(|o| o.name == "terrain" && o.kind == crate::registry::PortKind::Terrain)?;
    Some(((n, port as u8), true))
}

/// What the graph makes over its whole terrain at `lod`, as the map's
/// writer of 1.2 takes it: the extent its samples cover, and the height,
/// water, terrains (one mask each, later ones over earlier ones), colours
/// with their blocks, layers of rock and climate of the active Map Output.
pub fn outputs(engine: &Engine, c: &Compiled, lod: i8, cancel: Cancel) -> Result<(Extent, Outputs), EvalError> {
    outputs_in(engine, c, lod, c.space.whole(lod), cancel)
}

/// The ground under each sample's water as Apply writes it at full
/// detail: the mean of the sample and those before it on both axes, the
/// first row and column clamped.
fn written_ground(h: &[f32], n: usize) -> Vec<f32> {
    use rayon::prelude::*;
    let mut g = vec![0.0f32; n * n];
    g.par_chunks_mut(n).enumerate().for_each(|(z, row)| {
        let (a, b) = (&h[z.saturating_sub(1) * n..][..n], &h[z * n..][..n]);
        for (x, o) in row.iter_mut().enumerate() {
            let p = x.saturating_sub(1);
            let top = a[p] + (a[x] - a[p]) * 0.5;
            let bottom = b[p] + (b[x] - b[p]) * 0.5;
            *o = top + (bottom - top) * 0.5;
        }
    });
    g
}

/// [`outputs`] over a square window of the terrain only (`window`: samples
/// at `lod`, its side `w`): what a map too large to hold whole is written
/// with, window after window, each holding only its own samples (and the
/// engine's cache, under its budget).
pub fn outputs_in(engine: &Engine, c: &Compiled, lod: i8, window: Rect, cancel: Cancel) -> Result<(Extent, Outputs), EvalError> {
    outputs_in_metered(engine, c, lod, window, cancel, None)
}

/// [`outputs_in`], saying how far it is on `meter`.
pub fn outputs_in_metered(engine: &Engine, c: &Compiled, lod: i8, window: Rect, cancel: Cancel, meter: Option<&Arc<crate::engine::Meter>>) -> Result<(Extent, Outputs), EvalError> {
    let whole = window;
    debug_assert_eq!(whole.w, whole.h, "a square window");
    let n = whole.w as usize;
    let step = Space::spacing(lod);
    // 1.2's samples lie at the middle of their cells; these at the corner.
    // The terrain stretched over the map, its cells are as much wider.
    let s = c.space.scale;
    let extent = Extent { x0: c.space.x0 as f64 + (whole.x as f64 * step - step / 2.0) * s, z0: c.space.z0 as f64 + (whole.z as f64 * step - step / 2.0) * s, size: step * n as f64 * s, n };
    // Every output the Map Output has, planned together: what they share
    // upstream is made once.
    let names: Vec<String> = ["height", "water", "terrain", "albedo", "temperature", "humidity"]
        .into_iter()
        .map(str::to_owned)
        .chain((1..=4).flat_map(|k| [format!("level.{k}.top"), format!("level.{k}.bottom"), format!("level.{k}.color")]))
        .filter(|n| c.output(n).is_some())
        .collect();
    let mut srcs: Vec<(usize, u8)> = names.iter().filter_map(|n| c.output(n)).collect();
    // No Terrain given: the palette colouring the Albedo lays its blocks.
    let palette_terrain = terrain_source(c).filter(|s| s.1).map(|s| s.0);
    let mut names = names;
    if let Some(src) = palette_terrain {
        names.push("terrain".to_owned());
        srcs.push(src);
    }
    let mut made: std::collections::HashMap<&str, Grid> = names.iter().map(String::as_str).zip(engine.regions_metered(c, &srcs, lod, whole, cancel, meter)?).collect();
    // The graph's heights where the Map Output's ground range puts them in
    // the world.
    let (y0, gain) = c.space.ground;
    if (y0, gain) != (0.0, 1.0) {
        for (name, g) in made.iter_mut() {
            if *name == "height" || *name == "water" || name.ends_with(".top") || name.ends_with(".bottom") {
                g.data.iter_mut().for_each(|v| *v = y0 + *v * gain);
            }
        }
    }
    let grid = |name: &str| -> Result<Option<Grid>, EvalError> { Ok(made.get(name).cloned()) };
    let mut out = Outputs::default();
    let heights = grid("height")?;
    if let Some(water) = grid("water")? {
        // The water as the map's own ground holds it: whatever made it (a
        // simulation coarser than the blocks, a blend of two waters under a
        // soft mask), none is written standing over a lower dry column.
        // Held against the ground the map is given under each sample's
        // water: at full detail, the block that takes sample (i, j)'s water
        // (the nearest) takes its ground between samples i − 1 and i, j − 1
        // and j (see `Extent::grid`); on a steep bank that is blocks lower
        // than the sample's own.
        let ground = heights.as_ref().map(|h| if lod == 0 && c.space.scale == 1.0 { written_ground(&h.data, n) } else { h.data.clone() });
        let mut held = water.data.clone();
        if let Some(g) = &ground {
            // Water too thin for Apply to write (0.3 of a block over the
            // ground or less) is none: running water steps down a block at
            // most over the columns left dry.
            for (w, g) in held.iter_mut().zip(g) {
                if *w <= g + 0.3 {
                    *w = g - 64.0;
                }
            }
            crate::nodes::hold_water(&mut held, g, n);
        }
        let data = held.iter().enumerate().map(|(k, &w)| if ground.as_ref().is_none_or(|g| w > g[k] + 0.01) { w } else { NO_WATER }).collect();
        out.water = Some(Arc::new(Field { n, data }));
    }
    out.heights = heights.as_ref().map(|h| Arc::new(field(h)));
    if let Some(t) = grid("terrain")? {
        let mut ids: Vec<u16> = t.data.iter().map(|v| *v as u16).collect();
        ids.sort_unstable();
        ids.dedup();
        out.terrains = ids.into_iter().map(|id| (TerrainId(id), Arc::new(Field { n, data: t.data.iter().map(|v| (*v as u16 == id) as u8 as f32).collect() }))).collect();
    }
    let palette = palette_of(c);
    if let Some(a) = grid("albedo")? {
        let cf = Arc::new(colors(&a));
        out.shown = Some(cf.clone());
        // The palette's blocks rather than the nearest to its colours.
        if palette_terrain.is_none() {
            out.colors = Some((Arc::new(smoothed(&a)), palette));
        }
    }
    for k in 1..=4u32 {
        let (top, bottom) = (grid(&format!("level.{k}.top"))?, grid(&format!("level.{k}.bottom"))?);
        if let (Some(top), Some(bottom)) = (top, bottom) {
            let color = grid(&format!("level.{k}.color"))?.map(|g| (Arc::new(smoothed(&g)), palette));
            out.layers.push(LayerOut { slot: k, name: LayerOut::level_name("Terrain graph", k), top: Arc::new(field(&top)), bottom: Arc::new(field(&bottom)), colors: color });
        }
    }
    if let (Some(h), Some(t), Some(m)) = (&out.heights, grid("temperature")?, grid("humidity")?) {
        let paint = c.map_output().and_then(|o| c.nodes.get(o.node)).is_some_and(|n| n.params.flag("paint_biomes"));
        out.biomes = Some(BiomeOut { height: h.clone(), temperature: Arc::new(field(&t)), humidity: Arc::new(field(&m)), sea: c.space.sea_level, paint });
    }
    Ok((extent, out))
}
