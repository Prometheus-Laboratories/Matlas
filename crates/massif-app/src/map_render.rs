//! The CPU half of the map: what each column looks like from above, coloured
//! for the active display mode and assembled into texture chunks at several
//! levels of detail.
//!
//! A chunk at level of detail `lod` is 128×128 texels, one texel per `2^lod`
//! blocks, so it covers `2^lod × 2^lod` tiles. Chunks at `lod <= 2` read
//! full-resolution [`SurfaceGrid`]s; coarser chunks read [`Summary`]s of a
//! tile's columns, 16×16 of them at `lod` 3, 8×8 at 4, down to one from 7 on,
//! so that a fully zoomed-out map keeps a few hundred bytes a tile.

use egui::{Color32, ColorImage, TextureFilter, TextureHandle, TextureOptions, TextureWrapMode};
use massif_core::compose::{Span, TileStack, block_top};
use massif_core::coords::{TILE_AREA, TILE_SIZE, TilePos, cell_index, local_index};
use massif_core::level::LevelKind;
use massif_core::registry::Registry;
use massif_core::tile::NO_FLUID;
use massif_core::world::Dimension;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Texels per chunk edge.
pub const CHUNK_PX: usize = 128;
/// Coarsest level of detail: one texel per 1024 blocks.
pub const MAX_LOD: u8 = 10;
/// Levels of detail up to this one read full-resolution grids.
const GRID_LODS: u8 = 2;
/// Columns of a tile along each axis in its finest summary (`lod` 3).
const SUMMARY_SIZE: usize = 16;
/// Where a summary's first column is in its tile, along each axis: the
/// columns of a summary of size `n` are every `128 / n` blocks from there,
/// so that a summary holds those of every coarser one.
const SUMMARY_OFFSET: i64 = 4;
/// What summaries shrink to when there are too many: those of `lod` 5.
const SHRUNK_SIZE: usize = 4;

/// Column flag: the column has solid matter separated by air (overhang,
/// floating island or cave).
pub const FLAG_MULTI: u8 = 1;
/// Column flag: the topmost surface is not connected to the world floor.
pub const FLAG_FLOATING: u8 = 2;
/// The column's steps are smoothed with slabs (the Slabs tool).
pub const FLAG_SLABS: u8 = 4;
/// Column flags of a cut through the map at a height (see
/// [`MapStyle::cut`]): rock there, a cave's air (its floor's height as the
/// column's), water or lava in a cave, the open air over the land (the
/// land's height).
pub const FLAG_CUT_ROCK: u8 = 8;
pub const FLAG_CUT_CAVE: u8 = 16;
pub const FLAG_CUT_WATER: u8 = 32;
pub const FLAG_CUT_LAVA: u8 = 64;
pub const FLAG_CUT_SKY: u8 = 128;

/// What one column looks like from above.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sample {
    /// Elevation of the topmost solid surface; NaN for an empty column.
    pub height: f32,
    pub terrain: u16,
    /// Elevation of water lying on that surface, or [`NO_FLUID`].
    pub fluid: i16,
    /// Painted biome of the surface; 0 = automatic.
    pub biome: u16,
    /// Ground cover painted on the surface; 0 = none.
    pub cover: u16,
    /// The cover lying right under it, as a WorldPainter map stacks them
    /// (see [`massif_core::layer_stack`]): shown where the one on top is
    /// hidden; 0 = none.
    pub cover_under: u16,
    /// Object layer painted on the surface; 0 = none.
    pub objects: u16,
    /// Annotation of the column (on the ground level); 0 = none.
    pub annotation: u8,
    /// The annotation layers over it (the first three; 0 for none), each
    /// drawn over the others: they overlap, as WorldPainter's custom ones.
    pub notes: [u8; 3],
    /// Sub-canopy object layer painted on the surface; 0 = none.
    pub understory: u16,
    /// Tree size asked for on the surface; 0 = any.
    pub size: u8,
    /// Layer of underground pockets painted (on the ground level); 0 = none.
    pub pockets: u16,
    pub flags: u8,
    /// Bit `i` set when level `i` (`i < 8`) has the column.
    pub levels: u8,
}

impl Sample {
    pub const EMPTY: Sample = Sample {
        height: f32::NAN,
        terrain: 0,
        fluid: NO_FLUID,
        biome: 0,
        cover: 0,
        cover_under: 0,
        objects: 0,
        annotation: 0,
        notes: [0; 3],
        understory: 0,
        size: 0,
        pockets: 0,
        flags: 0,
        levels: 0,
    };

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.height.is_nan()
    }

    /// Depth of the water on the surface, 0 if dry.
    #[inline]
    pub fn water_depth(&self) -> f32 {
        if self.fluid == NO_FLUID {
            0.0
        } else {
            (self.fluid as f32 - self.height).max(0.0)
        }
    }
}

/// The annotation layers over column `cell`'s annotation (see
/// [`Sample::notes`]).
#[inline]
pub fn note_layers(g: &massif_core::Tile, cell: usize) -> [u8; 3] {
    let mut out = [0u8; 3];
    if g.stacked.has(cell) {
        let plane = g.annotations.get(cell);
        for (o, n) in out.iter_mut().zip(g.stacked.notes(cell).filter(|&n| n != plane)) {
            *o = n.min(massif_core::annotations::MAX) as u8;
        }
    }
    out
}

#[inline]
#[allow(clippy::too_many_arguments)]
fn ground_sample(top: f32, terrain: u16, fluid: i16, biome: u16, (cover, cover_under): (u16, u16), objects: u16, annotation: u16, understory: u16, size: u16, pockets: u16, slabs: u16) -> Sample {
    let fluid = if massif_core::ops::under_water(top, fluid, LAYERED_WATER.load(std::sync::atomic::Ordering::Relaxed)) {
        fluid
    } else {
        NO_FLUID
    };
    Sample {
        height: top,
        terrain,
        fluid,
        biome,
        cover,
        cover_under,
        objects,
        annotation: annotation as u8,
        notes: [0; 3],
        understory,
        size: size as u8,
        pockets,
        flags: if slabs != 0 { FLAG_SLABS } else { 0 },
        levels: 1,
    }
}

/// The map drawn is smoothed: the water stands over the layers and slabs
/// under its waterline, as Flood lays it and the export waterlogs them
/// (see [`massif_core::ops::under_water`]).
static LAYERED_WATER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Whether the map drawn is smoothed (see [`LAYERED_WATER`]); whether that
/// changed, and its columns are to be read again.
pub fn set_layered_water(on: bool) -> bool {
    LAYERED_WATER.swap(on, std::sync::atomic::Ordering::Relaxed) != on
}

/// The streams' profiles of the map drawn (see [`set_streams`]).
static STREAMS: std::sync::RwLock<Option<Arc<Vec<massif_core::streams::StreamDef>>>> = std::sync::RwLock::new(None);

/// The streams' profiles of the map drawn: the tiles near a stream are
/// drawn as the export makes them, its bed cut and its water. Whether they
/// changed.
pub fn set_streams(defs: &[massif_core::streams::StreamDef]) -> bool {
    let Ok(mut s) = STREAMS.write() else { return false };
    if s.as_deref().map(|v| v.as_slice()) == Some(defs) {
        return false;
    }
    *s = Some(Arc::new(defs.to_vec()));
    true
}

/// Tile `pos` and those around with their streams made, if one is painted
/// near it.
fn with_streams(dim: &Dimension, pos: TilePos) -> Option<Dimension> {
    let defs = STREAMS.read().ok().and_then(|s| s.clone())?;
    crate::streams_ui::excerpt(dim, pos, &defs)
}

/// Reusable buffers for composing columns.
#[derive(Default)]
pub struct ColumnSampler {
    spans: Vec<Span>,
    fluids: Vec<(i32, i32)>,
}

impl ColumnSampler {
    /// Compose one column of a tile stack.
    pub fn sample(&mut self, stack: &TileStack, cell: usize) -> Sample {
        if stack.is_ground_only() {
            let g = stack.ground();
            return Sample { notes: note_layers(g, cell), ..ground_sample(
                g.top.get(cell),
                g.terrain.get(cell),
                g.fluid.get(cell),
                g.biome.get(cell),
                (g.cover.get(cell), if g.stacked.has(cell) { g.stacked.covers_under(cell).last().copied().unwrap_or(0) } else { 0 }),
                g.objects.get(cell),
                g.annotations.get(cell),
                g.understory.get(cell),
                g.sizes.get(cell),
                g.pockets.get(cell),
                g.slabs.get(cell),
            ) };
        }
        stack.spans(cell, &mut self.spans);
        stack.fluids(cell, &self.spans, &mut self.fluids);

        let mut levels = 0u8;
        for (index, _, tile) in stack.layers() {
            if index < 8 && tile.present(cell) {
                levels |= 1 << index;
            }
        }
        let Some(top) = self.spans.last().copied() else {
            return Sample {
                levels,
                ..Sample::EMPTY
            };
        };

        let mut flags = 0;
        if self.spans.windows(2).any(|w| w[0].y1 != w[1].y0) {
            flags |= FLAG_MULTI;
        }
        let mut start = self.spans.len() - 1;
        while start > 0 && self.spans[start - 1].y1 == self.spans[start].y0 {
            start -= 1;
        }
        if self.spans[start].y0 > stack.min_y {
            flags |= FLAG_FLOATING;
        }
        if stack.ground().slabs.get(cell) != 0 {
            flags |= FLAG_SLABS;
        }

        let fluid = match self.fluids.last() {
            Some(&(f0, f1)) if f0 == top.y1 => f1.clamp(i16::MIN as i32 + 1, i16::MAX as i32) as i16,
            _ => NO_FLUID,
        };

        // The biome of the level whose surface ends up on top.
        let mut biome = 0;
        for (_, kind, tile) in stack.layers() {
            if !tile.present(cell) {
                continue;
            }
            let b = tile.biome.get(cell);
            if b == 0 {
                continue;
            }
            let on_top = match kind {
                LevelKind::Ground => true,
                LevelKind::Solid => block_top(tile.top.get(cell)) == top.y1,
                LevelKind::Carve => tile
                    .bottom
                    .as_ref()
                    .is_some_and(|bottom| block_top(bottom.get(cell)) == top.y1),
            };
            if on_top {
                biome = b;
            }
        }

        Sample {
            height: top.top,
            terrain: top.terrain.0,
            fluid,
            biome,
            cover: stack.surface_cover(cell, &top),
            cover_under: stack.surface_under(cell, &top).last().copied().unwrap_or(0),
            objects: stack.surface_objects(cell, &top),
            annotation: stack.ground().annotations.get(cell) as u8,
            notes: note_layers(stack.ground(), cell),
            understory: stack.surface_understory(cell, &top),
            size: stack.surface_size(cell, &top) as u8,
            pockets: stack.ground().pockets.get(cell),
            flags,
            levels,
        }
    }
}

/// Every column of a tile composed once, at every height: its runs of
/// matter and of water and lava. The map cut at one height and then
/// another reads them again rather than composing the tile again.
pub struct Columns {
    min_y: i32,
    /// The spans of cell `i`: `spans[start[i]..start[i + 1]]`.
    start: Vec<u32>,
    spans: Vec<Span>,
    /// The fluids of cell `i` likewise: from, to, and whether lava.
    fstart: Vec<u32>,
    fluids: Vec<(i32, i32, bool)>,
    annotations: Vec<(u8, [u8; 3])>,
    cave_biomes: massif_core::caves::CaveBiomes,
}

/// The blocks under the top of a span that show its own terrain on the
/// cut; deeper, its rock.
const CUT_SKIN: i32 = 4;

impl Columns {
    pub fn of(dim: &Dimension, pos: TilePos) -> Option<Columns> {
        let baked = with_streams(dim, pos);
        let dim = baked.as_ref().unwrap_or(dim);
        let stack = TileStack::new(dim, pos, false)?;
        let mut c = Columns { min_y: stack.min_y, start: Vec::with_capacity(TILE_AREA + 1), spans: Vec::new(), fstart: Vec::with_capacity(TILE_AREA + 1), fluids: Vec::new(), annotations: Vec::with_capacity(TILE_AREA), cave_biomes: stack.ground().cave_biomes.clone() };
        let (mut spans, mut ground, mut caves) = (Vec::new(), Vec::new(), Vec::new());
        for cell in 0..TILE_AREA {
            c.start.push(c.spans.len() as u32);
            c.fstart.push(c.fluids.len() as u32);
            stack.spans(cell, &mut spans);
            c.spans.extend_from_slice(&spans);
            stack.cave_fluids(cell, &mut caves);
            c.fluids.extend(caves.iter().map(|&(a, b, f)| (a, b, f == massif_core::voxel::Fluid::Lava)));
            stack.fluids(cell, &spans, &mut ground);
            c.fluids.extend(ground.iter().map(|&(a, b)| (a, b, false)));
            c.annotations.push((stack.ground().annotations.get(cell) as u8, note_layers(stack.ground(), cell)));
        }
        c.start.push(c.spans.len() as u32);
        c.fstart.push(c.fluids.len() as u32);
        Some(c)
    }

    /// Column `cell` cut at height `y`, as [`ColumnSampler::cut`] samples
    /// it; the rock within [`CUT_SKIN`] blocks of a span's top shows that
    /// span's terrain (the ground's soil, a block filled by hand), deeper
    /// the rock (`biome` 1 says which).
    pub fn cut(&self, cell: usize, y: i32) -> Sample {
        let spans = &self.spans[self.start[cell] as usize..self.start[cell + 1] as usize];
        let Some(last) = spans.last().copied() else { return Sample::EMPTY };
        let (annotation, notes) = self.annotations[cell];
        let sample = Sample { annotation, notes, ..Sample::EMPTY };
        if y >= last.y1 {
            return Sample { height: last.top, terrain: last.terrain.0, flags: FLAG_CUT_SKY, ..sample };
        }
        if let Some(s) = spans.iter().find(|s| s.y0 <= y && y < s.y1) {
            let skin = (s.y1 - y <= CUT_SKIN) as u16;
            return Sample { height: y as f32 + 1.0, terrain: s.terrain.0, flags: FLAG_CUT_ROCK, biome: skin, ..sample };
        }
        let floor = spans.iter().filter(|s| s.y1 <= y).map(|s| s.y1).max().unwrap_or(self.min_y);
        let (lx, lz) = ((cell % 128) as i32, (cell / 128) as i32);
        let fluids = &self.fluids[self.fstart[cell] as usize..self.fstart[cell + 1] as usize];
        let flags = match fluids.iter().find(|f| f.0 <= y && y < f.1) {
            Some(&(_, _, true)) => FLAG_CUT_LAVA,
            Some(_) => FLAG_CUT_WATER,
            None => FLAG_CUT_CAVE,
        };
        Sample { height: floor as f32, terrain: spans.iter().find(|s| s.y1 == floor).map_or(0, |s| s.terrain.0), biome: self.cave_biomes.get(lx, y, lz), flags, ..sample }
    }

    fn bytes(&self) -> usize {
        self.spans.len() * std::mem::size_of::<Span>() + self.fluids.len() * 12 + TILE_AREA * 9 + self.cave_biomes.heap_bytes()
    }
}

/// The composed surface of every column of one tile.
pub struct SurfaceGrid(pub Vec<Sample>);

impl SurfaceGrid {
    /// The tile's columns as the map shows them: from above, or cut
    /// through at height `cut` (see [`MapStyle::cut`]).
    pub fn build_at(dim: &Dimension, pos: TilePos, cut: Option<i32>) -> Option<SurfaceGrid> {
        let Some(y) = cut else { return Self::build(dim, pos) };
        Some(Self::cut(&Columns::of(dim, pos)?, y))
    }

    /// The columns cut at height `y`.
    pub fn cut(columns: &Columns, y: i32) -> SurfaceGrid {
        SurfaceGrid((0..TILE_AREA).map(|i| columns.cut(i, y)).collect())
    }

    pub fn build(dim: &Dimension, pos: TilePos) -> Option<SurfaceGrid> {
        let baked = with_streams(dim, pos);
        let dim = baked.as_ref().unwrap_or(dim);
        let stack = TileStack::from_above(dim, pos, false)?;
        let samples = if stack.is_ground_only() {
            let g = stack.ground();
            let (top, terrain) = (g.top.dense(), g.terrain.dense());
            let (fluid, biome, cover, objects) = (g.fluid.dense(), g.biome.dense(), g.cover.dense(), g.objects.dense());
            let (annotations, understory, sizes, pockets, slabs) = (g.annotations.dense(), g.understory.dense(), g.sizes.dense(), g.pockets.dense(), g.slabs.dense());
            (0..TILE_AREA)
                .map(|i| {
                    let under = if g.stacked.has(i) { g.stacked.covers_under(i).last().copied().unwrap_or(0) } else { 0 };
                    Sample { notes: note_layers(g, i), ..ground_sample(top[i], terrain[i], fluid[i], biome[i], (cover[i], under), objects[i], annotations[i], understory[i], sizes[i], pockets[i], slabs[i]) }
                })
                .collect()
        } else {
            let mut sampler = ColumnSampler::default();
            (0..TILE_AREA).map(|i| sampler.sample(&stack, i)).collect()
        };
        Some(SurfaceGrid(samples))
    }
}

/// The columns of a tile a coarse chunk reads: `size × size` of them, every
/// `128 / size` blocks from [`SUMMARY_OFFSET`] in each direction.
pub struct Summary {
    size: usize,
    samples: Box<[Sample]>,
}

/// The size of the summaries chunks at `lod` (over [`GRID_LODS`]) read: a
/// column for each of their texels, one a tile from `lod` 7 on.
fn summary_size(lod: u8) -> usize {
    (SUMMARY_SIZE >> lod.saturating_sub(3)).max(1)
}

impl Summary {
    /// [`Summary::build`], or cut through at height `cut`.
    pub fn build_at(dim: &Dimension, pos: TilePos, size: usize, cut: Option<i32>) -> Option<Summary> {
        let Some(y) = cut else { return Self::build(dim, pos, size) };
        Some(Self::cut(&Columns::of(dim, pos)?, size, y))
    }

    /// `size × size` of the columns cut at height `y`.
    pub fn cut(columns: &Columns, size: usize, y: i32) -> Summary {
        let step = 128 / size;
        let at = |i: usize| i * step + SUMMARY_OFFSET as usize;
        let samples = (0..size * size).map(|k| columns.cut(cell_index(at(k % size), at(k / size)), y)).collect();
        Summary { size, samples }
    }

    pub fn build(dim: &Dimension, pos: TilePos, size: usize) -> Option<Summary> {
        let baked = with_streams(dim, pos);
        let dim = baked.as_ref().unwrap_or(dim);
        let stack = TileStack::from_above(dim, pos, false)?;
        let mut sampler = ColumnSampler::default();
        let step = 128 / size;
        let at = |i: usize| i * step + SUMMARY_OFFSET as usize;
        let samples = (0..size * size).map(|k| sampler.sample(&stack, cell_index(at(k % size), at(k / size)))).collect();
        Some(Summary { size, samples })
    }

    /// The same summary with fewer columns: every `self.size / size`th.
    fn shrunk(&self, size: usize) -> Summary {
        let k = self.size / size;
        let samples = (0..size * size).map(|n| self.samples[(n / size * k) * self.size + n % size * k]).collect();
        Summary { size, samples }
    }

    /// The column at `(lx, lz)` in the tile, or the summary's nearest one
    /// before it.
    fn at(&self, lx: i64, lz: i64) -> Sample {
        self.samples[self.slot(lx, lz)]
    }

    /// Which of its columns stands for column `(lx, lz)` of the tile.
    pub(crate) fn slot(&self, lx: i64, lz: i64) -> usize {
        let step = 128 / self.size as i64;
        let index = |l: i64| (((l - SUMMARY_OFFSET).max(0) / step) as usize).min(self.size - 1);
        index(lz) * self.size + index(lx)
    }

    /// Its column `slot` (see [`Summary::slot`]), and how many it holds.
    pub(crate) fn sample(&self, slot: usize) -> Sample {
        self.samples[slot]
    }

    pub(crate) fn len(&self) -> usize {
        self.samples.len()
    }

    fn bytes(&self) -> usize {
        self.samples.len() * std::mem::size_of::<Sample>()
    }
}

// ------------------------------------------------------------------ style --

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum MapMode {
    #[default]
    Terrain,
    Height,
    Slope,
    Biome,
    Relief,
    /// The blocks in the colours the game will give them: their textures,
    /// grass, leaves and water tinted by their biomes (see `true_color`).
    TrueColour,
}

impl Default for MapStyle {
    fn default() -> Self {
        Self {
            mode: MapMode::Terrain,
            contours: false,
            smooth: false,
            solo: None,
            solo_biome: None,
            highlight: None,
            light: DEFAULT_LIGHT,
            lava: false,
            top: 320,
            seed: 0,
            annotations: true,
            notes: 0,
            contour: ContourStyle::default(),
            sizes: false,
            pockets: false,
            slabs: false,
            palette: 0,
            cut: None,
            objects: true,
            layered: false,
            water: true,
        }
    }
}

impl MapMode {
    /// The views that read the shape of the ground (Height, Slope,
    /// Relief): clean of what stands on it, the trees and objects of the
    /// object layers and the structures, which the Terrain, Biome and True
    /// Colour views show.
    pub fn is_analysis(self) -> bool {
        matches!(self, MapMode::Height | MapMode::Slope | MapMode::Relief)
    }

    pub const ALL: [MapMode; 6] = [
        MapMode::Terrain,
        MapMode::Height,
        MapMode::Slope,
        MapMode::Biome,
        MapMode::Relief,
        MapMode::TrueColour,
    ];

    pub fn label(self) -> &'static str {
        match self {
            MapMode::Terrain => tr!("Terrain"),
            MapMode::Height => tr!("Height"),
            MapMode::Slope => tr!("Slope"),
            MapMode::Biome => tr!("Biome"),
            MapMode::Relief => tr!("Relief"),
            MapMode::TrueColour => tr!("True Colour"),
        }
    }
}


/// Everything that changes the colour of a texel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MapStyle {
    pub mode: MapMode,
    pub contours: bool,
    /// Shading and contours follow the smooth heights of the ground rather
    /// than its whole blocks: softer, without the steps the game will have.
    pub smooth: bool,
    /// Terrain shown normally while all others are faded.
    pub solo: Option<u16>,
    /// Biome shown normally while all others are faded (a row of the Info
    /// panel's Legend hovered).
    pub solo_biome: Option<u16>,
    /// Level whose footprint is tinted.
    pub highlight: Option<u8>,
    /// Where the light of the shading comes from, in steps of 22.5°
    /// clockwise from north (14 = north-west).
    pub light: u8,
    /// The world's fluid is lava.
    pub lava: bool,
    /// The top of the world: the height colours spread up to it.
    pub top: i32,
    /// The world's seed: where the plants of covers grow.
    pub seed: i64,
    /// Annotations are drawn over the map.
    pub annotations: bool,
    /// The fingerprint of the map's annotation colours
    /// ([`massif_core::annotations::AnnotationPalette::fingerprint`]): a
    /// colour changed, the map is drawn again.
    pub notes: u64,
    /// How the contour lines are drawn.
    pub contour: ContourStyle,
    /// The tree sizes are drawn over the map.
    pub sizes: bool,
    /// The underground pockets are drawn over the map.
    pub pockets: bool,
    /// Where the steps are smoothed with slabs is drawn over the map.
    pub slabs: bool,
    /// In True Colour, the key of the colours' table (`true_color::key`):
    /// the map is drawn again when the blocks read or the packs change.
    /// 0 in the other modes.
    pub palette: u32,
    /// The map cut through at this height: its caves, their water and
    /// lava, the rock around them, as a plan.
    pub cut: Option<i32>,
    /// The objects of the layers drawn, seen from above.
    pub objects: bool,
    /// The map is smoothed: water over the layers and slabs under its
    /// waterline (see [`set_layered_water`]).
    pub layered: bool,
    /// The water and lava over the land drawn; off, the ground under them
    /// shows as if dry (the map keeps its water).
    pub water: bool,
}

/// How the contour lines are drawn: as WorldPainter's, a dark line every
/// `interval` blocks, and finer ones between.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(default)]
pub struct ContourStyle {
    /// Blocks between two lines.
    pub interval: u16,
    /// How strong the lines are, in percent.
    pub opacity: u8,
    /// White lines rather than black ones.
    pub white: bool,
    /// Smooth lines (soft at their edges, along the shape of the ground)
    /// rather than crisp ones, a texel wide on the blocks.
    pub smooth: bool,
    /// Finer, fainter lines halfway between the main ones, where there is
    /// room for them.
    pub fine: bool,
}

impl Default for ContourStyle {
    fn default() -> Self {
        Self { interval: 10, opacity: 85, white: false, smooth: false, fine: true }
    }
}

/// The intervals offered for the contour lines, in blocks.
pub const CONTOUR_INTERVALS: [u16; 4] = [5, 10, 20, 50];

/// The contour lines of one level of detail: the main lines' interval and
/// the fine ones', in blocks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Contours {
    pub major: f32,
    pub minor: Option<f32>,
}

impl ContourStyle {
    /// The lines drawn where a texel is `texel` blocks wide: the main
    /// interval, or a round multiple of it far enough apart for the lines
    /// not to run together (four texels at least); the fine lines halfway,
    /// where they are two texels apart at least.
    pub fn at(&self, texel: f32) -> Contours {
        let base = self.interval.max(1) as f32;
        let mut major = base;
        for k in [1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0, 200.0, 500.0, 1000.0] {
            major = base * k;
            if major >= texel * 4.0 {
                break;
            }
        }
        let minor = (self.fine && major / 2.0 >= texel * 2.0).then_some(major / 2.0);
        Contours { major, minor }
    }
}

/// Default light direction: from the north-west, like WorldPainter.
pub const DEFAULT_LIGHT: u8 = 14;

/// Unit vector toward the light, 45° above the horizon.
fn light_vector(step: u8) -> [f32; 3] {
    let az = (step % 16) as f32 * 22.5f32.to_radians();
    let h = std::f32::consts::FRAC_1_SQRT_2;
    [az.sin() * h, h, -az.cos() * h]
}

type Rgb = [f32; 3];

fn rgb(c: [u8; 3]) -> Rgb {
    [c[0] as f32, c[1] as f32, c[2] as f32]
}

#[inline]
fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

#[inline]
fn scale(a: Rgb, f: f32) -> Rgb {
    [a[0] * f, a[1] * f, a[2] * f]
}

#[inline]
fn to_color(c: Rgb) -> Color32 {
    let q = |x: f32| x.round().clamp(0.0, 255.0) as u8;
    Color32::from_rgb(q(c[0]), q(c[1]), q(c[2]))
}

fn ramp(stops: &[(f32, Rgb)], v: f32) -> Rgb {
    if v <= stops[0].0 {
        return stops[0].1;
    }
    for w in stops.windows(2) {
        let ((a, ca), (b, cb)) = (w[0], w[1]);
        if v <= b {
            return mix(ca, cb, (v - a) / (b - a));
        }
    }
    stops[stops.len() - 1].1
}

/// Colour of an elevation relative to sea level.
pub fn height_color(height: f32, sea: f32) -> [u8; 3] {
    height_color_to(height, sea, 320.0)
}

/// [`height_color`] for a world whose top is `top`: the colours over the
/// sea spread up to it in worlds taller than the game's own.
pub fn height_color_to(height: f32, sea: f32, top: f32) -> [u8; 3] {
    let k = ((top - sea) / (320.0 - 63.0)).max(1.0);
    let d = height - sea;
    let height = if d > 0.0 { sea + d / k } else { height };
    const STOPS: [(f32, Rgb); 10] = [
        (-90.0, [10.0, 22.0, 70.0]),
        (-40.0, [22.0, 60.0, 140.0]),
        (-8.0, [46.0, 112.0, 186.0]),
        (0.0, [92.0, 160.0, 206.0]),
        (1.0, [86.0, 146.0, 70.0]),
        (25.0, [134.0, 170.0, 82.0]),
        (60.0, [204.0, 190.0, 112.0]),
        (100.0, [164.0, 118.0, 76.0]),
        (150.0, [140.0, 132.0, 126.0]),
        (205.0, [246.0, 246.0, 250.0]),
    ];
    let c = ramp(&STOPS, height - sea);
    [c[0] as u8, c[1] as u8, c[2] as u8]
}

/// Colour of a slope given in degrees.
pub fn slope_color(degrees: f32) -> [u8; 3] {
    const STOPS: [(f32, Rgb); 5] = [
        (0.0, [70.0, 168.0, 88.0]),
        (22.0, [214.0, 206.0, 70.0]),
        (38.0, [236.0, 138.0, 44.0]),
        (52.0, [206.0, 52.0, 44.0]),
        (72.0, [86.0, 26.0, 70.0]),
    ];
    let c = ramp(&STOPS, degrees);
    [c[0] as u8, c[1] as u8, c[2] as u8]
}

/// The biome the exporter picks for a column left on automatic (mirrors
/// `massif_anvil`).
pub struct AutoBiome {
    plains: u16,
    ocean: u16,
    deep_ocean: u16,
    beach: u16,
    desert: u16,
}

impl AutoBiome {
    pub fn new(reg: &Registry) -> Self {
        let id = |s: &str| reg.biome_by_id(s).map_or(0, |b| b.0);
        Self {
            plains: id("minecraft:plains"),
            ocean: id("minecraft:ocean"),
            deep_ocean: id("minecraft:deep_ocean"),
            beach: id("minecraft:beach"),
            desert: id("minecraft:desert"),
        }
    }

    pub fn resolve(&self, reg: &Registry, s: &Sample, sea: f32) -> u16 {
        if s.biome != 0 {
            return s.biome;
        }
        let depth = s.water_depth();
        if depth > 24.0 {
            return self.deep_ocean;
        }
        if depth >= 2.0 {
            return self.ocean;
        }
        match reg.terrain(massif_core::TerrainId(s.terrain)).biome_hint {
            Some(b) if b.0 == self.desert && s.height <= sea + 4.0 => self.beach,
            Some(b) => b.0,
            None => self.plains,
        }
    }
}

/// Hillshade factor: 1 on flat ground, brighter facing the light.
#[inline]
/// The light of one block's step (`dx`, `dz`: blocks up to the
/// neighbour on the side the light comes from). A step of one block stands
/// for the slope of the hillside it is on, which the smooth shading lights
/// a little at every block: it is lit by as much as that light grows with
/// the slope (its first derivative at flat ground), so that the steps of a
/// gentle hillside add up to the light it had smooth, facing the light as
/// facing away. A hillside's light lit at 45° a step (0.45 against 1.15,
/// flat 1) made the steps of gentle slopes too faint where lit, the map
/// darker the more such steps it had: 2 % over a whole real map at its
/// closest, more on its hillsides. Steeper, a column a step of two blocks
/// or more, the ground is lit as the smooth shading lights it.
fn step_shade(dx: f32, dz: f32, l: [f32; 3]) -> f32 {
    if dx.abs() > 1.0 || dz.abs() > 1.0 {
        return hillshade(dx, dz, l);
    }
    const E: f32 = 1e-3;
    let flat = hillshade(0.0, 0.0, l);
    let gx = (hillshade(E, 0.0, l) - hillshade(-E, 0.0, l)) / (2.0 * E);
    let gz = (hillshade(0.0, E, l) - hillshade(0.0, -E, l)) / (2.0 * E);
    (flat + gx * dx + gz * dz).clamp(0.3, 1.32)
}

fn hillshade(dx: f32, dz: f32, l: [f32; 3]) -> f32 {
    let inv = 1.0 / (dx * dx + 1.0 + dz * dz).sqrt();
    let dot = (-dx * l[0] + l[1] - dz * l[2]) * inv;
    (0.3 + 0.7 * dot / l[1]).clamp(0.3, 1.32)
}

const WATER: Rgb = [48.0, 96.0, 200.0];
const HIGHLIGHT: Rgb = [249.0, 115.0, 22.0];

/// How much of a cover's colour shows on the ground it is painted on where
/// nothing grows, of what shows where something does: the ground painted
/// stays in sight, the more growing the more colour.
const BARE: f32 = 0.4;

/// Colours samples for one style.
pub struct Colorizer<'a> {
    reg: &'a Registry,
    style: MapStyle,
    sea: f32,
    terrain: Vec<Rgb>,
    biome: Vec<Rgb>,
    /// The covers (by number − 1); `None` for a removed one.
    covers: Vec<Option<massif_core::registry::CoverDef>>,
    /// Whether the top block of each terrain is soil, where plants grow.
    soil: Vec<bool>,
    /// The colour of each layer of underground pockets (by number − 1);
    /// `None` for a removed one.
    pockets: Vec<Option<[u8; 3]>>,
    auto: AutoBiome,
    light: [f32; 3],
    /// Each annotation's colour and how opaque it is drawn (0 to 1), by
    /// number; `None` for none.
    notes: Vec<Option<(Rgb, f32)>>,
    /// The game's colours, in True Colour.
    truth: Option<Arc<crate::true_color::TrueColors>>,
    /// The blocks of the terrains, column by column, in True Colour.
    mat: massif_core::compose::Materializer<'a>,
    /// The structures placed, drawn over the land where they stand on it.
    structures: &'a [Arc<massif_core::structures::Structure>],
    /// The trees of Forest nodes.
    forest: Option<&'a massif_core::forest::Forest>,
}

impl<'a> Colorizer<'a> {
    /// The same, drawing the trees of Forest nodes `forest` too.
    pub fn with_forest(self, forest: &'a massif_core::forest::Forest) -> Self {
        Self { forest: Some(forest), ..self }
    }

    /// The same, drawing the structures `structures` too.
    pub fn with_structures(self, structures: &'a [Arc<massif_core::structures::Structure>]) -> Self {
        Self { structures, ..self }
    }

    pub fn new(reg: &'a Registry, style: MapStyle, sea: f32) -> Self {
        Self {
            reg,
            style,
            sea,
            light: light_vector(style.light),
            terrain: reg.terrains.iter().map(|t| rgb(t.color)).collect(),
            biome: reg.biomes.iter().map(|b| rgb(b.color)).collect(),
            covers: reg.covers.iter().map(|c| (!c.removed && !c.hidden).then(|| c.clone())).collect(),
            pockets: reg.pockets.iter().map(|p| (!p.removed).then_some(p.color)).collect(),
            soil: reg
                .terrains
                .iter()
                .map(|t| t.strata.first().is_some_and(|s| s.blocks.iter().any(|(b, _)| massif_core::registry::is_soil(&reg.block(*b).state))))
                .collect(),
            auto: AutoBiome::new(reg),
            notes: (0..=massif_core::annotations::MAX)
                .map(|n| {
                    // A layer in a palette follows its palette's eye.
                    let alpha = reg.annotations.shown_opacity(n, style.annotations) as f32 / 100.0;
                    reg.annotations.color(n).filter(|_| alpha > 0.0).map(|c| (rgb(c), alpha))
                })
                .collect(),
            truth: (style.mode == MapMode::TrueColour).then(|| crate::true_color::current(reg)),
            mat: massif_core::compose::Materializer::new(reg, style.seed, -64),
            structures: &[],
            forest: None,
        }
    }

    /// The cover sample `c` shows: its own, or where that one is hidden, the
    /// one lying under it.
    fn shown_cover(&self, c: &Sample) -> Option<&massif_core::registry::CoverDef> {
        let shown = |n: u16| n.checked_sub(1).and_then(|k| self.covers.get(k as usize)).and_then(Option::as_ref);
        shown(c.cover).or_else(|| shown(c.cover_under))
    }

    /// The colour of the column of sample `c` in True Colour: at `at`, the
    /// very block on its top; from afar, its terrain's surface blocks by
    /// their weights.
    /// `sides`: the samples west, east, north and south, whose blocks a
    /// connected texture joins.
    fn true_ground(&self, t: &crate::true_color::TrueColors, c: &Sample, at: Option<(i32, i32)>, biome: u16, sides: [&Sample; 4]) -> Rgb {
        let y1 = block_top(c.height);
        let top_block = |s: &Sample, x: i32, z: i32| {
            let y1 = block_top(s.height);
            let span = Span { y0: y1 - 8, y1, terrain: massif_core::registry::TerrainId(s.terrain), top: y1 as f32 };
            (self.mat.block(&span, x, y1 - 1, z, s.water_depth() > 0.0), y1)
        };
        match at {
            Some((x, z)) => {
                let (block, _) = top_block(c, x, z);
                if !t.joins(block) {
                    return t.block(block, biome, y1 - 1);
                }
                // A connected texture: joined where the same block tops a
                // neighbour at the same height (the corners as their sides).
                let joined = |s: &Sample, dx: i32, dz: i32| !s.is_empty() && top_block(s, x + dx, z + dz) == (block, y1);
                let [w, e, n, so] = [joined(sides[0], -1, 0), joined(sides[1], 1, 0), joined(sides[2], 0, -1), joined(sides[3], 0, 1)];
                let around = massif_assets::connected::Around { left: w, right: e, up: n, down: so, up_left: w && n, up_right: e && n, down_left: w && so, down_right: e && so };
                t.block_at(block, biome, around, x, y1 - 1, z)
            }
            None => t.terrain(self.reg, c.terrain, biome, y1 - 1),
        }
    }

    /// The ground's colour `ground` with the cover of sample `c` over it,
    /// in the cover's colour at its opacity: at `at`, in full where
    /// something grows in that column and lighter where the ground is bare
    /// ([`BARE`]); from afar (`None`), as thick as it grows. Nothing where it
    /// does not grow: off soil, or in the air for a cover of the water.
    /// `afloat`: the covers that float on the water (lily pads), drawn over
    /// it, rather than those of the ground.
    fn with_cover(&self, ground: Rgb, c: &Sample, at: Option<(i32, i32)>, afloat: bool) -> Rgb {
        let Some(def) = self.shown_cover(c) else { return ground };
        let wet = c.water_depth() > 0.0;
        // Where it grows, as the export: in water a plant of land and water
        // only as deep as it is high (from afar, as its tallest).
        let depth = if wet { (c.water_depth().ceil() as i32).max(1) } else { 0 };
        let growth = at.and_then(|(x, z)| def.growth(x, z, self.style.seed as u64));
        let tallest = if def.plants.iter().any(|p| massif_core::registry::is_tall_plant(&p.0)) { 2 } else { def.height[1].max(1) as i32 };
        let placed = match &growth {
            Some(g) => def.grows_at(g, depth),
            None if depth > 0 => def.underwater && !def.on_water && (!def.on_land || depth <= tallest),
            None => def.on_dry_ground(),
        };
        let grows = if def.on_water { wet && !self.style.lava } else { placed && !(wet && self.style.lava) && (!def.soil_only || self.soil.get(c.terrain as usize).copied().unwrap_or(false)) };
        // What floats, and a plant of land and water rising out of it, show
        // over the water.
        let over_water = def.on_water || (def.underwater && def.on_land && wet);
        if over_water != afloat || !grows {
            return ground;
        }
        // Open water stays as it is between what floats on it.
        let bare = if over_water { 0.0 } else { BARE };
        let share = match at {
            Some((x, z)) => {
                if def.growth(x, z, self.style.seed as u64).is_some() {
                    1.0
                } else {
                    bare
                }
            }
            None => bare + (1.0 - bare) * def.density.clamp(0.0, 1.0),
        };
        // In True Colour, the plants as the game colours them in the
        // column's biome: the one growing there, or all of them by weight.
        let color = match self.truth.as_ref() {
            Some(t) if !def.plants.is_empty() => {
                let (biome, y) = (self.auto.resolve(self.reg, c, self.sea), block_top(c.height));
                let plant = |p: &str| t.state(p, biome, y).unwrap_or(rgb(def.color));
                match at.and_then(|(x, z)| def.growth(x, z, self.style.seed as u64)).and_then(|g| def.plants.get(g.plant)) {
                    Some(p) => plant(&p.0),
                    None => {
                        let total: f32 = def.plants.iter().map(|p| p.1 as f32).sum::<f32>().max(1.0);
                        def.plants.iter().fold([0.0; 3], |acc, (p, w)| {
                            let c = plant(p);
                            std::array::from_fn(|k| acc[k] + c[k] * *w as f32 / total)
                        })
                    }
                }
            }
            _ => rgb(def.color),
        };
        mix(ground, color, def.opacity.clamp(0.0, 1.0) * share)
    }

    fn terrain_rgb(&self, id: u16) -> Rgb {
        self.terrain
            .get(id as usize)
            .copied()
            .unwrap_or([118.0, 118.0, 118.0])
    }

    /// Colour of the centre sample `c` given its four neighbours, `spacing`
    /// blocks apart. `at`: the column of `c`, when a texel is one or two
    /// blocks (the plants of covers show one by one). `steps`: the lines of
    /// the one-block steps across the texel, added to its light (see
    /// [`block_step_shades`]).
    /// A texel of the map cut through at height `y`: rock in greys (stone,
    /// deepslate under 0), caves dark, lit by the relief of their floor and
    /// tinted by their cave biome, water and lava in their colours, the land
    /// over the cut faded.
    fn cut_pixel(&self, c: &Sample, y: i32, shade: f32) -> Color32 {
        let rgb = if c.flags & FLAG_CUT_ROCK != 0 {
            // Near the top of its matter, the block's own colour (the
            // ground's soil, a block filled by hand); deeper, the rock.
            let base = if c.biome == 1 { self.terrain_rgb(c.terrain) } else if y < 0 { [74.0, 74.0, 82.0] } else { [128.0, 128.0, 126.0] };
            scale(base, 0.88 + 0.12 * shade)
        } else if c.flags & FLAG_CUT_WATER != 0 {
            [52.0, 98.0, 200.0]
        } else if c.flags & FLAG_CUT_LAVA != 0 {
            [226.0, 104.0, 36.0]
        } else if c.flags & FLAG_CUT_CAVE != 0 {
            // Deeper under the cut, darker.
            let deep = ((y as f32 - c.height) / 24.0).clamp(0.0, 1.0);
            let base = mix([92.0, 84.0, 104.0], [30.0, 27.0, 36.0], deep);
            let base = match self.biome.get(c.biome as usize) {
                Some(&tint) if c.biome != 0 => mix(base, tint, 0.45),
                _ => base,
            };
            scale(base, 0.55 + 0.45 * shade)
        } else {
            // The land over the cut, faded toward the sky.
            let ground = self.terrain_rgb(c.terrain);
            mix(scale(ground, 0.6 + 0.4 * shade), [214.0, 222.0, 232.0], 0.62)
        };
        to_color(rgb)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn pixel(
        &self,
        c: &Sample,
        at: Option<(i32, i32)>,
        l: &Sample,
        r: &Sample,
        u: &Sample,
        d: &Sample,
        spacing: f32,
        exaggeration: f32,
        contour: Option<Contours>,
        trend: Option<f32>,
        steps: Option<f32>,
    ) -> Color32 {
        if c.is_empty() {
            return Color32::TRANSPARENT;
        }
        // The height of the top block, as the game will have it (and as
        // WorldPainter draws it), so that each step of a block reads; or,
        // smooth or when a texel spans more than one block (the steps would
        // only flicker in patterns), the height the ground was shaped to.
        let blocks = !self.style.smooth && spacing <= 1.0;
        let level = |v: f32| if blocks { block_top(v) as f32 } else { v };
        let h = |s: &Sample| level(if s.is_empty() { c.height } else { s.height });
        let (dx, dz) = if blocks {
            // Each column against its neighbour on the side the light comes
            // from, as the game's own maps are shaded: a step is one block
            // wide, lit on the block at its top where it faces the light, in
            // shadow on the block at its foot where it faces away, and a
            // block alone above its neighbours shows too.
            let c = h(c);
            let dx = if self.light[0] <= 0.0 { c - h(l) } else { h(r) - c };
            let dz = if self.light[2] <= 0.0 { c - h(u) } else { h(d) - c };
            (dx / spacing, dz / spacing)
        } else {
            ((h(r) - h(l)) / (2.0 * spacing), (h(d) - h(u)) / (2.0 * spacing))
        };
        let shade = if blocks { step_shade(dx, dz, self.light) } else { hillshade(dx * exaggeration, dz * exaggeration, self.light) };
        let shade = steps.map_or(shade, |line| (shade + line).clamp(0.3, 1.32));
        if let Some(y) = self.style.cut {
            return self.cut_pixel(c, y, shade);
        }

        let mut out = match self.style.mode {
            MapMode::Terrain => {
                let ground = self.terrain_rgb(c.terrain);
                // What grows on it shows over it, as thick as it grows.
                let ground = self.with_cover(ground, c, at, false);
                scale(ground, shade)
            }
            MapMode::Height => scale(rgb(height_color_to(level(c.height), self.sea, self.style.top as f32)), 0.7 + 0.3 * shade),
            MapMode::Slope => {
                // The trend of the hillside when it was measured around the
                // sample, the step to the neighbours otherwise.
                let deg = trend.unwrap_or_else(|| (dx * dx + dz * dz).sqrt().atan().to_degrees());
                rgb(slope_color(deg))
            }
            MapMode::Biome => {
                let id = self.auto.resolve(self.reg, c, self.sea);
                let base = self.biome.get(id as usize).copied().unwrap_or([128.0; 3]);
                scale(base, 0.82 + 0.18 * shade)
            }
            MapMode::Relief => {
                let g = 30.0 + 190.0 * ((shade - 0.3) / 1.02);
                [g, g, g]
            }
            MapMode::TrueColour => match &self.truth {
                Some(t) => {
                    let biome = self.auto.resolve(self.reg, c, self.sea);
                    let ground = self.true_ground(t, c, at, biome, [l, r, u, d]);
                    let ground = self.with_cover(ground, c, at, false);
                    scale(ground, shade)
                }
                None => scale(self.terrain_rgb(c.terrain), shade),
            },
        };

        let depth = c.water_depth();
        if depth > 0.0 && self.style.water && !matches!(self.style.mode, MapMode::Slope | MapMode::Biome) {
            let t = (depth / 18.0).min(1.0);
            let cover = self.shown_cover(c);
            let (frozen, lava) = cover.map_or((false, false), |d| (d.frost && !self.style.lava, d.lava));
            if let Some(tc) = &self.truth {
                // The game's water, ice and lava: water seen through, more
                // of its colour the deeper it is.
                out = if frozen {
                    scale(tc.ice(), 0.9 + 0.1 * shade)
                } else if self.style.lava || lava {
                    let crust = (1.0 - depth / 2.5).clamp(0.0, 1.0);
                    scale(tc.lava(), 1.0 - 0.35 * crust)
                } else {
                    let biome = self.auto.resolve(self.reg, c, self.sea);
                    mix(out, tc.water(biome, c.fluid as i32), 0.55 + 0.4 * t)
                };
            } else if frozen {
                // Frost: the water is ice, white-blue, the relief under
                // it lost.
                out = scale([206.0, 224.0, 246.0], 0.9 + 0.1 * shade);
            } else if self.style.lava || lava {
                // Lava hides what lies under it: bright, with a darker
                // crust along its shores.
                let crust = (1.0 - depth / 2.5).clamp(0.0, 1.0);
                out = mix([238.0, 112.0, 22.0], [150.0, 42.0, 12.0], 0.65 * crust);
            } else {
                let water = if self.style.mode == MapMode::Relief { [70.0, 110.0, 170.0] } else { WATER };
                out = mix(out, water, 0.5 + 0.42 * t);
            }
            // What floats on it (lily pads), over the water.
            if !frozen && !lava && matches!(self.style.mode, MapMode::Terrain | MapMode::TrueColour) {
                out = self.with_cover(out, c, at, true);
            }
        }

        // Underground pockets, while they are painted: hatched in their
        // colour.
        if self.style.pockets
            && let Some(color) = c.pockets.checked_sub(1).and_then(|k| self.pockets.get(k as usize)).copied().flatten()
            && at.is_none_or(|(x, z)| (x + z).rem_euclid(4) < 2)
        {
            out = mix(out, color.map(|v| v as f32), 0.55);
        }
        // The steps smoothed with slabs, while they are painted: hatched
        // the other way.
        if self.style.slabs && c.flags & FLAG_SLABS != 0 && at.is_none_or(|(x, z)| (x - z).rem_euclid(4) < 2) {
            out = mix(out, [232.0, 176.0, 64.0], 0.55);
        }
        // Tree sizes, under the annotations.
        if self.style.sizes
            && let Some(color) = self.reg.tree_size(c.size as u16).map(|t| t.color)
        {
            out = mix(out, color.map(|v| v as f32), 0.6);
        }
        // Annotations: marks of colour over everything else (those hidden
        // with all the annotations have none here).
        for n in std::iter::once(c.annotation).chain(c.notes) {
            if let Some(Some((color, alpha))) = self.notes.get(n as usize) {
                out = mix(out, *color, *alpha);
            }
        }

        if let Some(lines) = contour {
            let strength = self.contour_strength(c, l, r, u, d, lines, &level);
            if strength > 0.0 {
                let style = self.style.contour;
                // Black lines a very dark grey: as strong a line, never the
                // black of a part of the map not drawn.
                let ink = if style.white { [250.0, 250.0, 248.0] } else { [30.0, 30.0, 34.0] };
                out = mix(out, ink, strength * style.opacity.min(100) as f32 / 100.0);
            }
        }

        // Outline floating surfaces so overhangs read as such.
        let floating = |s: &Sample| !s.is_empty() && s.flags & FLAG_FLOATING != 0;
        if floating(c) && !(floating(l) && floating(r) && floating(u) && floating(d)) {
            out = scale(out, 0.55);
        }

        if let Some(t) = self.style.solo
            && c.terrain != t
        {
            out = mix(out, [196.0, 196.0, 200.0], 0.72);
        }
        if let Some(b) = self.style.solo_biome
            && self.auto.resolve(self.reg, c, self.sea) != b
        {
            out = mix(out, [196.0, 196.0, 200.0], 0.72);
        }
        if let Some(level) = self.style.highlight
            && level < 8
            && c.levels & (1 << level) != 0
        {
            out = mix(out, HIGHLIGHT, 0.42);
        }
        to_color(out)
    }
}

impl Colorizer<'_> {
    /// How much of a contour line covers sample `c` (0 to 1): a main line
    /// whole, a fine one less. Crisp, the texels where the band of heights
    /// changes to the next texel east or south, at the heights of the
    /// blocks; smooth, the texels near where the ground's shape crosses a
    /// level, softening over a texel.
    #[allow(clippy::too_many_arguments)]
    fn contour_strength(&self, c: &Sample, l: &Sample, r: &Sample, u: &Sample, d: &Sample, lines: Contours, level: &dyn Fn(f32) -> f32) -> f32 {
        const FINE: f32 = 0.5;
        if self.style.contour.smooth {
            let h = |s: &Sample| if s.is_empty() { c.height } else { s.height };
            // The step of height across a texel, and how far the sample is
            // from the nearest level, in texels.
            let (gx, gz) = ((h(r) - h(l)) / 2.0, (h(d) - h(u)) / 2.0);
            let grad = (gx * gx + gz * gz).sqrt();
            if grad < 1e-3 {
                return 0.0;
            }
            let cover = |interval: f32| {
                let f = c.height / interval;
                let off = (f - f.round()).abs() * interval / grad;
                (1.1 - off).clamp(0.0, 1.0)
            };
            let major = cover(lines.major);
            let minor = lines.minor.map_or(0.0, |m| cover(m) * FINE);
            return major.max(minor);
        }
        let crosses = |interval: f32| {
            let band = |v: f32| (level(v) / interval).floor();
            let b = band(c.height);
            (!r.is_empty() && band(r.height) != b) || (!d.is_empty() && band(d.height) != b)
        };
        if crosses(lines.major) {
            1.0
        } else if lines.minor.is_some_and(crosses) {
            FINE
        } else {
            0.0
        }
    }
}

// ----------------------------------------------------------------- chunks --

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ChunkKey {
    pub lod: u8,
    pub x: i32,
    pub z: i32,
}

impl ChunkKey {
    /// Blocks covered by the chunk along each axis.
    pub fn blocks(&self) -> i64 {
        (CHUNK_PX as i64) << self.lod
    }

    /// Block coordinates of the north-west corner.
    pub fn origin(&self) -> (i64, i64) {
        (self.x as i64 * self.blocks(), self.z as i64 * self.blocks())
    }

    /// The chunk at `lod` containing tile `t`.
    pub fn of_tile(t: TilePos, lod: u8) -> ChunkKey {
        ChunkKey {
            lod,
            x: t.x >> lod,
            z: t.z >> lod,
        }
    }

    /// The chunk one level coarser that contains this one.
    pub fn parent(&self) -> ChunkKey {
        ChunkKey {
            lod: self.lod + 1,
            x: self.x >> 1,
            z: self.z >> 1,
        }
    }

    /// Block coordinates of sample `(i, j)`, which may lie one texel outside
    /// the chunk (`-1..=128`) for the shading of the border.
    #[inline]
    fn sample_point(&self, i: isize, j: isize) -> (i32, i32) {
        let step = 1i64 << self.lod;
        let (x0, z0) = self.origin();
        // The middle of the texel, or, over GRID_LODS, the column of the
        // summaries there (the same at lod 3).
        let mid = (step / 2).min(SUMMARY_OFFSET);
        let x = x0 + i as i64 * step + mid;
        let z = z0 + j as i64 * step + mid;
        (x.clamp(i32::MIN as i64, i32::MAX as i64) as i32, z.clamp(i32::MIN as i64, i32::MAX as i64) as i32)
    }

    /// Tiles whose data the chunk reads.
    fn needed_tiles(&self, out: &mut HashSet<TilePos>) {
        let n = CHUNK_PX as isize;
        if self.lod <= 6 {
            // Every tile under the chunk plus a ring for the shading and
            // the slope.
            let r = slope_ring(self.lod) as isize;
            let (a, b) = (self.sample_point(-r, -r), self.sample_point(n + r - 1, n + r - 1));
            let (lo, hi) = (TilePos::containing(a.0, a.1), TilePos::containing(b.0, b.1));
            for z in lo.z..=hi.z {
                for x in lo.x..=hi.x {
                    out.insert(TilePos::new(x, z));
                }
            }
        } else {
            for j in -1..=n {
                for i in -1..=n {
                    let (x, z) = self.sample_point(i, j);
                    out.insert(TilePos::containing(x, z));
                }
            }
        }
    }
}

fn moving_id() -> egui::Id {
    egui::Id::unique("massif a view moves")
}

/// Say that a view of the map moves (the map view or the 3D view, this
/// frame): while one does, the views keep the work they do in the frame's
/// time short, so that it keeps up with the hand.
pub fn mark_moving(ctx: &egui::Context) {
    let now = ctx.input(|i| i.time);
    ctx.data_mut(|d| d.insert_temp(moving_id(), now));
}

/// Whether a view of the map moved in the last quarter of a second.
pub fn moved_lately(ctx: &egui::Context) -> bool {
    let now = ctx.input(|i| i.time);
    ctx.data(|d| d.get_temp::<f64>(moving_id())).is_some_and(|t| now - t < 0.25)
}

/// What one batch of [`MapCache::update`] holds at most: chunks to draw,
/// and tiles to read that are not read yet.
const BATCH_CHUNKS: usize = 6;
const BATCH_TILES_PER_THREAD: usize = 8;

/// Read access to the cached column data while chunks are built.
struct Sources<'a> {
    grids: &'a HashMap<TilePos, GridEntry>,
    summaries: &'a HashMap<TilePos, SummaryEntry>,
}

impl Sources<'_> {
    fn sample(&self, lod: u8, x: i32, z: i32) -> Sample {
        let pos = TilePos::containing(x, z);
        if lod <= GRID_LODS {
            match self.grids.get(&pos).and_then(|g| g.grid.as_ref()) {
                Some(grid) => grid.0[local_index(x, z)],
                None => Sample::EMPTY,
            }
        } else {
            match self.summaries.get(&pos).and_then(|e| e.summary.as_ref()) {
                Some(s) => s.at(x.rem_euclid(128) as i64, z.rem_euclid(128) as i64),
                None => Sample::EMPTY,
            }
        }
    }
}

/// Samples around a pixel the slope is measured over, each way, at a level
/// of detail: the same reach in blocks (`SLOPE_REACH`) whatever the zoom.
fn slope_ring(lod: u8) -> usize {
    ((massif_core::filter::SLOPE_REACH as usize) >> lod).max(1)
}

/// The levels of detail past the first whose texels are lit block by block
/// (a texel of 2 × 2 and 4 × 4 blocks; the grids hold every column up to
/// there). Further out a step's line would be an eighth of a texel or less.
const STEP_LODS: u8 = GRID_LODS;

/// The lines of the one-block steps over each texel of the chunk at `key`
/// (a level of detail of [`STEP_LODS`]), to add to its light. Each block is
/// shaded by its step to the neighbour on the side the light comes from,
/// as the closest level shades a texel a block; a texel takes the mean of
/// its blocks, and gives what sets it apart from the texels around: where
/// a step crosses it, the line of that step, √k as strong as its share of
/// the texel (k blocks a side: half as strong as close up at 4 × 4 blocks),
/// while the light of the hillside, from the texels' own heights, stays as
/// it was. A texel's one sample shaded from the texels around would smooth
/// the steps away, or alias them into patterns. `None` for a texel without
/// ground.
fn block_step_shades(key: ChunkKey, sources: &Sources, light: [f32; 3]) -> Vec<Option<f32>> {
    let k = 1usize << key.lod;
    // The texels of the chunk and a ring of them around; their blocks, and
    // a ring of blocks around for the neighbours.
    let t = CHUNK_PX + 2;
    let w = t * k + 2;
    let (x0, z0) = key.origin();
    let (x0, z0) = (x0 - k as i64 - 1, z0 - k as i64 - 1);
    // The top block of each column, NaN where there is no ground; read a
    // tile's row at a time.
    let mut tops = vec![f32::NAN; w * w];
    for j in 0..w {
        let z = (z0 + j as i64) as i32;
        let mut i = 0;
        while i < w {
            let x = (x0 + i as i64) as i32;
            let tile = TilePos::containing(x, z);
            let end = (((tile.x as i64 + 1) * TILE_SIZE as i64 - x0) as usize).min(w);
            if let Some(grid) = sources.grids.get(&tile).and_then(|g| g.grid.as_ref()) {
                for (ii, top) in tops[j * w + i..j * w + end].iter_mut().enumerate() {
                    let s = &grid.0[local_index(x + ii as i32, z)];
                    if !s.is_empty() {
                        *top = block_top(s.height) as f32;
                    }
                }
            }
            i = end;
        }
    }
    // The mean light of each texel's blocks, NaN without ground.
    let mut means = vec![f32::NAN; t * t];
    for (n, mean) in means.iter_mut().enumerate() {
        let (ti, tj) = (n % t, n / t);
        let (mut sum, mut count) = (0.0f32, 0usize);
        for bj in 0..k {
            let row = (tj * k + bj + 1) * w;
            for bi in 0..k {
                let at = row + ti * k + bi + 1;
                let c = tops[at];
                if c.is_nan() {
                    continue;
                }
                let h = |v: f32| if v.is_nan() { c } else { v };
                let dx = if light[0] <= 0.0 { c - h(tops[at - 1]) } else { h(tops[at + 1]) - c };
                let dz = if light[2] <= 0.0 { c - h(tops[at - w]) } else { h(tops[at + w]) - c };
                sum += step_shade(dx, dz, light);
                count += 1;
            }
        }
        if count > 0 {
            *mean = sum / count as f32;
        }
    }
    let boost = (k as f32).sqrt();
    let mut out = vec![None; CHUNK_PX * CHUNK_PX];
    for (n, line) in out.iter_mut().enumerate() {
        let (ti, tj) = (n % CHUNK_PX + 1, n / CHUNK_PX + 1);
        let m = means[tj * t + ti];
        if m.is_nan() {
            continue;
        }
        let (mut sum, mut count) = (0.0f32, 0usize);
        for dj in 0..3 {
            for di in 0..3 {
                let v = means[(tj + dj - 1) * t + ti + di - 1];
                if !v.is_nan() {
                    sum += v;
                    count += 1;
                }
            }
        }
        *line = Some((m - sum / count as f32) * boost);
    }
    out
}

fn build_chunk(key: ChunkKey, sources: &Sources, colorizer: &Colorizer) -> ColorImage {
    let slope = colorizer.style.mode == MapMode::Slope;
    let ring = if slope { slope_ring(key.lod) } else { 1 };
    let w = CHUNK_PX + 2 * ring;
    let mut samples = vec![Sample::EMPTY; w * w];
    for j in 0..w {
        for i in 0..w {
            let (x, z) = key.sample_point(i as isize - ring as isize, j as isize - ring as isize);
            samples[j * w + i] = sources.sample(key.lod, x, z);
        }
    }
    let spacing = (1u32 << key.lod) as f32;
    let exaggeration = 1.0 + 0.3 * key.lod as f32;
    let contour = colorizer.style.contours.then(|| colorizer.style.contour.at(spacing));
    // A texel of 2 × 2 or 4 × 4 blocks: the lines of its blocks' steps over
    // the light of the hillside (see `block_step_shades`).
    let steps = (!colorizer.style.smooth && !slope && (1..=STEP_LODS).contains(&key.lod)).then(|| block_step_shades(key, sources, colorizer.light));
    let mut pixels = Vec::with_capacity(CHUNK_PX * CHUNK_PX);
    for j in ring..ring + CHUNK_PX {
        for i in ring..ring + CHUNK_PX {
            let at = |di: isize, dj: isize| &samples[(j as isize + dj) as usize * w + (i as isize + di) as usize];
            let trend = slope.then(|| {
                let h = |dx: i32, dz: i32| {
                    let s = at(dx as isize, dz as isize);
                    (!s.is_empty()).then_some(s.height)
                };
                massif_core::filter::trend_slope(h, ring as i32, spacing)
            });
            let column = (key.lod <= 1).then(|| key.sample_point(i as isize - ring as isize, j as isize - ring as isize));
            pixels.push(colorizer.pixel(
                at(0, 0),
                column,
                at(-1, 0),
                at(1, 0),
                at(0, -1),
                at(0, 1),
                spacing,
                exaggeration,
                contour,
                trend,
                steps.as_ref().and_then(|s| s[(j - ring) * CHUNK_PX + (i - ring)]),
            ));
        }
    }
    draw_objects(key, sources, colorizer, &mut pixels);
    draw_structures(key, sources, colorizer, &mut pixels);
    ColorImage::new([CHUNK_PX, CHUNK_PX], pixels)
}

/// The objects standing on the chunk at `key`, seen from above, over its
/// pixels: when a pixel is at most four blocks across. Where they stand is
/// asked of the same grid as the export, from the columns the map knows.
fn draw_objects(key: ChunkKey, sources: &Sources, colorizer: &Colorizer, pixels: &mut [Color32]) {
    let reg = colorizer.reg;
    if key.lod > 2 || !colorizer.style.objects || colorizer.style.mode.is_analysis() || !reg.object_layers.iter().any(|l| !l.removed && !l.hidden && !l.objects.is_empty()) {
        return;
    }
    let lod = key.lod as i64;
    let (x0, z0) = key.origin();
    let placed = chunk_objects(key, sources, colorizer);
    let mut views: HashMap<u32, Vec<(u16, u16)>> = HashMap::new();
    // The texels of each object's top, its shadow a block to the south-east.
    let texels = |p: &massif_core::objects::Placement, views: &mut HashMap<u32, Vec<(u16, u16)>>, shift: i64| -> Vec<(usize, u16, u16)> {
        let def = &reg.objects[p.object as usize];
        let w = def.size[0] as usize;
        let tops = views.entry(p.object).or_insert_with(|| def.top_view());
        let mut out = Vec::new();
        for (c, &(k, y)) in tops.iter().enumerate() {
            if k == 0 {
                continue;
            }
            let (x, _, z) = p.world(def, (c % w) as i32, 0, (c / w) as i32);
            let (i, j) = ((x as i64 + shift - x0) >> lod, (z as i64 + shift - z0) >> lod);
            if (0..CHUNK_PX as i64).contains(&i) && (0..CHUNK_PX as i64).contains(&j) {
                out.push((j as usize * CHUNK_PX + i as usize, k, y));
            }
        }
        out
    };
    let mut shaded = vec![false; pixels.len()];
    for p in &placed {
        for (t, _, _) in texels(p, &mut views, 1 << lod) {
            if !shaded[t] {
                shaded[t] = true;
                let c = pixels[t];
                pixels[t] = Color32::from_rgb((c.r() as f32 * 0.72) as u8, (c.g() as f32 * 0.72) as u8, (c.b() as f32 * 0.72) as u8);
            }
        }
    }
    for p in &placed {
        let def = &reg.objects[p.object as usize];
        let h = def.size[1].max(1) as f32;
        // With the tree sizes shown, each tree takes the colour of its size.
        let tint = if colorizer.style.sizes {
            let at = sources.sample(0, p.x, p.z);
            colorizer.reg.tree_size(at.size as u16).map(|t| t.color.map(|v| v as f32))
        } else {
            None
        };
        // In True Colour, its blocks as the game colours them in the biome
        // it stands in.
        let truth = colorizer.truth.as_ref().map(|t| {
            let at = sources.sample(0, p.x, p.z);
            (t, colorizer.auto.resolve(reg, &at, colorizer.sea), if at.is_empty() { 64 } else { block_top(at.height) })
        });
        for (t, k, y) in texels(p, &mut views, 0) {
            // Higher up, lighter: a crown shows its round.
            let shade = 0.72 + 0.4 * (y as f32 + 1.0) / h;
            let base = truth.and_then(|(tc, b, y0)| def.palette.get(k as usize).and_then(|s| tc.state(s, b, y0 + y as i32))).unwrap_or_else(|| rgb(def.color(k)));
            let color = scale(base, shade);
            pixels[t] = to_color(match tint {
                Some(tint) => mix(color, tint, 0.55),
                None => color,
            });
        }
    }
}

/// The objects standing on the chunk at `key` (reaching over it), as
/// [`draw_objects`] draws them: the sub-canopy first, then by layer and
/// place.
fn chunk_objects(key: ChunkKey, sources: &Sources, colorizer: &Colorizer) -> Vec<massif_core::objects::Placement> {
    let reg = colorizer.reg;
    let (x0, z0) = key.origin();
    let span = key.blocks();
    let reach = massif_core::objects::max_reach(reg) as i64;
    let seed = colorizer.style.seed as u64;
    // The tiles each layer is painted in around the chunk (on the base
    // plane or under the canopy): its squares are looked at there only. A
    // forest of a layer spaced a few blocks apart, with large objects
    // reaching far, took a quarter of a second an image of the map going
    // through every square of every layer.
    let mut tiles_of: HashMap<u16, Vec<TilePos>> = HashMap::new();
    let (t0, t1) = (TilePos::containing((x0 - reach) as i32, (z0 - reach) as i32), TilePos::containing((x0 + span + reach) as i32, (z0 + span + reach) as i32));
    for tz in t0.z..=t1.z {
        for tx in t0.x..=t1.x {
            let pos = TilePos::new(tx, tz);
            let Some(grid) = sources.grids.get(&pos).and_then(|g| g.grid.as_ref()) else { continue };
            let mut here: Vec<u16> = Vec::new();
            for c in &grid.0 {
                for v in [c.objects, c.understory] {
                    if v != 0 && !here.contains(&v) {
                        here.push(v);
                    }
                }
            }
            for v in here {
                tiles_of.entry(v).or_default().push(pos);
            }
        }
    }
    let mut placed = Vec::new();
    for (k, layer) in reg.object_layers.iter().enumerate() {
        if layer.removed || layer.hidden || layer.objects.is_empty() {
            continue;
        }
        let n = k as u16 + 1;
        let Some(tiles) = tiles_of.get(&n) else { continue };
        let classes = layer.size_classes(reg);
        let running = layer.running_weights();
        let s = layer.spacing.max(1) as i64;
        let (i0, i1) = ((x0 - reach).div_euclid(s), (x0 + span + reach).div_euclid(s));
        let (j0, j1) = ((z0 - reach).div_euclid(s), (z0 + span + reach).div_euclid(s));
        for &tile in tiles {
            let (ox, oz) = (tile.x as i64 * 128, tile.z as i64 * 128);
            // The squares whose spot may stand in the tile, each spot
            // counted in its own tile only.
            for j in oz.div_euclid(s).max(j0)..=(oz + 127).div_euclid(s).min(j1) {
                for i in ox.div_euclid(s).max(i0)..=(ox + 127).div_euclid(s).min(i1) {
                    let Some((x, z)) = layer.spot(seed, n, i as i32, j as i32) else { continue };
                    if TilePos::containing(x, z) != tile {
                        continue;
                    }
                    if (x as i64) + reach < x0 || (x as i64) - reach >= x0 + span || (z as i64) + reach < z0 || (z as i64) - reach >= z0 + span {
                        continue;
                    }
                    let at = sources.sample(0, x, z);
                    // On the base plane, or under the canopy.
                    let under = at.understory == n;
                    if at.is_empty() || (at.objects != n && !under) {
                        continue;
                    }
                    let Some(c) = layer.candidate_with(&running, seed, n, i as i32, j as i32) else { continue };
                    let Some(def) = reg.objects.get(c.object as usize) else { continue };
                    let r = def.reach() as i64;
                    if (c.x as i64) + r < x0 || (c.x as i64) - r >= x0 + span || (c.z as i64) + r < z0 || (c.z as i64) - r >= z0 + span {
                        continue;
                    }
                    let wet = at.water_depth() > 0.0;
                    if wet != layer.underwater || (wet && colorizer.style.lava) || (layer.soil_only && !colorizer.soil.get(at.terrain as usize).copied().unwrap_or(false)) {
                        continue;
                    }
                    let object = match at.size {
                        0 => c.object,
                        size => match layer.pick(c.pick, size as u16, &classes) {
                            Some(o) if reg.objects.get(o as usize).is_some() => o,
                            _ => continue,
                        },
                    };
                    placed.push(massif_core::objects::Placement { layer: n, object, x: c.x, y: 0, z: c.z, turn: c.turn, mirror: c.mirror, under });
                }
            }
        }
    }
    // The trees of Forest nodes reaching over the chunk.
    if let Some(forest) = colorizer.forest.filter(|f| !f.is_empty()) {
        for tz in t0.z..=t1.z {
            for tx in t0.x..=t1.x {
                for t in forest.in_tile(TilePos::new(tx, tz)) {
                    let Some(def) = reg.objects.get(t.object as usize) else { continue };
                    let r = def.reach() as i64;
                    if (t.x as i64) + r < x0 || (t.x as i64) - r >= x0 + span || (t.z as i64) + r < z0 || (t.z as i64) - r >= z0 + span {
                        continue;
                    }
                    if reg.object_layer(t.layer).is_some_and(|l| l.hidden || l.removed) {
                        continue;
                    }
                    let at = sources.sample(0, t.x, t.z);
                    if at.is_empty() || at.water_depth() > 0.0 {
                        continue;
                    }
                    placed.push(massif_core::objects::Placement { layer: t.layer, object: t.object, x: t.x, y: 0, z: t.z, turn: t.turn, mirror: t.mirror, under: false });
                }
            }
        }
    }
    // The sub-canopy first: the canopy hides it from above.
    placed.sort_unstable_by_key(|p| (!p.under, p.layer, p.x, p.z));
    placed
}

/// The structures placed over the chunk at `key`, seen from above: their
/// topmost blocks where they stand over the land (a village's roofs and
/// paths; an Ancient City, under it, shows nothing), when a pixel is at
/// most four blocks across.
fn draw_structures(key: ChunkKey, sources: &Sources, colorizer: &Colorizer, pixels: &mut [Color32]) {
    if key.lod > 2 || colorizer.structures.is_empty() || colorizer.style.mode.is_analysis() {
        return;
    }
    let lod = key.lod as i64;
    let (x0, z0) = key.origin();
    let span = key.blocks();
    let area = massif_core::BlockRect::new(x0 as i32, z0 as i32, (x0 + span) as i32, (z0 + span) as i32);
    // Each pixel's highest block of a structure: its height, its colour.
    let mut tops: Vec<Option<(i32, [u8; 3])>> = vec![None; CHUNK_PX * CHUNK_PX];
    let mut any = false;
    for s in colorizer.structures {
        if s.columns().intersect(&area).is_empty() {
            continue;
        }
        for sec in &s.sections {
            let (sx, sz) = (sec.pos[0] as i64 * 16, sec.pos[2] as i64 * 16);
            if sx + 16 <= x0 || sx >= x0 + span || sz + 16 <= z0 || sz >= z0 + span {
                continue;
            }
            for &(i, k) in &sec.blocks {
                if s.is_air(k) {
                    continue;
                }
                let [x, y, z] = sec.block(i);
                let (px, pz) = ((x as i64 - x0) >> lod, (z as i64 - z0) >> lod);
                if !(0..CHUNK_PX as i64).contains(&px) || !(0..CHUNK_PX as i64).contains(&pz) {
                    continue;
                }
                let t = &mut tops[pz as usize * CHUNK_PX + px as usize];
                if t.is_none_or(|(ty, _)| y > ty) {
                    *t = Some((y, s.color(k)));
                    any = true;
                }
            }
        }
    }
    if !any {
        return;
    }
    for (t, top) in tops.iter().enumerate() {
        let Some((y, color)) = *top else { continue };
        let (x, z) = ((x0 + (((t % CHUNK_PX) as i64) << lod)) as i32, (z0 + (((t / CHUNK_PX) as i64) << lod)) as i32);
        let at = sources.sample(0, x, z);
        let land = if at.is_empty() { i32::MIN } else { block_top(at.height) };
        // Under the land (and its water): hidden. A path one block down,
        // in the land's top, shows.
        let water = if at.fluid != NO_FLUID && colorizer.style.water { at.fluid as i32 } else { i32::MIN };
        if y + 1 < land.max(water) {
            continue;
        }
        // Higher over the land, lighter: a roof shows over its walls.
        let shade = 0.82 + 0.05 * ((y - land + 1).clamp(0, 6) as f32);
        pixels[t] = to_color(scale(rgb(color), shade));
    }
}

// ------------------------------------------------------------------ cache --

struct GridEntry {
    grid: Option<Arc<SurfaceGrid>>,
    used: u64,
}

/// Bytes a tile's grid of columns takes.
pub const GRID_BYTES: usize = TILE_AREA * std::mem::size_of::<Sample>();
/// Bytes a chunk's texture takes on the graphics card.
pub const CHUNK_BYTES: usize = CHUNK_PX * CHUNK_PX * 4;

struct SummaryEntry {
    summary: Option<Arc<Summary>>,
    used: u64,
}

impl SummaryEntry {
    fn bytes(&self) -> usize {
        self.summary.as_ref().map_or(0, |s| s.bytes())
    }

    /// Whether it holds the columns of a summary of `size` (or the tile is
    /// empty).
    fn holds(&self, size: usize) -> bool {
        self.summary.as_ref().is_none_or(|s| s.size >= size)
    }
}

pub struct ChunkEntry {
    pub texture: TextureHandle,
    pub stale: bool,
    /// When it went stale: those waiting longest are redrawn first.
    stale_since: u64,
    used: u64,
}

/// Map textures and the column data they are built from.
pub struct MapCache {
    generation: u64,
    clock: u64,
    grids: HashMap<TilePos, GridEntry>,
    summaries: HashMap<TilePos, SummaryEntry>,
    /// Bytes the summaries take.
    summary_bytes: usize,
    chunks: HashMap<(MapStyle, ChunkKey), ChunkEntry>,
    /// Grids kept around ([`GRID_BYTES`] each).
    pub max_grids: usize,
    /// Bytes of summaries kept around at full size: beyond, those not used
    /// lately shrink to the size of `lod` 5.
    pub max_summary_bytes: usize,
    /// Chunk textures kept around (64 KiB each).
    pub max_chunks: usize,
    busy: bool,
    /// The height the grids and summaries were cut through at.
    cut: Option<i32>,
    /// The water over the layers drawn ([`MapStyle::layered`]).
    layered: bool,
    /// The tiles' columns at every height, while the map is cut: another
    /// height reads them rather than composing the tiles again. With when
    /// each was last used.
    columns: HashMap<TilePos, (Option<Arc<Columns>>, u64)>,
    columns_bytes: usize,
}

/// Bytes of tiles' columns kept for the cut map.
const COLUMNS_BYTES: usize = 384 << 20;

impl MapCache {
    /// The summaries of the tiles the map has read, for the map of
    /// generation `generation`: what the 3D view shows of a large map
    /// before it reads every column (see `view3d::build_glimpse`).
    pub fn summaries_of(&self, generation: u64) -> HashMap<TilePos, Arc<Summary>> {
        if self.generation != generation {
            return HashMap::new();
        }
        self.summaries.iter().filter_map(|(t, e)| Some((*t, e.summary.clone()?))).collect()
    }
}

impl Default for MapCache {
    fn default() -> Self {
        Self {
            generation: u64::MAX,
            clock: 0,
            grids: HashMap::new(),
            summaries: HashMap::new(),
            summary_bytes: 0,
            chunks: HashMap::new(),
            max_grids: 384,
            max_summary_bytes: DEFAULT_SUMMARY_BYTES,
            max_chunks: 1400,
            busy: false,
            cut: None,
            layered: false,
            columns: HashMap::new(),
            columns_bytes: 0,
        }
    }
}

/// Summaries kept at full size by default.
pub const DEFAULT_SUMMARY_BYTES: usize = 128 << 20;

pub const TEXTURE_OPTIONS: TextureOptions = TextureOptions {
    magnification: TextureFilter::Nearest,
    minification: TextureFilter::Linear,
    wrap_mode: TextureWrapMode::ClampToEdge,
    mipmap_mode: None,
};

impl MapCache {
    /// Drop everything when a different world is shown.
    pub fn sync_generation(&mut self, generation: u64) {
        if self.generation != generation {
            self.grids.clear();
            self.summaries.clear();
            self.summary_bytes = 0;
            self.chunks.clear();
            self.columns.clear();
            self.columns_bytes = 0;
            self.generation = generation;
        }
    }

    /// Forget the column data of `tiles` and mark the chunks showing them
    /// (or their shading neighbours) stale. Stale chunks keep being drawn
    /// until they are rebuilt, so edits never flash.
    pub fn invalidate(&mut self, tiles: &[TilePos]) {
        if tiles.is_empty() {
            return;
        }
        // A pass over a whole big map: everything, at once.
        if tiles.len() > 4096 {
            self.invalidate_all();
            return;
        }
        let mut affected = HashSet::new();
        for &t in tiles {
            self.grids.remove(&t);
            if let Some((c, _)) = self.columns.remove(&t) {
                self.columns_bytes -= c.map_or(0, |c| c.bytes());
            }
            if let Some(e) = self.summaries.remove(&t) {
                self.summary_bytes -= e.bytes();
            }
            for dz in -1..=1 {
                for dx in -1..=1 {
                    let n = t.offset(dx, dz);
                    for lod in 0..=MAX_LOD {
                        affected.insert(ChunkKey::of_tile(n, lod));
                    }
                }
            }
        }
        self.clock += 1;
        let clock = self.clock;
        for ((_, key), entry) in self.chunks.iter_mut() {
            if affected.contains(key) && !entry.stale {
                entry.stale = true;
                entry.stale_since = clock;
            }
        }
    }

    /// Everything is out of date (level visibility or order changed).
    pub fn invalidate_all(&mut self) {
        self.columns.clear();
        self.columns_bytes = 0;
        self.restale();
    }

    /// Every chunk drawn again from its tiles' columns read again, the
    /// columns at every height kept (the map cut at another height).
    fn restale(&mut self) {
        self.grids.clear();
        self.summaries.clear();
        self.summary_bytes = 0;
        self.clock += 1;
        let clock = self.clock;
        for entry in self.chunks.values_mut() {
            if !entry.stale {
                entry.stale = true;
                entry.stale_since = clock;
            }
        }
    }

    /// The columns not used lately go, beyond [`COLUMNS_BYTES`].
    fn trim_columns(&mut self) {
        if self.columns_bytes <= COLUMNS_BYTES {
            return;
        }
        let mut by_age: Vec<(u64, TilePos)> = self.columns.iter().map(|(t, e)| (e.1, *t)).collect();
        by_age.sort_unstable();
        for (_, t) in by_age {
            if self.columns_bytes <= COLUMNS_BYTES * 3 / 4 {
                break;
            }
            if let Some((c, _)) = self.columns.remove(&t) {
                self.columns_bytes -= c.map_or(0, |c| c.bytes());
            }
        }
    }

    /// The texture of a chunk, if one was ever built (possibly stale).
    pub fn texture(&mut self, style: MapStyle, key: ChunkKey) -> Option<&TextureHandle> {
        self.clock += 1;
        let clock = self.clock;
        self.chunks.get_mut(&(style, key)).map(|e| {
            e.used = clock;
            &e.texture
        })
    }

    pub fn is_ready(&self, style: MapStyle, key: ChunkKey) -> bool {
        self.chunks.get(&(style, key)).is_some_and(|e| !e.stale)
    }

    /// Build or refresh the `wanted` chunks (most important first) for about
    /// `budget`. Returns whether work remains.
    #[allow(clippy::too_many_arguments)]
    pub fn update(
        &mut self,
        ctx: &egui::Context,
        dim: &Dimension,
        reg: &Registry,
        sea: f32,
        style: MapStyle,
        wanted: &[ChunkKey],
        budget: Duration,
    ) -> bool {
        profiling::scope!("map tiles");
        // The tiles a profile changed touches are made dirty by the Streams
        // settings.
        set_streams(&reg.streams);
        // Smoothed or not: the water over the layers shown or not.
        set_layered_water(style.layered);
        if style.layered != self.layered {
            self.layered = style.layered;
            self.columns.clear();
            self.columns_bytes = 0;
            self.restale();
        }
        // Cut through at another height: every column read again.
        if style.cut != self.cut {
            self.cut = style.cut;
            if style.cut.is_none() {
                self.columns.clear();
                self.columns_bytes = 0;
            }
            self.restale();
        }
        // What was used before this update may shrink.
        let first = self.clock + 1;
        self.busy = self.build(ctx, dim, reg, sea, style, wanted, budget);
        self.trim_summaries(first);
        self.busy
    }

    #[allow(clippy::too_many_arguments)]
    fn build(
        &mut self,
        ctx: &egui::Context,
        dim: &Dimension,
        reg: &Registry,
        sea: f32,
        style: MapStyle,
        wanted: &[ChunkKey],
        budget: Duration,
    ) -> bool {
        let started = Instant::now();
        let mut todo: Vec<ChunkKey> = wanted
            .iter()
            .copied()
            .filter(|k| !self.is_ready(style, *k))
            .collect();
        // Those never drawn first, in the order wanted, then the stale ones,
        // those waiting longest first: a brush held over the map marks the
        // same chunks stale every frame, and in the order wanted alone those
        // a frame has no time for would never be redrawn while it is held.
        todo.sort_by_key(|k| self.chunks.get(&(style, *k)).map_or(0, |e| e.stale_since));
        if todo.is_empty() {
            return false;
        }
        let colorizer = Colorizer::new(reg, style, sea).with_structures(&dim.structures).with_forest(&dim.forest);
        let ground = dim.ground();
        let mut cursor = 0;
        // The chunk whose tiles are being read: the tiles it needs, and those
        // still to read.
        let mut current: Option<(usize, Vec<TilePos>, Vec<TilePos>)> = None;
        let capacity = BATCH_TILES_PER_THREAD * rayon::current_num_threads().max(1);
        let mut first = true;
        while cursor < todo.len() {
            // One batch at least, however slow the frame: what is drawn
            // keeps up, a little at a time.
            if !first && started.elapsed() > budget {
                return true;
            }
            first = false;
            // A batch: the tiles still to read for the next chunks, about a
            // third of a millisecond of reading for each thread, and the
            // chunks whose tiles are then all read, at most BATCH_CHUNKS, so
            // that the frame keeps to its budget. A chunk that needs more
            // tiles than a batch holds has them read over several batches
            // (worked out once), and is drawn once they all are.
            self.clock += 1;
            let clock = self.clock;
            // The tiles to read, with the size of the summaries wanted.
            let (mut fine_reads, mut coarse_reads): (HashMap<TilePos, usize>, HashMap<TilePos, usize>) = (HashMap::new(), HashMap::new());
            let mut batch = Vec::new();
            let mut room = capacity;
            while cursor < todo.len() && batch.len() < BATCH_CHUNKS && room > 0 {
                let key = todo[cursor];
                let fine = key.lod <= GRID_LODS;
                let size = if fine { 0 } else { summary_size(key.lod) };
                let (needed, fresh) = match &mut current {
                    Some((at, needed, fresh)) if *at == cursor => (needed, fresh),
                    _ => {
                        let mut needed = HashSet::new();
                        key.needed_tiles(&mut needed);
                        let needed: Vec<TilePos> = needed.into_iter().filter(|t| ground.contains(*t)).collect();
                        let fresh = needed
                            .iter()
                            .copied()
                            .filter(|t| if fine { !self.grids.contains_key(t) } else { !self.summaries.get(t).is_some_and(|e| e.holds(size)) })
                            .collect();
                        let (_, needed, fresh) = current.insert((cursor, needed, fresh));
                        (needed, fresh)
                    }
                };
                // The tiles it needs that are read already count as used
                // now: while its other tiles are read, over several batches,
                // trimming the grids after each must not drop them, or the
                // chunk would be drawn with holes (black, the map's shadow
                // under them) and kept so.
                for t in needed.iter() {
                    if fine {
                        if let Some(e) = self.grids.get_mut(t) {
                            e.used = clock;
                        }
                    } else if let Some(e) = self.summaries.get_mut(t) {
                        e.used = clock;
                    }
                }
                let reads = if fine { &mut fine_reads } else { &mut coarse_reads };
                // And should one be missing all the same, it is read again.
                if fresh.is_empty() {
                    fresh.extend(needed.iter().copied().filter(|t| {
                        let cached = if fine { self.grids.contains_key(t) } else { self.summaries.get(t).is_some_and(|e| e.holds(size)) };
                        !cached && reads.get(t).is_none_or(|&s| s < size)
                    }));
                }
                fresh.retain(|t| reads.get(t).is_none_or(|&s| s < size));
                // A grid takes about twice the time of a summary.
                let cost = if fine { 2 } else { 1 };
                let take = fresh.len().min(room / cost);
                reads.extend(fresh.drain(fresh.len() - take..).map(|t| (t, size)));
                room -= take * cost;
                if !fresh.is_empty() {
                    break;
                }
                for t in needed.iter() {
                    if let Some(e) = self.grids.get_mut(t).filter(|_| fine) {
                        e.used = clock;
                    } else if let Some(e) = self.summaries.get_mut(t).filter(|_| !fine) {
                        e.used = clock;
                    }
                }
                batch.push(key);
                cursor += 1;
                current = None;
            }
            // Column data first, read in parallel.
            // Cut: the tiles' columns at every height first, those not kept.
            if let Some(y) = style.cut {
                let missing: Vec<TilePos> = fine_reads.keys().chain(coarse_reads.keys()).copied().filter(|t| !self.columns.contains_key(t)).collect();
                let made: Vec<(TilePos, Option<Arc<Columns>>)> = missing.par_iter().map(|&t| (t, Columns::of(dim, t).map(Arc::new))).collect();
                for (t, c) in made {
                    self.columns_bytes += c.as_ref().map_or(0, |c| c.bytes());
                    self.columns.insert(t, (c, clock));
                }
                let columns = &self.columns;
                let get = |t: &TilePos| columns.get(t).and_then(|c| c.0.clone());
                let grids: Vec<(TilePos, Option<Arc<SurfaceGrid>>)> = fine_reads.par_iter().map(|(&t, _)| (t, get(&t).map(|c| Arc::new(SurfaceGrid::cut(&c, y))))).collect();
                for (t, grid) in grids {
                    self.grids.insert(t, GridEntry { grid, used: clock });
                }
                let summaries: Vec<(TilePos, Option<Arc<Summary>>)> = coarse_reads.par_iter().map(|(&t, &size)| (t, get(&t).map(|c| Arc::new(Summary::cut(&c, size, y))))).collect();
                for (t, summary) in summaries {
                    let entry = SummaryEntry { summary, used: clock };
                    self.summary_bytes += entry.bytes();
                    if let Some(old) = self.summaries.insert(t, entry) {
                        self.summary_bytes -= old.bytes();
                    }
                }
                for t in fine_reads.keys().chain(coarse_reads.keys()) {
                    if let Some(e) = self.columns.get_mut(t) {
                        e.1 = clock;
                    }
                }
                self.trim_columns();
                fine_reads.clear();
                coarse_reads.clear();
            }
            if !fine_reads.is_empty() {
                let built: Vec<(TilePos, Option<Arc<SurfaceGrid>>)> = fine_reads
                    .par_iter()
                    .map(|(&t, _)| (t, SurfaceGrid::build_at(dim, t, style.cut).map(Arc::new)))
                    .collect();
                for (t, grid) in built {
                    self.grids.insert(t, GridEntry { grid, used: clock });
                }
            }
            if !coarse_reads.is_empty() {
                let built: Vec<(TilePos, Option<Arc<Summary>>)> = coarse_reads
                    .par_iter()
                    .map(|(&t, &size)| (t, Summary::build_at(dim, t, size, style.cut).map(Arc::new)))
                    .collect();
                for (t, summary) in built {
                    let entry = SummaryEntry { summary, used: clock };
                    self.summary_bytes += entry.bytes();
                    if let Some(old) = self.summaries.insert(t, entry) {
                        self.summary_bytes -= old.bytes();
                    }
                }
            }
            if batch.is_empty() {
                continue;
            }

            // Then the images.
            let sources = Sources {
                grids: &self.grids,
                summaries: &self.summaries,
            };
            let images: Vec<(ChunkKey, ColorImage)> = batch
                .par_iter()
                .map(|&key| (key, build_chunk(key, &sources, &colorizer)))
                .collect();
            for (key, image) in images {
                match self.chunks.get_mut(&(style, key)) {
                    Some(entry) => {
                        entry.texture.set(image, TEXTURE_OPTIONS);
                        entry.stale = false;
                        entry.stale_since = 0;
                        entry.used = clock;
                    }
                    None => {
                        let name = format!("map {:?} {} {} {}", style.mode, key.lod, key.x, key.z);
                        let texture = ctx.load_texture(name, image, TEXTURE_OPTIONS);
                        self.chunks.insert(
                            (style, key),
                            ChunkEntry {
                                texture,
                                stale: false,
                                stale_since: 0,
                                used: clock,
                            },
                        );
                    }
                }
            }
            self.trim_grids(clock);
        }
        self.trim_chunks();
        false
    }

    /// Drop the grids least lately used while there are more than
    /// `max_grids`, never those used in the batch of `clock`: the chunk
    /// being read needs them all, even past the limit.
    fn trim_grids(&mut self, clock: u64) {
        if self.grids.len() <= self.max_grids {
            return;
        }
        let mut by_age: Vec<(u64, TilePos)> = self.grids.iter().filter(|(_, e)| e.used < clock).map(|(t, e)| (e.used, *t)).collect();
        by_age.sort_unstable();
        for (_, t) in by_age.iter().take(self.grids.len() - self.max_grids) {
            self.grids.remove(t);
        }
    }

    /// Shrink the summaries not used since `first` (the start of this
    /// update), least lately used first, while they take more than
    /// `max_summary_bytes`.
    fn trim_summaries(&mut self, first: u64) {
        if self.summary_bytes <= self.max_summary_bytes {
            return;
        }
        let mut by_age: Vec<(u64, TilePos)> = self
            .summaries
            .iter()
            .filter(|(_, e)| e.used < first && e.summary.as_ref().is_some_and(|s| s.size > SHRUNK_SIZE))
            .map(|(t, e)| (e.used, *t))
            .collect();
        by_age.sort_unstable();
        for (_, t) in by_age {
            if self.summary_bytes <= self.max_summary_bytes * 3 / 4 {
                break;
            }
            let e = self.summaries.get_mut(&t).expect("listed above");
            let s = e.summary.as_ref().expect("listed above");
            let small = s.shrunk(SHRUNK_SIZE);
            self.summary_bytes -= s.bytes() - small.bytes();
            e.summary = Some(Arc::new(small));
        }
    }

    fn trim_chunks(&mut self) {
        if self.chunks.len() <= self.max_chunks {
            return;
        }
        let mut by_age: Vec<(u64, (MapStyle, ChunkKey))> =
            self.chunks.iter().map(|(k, e)| (e.used, *k)).collect();
        by_age.sort_unstable_by_key(|(used, _)| *used);
        for (_, k) in by_age.iter().take(self.chunks.len() - self.max_chunks) {
            self.chunks.remove(k);
        }
    }

    /// Whether the last update left chunks to build.
    pub fn busy(&self) -> bool {
        self.busy
    }

    /// Bytes the column data takes, and the chunks' textures on the
    /// graphics card.
    pub fn bytes(&self) -> (usize, usize) {
        (self.grids.len() * GRID_BYTES + self.summary_bytes, self.chunks.len() * CHUNK_BYTES)
    }

    pub fn stats(&self) -> (usize, usize, usize) {
        (self.chunks.len(), self.grids.len(), self.summaries.len())
    }
}

/// Render a rectangle of the map to an image without any caching: one texel
/// per `2^lod` blocks, `width × height` texels from block `(x0, z0)`. Used by
/// tests, snapshots and the pictures to share (see `share`).
#[allow(clippy::too_many_arguments)]
pub fn render_region(
    dim: &Dimension,
    reg: &Registry,
    sea: f32,
    style: MapStyle,
    lod: u8,
    x0: i32,
    z0: i32,
    chunks_x: i32,
    chunks_z: i32,
) -> ColorImage {
    set_layered_water(style.layered);
    let colorizer = Colorizer::new(reg, style, sea).with_structures(&dim.structures).with_forest(&dim.forest);
    let first = ChunkKey {
        lod,
        x: x0.div_euclid((CHUNK_PX as i32) << lod),
        z: z0.div_euclid((CHUNK_PX as i32) << lod),
    };
    let keys: Vec<ChunkKey> = (0..chunks_z)
        .flat_map(|j| (0..chunks_x).map(move |i| ChunkKey { lod, x: first.x + i, z: first.z + j }))
        .collect();
    let mut tiles = HashSet::new();
    for k in &keys {
        k.needed_tiles(&mut tiles);
    }
    let tiles: Vec<TilePos> = tiles.into_iter().filter(|t| dim.ground().contains(*t)).collect();
    let mut grids = HashMap::new();
    let mut summaries = HashMap::new();
    if lod <= GRID_LODS {
        grids = tiles
            .par_iter()
            .map(|&t| {
                (
                    t,
                    GridEntry {
                        grid: SurfaceGrid::build(dim, t).map(Arc::new),
                        used: 0,
                    },
                )
            })
            .collect();
    } else {
        summaries = tiles
            .par_iter()
            .map(|&t| (t, SummaryEntry { summary: Summary::build(dim, t, summary_size(lod)).map(Arc::new), used: 0 }))
            .collect();
    }
    let sources = Sources {
        grids: &grids,
        summaries: &summaries,
    };
    let (w, h) = (chunks_x as usize * CHUNK_PX, chunks_z as usize * CHUNK_PX);
    let mut out = ColorImage::filled([w, h], Color32::TRANSPARENT);
    let images: Vec<ColorImage> = keys.par_iter().map(|key| build_chunk(*key, &sources, &colorizer)).collect();
    for (n, image) in images.iter().enumerate() {
        let (ci, cj) = (n % chunks_x as usize, n / chunks_x as usize);
        for y in 0..CHUNK_PX {
            let dst = (cj * CHUNK_PX + y) * w + ci * CHUNK_PX;
            out.pixels[dst..dst + CHUNK_PX].copy_from_slice(&image.pixels[y * CHUNK_PX..(y + 1) * CHUNK_PX]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use massif_core::generate::{GenParams, Landform, generate};
    use massif_core::history::History;
    use massif_core::coords::BlockRect;
    use massif_core::ops::{self, Anchor, Surface};
    use massif_core::{Brush, BrushShape, Profile, World};

    fn world() -> World {
        let mut w = generate(&GenParams {
            tiles_x: 4,
            tiles_z: 4,
            landform: Landform::Islands,
            seed: 11,
            ..GenParams::default()
        });
        let mut h = History::default();
        h.begin("level", 0);
        let lvl = h.edit(&mut w, 0).structure().add_level("Island", LevelKind::Solid);
        h.commit();
        h.begin("stamp", 0);
        let brush = Brush {
            shape: BrushShape::Circle,
            radius: 40.0,
            profile: Profile::Dome,
            strength: 1.0,
            rotation: 0.0,
            mask: None,
            filter: None,
            repeat: 1.0,
        };
        ops::stamp_slab(&mut h.edit(&mut w, lvl), &brush, 60.0, -60.0, Anchor::Absolute(140.0), 30.0);
        h.commit();
        w
    }

    fn save(name: &str, image: &ColorImage) {
        let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR") else {
            return;
        };
        let path = std::path::PathBuf::from(dir).join(name);
        let rgba: Vec<u8> = image.pixels.iter().flat_map(|c| c.to_srgba_unmultiplied()).collect();
        image::save_buffer(&path, &rgba, image.width() as u32, image.height() as u32, image::ColorType::Rgba8)
            .unwrap();
    }

    /// A terrain's map colour set by the user draws its columns in it;
    /// Auto draws them in its own colour again.
    #[test]
    fn a_terrain_colour_set_by_hand_is_drawn() {
        let mut w = world();
        let t = w.registry.terrain_by_name("Grass").unwrap().0;
        let at = Sample { height: 70.0, levels: 1, terrain: t, ..Sample::EMPTY };
        let pixel = |reg: &Registry| Colorizer::new(reg, MapStyle::default(), 63.0).pixel(&at, None, &at, &at, &at, &at, 1.0, 1.0, None, None, None);
        let own = pixel(&w.registry);
        w.registry.set_terrain_color(t, Some([255, 0, 0]));
        let red = pixel(&w.registry);
        assert!(red.r() > own.r() && red.g() < own.g(), "drawn red: {red:?} against {own:?}");
        w.registry.set_terrain_color(t, None);
        assert_eq!(pixel(&w.registry), own);
    }

    /// Close up, each block is shaded against its neighbour on the side
    /// the light comes from: a step is one block wide, ground a fraction of
    /// a block higher looks the same, and a block alone above the others
    /// shows. Smooth, a step spreads over both blocks and the fraction shows.
    #[test]
    fn close_up_each_block_shows_its_own_step() {
        let w = world();
        let at = |height: f32| Sample { height, levels: 1, ..Sample::EMPTY };
        for smooth in [false, true] {
            // The light from the north-west, the default.
            let colorizer = Colorizer::new(&w.registry, MapStyle { smooth, ..MapStyle::default() }, 63.0);
            // Block `k` of a row from west to east, its west neighbour `lift` blocks higher.
            let pixel = |row: &[f32], k: usize, lift: f32| {
                colorizer.pixel(&at(row[k]), None, &at(row[k - 1] + lift), &at(row[k + 1]), &at(row[k]), &at(row[k]), 1.0, 1.0, None, None, None)
            };
            let flat = pixel(&[70.0; 3], 1, 0.0);
            let step = [70.0, 70.0, 71.0, 71.0];
            let (below, top) = (pixel(&step, 1, 0.0), pixel(&step, 2, 0.0));
            if smooth {
                assert!(below != flat && top != flat, "smooth: both sides of the step shaded");
                assert_ne!(pixel(&step, 1, 0.3), below, "smooth: a fraction of a block shows");
            } else {
                assert_eq!(below, flat, "the block at the foot of the step, before it, stays flat");
                assert!(top.r() > flat.r(), "the block at the top of the step, facing the light, is lit");
                assert_eq!(pixel(&step, 1, 0.3), below, "a fraction of a block does not show");
                let bump = [70.0, 71.0, 70.0, 70.0];
                assert!(pixel(&bump, 1, 0.0).r() > flat.r(), "a block alone above the others is lit");
                assert!(pixel(&bump, 2, 0.0).r() < flat.r(), "the block east of it is in its shadow");
            }
        }
    }

    /// Out to a texel of 4 × 4 blocks, a one-block step keeps its line: a
    /// texel holding a step facing the light is lit, its neighbours without
    /// one are not, where the light worked out from the texels around (the
    /// smooth way, as before) is the same over the whole hillside. The mean
    /// light of the hillside stays what it was.
    #[test]
    fn a_texel_of_several_blocks_keeps_its_steps() {
        let w = world();
        for (lod, every) in [(1u8, 4i32), (2, 8)] {
            // Ground rising a block every `every` blocks eastward.
            let mut grids = HashMap::new();
            for tz in -1..=4 {
                for tx in -1..=4 {
                    let samples = (0..TILE_AREA)
                        .map(|i| {
                            let x = tx * TILE_SIZE + (i % TILE_SIZE as usize) as i32;
                            Sample { height: 64.0 + x.div_euclid(every) as f32, levels: 1, ..Sample::EMPTY }
                        })
                        .collect();
                    grids.insert(TilePos::new(tx, tz), GridEntry { grid: Some(Arc::new(SurfaceGrid(samples))), used: 0 });
                }
            }
            let summaries = HashMap::new();
            let sources = Sources { grids: &grids, summaries: &summaries };
            let key = ChunkKey { lod, x: 0, z: 0 };
            let row = |smooth: bool| -> Vec<f32> {
                let colorizer = Colorizer::new(&w.registry, MapStyle { smooth, ..MapStyle::default() }, 63.0);
                let image = build_chunk(key, &sources, &colorizer);
                (8..40).map(|i| image.pixels[64 * CHUNK_PX + i].r() as f32).collect()
            };
            let (steps, smooth) = (row(false), row(true));
            let spread = |v: &[f32]| v.iter().cloned().fold(f32::MIN, f32::max) - v.iter().cloned().fold(f32::MAX, f32::min);
            assert!(spread(&smooth) <= 1.0, "lod {lod}: smooth, the hillside is one shade: {smooth:?}");
            assert!(spread(&steps) >= 8.0, "lod {lod}: block by block, the steps show: {steps:?}");
            // Every other texel holds a step: lit, then not.
            assert!(steps.windows(2).all(|p| (p[0] - p[1]).abs() >= 8.0), "lod {lod}: {steps:?}");
            let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
            assert!((mean(&steps) - mean(&smooth)).abs() <= 3.0, "lod {lod}: the hillside's mean light: {} against {}", mean(&steps), mean(&smooth));
            eprintln!("lod {lod}: steps {:?}, smooth {:?}", &steps[..4], &smooth[..4]);
        }
    }

    /// Block by block, a gentle hillside is as bright on the whole as it
    /// is shaded smooth, facing the light or away from it, and its steps
    /// still show.
    #[test]
    fn steps_keep_the_map_as_bright() {
        for step in [0u8, 3, 8] {
            let l = light_vector(step);
            let flat = hillshade(0.0, 0.0, l);
            for every in [4.0f32, 8.0] {
                for (ux, uz) in [(1.0f32, 0.0f32), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                    // A step every `every` blocks: the smooth slope 1 / every.
                    let s = 1.0 / every;
                    let smooth = hillshade(ux * s, uz * s, l);
                    let lit = step_shade(ux, uz, l);
                    if lit >= 1.32 || lit <= 0.3 {
                        // A light low enough that a step reaches the
                        // brightest or darkest a slope gets.
                        continue;
                    }
                    let steps = (lit + (every - 1.0) * flat) / every;
                    // (Within the curve of the smooth light, which a step
                    // of a block the same everywhere cannot follow.)
                    assert!((steps - smooth).abs() < 0.025, "light {step}, every {every}, way {ux},{uz}: steps {steps}, smooth {smooth}");
                    if (ux * l[0] + uz * l[2]).abs() > 0.3 {
                        assert!((step_shade(ux, uz, l) - flat).abs() > 0.2, "the step shows");
                    }
                }
            }
        }
    }

    #[test]
    fn samples_see_the_level_stack() {
        let w = world();
        let dim = &w.dims[0];
        let grid = SurfaceGrid::build(dim, TilePos::new(0, -1)).unwrap();
        let island = grid.0[local_index(60, -60)];
        assert!((island.height - 155.0).abs() < 0.01, "{}", island.height);
        assert_eq!(island.flags & FLAG_FLOATING, FLAG_FLOATING);
        assert_eq!(island.levels, 0b11);
        assert_eq!(island.fluid, NO_FLUID);
        let plain = grid.0[local_index(5, -120)];
        assert_eq!(plain.levels, 0b01);
        assert_eq!(plain.flags, 0);
        assert!(SurfaceGrid::build(dim, TilePos::new(10, 10)).is_none());
        let summary = Summary::build(dim, TilePos::new(0, -1), SUMMARY_SIZE).unwrap();
        // Summary sample (7, 7) is column (60, -68 + 128 = 60 within the tile).
        let s = summary.samples[7 * SUMMARY_SIZE + 7];
        assert!(s.flags & FLAG_FLOATING != 0, "{s:?}");
        assert_eq!(summary.at(60, 60), s);
        // A smaller summary holds some of the same columns, read the same.
        for size in [8, 4, 2, 1] {
            let small = Summary::build(dim, TilePos::new(0, -1), size).unwrap();
            let shrunk = summary.shrunk(size);
            assert_eq!(small.samples, shrunk.samples, "size {size}");
            let step = 128 / size as i64;
            for l in [4, 4 + step * (size as i64 - 1)] {
                assert_eq!(small.at(l, 4), summary.at(l, 4), "size {size}, column {l}");
            }
        }
    }

    #[test]
    fn chunks_render_without_seams_at_every_level_of_detail() {
        let w = world();
        let dim = &w.dims[0];
        for (lod, chunks) in [(0u8, 4), (2, 1), (3, 1)] {
            let style = MapStyle {
                contours: true,
                ..MapStyle::default()
            };
            let img = render_region(dim, &w.registry, 63.0, style, lod, -256, -256, chunks, chunks);
            save(&format!("map-terrain-lod{lod}.png"), &img);
            let size = img.width();
            // Inside the map every texel is opaque; outside, transparent.
            let span = (CHUNK_PX as i32) << lod;
            let origin = (-256i32).div_euclid(span) * span;
            let inside = ((-100 - origin) >> lod) as usize;
            let outside = ((-300 - origin).max(0) >> lod) as usize;
            assert_eq!(img.pixels[inside * size + inside].a(), 255, "lod {lod}");
            if -300 >= origin {
                assert_eq!(img.pixels[outside * size + outside].a(), 0, "lod {lod}");
            }
            if lod == 0 {
                // Tile borders at x = 128 * k must not show a shading seam:
                // compare the average jump across a border with the average
                // jump between two inner columns.
                let jump = |x: usize| -> f32 {
                    (0..size)
                        .map(|y| {
                            let a = img.pixels[y * size + x - 1];
                            let b = img.pixels[y * size + x];
                            (a.r() as f32 - b.r() as f32).abs()
                        })
                        .sum::<f32>()
                        / size as f32
                };
                let border = (jump(128) + jump(256) + jump(384)) / 3.0;
                let inner = (jump(64) + jump(200) + jump(330)) / 3.0;
                assert!(border < inner * 2.0 + 2.0, "border {border} vs inner {inner}");
            }
        }
        for mode in MapMode::ALL {
            let style = MapStyle {
                mode,
                highlight: Some(1),
                ..MapStyle::default()
            };
            let img = render_region(dim, &w.registry, 63.0, style, 1, -256, -256, 2, 2);
            save(&format!("map-{}.png", mode.label().to_lowercase()), &img);
            let distinct: HashSet<Color32> = img.pixels.iter().copied().collect();
            assert!(distinct.len() > 50, "{mode:?} has only {} colours", distinct.len());
        }
        // Outside the map nothing is drawn.
        let img = render_region(dim, &w.registry, 63.0, MapStyle::default(), 0, 4096, 4096, 1, 1);
        assert!(img.pixels.iter().all(|c| c.a() == 0));
    }

    /// Underground pockets show over the map, hatched in their layer's
    /// colour, only while they are painted (`MapStyle::pockets`), and only
    /// where they are.
    #[test]
    fn pockets_show_hatched_while_painted() {
        let mut w = generate(&GenParams { tiles_x: 2, tiles_z: 2, landform: Landform::Hills, seed: 7, ..GenParams::default() });
        let granite = w.registry.intern_block("minecraft:granite", [149, 103, 85]);
        let red = w.registry.add_pocket(massif_core::pockets::PocketDef::new("Red", [220, 30, 30], &[(granite, 1)], 0.3, 4.0, -64, 60));
        let hard = Brush { shape: BrushShape::Circle, radius: 20.0, profile: Profile::Constant, strength: 1.0, rotation: 0.0, mask: None, filter: None, repeat: 1.0 };
        let mut h = History::default();
        h.begin("paint", 0);
        ops::paint_pockets(&mut h.edit(&mut w, 0), &hard, -40.0, -40.0, red, 1);
        h.commit();
        let dim = &w.dims[0];
        let reddish = |img: &ColorImage, x0: i32, z0: i32| {
            let mut n = 0;
            for z in z0..z0 + 8 {
                for x in x0..x0 + 8 {
                    let c = img.pixels[(z + 128) as usize * img.width() + (x + 128) as usize];
                    n += (c.r() as i32 > c.g() as i32 + 50) as usize;
                }
            }
            n
        };
        let shown = render_region(dim, &w.registry, 63.0, MapStyle { pockets: true, ..MapStyle::default() }, 0, -128, -128, 2, 2);
        save("map-pockets.png", &shown);
        let plain = render_region(dim, &w.registry, 63.0, MapStyle::default(), 0, -128, -128, 2, 2);
        let (inside, outside, hidden) = (reddish(&shown, -44, -44), reddish(&shown, 40, 40), reddish(&plain, -44, -44));
        assert!((16..=48).contains(&inside), "hatched: about half of the pixels, {inside} of 64");
        assert_eq!((outside, hidden), (0, 0), "nothing where they are not painted, nor while they are not");
    }

    /// Jack (1.5.0): water flooded over layered ground "doesn't show in
    /// the 2D view". Flood fills the layers under its waterline (their
    /// height rounds up to it) and the export waterlogs them; the map took
    /// them for dry land. On a smoothed map it shows the water over them;
    /// on another, whose export keeps them whole blocks, the ground.
    #[test]
    fn flooded_layers_show_on_the_map() {
        let mut w = World::new(massif_core::world::WorldMeta::default());
        let t = w.registry.terrain_by_name("Grass").unwrap();
        for z in -1..1 {
            for x in -1..1 {
                w.dims[0].ground_mut().insert(TilePos::new(x, z), massif_core::tile::Tile::ground(23.0, t.0, massif_core::NO_FLUID));
            }
        }
        let mut h = History::default();
        h.begin("flood", 0);
        {
            let mut e = h.edit(&mut w, 0);
            let hard = |radius: f32| Brush { shape: BrushShape::Circle, radius, profile: Profile::Constant, strength: 1.0, rotation: 0.0, mask: None, filter: None, repeat: 1.0 };
            // A shallow pond of layers (19.6: five eighths of block 19)
            // with a deeper middle at 17.
            ops::set_height(&mut e, &hard(60.0), 0.0, 0.0, 19.6, Surface::Top);
            ops::set_height(&mut e, &hard(20.0), 0.0, 0.0, 17.0, Surface::Top);
            ops::flood_fill(&mut e, 0, 0, ops::Flood::Fill(20), usize::MAX).unwrap();
        }
        h.commit();
        let dim = &w.dims[0];
        assert_eq!(ops::water_at(dim, 40, 0), Some(20), "Flood filled the layers");
        let stack = massif_core::TileStack::from_above(dim, TilePos::containing(40, 0), false).unwrap();
        let mut sampler = ColumnSampler::default();
        let cell = massif_core::coords::local_index(40, 0);
        set_layered_water(true);
        let smoothed = sampler.sample(&stack, cell).fluid;
        set_layered_water(false);
        let whole = sampler.sample(&stack, cell).fluid;
        assert_eq!((smoothed, whole), (20, NO_FLUID));
        let img = render_region(dim, &w.registry, 63.0, MapStyle { layered: true, ..MapStyle::default() }, 0, -128, -128, 2, 2);
        set_layered_water(false);
        save("map-flooded-layers.png", &img);
    }

    /// A WorldPainter map's custom terrains and layers in the colours
    /// WorldPainter draws them, as the app shows the map once the game's
    /// blocks are read: `MASSIF_WP_WORLD=<.world>` with
    /// `MASSIF_SNAPSHOT_DIR`, and `MASSIF_WP_AT=x,z` for a closer look.
    #[test]
    fn worldpainter_colours_on_a_real_map() {
        let (Some(path), Some(_)) = (std::env::var_os("MASSIF_WP_WORLD"), std::env::var_os("MASSIF_SNAPSHOT_DIR")) else { return };
        let (mut w, _) = massif_legacy::worldpainter::import_world(std::path::Path::new(&path), None).unwrap();
        if let Some(Ok(cat)) = massif_assets::load_newest() {
            massif_assets::apply_colors(&mut w.registry, &cat);
        }
        let reg = &w.registry;
        for (i, t) in reg.terrains.iter().enumerate().skip(Registry::vanilla().terrains.len()) {
            eprintln!("terrain {i} {:?} {:?} set {}", t.name, t.color, reg.terrain_color_set(i as u16));
        }
        for c in &reg.covers {
            eprintln!("cover {:?} {:?} {}", c.name, c.color, c.opacity);
        }
        for l in &reg.object_layers {
            eprintln!("objects {:?} {:?}", l.name, l.color);
        }
        let dim = &w.dims[0];
        let (lo, hi) = dim.bounds().unwrap();
        let style = MapStyle { layered: w.meta.smooth.on, ..MapStyle::default() };
        let blocks = ((hi.x - lo.x + 1) * 128).max((hi.z - lo.z + 1) * 128);
        let lod = (0..8u8).find(|&l| blocks >> l <= 3072).unwrap_or(8);
        let chunks = |n: i32| (((n * 128) >> lod) as u32).div_ceil(CHUNK_PX as u32) as i32;
        let img = render_region(dim, reg, w.meta.sea_level as f32, style, lod, lo.x * 128, lo.z * 128, chunks(hi.x - lo.x + 1), chunks(hi.z - lo.z + 1));
        save("wp-colours-map.png", &img);
        if let Ok(at) = std::env::var("MASSIF_WP_AT") {
            let [x, z] = at.split(',').map(|v| v.trim().parse::<i32>().unwrap()).collect::<Vec<_>>()[..] else { panic!("MASSIF_WP_AT=x,z") };
            let img = render_region(dim, reg, w.meta.sea_level as f32, style, 0, x - 512, z - 512, 8, 8);
            save("wp-colours-detail.png", &img);
        }
        set_layered_water(false);
    }

    /// WorldPainter's Frost, Lava and annotations as the map shows them:
    /// ice over the water painted with Frost, lava where Lava is painted,
    /// open water around; the colour of an annotation over the land, gone
    /// when annotations are hidden.
    #[test]
    fn frost_lava_and_annotations_show_on_the_map() {
        let mut w = generate(&GenParams { tiles_x: 2, tiles_z: 2, landform: Landform::Hills, seed: 7, ..GenParams::default() });
        let hard = |radius: f32| Brush { shape: BrushShape::Circle, radius, profile: Profile::Constant, strength: 1.0, rotation: 0.0, mask: None, filter: None, repeat: 1.0 };
        let reg = &w.registry;
        let (frost, lava) = (reg.cover_by_name("Frost").unwrap(), reg.cover_by_name("Lava").unwrap());
        let mut h = History::default();
        h.begin("paint", 0);
        {
            let mut e = h.edit(&mut w, 0);
            ops::set_height(&mut e, &hard(30.0), -60.0, -60.0, 50.0, Surface::Top);
            // Dug land stays dry: filled with Flood.
            ops::flood_fill(&mut e, -60, -60, ops::Flood::Fill(63), usize::MAX).unwrap();
            ops::set_height(&mut e, &hard(20.0), 60.0, 60.0, 90.0, Surface::Top);
            ops::paint_cover(&mut e, &hard(10.0), -70.0, -60.0, frost, 1);
            ops::paint_cover(&mut e, &hard(8.0), -45.0, -60.0, lava, 2);
            ops::paint_annotation(&mut e, &hard(8.0), 60.0, 60.0, 14, 3);
        }
        h.commit();
        let dim = &w.dims[0];
        let at = |img: &ColorImage, x: i32, z: i32| img.pixels[(z + 128) as usize * img.width() + (x + 128) as usize];
        let img = render_region(dim, &w.registry, 63.0, MapStyle::default(), 0, -128, -128, 2, 2);
        save("map-frost-lava-annotations.png", &img);
        let (ice, lava, water, mark) = (at(&img, -70, -60), at(&img, -45, -60), at(&img, -60, -40), at(&img, 60, 60));
        assert!(ice.r() > 170 && ice.b() > 200 && ice.b() >= ice.r(), "ice {ice:?}");
        assert!(lava.r() > 180 && lava.b() < 90, "lava {lava:?}");
        assert!(water.b() > water.r() + 40 && water.r() < 120, "water {water:?}");
        // Red over the land.
        assert!(mark.r() > mark.g() + 30 && mark.r() > mark.b() + 30, "annotation {mark:?}");
        let hidden = render_region(dim, &w.registry, 63.0, MapStyle { annotations: false, ..MapStyle::default() }, 0, -128, -128, 2, 2);
        let land = at(&hidden, 60, 60);
        assert!(land.g() >= land.r(), "the land without its annotation {land:?}");
        assert_eq!(at(&hidden, -70, -60), ice, "only the annotations go");
        // The water hidden (Jack, to paint under it): the pond's floor, as
        // dry land of its terrain shows it; the land around unchanged.
        let dry = render_region(dim, &w.registry, 63.0, MapStyle { water: false, ..MapStyle::default() }, 0, -128, -128, 2, 2);
        save("map-water-hidden.png", &dry);
        let floor = at(&dry, -60, -40);
        assert!(floor.b() < floor.r() + 20, "no water over the floor {floor:?}");
        assert_eq!(at(&dry, 60, 60), mark, "the land as it was");
    }

    /// A ground cover painted on grass in bands of three of its densities
    /// (0, 50 and 100 % of the ground growing something), bare grass in the
    /// fourth, close up (a block a pixel) and from afar (8 blocks a pixel):
    /// the more grows, the more of its colour (a user saw it go at 100 %
    /// and stand solid at 0 %). Saved with MASSIF_SNAPSHOT_DIR as
    /// map-covers-near.png and map-covers-far.png.
    #[test]
    fn covers_show_as_thick_as_they_grow() {
        let (near, far) = cover_bands(&[(0.0, None), (0.5, None), (1.0, None)]);
        save("map-covers-near.png", &near.0);
        save("map-covers-far.png", &far.0);
        for (name, (_, shows)) in [("close up", &near), ("from afar", &far)] {
            eprintln!("{name}: the colour {shows:?} from the grass at 0, 50 and 100 %");
            assert!(shows[0] > 4.0 && shows[0] < shows[1] && shows[1] < shows[2], "{name}: more grows, more colour {shows:?}");
        }
    }

    /// The map of [`covers_show_as_thick_as_they_grow`] for bands of a cover
    /// at `(density, opacity)`: close up and from afar, each with how far
    /// the colour of each band is from the bare grass (mean of the three
    /// channels, over its middle).
    fn cover_bands(bands: &[(f32, Option<f32>)]) -> ((ColorImage, Vec<f32>), (ColorImage, Vec<f32>)) {
        let mut w = generate(&GenParams { tiles_x: 4, tiles_z: 2, landform: Landform::Flat, ..GenParams::default() });
        let grass = w.registry.cover(w.registry.cover_by_name("Grass").unwrap()).unwrap().clone();
        let covers: Vec<u16> = bands
            .iter()
            .map(|&(density, opacity)| {
                let mut def = massif_core::registry::CoverDef { name: format!("Grass {density} {opacity:?}"), color: [220, 60, 200], density, ..grass.clone() };
                cover_opacity(&mut def, opacity);
                w.registry.add_cover(def)
            })
            .collect();
        let (lo, _) = w.dims[0].bounds().unwrap();
        let (x0, z0) = (lo.x * 128, lo.z * 128);
        let mut h = History::default();
        h.begin("paint", 0);
        {
            let mut e = h.edit(&mut w, 0);
            let square = Brush { shape: BrushShape::Square, radius: 56.0, profile: Profile::Constant, strength: 1.0, rotation: 0.0, mask: None, filter: None, repeat: 1.0 };
            for (k, &c) in covers.iter().enumerate() {
                ops::paint_cover(&mut e, &square, (x0 + 64 + 128 * k as i32) as f32, (z0 + 128) as f32, c, k as u64);
            }
        }
        h.commit();
        let dim = &w.dims[0];
        let near = render_region(dim, &w.registry, 63.0, MapStyle::default(), 0, x0, z0, 4, 2);
        // From afar: the map's part of the chunks of 8 blocks a pixel,
        // eight times larger to see.
        let lod = 3;
        let wide = render_region(dim, &w.registry, 63.0, MapStyle::default(), lod, x0, z0, 2, 2);
        let (cx0, cz0) = (x0.div_euclid((CHUNK_PX as i32) << lod) * ((CHUNK_PX as i32) << lod), z0.div_euclid((CHUNK_PX as i32) << lod) * ((CHUNK_PX as i32) << lod));
        let (fw, fd) = (512 / 8, 256 / 8);
        let mut far = ColorImage::new([fw * 8, fd * 8], vec![Color32::BLACK; fw * 8 * fd * 8]);
        for j in 0..fd * 8 {
            for i in 0..fw * 8 {
                let (px, pz) = ((x0 - cx0) as usize / 8 + i / 8, (z0 - cz0) as usize / 8 + j / 8);
                far.pixels[j * fw * 8 + i] = wide.pixels[pz * wide.width() + px];
            }
        }
        // Each band's middle (8 blocks of the 112 painted), against the bare
        // grass of the fourth band.
        let shows = |img: &ColorImage, scale: usize| -> Vec<f32> {
            let mean = |k: usize| -> [f32; 3] {
                let mut sum = [0.0f32; 3];
                let mut n = 0.0;
                for z in 100..156 {
                    for x in 36..92 {
                        let c = img.pixels[(z / scale) * img.width() + (128 * k + x) / scale];
                        for (s, v) in sum.iter_mut().zip([c.r(), c.g(), c.b()]) {
                            *s += v as f32;
                        }
                        n += 1.0;
                    }
                }
                sum.map(|s| s / n)
            };
            let bare = mean(3);
            (0..bands.len()).map(|k| (0..3).map(|i| (mean(k)[i] - bare[i]).abs()).sum::<f32>() / 3.0).collect()
        };
        let near_shows = shows(&near, 1);
        let far_shows = shows(&far, 1);
        ((near, near_shows), (far, far_shows))
    }

    /// Give `def` its opacity on the map, where the test asks for one.
    fn cover_opacity(def: &mut massif_core::registry::CoverDef, opacity: Option<f32>) {
        if let Some(o) = opacity {
            def.opacity = o;
        }
    }

    /// A cover's opacity sets how strongly its colour shows, close up and
    /// from afar: a quarter, half and all of it at 100 % of the ground
    /// growing (all: the cover's own colour), none at all at 0. Saved with
    /// MASSIF_SNAPSHOT_DIR as map-covers-opacity-near.png and -far.png.
    #[test]
    fn a_covers_opacity_sets_how_strongly_it_shows() {
        let (near, far) = cover_bands(&[(1.0, Some(0.25)), (1.0, Some(0.5)), (1.0, Some(1.0))]);
        save("map-covers-opacity-near.png", &near.0);
        save("map-covers-opacity-far.png", &far.0);
        for (name, (img, shows)) in [("close up", &near), ("from afar", &far)] {
            eprintln!("{name}: the colour {shows:?} from the grass at opacities 25, 50 and 100 %");
            assert!(shows[0] > 4.0 && shows[0] < shows[1] && shows[1] < shows[2], "{name}: {shows:?}");
            // Flat ground, lit evenly: the cover's own colour.
            let full = img.pixels[128 * img.width() + 2 * 128 + 64];
            let off = [full.r() as i32 - 220, full.g() as i32 - 60, full.b() as i32 - 200].map(i32::abs);
            assert!(off.iter().all(|&d| d <= 12), "{name}: the cover's own colour, all of it: {full:?}");
        }
        let (none, _) = cover_bands(&[(1.0, Some(0.0)), (0.5, Some(0.0)), (0.0, Some(0.0))]);
        assert!(none.1.iter().all(|&d| d < 0.5), "none of it: {:?}", none.1);
    }

    /// Annotations are drawn as opaque as their colour says; a colour of
    /// the map's own shows like the fifteen; at 0 % a colour is gone.
    #[test]
    fn annotations_fade_with_their_opacity() {
        let mut w = generate(&GenParams { tiles_x: 2, tiles_z: 2, landform: Landform::Plains, seed: 3, ..GenParams::default() });
        let hard = |radius: f32| Brush { shape: BrushShape::Circle, radius, profile: Profile::Constant, strength: 1.0, rotation: 0.0, mask: None, filter: None, repeat: 1.0 };
        let own = w.registry.annotations.number_of([20, 80, 255]).unwrap();
        let mut h = History::default();
        h.begin("mark", 0);
        {
            let mut e = h.edit(&mut w, 0);
            ops::paint_annotation(&mut e, &hard(18.0), -60.0, 0.0, 14, 1);
            ops::paint_annotation(&mut e, &hard(18.0), 0.0, 0.0, own, 2);
            ops::paint_annotation(&mut e, &hard(18.0), 60.0, 0.0, 5, 3);
        }
        h.commit();
        w.registry.annotations.set_opacity(5, 0);
        w.registry.annotations.set_opacity(14, 100);
        let mut faint_reg = w.registry.clone();
        faint_reg.annotations.set_opacity(14, 30);
        let dim = &w.dims[0];
        let at = |img: &ColorImage, x: i32, z: i32| img.pixels[(z + 128) as usize * img.width() + (x + 128) as usize];
        let style = |reg: &Registry| MapStyle { notes: reg.annotations.fingerprint(), ..MapStyle::default() };
        let full = render_region(dim, &w.registry, 63.0, style(&w.registry), 0, -128, -128, 2, 2);
        let faint = render_region(dim, &faint_reg, 63.0, style(&faint_reg), 0, -128, -128, 2, 2);
        let none = render_region(dim, &w.registry, 63.0, MapStyle { annotations: false, ..style(&w.registry) }, 0, -128, -128, 2, 2);
        save("map-annotations-opacity-100.png", &full);
        save("map-annotations-opacity-30.png", &faint);
        let (red, red_faint, land) = (at(&full, -60, 0), at(&faint, -60, 0), at(&none, -60, 0));
        assert!(red.r() > red.g() + 60, "red at 100 %: {red:?}");
        let redness = |c: Color32| c.r() as i32 - c.g() as i32;
        assert!(redness(red_faint) < redness(red) - 30 && redness(red_faint) > redness(land) + 5, "between: {land:?} < {red_faint:?} < {red:?}");
        let blue = at(&full, 0, 0);
        assert!(blue.b() > blue.r() + 60, "the map's own colour: {blue:?}");
        assert_eq!(at(&full, 60, 0), at(&none, 60, 0), "a colour at 0 % shows nothing");
    }

    /// Annotation layers overlap on the map: where two cover the same
    /// columns, both their colours show, each over the land; one hidden,
    /// the other alone.
    #[test]
    fn annotation_layers_overlap_on_the_map() {
        let mut w = generate(&GenParams { tiles_x: 2, tiles_z: 2, landform: Landform::Plains, seed: 3, ..GenParams::default() });
        let hard = |radius: f32| Brush { shape: BrushShape::Circle, radius, profile: Profile::Constant, strength: 1.0, rotation: 0.0, mask: None, filter: None, repeat: 1.0 };
        let red = w.registry.annotations.add_layer("Tundra", [230, 30, 30]).unwrap();
        let blue = w.registry.annotations.add_layer("Big trees", [30, 30, 230]).unwrap();
        w.registry.annotations.set_opacity(red, 60);
        w.registry.annotations.set_opacity(blue, 60);
        let mut h = History::default();
        h.begin("mark", 0);
        {
            let mut e = h.edit(&mut w, 0);
            ops::paint_annotation_layer(&mut e, &hard(30.0), -20.0, 0.0, red, 1);
            ops::paint_annotation_layer(&mut e, &hard(30.0), 20.0, 0.0, blue, 2);
        }
        h.commit();
        let at = |img: &ColorImage, x: i32, z: i32| img.pixels[(z + 128) as usize * img.width() + (x + 128) as usize];
        let style = |reg: &Registry| MapStyle { notes: reg.annotations.fingerprint(), ..MapStyle::default() };
        let both = render_region(&w.dims[0], &w.registry, 63.0, style(&w.registry), 0, -128, -128, 2, 2);
        save("map-annotation-layers-overlap.png", &both);
        let (left, middle, right) = (at(&both, -40, 0), at(&both, 0, 0), at(&both, 40, 0));
        assert!(left.r() > left.b() + 60 && right.b() > right.r() + 60, "each alone: {left:?} {right:?}");
        assert!(middle.r() > 70 && middle.b() > 70 && middle.g() < middle.r().min(middle.b()), "both where they overlap: {middle:?}");
        let mut one = w.registry.clone();
        one.annotations.layer_mut(blue).unwrap().hidden = true;
        let alone = render_region(&w.dims[0], &one, 63.0, style(&one), 0, -128, -128, 2, 2);
        let m = at(&alone, 0, 0);
        assert!(m.r() > m.b() + 60, "the other hidden, the first alone: {m:?}");
    }

    /// The contour lines' intervals follow the zoom: the one chosen close
    /// up, a round multiple of it further out, the fine lines halfway
    /// where there is room.
    #[test]
    fn contour_intervals_follow_the_zoom() {
        let c = ContourStyle::default();
        assert_eq!(c.at(1.0), Contours { major: 10.0, minor: Some(5.0) });
        assert_eq!(c.at(2.0), Contours { major: 10.0, minor: Some(5.0) });
        assert_eq!(c.at(4.0), Contours { major: 20.0, minor: Some(10.0) });
        assert_eq!(c.at(8.0), Contours { major: 50.0, minor: Some(25.0) });
        assert_eq!(c.at(16.0), Contours { major: 100.0, minor: Some(50.0) });
        assert_eq!(ContourStyle { fine: false, ..c }.at(1.0).minor, None);
        assert_eq!(ContourStyle { interval: 5, ..c }.at(1.0), Contours { major: 5.0, minor: Some(2.5) });
    }

    /// The contour lines stand out as WorldPainter's, close up and zoomed
    /// out, on light ground and dark: solid lines several times stronger
    /// than the faint shade they were, black or white, crisp or smooth.
    /// Saved side by side (before, black, white, smooth) with
    /// MASSIF_SNAPSHOT_DIR.
    #[test]
    fn contour_lines_stand_out() {
        let w = generate(&GenParams { tiles_x: 8, tiles_z: 8, landform: Landform::Mountains, seed: 11, ..GenParams::default() });
        let dim = &w.dims[0];
        // The lines as they were: the texel darkened to 74 %, every 8
        // blocks close up.
        let before = ContourStyle { interval: 8, opacity: 26, white: false, smooth: false, fine: false };
        let after = ContourStyle::default();
        let luma = |c: Color32| 0.3 * c.r() as f32 + 0.59 * c.g() as f32 + 0.11 * c.b() as f32;
        for (lod, x0, chunks) in [(0u8, -256, 4), (2u8, -512, 2)] {
            let render = |contours: bool, contour: ContourStyle| render_region(dim, &w.registry, 63.0, MapStyle { contours, contour, ..MapStyle::default() }, lod, x0, x0, chunks, chunks);
            let plain = render(false, after);
            // How much the lines change the pixels they cross, on average,
            // and how many there are.
            let change = |img: &ColorImage| {
                let d: Vec<f32> = img.pixels.iter().zip(&plain.pixels).map(|(a, b)| (luma(*a) - luma(*b)).abs()).filter(|&d| d > 0.5).collect();
                (d.iter().sum::<f32>() / d.len().max(1) as f32, d.len())
            };
            let shots = [render(true, before), render(true, after), render(true, ContourStyle { white: true, ..after }), render(true, ContourStyle { smooth: true, ..after })];
            let (old, _) = change(&shots[0]);
            let (_, lines) = change(&shots[1]);
            // The main lines alone, the fine ones being fainter on purpose.
            let main = |c: ContourStyle| change(&render(true, ContourStyle { fine: false, ..c })).0;
            let (new, white, smooth) = (main(after), main(ContourStyle { white: true, ..after }), main(ContourStyle { smooth: true, ..after }));
            assert!(new > 2.5 * old, "lod {lod}: the lines change their pixels by {new:.1} against {old:.1} before");
            assert!(white > 2.0 * old && smooth > 1.5 * old, "lod {lod}: white {white:.1}, smooth {smooth:.1} against {old:.1}");
            let share = lines as f32 / plain.pixels.len() as f32;
            assert!((0.04..0.6).contains(&share), "lod {lod}: lines over {:.0} % of the map", share * 100.0);
            // Side by side, with a gap.
            let (wd, ht) = (plain.width(), plain.height());
            let sw = wd * 4 + 24;
            let mut strip = ColorImage::new([sw, ht], vec![Color32::from_gray(40); sw * ht]);
            for (k, img) in shots.iter().enumerate() {
                for y in 0..ht {
                    for x in 0..wd {
                        strip.pixels[y * sw + k * (wd + 8) + x] = img.pixels[y * wd + x];
                    }
                }
            }
            save(&format!("map-contours-lod{lod}-before-black-white-smooth.png"), &strip);
        }
        // On dark ground (the Relief mode's shadows, deep water), black
        // lines still show at full strength, white ones at least as well.
        let dark = |contour: ContourStyle| render_region(dim, &w.registry, 63.0, MapStyle { mode: MapMode::Relief, contours: true, contour, light: 6, ..MapStyle::default() }, 0, -256, -256, 4, 4);
        save("map-contours-relief-white.png", &dark(ContourStyle { white: true, ..after }));
    }

    #[test]
    fn colour_ramps_are_continuous() {
        let mut prev = height_color(-200.0, 63.0);
        for h in -199..400 {
            let c = height_color(h as f32, 63.0);
            let jump = (0..3).map(|i| (c[i] as i32 - prev[i] as i32).abs()).max().unwrap();
            // The shoreline is the one intended discontinuity.
            if h != 64 {
                assert!(jump <= 12, "jump of {jump} at {h}");
            }
            prev = c;
        }
        assert_eq!(slope_color(0.0), [70, 168, 88]);
        assert_eq!(slope_color(90.0), [86, 26, 70]);
    }

    #[test]
    fn the_light_can_turn() {
        let nw = light_vector(DEFAULT_LIGHT);
        assert!((nw[0] + 0.5).abs() < 1e-6 && (nw[2] + 0.5).abs() < 1e-6);
        let south = light_vector(8);
        assert!(south[0].abs() < 1e-6 && (south[2] - std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-6);
        // A slope facing north is lit from the north and dark from the south.
        let (dx, dz) = (0.0, 1.0);
        assert!(hillshade(dx, dz, light_vector(0)) > 1.0);
        assert!(hillshade(dx, dz, light_vector(8)) < 1.0);
        assert_eq!(hillshade(0.0, 0.0, south), 1.0);
    }

    #[test]
    fn chunk_keys() {
        assert_eq!(ChunkKey::of_tile(TilePos::new(-1, 5), 0), ChunkKey { lod: 0, x: -1, z: 5 });
        assert_eq!(ChunkKey::of_tile(TilePos::new(-1, 5), 2), ChunkKey { lod: 2, x: -1, z: 1 });
        assert_eq!(ChunkKey::of_tile(TilePos::new(-4, -5), 2), ChunkKey { lod: 2, x: -1, z: -2 });
        let k = ChunkKey { lod: 3, x: -2, z: 1 };
        assert_eq!(k.blocks(), 1024);
        assert_eq!(k.origin(), (-2048, 1024));
        assert_eq!(k.parent(), ChunkKey { lod: 4, x: -1, z: 0 });
    }

    /// What reading a huge map's tiles for the map view costs, one thread
    /// (MASSIF_HUGE_WORLD: a .massif): a summary and a grid of columns a
    /// tile, best of three over tiles spread over the map.
    #[test]
    fn reading_a_huge_map() {
        let Some(path) = std::env::var_os("MASSIF_HUGE_WORLD") else { return };
        let world = massif_format::load(std::path::Path::new(&path)).unwrap();
        let dim = &world.dims[0];
        let tiles: Vec<TilePos> = dim.ground().positions().step_by(97).take(500).collect();
        let time = |f: &dyn Fn(TilePos)| {
            (0..3)
                .map(|_| {
                    let t = Instant::now();
                    for &p in &tiles {
                        f(p);
                    }
                    t.elapsed().as_secs_f64() * 1000.0 / tiles.len() as f64
                })
                .fold(f64::MAX, f64::min)
        };
        eprintln!("{} tiles: summary {:.3} ms a tile", tiles.len(), time(&|p| drop(Summary::build(dim, p, SUMMARY_SIZE))));
        eprintln!("grid {:.3} ms a tile", time(&|p| drop(SurfaceGrid::build(dim, p))));
        eprintln!("decode only {:.3} ms a tile", time(&|p| drop(TileStack::new(dim, p, false))));
        // A chunk's image, from column data already read.
        for (smooth, lod) in [false, true].into_iter().flat_map(|s| [0u8, 1, 2, 4].map(|l| (s, l))) {
            let style = MapStyle { contours: true, smooth, ..MapStyle::default() };
            let colorizer = Colorizer::new(&world.registry, style, world.meta.sea_level as f32);
            let key = ChunkKey::of_tile(tiles[tiles.len() / 2], lod);
            let mut needed = HashSet::new();
            key.needed_tiles(&mut needed);
            let grids = needed.iter().map(|&t| (t, GridEntry { grid: SurfaceGrid::build(dim, t).map(Arc::new), used: 0 })).collect();
            let summaries = needed.iter().map(|&t| (t, SummaryEntry { summary: Summary::build(dim, t, summary_size(lod)).map(Arc::new), used: 0 })).collect();
            let sources = Sources { grids: &grids, summaries: &summaries };
            let best = (0..5)
                .map(|_| {
                    let t = Instant::now();
                    drop(build_chunk(key, &sources, &colorizer));
                    t.elapsed().as_secs_f64() * 1000.0
                })
                .fold(f64::MAX, f64::min);
            eprintln!("chunk at lod {lod}{}: {best:.3} ms", if smooth { ", smooth" } else { "" });
            let part = |f: &dyn Fn(&mut [Color32])| {
                (0..5)
                    .map(|_| {
                        let mut pixels = vec![Color32::BLACK; CHUNK_PX * CHUNK_PX];
                        let t = Instant::now();
                        f(&mut pixels);
                        t.elapsed().as_secs_f64() * 1000.0
                    })
                    .fold(f64::MAX, f64::min)
            };
            eprintln!("  of which the objects {:.3} ms, the structures {:.3} ms", part(&|p| draw_objects(key, &sources, &colorizer, p)), part(&|p| draw_structures(key, &sources, &colorizer, p)));
            if !smooth && (1..=STEP_LODS).contains(&lod) {
                let best = (0..20)
                    .map(|_| {
                        let t = Instant::now();
                        drop(block_step_shades(key, &sources, colorizer.light));
                        t.elapsed().as_secs_f64() * 1000.0
                    })
                    .fold(f64::MAX, f64::min);
                eprintln!("  of which the block steps: {best:.3} ms");
            }
        }
    }

    /// The huge map (MASSIF_HUGE_WORLD) at every coarse level of detail,
    /// around its middle, in every mode, saved to MASSIF_SNAPSHOT_DIR to
    /// compare renders before and after a change.
    #[test]
    fn a_huge_map_at_every_level() {
        let Some(path) = std::env::var_os("MASSIF_HUGE_WORLD") else { return };
        let world = massif_format::load(std::path::Path::new(&path)).unwrap();
        let dim = &world.dims[0];
        let (lo, hi) = dim.bounds().unwrap();
        let mid = ((lo.x + hi.x) / 2 * 128, (lo.z + hi.z) / 2 * 128);
        for mode in MapMode::ALL {
            for lod in 0..=8u8 {
                let style = MapStyle { mode, ..MapStyle::default() };
                let n = 2;
                let span = (CHUNK_PX << lod) as i32;
                let image = render_region(dim, &world.registry, world.meta.sea_level as f32, style, lod, mid.0 - span, mid.1 - span, n, n);
                save(&format!("huge-{mode:?}-lod{lod}.png"), &image);
            }
        }
    }

    /// The objects of an image of the map, found from the tiles each layer
    /// is painted in, are the very ones of every square of every layer: a
    /// layer of 120 objects, a sub-canopy one, one painted nowhere, and an
    /// object wide enough to reach over its neighbours, at the levels the
    /// map draws objects at.
    #[test]
    fn objects_found_by_tile_are_those_of_every_square() {
        use massif_core::objects::{ObjectDef, ObjectLayerDef, Placement};
        let mut w = generate(&GenParams { tiles_x: 4, tiles_z: 4, seed: 9, ..GenParams::default() });
        for h in 0..120u16 {
            w.registry.objects.push(ObjectDef::new(&format!("pole {h}"), [1, 2 + h % 9, 1], vec!["minecraft:air".into(), "minecraft:oak_log[axis=y]".into()], vec![1; (2 + h % 9) as usize]));
        }
        let wide = w.registry.objects.len() as u32;
        w.registry.objects.push(ObjectDef::new("wide", [41, 1, 41], vec!["minecraft:air".into(), "minecraft:oak_leaves".into()], vec![1; 41 * 41]));
        let mut forest = ObjectLayerDef::new("Forest", &(0..120).collect::<Vec<u32>>(), &w.registry);
        (forest.soil_only, forest.density, forest.spacing) = (false, 0.7, 3);
        forest.objects.push((wide, 1));
        let forest = w.registry.add_object_layer(forest);
        let mut hazel = ObjectLayerDef::new("Hazel", &[1, 2], &w.registry);
        (hazel.soil_only, hazel.density, hazel.spacing, hazel.understory) = (false, 1.0, 2, true);
        let hazel = w.registry.add_object_layer(hazel);
        let mut none = ObjectLayerDef::new("Nowhere", &[3], &w.registry);
        none.soil_only = false;
        w.registry.add_object_layer(none);
        let mut h = History::default();
        h.begin("forest", 0);
        {
            let mut e = h.edit(&mut w, 0);
            let brush = |r: f32| Brush { radius: r, profile: Profile::Constant, strength: 1.0, ..Brush::default() };
            ops::paint_objects(&mut e, &brush(150.0), -80.0, -60.0, forest, 1);
            ops::paint_understory(&mut e, &brush(90.0), 70.0, 50.0, hazel, 2);
        }
        h.commit();
        let dim = &w.dims[0];
        let grids: HashMap<TilePos, GridEntry> = dim.ground().positions().map(|t| (t, GridEntry { grid: SurfaceGrid::build(dim, t).map(Arc::new), used: 0 })).collect();
        let summaries = HashMap::new();
        let sources = Sources { grids: &grids, summaries: &summaries };
        let colorizer = Colorizer::new(&w.registry, MapStyle::default(), w.meta.sea_level as f32);
        // Every square of every layer, as the map went before.
        let every_square = |key: ChunkKey| -> Vec<Placement> {
            let reg = &w.registry;
            let (x0, z0) = key.origin();
            let span = key.blocks();
            let reach = massif_core::objects::max_reach(reg) as i64;
            let seed = colorizer.style.seed as u64;
            let mut placed = Vec::new();
            for (k, layer) in reg.object_layers.iter().enumerate() {
                if layer.removed || layer.hidden || layer.objects.is_empty() {
                    continue;
                }
                let n = k as u16 + 1;
                let classes = layer.size_classes(reg);
                let s = layer.spacing.max(1) as i64;
                for j in (z0 - reach).div_euclid(s)..=(z0 + span + reach).div_euclid(s) {
                    for i in (x0 - reach).div_euclid(s)..=(x0 + span + reach).div_euclid(s) {
                        let Some(c) = layer.candidate(seed, n, i as i32, j as i32) else { continue };
                        let Some(def) = reg.objects.get(c.object as usize) else { continue };
                        let r = def.reach() as i64;
                        if (c.x as i64) + r < x0 || (c.x as i64) - r >= x0 + span || (c.z as i64) + r < z0 || (c.z as i64) - r >= z0 + span {
                            continue;
                        }
                        let at = sources.sample(0, c.x, c.z);
                        let under = at.understory == n;
                        if at.is_empty() || (at.objects != n && !under) {
                            continue;
                        }
                        let wet = at.water_depth() > 0.0;
                        if wet != layer.underwater || (wet && colorizer.style.lava) || (layer.soil_only && !colorizer.soil.get(at.terrain as usize).copied().unwrap_or(false)) {
                            continue;
                        }
                        let object = match at.size {
                            0 => c.object,
                            size => match layer.pick(c.pick, size as u16, &classes) {
                                Some(o) if reg.objects.get(o as usize).is_some() => o,
                                _ => continue,
                            },
                        };
                        placed.push(Placement { layer: n, object, x: c.x, y: 0, z: c.z, turn: c.turn, mirror: c.mirror, under });
                    }
                }
            }
            placed.sort_unstable_by_key(|p| (!p.under, p.layer, p.x, p.z));
            placed
        };
        let (lo, hi) = dim.bounds().unwrap();
        let mut seen = (0, 0);
        for lod in 0..=2u8 {
            let mut keys: Vec<ChunkKey> = (lo.z..=hi.z).flat_map(|z| (lo.x..=hi.x).map(move |x| ChunkKey::of_tile(TilePos::new(x, z), lod))).collect();
            keys.dedup();
            for key in keys {
                let quick = chunk_objects(key, &sources, &colorizer);
                assert_eq!(quick, every_square(key), "lod {lod}, chunk {key:?}");
                seen.0 += quick.iter().filter(|p| !p.under).count();
                seen.1 += quick.iter().filter(|p| p.under).count();
            }
        }
        assert!(seen.0 > 1000 && seen.1 > 100, "objects drawn: {seen:?}");
    }

    /// The Height, Slope and Relief views are clean of what stands on the
    /// ground: the trees of an object layer (a Forest node's, grown by
    /// Apply) are drawn over the Terrain, Biome and True Colour views only.
    /// With MASSIF_SNAPSHOT_DIR, renders the Slope view of a forest
    /// (analysis-slope-after.png) and, for comparison, the same with the
    /// trees laid over it as they were drawn before
    /// (analysis-slope-before.png: the pixels the trees change in the
    /// Terrain view, copied over).
    /// Lily pads painted over a pond and the land beside it show over the
    /// water, one by one, and nowhere on the land; rendered to
    /// MASSIF_SNAPSHOT_DIR (map-lily-pads-*.png).
    #[test]
    fn floating_covers_show_over_the_water() {
        let mut w = generate(&GenParams { tiles_x: 2, tiles_z: 2, seed: 3, ..GenParams::default() });
        let lily = massif_core::packs::PLANT_PRESETS.iter().find(|p| p.name == "Lily pads").unwrap().install(&mut w.registry);
        w.registry.covers[lily as usize - 1].density = 0.35;
        let (grass, sand) = (w.registry.terrain_by_name("Grass").unwrap(), w.registry.terrain_by_name("Sand").unwrap());
        let pond = |x: i32, z: i32| (-100..-28).contains(&x) && (-100..-28).contains(&z);
        let painted = |x: i32, z: i32| (-90..-10).contains(&x) && (-90..-40).contains(&z);
        for pos in w.dims[0].ground().positions().collect::<Vec<_>>() {
            let (ox, oz) = pos.origin();
            let t = w.dims[0].ground_mut().tile_mut(pos).unwrap();
            for i in 0..massif_core::TILE_AREA {
                let (x, z) = (ox + (i % 128) as i32, oz + (i / 128) as i32);
                t.top.set(i, if pond(x, z) { 60.0 } else { 66.0 });
                t.fluid.set(i, if pond(x, z) { 64 } else { massif_core::NO_FLUID });
                t.terrain.set(i, if pond(x, z) { sand.0 } else { grass.0 });
                t.cover.set(i, if painted(x, z) { lily } else { 0 });
                t.objects.set(i, 0);
            }
        }
        let dim = &w.dims[0];
        let grids: HashMap<TilePos, GridEntry> = dim.ground().positions().map(|t| (t, GridEntry { grid: SurfaceGrid::build(dim, t).map(Arc::new), used: 0 })).collect();
        let summaries = HashMap::new();
        let sources = Sources { grids: &grids, summaries: &summaries };
        let key = ChunkKey::of_tile(TilePos::new(-1, -1), 0);
        let image = |reg: &Registry, mode: MapMode| build_chunk(key, &sources, &Colorizer::new(reg, MapStyle { mode, ..MapStyle::default() }, w.meta.sea_level as f32));
        let mut bare = w.registry.clone();
        bare.covers[lily as usize - 1].hidden = true;
        for mode in [MapMode::Terrain, MapMode::TrueColour] {
            // True colour follows the game's blocks read, which other tests
            // note at any time (and note back): both pictures made with the
            // same.
            let (with, without) = loop {
                let noted = crate::true_color::noted();
                let pair = (image(&w.registry, mode), image(&bare, mode));
                if crate::true_color::noted() == noted {
                    break pair;
                }
            };
            let side = with.size[0];
            let block = |k: usize| (-128 + (k % side * 128 / side) as i32, -128 + (k / side * 128 / side) as i32);
            let changed: Vec<(i32, i32)> = with.pixels.iter().zip(&without.pixels).enumerate().filter(|(_, (p, q))| p != q).map(|(k, _)| block(k)).collect();
            // Over the water, about a third of it; never on the land.
            assert!(changed.len() > side * side / 20, "{mode:?}: {} pixels", changed.len());
            assert!(changed.iter().all(|&(x, z)| pond(x, z) && painted(x, z)), "{mode:?}");
            if let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(std::path::PathBuf::from) {
                let rgba: Vec<u8> = with.pixels.iter().flat_map(|c| c.to_array()).collect();
                let img = image::RgbaImage::from_raw(side as u32, with.size[1] as u32, rgba).unwrap();
                let big = image::imageops::resize(&img, side as u32 * 4, with.size[1] as u32 * 4, image::imageops::FilterType::Nearest);
                big.save(dir.join(format!("map-lily-pads-{mode:?}.png"))).unwrap();
            }
        }
    }

    /// Reeds of land and water painted over a shore, a shelf one block deep
    /// and a pond four deep show on the shore and over the shelf's water,
    /// never over the deep water; rendered to MASSIF_SNAPSHOT_DIR
    /// (map-reeds-*.png).
    #[test]
    fn plants_of_land_and_water_show_in_the_shallows() {
        let mut w = generate(&GenParams { tiles_x: 2, tiles_z: 2, seed: 3, ..GenParams::default() });
        let mut def = massif_core::registry::CoverDef::new("Reeds", [230, 200, 40], &[("conquest:reeds", 1)], 0.6);
        (def.soil_only, def.underwater, def.on_land, def.opacity) = (false, true, true, 1.0);
        let reeds = w.registry.add_cover(def);
        let (grass, sand) = (w.registry.terrain_by_name("Grass").unwrap(), w.registry.terrain_by_name("Sand").unwrap());
        let pond = |x: i32, z: i32| (-100..-28).contains(&x) && (-100..-28).contains(&z);
        let shelf = |x: i32, z: i32| pond(x, z) && x >= -44;
        let painted = |x: i32, z: i32| (-70..-10).contains(&x) && (-90..-40).contains(&z);
        for pos in w.dims[0].ground().positions().collect::<Vec<_>>() {
            let (ox, oz) = pos.origin();
            let t = w.dims[0].ground_mut().tile_mut(pos).unwrap();
            for i in 0..massif_core::TILE_AREA {
                let (x, z) = (ox + (i % 128) as i32, oz + (i / 128) as i32);
                t.top.set(i, if shelf(x, z) { 63.0 } else if pond(x, z) { 60.0 } else { 66.0 });
                t.fluid.set(i, if pond(x, z) { 64 } else { massif_core::NO_FLUID });
                t.terrain.set(i, if pond(x, z) { sand.0 } else { grass.0 });
                t.cover.set(i, if painted(x, z) { reeds } else { 0 });
                t.objects.set(i, 0);
            }
        }
        let dim = &w.dims[0];
        let grids: HashMap<TilePos, GridEntry> = dim.ground().positions().map(|t| (t, GridEntry { grid: SurfaceGrid::build(dim, t).map(Arc::new), used: 0 })).collect();
        let summaries = HashMap::new();
        let sources = Sources { grids: &grids, summaries: &summaries };
        let key = ChunkKey::of_tile(TilePos::new(-1, -1), 0);
        let image = |reg: &Registry| build_chunk(key, &sources, &Colorizer::new(reg, MapStyle { mode: MapMode::Terrain, ..MapStyle::default() }, w.meta.sea_level as f32));
        let mut bare = w.registry.clone();
        bare.covers[reeds as usize - 1].hidden = true;
        let (with, without) = (image(&w.registry), image(&bare));
        let side = with.size[0];
        let block = |k: usize| (-128 + (k % side * 128 / side) as i32, -128 + (k / side * 128 / side) as i32);
        let changed: Vec<(i32, i32)> = with.pixels.iter().zip(&without.pixels).enumerate().filter(|(_, (p, q))| p != q).map(|(k, _)| block(k)).collect();
        assert!(changed.iter().all(|&(x, z)| painted(x, z) && (!pond(x, z) || shelf(x, z))), "over the deep water");
        assert!(changed.iter().filter(|&&(x, z)| shelf(x, z)).count() > 50 && changed.iter().filter(|&&(x, z)| !pond(x, z)).count() > 50);
        if let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(std::path::PathBuf::from) {
            let rgba: Vec<u8> = with.pixels.iter().flat_map(|c| c.to_array()).collect();
            let img = image::RgbaImage::from_raw(side as u32, with.size[1] as u32, rgba).unwrap();
            image::imageops::resize(&img, side as u32 * 4, with.size[1] as u32 * 4, image::imageops::FilterType::Nearest).save(dir.join("map-reeds.png")).unwrap();
        }
    }

    #[test]
    fn analysis_views_hide_the_objects() {
        use massif_core::objects::{ObjectDef, ObjectLayerDef};
        let mut w = generate(&GenParams { tiles_x: 4, tiles_z: 4, seed: 9, ..GenParams::default() });
        let tree = w.registry.objects.len() as u32;
        w.registry.objects.push(ObjectDef::new("tree", [5, 1, 5], vec!["minecraft:air".into(), "minecraft:oak_leaves".into()], vec![1; 25]));
        let mut forest = ObjectLayerDef::new("Forest · Oak", &[tree], &w.registry);
        (forest.soil_only, forest.density, forest.spacing) = (false, 0.8, 6);
        let forest = w.registry.add_object_layer(forest);
        let mut h = History::default();
        h.begin("forest", 0);
        {
            let mut e = h.edit(&mut w, 0);
            let brush = Brush { radius: 400.0, profile: Profile::Constant, strength: 1.0, ..Brush::default() };
            ops::paint_objects(&mut e, &brush, 0.0, 0.0, forest, 1);
        }
        h.commit();
        let dim = &w.dims[0];
        let grids: HashMap<TilePos, GridEntry> = dim.ground().positions().map(|t| (t, GridEntry { grid: SurfaceGrid::build(dim, t).map(Arc::new), used: 0 })).collect();
        let summaries = HashMap::new();
        let sources = Sources { grids: &grids, summaries: &summaries };
        let key = ChunkKey::of_tile(TilePos::new(0, 0), 0);
        let image = |mode: MapMode, objects: bool| {
            let colorizer = Colorizer::new(&w.registry, MapStyle { mode, objects, ..MapStyle::default() }, w.meta.sea_level as f32);
            build_chunk(key, &sources, &colorizer)
        };
        let changed = |a: &ColorImage, b: &ColorImage| a.pixels.iter().zip(&b.pixels).filter(|(p, q)| p != q).count();
        for mode in MapMode::ALL {
            let n = changed(&image(mode, true), &image(mode, false));
            if mode.is_analysis() {
                assert_eq!(n, 0, "{mode:?} draws the trees");
            } else if mode != MapMode::TrueColour {
                assert!(n > 100, "{mode:?} draws no trees: {n}");
            }
        }
        // Neither the map bar's Objects button nor a Decor tool brings them
        // back there.
        for mode in MapMode::ALL {
            let mut view = crate::map_view::MapView::default();
            (view.mode, view.objects) = (mode, Some(true));
            assert_eq!(view.objects_shown(crate::tools::Tool::Objects), !mode.is_analysis(), "{mode:?}");
            // Turned off, the button hides them whatever the tool and the
            // view: with the Objects tool in hand, in True Colour (the user
            // turned the trees off and they stayed).
            view.objects = Some(false);
            assert!(!view.objects_shown(crate::tools::Tool::Objects) && !view.objects_shown(crate::tools::Tool::Pan), "{mode:?}");
            view.objects = None;
            assert_eq!(view.objects_shown(crate::tools::Tool::Objects), !mode.is_analysis(), "automatic, {mode:?}");
        }
        if let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(std::path::PathBuf::from) {
            let save = |img: &ColorImage, name: &str| {
                let rgba: Vec<u8> = img.pixels.iter().flat_map(|c| c.to_array()).collect();
                image::RgbaImage::from_raw(img.size[0] as u32, img.size[1] as u32, rgba).unwrap().save(dir.join(format!("analysis-{name}.png"))).unwrap();
            };
            let (with, without) = (image(MapMode::Terrain, true), image(MapMode::Terrain, false));
            let after = image(MapMode::Slope, true);
            let mut before = after.clone();
            for (k, p) in before.pixels.iter_mut().enumerate() {
                if with.pixels[k] != without.pixels[k] {
                    *p = with.pixels[k];
                }
            }
            save(&before, "slope-before");
            save(&after, "slope-after");
            save(&with, "terrain");
            // The Objects tool in hand, the map bar's Objects button off:
            // the trees stayed (before), they go (after).
            let mut view = crate::map_view::MapView::default();
            save(&image(MapMode::Terrain, view.objects_shown(crate::tools::Tool::Objects)), "objects-off-before");
            view.objects = Some(false);
            save(&image(MapMode::Terrain, view.objects_shown(crate::tools::Tool::Objects)), "objects-off-after");
        }
    }

    /// A brush held in place redraws every part of the map under it, not
    /// only those nearest the middle of the view: each frame marks them all
    /// out of date again, and a frame's time draws only some, so those
    /// waiting longest go first. Before, the ones farthest from the middle
    /// of the view stayed as they were for as long as the brush was held,
    /// squares of the land of before inside the brush.
    #[test]
    fn a_held_brush_redraws_everything_under_it() {
        let mut w = generate(&GenParams {
            tiles_x: 16,
            tiles_z: 16,
            landform: Landform::Mountains,
            seed: 5,
            ..GenParams::default()
        });
        let ctx = egui::Context::default();
        let style = MapStyle::default();
        // The whole map at lod 1, nearest the middle of the view first.
        let lod = 1;
        let (lo, hi) = w.dims[0].bounds().expect("a map");
        let mut keys: Vec<ChunkKey> = (lo.z >> lod..=hi.z >> lod).flat_map(|z| (lo.x >> lod..=hi.x >> lod).map(move |x| ChunkKey { lod, x, z })).collect();
        keys.sort_by_key(|k| (k.x * 2 + 1).pow(2) + (k.z * 2 + 1).pow(2));
        let mut cache = MapCache::default();
        while cache.update(&ctx, &w.dims[0], &w.registry, 63.0, style, &keys, Duration::from_secs(1)) {}
        w.dims[0].levels[0].take_dirty();
        let brush = Brush {
            shape: BrushShape::Circle,
            radius: 506.0,
            profile: Profile::Sine,
            strength: 1.0,
            rotation: 0.0,
            mask: None,
            filter: None,
            repeat: 1.0,
        };
        // Held off the middle, a frame's time drawing one batch at most.
        let (cx, cz) = (380.0, 250.0);
        let under: Vec<ChunkKey> = keys.iter().copied().filter(|k| BlockRect::around(cx, cz, 506.0).tiles().any(|t| ChunkKey::of_tile(t, lod) == *k)).collect();
        assert!(under.len() > BATCH_CHUNKS * 2, "more than a frame draws: {}", under.len());
        let mut hist = History::default();
        hist.begin("raise", 0);
        let frames = 40;
        let mut drawn = HashMap::new();
        for frame in 0..frames {
            ops::raise(&mut hist.edit(&mut w, 0), &brush, cx, cz, 0.2, Surface::Top);
            let dirty = w.dims[0].levels[0].take_dirty();
            cache.invalidate(&dirty);
            cache.update(&ctx, &w.dims[0], &w.registry, 63.0, style, &keys, Duration::from_nanos(1));
            for k in &under {
                if cache.is_ready(style, *k) {
                    drawn.insert(*k, frame);
                }
            }
        }
        hist.commit();
        let late: Vec<_> = under.iter().filter(|k| drawn.get(k).is_none_or(|&f| f + 3 * under.len().div_ceil(BATCH_CHUNKS) < frames)).collect();
        assert!(late.is_empty(), "{} of {} parts under the brush not redrawn lately: {late:?}", late.len(), under.len());
    }

    /// A map (MASSIF_CLOSE_WORLD) close up, at the block MASSIF_CLOSE_AT
    /// (`x,z`, its middle by default), at the four finest levels of detail,
    /// with block steps and smooth, saved to MASSIF_SNAPSHOT_DIR.
    #[test]
    fn a_map_close_up() {
        let Some(path) = std::env::var_os("MASSIF_CLOSE_WORLD") else { return };
        let world = massif_format::load(std::path::Path::new(&path)).unwrap();
        let dim = &world.dims[0];
        let (lo, hi) = dim.bounds().unwrap();
        let at = std::env::var("MASSIF_CLOSE_AT").ok().and_then(|v| v.split_once(',').map(|(x, z)| (x.trim().parse().unwrap(), z.trim().parse().unwrap())));
        let (x, z) = at.unwrap_or(((lo.x + hi.x) / 2 * 128, (lo.z + hi.z) / 2 * 128));
        // The whole map, a texel per 32 blocks, to find a place.
        let (x0, z0) = (lo.x * 128, lo.z * 128);
        let n = |a: i32, b: i32| ((b - a + 1) as usize * 128).div_ceil(CHUNK_PX << 5) as i32;
        eprintln!("map from {x0},{z0}, 32 blocks a pixel");
        save("close-whole.png", &render_region(dim, &world.registry, world.meta.sea_level as f32, MapStyle::default(), 5, x0, z0, n(lo.x, hi.x), n(lo.z, hi.z)));
        for smooth in [false, true] {
            for lod in 0..=3u8 {
                let style = MapStyle { contours: true, smooth, ..MapStyle::default() };
                let span = (CHUNK_PX << lod) as i32;
                let image = render_region(dim, &world.registry, world.meta.sea_level as f32, style, lod, x - span, z - span, 2, 2);
                save(&format!("close-{}-lod{lod}.png", if smooth { "smooth" } else { "steps" }), &image);
                if lod == 0 {
                    // The middle, 8 pixels a block, as the map close up.
                    let (n, k) = (64, 8);
                    let pixels = (0..n * k * n * k).map(|p| image.pixels[(96 + p / (n * k) / k) * 256 + 96 + p % (n * k) / k]).collect();
                    save(&format!("close-{}-zoomed.png", if smooth { "smooth" } else { "steps" }), &ColorImage::new([n * k, n * k], pixels));
                }
            }
        }
    }

    /// A chunk whose tiles are read over several batches while the grids
    /// kept are few: the grids it found read already used to be dropped
    /// between two batches, and the chunk drawn with holes there, black
    /// on the map (seen zoomed out on a 4096 × 4096 map) and kept so. It
    /// is now drawn whole, as without any cache.
    #[test]
    fn a_chunk_read_in_several_batches_has_no_holes() {
        let w = generate(&GenParams { tiles_x: 8, tiles_z: 8, landform: Landform::Islands, seed: 5, ..GenParams::default() });
        let dim = &w.dims[0];
        let (lo, hi) = dim.bounds().unwrap();
        let middle = TilePos::new((lo.x + hi.x) / 2, (lo.z + hi.z) / 2);
        let (fine, coarse) = (ChunkKey::of_tile(middle, 1), ChunkKey::of_tile(middle, 2));
        let style = MapStyle::default();
        // One thread: four grids a batch.
        let pool = rayon::ThreadPoolBuilder::new().num_threads(1).build().unwrap();
        let ctx = egui::Context::default();
        let mut cache = MapCache { max_grids: 18, ..MapCache::default() };
        cache.sync_generation(1);
        let mut images: HashMap<egui::TextureId, Arc<ColorImage>> = HashMap::new();
        pool.install(|| {
            // First the tiles around the middle; then, in one update, a
            // chunk all of whose tiles are read (drawn in the first batch,
            // after which the grids are trimmed) and one that needs more.
            for wanted in [vec![fine], vec![ChunkKey::of_tile(middle, 0), coarse]] {
                let mut out = ctx.run_pass(egui::RawInput::default(), |ctx| {
                    while cache.update(ctx, dim, &w.registry, 63.0, style, &wanted, Duration::from_secs(30)) {}
                });
                for (id, deltas) in &out.textures_delta.set {
                    for delta in deltas {
                        let egui::ImageData::Color(image) = &delta.image;
                        images.insert(*id, image.clone());
                    }
                }
                out.textures_delta.clear();
            }
        });
        assert!(cache.is_ready(style, coarse));
        let id = cache.texture(style, coarse).unwrap().id();
        let (x0, z0) = coarse.origin();
        let whole = render_region(dim, &w.registry, 63.0, style, 2, x0 as i32, z0 as i32, 1, 1);
        let drawn = &images[&id];
        let holes = drawn.pixels.iter().zip(&whole.pixels).filter(|(a, b)| a.a() == 0 && b.a() != 0).count();
        assert_eq!(holes, 0, "texels left empty in the chunk");
        assert!(drawn.pixels == whole.pixels, "the chunk as drawn without a cache");
    }
}
