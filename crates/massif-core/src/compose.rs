//! Composition of the level stack into columns.
//!
//! For one column the stack resolves to a short, sorted list of solid
//! [`Span`]s — a run-length encoding of the column along Y — plus the
//! intervals filled with fluid. The exporter turns spans into blocks, the 3D
//! preview turns them into faces, the map shows the topmost one.

use crate::coords::TilePos;
use crate::level::{Level, LevelKind, TileRef};
use crate::registry::{BiomeId, BlockId, Registry, TerrainId};
use crate::tile::{NO_FLUID, Tile};
use crate::world::Dimension;

/// Block Y just above a surface of elevation `h` (round half up).
#[inline]
pub fn block_top(h: f32) -> i32 {
    (h + 0.5).floor() as i32
}

/// A vertical run of solid blocks: `y0 <= y < y1`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Span {
    pub y0: i32,
    pub y1: i32,
    /// Terrain recipe applied downward from `y1`.
    pub terrain: TerrainId,
    /// Continuous elevation of the upper surface (for shading).
    pub top: f32,
}

struct Layer<'a> {
    kind: LevelKind,
    index: usize,
    tile: TileRef<'a>,
}

/// How much of the caves of its cave layers (see [`crate::caves`]) a stack
/// composes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Caves {
    /// Every cave, with its water and lava.
    All,
    /// Only those open to the sky: what shows from above, at the cost of
    /// working out the caves of a tile only where they may open.
    Openings,
    /// None: the ground as if no cave layer were painted.
    Hidden,
}

/// Every level's tile at one tile position, ready to compose columns.
pub struct TileStack<'a> {
    pub min_y: i32,
    pub max_y: i32,
    layers: Vec<Layer<'a>>,
    /// Sculpted chunks over the tile, per column of chunks.
    sculpt: Option<Vec<Vec<(i32, &'a crate::voxel::VoxelChunk)>>>,
    /// The dimension it was gathered from, to ask what is painted on the
    /// ground of the tiles around it (see [`TileStack::ground_layers_at`]).
    around: Option<&'a Dimension>,
    /// The caves of the tile's cave layers, and how many of them count.
    caves: Option<std::sync::Arc<crate::caves::TileCaves>>,
    cave_view: Caves,
    pos: TilePos,
    /// The top blocks of the ground just past each side of the tile (west,
    /// east, north, south), read once from the tiles around (see
    /// [`TileStack::steep_floor`]).
    edges: std::sync::OnceLock<[Box<[i32; 128]>; 4]>,
}

impl<'a> TileStack<'a> {
    /// Gather the tiles at `pos`. Returns `None` where the map has no ground
    /// tile. Hidden levels are skipped unless `include_hidden` is set.
    pub fn new(dim: &'a Dimension, pos: TilePos, include_hidden: bool) -> Option<Self> {
        Self::new_with(dim, pos, |_, level| level.visible || include_hidden)
    }

    /// [`TileStack::new`] with only the levels `keep` accepts (given their
    /// index and the level); the ground is always there.
    pub fn new_with(dim: &'a Dimension, pos: TilePos, keep: impl Fn(usize, &Level) -> bool) -> Option<Self> {
        Self::new_seen(dim, pos, Caves::All, keep)
    }

    /// The stack at `pos` as it shows from above: its caves only where
    /// they open to the sky (see [`Caves::Openings`]).
    pub fn from_above(dim: &'a Dimension, pos: TilePos, include_hidden: bool) -> Option<Self> {
        Self::new_seen(dim, pos, Caves::Openings, |_, level| level.visible || include_hidden)
    }

    /// [`TileStack::new_with`], with `caves` of the caves.
    pub fn new_seen(dim: &'a Dimension, pos: TilePos, caves: Caves, keep: impl Fn(usize, &Level) -> bool) -> Option<Self> {
        let ground = dim.ground().view(pos)?;
        let mut layers = vec![(0, LevelKind::Ground, ground)];
        for (index, level) in dim.levels.iter().enumerate().skip(1) {
            if keep(index, level)
                && let Some(tile) = level.view(pos)
            {
                layers.push((index, level.kind, tile));
            }
        }
        let mut stack = Self::gather(dim.min_y, dim.max_y, &dim.voxels, pos, layers);
        stack.around = Some(dim);
        stack.set_caves(dim, pos, caves);
        Some(stack)
    }

    /// The dimension it was gathered from, when it was.
    pub fn dimension(&self) -> Option<&'a Dimension> {
        self.around
    }

    /// The object layer, sub-canopy layer and tree size painted on the
    /// ground of column `(x, z)`, anywhere on the map, when the stack was
    /// gathered from a dimension: to space objects across the edges of
    /// tiles. `(0, 0, 0)` where nothing is, or nothing can be known.
    pub fn ground_layers_at(&self, x: i32, z: i32) -> (u16, u16, u16) {
        let Some(tile) = self.around.and_then(|d| d.ground().view(TilePos::containing(x, z))) else { return (0, 0, 0) };
        let cell = crate::coords::local_index(x, z);
        (tile.objects.get(cell), tile.understory.get(cell), tile.sizes.get(cell))
    }

    /// Compose `view` of the caves of `dim`'s cave layers painted over the
    /// stack's tile, at `pos`.
    pub fn set_caves(&mut self, dim: &Dimension, pos: TilePos, view: Caves) {
        let dry = if dim.caves.is_empty() { Vec::new() } else { crate::caves::kept_dry(dim, pos) };
        self.with_cave_layers(&dim.caves, pos, view, &dry);
    }

    /// Compose `view` of the caves of `layers` painted over the stack's
    /// tile, at `pos`, kept off `dry` (see [`crate::caves::kept_dry`]).
    pub fn with_cave_layers(&mut self, layers: &crate::caves::CaveLayers, pos: TilePos, view: Caves, dry: &[crate::caves::CaveBox]) {
        self.cave_view = view;
        let ground = self.ground();
        self.caves = match view {
            Caves::Hidden => None,
            // Only the tiles some layer of which may open to the sky.
            Caves::Openings if !opening_layers(layers, ground) => None,
            _ => crate::caves::tile_caves(layers, ground, pos, self.min_y, self.max_y, dry),
        };
        if view == Caves::Openings && self.caves.as_ref().is_some_and(|c| !c.opens()) {
            self.caves = None;
        }
    }

    /// Leave out what was sculpted in 3D: the stack as the levels and the
    /// caves compose it.
    pub fn without_sculpt(mut self) -> Self {
        self.sculpt = None;
        self
    }

    /// The caves the stack composes, if any.
    pub fn caves(&self) -> Option<&crate::caves::TileCaves> {
        self.caves.as_deref()
    }

    /// Where caves cut the ground of column `cell`: the block over the
    /// ground's top and its terrain, the surface its strata hang from (see
    /// [`crate::pockets::Pockets::column`]). `None` without caves.
    pub fn cave_ground(&self, cell: usize) -> Option<(i32, TerrainId)> {
        let caves = self.caves.as_ref()?;
        if self.cave_view != Caves::All || caves.column(cell).is_empty() {
            return None;
        }
        let ground = self.ground();
        Some((block_top(ground.top.get(cell)).clamp(self.min_y, self.max_y), TerrainId(ground.terrain.get(cell))))
    }

    /// Whether the top of column `cell` is the floor of a cave open to the
    /// sky (nothing grows or stands there).
    fn opened(&self, cell: usize) -> bool {
        self.caves.as_ref().is_some_and(|c| c.column(cell).last().is_some_and(|r| r.y1 as i32 >= block_top(self.ground().top.get(cell))))
    }

    /// Whether the ground of column `(x, z)`, anywhere on the map, holds
    /// tree layer `n` (a sub-canopy one when `under`), stacked or not, and
    /// the tree size asked there (see [`TileStack::ground_layers_at`]).
    pub fn ground_holds_at(&self, x: i32, z: i32, n: u16, under: bool) -> Option<u16> {
        let tile = self.around.and_then(|d| d.ground().view(TilePos::containing(x, z)))?;
        let cell = crate::coords::local_index(x, z);
        let (kind, plane) = if under { (crate::layer_stack::Kind::Understory, tile.understory.get(cell)) } else { (crate::layer_stack::Kind::Objects, tile.objects.get(cell)) };
        (plane == n || tile.stacked.strength(cell, kind, n).is_some()).then(|| tile.sizes.get(cell))
    }

    /// A stack of the given tiles — `(level index, kind, tile)`, the
    /// ground's first, bottom of the stack first — with the chunks sculpted
    /// over `pos`.
    pub fn gather(min_y: i32, max_y: i32, voxels: &'a crate::voxel::VoxelLayer, pos: TilePos, layers: Vec<(usize, LevelKind, TileRef<'a>)>) -> Self {
        debug_assert!(layers.first().is_some_and(|l| l.1 == LevelKind::Ground), "a stack starts with the ground");
        Self {
            min_y,
            max_y,
            layers: layers.into_iter().map(|(index, kind, tile)| Layer { kind, index, tile }).collect(),
            sculpt: crate::voxel::tile_columns(voxels, pos),
            around: None,
            caves: None,
            cave_view: Caves::Hidden,
            pos,
            edges: std::sync::OnceLock::new(),
        }
    }

    /// Cover steep terrain (see [`crate::world::WorldMeta::cover_steep`]):
    /// the top of the ground's lowest column among the four beside column
    /// `cell` (its `y1`), down to which WorldPainter lays the terrain of a
    /// column; `i32::MAX` where none is lower than anything (no ground
    /// there, or nothing known of the tiles around).
    pub fn steep_floor(&self, cell: usize) -> i32 {
        let ground = self.ground();
        let (lx, lz) = (cell % 128, cell / 128);
        let top = |c: usize| block_top(ground.top.get(c)).clamp(self.min_y, self.max_y);
        let edges = self.edges.get_or_init(|| {
            let side = |dx: i32, dz: i32, at: &dyn Fn(usize) -> usize| -> Box<[i32; 128]> {
                let mut out = Box::new([i32::MAX; 128]);
                if let Some(tile) = self.around.and_then(|d| d.ground().view(TilePos::new(self.pos.x + dx, self.pos.z + dz))) {
                    for (i, v) in out.iter_mut().enumerate() {
                        *v = block_top(tile.top.get(at(i))).clamp(self.min_y, self.max_y);
                    }
                }
                out
            };
            [side(-1, 0, &|i| i * 128 + 127), side(1, 0, &|i| i * 128), side(0, -1, &|i| 127 * 128 + i), side(0, 1, &|i| i)]
        });
        let west = if lx > 0 { top(cell - 1) } else { edges[0][lz] };
        let east = if lx < 127 { top(cell + 1) } else { edges[1][lz] };
        let north = if lz > 0 { top(cell - 128) } else { edges[2][lx] };
        let south = if lz < 127 { top(cell + 128) } else { edges[3][lx] };
        west.min(east).min(north).min(south)
    }

    /// How far below its top the terrain of `span`, in column `cell`, goes
    /// on with Cover steep terrain: down to [`TileStack::steep_floor`],
    /// for the ground's top only (not a slab's, nor rock). 0 where it does
    /// not reach past the column's top block.
    pub fn steep_cover(&self, cell: usize, span: &Span) -> u32 {
        if span.terrain == TerrainId::ROCK || span.y1 != block_top(self.ground().top.get(cell)).clamp(self.min_y, self.max_y) {
            return 0;
        }
        (span.y1 - self.steep_floor(cell)).max(0) as u32
    }

    /// The level whose surface is the top of column `cell`, `top` being
    /// its topmost span: a slab's top, the floor a carve opened, or the
    /// ground's. `None` where none is (a top that was sculpted).
    pub fn surface_level(&self, cell: usize, top: &Span) -> Option<usize> {
        let mut found = None;
        for layer in &self.layers {
            let tile = &*layer.tile;
            let on_top = match layer.kind {
                LevelKind::Ground => block_top(tile.top.get(cell)) == top.y1,
                LevelKind::Solid => tile.present(cell) && block_top(tile.top.get(cell)) == top.y1,
                LevelKind::Carve => tile.present(cell) && tile.bottom.as_ref().is_some_and(|b| block_top(b.get(cell)) == top.y1),
            };
            if on_top {
                found = Some(layer.index);
            }
        }
        found
    }

    /// The cover painted on the top of column `cell`, `top` being its
    /// topmost span: that of the level whose surface it is, the ground's
    /// where none is (a top sculpted in 3D).
    pub fn surface_cover(&self, cell: usize, top: &Span) -> u16 {
        if self.is_ground_only() {
            return self.ground().cover.get(cell);
        }
        if self.opened(cell) {
            return 0;
        }
        let level = self.surface_level(cell, top).unwrap_or(0);
        self.layers.iter().find(|l| l.index == level).map_or(0, |l| l.tile.cover.get(cell))
    }

    /// The precise height of the top of column `cell`, `top` being its
    /// topmost span: that of the level whose surface it is, or the span's
    /// top where the level's height is not it (a top sculpted in 3D).
    pub fn surface_height(&self, cell: usize, top: &Span) -> f32 {
        let h = self.surface_tile(cell, top).map_or(top.y1 as f32, |t| t.top.get(cell));
        if block_top(h) == top.y1 { h } else { top.y1 as f32 }
    }

    /// The topmost span of column `cell`, if it has any.
    pub fn spans_top(&self, cell: usize) -> Option<Span> {
        let mut spans = Vec::new();
        self.spans(cell, &mut spans);
        spans.last().copied()
    }

    /// The tile of the level whose surface is the top of column `cell`.
    fn surface_tile(&self, cell: usize, top: &Span) -> Option<&Tile> {
        if self.is_ground_only() {
            return Some(self.ground());
        }
        let level = self.surface_level(cell, top).unwrap_or(0);
        self.layers.iter().find(|l| l.index == level).map(|l| &*l.tile)
    }

    /// The covers lying under [`TileStack::surface_cover`] (see
    /// [`crate::layer_stack`]), bottom to top.
    pub fn surface_under(&self, cell: usize, top: &Span) -> Vec<u16> {
        self.surface_tile(cell, top).filter(|t| t.stacked.has(cell)).map_or_else(Vec::new, |t| t.stacked.covers_under(cell))
    }

    /// The strength of tree layer `n` (a sub-canopy one when `under`) on
    /// the top of column `cell`: 255 where it is painted, its own where it
    /// is stacked, `None` where it is not.
    pub fn surface_tree_strength(&self, cell: usize, top: &Span, under: bool, n: u16) -> Option<u8> {
        let t = self.surface_tile(cell, top)?;
        let (kind, plane) = if under { (crate::layer_stack::Kind::Understory, t.understory.get(cell)) } else { (crate::layer_stack::Kind::Objects, t.objects.get(cell)) };
        if t.stacked.has(cell)
            && let Some(s) = t.stacked.strength(cell, kind, n)
        {
            return Some(s);
        }
        (plane == n).then_some(255)
    }

    /// The tree layers (sub-canopy ones when `under`) on the top of column
    /// `cell`, each with its strength there (see [`crate::layer_stack`]).
    pub fn surface_tree_layers(&self, cell: usize, top: &Span, under: bool) -> Vec<(u16, u8)> {
        let Some(t) = self.surface_tile(cell, top) else { return Vec::new() };
        let (kind, plane) = if under { (crate::layer_stack::Kind::Understory, t.understory.get(cell)) } else { (crate::layer_stack::Kind::Objects, t.objects.get(cell)) };
        if !t.stacked.has(cell) {
            return if plane == 0 { Vec::new() } else { vec![(plane, 255)] };
        }
        t.stacked.layers_of(cell, kind, plane)
    }

    /// The object layer painted on the top of column `cell` (see
    /// [`TileStack::surface_cover`]).
    pub fn surface_objects(&self, cell: usize, top: &Span) -> u16 {
        if self.is_ground_only() {
            return self.ground().objects.get(cell);
        }
        if self.opened(cell) {
            return 0;
        }
        let level = self.surface_level(cell, top).unwrap_or(0);
        self.layers.iter().find(|l| l.index == level).map_or(0, |l| l.tile.objects.get(cell))
    }

    /// The sub-canopy object layer painted on the top of column `cell` (see
    /// [`TileStack::surface_cover`]).
    pub fn surface_understory(&self, cell: usize, top: &Span) -> u16 {
        if self.is_ground_only() {
            return self.ground().understory.get(cell);
        }
        if self.opened(cell) {
            return 0;
        }
        let level = self.surface_level(cell, top).unwrap_or(0);
        self.layers.iter().find(|l| l.index == level).map_or(0, |l| l.tile.understory.get(cell))
    }

    /// The tree size asked for on the top of column `cell` (see
    /// [`TileStack::surface_cover`]).
    pub fn surface_size(&self, cell: usize, top: &Span) -> u16 {
        if self.is_ground_only() {
            return self.ground().sizes.get(cell);
        }
        let level = self.surface_level(cell, top).unwrap_or(0);
        self.layers.iter().find(|l| l.index == level).map_or(0, |l| l.tile.sizes.get(cell))
    }

    /// True when only the ground level has data here (the common fast path).
    pub fn is_ground_only(&self) -> bool {
        self.layers.len() == 1 && self.sculpt.is_none() && self.caves.is_none()
    }

    /// Whether something was sculpted in 3D over this tile.
    pub fn is_sculpted(&self) -> bool {
        self.sculpt.is_some()
    }

    pub fn ground(&self) -> &Tile {
        &self.layers[0].tile
    }

    /// `(level index, kind, tile)` for each layer present, bottom of the
    /// stack first.
    pub fn layers(&self) -> impl Iterator<Item = (usize, LevelKind, &Tile)> {
        self.layers.iter().map(|l| (l.index, l.kind, &*l.tile))
    }

    /// Resolve the solid spans of column `cell`, sorted bottom-up.
    pub fn spans(&self, cell: usize, out: &mut Vec<Span>) {
        out.clear();
        let (min_y, max_y) = (self.min_y, self.max_y);
        let ground = self.ground();
        let top = ground.top.get(cell);
        let y1 = block_top(top).clamp(min_y, max_y);
        if y1 > min_y {
            out.push(Span {
                y0: min_y,
                y1,
                terrain: TerrainId(ground.terrain.get(cell)),
                top,
            });
        }
        // The caves, out of the ground: their floors are rock.
        if let Some(caves) = &self.caves {
            let runs = caves.column(cell);
            match self.cave_view {
                Caves::All => {
                    for r in runs {
                        cut(out, r.y0 as i32, r.y1 as i32, TerrainId::ROCK);
                    }
                }
                Caves::Openings => {
                    if let Some(r) = runs.last().filter(|r| r.y1 as i32 >= y1) {
                        cut(out, r.y0 as i32, r.y1 as i32, TerrainId::ROCK);
                    }
                }
                Caves::Hidden => {}
            }
        }
        for layer in &self.layers[1..] {
            let tile = &*layer.tile;
            let Some(bottom) = &tile.bottom else { continue };
            let (top, bottom) = (tile.top.get(cell), bottom.get(cell));
            if top <= bottom {
                continue;
            }
            let y0 = block_top(bottom).clamp(min_y, max_y);
            let y1 = block_top(top).clamp(min_y, max_y);
            if y1 <= y0 {
                continue;
            }
            let terrain = TerrainId(tile.terrain.get(cell));
            match layer.kind {
                LevelKind::Solid => {
                    // What the slab buries is plain rock from now on.
                    cut(out, y0, y1, TerrainId::ROCK);
                    let at = out.partition_point(|s| s.y0 < y0);
                    out.insert(
                        at,
                        Span {
                            y0,
                            y1,
                            terrain,
                            top,
                        },
                    );
                }
                // The carve's terrain paints the floor it exposes.
                LevelKind::Carve => cut(out, y0, y1, terrain),
                LevelKind::Ground => {}
            }
        }
        if let Some(sculpt) = &self.sculpt {
            let (lx, lz) = ((cell % 128) as i32, (cell / 128) as i32);
            let column = &sculpt[((lz / 16) * 8 + lx / 16) as usize];
            if !column.is_empty() {
                let surface = out.last().map_or(TerrainId(ground.terrain.get(cell)), |s| s.terrain);
                crate::voxel::apply(out, column, lx % 16, lz % 16, min_y, max_y, surface);
            }
        }
    }

    /// Resolve the fluid intervals `[y0, y1)` of column `cell`, sorted and
    /// disjoint, given its solid `spans`.
    ///
    /// Ground fluid fills the air above the ground surface, a solid level's
    /// fluid sits on top of its slab, and a carve's fluid floods the carved
    /// volume. Fluid never seeps into sealed cavities.
    pub fn fluids(&self, cell: usize, spans: &[Span], out: &mut Vec<(i32, i32)>) {
        out.clear();
        for layer in &self.layers {
            let tile = &*layer.tile;
            let level = tile.fluid.get(cell);
            if level == NO_FLUID {
                continue;
            }
            let level = (level as i32).clamp(self.min_y, self.max_y);
            let top = block_top(tile.top.get(cell));
            let (lo, hi) = match (&tile.bottom, layer.kind) {
                (None, _) | (_, LevelKind::Ground) => {
                    // Water rests on the ground surface, unless a carve
                    // opened that surface to the sky: then it fills the pit
                    // down to the next solid floor. A cave with a roof stays
                    // dry because the roof still covers the surface.
                    let covered = spans.iter().any(|s| s.y0 < top && s.y1 >= top);
                    let floor = if covered {
                        top
                    } else {
                        spans
                            .iter()
                            .filter(|s| s.y1 <= top)
                            .map(|s| s.y1)
                            .max()
                            .unwrap_or(self.min_y)
                    };
                    (floor, level)
                }
                (Some(bottom), kind) => {
                    let bottom = block_top(bottom.get(cell));
                    if top <= bottom {
                        continue;
                    }
                    if kind == LevelKind::Carve {
                        (bottom, level.min(top))
                    } else {
                        (top, level)
                    }
                }
            };
            let lo = lo.clamp(self.min_y, self.max_y);
            if hi <= lo {
                continue;
            }
            // Keep only the part of [lo, hi) that is not solid.
            let mut y = lo;
            for s in spans {
                if s.y1 <= y {
                    continue;
                }
                if s.y0 >= hi {
                    break;
                }
                if s.y0 > y {
                    out.push((y, s.y0));
                }
                y = y.max(s.y1);
            }
            if y < hi {
                out.push((y, hi));
            }
        }
        // The lakes of caves carved in the sculpted matter, and those of
        // the caves of the cave layers.
        if self.sculpt_column(cell).is_some() || self.caves.as_ref().is_some_and(|c| c.has_fluid()) {
            let mut runs = Vec::new();
            self.cave_fluids(cell, &mut runs);
            out.extend(runs.iter().map(|r| (r.0, r.1)));
        }
        if out.len() > 1 {
            out.sort_unstable();
            let mut merged = 0;
            for i in 1..out.len() {
                if out[i].0 <= out[merged].1 {
                    out[merged].1 = out[merged].1.max(out[i].1);
                } else {
                    merged += 1;
                    out[merged] = out[i];
                }
            }
            out.truncate(merged + 1);
        }
    }

    /// The chunks sculpted over column `cell`, bottom up; `None` where
    /// there are none.
    fn sculpt_column(&self, cell: usize) -> Option<&[(i32, &'a crate::voxel::VoxelChunk)]> {
        let sculpt = self.sculpt.as_ref()?;
        let (lx, lz) = ((cell % 128) as i32, (cell / 128) as i32);
        let column = &sculpt[((lz / 16) * 8 + lx / 16) as usize];
        (!column.is_empty()).then_some(column.as_slice())
    }

    /// The fluids sculpted chunks hold in column `cell` — the lakes of
    /// caves, of water or lava whatever the world's fluid —, as `(y0, y1,
    /// fluid)`, bottom up. [`TileStack::fluids`] counts them in already.
    pub fn sculpted_fluids(&self, cell: usize, out: &mut Vec<(i32, i32, crate::voxel::Fluid)>) {
        out.clear();
        if let Some(column) = self.sculpt_column(cell) {
            crate::voxel::fluid_runs(column, (cell % 128) as i32 % 16, (cell / 128) as i32 % 16, self.min_y, self.max_y, out);
        }
    }

    /// The water and lava of the caves of column `cell`: those sculpted
    /// chunks hold, and those of the cave layers' aquifers outside them
    /// (a sculpted chunk holds its own), as `(y0, y1, fluid)`, bottom up.
    /// [`TileStack::fluids`] counts them in already.
    pub fn cave_fluids(&self, cell: usize, out: &mut Vec<(i32, i32, crate::voxel::Fluid)>) {
        self.sculpted_fluids(cell, out);
        let Some(caves) = self.caves.as_ref().filter(|c| c.has_fluid() && self.cave_view == Caves::All) else { return };
        let sculpted = self.sculpt_column(cell).unwrap_or(&[]);
        let had = out.len();
        for r in caves.column(cell) {
            let fluid = match r.fill {
                crate::caves::Fill::Air => continue,
                crate::caves::Fill::Water => crate::voxel::Fluid::Water,
                crate::caves::Fill::Lava => crate::voxel::Fluid::Lava,
            };
            // What the sculpted cubes of the column leave of it.
            let (mut y0, y1) = ((r.y0 as i32).max(self.min_y), (r.y1 as i32).min(self.max_y));
            for &(cy, _) in sculpted {
                let (a, b) = (cy * crate::voxel::SIZE, (cy + 1) * crate::voxel::SIZE);
                if b <= y0 || a >= y1 {
                    continue;
                }
                if a > y0 {
                    out.push((y0, a, fluid));
                }
                y0 = y0.max(b);
            }
            if y0 < y1 {
                out.push((y0, y1, fluid));
            }
        }
        if had > 0 && out.len() > had {
            out.sort_unstable_by_key(|r| r.0);
        }
    }

    /// Elevation and terrain of the topmost surface of column `cell`, or
    /// `None` if the column is entirely empty.
    pub fn surface(&self, cell: usize, scratch: &mut Vec<Span>) -> Option<(f32, TerrainId)> {
        if self.is_ground_only() {
            let g = self.ground();
            return Some((g.top.get(cell), TerrainId(g.terrain.get(cell))));
        }
        self.spans(cell, scratch);
        scratch.last().map(|s| (s.top, s.terrain))
    }

    /// The biomes the export writes over column `cell`: the one painted on
    /// the ground, or where it is left on automatic the one `auto` picks
    /// for the column's top (`top`, asked only then: the block over its
    /// highest run and that run's terrain, `None` for a column without
    /// ground), and those painted on the levels over it, by height.
    pub fn biome_column(&self, cell: usize, reg: &Registry, auto: &AutoBiomes, top: impl FnOnce() -> Option<(i32, TerrainId)>, out: &mut BiomeColumn) {
        out.overrides.clear();
        let ground = self.ground();
        out.base = ground.biome.get(cell);
        if out.base == 0 {
            let (surface, terrain) = top().unwrap_or((auto.floor, TerrainId::ROCK));
            out.base = auto.pick(reg, terrain, surface, ground.fluid.get(cell));
        }
        // The cave biomes painted in its cells, under the levels' own.
        if !ground.cave_biomes.is_empty() {
            let (lx, lz) = (cell % 128, cell / 128);
            let mut runs = Vec::new();
            ground.cave_biomes.column(lx / 4, lz / 4, &mut runs);
            out.overrides.extend(runs);
        }
        for (_, _, tile) in self.layers().skip(1) {
            let biome = tile.biome.get(cell);
            if biome == 0 || !tile.present(cell) {
                continue;
            }
            if let Some(bottom) = &tile.bottom {
                out.overrides.push((block_top(bottom.get(cell)), block_top(tile.top.get(cell)), biome));
            }
        }
    }
}

/// The biomes the export gives a column left on automatic: an ocean under
/// two blocks of water or more (a deep one past 24), else the biome its
/// terrain calls for (a beach for desert sand by the sea), plains without.
#[derive(Debug, Clone, Copy)]
pub struct AutoBiomes {
    plains: u16,
    ocean: u16,
    deep_ocean: u16,
    beach: u16,
    desert: u16,
    sea_level: i32,
    /// The surface of a column without ground: the floor of the world.
    floor: i32,
}

impl AutoBiomes {
    pub fn new(reg: &Registry, sea_level: i32, floor: i32) -> Self {
        let id = |name: &str| reg.biome_by_id(name).unwrap_or(BiomeId::AUTO).0;
        Self {
            plains: id("minecraft:plains"),
            ocean: id("minecraft:ocean"),
            deep_ocean: id("minecraft:deep_ocean"),
            beach: id("minecraft:beach"),
            desert: id("minecraft:desert"),
            sea_level,
            floor,
        }
    }

    /// The biome of a column on automatic whose surface (the block over its
    /// top) is at `surface`, of terrain `terrain`, its fluid up to `fluid`
    /// ([`NO_FLUID`]: none).
    pub fn pick(&self, reg: &Registry, terrain: TerrainId, surface: i32, fluid: i16) -> u16 {
        if fluid != NO_FLUID {
            let depth = fluid as i32 - surface;
            if depth > 24 {
                return self.deep_ocean;
            }
            if depth >= 2 {
                return self.ocean;
            }
        }
        match reg.terrain(terrain).biome_hint {
            // Sand along the shore is a beach, not a desert.
            Some(b) if b.0 == self.desert && surface <= self.sea_level + 4 => self.beach,
            Some(b) => b.0,
            None => self.plains,
        }
    }
}

/// The biomes the export writes over a column (see
/// [`TileStack::biome_column`]): `base`, save from `y0` up to `y1` where a
/// level over it has its own, the later levels last.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BiomeColumn {
    pub base: u16,
    pub overrides: Vec<(i32, i32, u16)>,
}

impl BiomeColumn {
    /// The biome at height `y`.
    pub fn at(&self, y: i32) -> u16 {
        let mut id = self.base;
        for &(y0, y1, biome) in &self.overrides {
            if y >= y0 && y < y1 {
                id = biome;
            }
        }
        id
    }

    /// The biome of the block at height `y` as the game reads it since
    /// 1.15: that of its cell of 4 × 4 × 4, taken at the cell's middle.
    pub fn of_block(&self, y: i32) -> u16 {
        self.at(y.div_euclid(4) * 4 + 2)
    }
}

/// Whether some cave layer painted on `ground` may open to the sky.
fn opening_layers(layers: &crate::caves::CaveLayers, ground: &Tile) -> bool {
    if layers.is_empty() || ground.caves.uniform_value() == Some(0) {
        return false;
    }
    let mut any = false;
    ground.caves.for_each_run(|v, _| any |= layers.get(v).is_some_and(|d| d.carves() && d.openings > 0.0));
    any
}

/// Remove `[y0, y1)` from sorted spans. The part of a span left *below* the
/// cut gets `floor` as its new surface terrain.
pub(crate) fn cut(spans: &mut Vec<Span>, y0: i32, y1: i32, floor: TerrainId) {
    let mut i = 0;
    while i < spans.len() {
        let s = spans[i];
        if s.y1 <= y0 || s.y0 >= y1 {
            i += 1;
            continue;
        }
        let below = (s.y0 < y0).then_some(Span {
            y0: s.y0,
            y1: y0,
            terrain: floor,
            top: y0 as f32,
        });
        let above = (s.y1 > y1).then_some(Span { y0: y1, ..s });
        match (below, above) {
            (Some(b), Some(a)) => {
                spans[i] = b;
                spans.insert(i + 1, a);
                i += 2;
            }
            (Some(one), None) | (None, Some(one)) => {
                spans[i] = one;
                i += 1;
            }
            (None, None) => {
                spans.remove(i);
            }
        }
    }
}

// ------------------------------------------------------------- materials --

#[inline]
fn mix64(mut h: u64) -> u64 {
    h ^= h >> 33;
    h = h.wrapping_mul(0xff51_afd7_ed55_8ccd);
    h ^= h >> 33;
    h = h.wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    h ^ (h >> 33)
}

/// Positional hash of a column.
#[inline]
pub fn hash2(x: i32, z: i32, seed: u64) -> u32 {
    let k = ((x as u32 as u64) << 32) | (z as u32 as u64);
    (mix64(k ^ seed.wrapping_mul(0x9e37_79b9_7f4a_7c15)) >> 32) as u32
}

/// Positional hash of a block.
#[inline]
pub fn hash3(x: i32, y: i32, z: i32, seed: u64) -> u32 {
    hash3_at(hash3_column(x, z, seed), y)
}

/// The part of [`hash3`] that depends on the column alone, for the blocks
/// of a column one after the other: [`hash3_at`] finishes it.
#[inline]
pub fn hash3_column(x: i32, z: i32, seed: u64) -> u64 {
    let k = ((x as u32 as u64) << 32) | (z as u32 as u64);
    mix64(k ^ seed.wrapping_mul(0x9e37_79b9_7f4a_7c15))
}

/// [`hash3`] at height `y` of the column of [`hash3_column`].
#[inline]
pub fn hash3_at(column: u64, y: i32) -> u32 {
    (mix64(column ^ (y as u32 as u64)) >> 32) as u32
}

/// [`Materializer::substrate`] down one column (see
/// [`Materializer::substrate_column`]).
pub struct SubstrateColumn {
    min_y: i32,
    /// The column's hashes for bedrock at the floor of the world and for
    /// deepslate turning into stone.
    floor: u64,
    deep: u64,
    /// Bedrock, deepslate, stone.
    blocks: [BlockId; 3],
}

impl SubstrateColumn {
    #[inline]
    pub fn at(&self, y: i32) -> BlockId {
        let above_floor = y - self.min_y;
        if above_floor < 5 && (above_floor <= 0 || (hash3_at(self.floor, y) % 5) as i32 >= above_floor) {
            return self.blocks[0];
        }
        if y < 0 || (y < 8 && (hash3_at(self.deep, y) % 8) as i32 >= y) { self.blocks[1] } else { self.blocks[2] }
    }
}

/// Turns spans into concrete blocks using the terrain recipes.
pub struct Materializer<'a> {
    reg: &'a Registry,
    seed: u64,
    min_y: i32,
    /// Per terrain, whether Smooth terrain lays it in layers (see
    /// [`Self::with_smooth`]); empty when smoothing is off.
    layered: Vec<bool>,
}

impl<'a> Materializer<'a> {
    pub fn new(reg: &'a Registry, seed: i64, min_y: i32) -> Self {
        Self {
            reg,
            seed: seed as u64,
            min_y,
            layered: Vec::new(),
        }
    }

    /// The same, knowing which terrains Smooth terrain lays in layers, for
    /// the objects standing on them (see [`Self::layered_top`]).
    pub fn with_smooth(mut self, settings: &crate::shapes::SmoothSettings) -> Self {
        if settings.on {
            self.layered = (0..self.reg.terrains.len()).map(|t| settings.shapes_of(self.reg, TerrainId(t as u16)).has(crate::shapes::Shape::Layers)).collect();
        }
        self
    }

    /// Whether `span`'s top is laid in layers no higher than its top block
    /// (its layers in place of that block, or eight of them): the block
    /// over it is free, where a raised object stands on the layers.
    pub fn layered_top(&self, span: &Span) -> bool {
        self.layered.get(span.terrain.index()).copied().unwrap_or(false) && ((span.top - (span.y1 - 1) as f32) * 8.0).round() <= 8.0
    }

    /// Natural rock at a position: bedrock floor, deepslate below zero with a
    /// dithered transition up to Y = 8, stone above.
    #[inline]
    /// [`Materializer::substrate`] all along the column at `(x, z)`, its
    /// hashes begun once.
    pub fn substrate_column(&self, x: i32, z: i32) -> SubstrateColumn {
        let wk = &self.reg.well_known;
        SubstrateColumn {
            min_y: self.min_y,
            floor: hash3_column(x, z, self.seed ^ 0xbed),
            deep: hash3_column(x, z, self.seed ^ 0xdee9),
            blocks: [wk.bedrock, wk.deepslate, wk.stone],
        }
    }

    pub fn substrate(&self, x: i32, y: i32, z: i32) -> BlockId {
        let wk = &self.reg.well_known;
        let above_floor = y - self.min_y;
        if above_floor < 5
            && (above_floor <= 0
                || (hash3(x, y, z, self.seed ^ 0xbed) % 5) as i32 >= above_floor)
        {
            return wk.bedrock;
        }
        if y < 0 || (y < 8 && (hash3(x, y, z, self.seed ^ 0xdee9) % 8) as i32 >= y) {
            wk.deepslate
        } else {
            wk.stone
        }
    }

    /// The bands of heights `[y0, y1)` where [`Materializer::substrate`]
    /// gives the same block in every column, with that block; `None` where
    /// it is drawn by chance (bedrock at the floor of the world, deepslate
    /// turning into stone). Together they cover every height.
    pub fn substrate_bands(&self) -> [(i32, i32, Option<BlockId>); 4] {
        let wk = &self.reg.well_known;
        let floor = self.min_y + 5;
        [
            (i32::MIN, floor, None),
            (floor, 0, Some(wk.deepslate)),
            (floor.max(0), 8, None),
            (floor.max(8), i32::MAX, Some(wk.stone)),
        ]
    }

    /// Total thickness of the terrain recipe in column `(x, z)`: blocks deeper
    /// than this below the span's top are plain substrate.
    pub fn recipe_depth(&self, terrain: TerrainId, x: i32, z: i32) -> u32 {
        let def = self.reg.terrain(terrain);
        let h = hash2(x, z, self.seed);
        let mut total = 0u32;
        for (i, s) in def.strata.iter().enumerate() {
            total = total.saturating_add(stratum_thickness(s.depth, h, i));
            if s.depth.0 == u16::MAX {
                return u32::MAX;
            }
        }
        total
    }

    /// Whether the floor of the world takes the place of `span`'s terrain at
    /// `y`: its bottom layer always, the ragged bedrock over it only deeper
    /// than the six blocks an import keeps as the column's terrain, or it
    /// came up through the ground of a flat world.
    pub fn floor_shows(&self, span: &Span, x: i32, y: i32, z: i32) -> bool {
        y - self.min_y < 5 && span.y0 == self.min_y && (y <= self.min_y || span.y1 - y > 6) && self.substrate(x, y, z) == self.reg.well_known.bedrock
    }

    /// [`Materializer::block`] at every height of `span` from `lo` up to
    /// `hi` (both within the span), handed to `put`: the column's hash and
    /// strata worked out once rather than for every block.
    ///
    /// `cover` (Cover steep terrain, see [`TileStack::steep_cover`]): the
    /// depth down to which the recipe's last stratum goes on where the
    /// recipe ends sooner, in place of the substrate; 0 for none.
    #[allow(clippy::too_many_arguments)]
    pub fn recipe_column(&self, span: &Span, x: i32, z: i32, submerged: bool, (lo, hi): (i32, i32), cover: u32, mut put: impl FnMut(i32, BlockId)) {
        let def = self.reg.terrain(span.terrain);
        let h = hash2(x, z, self.seed);
        let column = hash3_column(x, z, self.seed);
        let last = def.strata.iter().enumerate().next_back();
        let mut strata = def.strata.iter().enumerate();
        // The stratum the depth is in, and the depth where it ends.
        let mut current = None;
        let mut end = 0u32;
        for y in (lo..hi).rev() {
            let depth = (span.y1 - 1 - y).max(0) as u32;
            while depth >= end {
                match strata.next() {
                    Some((i, s)) => {
                        end = end.saturating_add(stratum_thickness(s.depth, h, i));
                        current = Some((i, s));
                    }
                    None if depth < cover && last.is_some() => {
                        current = last;
                        end = cover;
                    }
                    None => {
                        current = None;
                        end = u32::MAX;
                    }
                }
            }
            let block = match current {
                Some((i, s)) => {
                    if i == 0
                        && depth == 0
                        && submerged
                        && let Some(b) = def.submerged_top
                    {
                        b
                    } else if self.floor_shows(span, x, y, z) {
                        self.reg.well_known.bedrock
                    } else if s.blocks.len() == 1 {
                        s.blocks[0].0
                    } else if s.mix.is_grain() {
                        pick(&s.blocks, hash3_at(column, y))
                    } else {
                        stratum_block(s, x, y, z, self.seed)
                    }
                }
                None => self.substrate(x, y, z),
            };
            put(y, block);
        }
    }

    /// The block at `y` inside `span`. `submerged` tells whether fluid lies
    /// directly on top of the span.
    pub fn block(&self, span: &Span, x: i32, y: i32, z: i32, submerged: bool) -> BlockId {
        let depth = (span.y1 - 1 - y).max(0) as u32;
        let def = self.reg.terrain(span.terrain);
        let h = hash2(x, z, self.seed);
        let mut acc = 0u32;
        for (i, s) in def.strata.iter().enumerate() {
            acc = acc.saturating_add(stratum_thickness(s.depth, h, i));
            if depth < acc {
                if i == 0
                    && depth == 0
                    && submerged
                    && let Some(b) = def.submerged_top
                {
                    return b;
                }
                // Bedrock still wins at the very bottom of the world.
                if self.floor_shows(span, x, y, z) {
                    return self.reg.well_known.bedrock;
                }
                return stratum_block(s, x, y, z, self.seed);
            }
        }
        self.substrate(x, y, z)
    }
}

#[inline]
pub(crate) fn stratum_thickness(depth: (u16, u16), column_hash: u32, index: usize) -> u32 {
    let (lo, hi) = (depth.0 as u32, depth.1 as u32);
    if lo == u16::MAX as u32 {
        return u32::MAX;
    }
    if hi <= lo {
        return lo;
    }
    lo + column_hash.rotate_right(index as u32 * 7) % (hi - lo + 1)
}

/// The block of stratum `s` at `(x, y, z)` in a world of seed `seed`,
/// laid out as its [`Mix`] says.
#[inline]
pub fn stratum_block(s: &crate::registry::Stratum, x: i32, y: i32, z: i32, seed: u64) -> BlockId {
    use crate::registry::Mix;
    match s.mix {
        Mix::Grain => pick(&s.blocks, hash3(x, y, z, seed)),
        Mix::Patches { size } => {
            let size = size.max(1.0);
            // Cells of `size` blocks, their edges warped by a noise as large.
            let (fx, fy, fz) = (x as f32 / size, y as f32 / size, z as f32 / size);
            let warp = |salt: u64| value3(fx, fy, fz, seed ^ salt) - 0.5;
            let (wx, wy, wz) = (fx + warp(0x0077_6172_7031), fy + 0.5 * warp(0x0077_6172_7032), fz + warp(0x0077_6172_7033));
            pick(&s.blocks, hash3(wx.floor() as i32, wy.floor() as i32, wz.floor() as i32, seed ^ 0x7061_7463_6865))
        }
        Mix::Blobs { size, variation, roughness } => blob_block(&s.blocks, x, y, z, seed, size, variation, roughness),
        Mix::Beds => {
            let total: i32 = s.blocks.iter().map(|b| b.1 as i32).sum::<i32>().max(1);
            // The beds dip a little to the east and waver.
            let wave = (value3(x as f32 / 48.0, 0.0, z as f32 / 48.0, seed ^ 0x6265_6473) - 0.5) * 6.0;
            let level = (y as f32 + x as f32 * 0.03 + wave).floor() as i32;
            let mut r = level.rem_euclid(total);
            for &(b, w) in &s.blocks {
                if r < w as i32 {
                    return b;
                }
                r -= w as i32;
            }
            s.blocks[0].0
        }
        Mix::Heights { repeat, slope } => {
            let total: i32 = s.blocks.iter().map(|b| b.1 as i32).sum::<i32>().max(1);
            let level = if repeat { y as f32 + slope[0] * x as f32 + slope[1] * z as f32 } else { y as f32 };
            // Rounded half up, as WorldPainter rounds.
            let level = (level + 0.5).floor() as i32;
            let level = if repeat { level.rem_euclid(total) } else { level.clamp(0, total - 1) };
            // From the top of the pattern down.
            let mut r = total - 1 - level;
            for &(b, w) in &s.blocks {
                if r < w as i32 {
                    return b;
                }
                r -= w as i32;
            }
            s.blocks[s.blocks.len() - 1].0
        }
    }
}

/// The block of a [`Mix::Blobs`](crate::registry::Mix::Blobs) mix at
/// `(x, y, z)`: as WorldPainter's blobs, the blocks from the rarest up,
/// each with a smooth noise of its own, taking the place where its noise
/// is among the highest its share of what is left (so that each covers its
/// weight's share), the most common where none does.
#[allow(clippy::too_many_arguments)]
pub fn blob_block(blocks: &[(BlockId, u16)], x: i32, y: i32, z: i32, seed: u64, size: f32, variation: f32, roughness: f32) -> BlockId {
    if blocks.len() == 1 {
        return blocks[0].0;
    }
    let mut left: u32 = blocks.iter().map(|b| b.1 as u32).sum::<u32>().max(1);
    let roughness = roughness.clamp(0.0, 1.0);
    // Larger blobs here, smaller there.
    let scale = size.max(1.0) * if variation > 0.0 { 2f32.powf(variation.clamp(0.0, 1.0) * 2.0 * (value3(x as f32 / 96.0, 0.0, z as f32 / 96.0, seed ^ 0x7661_7269) - 0.5) * 2.0) } else { 1.0 };
    let (fx, fy, fz) = (x as f32 / scale, y as f32 / scale, z as f32 / scale);
    // A level's blocks lie at one height of the noise: its values spread
    // as they do there.
    let cdf = blob_cdf(roughness, fy - fy.floor());
    // The rarest first; the same weights in their order.
    let mut order: [u8; 32] = std::array::from_fn(|k| k as u8);
    let n = blocks.len().min(32);
    order[..n].sort_by_key(|&k| (blocks[k as usize].1, k));
    for &k in &order[..n - 1] {
        let w = blocks[k as usize].1 as u32;
        let share = w as f32 / left as f32;
        left = left.saturating_sub(w).max(1);
        let salt = seed ^ 0x626c_6f62_0000 ^ ((k as u64 + 1) << 20);
        let v = blob_noise(fx, fy, fz, salt, roughness);
        if quantile(cdf, v) >= 1.0 - share {
            return blocks[k as usize].0;
        }
    }
    blocks[order[n - 1] as usize].0
}

/// The noise of a block's blobs: smooth, with a finer one over it as
/// rough as asked.
#[inline]
fn blob_noise(x: f32, y: f32, z: f32, seed: u64, roughness: f32) -> f32 {
    let base = value3(x, y, z, seed);
    if roughness <= 0.0 {
        return base;
    }
    let fine = value3(x * 3.1 + 17.3, y * 3.1 + 5.9, z * 3.1 + 11.1, seed ^ 0x726f_7567);
    base * (1.0 - 0.45 * roughness) + fine * 0.45 * roughness
}

/// Where `v` falls among the values of the blob noise (0 to 1), from its
/// distribution sampled once.
#[inline]
fn quantile(cdf: &[f32; 257], v: f32) -> f32 {
    let k = cdf.partition_point(|&c| c < v);
    if k == 0 {
        return 0.0;
    }
    if k >= cdf.len() {
        return 1.0;
    }
    let (a, b) = (cdf[k - 1], cdf[k]);
    ((k - 1) as f32 + if b > a { (v - a) / (b - a) } else { 0.0 }) / 256.0
}

/// The distribution of the blob noise at each tenth of roughness, on a
/// level `fy` (0 to 1) between two of the noise's: 257 values, the noise
/// at each 256th of the samples. On a level of the noise's own, its values
/// spread wider than between two.
fn blob_cdf(roughness: f32, fy: f32) -> &'static [f32; 257] {
    const LEVELS: usize = 5;
    static TABLES: std::sync::OnceLock<Vec<[f32; 257]>> = std::sync::OnceLock::new();
    let tables = TABLES.get_or_init(|| {
        (0..=10)
            .flat_map(|r| (0..LEVELS).map(move |l| (r, l)))
            .map(|(r, l)| {
                const SAMPLES: usize = 32_768;
                let level = l as f32 / (2 * (LEVELS - 1)) as f32;
                let mut v: Vec<f32> = (0..SAMPLES)
                    .map(|i| {
                        // Anywhere on that level, in a square of 1,024.
                        let at = |axis: i32| (hash3(i as i32, axis, 13, 0x6364_6600) % 1_048_576) as f32 / 1024.0;
                        blob_noise(at(0), (i % 1000) as f32 + level, at(2), 0x5eed, r as f32 / 10.0)
                    })
                    .collect();
                v.sort_by(f32::total_cmp);
                std::array::from_fn(|k| v[(k * (SAMPLES - 1)) / 256])
            })
            .collect()
    });
    let level = ((fy.min(1.0 - fy).max(0.0) * 2.0 * (LEVELS - 1) as f32).round() as usize).min(LEVELS - 1);
    &tables[(roughness * 10.0).round().clamp(0.0, 10.0) as usize * LEVELS + level]
}

/// A smooth value noise in `0..1`, trilinear between random values at the
/// whole coordinates.
fn value3(x: f32, y: f32, z: f32, seed: u64) -> f32 {
    let (x0, y0, z0) = (x.floor(), y.floor(), z.floor());
    let s = |t: f32| t * t * (3.0 - 2.0 * t);
    let (tx, ty, tz) = (s(x - x0), s(y - y0), s(z - z0));
    let (ix, iy, iz) = (x0 as i32, y0 as i32, z0 as i32);
    let v = |dx: i32, dy: i32, dz: i32| hash3(ix + dx, iy + dy, iz + dz, seed) as f32 / u32::MAX as f32;
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let x00 = lerp(v(0, 0, 0), v(1, 0, 0), tx);
    let x10 = lerp(v(0, 1, 0), v(1, 1, 0), tx);
    let x01 = lerp(v(0, 0, 1), v(1, 0, 1), tx);
    let x11 = lerp(v(0, 1, 1), v(1, 1, 1), tx);
    lerp(lerp(x00, x10, ty), lerp(x01, x11, ty), tz)
}

#[inline]
pub(crate) fn pick(blocks: &[(BlockId, u16)], hash: u32) -> BlockId {
    if blocks.len() == 1 {
        return blocks[0].0;
    }
    let total: u32 = blocks.iter().map(|b| b.1 as u32).sum();
    let mut r = hash % total.max(1);
    for &(b, w) in blocks {
        if r < w as u32 {
            return b;
        }
        r -= w as u32;
    }
    blocks[0].0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::coords::cell_index;
    use crate::level::LevelKind;
    use crate::world::DimensionKind;

    /// A column worked out at once is the same as block by block, for
    /// every terrain, over the sea or under it, down to the floor.
    #[test]
    fn a_recipe_column_is_its_blocks() {
        let reg = Registry::vanilla();
        let m = Materializer::new(&reg, 1234, -64);
        for (t, _) in reg.terrains.iter().enumerate() {
            for (x, z) in [(0, 0), (17, -40), (-300, 1201)] {
                for (y0, y1) in [(-64, 70), (40, 64), (-64, -60)] {
                    for submerged in [false, true] {
                        let span = Span { y0, y1, top: y1 as f32, terrain: TerrainId(t as u16) };
                        let mut got = Vec::new();
                        m.recipe_column(&span, x, z, submerged, (y0, y1), 0, |y, b| got.push((y, b)));
                        let want: Vec<(i32, BlockId)> = (y0..y1).rev().map(|y| (y, m.block(&span, x, y, z, submerged))).collect();
                        assert_eq!(got, want, "terrain {t} at {x} {z}, {y0}..{y1}");
                    }
                }
            }
        }
    }

    const POS: TilePos = TilePos::new(0, 0);

    fn dim() -> Dimension {
        let mut d = Dimension::new(DimensionKind::Overworld, -64, 320);
        d.ground_mut().insert(POS, Tile::ground(64.0, 1, 63));
        d
    }

    fn add_slab(d: &mut Dimension, kind: LevelKind, cell: usize, bottom: f32, top: f32, terrain: u16) -> usize {
        let idx = d.add_level("slab", kind);
        let t = d.levels[idx].tile_mut_or_insert(POS, Tile::empty_slab);
        t.top.set(cell, top);
        t.bottom.as_mut().unwrap().set(cell, bottom);
        t.terrain.set(cell, terrain);
        idx
    }

    fn spans_at(d: &Dimension, cell: usize) -> Vec<(i32, i32, u16)> {
        let stack = TileStack::new(d, POS, true).unwrap();
        let mut out = Vec::new();
        stack.spans(cell, &mut out);
        out.iter().map(|s| (s.y0, s.y1, s.terrain.0)).collect()
    }

    #[test]
    fn rounding_is_half_up_on_both_sides_of_zero() {
        assert_eq!(block_top(64.0), 64);
        assert_eq!(block_top(63.5), 64);
        assert_eq!(block_top(63.49), 63);
        assert_eq!(block_top(-0.5), 0);
        assert_eq!(block_top(-0.51), -1);
        assert_eq!(block_top(-63.5), -63);
    }

    #[test]
    fn ground_only_column_is_one_span() {
        let d = dim();
        assert_eq!(spans_at(&d, 0), vec![(-64, 64, 1)]);
        assert!(TileStack::new(&d, TilePos::new(5, 5), true).is_none());
    }

    #[test]
    fn floating_slab_adds_a_second_surface() {
        let mut d = dim();
        let c = cell_index(3, 4);
        add_slab(&mut d, LevelKind::Solid, c, 90.0, 100.0, 5);
        assert_eq!(spans_at(&d, c), vec![(-64, 64, 1), (90, 100, 5)]);
        // Other columns are untouched.
        assert_eq!(spans_at(&d, c + 1), vec![(-64, 64, 1)]);
    }

    #[test]
    fn carve_splits_the_ground_into_floor_and_roof() {
        let mut d = dim();
        let c = cell_index(10, 10);
        add_slab(&mut d, LevelKind::Carve, c, 20.0, 30.0, 7);
        // Floor takes the carve's terrain, the roof keeps the grass on top.
        assert_eq!(spans_at(&d, c), vec![(-64, 20, 7), (30, 64, 1)]);
    }

    #[test]
    fn carve_open_to_the_sky_makes_a_pit() {
        let mut d = dim();
        let c = 0;
        add_slab(&mut d, LevelKind::Carve, c, 50.0, 80.0, 0);
        assert_eq!(spans_at(&d, c), vec![(-64, 50, 0)]);
    }

    #[test]
    fn later_levels_win() {
        let mut d = dim();
        let c = 9;
        add_slab(&mut d, LevelKind::Solid, c, 60.0, 100.0, 5);
        add_slab(&mut d, LevelKind::Carve, c, 70.0, 80.0, 0);
        add_slab(&mut d, LevelKind::Solid, c, 74.0, 76.0, 9);
        assert_eq!(
            spans_at(&d, c),
            vec![(-64, 60, 0), (60, 70, 0), (74, 76, 9), (80, 100, 5)]
        );
    }

    #[test]
    fn spans_respect_build_limits_and_visibility() {
        let mut d = dim();
        let c = 1;
        let idx = add_slab(&mut d, LevelKind::Solid, c, 300.0, 400.0, 5);
        assert_eq!(spans_at(&d, c), vec![(-64, 64, 1), (300, 320, 5)]);
        d.levels[idx].visible = false;
        let stack = TileStack::new(&d, POS, false).unwrap();
        let mut out = Vec::new();
        stack.spans(c, &mut out);
        assert_eq!(out.len(), 1);
        assert!(stack.is_ground_only());
    }

    #[test]
    fn fluid_fills_open_air_only() {
        let mut d = dim();
        // Sea bed at 50, sea level 63.
        d.ground_mut().tile_mut(POS).unwrap().top.fill(50.0);
        let c = 2;
        // A sealed cave under the sea bed stays dry...
        add_slab(&mut d, LevelKind::Carve, c, 10.0, 20.0, 0);
        // ...and a rock shelf inside the water column displaces water.
        add_slab(&mut d, LevelKind::Solid, c, 55.0, 58.0, 0);
        let stack = TileStack::new(&d, POS, true).unwrap();
        let (mut spans, mut fluids) = (Vec::new(), Vec::new());
        stack.spans(c, &mut spans);
        stack.fluids(c, &spans, &mut fluids);
        assert_eq!(fluids, vec![(50, 55), (58, 63)]);

        // A pit carved open to the sky fills with sea water down to its floor.
        let pit = 3;
        let carve = d.level_index(d.levels[1].id).unwrap();
        {
            let t = d.levels[carve].tile_mut(POS).unwrap();
            t.top.set(pit, 80.0);
            t.bottom.as_mut().unwrap().set(pit, 30.0);
        }
        let stack = TileStack::new(&d, POS, true).unwrap();
        stack.spans(pit, &mut spans);
        assert_eq!(spans.iter().map(|s| (s.y0, s.y1)).collect::<Vec<_>>(), vec![(-64, 30)]);
        stack.fluids(pit, &spans, &mut fluids);
        assert_eq!(fluids, vec![(30, 63)]);

        // Flooding the cave is explicit: set the carve level's own fluid.
        d.levels[1].tile_mut(POS).unwrap().fluid.fill(15);
        let stack = TileStack::new(&d, POS, true).unwrap();
        stack.spans(c, &mut spans);
        stack.fluids(c, &spans, &mut fluids);
        assert_eq!(fluids, vec![(10, 15), (50, 55), (58, 63)]);
    }

    /// Ground lying a few blocks over the floor of the world (a flat world's
    /// grass at -61) is its terrain, not the floor's ragged bedrock; deep
    /// ground still ends in it.
    #[test]
    fn bedrock_does_not_come_up_through_low_ground() {
        let reg = Registry::vanilla();
        let m = Materializer::new(&reg, 42, -64);
        let stone = reg.terrain_by_name("Stone").unwrap();
        let bedrock = |y1: i32, y: i32| {
            let span = Span { y0: -64, y1, terrain: stone, top: y1 as f32 };
            (0..400).filter(|&i| m.block(&span, i % 20, y, i / 20, false) == reg.well_known.bedrock).count()
        };
        for y1 in -62..=-59 {
            assert_eq!(bedrock(y1, y1 - 1), 0, "bedrock on ground {y1}");
            assert_eq!(bedrock(y1, -64), 400, "the floor under ground {y1}");
        }
        assert!((1..400).contains(&bedrock(64, -62)), "the ragged floor under deep ground");
    }

    #[test]
    fn materials_follow_the_recipe() {
        let reg = Registry::vanilla();
        let grass = reg.terrain_by_name("Grass").unwrap();
        let m = Materializer::new(&reg, 42, -64);
        let span = Span {
            y0: -64,
            y1: 64,
            terrain: grass,
            top: 64.0,
        };
        let name = |y: i32, sub: bool| reg.block(m.block(&span, 5, y, 7, sub)).name().to_owned();
        assert_eq!(name(63, false), "minecraft:grass_block");
        assert_eq!(name(63, true), "minecraft:dirt");
        assert_eq!(name(62, false), "minecraft:dirt");
        assert_eq!(name(40, false), "minecraft:stone");
        assert_eq!(name(-20, false), "minecraft:deepslate");
        assert_eq!(name(-64, false), "minecraft:bedrock");
        let depth = m.recipe_depth(grass, 5, 7);
        assert!((3..=5).contains(&depth));
        assert_eq!(m.recipe_depth(TerrainId::ROCK, 5, 7), 0);
        assert_eq!(m.recipe_depth(reg.terrain_by_name("Stone").unwrap(), 5, 7), u32::MAX);
    }
}

#[cfg(test)]
mod blob_calibration {
    /// How often a block's neighbour is the same block in blobs of
    /// WorldPainter's tiny size times `f`, for four and six rows: what the
    /// import's size for WorldPainter's blobs is measured against (its own
    /// code gives 0.683 and 0.634). `--ignored --nocapture`.
    #[test]
    #[ignore]
    fn blob_clumping() {
        use crate::registry::{BlockId, Mix, Stratum};
        for weights in [vec![357u16, 214, 214, 214], vec![166; 6]] {
            for f in [1.0f32, 0.75, 0.6, 0.5, 0.45, 0.4] {
                let s = Stratum { blocks: weights.iter().enumerate().map(|(k, &w)| (BlockId(k as u16), w)).collect(), depth: (1, 1), mix: Mix::Blobs { size: 4.099 * f, variation: 0.0, roughness: 0.0 } };
                const N: i32 = 400;
                let mut same = 0;
                for z in 0..N {
                    for x in 0..N {
                        same += usize::from(super::stratum_block(&s, x, 64, z, 9) == super::stratum_block(&s, x + 1, 64, z, 9));
                    }
                }
                eprintln!("{} rows, factor {f}: same {:.3}", weights.len(), same as f64 / (N * N) as f64);
            }
        }
    }
}
