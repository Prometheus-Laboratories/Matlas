//! Editing operations: what the tools do to the world.
//!
//! Every operation works on an [`Edit`], so it is recorded for undo, and takes
//! the brush centre in continuous block coordinates. Height tools act on the
//! top or the bottom surface of the edited level; on slab levels they only
//! touch columns that exist and never let the two surfaces cross.

use crate::brush::Brush;
use crate::codec::snap_height;
use crate::compose::{block_top, hash2};
use crate::coords::{BlockRect, TILE_AREA, TILE_SIZE, TilePos, cell_index, local_index};
use crate::history::Edit;
use crate::level::{Level, LevelKind};
use crate::plane::Plane;
use crate::registry::{BiomeId, TerrainId};
use crate::tile::{NO_FLUID, Tile};
use crate::world::Dimension;
use rayon::prelude::*;
use std::collections::HashMap;

/// Which surface of a level a height tool edits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Surface {
    Top,
    Bottom,
}

/// Where a stamped slab is centred vertically.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Anchor {
    /// At a fixed elevation.
    Absolute(f32),
    /// At an offset from the ground surface (negative = underground).
    Ground(f32),
}

/// The brush at one dab: its shape around `(cx, cz)`, times its filter and
/// the map's selection.
struct Dab<'a> {
    brush: &'a Brush,
    cx: f32,
    cz: f32,
    mask: Option<crate::filter::Mask>,
    /// Wholly outside the selection: the dab changes nothing.
    idle: bool,
}

impl<'a> Dab<'a> {
    /// The dab on the edited level. Its tiles are decoded first when the
    /// filter reads them: the filter then reads them as they are, and the
    /// edit after it finds them decoded.
    fn new(edit: &mut Edit, brush: &'a Brush, cx: f32, cz: f32) -> Self {
        let rect = BlockRect::around(cx, cz, brush.reach());
        let off = edit.dim().selection.as_ref().is_some_and(|s| !rect.tiles().any(|p| s.tile(p).is_some()));
        if !off && brush.filter.as_ref().is_some_and(|f| f.is_active()) {
            let tiles: Vec<TilePos> = rect.tiles().collect();
            edit.warm(&tiles);
        }
        Self::on(edit.dim(), brush, cx, cz)
    }

    fn on(dim: &Dimension, brush: &'a Brush, cx: f32, cz: f32) -> Self {
        let rect = BlockRect::around(cx, cz, brush.reach());
        // Outside the selection, nothing to weigh: every weight is 0.
        let selected = dim.selection.as_ref().map(|s| s.weights(rect).unwrap_or_else(|| vec![0; rect.width().max(0) as usize * rect.depth().max(0) as usize]));
        if selected.as_ref().is_some_and(|w| w.iter().all(|&v| v == 0)) {
            let mask = Some(crate::filter::Mask::from_weights(rect, selected.unwrap_or_default()));
            return Self { brush, cx, cz, mask, idle: true };
        }
        let mut mask = brush
            .filter
            .as_ref()
            .filter(|f| f.is_active())
            .map(|f| f.mask_rows(dim, rect, &|z, x0, x1| brush.row_span(cx, cz, z, x0, x1)));
        if let Some(selected) = selected {
            match &mut mask {
                Some(m) => m.times(&selected),
                None => mask = Some(crate::filter::Mask::from_weights(rect, selected)),
            }
        }
        Self { brush, cx, cz, mask, idle: false }
    }

    /// The columns of row `z` of `clip` the brush may change: the others
    /// weigh nothing.
    #[inline]
    fn row(&self, z: i32, clip: &BlockRect) -> std::ops::Range<i32> {
        self.brush.row_span(self.cx, self.cz, z, clip.x0, clip.x1)
    }

    /// Strength at column `(x, z)`, filter included, without the intensity.
    #[inline]
    fn weight(&self, x: i32, z: i32) -> f32 {
        let w = self.brush.weight(x as f32 + 0.5 - self.cx, z as f32 + 0.5 - self.cz);
        match &self.mask {
            Some(m) if w > 0.0 => w * m.get(x, z),
            _ => w,
        }
    }
}

/// Visit the cells of `rect` tile by tile. `f` receives the tile position and
/// the part of `rect` inside that tile.
fn clip_tiles(rect: BlockRect) -> impl Iterator<Item = (TilePos, BlockRect)> {
    rect.tiles().map(move |pos| (pos, rect.intersect(&pos.rect())))
}

/// Run `f(height, weight, x, z) -> new_height` over the brush footprint of one
/// surface of the edited level.
fn edit_heights(
    edit: &mut Edit,
    brush: &Brush,
    cx: f32,
    cz: f32,
    surface: Surface,
    f: impl Fn(f32, f32, i32, i32) -> f32 + Sync,
) {
    edit_heights_by_tile(edit, brush, cx, cz, surface, |_, _| &f);
}

/// [`edit_heights`] where the height function is made per tile:
/// `per_tile(tile, clip)` returns the function for that tile's part of the
/// footprint. Tiles are edited in parallel. Every tool that moves the
/// ground goes through here, and so keeps to the water's rule
/// ([`crate::water::keep_dry`]): a column dry before the dab stays dry, and
/// ground lowered beside water stops at its level
/// ([`crate::water::hold_banks`]), rather than the water spreading over it.
fn edit_heights_by_tile<G>(
    edit: &mut Edit,
    brush: &Brush,
    cx: f32,
    cz: f32,
    surface: Surface,
    per_tile: impl Fn(TilePos, BlockRect) -> G + Sync,
) where
    G: FnMut(f32, f32, i32, i32) -> f32,
{
    profiling::scope!("brush: heights");
    let (lo, hi) = (edit.dim().min_y as f32, edit.dim().max_y as f32);
    let surface = if edit.kind().has_bottom() {
        surface
    } else {
        Surface::Top
    };
    // Sharp height limits are kept to: the land stops on them.
    let band = brush.filter.as_ref().filter(|f| f.is_active()).and_then(|f| f.band());
    let held = |old: f32, new: f32| band.map_or(new, |b| b.hold(old, new));
    let dab = Dab::new(edit, brush, cx, cz);
    if dab.idle {
        return;
    }
    let footprint = BlockRect::around(cx, cz, brush.reach());
    // The dry columns lowered: those beside water are brought back up to
    // its level after the dab. Only the ground level holds water.
    let ground = edit.level_index() == 0;
    let banks = std::sync::Mutex::new(Vec::new());
    edit.par_tiles(footprint.tiles(), footprint, false, |pos, clip, tile| {
        let mut lowered_dry = Vec::new();
        let mut sunk = false;
        let mut f = per_tile(pos, clip);
        let Tile { top, bottom, fluid, .. } = tile;
        let top = top.dense_mut();
        let mut bottom = bottom.as_mut().map(Plane::dense_mut);
        for z in clip.z0..clip.z1 {
            for x in dab.row(z, &clip) {
                let w = dab.weight(x, z);
                if w <= 0.0 {
                    continue;
                }
                let i = local_index(x, z);
                let was = top[i];
                match (&mut bottom, surface) {
                    (None, _) => {
                        top[i] = snap_height(held(top[i], f(top[i], w, x, z)).clamp(lo, hi));
                    }
                    (Some(bottom), Surface::Top) => {
                        if top[i] > bottom[i] {
                            let h = held(top[i], f(top[i], w, x, z)).clamp(lo, hi);
                            top[i] = snap_height(h.max(bottom[i]));
                        }
                    }
                    (Some(bottom), Surface::Bottom) => {
                        if top[i] > bottom[i] {
                            let h = held(bottom[i], f(bottom[i], w, x, z)).clamp(lo, hi);
                            bottom[i] = snap_height(h.min(top[i]));
                        }
                    }
                }
                if top[i] < was {
                    let kept = crate::water::keep_dry(fluid, i, was, top[i]);
                    sunk |= kept.cleared;
                    if kept.dry && ground {
                        lowered_dry.push((x, z));
                    }
                }
            }
        }
        if sunk {
            fluid.compact();
        }
        if !lowered_dry.is_empty() {
            banks.lock().unwrap_or_else(|e| e.into_inner()).append(&mut lowered_dry);
        }
    });
    let banks = banks.into_inner().unwrap_or_else(|e| e.into_inner());
    if !banks.is_empty() {
        crate::water::hold_banks(edit, &banks);
    }
}

/// Raise (or lower, with a negative `amount`) by up to `amount` blocks.
pub fn raise(edit: &mut Edit, brush: &Brush, cx: f32, cz: f32, amount: f32, surface: Surface) {
    edit_heights(edit, brush, cx, cz, surface, |h, w, _, _| h + amount * w);
}

/// Pull the surface toward `target`.
pub fn flatten(edit: &mut Edit, brush: &Brush, cx: f32, cz: f32, target: f32, surface: Surface) {
    flatten_with(edit, brush, cx, cz, target, surface, FlattenMode::Both, None);
}

/// Which way Flatten moves the land, as WorldPainter's flatten options.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
pub enum FlattenMode {
    /// Up to the height and down to it.
    #[default]
    Both,
    /// Only the land under the height, up to it.
    RaiseOnly,
    /// Only the land over the height, down to it.
    LowerOnly,
}

impl FlattenMode {
    /// Whether land at `h` is moved toward `target`, or (once moved) was.
    fn takes(self, h: f32, target: f32) -> bool {
        match self {
            FlattenMode::Both => true,
            FlattenMode::RaiseOnly => h <= target,
            FlattenMode::LowerOnly => h >= target,
        }
    }
}

/// [`flatten`] one way or both (`mode`), and with `theme` the terrain of
/// the columns it takes painted again with what their new height calls for
/// (the top of the land only).
#[allow(clippy::too_many_arguments)]
pub fn flatten_with(edit: &mut Edit, brush: &Brush, cx: f32, cz: f32, target: f32, surface: Surface, mode: FlattenMode, theme: Option<&(dyn Fn(f32) -> TerrainId + Sync)>) {
    let k = brush.strength.clamp(0.0, 1.0);
    edit_heights(edit, brush, cx, cz, surface, |h, w, _, _| {
        if mode.takes(h, target) { h + (target - h) * (w * k).min(1.0) } else { h }
    });
    let Some(choose) = theme else { return };
    if surface == Surface::Bottom && edit.kind().has_bottom() {
        return;
    }
    let dab = Dab::new(edit, brush, cx, cz);
    if dab.idle {
        return;
    }
    let footprint = BlockRect::around(cx, cz, brush.reach());
    edit.par_tiles(footprint.tiles(), footprint, false, |_, clip, tile| {
        let slab = tile.bottom.is_some();
        for z in clip.z0..clip.z1 {
            for x in dab.row(z, &clip) {
                if dab.weight(x, z) <= 0.0 {
                    continue;
                }
                let i = local_index(x, z);
                if slab && !tile.present(i) {
                    continue;
                }
                let h = tile.top.get(i);
                if mode.takes(h, target) {
                    tile.terrain.set(i, choose(h).0);
                }
            }
        }
    });
}

/// Set the surface to exactly `target` inside the footprint.
pub fn set_height(edit: &mut Edit, brush: &Brush, cx: f32, cz: f32, target: f32, surface: Surface) {
    edit_heights(edit, brush, cx, cz, surface, |_, _, _, _| target);
}

/// Add positional noise of the given amplitude: a quick way to break up flat
/// surfaces.
pub fn roughen(
    edit: &mut Edit,
    brush: &Brush,
    cx: f32,
    cz: f32,
    amplitude: f32,
    seed: u64,
    surface: Surface,
) {
    let noise = crate::noise::Noise::new(seed);
    edit_heights(edit, brush, cx, cz, surface, |h, w, x, z| {
        let n = noise.fbm(x as f64 * 0.11, z as f64 * 0.11, 3, 2.0, 0.5) as f32;
        h + n * amplitude * w
    });
}

/// Read one surface of a level over `rect` (row-major). Missing columns
/// are NaN.
fn gather(level: &Level, rect: BlockRect, surface: Surface) -> Vec<f32> {
    let width = rect.width() as usize;
    let mut out = vec![f32::NAN; width * rect.depth() as usize];
    for (pos, clip) in clip_tiles(rect) {
        let Some(tile) = level.view(pos) else { continue };
        let top = tile.top.dense();
        let bottom = tile.bottom.as_ref().map(|b| b.dense());
        for z in clip.z0..clip.z1 {
            for x in clip.x0..clip.x1 {
                let i = local_index(x, z);
                let value = match (&bottom, surface) {
                    (None, _) => top[i],
                    (Some(b), _) if top[i] <= b[i] => f32::NAN,
                    (Some(_), Surface::Top) => top[i],
                    (Some(b), Surface::Bottom) => b[i],
                };
                out[(z - rect.z0) as usize * width + (x - rect.x0) as usize] = value;
            }
        }
    }
    out
}

/// One pass of a box filter of radius `k` over a row-major buffer of the
/// given `width`: along each of the `lines` rows, or — with `across` — along
/// each of the `lines` columns. `len` is the length of one line.
///
/// Across, the columns are run through all at once, row after row, which
/// reads the buffer in order; every column's running sum still takes the
/// same additions in the same order as one column at a time would.
pub(crate) fn box_pass(src: &[f32], dst: &mut [f32], lines: usize, len: usize, k: usize, across: bool, width: usize) {
    if across {
        let mut sum = vec![0.0f32; lines];
        let row = |i: usize| &src[i * width..][..lines];
        for i in 0..len.min(k + 1) {
            for (s, v) in sum.iter_mut().zip(row(i)) {
                *s += v;
            }
        }
        for i in 0..len {
            dst[i * width..][..lines].copy_from_slice(&sum);
            if i + k + 1 < len {
                for (s, v) in sum.iter_mut().zip(row(i + k + 1)) {
                    *s += v;
                }
            }
            if i >= k {
                for (s, v) in sum.iter_mut().zip(row(i - k)) {
                    *s -= v;
                }
            }
        }
        return;
    }
    for line in 0..lines {
        let (src, dst) = (&src[line * width..][..len], &mut dst[line * width..][..len]);
        let mut sum = 0.0f32;
        for v in &src[..len.min(k + 1)] {
            sum += v;
        }
        for i in 0..len {
            dst[i] = sum;
            if i + k + 1 < len {
                sum += src[i + k + 1];
            }
            if i >= k {
                sum -= src[i - k];
            }
        }
    }
}

/// Blend the surface toward its local average.
///
/// The averages are computed tile by tile, in parallel, from the heights
/// before the dab, so memory stays small whatever the brush size.
pub fn smooth(edit: &mut Edit, brush: &Brush, cx: f32, cz: f32, surface: Surface) {
    let surface = if edit.kind().has_bottom() {
        surface
    } else {
        Surface::Top
    };
    let k = ((brush.radius * 0.2).round() as i32).clamp(1, 12);
    let footprint = BlockRect::around(cx, cz, brush.reach());
    // Each tile's averages read the tiles around it: decoded once, here,
    // rather than by every tile next to them.
    edit.warm(&footprint.expand(k).tiles().collect::<Vec<_>>());
    let level = edit.level();
    let tiles: Vec<TilePos> = footprint.tiles().filter(|p| level.contains(*p)).collect();
    let averages: HashMap<TilePos, Vec<f32>> = tiles
        .par_iter()
        .map(|&pos| {
            let clip = footprint.intersect(&pos.rect());
            (pos, local_averages(level, clip, k, surface))
        })
        .collect();

    let strength = brush.strength.clamp(0.0, 1.0);
    edit_heights_by_tile(edit, brush, cx, cz, surface, |pos, clip| {
        let avg = averages.get(&pos);
        let cw = clip.width() as usize;
        move |h, wgt, x, z| {
            let Some(avg) = avg else { return h };
            let a = avg[(z - clip.z0) as usize * cw + (x - clip.x0) as usize];
            if a.is_nan() {
                return h;
            }
            h + (a - h) * (wgt * strength).min(1.0)
        }
    });
}

/// The average of one surface over a `(2k+1)²` window around every cell of
/// `clip` (row-major, NaN where no column is near). Missing columns (outside
/// the map, absent from a slab) are left out rather than counted as zero.
fn local_averages(level: &Level, clip: BlockRect, k: i32, surface: Surface) -> Vec<f32> {
    let rect = clip.expand(k);
    let (w, d) = (rect.width() as usize, rect.depth() as usize);
    let samples = gather(level, rect, surface);
    let mut val: Vec<f32> = samples.iter().map(|s| if s.is_nan() { 0.0 } else { *s }).collect();
    let mut cov: Vec<f32> = samples.iter().map(|s| (!s.is_nan()) as u8 as f32).collect();
    drop(samples);
    let mut tmp = vec![0f32; w * d];
    for buf in [&mut val, &mut cov] {
        box_pass(buf, &mut tmp, d, w, k as usize, false, w);
        box_pass(&tmp, buf, w, d, k as usize, true, w);
    }
    let cw = clip.width() as usize;
    let mut out = vec![f32::NAN; cw * clip.depth() as usize];
    for z in clip.z0..clip.z1 {
        for x in clip.x0..clip.x1 {
            let i = (z - rect.z0) as usize * w + (x - rect.x0) as usize;
            if cov[i] > 0.0 {
                out[(z - clip.z0) as usize * cw + (x - clip.x0) as usize] = val[i] / cov[i];
            }
        }
    }
    out
}

/// Whether a paint dab hits a cell of weight `w`: the core is solid, the
/// falloff is dithered so that repeated dabs build up like a spray.
#[inline]
/// Whether the automatic tools change column `(x, z)`: always in the core of
/// the brush, which widens with the intensity (all of it at 100%), here and
/// there along its edge so that it blends.
fn auto_hit(w: f32, strength: f32, x: i32, z: i32, salt: u64) -> bool {
    if w <= 0.0 {
        return false;
    }
    let p = if strength >= 0.99 { 1.0 } else { (w / (1.0 - strength.clamp(0.0, 0.99))).min(1.0) };
    p >= 1.0 || (hash2(x, z, salt) as f32) < p * u32::MAX as f32
}

/// A brush standing for several dabs ([`Brush::repeat`]) hits as often as
/// those dabs would have, one at least.
fn paint_hit(w: f32, brush: &Brush, x: i32, z: i32, salt: u64) -> bool {
    let p = (w * brush.strength * 2.0).min(1.0);
    if p >= 1.0 {
        return true;
    }
    let p = if brush.repeat > 1.0 { 1.0 - (1.0 - p * p).powf(brush.repeat) } else { p * p };
    (hash2(x, z, salt) as f32) < p * u32::MAX as f32
}

/// Paint `value` into a plane of the tiles under the brush. `slot`: the
/// slot of the plane, whose locked layers keep their blocks. `share`: only
/// that share of the columns, drawn once for good from the seed with it,
/// so that painting again over the same blocks paints the same columns.
#[allow(clippy::too_many_arguments)]
fn paint_plane(
    edit: &mut Edit,
    brush: &Brush,
    cx: f32,
    cz: f32,
    salt: u64,
    value: u16,
    slot: Option<crate::registry::Slot>,
    share: Option<(f32, u64)>,
    plane: impl Fn(&mut Tile) -> &mut Plane<u16> + Sync,
) {
    paint_plane_over(edit, brush, cx, cz, salt, value, slot, share, None, plane);
}

/// Rub out layer `layer` of a plane under the brush, leaving the others of
/// the slot where they are, as WorldPainter's right button does with a
/// layer. `salt` should change from dab to dab.
#[allow(clippy::too_many_arguments)]
fn erase_plane(edit: &mut Edit, brush: &Brush, cx: f32, cz: f32, salt: u64, layer: u16, slot: crate::registry::Slot, plane: impl Fn(&mut Tile) -> &mut Plane<u16> + Sync) {
    if layer != 0 {
        paint_plane_over(edit, brush, cx, cz, salt, 0, Some(slot), None, Some(layer), plane);
    }
}

/// Rub out ground cover `cover` under the brush, the others left.
pub fn erase_cover(edit: &mut Edit, brush: &Brush, cx: f32, cz: f32, cover: u16, salt: u64) {
    erase_plane(edit, brush, cx, cz, salt, cover, crate::registry::Slot::Cover, |t| &mut t.cover);
}

/// Rub out object layer `layer` under the brush, the others left.
pub fn erase_objects(edit: &mut Edit, brush: &Brush, cx: f32, cz: f32, layer: u16, salt: u64) {
    erase_plane(edit, brush, cx, cz, salt, layer, crate::registry::Slot::Objects, |t| &mut t.objects);
}

/// Rub out sub-canopy layer `layer` under the brush, the others left.
pub fn erase_understory(edit: &mut Edit, brush: &Brush, cx: f32, cz: f32, layer: u16, salt: u64) {
    erase_plane(edit, brush, cx, cz, salt, layer, crate::registry::Slot::Objects, |t| &mut t.understory);
}

/// Rub out pocket layer `layer` under the brush, the others left.
pub fn erase_pockets(edit: &mut Edit, brush: &Brush, cx: f32, cz: f32, layer: u16, salt: u64) {
    erase_plane(edit, brush, cx, cz, salt, layer, crate::registry::Slot::Pockets, |t| &mut t.pockets);
}

/// [`paint_plane`], over the columns holding `over` alone when it is given.
#[allow(clippy::too_many_arguments)]
fn paint_plane_over(
    edit: &mut Edit,
    brush: &Brush,
    cx: f32,
    cz: f32,
    salt: u64,
    value: u16,
    slot: Option<crate::registry::Slot>,
    share: Option<(f32, u64)>,
    over: Option<u16>,
    plane: impl Fn(&mut Tile) -> &mut Plane<u16> + Sync,
) {
    let dab = Dab::new(edit, brush, cx, cz);
    if dab.idle {
        return;
    }
    // A locked layer of the slot keeps its blocks.
    let locks = slot.filter(|_| !edit.locks().is_empty()).map(|s| (s, edit.locks().clone()));
    let footprint = BlockRect::around(cx, cz, brush.reach());
    edit.par_tiles(footprint.tiles(), footprint, false, |_, clip, tile| {
        let slab = tile.bottom.is_some();
        // Which slot's stacked layers the plane is, if any.
        let stacked = {
            use crate::layer_stack::Kind;
            let at = plane(tile) as *const Plane<u16>;
            if tile.stacked.is_empty() {
                None
            } else if std::ptr::eq(at, &tile.cover) {
                Some(Kind::Cover)
            } else if std::ptr::eq(at, &tile.objects) {
                Some(Kind::Objects)
            } else if std::ptr::eq(at, &tile.understory) {
                Some(Kind::Understory)
            } else {
                None
            }
        };
        for z in clip.z0..clip.z1 {
            for x in dab.row(z, &clip) {
                let w = dab.weight(x, z);
                if w <= 0.0 || !paint_hit(w, brush, x, z, salt) {
                    continue;
                }
                if let Some((share, seed)) = share
                    && hash2(x, z, seed) as f32 >= share * u32::MAX as f32
                {
                    continue;
                }
                let i = local_index(x, z);
                if slab && !tile.present(i) {
                    continue;
                }
                // The layers stacked on a column (see `layer_stack`):
                // rubbing one out takes it alone out, uncovering the cover
                // under it or leaving the next tree layer; painting over
                // takes the place of all of the slot's, none locked.
                if let Some(kind) = stacked
                    && tile.stacked.has(i)
                {
                    use crate::layer_stack::Kind;
                    let here = plane(tile).get(i);
                    if let Some(o) = over {
                        if kind == Kind::Cover {
                            if here == o {
                                let next = tile.stacked.pop_cover(i).unwrap_or(0);
                                plane(tile).set(i, next);
                            } else {
                                tile.stacked.remove(i, kind, o);
                            }
                        } else {
                            tile.stacked.remove(i, kind, o);
                            if here == o {
                                let next = tile.stacked.layers_of(i, kind, 0).first().map_or(0, |l| l.0);
                                plane(tile).set(i, next);
                            }
                        }
                        continue;
                    }
                    if let Some((slot, locks)) = &locks
                        && tile.stacked.entries(i).any(|e| e.kind == kind && locks.holds(*slot, e.layer))
                    {
                        continue;
                    }
                    if !locks.as_ref().is_some_and(|(slot, locks)| locks.holds(*slot, here)) {
                        tile.stacked.clear_kind(i, kind);
                    }
                }
                if let Some((slot, locks)) = &locks
                    && locks.holds(*slot, plane(tile).get(i))
                {
                    continue;
                }
                if over.is_some_and(|o| plane(tile).get(i) != o) {
                    continue;
                }
                plane(tile).set(i, value);
            }
        }
    });
}

/// Paint, per column, the terrain `choose` picks from the surface height
/// (used to put back the terrain the height calls for).
pub fn paint_terrain_with(
    edit: &mut Edit,
    brush: &Brush,
    cx: f32,
    cz: f32,
    salt: u64,
    choose: impl Fn(f32) -> TerrainId + Sync,
) {
    let dab = Dab::new(edit, brush, cx, cz);
    if dab.idle {
        return;
    }
    let footprint = BlockRect::around(cx, cz, brush.reach());
    edit.par_tiles(footprint.tiles(), footprint, false, |_, clip, tile| {
        let slab = tile.bottom.is_some();
        for z in clip.z0..clip.z1 {
            for x in dab.row(z, &clip) {
                let w = dab.weight(x, z);
                if w <= 0.0 || !paint_hit(w, brush, x, z, salt) {
                    continue;
                }
                let i = local_index(x, z);
                if slab && !tile.present(i) {
                    continue;
                }
                let t = choose(tile.top.get(i));
                tile.terrain.set(i, t.0);
            }
        }
    });
}

/// Paint the terrains the zones call for ([`crate::paint_rules`]): by the
/// height of each column, its slope and the water over it. Columns no zone
/// takes keep theirs.
pub fn paint_by_zones(edit: &mut Edit, brush: &Brush, cx: f32, cz: f32, salt: u64, zones: &crate::paint_rules::Resolved, (sea, lava): (i32, bool)) {
    let dab = Dab::new(edit, brush, cx, cz);
    if dab.idle {
        return;
    }
    let footprint = BlockRect::around(cx, cz, brush.reach());
    edit.par_tiles(footprint.tiles(), footprint, false, |_, clip, tile| {
        let slab = tile.bottom.is_some();
        for z in clip.z0..clip.z1 {
            for x in dab.row(z, &clip) {
                let w = dab.weight(x, z);
                if w <= 0.0 || !paint_hit(w, brush, x, z, salt) {
                    continue;
                }
                let i = local_index(x, z);
                if slab && !tile.present(i) {
                    continue;
                }
                let top = tile.top.get(i);
                let fluid = tile.fluid.get(i);
                let column = crate::paint_rules::Column { x, z, y: crate::compose::block_top(top) - 1, slope: crate::paint_rules::slope_in(&tile.top, x, z), fluid: (fluid != crate::tile::NO_FLUID).then_some(fluid as i32) };
                if let Some(t) = zones.terrain(column, sea, lava) {
                    tile.terrain.set(i, t.0);
                }
            }
        }
    });
}

/// Paint a terrain. `salt` should change from dab to dab.
pub fn paint_terrain(edit: &mut Edit, brush: &Brush, cx: f32, cz: f32, terrain: TerrainId, salt: u64) {
    paint_plane(edit, brush, cx, cz, salt, terrain.0, None, None, |t| &mut t.terrain);
}

/// Paint the matter sculpting moved in the columns under the brush, its
/// filter and the selection heeded as the ground's paint heeds them (see
/// [`crate::voxel::paint_sculpted`]): `terrain(x, z)` gives what each
/// column's matter is painted with, `None` its column's terrain again. Paint
/// laid on the ground's columns reaches what was sculpted over them this way,
/// which otherwise keeps the terrain it was made of.
pub fn paint_sculpted(edit: &mut Edit, brush: &Brush, cx: f32, cz: f32, terrain: impl Fn(i32, i32) -> Option<TerrainId> + Sync) -> usize {
    if edit.dim().voxels.is_empty() {
        return 0;
    }
    let dab = Dab::new(edit, brush, cx, cz);
    if dab.idle {
        return 0;
    }
    let footprint = BlockRect::around(cx, cz, brush.reach());
    crate::voxel::paint_sculpted_where(edit, footprint, |x, z| dab.weight(x, z) >= 0.5, terrain)
}

/// Paint a biome. `salt` should change from dab to dab.
pub fn paint_biome(edit: &mut Edit, brush: &Brush, cx: f32, cz: f32, biome: BiomeId, salt: u64) {
    paint_plane(edit, brush, cx, cz, salt, biome.0, None, None, |t| &mut t.biome);
}

/// Paint a ground cover by its number (0 removes it). `salt` should
/// change from dab to dab.
pub fn paint_cover(edit: &mut Edit, brush: &Brush, cx: f32, cz: f32, cover: u16, salt: u64) {
    paint_plane(edit, brush, cx, cz, salt, cover, Some(crate::registry::Slot::Cover), None, |t| &mut t.cover);
}

/// Paint an annotation by its number (1 to 15, WorldPainter's colours, or
/// one of the map's own up to [`crate::annotations::MAX`]; 0 removes it).
/// `salt` should change from dab to dab.
pub fn paint_annotation(edit: &mut Edit, brush: &Brush, cx: f32, cz: f32, color: u16, salt: u64) {
    paint_plane(edit, brush, cx, cz, salt, color.min(crate::annotations::MAX), None, None, |t| &mut t.annotations);
}

/// Paint annotation layer `n` (a named colour of the map's own, see
/// [`crate::annotations::AnnotationPalette::is_layer`]) under the brush,
/// over whatever else is noted there: annotation layers overlap, each a
/// layer of its own, as WorldPainter's custom annotation layers. `salt`
/// should change from dab to dab.
pub fn paint_annotation_layer(edit: &mut Edit, brush: &Brush, cx: f32, cz: f32, n: u16, salt: u64) {
    note_dabs(edit, brush, cx, cz, salt, |tile, i| tile.add_note(i, n));
}

/// Rub out annotation `n` under the brush, the others noted there left:
/// an annotation layer, or one of the colours of the column's plane.
pub fn erase_annotation(edit: &mut Edit, brush: &Brush, cx: f32, cz: f32, n: u16, salt: u64) {
    note_dabs(edit, brush, cx, cz, salt, |tile, i| tile.remove_note(i, n));
}

/// `f` on each column of the brush's dab.
fn note_dabs(edit: &mut Edit, brush: &Brush, cx: f32, cz: f32, salt: u64, f: impl Fn(&mut Tile, usize) + Sync) {
    let dab = Dab::new(edit, brush, cx, cz);
    if dab.idle {
        return;
    }
    let footprint = BlockRect::around(cx, cz, brush.reach());
    edit.par_tiles(footprint.tiles(), footprint, false, |_, clip, tile| {
        let slab = tile.bottom.is_some();
        for z in clip.z0..clip.z1 {
            for x in dab.row(z, &clip) {
                let w = dab.weight(x, z);
                if w <= 0.0 || !paint_hit(w, brush, x, z, salt) {
                    continue;
                }
                let i = local_index(x, z);
                if slab && !tile.present(i) {
                    continue;
                }
                f(tile, i);
            }
        }
    });
}

/// Paint annotation `color` along a ribbon: the columns whose middle lies
/// within half its width of its middle line (see
/// [`crate::curve::Curve::ribbon`]). A ribbon narrower than a block still
/// marks the columns it crosses. `layer`: `color` is an annotation layer,
/// painted over the others noted there (see [`paint_annotation_layer`]).
pub fn paint_annotation_ribbon(edit: &mut Edit, ribbon: &[([f32; 2], f32)], color: u16, layer: bool) {
    let color = color.min(crate::annotations::MAX);
    // The pieces of the ribbon: from one sample to the next, with their
    // half widths.
    let pieces: Vec<([f32; 2], [f32; 2], f32, f32)> = match ribbon {
        [] => return,
        [one] => vec![(one.0, one.0, one.1 / 2.0, one.1 / 2.0)],
        _ => ribbon.windows(2).map(|w| (w[0].0, w[1].0, w[0].1 / 2.0, w[1].1 / 2.0)).collect(),
    };
    let reach = |a: f32| a.max(0.71);
    let (mut x0, mut z0, mut x1, mut z1) = (f32::MAX, f32::MAX, f32::MIN, f32::MIN);
    for &(a, b, ra, rb) in &pieces {
        let r = reach(ra.max(rb));
        x0 = x0.min(a[0].min(b[0]) - r);
        z0 = z0.min(a[1].min(b[1]) - r);
        x1 = x1.max(a[0].max(b[0]) + r);
        z1 = z1.max(a[1].max(b[1]) + r);
    }
    let footprint = BlockRect::new(x0.floor() as i32, z0.floor() as i32, x1.ceil() as i32 + 1, z1.ceil() as i32 + 1);
    edit.par_tiles(footprint.tiles(), footprint, false, |_, clip, tile| {
        let slab = tile.bottom.is_some();
        for &(a, b, ra, rb) in &pieces {
            let r = reach(ra.max(rb));
            let px0 = ((a[0].min(b[0]) - r).floor() as i32).max(clip.x0);
            let px1 = ((a[0].max(b[0]) + r).ceil() as i32 + 1).min(clip.x1);
            let pz0 = ((a[1].min(b[1]) - r).floor() as i32).max(clip.z0);
            let pz1 = ((a[1].max(b[1]) + r).ceil() as i32 + 1).min(clip.z1);
            let d = [b[0] - a[0], b[1] - a[1]];
            let len2 = d[0] * d[0] + d[1] * d[1];
            for z in pz0..pz1 {
                for x in px0..px1 {
                    let p = [x as f32 + 0.5 - a[0], z as f32 + 0.5 - a[1]];
                    let t = if len2 > 0.0 { ((p[0] * d[0] + p[1] * d[1]) / len2).clamp(0.0, 1.0) } else { 0.0 };
                    let (ex, ez) = (p[0] - d[0] * t, p[1] - d[1] * t);
                    // At least the columns the line crosses (half a block's
                    // diagonal), however thin.
                    let half = (ra + (rb - ra) * t).max(0.5);
                    if ex * ex + ez * ez > half * half && !(ex.abs() <= 0.5 && ez.abs() <= 0.5) {
                        continue;
                    }
                    let i = local_index(x, z);
                    if slab && !tile.present(i) {
                        continue;
                    }
                    if layer {
                        tile.add_note(i, color);
                    } else {
                        tile.annotations.set(i, color);
                    }
                }
            }
        }
    });
}

/// Paint a sub-canopy object layer by its number (0 removes it): beside
/// the base object layer of each column, not in its place. `salt` should
/// change from dab to dab.
pub fn paint_understory(edit: &mut Edit, brush: &Brush, cx: f32, cz: f32, layer: u16, salt: u64) {
    paint_plane(edit, brush, cx, cz, salt, layer, Some(crate::registry::Slot::Objects), None, |t| &mut t.understory);
}

/// Paint the size of tree the objects standing there take: a size of
/// [`crate::registry::Registry::tree_sizes`], from 1 (0: any size). `salt` should change from dab to dab.
pub fn paint_tree_size(edit: &mut Edit, brush: &Brush, cx: f32, cz: f32, size: u16, salt: u64) {
    paint_plane(edit, brush, cx, cz, salt, size.min(crate::tile::SIZE_MAX), None, None, |t| &mut t.sizes);
}

/// Move what is painted of object layer `n` to the sub-canopy plane
/// (`under`) or back to the base one, in every tile of the level edited:
/// where the column already has a layer there, it gives its place.
/// Returns the columns moved.
pub fn move_object_layer(edit: &mut Edit, n: u16, under: bool) -> usize {
    use std::sync::atomic::{AtomicUsize, Ordering};
    // Only the tiles that have some of it, so that the step to undo holds
    // no others.
    let holds = |p: &Plane<u16>| match p.uniform_value() {
        Some(v) => v == n,
        None => p.dense().contains(&n),
    };
    let tiles: Vec<TilePos> = edit.level().positions().filter(|&p| edit.view(p).is_some_and(|t| holds(if under { &t.objects } else { &t.understory }))).collect();
    let moved = AtomicUsize::new(0);
    let everywhere = BlockRect::new(i32::MIN, i32::MIN, i32::MAX, i32::MAX);
    edit.par_tiles(tiles, everywhere, false, |_, _, tile| {
        let (from, to) = if under { (&tile.objects, &tile.understory) } else { (&tile.understory, &tile.objects) };
        if from.uniform_value().is_some_and(|v| v != n) {
            return;
        }
        let (mut from, mut to) = (from.dense().to_vec(), to.dense().to_vec());
        let mut count = 0;
        for i in 0..TILE_AREA {
            if from[i] == n {
                (from[i], to[i]) = (0, n);
                count += 1;
            }
        }
        if count > 0 {
            let (a, b) = if under { (&mut tile.objects, &mut tile.understory) } else { (&mut tile.understory, &mut tile.objects) };
            *a = Plane::from_vec(from);
            *b = Plane::from_vec(to);
            moved.fetch_add(count, Ordering::Relaxed);
        }
    });
    moved.into_inner()
}

/// Paint a cave layer of the dimension by its number (0 removes it), on
/// the ground level: where it may carve caves (see [`crate::caves`]). A
/// column painted with a locked layer keeps it. `salt` should change from
/// dab to dab.
pub fn paint_caves(edit: &mut Edit, brush: &Brush, cx: f32, cz: f32, layer: u16, salt: u64) {
    let dab = Dab::new(edit, brush, cx, cz);
    if dab.idle {
        return;
    }
    let caves = edit.dim().caves.clone();
    let locked = |v: u16| caves.get(v).is_some_and(|d| d.locked);
    let footprint = BlockRect::around(cx, cz, brush.reach());
    edit.par_tiles(footprint.tiles(), footprint, false, |_, clip, tile| {
        for z in clip.z0..clip.z1 {
            for x in dab.row(z, &clip) {
                let w = dab.weight(x, z);
                if w <= 0.0 || !paint_hit(w, brush, x, z, salt) {
                    continue;
                }
                let i = local_index(x, z);
                if !locked(tile.caves.get(i)) {
                    tile.caves.set(i, layer);
                }
            }
        }
    });
}

/// Paint cave layer `layer` (0: none) over the whole map, or over its
/// selection where it is selected by half or more (a feathered edge
/// dithered by its weight), as Edit ▸ Whole map ▸ Caves does; locked
/// layers keep their columns. Returns the columns painted.
pub fn fill_caves(edit: &mut Edit, layer: u16) -> usize {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let selection = edit.dim().selection.clone();
    let caves = edit.dim().caves.clone();
    let locked = |v: u16| caves.get(v).is_some_and(|d| d.locked);
    let tiles: Vec<TilePos> = match &selection {
        Some(sel) => sel.positions().filter(|p| edit.level().contains(*p)).collect(),
        None => edit.level().positions().collect(),
    };
    let painted = AtomicUsize::new(0);
    let everywhere = BlockRect::new(i32::MIN, i32::MIN, i32::MAX, i32::MAX);
    edit.par_tiles(tiles, everywhere, false, |pos, _, tile| {
        let weights = selection.as_ref().map(|s| crate::selection::tile_weights(s.tile(pos)));
        let (x0, z0) = pos.origin();
        let mut n = 0;
        for i in 0..TILE_AREA {
            let w = weights.as_ref().map_or(255, |w| w[i]);
            if w == 0 {
                continue;
            }
            let (x, z) = (x0 + (i % 128) as i32, z0 + (i / 128) as i32);
            if w < 255 && hash2(x, z, 0x0CA7_E5F1) as f32 >= w as f32 / 255.0 * u32::MAX as f32 {
                continue;
            }
            if tile.caves.get(i) != layer && !locked(tile.caves.get(i)) {
                tile.caves.set(i, layer);
                n += 1;
            }
        }
        tile.caves.compact();
        painted.fetch_add(n, Ordering::Relaxed);
    });
    painted.into_inner()
}

/// Paint cave layers from a raster, as a terrain graph fills them: `at(x,
/// z)` gives each column's layer (0: none) and its strength, 0 to 1. A
/// column takes the layer in a share of the columns as large as the
/// strength, the same columns for the same strength (dithered as a
/// selection's feathered edge is), so that the caves thin out where the
/// strength falls: the plane holds layer numbers only, and a layer's caves
/// fade over the share of the columns around painted with it. A column of
/// a locked layer keeps it; a column the raster leaves without a layer
/// keeps a layer painted by hand (only a graph's own are taken away). Over
/// `tiles` of the edited level (the ground's). Returns the columns changed.
pub fn fill_caves_from(edit: &mut Edit, tiles: &[TilePos], at: impl Fn(i32, i32) -> (u16, f32) + Sync) -> usize {
    fill_caves_where(edit, tiles, |x, z| Some(at(x, z)))
}

/// [`fill_caves_from`], leaving as they are the columns `at` gives `None`.
pub fn fill_caves_where(edit: &mut Edit, tiles: &[TilePos], at: impl Fn(i32, i32) -> Option<(u16, f32)> + Sync) -> usize {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let caves = edit.dim().caves.clone();
    let locked = |v: u16| caves.get(v).is_some_and(|d| d.locked);
    let by_hand = |v: u16| caves.defs().get((v as usize).wrapping_sub(1)).is_some_and(|d| d.graph.is_none());
    let changed = AtomicUsize::new(0);
    let everywhere = BlockRect::new(i32::MIN, i32::MIN, i32::MAX, i32::MAX);
    edit.par_tiles(tiles.to_vec(), everywhere, false, |pos, _, tile| {
        let (x0, z0) = pos.origin();
        let mut n = 0;
        for i in 0..TILE_AREA {
            let (x, z) = (x0 + (i % 128) as i32, z0 + (i / 128) as i32);
            let Some((layer, strength)) = at(x, z) else { continue };
            let kept = strength >= 1.0 || (strength > 0.0 && (hash2(x, z, 0x0CA7_E5F1) as f32) < strength * u32::MAX as f32);
            let value = if kept { layer } else { 0 };
            let old = tile.caves.get(i);
            if old != value && !locked(old) && !(value == 0 && by_hand(old)) {
                tile.caves.set(i, value);
                n += 1;
            }
        }
        tile.caves.compact();
        changed.fetch_add(n, Ordering::Relaxed);
    });
    changed.into_inner()
}

/// Paint cave biomes from a raster, as a terrain graph fills them: `at(x,
/// z, biomes)` gives, at the middle column of each cell of 4 × 4 columns,
/// the biomes (each with the heights it fills, `y0..y1`) and their
/// strength, 0 to 1: a cell takes them in a share of the cells as large as
/// the strength (the same cells for the same strength). Cells the raster
/// gives nothing keep what they hold. Over `tiles` of the edited level (the
/// ground's). Returns the cells changed.
pub fn fill_cave_biomes_from(edit: &mut Edit, tiles: &[TilePos], at: impl Fn(i32, i32, &mut Vec<(u16, i32, i32)>) -> f32 + Sync) -> usize {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let changed = AtomicUsize::new(0);
    let everywhere = BlockRect::new(i32::MIN, i32::MIN, i32::MAX, i32::MAX);
    let cells = crate::caves::CELLS;
    edit.par_tiles(tiles.to_vec(), everywhere, false, |pos, _, tile| {
        let (x0, z0) = pos.origin();
        let mut n = 0;
        let mut biomes = Vec::new();
        for cz in 0..cells {
            for cx in 0..cells {
                let (x, z) = (x0 + cx as i32 * 4 + 2, z0 + cz as i32 * 4 + 2);
                biomes.clear();
                let strength = at(x, z, &mut biomes);
                let kept = strength >= 1.0 || (strength > 0.0 && (hash2(x, z, 0xB10E_CA7E) as f32) < strength * u32::MAX as f32);
                if !kept {
                    continue;
                }
                for &(biome, y0, y1) in &biomes {
                    if biome != 0 && y1 > y0 {
                        n += tile.cave_biomes.paint((cx, cx + 1), (y0.div_euclid(4), (y1 + 3).div_euclid(4)), (cz, cz + 1), biome, |_, _, _| true);
                    }
                }
            }
        }
        changed.fetch_add(n, Ordering::Relaxed);
    });
    changed.into_inner()
}

/// Paint cave biome `biome` (0: none, the columns' own) from height `y0`
/// up to `y1` under the brush, on the ground level: the cells of 4 × 4 × 4
/// blocks whose middle column the brush reaches (see
/// [`crate::caves::CaveBiomes`]). `salt` should change from dab to dab.
#[allow(clippy::too_many_arguments)]
pub fn paint_cave_biome(edit: &mut Edit, brush: &Brush, cx: f32, cz: f32, biome: u16, (y0, y1): (i32, i32), salt: u64) {
    let dab = Dab::new(edit, brush, cx, cz);
    if dab.idle || y1 <= y0 {
        return;
    }
    let (cy0, cy1) = (y0.div_euclid(4), (y1 + 3).div_euclid(4));
    let footprint = BlockRect::around(cx, cz, brush.reach());
    edit.par_tiles(footprint.tiles(), footprint, false, |pos, clip, tile| {
        let (ox, oz) = pos.origin();
        let cells = crate::caves::CELLS;
        for cz in 0..cells {
            for cx in 0..cells {
                let (x, z) = (ox + cx as i32 * 4 + 2, oz + cz as i32 * 4 + 2);
                if x < clip.x0 || x >= clip.x1 || z < clip.z0 || z >= clip.z1 {
                    continue;
                }
                let w = dab.weight(x, z);
                if w <= 0.0 || !paint_hit(w, brush, x, z, salt) {
                    continue;
                }
                tile.cave_biomes.paint((cx, cx + 1), (cy0, cy1), (cz, cz + 1), biome, |_, _, _| true);
            }
        }
    });
}

/// Paint biome `biome` (0: none) above the ground under the brush: in the
/// cells of 4 × 4 × 4 blocks from `over` blocks over the highest ground of
/// each cell's columns to `up` blocks over it, and no higher than `top`
/// (exclusive), so that it follows the terrain: tree tops in a forest over
/// a desert, say.
#[allow(clippy::too_many_arguments)]
pub fn paint_biome_above(edit: &mut Edit, brush: &Brush, cx: f32, cz: f32, biome: u16, (over, up): (i32, i32), top: i32, salt: u64) {
    let dab = Dab::new(edit, brush, cx, cz);
    if dab.idle {
        return;
    }
    let footprint = BlockRect::around(cx, cz, brush.reach());
    edit.par_tiles(footprint.tiles(), footprint, false, |pos, clip, tile| {
        let (ox, oz) = pos.origin();
        let cells = crate::caves::CELLS;
        for cz in 0..cells {
            for cx in 0..cells {
                let (x, z) = (ox + cx as i32 * 4 + 2, oz + cz as i32 * 4 + 2);
                if x < clip.x0 || x >= clip.x1 || z < clip.z0 || z >= clip.z1 {
                    continue;
                }
                let w = dab.weight(x, z);
                if w <= 0.0 || !paint_hit(w, brush, x, z, salt) {
                    continue;
                }
                // The highest ground of the cell's columns: the block over
                // its top is the first of the air.
                let ground = (0..16).map(|k| crate::compose::block_top(tile.top.get(local_index(ox + cx as i32 * 4 + k % 4, oz + cz as i32 * 4 + k / 4)))).max().unwrap_or(0);
                let (cy0, cy1) = ((ground + over.max(0) + 3).div_euclid(4), ((ground + up).min(top) + 3).div_euclid(4));
                if cy1 > cy0 {
                    tile.cave_biomes.paint((cx, cx + 1), (cy0, cy1), (cz, cz + 1), biome, |_, _, _| true);
                }
            }
        }
    });
}

/// Paint cave biome `biome` (0: none) in the cells of 4 × 4 × 4 blocks whose
/// middle lies within `radius` of `center` (block coordinates): a volume
/// painted from the 3D views. Returns the cells changed.
pub fn paint_cave_biome_ball(edit: &mut Edit, center: [f32; 3], radius: f32, biome: u16) -> usize {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let r = radius.max(0.5);
    let footprint = BlockRect::around(center[0], center[2], r + 4.0);
    let (cy0, cy1) = (((center[1] - r) / 4.0).floor() as i32, ((center[1] + r) / 4.0).ceil() as i32 + 1);
    let changed = AtomicUsize::new(0);
    edit.par_tiles(footprint.tiles(), footprint, false, |pos, _, tile| {
        let (ox, oz) = pos.origin();
        let cells = crate::caves::CELLS;
        let inside = |cx: usize, cy: i32, cz: usize| {
            let m = [(ox + cx as i32 * 4 + 2) as f32 - center[0], (cy * 4 + 2) as f32 - center[1], (oz + cz as i32 * 4 + 2) as f32 - center[2]];
            m[0] * m[0] + m[1] * m[1] + m[2] * m[2] <= r * r
        };
        let n = tile.cave_biomes.paint((0, cells), (cy0, cy1), (0, cells), biome, inside);
        changed.fetch_add(n, Ordering::Relaxed);
    });
    changed.into_inner()
}

/// Paint cave biome `biome` (0: none) over the cells a box of blocks
/// `min..max` (max exclusive) reaches — a structure's, say — on the ground
/// level. Returns the cells changed.
pub fn paint_cave_biome_box(edit: &mut Edit, min: [i32; 3], max: [i32; 3], biome: u16) -> usize {
    use std::sync::atomic::{AtomicUsize, Ordering};
    if max[0] <= min[0] || max[1] <= min[1] || max[2] <= min[2] {
        return 0;
    }
    let rect = BlockRect::new(min[0], min[2], max[0], max[2]);
    let (cy0, cy1) = (min[1].div_euclid(4), (max[1] - 1).div_euclid(4) + 1);
    let changed = AtomicUsize::new(0);
    edit.par_tiles(rect.tiles(), rect, false, |pos, clip, tile| {
        let (ox, oz) = pos.origin();
        let cell = |a: i32, o: i32| ((a - o).div_euclid(4)).clamp(0, crate::caves::CELLS as i32) as usize;
        let (cx0, cx1) = (cell(clip.x0, ox), cell(clip.x1 + 3, ox));
        let (cz0, cz1) = (cell(clip.z0, oz), cell(clip.z1 + 3, oz));
        changed.fetch_add(tile.cave_biomes.paint((cx0, cx1), (cy0, cy1), (cz0, cz1), biome, |_, _, _| true), Ordering::Relaxed);
    });
    changed.into_inner()
}

/// What a stroke on a layer of the map (the map cut at a height) puts in
/// the blocks it reaches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SliceFill {
    /// Air: dig.
    Air,
    /// Rock of a terrain (`None`: the column's own, as the levels compose
    /// it).
    Rock(Option<TerrainId>),
    Water,
    Lava,
}

/// One dab on the layer of blocks at height `y` (the map cut there): the
/// blocks under the brush from `y - below` to `y + above` take `fill`, as
/// the map's sculpted blocks. `round` makes the dab a ball (an ellipsoid
/// over a brush that is not round): fewer layers away from its middle, so a
/// round brush digs a ball; otherwise a cylinder. Blocks are reached where
/// the brush weighs at least a half (its edge is hard, block by block) and
/// the selection lets it. Returns the blocks changed.
#[allow(clippy::too_many_arguments)]
pub fn paint_slice(edit: &mut Edit, brush: &Brush, cx: f32, cz: f32, y: i32, (below, above): (i32, i32), round: bool, fill: SliceFill) -> usize {
    use crate::voxel::{ChunkPos, SIZE};
    use std::sync::atomic::{AtomicUsize, Ordering};
    let dab = Dab::new(edit, brush, cx, cz);
    if dab.idle {
        return 0;
    }
    let (min_y, max_y) = (edit.dim().min_y, edit.dim().max_y);
    let rect = BlockRect::around(cx, cz, brush.reach());
    let (w, d) = (rect.width().max(0) as usize, rect.depth().max(0) as usize);
    // Each column's reach up and down from `y`, or none.
    let r = brush.radius.max(0.5);
    let mut reach: Vec<Option<(i32, i32)>> = vec![None; w * d];
    for j in 0..d {
        for i in 0..w {
            let (x, z) = (rect.x0 + i as i32, rect.z0 + j as i32);
            if dab.weight(x, z) < 0.5 {
                continue;
            }
            let (lo, hi) = if round {
                let t = ((x as f32 + 0.5 - cx).hypot(z as f32 + 0.5 - cz) / r).min(1.0);
                let k = (1.0 - t * t).max(0.0).sqrt();
                ((below as f32 * k).round() as i32, (above as f32 * k).round() as i32)
            } else {
                (below, above)
            };
            let (a, b) = ((y - lo).max(min_y), (y + hi).min(max_y - 1));
            if a <= b {
                reach[j * w + i] = Some((a, b));
            }
        }
    }
    let (ya, yb) = ((y - below).max(min_y), (y + above).min(max_y - 1));
    if ya > yb || reach.iter().all(Option::is_none) {
        return 0;
    }
    let mut chunks = Vec::new();
    for cz in rect.z0.div_euclid(SIZE)..=(rect.z1 - 1).div_euclid(SIZE) {
        for cx in rect.x0.div_euclid(SIZE)..=(rect.x1 - 1).div_euclid(SIZE) {
            for cy in ya.div_euclid(SIZE)..=yb.div_euclid(SIZE) {
                chunks.push(ChunkPos::new(cx, cy, cz));
            }
        }
    }
    // Chunks of columns the brush leaves alone are not made.
    chunks.retain(|p| {
        let (x0, _, z0) = p.origin();
        (0..SIZE).any(|lz| (0..SIZE).any(|lx| {
            let (x, z) = (x0 + lx, z0 + lz);
            x >= rect.x0 && x < rect.x1 && z >= rect.z0 && z < rect.z1 && reach[(z - rect.z0) as usize * w + (x - rect.x0) as usize].is_some()
        }))
    });
    let changed = AtomicUsize::new(0);
    edit.par_voxels(&chunks, |pos, chunk| {
        let (x0, y0, z0) = pos.origin();
        let mut n = 0;
        for lz in 0..SIZE {
            for lx in 0..SIZE {
                let (x, z) = (x0 + lx, z0 + lz);
                if x < rect.x0 || x >= rect.x1 || z < rect.z0 || z >= rect.z1 {
                    continue;
                }
                let Some((a, b)) = reach[(z - rect.z0) as usize * w + (x - rect.x0) as usize] else { continue };
                for ly in (a - y0).max(0)..=(b - y0).min(SIZE - 1) {
                    let before = (chunk.get(lx, ly, lz), chunk.fluid(lx, ly, lz), chunk.terrain(lx, ly, lz));
                    match fill {
                        SliceFill::Air => {
                            chunk.set(lx, ly, lz, 0);
                            chunk.set_fluid(lx, ly, lz, None);
                        }
                        SliceFill::Rock(t) => {
                            chunk.set_fluid(lx, ly, lz, None);
                            chunk.set(lx, ly, lz, 255);
                            chunk.set_terrain(lx, ly, lz, t);
                        }
                        SliceFill::Water | SliceFill::Lava => {
                            chunk.set(lx, ly, lz, 0);
                            chunk.set_fluid(lx, ly, lz, Some(if fill == SliceFill::Water { crate::voxel::Fluid::Water } else { crate::voxel::Fluid::Lava }));
                        }
                    }
                    if (chunk.get(lx, ly, lz), chunk.fluid(lx, ly, lz), chunk.terrain(lx, ly, lz)) != before {
                        n += 1;
                    }
                }
            }
        }
        changed.fetch_add(n, Ordering::Relaxed);
    });
    changed.into_inner()
}

/// Paint a layer of underground pockets by its number (0 removes it), on
/// the ground level. `salt` should change from dab to dab.
pub fn paint_pockets(edit: &mut Edit, brush: &Brush, cx: f32, cz: f32, layer: u16, salt: u64) {
    paint_plane(edit, brush, cx, cz, salt, layer, Some(crate::registry::Slot::Pockets), None, |t| &mut t.pockets);
}

/// Paint stream `n` (0 rubs the streams out) into the streams plane; the
/// stream itself is made by [`crate::streams::apply`]. `salt` should change
/// from dab to dab.
pub fn paint_streams(edit: &mut Edit, brush: &Brush, cx: f32, cz: f32, n: u16, salt: u64) {
    // Its whole footprint, not scattered by the strength: a stream with
    // holes would be shallow and broken.
    let hard = Brush { strength: 1.0, profile: crate::brush::Profile::Constant, ..brush.clone() };
    paint_plane(edit, &hard, cx, cz, salt, n, None, None, |t| &mut t.streams);
}

/// Paint where the land's steps are smoothed with slabs: `value` is one of
/// [`crate::shapes::value`] (0 rubs them out). `salt` should change from
/// dab to dab.
pub fn paint_slabs(edit: &mut Edit, brush: &Brush, cx: f32, cz: f32, value: u16, salt: u64) {
    paint_plane(edit, brush, cx, cz, salt, value, None, None, |t| &mut t.slabs);
}

/// Paint an object layer by its number (0 removes it). `salt` should
/// change from dab to dab.
pub fn paint_objects(edit: &mut Edit, brush: &Brush, cx: f32, cz: f32, layer: u16, salt: u64) {
    paint_plane(edit, brush, cx, cz, salt, layer, Some(crate::registry::Slot::Objects), None, |t| &mut t.objects);
}

/// Paint the parts of a combined layer (see
/// [`crate::combined::CombinedDef::to_paint`]), each into its slot as its
/// own tool paints it, over its share of the columns; a part of layer 0
/// rubs its slot out. Underground pockets are in the rock of the ground:
/// paint them with an edit of the ground level. `salt` should change from
/// dab to dab.
pub fn paint_parts(edit: &mut Edit, brush: &Brush, cx: f32, cz: f32, parts: &[crate::combined::Component], salt: u64) {
    use crate::combined::Part;
    use crate::registry::Slot;
    for c in parts {
        let share = (c.share < 1.0).then_some((c.share.max(0.0), 0x636f_6d62_696e_6564 ^ (c.part as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15)));
        match c.part {
            Part::Terrain => paint_plane(edit, brush, cx, cz, salt, c.layer, None, share, |t| &mut t.terrain),
            Part::Biome => paint_plane(edit, brush, cx, cz, salt, c.layer, None, share, |t| &mut t.biome),
            Part::Cover => paint_plane(edit, brush, cx, cz, salt, c.layer, Some(Slot::Cover), share, |t| &mut t.cover),
            Part::Trees => paint_plane(edit, brush, cx, cz, salt, c.layer, Some(Slot::Objects), share, |t| &mut t.objects),
            Part::Under => paint_plane(edit, brush, cx, cz, salt, c.layer, Some(Slot::Objects), share, |t| &mut t.understory),
            Part::Size => paint_plane(edit, brush, cx, cz, salt, c.layer.min(crate::tile::SIZE_MAX), None, share, |t| &mut t.sizes),
            Part::Pockets => paint_plane(edit, brush, cx, cz, salt, c.layer, Some(Slot::Pockets), share, |t| &mut t.pockets),
        }
    }
}

/// Paint the terrains of a pattern under the brush (see
/// [`crate::pattern`]). `salt` should change from dab to dab.
pub fn paint_pattern(edit: &mut Edit, brush: &Brush, cx: f32, cz: f32, salt: u64, pattern: &crate::pattern::PatternSampler) {
    let dab = Dab::new(edit, brush, cx, cz);
    if dab.idle {
        return;
    }
    let footprint = BlockRect::around(cx, cz, brush.reach());
    edit.par_tiles(footprint.tiles(), footprint, false, |_, clip, tile| {
        let slab = tile.bottom.is_some();
        for z in clip.z0..clip.z1 {
            for x in dab.row(z, &clip) {
                let w = dab.weight(x, z);
                if w <= 0.0 || !paint_hit(w, brush, x, z, salt) {
                    continue;
                }
                let i = local_index(x, z);
                if slab && !tile.present(i) {
                    continue;
                }
                if let Some(t) = pattern.terrain(x, z) {
                    tile.terrain.set(i, t.0);
                }
            }
        }
    });
}

/// Paint a gradient of terrains under the brush (see [`crate::gradient`]):
/// each column takes the band its distance to the boundary (or to the
/// brush's centre) says. `sides` is the stroke's: what side of the
/// boundary each column was on when the stroke began. `salt` should change
/// from dab to dab.
#[allow(clippy::too_many_arguments)]
pub fn paint_gradient(
    edit: &mut Edit,
    brush: &Brush,
    cx: f32,
    cz: f32,
    salt: u64,
    gradient: &crate::gradient::GradientSampler,
    layout: crate::gradient::Layout,
    sides: &mut crate::gradient::Sides,
) {
    let dab = Dab::new(edit, brush, cx, cz);
    if dab.idle {
        return;
    }
    let footprint = BlockRect::around(cx, cz, brush.reach());
    let level = edit.level_index();
    // Square by square, each whole tiles: a giant brush never holds more
    // than one square's distances at once.
    const SQUARE: i32 = 1024;
    let squares = |lo: i32, hi: i32| lo.div_euclid(SQUARE)..=(hi - 1).div_euclid(SQUARE);
    for sz in squares(footprint.z0, footprint.z1) {
        for sx in squares(footprint.x0, footprint.x1) {
            let square = footprint.intersect(&BlockRect::new(sx * SQUARE, sz * SQUARE, (sx + 1) * SQUARE, (sz + 1) * SQUARE));
            if square.is_empty() {
                continue;
            }
            let at = crate::gradient::positions(edit.dim(), level, gradient, layout, sides, square, cx, cz, brush.reach());
            if at.iter().all(|p| p.is_nan()) {
                continue;
            }
            // The heights, for the bands' highest lines.
            let heights = gradient.has_max_height().then(|| crate::filter::heights_and_slopes(edit.dim(), square, false).0);
            let sw = square.width() as usize;
            edit.par_tiles(square.tiles(), square, false, |_, clip, tile| {
                let slab = tile.bottom.is_some();
                for z in clip.z0..clip.z1 {
                    for x in dab.row(z, &clip) {
                        let p = at[(z - square.z0) as usize * sw + (x - square.x0) as usize];
                        if p.is_nan() {
                            continue;
                        }
                        let w = dab.weight(x, z);
                        if w <= 0.0 || !paint_hit(w, brush, x, z, salt) {
                            continue;
                        }
                        let i = local_index(x, z);
                        if slab && !tile.present(i) {
                            continue;
                        }
                        let h = heights.as_ref().map_or(f32::NAN, |h| h[(z - square.z0) as usize * sw + (x - square.x0) as usize]);
                        if let Some(t) = gradient.terrain_at(p, x, z, h) {
                            tile.terrain.set(i, t.0);
                        }
                    }
                }
            });
        }
    }
}

/// Lay a gradient by slope (see [`crate::gradient::SlopeLayout`]) over the
/// selection when there is one (its soft edge dithered), over the whole
/// level otherwise: every column takes the band its slope, and its height,
/// call for. Square by square, so that a large map takes bounded memory.
/// Returns how many columns changed.
pub fn fill_gradient_by_slope(edit: &mut Edit, gradient: &crate::gradient::GradientSampler) -> usize {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let selection = edit.dim().selection.clone();
    let bounds = match &selection {
        Some(sel) => sel.bounds(),
        None => edit.level().bounds().map(|(lo, hi)| BlockRect::new(lo.x * TILE_SIZE, lo.z * TILE_SIZE, (hi.x + 1) * TILE_SIZE, (hi.z + 1) * TILE_SIZE)),
    };
    let Some(bounds) = bounds else { return 0 };
    let g = gradient.gradient();
    let changed = AtomicUsize::new(0);
    const SQUARE: i32 = 1024;
    let squares = |lo: i32, hi: i32| lo.div_euclid(SQUARE)..=(hi - 1).div_euclid(SQUARE);
    for sz in squares(bounds.z0, bounds.z1) {
        for sx in squares(bounds.x0, bounds.x1) {
            let square = bounds.intersect(&BlockRect::new(sx * SQUARE, sz * SQUARE, (sx + 1) * SQUARE, (sz + 1) * SQUARE));
            let tiles: Vec<TilePos> = square.tiles().filter(|p| edit.level().contains(*p) && selection.as_ref().is_none_or(|s| s.weights(p.rect()).is_some())).collect();
            if tiles.is_empty() {
                continue;
            }
            let (heights, slopes) = crate::filter::heights_and_slopes(edit.dim(), square, true);
            let sw = square.width() as usize;
            edit.par_tiles(tiles, square, false, |_, clip, tile| {
                let slab = tile.bottom.is_some();
                let mut n = 0;
                for z in clip.z0..clip.z1 {
                    for x in clip.x0..clip.x1 {
                        if let Some(sel) = &selection {
                            let w = sel.weight(x, z);
                            if w <= 0.0 || (w < 1.0 && crate::compose::hash2(x, z, 0x005e_1ec7) as f32 / u32::MAX as f32 >= w) {
                                continue;
                            }
                        }
                        let at = (z - square.z0) as usize * sw + (x - square.x0) as usize;
                        let p = g.slope_position(slopes[at]);
                        if p.is_nan() {
                            continue;
                        }
                        let i = local_index(x, z);
                        if slab && !tile.present(i) {
                            continue;
                        }
                        if let Some(t) = gradient.terrain_at(p, x, z, heights[at])
                            && tile.terrain.get(i) != t.0
                        {
                            tile.terrain.set(i, t.0);
                            n += 1;
                        }
                    }
                }
                changed.fetch_add(n, Ordering::Relaxed);
            });
        }
    }
    changed.into_inner()
}

/// What a pattern would paint under a brush, for a picture of it drawn
/// over the map (see [`pattern_preview`]).
#[derive(Debug, Clone, PartialEq)]
pub struct PatternPreview {
    /// The brush's footprint.
    pub rect: BlockRect,
    /// Columns from one sample to the next, each way.
    pub step: i32,
    /// Samples across and down, from the footprint's corner.
    pub size: [usize; 2],
    /// The terrain of each sample, row by row; `None` off the brush.
    pub cells: Vec<Option<TerrainId>>,
}

/// What `pattern` would paint under the brush at `(cx, cz)`: every
/// `step`-th column of the footprint each way, the fewest that keeps the
/// picture within `max` samples a side. When every column is looked at,
/// the brush's filter counts too.
pub fn pattern_preview(dim: &Dimension, brush: &Brush, cx: f32, cz: f32, pattern: &crate::pattern::PatternSampler, max: usize) -> PatternPreview {
    use rayon::prelude::*;
    let rect = BlockRect::around(cx, cz, brush.reach());
    let side = rect.width().max(rect.depth()).max(1) as usize;
    let step = side.div_ceil(max.max(1)).max(1);
    let size = [(rect.width().max(0) as usize).div_ceil(step), (rect.depth().max(0) as usize).div_ceil(step)];
    let dab = (step == 1).then(|| Dab::on(dim, brush, cx, cz));
    let step = step as i32;
    let cells = (0..size[0] * size[1])
        .into_par_iter()
        .map(|k| {
            // The column in the middle of the sample's square.
            let x = rect.x0 + (k % size[0]) as i32 * step + step / 2;
            let z = rect.z0 + (k / size[0]) as i32 * step + step / 2;
            let w = match &dab {
                Some(dab) => dab.weight(x, z),
                None => brush.weight(x as f32 + 0.5 - cx, z as f32 + 0.5 - cz),
            };
            if w > 0.0 { pattern.terrain(x, z) } else { None }
        })
        .collect();
    PatternPreview { rect, step, size, cells }
}

/// Give the columns under the brush the biome their land calls for (see
/// [`crate::auto`]), as `classes` (for biomes) has it, worked out where it
/// is not yet. `salt` should change from dab to dab. Returns how many
/// columns changed.
pub fn auto_biome(edit: &mut Edit, brush: &Brush, cx: f32, cz: f32, salt: u64, reader: &crate::auto::Reader, classes: &mut crate::auto::Classes) -> usize {
    auto_apply(edit, brush, cx, cz, salt, reader, classes, |t| &mut t.biome)
}

/// Paint the columns under the brush with the terrain their biome calls
/// for (see [`crate::auto`]), as `classes` (for terrains) has it. `salt`
/// should change from dab to dab. Returns how many columns changed.
pub fn auto_paint(edit: &mut Edit, brush: &Brush, cx: f32, cz: f32, salt: u64, reader: &crate::auto::Reader, classes: &mut crate::auto::Classes) -> usize {
    auto_apply(edit, brush, cx, cz, salt, reader, classes, |t| &mut t.terrain)
}

#[allow(clippy::too_many_arguments)]
fn auto_apply(
    edit: &mut Edit,
    brush: &Brush,
    cx: f32,
    cz: f32,
    salt: u64,
    reader: &crate::auto::Reader,
    classes: &mut crate::auto::Classes,
    plane: impl Fn(&mut Tile) -> &mut crate::plane::Plane<u16> + Sync,
) -> usize {
    let footprint = BlockRect::around(cx, cz, brush.reach());
    classes.ensure(edit.dim(), reader, footprint);
    let dab = Dab::new(edit, brush, cx, cz);
    if dab.idle {
        return 0;
    }
    let classes = &*classes;
    let changed = std::sync::atomic::AtomicUsize::new(0);
    edit.par_tiles(footprint.tiles(), footprint, false, |pos, clip, tile| {
        let Some(values) = classes.tile(pos) else { return };
        let slab = tile.bottom.is_some();
        let mut n = 0;
        for z in clip.z0..clip.z1 {
            for x in dab.row(z, &clip) {
                let w = dab.weight(x, z);
                if !auto_hit(w, brush.strength, x, z, salt) {
                    continue;
                }
                let i = local_index(x, z);
                let v = values[i];
                if v == u16::MAX || slab && !tile.present(i) {
                    continue;
                }
                let plane = plane(tile);
                if plane.get(i) != v {
                    plane.set(i, v);
                    n += 1;
                }
            }
        }
        changed.fetch_add(n, std::sync::atomic::Ordering::Relaxed);
    });
    changed.into_inner()
}

/// What an automatic tool would do to a column under the brush.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preview {
    /// Off the brush.
    Outside,
    /// Under it, left as it is.
    Same,
    /// Given this terrain (or biome).
    Becomes(u16),
}

impl Preview {
    pub fn becomes(self) -> Option<u16> {
        match self {
            Preview::Becomes(v) => Some(v),
            _ => None,
        }
    }
}

/// What the automatic tools would change under the brush at `(cx, cz)`:
/// the footprint, and for each of its columns (row by row) the terrain
/// (`biomes` false) or biome it would get.
pub fn auto_preview(dim: &Dimension, brush: &Brush, cx: f32, cz: f32, reader: &crate::auto::Reader, biomes: bool) -> (BlockRect, Vec<Preview>) {
    let mut classes = crate::auto::Classes::new(biomes);
    classes.ensure(dim, reader, BlockRect::around(cx, cz, brush.reach()));
    auto_preview_with(dim, brush, cx, cz, &classes, 1)
}

/// [`auto_preview_with`], `classes` first worked out wherever the brush
/// reaches (a turned square or image brush reaches past its radius, into
/// its corners).
pub fn auto_preview_ensured(dim: &Dimension, brush: &Brush, cx: f32, cz: f32, reader: &crate::auto::Reader, classes: &mut crate::auto::Classes, step: i32) -> (BlockRect, Vec<Preview>) {
    classes.ensure(dim, reader, BlockRect::around(cx, cz, brush.reach()));
    auto_preview_with(dim, brush, cx, cz, classes, step)
}

/// [`auto_preview`] from what `classes` worked out (see
/// [`crate::auto::Classes::ensure`]), a column every `step` blocks each way
/// (a preview need not be finer than the screen: the first column of each
/// `step` × `step` square): the footprint, and the samples row by row,
/// ⌈`footprint.width()` / `step`⌉ a row.
pub fn auto_preview_with(dim: &Dimension, brush: &Brush, cx: f32, cz: f32, classes: &crate::auto::Classes, step: i32) -> (BlockRect, Vec<Preview>) {
    let step = step.max(1);
    let dab = Dab::on(dim, brush, cx, cz);
    let footprint = BlockRect::around(cx, cz, brush.reach());
    let (w, d) = ((footprint.width() + step - 1) / step, (footprint.depth() + step - 1) / step);
    // The samples whose coordinate, from `lo`, is within a..b.
    let samples = |lo: i32, n: i32, a: i32, b: i32| ((a - lo + step - 1) / step).min(n)..((b - lo + step - 1) / step).min(n);
    let biomes = classes.biomes();
    // Tile by tile, each read once.
    let parts: Vec<Vec<(usize, Preview)>> = footprint
        .tiles()
        .collect::<Vec<_>>()
        .into_par_iter()
        .map(|pos| {
            let clip = footprint.intersect(&pos.rect());
            let mut out = Vec::new();
            // No tile: off the map, where the brush changes nothing.
            let Some(ground) = dim.ground().view(pos) else { return out };
            for j in samples(footprint.z0, d, clip.z0, clip.z1) {
                let z = footprint.z0 + j * step;
                for i in samples(footprint.x0, w, clip.x0, clip.x1) {
                    let x = footprint.x0 + i * step;
                    if dab.weight(x, z) <= 0.0 {
                        continue;
                    }
                    let k = (j * w + i) as usize;
                    let Some(new) = classes.get(x, z) else {
                        out.push((k, Preview::Same));
                        continue;
                    };
                    let cell = local_index(x, z);
                    let old = if biomes { ground.biome.get(cell) } else { ground.terrain.get(cell) };
                    out.push((k, if old != new { Preview::Becomes(new) } else { Preview::Same }));
                }
            }
            out
        })
        .collect();
    let mut out = vec![Preview::Outside; (w * d) as usize];
    for (k, p) in parts.into_iter().flatten() {
        out[k] = p;
    }
    (footprint, out)
}

/// Set the fluid surface (or [`NO_FLUID`]) under the whole footprint.
pub fn set_fluid(edit: &mut Edit, brush: &Brush, cx: f32, cz: f32, level: i16) {
    let dab = Dab::new(edit, brush, cx, cz);
    if dab.idle {
        return;
    }
    let footprint = BlockRect::around(cx, cz, brush.reach());
    edit.par_tiles(footprint.tiles(), footprint, false, |_, clip, tile| {
        for z in clip.z0..clip.z1 {
            for x in dab.row(z, &clip) {
                if dab.weight(x, z) > 0.0 {
                    tile.fluid.set(local_index(x, z), level);
                }
            }
        }
    });
}

/// Add a lens-shaped slab to a solid or carve level: full `thickness` at the
/// brush core, thinning out along the falloff. Existing columns only grow.
/// Slabs are only created above ground tiles, i.e. inside the map.
pub fn stamp_slab(edit: &mut Edit, brush: &Brush, cx: f32, cz: f32, anchor: Anchor, thickness: f32) {
    if edit.kind() == LevelKind::Ground {
        return;
    }
    let (lo, hi) = (edit.dim().min_y as f32, edit.dim().max_y as f32);
    let rect = BlockRect::around(cx, cz, brush.reach());
    let dab = Dab::new(edit, brush, cx, cz);
    if dab.idle {
        return;
    }
    let inside: Vec<TilePos> = rect.tiles().filter(|p| edit.dim().ground().contains(*p)).collect();
    edit.par_tiles_with(inside, rect, true, |pos, clip, tile, others| {
        let Tile { top, bottom, .. } = tile;
        let Some(bottom) = bottom else { return };
        let (top, bottom) = (top.dense_mut(), bottom.dense_mut());
        let ground = others.get(0).and_then(|g| g.view(pos));
        let ground = ground.as_ref().map(|g| g.top.dense());
        for z in clip.z0..clip.z1 {
            for x in dab.row(z, &clip) {
                let w = dab.weight(x, z);
                let half = thickness * 0.5 * w;
                if half < 0.5 {
                    continue; // thinner than a block: nothing to show
                }
                let i = local_index(x, z);
                let centre = match anchor {
                    Anchor::Absolute(y) => y,
                    Anchor::Ground(offset) => match &ground {
                        Some(g) => g[i] + offset,
                        None => continue,
                    },
                };
                let new_top = snap_height((centre + half).clamp(lo, hi));
                let new_bottom = snap_height((centre - half).clamp(lo, hi));
                if top[i] > bottom[i] {
                    top[i] = top[i].max(new_top);
                    bottom[i] = bottom[i].min(new_bottom);
                } else {
                    top[i] = new_top;
                    bottom[i] = new_bottom;
                }
            }
        }
    });
    // Tiles the footprint's bounding box touched without adding a column.
    edit.prune_empty(rect.tiles());
}

/// Remove the columns of a slab level under the footprint.
pub fn erase_slab(edit: &mut Edit, brush: &Brush, cx: f32, cz: f32) {
    if edit.kind() == LevelKind::Ground {
        return;
    }
    let dab = Dab::new(edit, brush, cx, cz);
    if dab.idle {
        return;
    }
    let rect = BlockRect::around(cx, cz, brush.reach());
    edit.par_tiles(rect.tiles(), rect, false, |_, clip, tile| {
        let Tile { top, bottom, .. } = tile;
        let Some(bottom) = bottom else { return };
        let (top, bottom) = (top.dense_mut(), bottom.dense_mut());
        for z in clip.z0..clip.z1 {
            for x in dab.row(z, &clip) {
                if dab.weight(x, z) > 0.0 {
                    let i = local_index(x, z);
                    top[i] = 0.0;
                    bottom[i] = 0.0;
                }
            }
        }
    });
    edit.prune_empty(rect.tiles());
}

/// Elevation of one surface of a level at a block column.
pub fn height_at(dim: &Dimension, level: usize, x: i32, z: i32, surface: Surface) -> Option<f32> {
    let tile = dim.levels.get(level)?.view(TilePos::containing(x, z))?;
    let i = local_index(x, z);
    match (&tile.bottom, surface) {
        (None, _) => Some(tile.top.get(i)),
        (Some(_), _) if !tile.present(i) => None,
        (Some(_), Surface::Top) => Some(tile.top.get(i)),
        (Some(b), Surface::Bottom) => Some(b.get(i)),
    }
}

// ------------------------------------------------------------ flood fill --

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flood {
    /// Fill the connected basin up to this fluid surface elevation.
    Fill(i16),
    /// Remove the connected body of fluid.
    Drain,
    /// Take the top layer off the connected body of fluid standing at this
    /// level: it stands a block lower, and the columns where that is
    /// ground go dry.
    Lower(i16),
}

/// The height water floods a column from: the whole block under its
/// precise height. A column whose top block is a piece of layers or a slab
/// under the waterline (its height between a level's half block and the
/// level) is under the water too: its piece is waterlogged when exported,
/// so that the water reaches the shallowest step of layered ground. Within
/// a sixteenth of a whole block counts as that block.
pub fn wet_top(h: f32) -> i32 {
    (h + 0.0625).floor() as i32
}

/// Whether water level `fluid` stands over ground at precise height `h`.
/// On a `layered` map (smoothed with layers and slabs) the water stands
/// over the piece of a column whose top block lies under its waterline, as
/// Flood lays it ([`wet_top`]) and the export waterlogs that piece; on
/// another map the column's top is the whole block its height rounds to.
#[inline]
pub fn under_water(h: f32, fluid: i16, layered: bool) -> bool {
    fluid != NO_FLUID && fluid as i32 > if layered { wet_top(h) } else { block_top(h) }
}

struct FloodTile {
    pos: TilePos,
    top: Vec<i32>,
    fluid: Vec<i16>,
    changed: bool,
}

struct FloodGrid<'a> {
    dim: &'a Dimension,
    /// The selection the fill keeps to: columns under half its weight are
    /// walls.
    selection: Option<&'a crate::selection::Selection>,
    tiles: Vec<FloodTile>,
    lookup: HashMap<TilePos, Option<usize>>,
    last: Option<(TilePos, usize)>,
    /// A column [`Flood::Lower`] left water on.
    kept: Option<(i32, i32)>,
}

impl FloodGrid<'_> {
    fn tile(&mut self, pos: TilePos) -> Option<usize> {
        if let Some((p, i)) = self.last
            && p == pos
        {
            return Some(i);
        }
        let dim = self.dim;
        let tiles = &mut self.tiles;
        let slot = *self.lookup.entry(pos).or_insert_with(|| {
            let tile = dim.ground().view(pos)?;
            tiles.push(FloodTile {
                pos,
                top: tile.top.dense().iter().map(|&h| wet_top(h)).collect(),
                fluid: tile.fluid.dense().into_owned(),
                changed: false,
            });
            Some(tiles.len() - 1)
        });
        if let Some(i) = slot {
            self.last = Some((pos, i));
        }
        slot
    }

    /// Flood the cell if `mode` applies to it. Returns whether it did.
    #[inline]
    fn visit(&mut self, x: i32, z: i32, mode: Flood) -> bool {
        if self.selection.is_some_and(|s| s.get(x, z) < crate::selection::HALF) {
            return false;
        }
        let Some(t) = self.tile(TilePos::containing(x, z)) else {
            return false;
        };
        let tile = &mut self.tiles[t];
        let i = local_index(x, z);
        let (top, fluid) = (tile.top[i], tile.fluid[i]);
        let new = match mode {
            Flood::Fill(level) => {
                // Needs room for water, and must not already be that deep.
                if top >= level as i32 || (fluid != NO_FLUID && fluid >= level) {
                    return false;
                }
                level
            }
            Flood::Drain => {
                if fluid == NO_FLUID || (fluid as i32) <= top {
                    return false;
                }
                NO_FLUID
            }
            Flood::Lower(level) => {
                if fluid != level || (fluid as i32) <= top {
                    return false;
                }
                if top < level as i32 - 1 {
                    self.kept.get_or_insert((x, z));
                    level - 1
                } else {
                    NO_FLUID
                }
            }
        };
        tile.fluid[i] = new;
        tile.changed = true;
        true
    }
}

/// The level water poured at `(x, z)` rises to before it spills: the
/// hollow around it filled lowest first, up to the lowest point of its rim
/// (the water of a lake in it counts as ground at its surface). A fluid
/// level, as [`Flood::Fill`] takes it; `None` where the column is not in a
/// hollow and water poured there runs away. A hollow of more than `cap`
/// columns is filled to the level reached by then.
pub fn spill_level(dim: &Dimension, x: i32, z: i32, cap: usize) -> Option<i16> {
    spill(dim, x, z, cap)?.0
}

/// [`spill_level`] over a hollow of at most `cap` columns: `None` when the
/// hollow is larger (or the column off the map), `Some(None)` where water
/// poured runs away.
pub fn spill_level_within(dim: &Dimension, x: i32, z: i32, cap: usize) -> Option<Option<i16>> {
    spill(dim, x, z, cap).filter(|s| !s.1).map(|s| s.0)
}

/// The spill level, and whether the hollow was larger than `cap` columns.
fn spill(dim: &Dimension, x: i32, z: i32, cap: usize) -> Option<(Option<i16>, bool)> {
    use std::cmp::Reverse;
    use std::collections::{BinaryHeap, HashSet};
    let mut ground = crate::river::Ground::new(dim.ground());
    let mut height = |x: i32, z: i32| ground.at(x, z).map(|(h, w)| w.map_or(block_top(h), |w| (w as i32).max(block_top(h))));
    let start = height(x, z)?;
    let mut level = start;
    let mut seen: HashSet<(i32, i32)> = HashSet::from([(x, z)]);
    let mut heap = BinaryHeap::from([Reverse((start, x, z))]);
    let mut inside = 0usize;
    let mut capped = false;
    while let Some(Reverse((h, cx, cz))) = heap.pop() {
        if h < level {
            // Lower than the water: it runs out here.
            break;
        }
        level = level.max(h);
        inside += 1;
        if inside > cap {
            capped = true;
            break;
        }
        for (dx, dz) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
            let n = (cx + dx, cz + dz);
            if seen.insert(n) {
                match height(n.0, n.1) {
                    Some(nh) => heap.push(Reverse((nh, n.0, n.1))),
                    // Off the map: the water runs off at this level.
                    None => heap.push(Reverse((i32::MIN, n.0, n.1))),
                }
            }
        }
    }
    Some(((level > start).then(|| level.clamp(i16::MIN as i32, i16::MAX as i32) as i16), capped))
}

/// A flood that would change more than its limit of columns: it changes
/// none. Stopped halfway, the water it laid would stand cut off where it
/// stopped, a wall of water over the land and the water beyond.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TooMany;

/// Flood-fill fluid on the ground level starting from column `(x, z)`.
///
/// Returns the number of columns changed. The fill stops at the edge of the
/// map; one that would change more than `max_cells` columns changes none.
pub fn flood_fill(edit: &mut Edit, x: i32, z: i32, mode: Flood, max_cells: usize) -> Result<usize, TooMany> {
    if edit.level_index() != 0 {
        return Ok(0);
    }
    let (filled, changed, _) = flood_plan(edit.dim(), x, z, mode, max_cells)?;
    write_plan(edit, changed);
    Ok(filled)
}

fn write_plan(edit: &mut Edit, changed: Vec<(TilePos, Vec<i16>)>) {
    for (pos, fluid) in changed {
        if let Some(tile) = edit.tile_mut(pos) {
            debug_assert_eq!(fluid.len(), TILE_AREA);
            tile.fluid = Plane::from_vec(fluid);
            tile.fluid.compact();
        }
    }
}

/// The level of the water standing on column `(x, z)`, if any, as Flood
/// sees it: over the layers under its waterline too.
pub fn water_at(dim: &Dimension, x: i32, z: i32) -> Option<i16> {
    let tile = dim.ground().view(TilePos::containing(x, z))?;
    let i = local_index(x, z);
    let fluid = tile.fluid.get(i);
    under_water(tile.top.get(i), fluid, true).then_some(fluid)
}

/// Raise the body of water on column `(x, z)` by one block: it fills up
/// to a block higher as far as it reaches, over the shore a block above
/// it and wherever the land lies lower from there. The columns changed,
/// and the level it stands at; `None` with no water on the column.
pub fn raise_water(edit: &mut Edit, x: i32, z: i32, max_cells: usize) -> Option<(Result<usize, TooMany>, i16)> {
    let level = water_at(edit.dim(), x, z)?.checked_add(1)?;
    Some((flood_fill(edit, x, z, Flood::Fill(level), max_cells), level))
}

/// What [`lower_water`] did: the columns it changed, and a column the water
/// still covers (`None`: the water is gone).
pub type Lowered = (usize, Option<(i32, i32)>);

/// Lower the body of water on column `(x, z)` by one block: its top layer
/// taken off, the shore it uncovers left as the ground was. The columns
/// changed and a column it still covers (`None`: the water is gone); `None`
/// with no water on the column. A body of more than `max_cells` columns
/// is left as it is.
pub fn lower_water(edit: &mut Edit, x: i32, z: i32, max_cells: usize) -> Option<Result<Lowered, TooMany>> {
    if edit.level_index() != 0 {
        return None;
    }
    let level = water_at(edit.dim(), x, z)?;
    Some(flood_plan(edit.dim(), x, z, Flood::Lower(level), max_cells).map(|(n, changed, kept)| {
        write_plan(edit, changed);
        (n, kept)
    }))
}

/// How many columns [`flood_fill`] would change from column `(x, z)`, or
/// that it would change more than `max_cells`; changing nothing.
pub fn flood_count(dim: &Dimension, x: i32, z: i32, mode: Flood, max_cells: usize) -> Result<usize, TooMany> {
    flood_plan(dim, x, z, mode, max_cells).map(|p| p.0)
}

/// The level water poured at column `(x, z)` stands at if it is made to
/// stay: a block over the ground there, or over the water there. `None`
/// off the map.
pub fn pour_level(dim: &Dimension, x: i32, z: i32) -> Option<i16> {
    let mut ground = crate::river::Ground::new(dim.ground());
    let (h, w) = ground.at(x, z)?;
    let surface = w.map_or(block_top(h), |w| (w as i32).max(block_top(h)));
    Some((surface + 1).clamp(i16::MIN as i32, i16::MAX as i32) as i16)
}

/// Where water poured on a column comes to rest ([`pour_target`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pour {
    /// The hollow whose bottom is `(x, z)`, filled up to `level`, where it
    /// would spill (a fluid level, as [`Flood::Fill`] takes it); `columns`
    /// it covers then, or at least that many when `capped` (the hollow was
    /// larger than looked at). `near`: water poured on the column runs away,
    /// and this is the nearest hollow around it, rather than the one it
    /// runs down into.
    Hollow { x: i32, z: i32, level: i16, columns: usize, capped: bool, near: bool },
    /// It runs into the water standing on `(x, z)`, at `level`.
    Water { x: i32, z: i32, level: i16 },
    /// It runs off the map, or further than looked, and no hollow is near.
    Away,
}

/// Blocks across a flat that water poured on it runs to lower land; on a
/// wider one it spreads out where it is.
const FLAT_RUN: i32 = 16;
/// Blocks around a column where water poured runs away that the nearest
/// hollow is looked for in.
const NEAR: i32 = 64;
/// Columns of a lake that water poured runs into looked at to tell whether
/// it can rise (the sea cannot).
const LAKE_CAP: usize = 1 << 18;

/// A hollow filled from its bottom, lowest first.
struct Filled {
    /// Where it would spill, as a block's y (its bottom when it holds
    /// nothing).
    level: i32,
    /// Columns under that level.
    columns: usize,
    capped: bool,
    /// The first column lower than the water, where it spills (`i32::MIN`
    /// off the map).
    exit: Option<(i32, i32, i32)>,
    /// The columns filled or at its rim.
    inside: Vec<(i32, i32)>,
}

/// Fill the hollow whose bottom is `(bx, bz)`, at `bottom`, lowest first up
/// to where it spills, nearest first at a height (so that across a flat the
/// nearest lower land is found), over `cap` columns at most. Water met
/// counts as ground at its surface.
fn fill_from(surface: &mut impl FnMut(i32, i32) -> Option<(i32, bool)>, bx: i32, bz: i32, bottom: i32, cap: usize) -> Filled {
    use std::cmp::Reverse;
    use std::collections::{BinaryHeap, HashSet};
    let near = |cx: i32, cz: i32| (cx - bx) as i64 * (cx - bx) as i64 + (cz - bz) as i64 * (cz - bz) as i64;
    let mut level = bottom;
    let mut seen: HashSet<(i32, i32)> = HashSet::from([(bx, bz)]);
    let mut heap = BinaryHeap::from([Reverse((bottom, 0i64, bx, bz))]);
    let mut inside = Vec::new();
    let mut heights = Vec::new();
    let mut exit = None;
    let mut capped = false;
    while let Some(Reverse((h, _, cx, cz))) = heap.pop() {
        if h < level {
            exit = Some((cx, cz, h));
            break;
        }
        level = h;
        inside.push((cx, cz));
        heights.push(h);
        if inside.len() > cap {
            capped = true;
            break;
        }
        for (dx, dz) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
            let n = (cx + dx, cz + dz);
            if seen.insert(n) {
                heap.push(Reverse((surface(n.0, n.1).map_or(i32::MIN, |s| s.0), near(n.0, n.1), n.0, n.1)));
            }
        }
    }
    let columns = heights.iter().filter(|&&h| h < level).count();
    Filled { level, columns, capped, exit, inside }
}

/// Where water poured on column `(x, z)` comes to rest. In a hollow that
/// holds the column (within [`NEAR`] blocks of it, `least` columns of water
/// at least), up to where it would spill. Otherwise down the steepest way,
/// and across a flat to lower land [`FLAT_RUN`] blocks away at most, to the
/// bottom of a hollow, which it fills up to where it would spill; a hollow
/// that holds fewer than `least` columns of water it fills, spills from and
/// runs on. Into a lake that can rise, up to its rim. Where it runs away
/// (into the sea, off the map, out on a wide flat, back into a hollow it
/// filled, or more than `reach` blocks from the column), the nearest hollow
/// around the column, or else the first small one it met. Over a hollow of
/// more than `cap` columns, the level reached by then. `None` off the map.
pub fn pour_target(dim: &Dimension, x: i32, z: i32, least: usize, reach: i32, cap: usize) -> Option<Pour> {
    let mut ground = crate::river::Ground::new(dim.ground());
    // The surface water runs on, and whether it is water's.
    let mut surface = |x: i32, z: i32| ground.at(x, z).map(|(h, w)| w.map_or((block_top(h), false), |w| ((w as i32).max(block_top(h)), true)));
    let (start, wet) = surface(x, z)?;
    let fluid = |h: i32| h.clamp(i16::MIN as i32, i16::MAX as i32) as i16;
    if wet {
        return Some(Pour::Water { x, z, level: fluid(start) });
    }
    if let Some((level, columns)) = hollow_around(&mut surface, x, z, start, NEAR.min(reach))
        && columns >= least
    {
        return Some(Pour::Hollow { x, z, level: fluid(level), columns, capped: false, near: false });
    }
    let far = |cx: i32, cz: i32| (cx - x).abs().max((cz - z).abs()) > reach;
    let mut first: Option<Pour> = None;
    // The columns of the hollows filled on the way: water coming back to
    // one would go round in circles.
    let mut filled = std::collections::HashSet::new();
    let mut at = (x, z, start);
    // Where the walk down ended: a hollow, water, or away.
    let ended: Pour = 'walk: loop {
        // Down the steepest way, a column at a time.
        loop {
            let (cx, cz, h) = at;
            let mut low: Option<(i32, i32, i32, bool)> = None;
            for (dx, dz) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
                match surface(cx + dx, cz + dz) {
                    Some((nh, nw)) if nh < h && low.is_none_or(|l| nh < l.2) => low = Some((cx + dx, cz + dz, nh, nw)),
                    Some(_) => {}
                    // Off the map: the water runs off it.
                    None => break 'walk Pour::Away,
                }
            }
            let Some((nx, nz, nh, nw)) = low else { break };
            if nw {
                break 'walk Pour::Water { x: nx, z: nz, level: fluid(nh) };
            }
            at = (nx, nz, nh);
            if far(nx, nz) || filled.contains(&(nx, nz)) {
                break 'walk Pour::Away;
            }
        }
        // A bottom, or a flat: filled up to where it spills.
        let (bx, bz, bottom) = at;
        let hollow = fill_from(&mut surface, bx, bz, bottom, cap);
        if hollow.level > bottom {
            let pour = Pour::Hollow { x: bx, z: bz, level: fluid(hollow.level), columns: hollow.columns, capped: hollow.capped, near: false };
            if hollow.capped || hollow.columns >= least {
                return Some(pour);
            }
            first.get_or_insert(pour);
        } else if hollow.exit.is_some_and(|(ex, ez, _)| (ex - bx).abs().max((ez - bz).abs()) > FLAT_RUN) {
            // A wide flat: the water spreads out on it.
            break 'walk Pour::Away;
        }
        filled.extend(hollow.inside);
        // Run on from where it spills.
        match hollow.exit {
            Some((ex, ez, eh)) if eh != i32::MIN && !far(ex, ez) && !filled.contains(&(ex, ez)) => {
                if surface(ex, ez).is_some_and(|s| s.1) {
                    break 'walk Pour::Water { x: ex, z: ez, level: fluid(eh) };
                }
                at = (ex, ez, eh);
            }
            _ => break 'walk Pour::Away,
        }
    };
    // Into a lake that can rise: up to its rim.
    if let Pour::Water { x: wx, z: wz, level } = ended {
        let lake = fill_from(&mut surface, wx, wz, level as i32, cap.min(LAKE_CAP));
        if lake.level > level as i32 && !lake.capped {
            return Some(Pour::Hollow { x: wx, z: wz, level: fluid(lake.level), columns: lake.columns, capped: false, near: false });
        }
    }
    // The nearest hollow around, or the first small one met on the way.
    if let Some(near) = near_hollow(&mut surface, x, z, NEAR.min(reach), least, cap) {
        return Some(near);
    }
    Some(first.unwrap_or(ended))
}

/// The hollow that holds column `(x, z)`, whose surface is at `start`:
/// water poured there and made to rise gets out of it (off the map, into
/// water, or more than `radius` blocks away) at the level returned, higher
/// than the column; and the columns under that level. `None` where it gets
/// out no higher than the column: no hollow holds it.
fn hollow_around(surface: &mut impl FnMut(i32, i32) -> Option<(i32, bool)>, x: i32, z: i32, start: i32, radius: i32) -> Option<(i32, usize)> {
    use std::cmp::Reverse;
    use std::collections::{BinaryHeap, HashSet};
    // Lowest first: the level water must reach to get to each column, the
    // highest on the lowest way to it.
    let mut level = start;
    let mut seen: HashSet<(i32, i32)> = HashSet::from([(x, z)]);
    let mut heap = BinaryHeap::from([Reverse((start, x, z))]);
    let mut reached = Vec::new();
    while let Some(Reverse((h, cx, cz))) = heap.pop() {
        if h == i32::MIN || (cx - x).abs().max((cz - z).abs()) > radius {
            // Out, at the level reached.
            if level <= start {
                return None;
            }
            let columns = reached.iter().filter(|&&(h, before)| h < level && before < level).count();
            return Some((level, columns));
        }
        let before = level;
        level = level.max(h);
        reached.push((h, before));
        for (dx, dz) in [(-1, 0), (1, 0), (0, -1), (0, 1)] {
            let n = (cx + dx, cz + dz);
            if seen.insert(n) {
                // Off the map, or water: out there.
                let nh = surface(n.0, n.1).map_or(i32::MIN, |(nh, wet)| if wet { i32::MIN } else { nh });
                heap.push(Reverse((nh, n.0, n.1)));
            }
        }
    }
    None
}

/// The nearest hollow around column `(x, z)`, `radius` blocks at most
/// away, that holds `least` columns of water at least: from the nearest
/// bottom out (a dry column no neighbour of which is lower, and one
/// higher), each filled up to where it spills, the work kept to a few
/// times `cap` columns.
fn near_hollow(surface: &mut impl FnMut(i32, i32) -> Option<(i32, bool)>, x: i32, z: i32, radius: i32, least: usize, cap: usize) -> Option<Pour> {
    // The land around, read once: a ring of a column more for the
    // neighbours of its edge.
    let side = 2 * radius + 3;
    let grid: Vec<Option<(i32, bool)>> = (0..side * side).map(|i| surface(x - radius - 1 + i % side, z - radius - 1 + i / side)).collect();
    let at = |dx: i32, dz: i32| grid[((dz + radius + 1) * side + dx + radius + 1) as usize];
    let mut bottoms = Vec::new();
    for dz in -radius..=radius {
        for dx in -radius..=radius {
            let Some((h, false)) = at(dx, dz) else { continue };
            let around = [at(dx - 1, dz), at(dx + 1, dz), at(dx, dz - 1), at(dx, dz + 1)];
            // Off the map counts as lower: water runs off there.
            if around.iter().all(|n| n.is_some_and(|n| n.0 >= h)) && around.iter().any(|n| n.is_some_and(|n| n.0 > h)) {
                bottoms.push((dx * dx + dz * dz, dx, dz, h));
            }
        }
    }
    bottoms.sort_unstable();
    let mut covered = std::collections::HashSet::new();
    let mut work = 0usize;
    let budget = cap.saturating_mul(4).min(1 << 20);
    for (_, dx, dz, h) in bottoms {
        let (bx, bz) = (x + dx, z + dz);
        if covered.contains(&(bx, bz)) {
            continue;
        }
        let filled = fill_from(surface, bx, bz, h, cap);
        if filled.level > h && (filled.capped || filled.columns >= least) {
            let level = filled.level.clamp(i16::MIN as i32, i16::MAX as i32) as i16;
            return Some(Pour::Hollow { x: bx, z: bz, level, columns: filled.columns, capped: filled.capped, near: true });
        }
        work += filled.inside.len();
        covered.extend(filled.inside);
        if work > budget {
            break;
        }
    }
    None
}

/// What a flood plans: the columns it changes, the water of the tiles it
/// changes, as [`flood_fill`] would write them, and a column the water
/// still covers ([`Flood::Lower`]).
type Plan = (usize, Vec<(TilePos, Vec<i16>)>, Option<(i32, i32)>);

/// The plan of a flood from `(x, z)`; [`TooMany`] past `max_cells`
/// columns.
fn flood_plan(dim: &Dimension, x: i32, z: i32, mode: Flood, max_cells: usize) -> Result<Plan, TooMany> {
    let mut filled = 0usize;
    let kept;
    let changed: Vec<(TilePos, Vec<i16>)> = {
        let mut grid = FloodGrid {
            dim,
            selection: dim.selection.as_deref(),
            tiles: Vec::new(),
            lookup: HashMap::new(),
            last: None,
            kept: None,
        };
        // Span-based scanline fill: the stack holds runs `(x0, x1, z)` that are
        // already flooded, so it grows with the number of runs, not of cells.
        let run = |grid: &mut FloodGrid, x: i32, z: i32, filled: &mut usize| {
            if !grid.visit(x, z, mode) {
                return None;
            }
            *filled += 1;
            let (mut x0, mut x1) = (x, x);
            while grid.visit(x0 - 1, z, mode) {
                x0 -= 1;
                *filled += 1;
            }
            while grid.visit(x1 + 1, z, mode) {
                x1 += 1;
                *filled += 1;
            }
            Some((x0, x1, z))
        };
        let mut stack = Vec::new();
        stack.extend(run(&mut grid, x, z, &mut filled));
        while let Some((x0, x1, sz)) = stack.pop() {
            if filled > max_cells {
                return Err(TooMany);
            }
            for nz in [sz - 1, sz + 1] {
                let mut nx = x0;
                while nx <= x1 {
                    match run(&mut grid, nx, nz, &mut filled) {
                        Some(span) => {
                            nx = span.1 + 1;
                            stack.push(span);
                        }
                        None => nx += 1,
                    }
                }
            }
        }
        if filled > max_cells {
            return Err(TooMany);
        }
        kept = grid.kept;
        grid.tiles
            .into_iter()
            .filter(|t| t.changed)
            .map(|t| (t.pos, t.fluid))
            .collect()
    };
    Ok((filled, changed, kept))
}

// --------------------------------------------------------- whole-map ops --

/// Create blank ground tiles over a rectangle of tiles (inclusive bounds).
/// Existing tiles are left alone. Returns the number of tiles added.
pub fn add_ground_tiles(
    edit: &mut Edit,
    min: TilePos,
    max: TilePos,
    height: f32,
    terrain: TerrainId,
    fluid: i16,
) -> usize {
    if edit.level_index() != 0 {
        return 0;
    }
    let mut added = 0;
    for z in min.z..=max.z {
        for x in min.x..=max.x {
            let pos = TilePos::new(x, z);
            if !edit.level().contains(pos) {
                let tile = edit.tile_mut_or_insert(pos);
                *tile = Tile::ground(snap_height(height), terrain.0, fluid);
                added += 1;
            }
        }
    }
    added
}

/// Shift a whole slab level (or the ground) vertically by `delta` blocks.
pub fn shift_level(edit: &mut Edit, delta: f32) {
    let (lo, hi) = (edit.dim().min_y as f32, edit.dim().max_y as f32);
    let positions: Vec<TilePos> = edit.level().positions().collect();
    let everywhere = BlockRect::new(i32::MIN, i32::MIN, i32::MAX, i32::MAX);
    edit.par_tiles(positions, everywhere, false, |_, _, tile| {
        let Tile { top, bottom, .. } = tile;
        match bottom {
            None => {
                for h in top.dense_mut().iter_mut() {
                    *h = snap_height((*h + delta).clamp(lo, hi));
                }
            }
            Some(bottom) => {
                let (top, bottom) = (top.dense_mut(), bottom.dense_mut());
                for i in 0..TILE_AREA {
                    if top[i] > bottom[i] {
                        top[i] = snap_height((top[i] + delta).clamp(lo, hi));
                        bottom[i] = snap_height((bottom[i] + delta).clamp(lo, hi));
                    }
                }
            }
        }
        tile.compact();
    });
}

/// Number of existing columns of a slab tile (all of them for ground tiles).
pub fn present_columns(tile: &Tile) -> usize {
    match &tile.bottom {
        None => TILE_AREA,
        Some(bottom) => {
            let (top, bottom) = (tile.top.dense(), bottom.dense());
            let n = TILE_SIZE as usize;
            (0..n)
                .flat_map(|z| (0..n).map(move |x| cell_index(x, z)))
                .filter(|&i| top[i] > bottom[i])
                .count()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::brush::{BrushShape, Profile};
    use crate::history::History;
    use crate::world::{World, WorldMeta};

    fn world(tiles: i32) -> World {
        let mut w = World::new(WorldMeta::default());
        for z in -tiles..tiles {
            for x in -tiles..tiles {
                w.dims[0]
                    .ground_mut()
                    .insert(TilePos::new(x, z), Tile::ground(64.0, 1, 63));
            }
        }
        w
    }

    /// A pit in a plateau at 80, a notch at 75 out to the edge: water poured in it
    /// rises to the notch, where it would spill; poured on the plateau, it
    /// runs away.
    #[test]
    fn spill_level_fills_the_hollow_clicked() {
        let mut w = world(1);
        let positions: Vec<TilePos> = w.dims[0].ground().positions().collect();
        for pos in positions {
            let tile = w.dims[0].ground_mut().tile_mut(pos).unwrap();
            let (ox, oz) = pos.origin();
            for c in 0..TILE_AREA {
                let (x, z) = (ox + (c % 128) as i32, oz + (c / 128) as i32);
                let d = (x as f32).hypot(z as f32);
                let mut h = if d < 20.0 { 70.0 } else { 80.0 };
                if x >= 19 && z.abs() <= 1 {
                    h = 75.0;
                }
                tile.top.set(c, h);
            }
        }
        assert_eq!(spill_level(&w.dims[0], 0, 0, 1 << 20), Some(75));
        assert_eq!(spill_level(&w.dims[0], 60, 60, 1 << 20), None);
        let mut hist = History::default();
        hist.begin("flood", 0);
        let n = flood_fill(&mut hist.edit(&mut w, 0), 0, 0, Flood::Fill(75), usize::MAX).unwrap();
        hist.commit();
        // The pit fills; the plateau and the notch stay dry.
        assert!(n > 1000 && n < 1400, "{n}");
    }

    /// Lowered or flattened, the shore of a lake stays dry: the ground
    /// beside the water stops at its level, the land further off goes
    /// down dry, no water runs out; nothing past the brush; undone with
    /// the stroke.
    #[test]
    fn the_shore_lowered_stays_dry_beside_the_lake() {
        for flatten_it in [false, true] {
            let mut w = world(1);
            let positions: Vec<TilePos> = w.dims[0].ground().positions().collect();
            for pos in positions {
                let tile = w.dims[0].ground_mut().tile_mut(pos).unwrap();
                let (ox, oz) = pos.origin();
                for c in 0..TILE_AREA {
                    let (x, z) = (ox + (c % 128) as i32, oz + (c / 128) as i32);
                    tile.top.set(c, if (x as f32).hypot(z as f32) < 20.0 { 70.0 } else { 80.0 });
                    tile.fluid.set(c, NO_FLUID);
                }
            }
            let mut hist = History::default();
            hist.begin("flood", 0);
            flood_fill(&mut hist.edit(&mut w, 0), 0, 0, Flood::Fill(75), usize::MAX).unwrap();
            hist.commit();
            let before = crate::water::check(&w.dims[0]);
            assert_eq!(before.spills, 0);
            // Across the shore east of the lake.
            hist.begin("lower", 0);
            for z in -6..=6 {
                let mut edit = hist.edit(&mut w, 0);
                if flatten_it {
                    flatten(&mut edit, &hard_brush(4.0), 22.0, z as f32 * 2.0, 72.0, Surface::Top);
                } else {
                    raise(&mut edit, &hard_brush(4.0), 22.0, z as f32 * 2.0, -8.0, Surface::Top);
                }
            }
            hist.commit();
            let at = |w: &World, x: i32, z: i32| {
                let t = w.dims[0].ground().view(TilePos::containing(x, z)).unwrap();
                (crate::compose::block_top(t.top.get(local_index(x, z))), t.fluid.get(local_index(x, z)))
            };
            let dry = |(top, fluid): (i32, i16)| fluid == NO_FLUID || fluid as i32 <= top;
            assert_eq!(at(&w, 20, 0), (75, NO_FLUID), "the bank beside the lake stops at its level");
            let (top, fluid) = at(&w, 22, 0);
            assert!(top < 75 && dry((top, fluid)), "the shore lowered dry: ground {top}, water {fluid}");
            let held = crate::water::check(&w.dims[0]);
            let mut spills = Vec::new();
            for p in w.dims[0].ground().positions() {
                crate::water::check_tile_with(&w.dims[0], p, &mut |x, y, z, k| if k == crate::water::Problem::Spill { spills.push((x, y, z)) });
            }
            let around: Vec<String> = spills.iter().take(3).map(|&(x, y, z)| format!("{x},{y},{z}: {:?} beside {:?}", at(&w, x, z), [(1, 0), (-1, 0), (0, 1), (0, -1)].map(|(dx, dz)| at(&w, x + dx, z + dz)))).collect();
            assert_eq!((held.spills, held.floating), (0, 0), "flatten {flatten_it}: {held:?} {around:?}");
            // Past the brush, the plateau is as it was.
            assert_eq!(at(&w, 40, 0), (80, NO_FLUID));
            hist.undo(&mut w);
            assert_eq!(at(&w, 22, 0), (80, NO_FLUID));
        }
    }

    /// Kitt's stroke: Smooth with a large brush across the rim of a lake
    /// (water at 75 on a floor at 70) that holds it, 20 blocks wide, above a
    /// dry basin (60),
    /// the plateau at 80 around: how much water the stroke adds, how many
    /// tiles it changes, and how long its dabs take. The rim smoothed away,
    /// the floors around rise over the water: it adds none (7,825 columns
    /// to none, 2 tiles, 6 ms a dab at most).
    #[test]
    fn smoothing_a_lakes_rim_over_a_basin() {
        let mut w = world(4);
        let positions: Vec<TilePos> = w.dims[0].ground().positions().collect();
        for pos in positions {
            let tile = w.dims[0].ground_mut().tile_mut(pos).unwrap();
            let (ox, oz) = pos.origin();
            for c in 0..TILE_AREA {
                let (x, z) = ((ox + (c % 128) as i32) as f32, (oz + (c / 128) as i32) as f32);
                let (lake, basin) = ((x + 62.0).hypot(z) < 50.0, (x - 62.0).hypot(z) < 50.0);
                tile.top.set(c, if lake { 70.0 } else if basin { 60.0 } else { 80.0 });
                tile.fluid.set(c, if lake { 75 } else { NO_FLUID });
            }
        }
        let wet = |w: &World| -> std::collections::BTreeMap<TilePos, usize> {
            w.dims[0].ground().positions().map(|p| {
                let t = w.dims[0].ground().view(p).unwrap();
                (p, (0..TILE_AREA).filter(|&c| t.fluid.get(c) != NO_FLUID && t.fluid.get(c) as f32 > t.top.get(c)).count())
            }).collect()
        };
        let was = wet(&w);
        let before: usize = was.values().sum();
        let brush = Brush { radius: 120.0, ..hard_brush(120.0) };
        let mut hist = History::default();
        hist.begin("smooth", 0);
        let started = std::time::Instant::now();
        let mut worst = 0.0f32;
        for k in 0..200 {
            let t = std::time::Instant::now();
            smooth(&mut hist.edit(&mut w, 0), &brush, -10.0 + (k % 20) as f32, 0.0, Surface::Top);
            worst = worst.max(t.elapsed().as_secs_f32());
        }
        hist.commit();
        let now = wet(&w);
        let after: usize = now.values().sum();
        let changed = now.iter().filter(|(p, n)| was.get(p) != Some(n)).count();
        let held = crate::water::check(&w.dims[0]);
        eprintln!("smoothing a lake's rim: water columns {before} -> {after} ({:+}), {changed} tiles with other water, 200 dabs in {:.2} s (worst {:.0} ms); {held:?}", after as i64 - before as i64, started.elapsed().as_secs_f32(), worst * 1000.0);
        // The water changes within the stroke's tiles only (at most 3 × 2
        // of them), never more water than the stroke's footprint holds, and
        // none of it stands over lower open land.
        assert!(changed <= 6 && after <= before + (260 * 240), "{changed} tiles, {before} -> {after} columns");
        assert_eq!((held.spills, held.floating), (0, 0), "{held:?}");
    }

    /// Water poured on a slope runs down into the hollow below and fills
    /// it, past a dent of a block on its way; poured where no hollow holds
    /// it, it runs off the map; on a wide flat, it spreads where it is.
    #[test]
    fn water_poured_runs_into_the_hollow_below() {
        let mut w = world(1);
        let positions: Vec<TilePos> = w.dims[0].ground().positions().collect();
        for pos in positions {
            let tile = w.dims[0].ground_mut().tile_mut(pos).unwrap();
            let (ox, oz) = pos.origin();
            for c in 0..TILE_AREA {
                let (x, z) = (ox + (c % 128) as i32, oz + (c / 128) as i32);
                // Rising to the east, a bowl of 12 blocks at the origin, a
                // dent of a column up the slope.
                let mut h = 90.0 + 0.25 * x as f32;
                let d = (x as f32).hypot(z as f32);
                if d < 12.0 {
                    h -= 8.0 * (1.0 - d / 12.0);
                }
                if (x, z) == (30, 0) {
                    h -= 2.0;
                }
                tile.top.set(c, h);
            }
        }
        let dim = &w.dims[0];
        let rim = spill_level(dim, 0, 0, 1 << 20).unwrap();
        let Some(Pour::Hollow { x, z, level, columns, capped: false, near: false }) = pour_target(dim, 40, 0, 12, 256, 1 << 20) else { panic!("{:?}", pour_target(dim, 40, 0, 12, 256, 1 << 20)) };
        assert_eq!(level, rim, "filled up to where it spills");
        assert!((x.abs(), z.abs()) <= (2, 2) && columns > 100, "the bowl: {x} {z} {columns}");
        // The dent, kept when puddles are enough.
        assert!(matches!(pour_target(dim, 31, 0, 1, 256, 1 << 20), Some(Pour::Hollow { x: 30, z: 0, columns: 1, .. })));
        // Up the slope beside the bowl: the water runs off the west edge
        // of the map, and the bowl is the nearest hollow; further, nothing.
        assert!(matches!(pour_target(dim, 40, 50, 12, 256, 1 << 20), Some(Pour::Hollow { level, near: true, .. }) if level == rim), "{:?}", pour_target(dim, 40, 50, 12, 256, 1 << 20));
        assert_eq!(pour_target(dim, 40, 110, 12, 256, 1 << 20), Some(Pour::Away));
        // Not further than asked: the dent met on the way, rather than
        // nothing.
        assert!(matches!(pour_target(dim, 40, 0, 12, 20, 1 << 20), Some(Pour::Hollow { x: 30, z: 0, .. })));
        let flat = world(1);
        assert_eq!(pour_target(&flat.dims[0], 50, 50, 12, 256, 1 << 20), Some(Pour::Away));
    }

    /// Clicked on the floor of a pit with a dent in it, beside the dent:
    /// the whole pit fills up to its rim, from the column clicked, rather
    /// than the dent alone; two dents side by side on a slope send the walk
    /// round no circle.
    #[test]
    fn water_poured_in_a_pit_fills_the_pit() {
        let mut w = world(1);
        let positions: Vec<TilePos> = w.dims[0].ground().positions().collect();
        for pos in positions {
            let tile = w.dims[0].ground_mut().tile_mut(pos).unwrap();
            let (ox, oz) = pos.origin();
            for c in 0..TILE_AREA {
                let (x, z) = (ox + (c % 128) as i32, oz + (c / 128) as i32);
                let mut h = if (x as f32).hypot(z as f32) < 20.0 { 70.0 } else { 80.0 };
                if (8..12).contains(&x) && (-2..2).contains(&z) {
                    h = 67.0;
                }
                tile.top.set(c, h);
            }
        }
        let dim = &w.dims[0];
        let Some(Pour::Hollow { x: -10, z: 0, level: 80, columns, capped: false, near: false }) = pour_target(dim, -10, 0, 12, 256, 1 << 20) else { panic!("{:?}", pour_target(dim, -10, 0, 12, 256, 1 << 20)) };
        let mut hist = History::default();
        hist.begin("flood", 0);
        let n = flood_fill(&mut hist.edit(&mut w, 0), -10, 0, Flood::Fill(80), usize::MAX).unwrap();
        hist.commit();
        assert!(n == columns && n > 1200, "the pit, its dent with it: {n} {columns}");
    }

    fn hard_brush(radius: f32) -> Brush {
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

    /// A locked layer keeps its blocks: neither another layer of its slot
    /// painted over them nor the right button takes them; unlocked, they go
    /// as any others. Other slots paint as before.
    #[test]
    fn locked_layers_keep_their_blocks() {
        use crate::registry::{CoverDef, Locks, Registry, Slot};
        let mut w = world(1);
        let mut reg = Registry::vanilla();
        let grass = reg.cover_by_name("Grass").unwrap();
        let ferns = reg.add_cover(CoverDef::new("Ferns too", [0; 3], &[("minecraft:fern", 1)], 1.0));
        let mut hist = History::default();
        let cover = |w: &World, x: i32| w.dims[0].ground().view(TilePos::containing(x, 0)).unwrap().cover.get(local_index(x, 0));
        hist.begin("grass", 0);
        paint_cover(&mut hist.edit(&mut w, 0), &hard_brush(10.0), -5.0, 0.0, grass, 1);
        hist.commit();
        reg.covers[grass as usize - 1].locked = true;
        hist.locks = Locks::of(&reg);
        assert!(hist.locks.holds(Slot::Cover, grass) && !hist.locks.holds(Slot::Cover, ferns) && !hist.locks.holds(Slot::Objects, grass));
        hist.begin("ferns", 0);
        paint_cover(&mut hist.edit(&mut w, 0), &hard_brush(10.0), 5.0, 0.0, ferns, 2);
        hist.commit();
        // The grass west of x = -5 + 10 stays; ferns east of it.
        assert_eq!((cover(&w, -10), cover(&w, 0), cover(&w, 4), cover(&w, 8)), (grass, grass, grass, ferns));
        hist.begin("rub out", 0);
        paint_cover(&mut hist.edit(&mut w, 0), &hard_brush(20.0), 0.0, 0.0, 0, 3);
        hist.commit();
        assert_eq!((cover(&w, -10), cover(&w, 8)), (grass, 0));
        // Object layers likewise, base and sub-canopy alike.
        hist.locks = Locks::of(&Registry { object_layers: vec![{
            let mut l = crate::objects::ObjectLayerDef::new("Oaks", &[], &reg);
            l.locked = true;
            l
        }], ..reg.clone() });
        let objects = |w: &World, x: i32| w.dims[0].ground().view(TilePos::containing(x, 0)).unwrap().objects.get(local_index(x, 0));
        hist.begin("oaks", 0);
        paint_objects(&mut hist.edit(&mut w, 0), &hard_brush(4.0), 0.0, 0.0, 1, 4);
        hist.commit();
        hist.begin("pines", 0);
        paint_objects(&mut hist.edit(&mut w, 0), &hard_brush(8.0), 0.0, 0.0, 2, 5);
        hist.commit();
        assert_eq!((objects(&w, 0), objects(&w, 6)), (1, 2));
        // Unlocked: everything goes.
        hist.locks = Locks::default();
        hist.begin("all", 0);
        paint_cover(&mut hist.edit(&mut w, 0), &hard_brush(30.0), 0.0, 0.0, ferns, 6);
        hist.commit();
        assert_eq!((cover(&w, -10), cover(&w, 8)), (ferns, ferns));
    }

    /// The right button of a layer's brush rubs out that layer alone: two
    /// tree layers side by side, the brush over both erasing the first,
    /// the second stays; the same for sub-canopy layers, covers and
    /// pockets.
    #[test]
    fn erasing_a_layer_leaves_the_others() {
        let mut w = world(1);
        let mut hist = History::default();
        let at = |w: &World, x: i32, plane: fn(&crate::tile::Tile) -> &Plane<u16>| plane(&w.dims[0].ground().view(TilePos::containing(x, 0)).unwrap()).get(local_index(x, 0));
        hist.begin("two layers", 0);
        {
            let mut e = hist.edit(&mut w, 0);
            paint_objects(&mut e, &hard_brush(6.0), -10.0, 0.0, 1, 1);
            paint_objects(&mut e, &hard_brush(6.0), 10.0, 0.0, 2, 2);
            paint_understory(&mut e, &hard_brush(6.0), -10.0, 0.0, 3, 3);
            paint_understory(&mut e, &hard_brush(6.0), 10.0, 0.0, 4, 4);
            paint_cover(&mut e, &hard_brush(6.0), -10.0, 0.0, 5, 5);
            paint_cover(&mut e, &hard_brush(6.0), 10.0, 0.0, 6, 6);
        }
        hist.commit();
        hist.begin("erase the first", 0);
        {
            let mut e = hist.edit(&mut w, 0);
            erase_objects(&mut e, &hard_brush(30.0), 0.0, 0.0, 1, 7);
            erase_understory(&mut e, &hard_brush(30.0), 0.0, 0.0, 3, 8);
            erase_cover(&mut e, &hard_brush(30.0), 0.0, 0.0, 5, 9);
        }
        hist.commit();
        assert_eq!((at(&w, -10, |t| &t.objects), at(&w, 10, |t| &t.objects)), (0, 2), "the second tree layer stays");
        assert_eq!((at(&w, -10, |t| &t.understory), at(&w, 10, |t| &t.understory)), (0, 4));
        assert_eq!((at(&w, -10, |t| &t.cover), at(&w, 10, |t| &t.cover)), (0, 6));
        // Erasing a layer that is not there changes nothing.
        hist.begin("erase nothing", 0);
        erase_objects(&mut hist.edit(&mut w, 0), &hard_brush(30.0), 0.0, 0.0, 9, 10);
        hist.commit();
        assert_eq!(at(&w, 10, |t| &t.objects), 2);
    }

    /// A combined layer's parts each go to their slot, in one stroke: each
    /// over its share of the columns, the same columns when painted again;
    /// a locked layer keeps its blocks; a part of layer 0 rubs its slot out.
    #[test]
    fn combined_parts_paint_their_slots() {
        use crate::combined::{Component, Part};
        use crate::registry::{Locks, Registry};
        let mut w = world(1);
        let part = |part: Part, layer: u16, share: f32| Component { part, layer, share };
        let forest = [part(Part::Terrain, 3, 1.0), part(Part::Biome, 7, 1.0), part(Part::Cover, 2, 0.5), part(Part::Trees, 1, 1.0), part(Part::Under, 4, 0.25), part(Part::Size, 3, 1.0), part(Part::Pockets, 1, 1.0)];
        let mut hist = History::default();
        hist.begin("forest", 0);
        paint_parts(&mut hist.edit(&mut w, 0), &hard_brush(30.0), 0.0, 0.0, &forest, 1);
        hist.commit();
        let tile = |w: &World| w.dims[0].ground().view(TilePos::new(0, 0)).unwrap().clone();
        let t = tile(&w);
        let cells: Vec<usize> = (0..16).flat_map(|z| (0..16).map(move |x| local_index(x, z))).collect();
        let whole: Vec<(u16, u16, u16, u16, u16)> = cells.iter().map(|&i| (t.terrain.get(i), t.biome.get(i), t.objects.get(i), t.sizes.get(i), t.pockets.get(i))).collect();
        assert!(whole.iter().all(|&v| v == (3, 7, 1, 3, 1)), "the whole parts everywhere: {:?}", whole.iter().find(|&&v| v != (3, 7, 1, 3, 1)));
        let share = |plane: &crate::plane::Plane<u16>, v: u16| cells.iter().filter(|&&i| plane.get(i) == v).count() as f32 / cells.len() as f32;
        let (covered, under) = (share(&t.cover, 2), share(&t.understory, 4));
        assert!((0.38..0.62).contains(&covered) && (0.15..0.35).contains(&under), "cover {covered}, under the trees {under}");
        // Painted again: the same columns.
        hist.begin("again", 0);
        for salt in 2..6 {
            paint_parts(&mut hist.edit(&mut w, 0), &hard_brush(30.0), 0.0, 0.0, &forest, salt);
        }
        hist.commit();
        assert_eq!(tile(&w).cover, t.cover);
        // A locked cover keeps its blocks; the other parts paint over.
        let mut reg = Registry::vanilla();
        reg.covers[1].locked = true;
        hist.locks = Locks::of(&reg);
        hist.begin("meadow", 0);
        paint_parts(&mut hist.edit(&mut w, 0), &hard_brush(30.0), 0.0, 0.0, &[part(Part::Cover, 5, 1.0), part(Part::Biome, 9, 1.0)], 7);
        hist.commit();
        let t2 = tile(&w);
        assert!(cells.iter().all(|&i| t2.cover.get(i) == if t.cover.get(i) == 2 { 2 } else { 5 }) && cells.iter().all(|&i| t2.biome.get(i) == 9));
        // Rubbed out: the slots named emptied.
        hist.locks = Locks::default();
        hist.begin("rub out", 0);
        paint_parts(&mut hist.edit(&mut w, 0), &hard_brush(30.0), 0.0, 0.0, &[part(Part::Cover, 0, 1.0), part(Part::Trees, 0, 1.0), part(Part::Pockets, 0, 1.0)], 8);
        hist.commit();
        let t3 = tile(&w);
        assert!(cells.iter().all(|&i| (t3.cover.get(i), t3.objects.get(i), t3.pockets.get(i), t3.terrain.get(i)) == (0, 0, 0, 3)));
    }

    /// Annotations are painted in their colour, rubbed out with 0, and
    /// undone as any paint.
    #[test]
    fn annotations_are_painted_rubbed_out_and_undone() {
        let mut w = world(1);
        let mut hist = History::default();
        let at = |w: &World, x: i32, z: i32| w.dims[0].ground().view(TilePos::containing(x, z)).unwrap().annotations.get(local_index(x, z));
        hist.begin("mark", 0);
        paint_annotation(&mut hist.edit(&mut w, 0), &hard_brush(6.0), 10.0, 10.0, 14, 1);
        hist.commit();
        assert_eq!((at(&w, 10, 10), at(&w, 15, 10), at(&w, 30, 10)), (14, 14, 0));
        // One of the map's own colours, past the fifteen; past the last
        // there can be, the last.
        hist.begin("mark", 0);
        paint_annotation(&mut hist.edit(&mut w, 0), &hard_brush(1.0), 40.0, 40.0, 99, 2);
        hist.commit();
        assert_eq!(at(&w, 40, 40), 99);
        hist.begin("mark", 0);
        paint_annotation(&mut hist.edit(&mut w, 0), &hard_brush(1.0), 40.0, 40.0, 999, 2);
        hist.commit();
        assert_eq!(at(&w, 40, 40), crate::annotations::MAX);
        hist.begin("rub out", 0);
        paint_annotation(&mut hist.edit(&mut w, 0), &hard_brush(2.0), 10.0, 10.0, 0, 3);
        hist.commit();
        assert_eq!((at(&w, 10, 10), at(&w, 15, 10)), (0, 14));
        hist.undo(&mut w);
        assert_eq!(at(&w, 10, 10), 14);
    }

    /// A curve's ribbon is painted as wide as it is at each point, every
    /// column along it at least however thin, and is undone in one step.
    /// Annotation layers overlap: each painted over the colour and the
    /// other layers of a column, and rubbed out alone; a colour painted
    /// over them takes the place of the colour alone.
    #[test]
    fn annotation_layers_overlap() {
        let mut w = world(1);
        let mut hist = History::default();
        hist.begin("notes", 0);
        let at = |w: &World, x: i32, z: i32| w.dims[0].ground().view(TilePos::containing(x, z)).unwrap().notes(local_index(x, z)).collect::<Vec<u16>>();
        paint_annotation(&mut hist.edit(&mut w, 0), &hard_brush(6.0), 10.0, 10.0, 14, 1);
        paint_annotation_layer(&mut hist.edit(&mut w, 0), &hard_brush(6.0), 10.0, 10.0, 20, 2);
        paint_annotation_layer(&mut hist.edit(&mut w, 0), &hard_brush(6.0), 14.0, 10.0, 21, 3);
        paint_annotation_layer(&mut hist.edit(&mut w, 0), &hard_brush(6.0), 10.0, 10.0, 20, 4);
        assert_eq!(at(&w, 10, 10), vec![14, 20, 21], "a colour and two layers");
        assert_eq!(at(&w, 18, 10), vec![21]);
        paint_annotation(&mut hist.edit(&mut w, 0), &hard_brush(2.0), 10.0, 10.0, 3, 5);
        assert_eq!(at(&w, 10, 10), vec![3, 20, 21], "the colour changes, the layers stay");
        erase_annotation(&mut hist.edit(&mut w, 0), &hard_brush(2.0), 10.0, 10.0, 20, 6);
        assert_eq!(at(&w, 10, 10), vec![3, 21], "one layer rubbed out alone");
        paint_annotation(&mut hist.edit(&mut w, 0), &hard_brush(2.0), 10.0, 10.0, 0, 7);
        assert_eq!(at(&w, 10, 10), vec![21], "the colour rubbed out, the layer left");
        paint_annotation_ribbon(&mut hist.edit(&mut w, 0), &[([30.5, 30.5], 2.0), ([40.5, 30.5], 2.0)], 20, true);
        paint_annotation_ribbon(&mut hist.edit(&mut w, 0), &[([30.5, 30.5], 2.0), ([30.5, 40.5], 2.0)], 21, true);
        assert_eq!(at(&w, 30, 30), vec![20, 21], "curves overlap too");
        hist.commit();
        hist.undo(&mut w);
        assert!(at(&w, 10, 10).is_empty() && at(&w, 30, 30).is_empty(), "undone");
    }

    #[test]
    fn a_curves_ribbon_is_painted_widening() {
        use crate::curve::{Curve, CurvePoint, Interp};
        let mut w = world(1);
        let mut hist = History::default();
        let at = |w: &World, x: i32, z: i32| w.dims[0].ground().view(TilePos::containing(x, z)).unwrap().annotations.get(local_index(x, z));
        let curve = Curve { points: vec![CurvePoint::new([4.0, 20.0]), CurvePoint::new([100.0, 20.0])], interp: Interp::CatmullRom };
        hist.begin("curve", 0);
        paint_annotation_ribbon(&mut hist.edit(&mut w, 0), &curve.ribbon(2.0, 20.0), 20, false);
        hist.commit();
        let across = |x: i32| (0..64).filter(|&z| at(&w, x, z) == 20).count();
        assert!((1..=3).contains(&across(6)), "narrow at its start: {}", across(6));
        assert!((17..=21).contains(&across(98)), "wide at its end: {}", across(98));
        assert!(across(52) > across(6) && across(52) < across(98));
        assert_eq!(at(&w, 110, 20), 0, "nothing past its end");
        // A hair-thin diagonal still marks a line of columns, without gaps.
        let thin = Curve { points: vec![CurvePoint::new([0.0, 30.0]), CurvePoint::new([30.0, 60.0])], interp: Interp::Polyline };
        hist.begin("thin", 0);
        paint_annotation_ribbon(&mut hist.edit(&mut w, 0), &thin.ribbon(0.1, 0.1), 3, false);
        hist.commit();
        assert!((2..28).all(|x| (28..62).any(|z| at(&w, x, z) == 3)));
        hist.undo(&mut w);
        hist.undo(&mut w);
        assert_eq!(at(&w, 98, 20), 0);
    }

    fn select(w: &mut World, hist: &mut History, s: crate::selection::Selection) {
        assert!(hist.select(w, 0, "Select", Some(s)));
    }

    fn heights(w: &mut World) -> Vec<(TilePos, Vec<f32>)> {
        let ground = w.dims[0].ground_mut();
        // In the order of the tiles, not of the map's table, which an undo
        // may change.
        let mut positions: Vec<TilePos> = ground.positions().collect();
        positions.sort_by_key(|p| (p.z, p.x));
        positions.into_iter().map(|p| (p, ground.tile_mut(p).unwrap().top.dense().to_vec())).collect()
    }

    #[test]
    fn a_brush_changes_nothing_outside_the_selection() {
        use crate::selection::{Selection, Shape};
        let mut w = world(2);
        let mut hist = History::default();
        select(&mut w, &mut hist, Selection::shape(&Shape::Rect(BlockRect::new(0, 0, 40, 40))));
        let before = heights(&mut w);
        let terrain = w.registry.terrain_by_name("Gravel").unwrap();
        // Strokes wholly outside: nothing at all, not even a step to undo.
        hist.begin("outside", 0);
        let mut e = hist.edit(&mut w, 0);
        raise(&mut e, &hard_brush(10.0), -60.0, -60.0, 5.0, Surface::Top);
        smooth(&mut e, &hard_brush(10.0), 100.0, 100.0, Surface::Top);
        paint_terrain(&mut e, &hard_brush(10.0), -60.0, 100.0, terrain, 1);
        assert!(!hist.commit());
        assert_eq!(heights(&mut w), before);
        // Across its edge: raised inside, as it was outside.
        hist.begin("across", 0);
        raise(&mut hist.edit(&mut w, 0), &hard_brush(30.0), 0.0, 20.0, 5.0, Surface::Top);
        paint_terrain(&mut hist.edit(&mut w, 0), &hard_brush(30.0), 0.0, 20.0, terrain, 1);
        hist.commit();
        let h = |w: &World, x, z| height_at(&w.dims[0], 0, x, z, Surface::Top).unwrap();
        let t = |w: &World, x, z| w.dims[0].ground().view(TilePos::containing(x, z)).unwrap().terrain.get(local_index(x, z));
        assert_eq!(h(&w, 5, 20), 69.0);
        assert_eq!(h(&w, -5, 20), 64.0);
        assert_eq!(t(&w, 5, 20), terrain.0);
        assert_eq!(t(&w, -5, 20), 1);
        // Undone, the map is as it was; and the selection goes too.
        hist.undo(&mut w);
        assert_eq!(heights(&mut w), before);
        hist.undo(&mut w);
        assert!(w.dims[0].selection.is_none());
        hist.redo(&mut w);
        assert!(w.dims[0].selection.is_some());
    }

    #[test]
    fn a_feathered_selection_weighs_the_brush() {
        use crate::selection::{Selection, Shape};
        let mut w = world(2);
        let mut hist = History::default();
        select(&mut w, &mut hist, Selection::shape(&Shape::Rect(BlockRect::new(-100, -100, 0, 100))).feather(20));
        hist.begin("raise", 0);
        raise(&mut hist.edit(&mut w, 0), &hard_brush(60.0), 0.0, 0.0, 20.0, Surface::Top);
        hist.commit();
        let sel = w.dims[0].selection.clone().unwrap();
        let mut last = f32::MAX;
        for x in -30..30 {
            let got = height_at(&w.dims[0], 0, x, 0, Surface::Top).unwrap() - 64.0;
            let want = 20.0 * sel.weight(x, 0);
            assert!((got - want).abs() <= 0.06, "{x}: {got} for {want}");
            assert!(got <= last);
            last = got;
        }
        assert_eq!(height_at(&w.dims[0], 0, -30, 0, Surface::Top), Some(84.0));
        assert_eq!(height_at(&w.dims[0], 0, 30, 0, Surface::Top), Some(64.0));
        let mid = height_at(&w.dims[0], 0, 0, 0, Surface::Top).unwrap();
        assert!(mid > 66.0 && mid < 82.0, "{mid}");
    }

    #[test]
    fn a_fill_keeps_to_the_selection() {
        use crate::selection::{Selection, Shape};
        let mut w = world(1);
        let mut hist = History::default();
        select(&mut w, &mut hist, Selection::shape(&Shape::Ellipse(BlockRect::new(-20, -20, 20, 20))));
        hist.begin("fill", 0);
        let n = flood_fill(&mut hist.edit(&mut w, 0), 0, 0, Flood::Fill(70), 1_000_000).unwrap();
        hist.commit();
        let area = w.dims[0].selection.as_ref().unwrap().area() as usize;
        assert_eq!(n, area);
    }

    #[test]
    fn a_pattern_preview_shows_what_the_brush_would_paint() {
        use crate::pattern::Pattern;
        let w = world(4);
        let reg = &w.registry;
        let sampler = Pattern::default().sampler(&[(reg.terrain_by_name("Grass").unwrap(), 1.0), (reg.terrain_by_name("Gravel").unwrap(), 1.0)]);
        // A small brush: every column, as painting would give it.
        let small = pattern_preview(&w.dims[0], &hard_brush(20.0), 10.0, -5.0, &sampler, 256);
        assert_eq!(small.step, 1);
        assert_eq!(small.size, [small.rect.width() as usize, small.rect.depth() as usize]);
        let at = |p: &PatternPreview, i: usize, j: usize| p.cells[j * p.size[0] + i];
        assert_eq!(at(&small, 0, 0), None, "a corner is off a round brush");
        let (i, j) = (small.size[0] / 2, small.size[1] / 2);
        assert_eq!(at(&small, i, j), sampler.terrain(small.rect.x0 + i as i32, small.rect.z0 + j as i32));
        let mut edit_world = world(4);
        let mut history = History::new(2);
        history.begin("paint", 0);
        paint_pattern(&mut history.edit(&mut edit_world, 0), &hard_brush(20.0), 10.0, -5.0, 1, &sampler);
        let (x, z) = (small.rect.x0 + i as i32, small.rect.z0 + j as i32);
        let tile = edit_world.dims[0].ground().view(TilePos::containing(x, z)).unwrap();
        assert_eq!(Some(TerrainId(tile.terrain.get(local_index(x, z)))), at(&small, i, j));
        // A big one: sampled, never more than asked.
        let big = pattern_preview(&w.dims[0], &hard_brush(1000.0), 0.0, 0.0, &sampler, 128);
        assert!(big.step > 1 && big.size[0] <= 128 && big.size[1] <= 128, "{} {:?}", big.step, big.size);
        assert!(big.cells.iter().filter(|c| c.is_some()).count() > big.cells.len() / 2);
    }

    fn h(w: &World, x: i32, z: i32) -> f32 {
        height_at(&w.dims[0], 0, x, z, Surface::Top).unwrap()
    }

    #[test]
    fn raise_spans_tile_borders_and_negative_coordinates() {
        let mut w = world(1);
        let mut hist = History::default();
        hist.begin("Raise", 0);
        raise(&mut hist.edit(&mut w, 0), &hard_brush(6.0), 0.0, 0.0, 10.0, Surface::Top);
        hist.commit();
        for (x, z) in [(0, 0), (-1, -1), (-1, 0), (0, -1), (4, 3), (-5, -3)] {
            assert_eq!(h(&w, x, z), 74.0, "({x}, {z})");
        }
        assert_eq!(h(&w, 6, 0), 64.0);
        assert_eq!(h(&w, -7, 0), 64.0);
        // Four tiles were touched; undo restores all of them.
        hist.undo(&mut w);
        assert_eq!(h(&w, -1, -1), 64.0);
    }

    #[test]
    fn soft_brush_raises_less_at_the_rim_and_stays_on_the_grid() {
        let mut w = world(1);
        let mut hist = History::default();
        let brush = Brush {
            radius: 20.0,
            ..Brush::default()
        };
        hist.begin("Raise", 0);
        raise(&mut hist.edit(&mut w, 0), &brush, 0.5, 0.5, 8.0, Surface::Top);
        hist.commit();
        let centre = h(&w, 0, 0);
        let mid = h(&w, 10, 0);
        let rim = h(&w, 19, 0);
        assert!(centre > mid && mid > rim && rim >= 64.0, "{centre} {mid} {rim}");
        assert_eq!(mid, snap_height(mid));
    }

    #[test]
    fn heights_are_clamped_to_the_build_limits() {
        let mut w = world(1);
        let mut hist = History::default();
        hist.begin("Raise", 0);
        raise(&mut hist.edit(&mut w, 0), &hard_brush(3.0), 0.0, 0.0, 1e6, Surface::Top);
        raise(&mut hist.edit(&mut w, 0), &hard_brush(3.0), 50.0, 50.0, -1e6, Surface::Top);
        hist.commit();
        assert_eq!(h(&w, 0, 0), 320.0);
        assert_eq!(h(&w, 50, 50), -64.0);
    }

    #[test]
    fn flatten_and_smooth_converge() {
        let mut w = world(1);
        let mut hist = History::default();
        hist.begin("Shape", 0);
        raise(&mut hist.edit(&mut w, 0), &hard_brush(4.0), 10.0, 10.0, 20.0, Surface::Top);
        // (13, 10) sits on the rim of the plateau, (15, 10) just outside.
        let before = h(&w, 13, 10);
        assert_eq!((before, h(&w, 15, 10)), (84.0, 64.0));
        smooth(&mut hist.edit(&mut w, 0), &hard_brush(12.0), 10.0, 10.0, Surface::Top);
        let after = h(&w, 13, 10);
        assert!(after < before && after > 64.0, "{before} -> {after}");
        // The plateau's surroundings went up a little.
        assert!(h(&w, 15, 10) > 64.0);
        for _ in 0..20 {
            flatten(&mut hist.edit(&mut w, 0), &hard_brush(12.0), 10.0, 10.0, 70.0, Surface::Top);
        }
        assert_eq!(h(&w, 10, 10), 70.0);
        hist.commit();
    }

    /// Flatten one way leaves the land on the other side of the height as
    /// it was; both ways, it levels both.
    #[test]
    fn flatten_modes_move_the_land_one_way_or_both() {
        let shaped = || {
            let mut w = world(1);
            let mut hist = History::default();
            hist.begin("Shape", 0);
            // A pit at 50 west of x 10, a hill at 80 east of it, on land at 64.
            set_height(&mut hist.edit(&mut w, 0), &hard_brush(3.0), 4.0, 10.0, 50.0, Surface::Top);
            set_height(&mut hist.edit(&mut w, 0), &hard_brush(3.0), 16.0, 10.0, 80.0, Surface::Top);
            hist.commit();
            (w, hist)
        };
        for (mode, pit, hill) in [(FlattenMode::Both, 64.0, 64.0), (FlattenMode::RaiseOnly, 64.0, 80.0), (FlattenMode::LowerOnly, 50.0, 64.0)] {
            let (mut w, mut hist) = shaped();
            hist.begin("Flatten", 0);
            for _ in 0..20 {
                flatten_with(&mut hist.edit(&mut w, 0), &hard_brush(12.0), 10.0, 10.0, 64.0, Surface::Top, mode, None);
            }
            hist.commit();
            assert_eq!((h(&w, 4, 10), h(&w, 16, 10)), (pit, hill), "{mode:?}");
            assert_eq!(h(&w, 10, 10), 64.0, "{mode:?}: the land at the height stays");
        }
    }

    /// With the theme, the columns flattened get the terrain their new
    /// height calls for, and those the mode leaves keep theirs.
    #[test]
    fn flatten_applies_the_theme_to_what_it_flattens() {
        let mut w = world(1);
        let mut hist = History::default();
        hist.begin("Shape", 0);
        set_height(&mut hist.edit(&mut w, 0), &hard_brush(3.0), 4.0, 10.0, 50.0, Surface::Top);
        set_height(&mut hist.edit(&mut w, 0), &hard_brush(3.0), 16.0, 10.0, 80.0, Surface::Top);
        hist.commit();
        let terrain = |w: &World, x: i32, z: i32| w.dims[0].ground().view(TilePos::containing(x, z)).unwrap().terrain.get(local_index(x, z));
        let before = terrain(&w, 16, 10);
        // Each height its own terrain, to see which columns were painted.
        let theme = |h: f32| TerrainId(100 + h as u16);
        hist.begin("Flatten", 0);
        for _ in 0..20 {
            flatten_with(&mut hist.edit(&mut w, 0), &hard_brush(12.0), 10.0, 10.0, 64.0, Surface::Top, FlattenMode::RaiseOnly, Some(&theme));
        }
        hist.commit();
        assert_eq!(terrain(&w, 4, 10), 164, "the pit, raised to 64");
        assert_eq!(terrain(&w, 10, 10), 164, "the land at the height");
        assert_eq!(terrain(&w, 16, 10), before, "the hill, left as it was");
        assert_eq!(terrain(&w, 40, 10), before, "outside the brush");
    }

    /// Flattening toward 63.8 the land at or below 63 brings it to 63
    /// exactly, from below and from 63.3 (at 63 in blocks), rather than
    /// leaving it at 63.1, where the test let go of it.
    #[test]
    fn flatten_stops_on_a_sharp_limit() {
        let mut w = world(1);
        let mut hist = History::default();
        hist.begin("Flatten", 0);
        set_height(&mut hist.edit(&mut w, 0), &hard_brush(12.0), 10.0, 10.0, 60.4, Surface::Top);
        set_height(&mut hist.edit(&mut w, 0), &hard_brush(0.5), 10.5, 10.5, 63.3, Surface::Top);
        let mut brush = hard_brush(12.0);
        brush.strength = 0.3;
        brush.filter = Some(std::sync::Arc::new(crate::filter::Filter {
            below: Some(63.0),
            ..crate::filter::Filter::default()
        }));
        for _ in 0..30 {
            flatten(&mut hist.edit(&mut w, 0), &brush, 10.0, 10.0, 63.8, Surface::Top);
        }
        hist.commit();
        assert_eq!(h(&w, 5, 10), 63.0);
        assert_eq!(h(&w, 10, 10), 63.0);
        // Outside the brush, the land is as it was.
        assert_eq!(h(&w, 40, 10), 64.0);
    }

    /// A square turned 45° acts on all of its footprint, its corners too,
    /// not on the square of its radius alone.
    #[test]
    fn a_turned_square_reaches_its_corners() {
        let mut w = world(1);
        let mut hist = History::default();
        hist.begin("Raise", 0);
        let mut brush = hard_brush(10.0);
        brush.shape = BrushShape::Square;
        brush.rotation = 45.0;
        raise(&mut hist.edit(&mut w, 0), &brush, 0.0, 0.0, 5.0, Surface::Top);
        hist.commit();
        // 13 blocks east: in the turned square (its corner is 14.1 out), past
        // its radius.
        assert_eq!(h(&w, 13, 0), 69.0);
        assert_eq!(h(&w, 9, 9), 64.0);
    }

    /// Smoothing a coast never raises the sea: the land keeps a water
    /// level of 65 under its ground, as a WorldPainter map's does, and
    /// the land lowered under it stays dry, never at 65 (Kitt's coasts).
    /// The lake a Flood made keeps its own.
    #[test]
    fn smoothing_a_coast_keeps_the_sea_level() {
        let mut w = world(1);
        let ground = w.dims[0].ground_mut();
        for z in -TILE_SIZE..TILE_SIZE {
            for x in -TILE_SIZE..TILE_SIZE {
                let tile = ground.tile_mut(TilePos::containing(x, z)).unwrap();
                let i = local_index(x, z);
                // The sea west of x = 0, falling away; land east, rising
                // from 67 to 75, with a stale water level of 65 under it;
                // a lake at 68 in a hollow far east.
                let (top, water) = if x < 0 { (60.0 + x as f32 / 20.0, 63) } else if x > 100 && (z - 10).abs() < 5 { (66.0, 68) } else { (67.0 + x as f32 / 15.0, 65) };
                tile.top.set(i, top);
                tile.fluid.set(i, water);
            }
        }
        let wet = |w: &World| {
            let mut levels = std::collections::BTreeSet::new();
            for z in -TILE_SIZE..TILE_SIZE {
                for x in -TILE_SIZE..100 {
                    let t = w.dims[0].ground().view(TilePos::containing(x, z)).unwrap();
                    let i = local_index(x, z);
                    let (top, f) = (block_top(t.top.get(i)), t.fluid.get(i));
                    if f != NO_FLUID && f as i32 > top {
                        levels.insert(f);
                    }
                }
            }
            levels
        };
        assert_eq!(wet(&w), [63].into());
        let mut hist = History::default();
        hist.begin("Smooth", 0);
        for k in 0..40 {
            let z = -60.0 + k as f32 * 3.0;
            smooth(&mut hist.edit(&mut w, 0), &hard_brush(14.0), 0.0, z, Surface::Top);
            smooth(&mut hist.edit(&mut w, 0), &hard_brush(14.0), 6.0, z, Surface::Top);
        }
        // And the land dug under the sea's level, away from it: dry, as it
        // was (Flood fills it), not the 65 kept there.
        raise(&mut hist.edit(&mut w, 0), &hard_brush(4.0), 60.0, 40.0, -14.0, Surface::Top);
        hist.commit();
        assert!(h(&w, 2, 0) < 64.5, "the coast smoothed: {}", h(&w, 2, 0));
        assert_eq!(wet(&w), [63].into(), "only the sea's water by the coast");
        let t = w.dims[0].ground().view(TilePos::containing(60, 40)).unwrap();
        assert!(block_top(t.top.get(local_index(60, 40))) < 63, "dug under the sea");
        assert_eq!(t.fluid.get(local_index(60, 40)), NO_FLUID, "a hole dug inland stays dry");
        let t = w.dims[0].ground().view(TilePos::containing(110, 10)).unwrap();
        assert_eq!(t.fluid.get(local_index(110, 10)), 68, "the lake keeps its level");
    }

    /// Smoothing a river's bank over the sea's level: no water spreads
    /// onto the land, whatever level the land's columns kept under them,
    /// and the bank stops at the river's level rather than standing dry
    /// under it.
    #[test]
    fn smoothing_a_river_bank_floods_no_land() {
        let mut w = world(1);
        let ground = w.dims[0].ground_mut();
        for z in -TILE_SIZE..TILE_SIZE {
            for x in -TILE_SIZE..TILE_SIZE {
                let tile = ground.tile_mut(TilePos::containing(x, z)).unwrap();
                let i = local_index(x, z);
                // A river at 80 along x < 0, its bed at 76; a steep bank
                // east rising from 81, with the river's level kept under it
                // (as a WorldPainter map keeps one in every column).
                let (top, water) = if x < 0 { (76.0, 80) } else { (81.0 + x as f32 * 0.8, 80) };
                tile.top.set(i, top);
                tile.fluid.set(i, water);
            }
        }
        let wet = |w: &World| -> std::collections::BTreeSet<(i32, i32)> {
            let mut out = std::collections::BTreeSet::new();
            for z in -TILE_SIZE..TILE_SIZE {
                for x in -TILE_SIZE..TILE_SIZE {
                    let t = w.dims[0].ground().view(TilePos::containing(x, z)).unwrap();
                    let i = local_index(x, z);
                    if t.fluid.get(i) != NO_FLUID && t.fluid.get(i) as i32 > block_top(t.top.get(i)) {
                        out.insert((x, z));
                    }
                }
            }
            out
        };
        let before = wet(&w);
        let mut hist = History::default();
        hist.begin("Smooth", 0);
        for k in 0..30 {
            smooth(&mut hist.edit(&mut w, 0), &hard_brush(16.0), 4.0, -40.0 + k as f32 * 3.0, Surface::Top);
        }
        hist.commit();
        let after = wet(&w);
        let new: Vec<_> = after.difference(&before).collect();
        assert!(new.is_empty(), "{} columns flooded, as {:?}", new.len(), new.iter().take(5).collect::<Vec<_>>());
        assert!((79.5..81.5).contains(&h(&w, 1, 0)), "the bank smoothed down to the river: {}", h(&w, 1, 0));
        let held = crate::water::check(&w.dims[0]);
        assert_eq!(held.spills, 0, "{held:?}");
    }

    /// Every tool that moves the ground, dabbed along a river's bank over
    /// the sea's level (Fenrir's map): no water spreads onto the land,
    /// whatever level its columns kept under them (the river's, as in a
    /// WorldPainter map, or the sea's), and none runs out of its bed.
    /// Jack (1.5.0, layered Conquest maps): a lake flooded over layered
    /// ground was "half working". Flood fills the shallowest step of the
    /// layers, whose top block lies under the waterline though its height
    /// rounds up to it, but the other tools took that step for dry land:
    /// a brush over the shore dropped its water, and the water tools found
    /// none there.
    #[test]
    fn flooded_layers_stay_under_the_water() {
        let mut w = world(1);
        let ground = w.dims[0].ground_mut();
        for z in -TILE_SIZE..TILE_SIZE {
            for x in -TILE_SIZE..TILE_SIZE {
                let tile = ground.tile_mut(TilePos::containing(x, z)).unwrap();
                let i = local_index(x, z);
                // A lake's bed at 17 west, a shore of layers at 19.6 (five
                // eighths of block 19), land at 23 east; no water yet.
                tile.top.set(i, if x < 0 { 17.0 } else if x < 24 { 19.6 } else { 23.0 });
                tile.fluid.set(i, NO_FLUID);
            }
        }
        let mut h = History::default();
        h.begin("flood", 0);
        flood_fill(&mut h.edit(&mut w, 0), -20, 0, Flood::Fill(20), usize::MAX).unwrap();
        h.commit();
        assert_eq!(water_at(&w.dims[0], -20, 0), Some(20));
        assert_eq!(water_at(&w.dims[0], 10, 0), Some(20), "the layers under the waterline are under the water");
        assert_eq!(water_at(&w.dims[0], 30, 0), None);
        assert!(under_water(19.6, 20, true) && !under_water(19.6, 20, false) && !under_water(19.95, 20, true));
        // The shore's layers smoothed a little lower stay under the water.
        h.begin("shore", 0);
        set_height(&mut h.edit(&mut w, 0), &hard_brush(4.0), 10.0, 0.0, 19.4, Surface::Top);
        h.commit();
        let t = w.dims[0].ground().view(TilePos::containing(10, 0)).unwrap();
        assert!((t.top.get(local_index(10, 0)) - 19.4).abs() < 0.01);
        assert_eq!(water_at(&w.dims[0], 10, 0), Some(20), "a brush over the flooded layers keeps their water");
        assert_eq!(water_at(&w.dims[0], 12, 0), Some(20));
    }

    #[test]
    fn no_sculpting_tool_floods_a_river_bank() {
        type Tool = fn(&mut Edit, f32, f32);
        let tools: [(&str, Tool); 9] = [
            ("lower", |e, x, z| raise(e, &hard_brush(12.0), x, z, -20.0, Surface::Top)),
            ("raise", |e, x, z| raise(e, &hard_brush(12.0), x, z, 6.0, Surface::Top)),
            ("smooth", |e, x, z| smooth(e, &hard_brush(12.0), x, z, Surface::Top)),
            ("flatten", |e, x, z| flatten(e, &hard_brush(12.0), x, z, 70.0, Surface::Top)),
            ("flatten lower only", |e, x, z| flatten_with(e, &hard_brush(12.0), x, z, 70.0, Surface::Top, FlattenMode::LowerOnly, None)),
            ("flatten up", |e, x, z| flatten(e, &hard_brush(12.0), x, z, 90.0, Surface::Top)),
            ("set height", |e, x, z| set_height(e, &hard_brush(12.0), x, z, 66.0, Surface::Top)),
            ("roughen", |e, x, z| roughen(e, &hard_brush(12.0), x, z, 12.0, 7, Surface::Top)),
            ("roughen down", |e, x, z| roughen(e, &hard_brush(12.0), x, z, -12.0, 3, Surface::Top)),
        ];
        let wet = |w: &World| -> std::collections::BTreeSet<(i32, i32)> {
            let mut out = std::collections::BTreeSet::new();
            for z in -TILE_SIZE..TILE_SIZE {
                for x in -TILE_SIZE..TILE_SIZE {
                    let t = w.dims[0].ground().view(TilePos::containing(x, z)).unwrap();
                    let i = local_index(x, z);
                    if t.fluid.get(i) != NO_FLUID && t.fluid.get(i) as i32 > block_top(t.top.get(i)) {
                        out.insert((x, z));
                    }
                }
            }
            out
        };
        for kept in [80, 62] {
            for (name, tool) in tools {
                let mut w = world(1);
                let ground = w.dims[0].ground_mut();
                for z in -TILE_SIZE..TILE_SIZE {
                    for x in -TILE_SIZE..TILE_SIZE {
                        let tile = ground.tile_mut(TilePos::containing(x, z)).unwrap();
                        let i = local_index(x, z);
                        // A river at 80 along x < 0, its bed at 76, the sea
                        // at 62; its bank east rising from 81.
                        let (top, water) = if x < 0 { (76.0, 80) } else { (81.0 + x as f32 * 0.5, kept) };
                        tile.top.set(i, top);
                        tile.fluid.set(i, water);
                    }
                }
                let before = wet(&w);
                let mut hist = History::default();
                hist.begin(name, 0);
                for k in 0..20 {
                    tool(&mut hist.edit(&mut w, 0), 6.0, -40.0 + k as f32 * 4.0);
                }
                hist.commit();
                let new: Vec<_> = wet(&w).difference(&before).copied().collect();
                assert!(new.is_empty(), "{name} (level {kept} kept): {} columns flooded, as {:?}", new.len(), &new[..new.len().min(5)]);
                let held = crate::water::check(&w.dims[0]);
                assert_eq!(held.spills, 0, "{name} (level {kept} kept): {held:?}");
            }
        }
    }

    #[test]
    fn smooth_ignores_columns_outside_the_map() {
        let mut w = world(1);
        let mut hist = History::default();
        hist.begin("Smooth", 0);
        // At the map corner: a naive blur would pull the edge toward zero.
        smooth(&mut hist.edit(&mut w, 0), &hard_brush(10.0), 127.0, 127.0, Surface::Top);
        hist.commit();
        assert_eq!(h(&w, 127, 127), 64.0);
        assert_eq!(h(&w, 120, 125), 64.0);
    }

    #[test]
    fn painting_sets_terrain_and_biome() {
        let mut w = world(1);
        let mut hist = History::default();
        hist.begin("Paint", 0);
        paint_terrain(&mut hist.edit(&mut w, 0), &hard_brush(5.0), 0.0, 0.0, TerrainId(7), 1);
        paint_biome(&mut hist.edit(&mut w, 0), &hard_brush(5.0), 0.0, 0.0, BiomeId(3), 1);
        hist.commit();
        let t = w.dims[0].ground().view(TilePos::new(-1, -1)).unwrap();
        assert_eq!(t.terrain.get(local_index(-1, -1)), 7);
        assert_eq!(t.biome.get(local_index(-2, -2)), 3);
        assert_eq!(t.terrain.get(local_index(-20, -20)), 1);
    }

    #[test]
    fn slabs_are_stamped_sculpted_and_erased() {
        let mut w = world(1);
        let mut hist = History::default();
        hist.begin("Add level", 0);
        let lvl = hist
            .edit(&mut w, 0)
            .structure()
            .add_level("Island", LevelKind::Solid);
        hist.commit();

        hist.begin("Stamp", 0);
        stamp_slab(
            &mut hist.edit(&mut w, lvl),
            &hard_brush(8.0),
            0.0,
            0.0,
            Anchor::Ground(40.0),
            10.0,
        );
        hist.commit();
        let d = &w.dims[0];
        assert_eq!(height_at(d, lvl, 0, 0, Surface::Top), Some(109.0));
        assert_eq!(height_at(d, lvl, -1, -1, Surface::Bottom), Some(99.0));
        assert_eq!(height_at(d, lvl, 20, 0, Surface::Top), None);
        // The stamp crossed the origin, so four slab tiles exist.
        assert_eq!(d.levels[lvl].len(), 4);

        // Height tools never let the two surfaces cross.
        hist.begin("Lower", 0);
        raise(&mut hist.edit(&mut w, lvl), &hard_brush(3.0), 0.0, 0.0, -500.0, Surface::Top);
        hist.commit();
        let d = &w.dims[0];
        assert_eq!(height_at(d, lvl, 0, 0, Surface::Top), None); // collapsed
        assert_eq!(height_at(d, lvl, 5, 0, Surface::Top), Some(109.0));

        hist.begin("Erase", 0);
        erase_slab(&mut hist.edit(&mut w, lvl), &hard_brush(30.0), 0.0, 0.0);
        hist.commit();
        assert_eq!(w.dims[0].levels[lvl].len(), 0);
        hist.undo(&mut w);
        assert_eq!(w.dims[0].levels[lvl].len(), 4);
    }

    #[test]
    fn flood_fill_stays_inside_the_basin() {
        let mut w = world(1);
        let mut hist = History::default();
        hist.begin("Dig", 0);
        // No water anywhere, then a pit of radius 10 that is 14 blocks deep.
        for pos in w.dims[0].ground().positions().collect::<Vec<_>>() {
            hist.edit(&mut w, 0).tile_mut(pos).unwrap().fluid.fill(NO_FLUID);
        }
        raise(&mut hist.edit(&mut w, 0), &hard_brush(10.0), 0.0, 0.0, -14.0, Surface::Top);
        hist.commit();

        hist.begin("Flood", 0);
        let n = flood_fill(&mut hist.edit(&mut w, 0), 0, 0, Flood::Fill(60), usize::MAX).unwrap();
        hist.commit();
        let fluid = |w: &World, x: i32, z: i32| {
            let t = w.dims[0].ground().view(TilePos::containing(x, z)).unwrap();
            t.fluid.get(local_index(x, z))
        };
        assert!(n > 250 && n < 400, "{n} columns");
        assert_eq!(fluid(&w, 0, 0), 60);
        assert_eq!(fluid(&w, -9, 0), 60);
        assert_eq!(fluid(&w, 12, 0), NO_FLUID);
        // Filling again changes nothing; draining removes the whole lake.
        hist.begin("Flood", 0);
        assert_eq!(flood_fill(&mut hist.edit(&mut w, 0), 0, 0, Flood::Fill(60), usize::MAX), Ok(0));
        assert_eq!(flood_fill(&mut hist.edit(&mut w, 0), 3, 3, Flood::Drain, usize::MAX), Ok(n));
        hist.commit();
        assert_eq!(fluid(&w, 0, 0), NO_FLUID);
    }

    /// A lake raised by a block covers its shore a block over it; lowered by
    /// a block, it uncovers that shore and leaves the ground as it was;
    /// lowered layer by layer, it is gone at the last.
    #[test]
    fn water_rises_and_falls_a_block_at_a_time() {
        let mut w = world(1);
        let mut hist = History::default();
        hist.begin("Dig", 0);
        for pos in w.dims[0].ground().positions().collect::<Vec<_>>() {
            hist.edit(&mut w, 0).tile_mut(pos).unwrap().fluid.fill(NO_FLUID);
        }
        raise(&mut hist.edit(&mut w, 0), &hard_brush(10.0), 0.0, 0.0, -14.0, Surface::Top);
        flood_fill(&mut hist.edit(&mut w, 0), 0, 0, Flood::Fill(55), usize::MAX).unwrap();
        hist.commit();
        let wet = |w: &World| {
            let dim = &w.dims[0];
            dim.ground().positions().flat_map(|p| (0..TILE_AREA as i32).map(move |i| (p.x * TILE_SIZE + i % TILE_SIZE, p.z * TILE_SIZE + i / TILE_SIZE))).filter(|&(x, z)| water_at(dim, x, z).is_some()).count()
        };
        let ground = w.dims[0].ground().view(TilePos::containing(0, 0)).unwrap().top.dense().into_owned();
        let lake = wet(&w);
        assert_eq!(water_at(&w.dims[0], 0, 0), Some(55));
        hist.begin("Raise", 0);
        assert_eq!(raise_water(&mut hist.edit(&mut w, 0), 0, 0, usize::MAX).map(|r| r.1), Some(56));
        hist.commit();
        assert_eq!(water_at(&w.dims[0], 0, 0), Some(56));
        assert!(wet(&w) >= lake, "{} < {lake}", wet(&w));
        hist.begin("Lower", 0);
        let (_, kept) = lower_water(&mut hist.edit(&mut w, 0), 0, 0, usize::MAX).unwrap().unwrap();
        assert!(kept.is_some());
        let (_, kept) = lower_water(&mut hist.edit(&mut w, 0), 0, 0, usize::MAX).unwrap().unwrap();
        hist.commit();
        assert!(kept.is_some());
        assert_eq!(water_at(&w.dims[0], 0, 0), Some(54));
        assert!(wet(&w) <= lake);
        // The ground is as it was.
        assert_eq!(w.dims[0].ground().view(TilePos::containing(0, 0)).unwrap().top.dense().into_owned(), ground);
        hist.begin("Lower", 0);
        let mut layers = 0;
        while let Some(Ok((_, kept))) = lower_water(&mut hist.edit(&mut w, 0), 0, 0, usize::MAX) {
            layers += 1;
            if kept.is_none() {
                break;
            }
        }
        hist.commit();
        assert!((1..20).contains(&layers), "{layers}");
        assert_eq!(wet(&w), 0);
        hist.begin("Lower", 0);
        assert!(lower_water(&mut hist.edit(&mut w, 0), 0, 0, usize::MAX).is_none());
        hist.commit();
    }

    #[test]
    fn a_flood_past_its_limit_changes_nothing() {
        let mut w = world(1);
        let fluid = |w: &World| {
            let mut tiles: Vec<((i32, i32), Vec<i16>)> = w.dims[0].ground().positions().map(|p| ((p.x, p.z), w.dims[0].ground().view(p).unwrap().fluid.dense().into_owned())).collect();
            tiles.sort_by_key(|t| t.0);
            tiles
        };
        let before = fluid(&w);
        let mut hist = History::default();
        // Flat land at 64 with the default sea at 63: flooding to 80 would
        // cover the whole map, 65,536 columns. Stopped after 1,000, it would
        // leave a wall of water where it stopped: it floods none.
        hist.begin("Flood", 0);
        assert_eq!(flood_count(&w.dims[0], 0, 0, Flood::Fill(80), 65_535), Err(TooMany));
        assert_eq!(flood_fill(&mut hist.edit(&mut w, 0), 0, 0, Flood::Fill(80), 1000), Err(TooMany));
        hist.commit();
        assert!(fluid(&w) == before, "nothing flooded");
        // Within it, all of it.
        hist.begin("Flood", 0);
        assert_eq!(flood_count(&w.dims[0], 0, 0, Flood::Fill(80), 65_536), Ok(65_536));
        assert_eq!(flood_fill(&mut hist.edit(&mut w, 0), 0, 0, Flood::Fill(80), 65_536), Ok(65_536));
        hist.commit();
        // Raised, lowered or drained past it: left as it was.
        let flooded = fluid(&w);
        assert_ne!(flooded, before);
        hist.begin("Water", 0);
        assert_eq!(raise_water(&mut hist.edit(&mut w, 0), 5, 5, 1000), Some((Err(TooMany), 81)));
        assert_eq!(lower_water(&mut hist.edit(&mut w, 0), 5, 5, 1000), Some(Err(TooMany)));
        assert_eq!(flood_fill(&mut hist.edit(&mut w, 0), 5, 5, Flood::Drain, 1000), Err(TooMany));
        hist.commit();
        assert!(fluid(&w) == flooded, "the water as it was");
        hist.begin("Drain", 0);
        assert_eq!(flood_fill(&mut hist.edit(&mut w, 0), 5, 5, Flood::Drain, 65_536), Ok(65_536));
        hist.commit();
        assert!(w.dims[0].ground().positions().all(|p| w.dims[0].ground().view(p).unwrap().fluid.dense().iter().all(|&f| f == NO_FLUID)), "drained whole");
    }

    #[test]
    fn whole_map_operations() {
        let mut w = world(1);
        let mut hist = History::default();
        hist.begin("Grow", 0);
        let added = add_ground_tiles(
            &mut hist.edit(&mut w, 0),
            TilePos::new(-2, -2),
            TilePos::new(1, 1),
            70.0,
            TerrainId(2),
            63,
        );
        hist.commit();
        assert_eq!(added, 16 - 4);
        assert_eq!(h(&w, -200, -200), 70.0);
        assert_eq!(h(&w, 0, 0), 64.0);

        hist.begin("Shift", 0);
        shift_level(&mut hist.edit(&mut w, 0), 5.0);
        hist.commit();
        assert_eq!(h(&w, 0, 0), 69.0);
        hist.undo(&mut w);
        hist.undo(&mut w);
        assert_eq!(w.dims[0].ground().len(), 4);
    }
    #[test]
    fn filters_limit_where_brushes_act() {
        use crate::filter::{Filter, Match};
        use std::sync::Arc;
        let mut w = world(2);
        let mut hist = History::default();
        // Only above 70: the flat ground at 64 is left alone.
        let high = Brush {
            filter: Some(Arc::new(Filter {
                above: Some(70.0),
                ..Filter::default()
            })),
            ..hard_brush(10.0)
        };
        hist.begin("raise", 0);
        raise(&mut hist.edit(&mut w, 0), &high, 0.0, 0.0, 5.0, Surface::Top);
        hist.commit();
        assert_eq!(h(&w, 0, 0), 64.0);
        // Except on grass (terrain 1, everywhere here): nothing either.
        let except = Brush {
            filter: Some(Arc::new(Filter {
                except_on: Some(vec![Match::Terrain(1)]),
                ..Filter::default()
            })),
            ..hard_brush(10.0)
        };
        hist.begin("raise", 0);
        raise(&mut hist.edit(&mut w, 0), &except, 0.0, 0.0, 5.0, Surface::Top);
        hist.commit();
        assert_eq!(h(&w, 0, 0), 64.0);
        // Only below 70: it raises.
        let low = Brush {
            filter: Some(Arc::new(Filter {
                below: Some(70.0),
                ..Filter::default()
            })),
            ..hard_brush(10.0)
        };
        hist.begin("raise", 0);
        raise(&mut hist.edit(&mut w, 0), &low, 0.0, 0.0, 5.0, Surface::Top);
        hist.commit();
        assert_eq!(h(&w, 0, 0), 69.0);
        // Painting obeys filters too.
        let sand = TerrainId(7);
        hist.begin("paint", 0);
        paint_terrain(&mut hist.edit(&mut w, 0), &high, 0.0, 0.0, sand, 1);
        hist.commit();
        let tile = w.dims[0].ground().view(TilePos::containing(0, 0)).unwrap();
        assert_eq!(tile.terrain.get(local_index(0, 0)), 1);
    }

    /// A raster of cave layers: each column painted in a share as large as
    /// its strength, nothing where it is 0, a locked layer kept.
    #[test]
    fn caves_fill_from_a_raster() {
        let mut w = World::new(WorldMeta::default());
        w.dims[0].ground_mut().insert(TilePos::new(0, 0), Tile::ground(70.0, 1, NO_FLUID));
        let defs = vec![crate::caves::CaveDef::vanilla("A", 1, -64, 320, 63), crate::caves::CaveDef { locked: true, ..crate::caves::CaveDef::vanilla("B", 2, -64, 320, 63) }];
        w.dims[0].caves = crate::caves::CaveLayers::new(defs);
        let mut h = History::default();
        h.begin("caves", 0);
        let changed = fill_caves_from(&mut h.edit(&mut w, 0), &[TilePos::new(0, 0)], |x, _| (1, x as f32 / 127.0));
        h.commit();
        let t = w.dims[0].ground().view(TilePos::new(0, 0)).unwrap();
        let share = |x0: i32, x1: i32| (0..128).flat_map(|z| (x0..x1).map(move |x| (x, z))).filter(|&(x, z)| t.caves.get(local_index(x, z)) == 1).count() as f32 / (128 * (x1 - x0)) as f32;
        assert!(share(0, 16) < 0.12 && share(112, 128) > 0.88, "{} {}", share(0, 16), share(112, 128));
        assert_eq!(t.caves.get(local_index(0, 5)), 0, "nothing at strength 0");
        assert!(changed > 6000, "{changed}");
        drop(t);
        // A locked layer keeps its columns.
        h.begin("locked", 0);
        h.edit(&mut w, 0).par_tiles(vec![TilePos::new(0, 0)], BlockRect::new(0, 0, 128, 128), false, |_, _, tile| tile.caves.set(local_index(3, 3), 2));
        fill_caves_from(&mut h.edit(&mut w, 0), &[TilePos::new(0, 0)], |_, _| (1, 1.0));
        h.commit();
        let t = w.dims[0].ground().view(TilePos::new(0, 0)).unwrap();
        assert_eq!((t.caves.get(local_index(3, 3)), t.caves.get(local_index(4, 3))), (2, 1));
    }

    /// Stacked covers and tree layers (a WorldPainter map's): rubbing out the
    /// cover on top uncovers the one under it, rubbing out a tree layer
    /// leaves the others, and painting a cover takes the place of the whole
    /// stack.
    #[test]
    fn brushes_rub_out_one_stacked_layer_and_paint_over_all() {
        use crate::layer_stack::{Entry, Kind};
        let mut w = crate::generate::generate(&crate::generate::GenParams { tiles_x: 1, tiles_z: 1, ..Default::default() });
        let pos = w.dims[0].ground().positions().next().unwrap();
        {
            let tile = w.dims[0].ground_mut().tile_mut(pos).unwrap();
            for i in 0..crate::TILE_AREA {
                tile.cover.set(i, 3);
                tile.objects.set(i, 1);
                tile.stacked.set(i, &[Entry::new(Kind::Cover, 2, 255), Entry::new(Kind::Objects, 1, 128), Entry::new(Kind::Objects, 4, 40)]);
            }
        }
        let (ox, oz) = pos.origin();
        let brush = hard_brush(4.0);
        let mut history = History::new(2);
        history.begin("Erase", 0);
        erase_cover(&mut history.edit(&mut w, 0), &brush, ox as f32 + 20.5, oz as f32 + 20.5, 3, 1);
        erase_objects(&mut history.edit(&mut w, 0), &brush, ox as f32 + 20.5, oz as f32 + 20.5, 1, 1);
        paint_cover(&mut history.edit(&mut w, 0), &brush, ox as f32 + 60.5, oz as f32 + 60.5, 5, 1);
        history.commit();
        let t = w.dims[0].ground().view(pos).unwrap();
        let i = local_index(ox + 20, oz + 20);
        assert_eq!((t.cover.get(i), t.stacked.covers_under(i)), (2, vec![]), "the cover under it shows");
        assert_eq!((t.objects.get(i), t.stacked.layers_of(i, Kind::Objects, t.objects.get(i))), (4, vec![(4, 40)]), "the other tree layer stays at its strength");
        let j = local_index(ox + 60, oz + 60);
        assert_eq!((t.cover.get(j), t.stacked.covers_under(j)), (5, vec![]), "painting takes the place of the stack");
        assert_eq!(t.stacked.layers_of(j, Kind::Objects, 1), vec![(1, 128), (4, 40)], "the trees are another slot");
        let k = local_index(ox + 100, oz + 100);
        assert_eq!((t.cover.get(k), t.stacked.covers_under(k)), (3, vec![2]), "untouched");
    }

    /// A biome painted above the ground follows it: from its blocks over the
    /// ground up, on a hill as on a plain, never in the ground, the cells
    /// under it left as they were.
    #[test]
    fn a_biome_above_the_ground_follows_it() {
        let mut w = crate::generate::generate(&crate::generate::GenParams { tiles_x: 1, tiles_z: 1, ..Default::default() });
        let pos = w.dims[0].ground().positions().next().unwrap();
        let (ox, oz) = pos.origin();
        {
            let tile = w.dims[0].ground_mut().tile_mut(pos).unwrap();
            for i in 0..crate::TILE_AREA {
                tile.top.set(i, if i % 128 < 64 { 70.0 } else { 120.0 });
            }
        }
        let mut history = History::new(2);
        history.begin("Biome above", 0);
        paint_biome_above(&mut history.edit(&mut w, 0), &hard_brush(200.0), ox as f32 + 64.0, oz as f32 + 64.0, 9, (4, 40), 320, 1);
        history.commit();
        let t = w.dims[0].ground().view(pos).unwrap();
        // The first block of air over the ground, then the cells of 4 whole
        // from 4 blocks over it.
        for (x, ground) in [(10, 70), (100, 120)] {
            let at = |y: i32| t.cave_biomes.get(x, y, 10);
            assert_eq!(at(ground - 1), 0, "not in the ground");
            assert_eq!(at(ground + 3), 0, "not under the blocks over the ground");
            assert_eq!((at(ground + 6), at(ground + 39)), (9, 9), "from the first whole cell 4 blocks over the ground to 40");
            assert_eq!(at(ground + 44), 0, "no higher");
        }
    }

    /// Icon and Jack: "any time I try to lower terrain into the sea it
    /// creates these walls around the area". Land lowered under the sea's
    /// level beside it took no water, and the columns beside the sea were
    /// brought back up to its level: a dry pit walled by banks. It now
    /// deepens and widens the sea, on whole heights and on layers; a pit
    /// dug inland, away from the sea, stays dry.
    #[test]
    fn lowering_into_the_sea_deepens_it() {
        for amount in [-30.0, -29.6] {
            let mut w = world(1);
            let sea = w.meta.sea_level as i16;
            let ground = w.dims[0].ground_mut();
            for z in -TILE_SIZE..TILE_SIZE {
                for x in -TILE_SIZE..TILE_SIZE {
                    let tile = ground.tile_mut(TilePos::containing(x, z)).unwrap();
                    let i = local_index(x, z);
                    // The sea's bed at 50 west, land at 70 east, the sea's
                    // level kept under it (as a generated map has it).
                    tile.top.set(i, if x < 0 { 50.0 } else { 70.0 });
                    tile.fluid.set(i, sea);
                }
            }
            let mut h = History::default();
            h.begin("lower", 0);
            raise(&mut h.edit(&mut w, 0), &hard_brush(16.0), 8.0, 0.0, amount, Surface::Top);
            raise(&mut h.edit(&mut w, 0), &hard_brush(8.0), 80.0, 0.0, amount, Surface::Top);
            h.commit();
            let dim = &w.dims[0];
            let top = |x: i32, z: i32| dim.ground().view(TilePos::containing(x, z)).unwrap().top.get(local_index(x, z));
            for x in 0..23 {
                assert!(top(x, 0) < 41.0, "lowered at {x}: {}", top(x, 0));
                assert_eq!(water_at(dim, x, 0), Some(sea), "the sea over {x} ({amount})");
            }
            assert_eq!(water_at(dim, -4, 0), Some(sea), "the sea's bed deeper, still under it");
            assert_eq!((water_at(dim, 30, 0), top(30, 0)), (None, 70.0), "the land beyond untouched");
            assert!(top(80, 0) < 41.0);
            assert_eq!(water_at(dim, 80, 0), None, "a pit inland stays dry");
        }
    }
}
