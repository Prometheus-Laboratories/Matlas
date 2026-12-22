//! Brush filters, as in WorldPainter: where on the map a brush acts.
//!
//! A filter turns the world under a brush into a weight per column, from 0
//! (the brush does nothing here) to 1. It looks at what the map shows: the
//! height of the topmost surface, its terrain and biome, whether it is under
//! water, its slope and its curvature (hollows and bumps). Every test that is
//! switched on must pass; the height band can fade out over a few blocks.

use crate::compose::{Span, TileStack, block_top};
use crate::coords::{BlockRect, TILE_SIZE, TilePos, local_index};
use crate::world::Dimension;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};

/// Blocks over which "fade at the limits" softens the height band.
pub const FADE: f32 = 4.0;

/// Something a column can be "on".
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Match {
    /// The terrain of the surface.
    Terrain(u16),
    /// The biome painted on the column (0 = automatic).
    Biome(u16),
    /// Under water (or another fluid).
    Water,
    /// Dry land.
    Land,
    /// A layer painted on the column, by its number in its plane.
    Layer(Painted, u16),
    /// Any layer of a palette of the Layers panel (its covers, object
    /// layers, pockets and annotation layers), whatever it holds when the
    /// brush paints (see [`Filter::resolve`]).
    Palette(PaletteMatch),
}

/// A palette a filter asks for: saved by its name; the layers it holds
/// are read from the registry before the filter weighs the columns.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct PaletteMatch {
    pub name: String,
    /// The layers in the palette, as [`Filter::resolve`] last read them.
    #[serde(skip)]
    pub members: Vec<(Painted, u16)>,
}

impl PaletteMatch {
    pub fn new(name: impl Into<String>) -> Self {
        Self { name: name.into(), members: Vec::new() }
    }

    /// The layers palette `name` holds in `reg`: its covers, object layers
    /// (in the plane they are painted in), pockets and annotation layers,
    /// leaving out those removed.
    pub fn members_in(name: &str, reg: &crate::registry::Registry) -> Vec<(Painted, u16)> {
        let mut out = Vec::new();
        out.extend(reg.covers.iter().enumerate().filter(|(_, c)| !c.removed && c.palette == name).map(|(i, _)| (Painted::Cover, i as u16 + 1)));
        out.extend(reg.object_layers.iter().enumerate().filter(|(_, l)| !l.removed && l.palette == name).map(|(i, l)| (if l.understory { Painted::Understory } else { Painted::Objects }, i as u16 + 1)));
        out.extend(reg.pockets.iter().enumerate().filter(|(_, p)| !p.removed && p.palette == name).map(|(i, _)| (Painted::Pockets, i as u16 + 1)));
        out.extend(reg.annotations.custom.iter().enumerate().filter(|(_, a)| !a.removed && a.palette == name).map(|(i, _)| (Painted::Annotation, i as u16 + 16)));
        out
    }
}

/// Palettes are the same by name, whatever was last read of them.
impl PartialEq for PaletteMatch {
    fn eq(&self, other: &Self) -> bool {
        self.name == other.name
    }
}

impl Eq for PaletteMatch {}

impl std::hash::Hash for PaletteMatch {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        self.name.hash(h);
    }
}

/// A plane of layers painted on the columns, as [`crate::tile::Tile`] keeps
/// them: what a filter can ask a column to be "on", besides its terrain
/// and biome.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Painted {
    /// A ground cover (ferns, tall grass, Frost…).
    Cover,
    /// A tree or object layer, the base one.
    Objects,
    /// A sub-canopy object layer.
    Understory,
    /// A layer of underground pockets.
    Pockets,
    /// An annotation colour, 1 to 15.
    Annotation,
}

impl Painted {
    pub const ALL: [Painted; 5] = [Painted::Cover, Painted::Objects, Painted::Understory, Painted::Pockets, Painted::Annotation];

    /// The plane of `tile` it is painted in.
    pub fn plane(self, tile: &crate::tile::Tile) -> &crate::plane::Plane<u16> {
        match self {
            Painted::Cover => &tile.cover,
            Painted::Objects => &tile.objects,
            Painted::Understory => &tile.understory,
            Painted::Pockets => &tile.pockets,
            Painted::Annotation => &tile.annotations,
        }
    }
}

/// The tests of a filter. The default filter lets everything through.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Filter {
    /// Act only at or above this height. A whole number is a block's
    /// (see [`Filter::height_weight`]); with a fraction (19.375, layered
    /// ground) the column's precise height is compared. Saved as an integer
    /// when whole, as filters always were.
    #[serde(with = "limit")]
    pub above: Option<f32>,
    /// Act only at or below this height (as [`Filter::above`]).
    #[serde(with = "limit")]
    pub below: Option<f32>,
    /// With both limits: act outside the band instead of inside it.
    pub beyond: bool,
    /// Soften the height limits over [`FADE`] blocks.
    pub fade: bool,
    /// Act only on columns matching one of these.
    pub only_on: Option<Vec<Match>>,
    /// Never act on columns matching one of these.
    pub except_on: Option<Vec<Match>>,
    /// Act only where the slope is at least / at most `slope` degrees.
    pub slope_above: bool,
    pub slope_below: bool,
    pub slope: f32,
    /// Act only in hollows / on bumps: columns at least `depth` blocks
    /// below / above the mean of the `radius` blocks around them.
    pub hollows: bool,
    pub bumps: bool,
    pub depth: f32,
    pub radius: i32,
    /// Act only on slopes that face `facing` (degrees: 0 north, 90 east),
    /// give or take `facing_spread` degrees: the side the sun lights, the
    /// side in the shade. Level ground faces nowhere.
    pub facing_on: bool,
    pub facing: f32,
    pub facing_spread: f32,
    /// Do nothing near these blocks, layers or structures (see
    /// [`crate::keep_away`]).
    pub keep_away: Option<crate::keep_away::KeepAway>,
    /// Act only near these blocks, layers or structures: within the
    /// distance in full, fading out over the soft edge beyond (the
    /// inverse of `keep_away`).
    pub only_near: Option<crate::keep_away::KeepAway>,
    /// Water judged as on a map smoothed with layers and slopes, as Flood
    /// lays it (see [`crate::ops::under_water`]): set by
    /// [`Filter::resolve`] from the map, never saved.
    #[serde(skip)]
    pub layered: bool,
}

/// Sharp height limits, as a height tool keeps to them.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Band {
    above: Option<f32>,
    below: Option<f32>,
    /// Act outside the band (both limits set).
    beyond: bool,
}

impl Band {
    /// The height `new` that a tool gives a column at `old`, kept on the
    /// side of the limits `old` is on: land at or below 63 raised or
    /// flattened toward 63.8 stops at 63.0 (rather than at 63.1, where the
    /// test lets go of it); land at or above 70 lowered stops at 70.0.
    /// Outside a band it acts beyond, the land stays outside it. A column
    /// whose top is not where the test acts (the brush reached it through
    /// another level) is left as the tool has it.
    pub fn hold(&self, old: f32, new: f32) -> f32 {
        if self.beyond
            && let (Some(a), Some(b)) = (self.above, self.below)
        {
            // Under the band, a block under it (a sixteenth under a limit
            // with a fraction); over it, a block over it.
            let step = |l: f32| if whole(l) { 1.0 } else { 1.0 / 16.0 };
            return if at_limit(old, a) < a {
                new.min(a - step(a))
            } else if at_limit(old, b) > b {
                new.max(b + step(b))
            } else {
                new
            };
        }
        if self.above.is_some_and(|a| at_limit(old, a) < a) || self.below.is_some_and(|b| at_limit(old, b) > b) {
            return new;
        }
        let mut h = new;
        if let Some(b) = self.below {
            h = h.min(b);
        }
        if let Some(a) = self.above {
            h = h.max(a);
        }
        h
    }
}

/// A height limit of whole blocks, as filters had only those.
fn whole(limit: f32) -> bool {
    limit.fract() == 0.0
}

/// The height of a column at `h` as a height test with `limit` reads it:
/// the block its top is in for a whole limit, its precise height for one
/// with a fraction.
fn at_limit(h: f32, limit: f32) -> f32 {
    if whole(limit) { block_top(h) as f32 } else { h }
}

/// A height limit saved as filters always saved it, an integer, when it
/// is whole; with its fraction otherwise. Either is read.
mod limit {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(v: &Option<f32>, s: S) -> Result<S::Ok, S::Error> {
        match *v {
            Some(l) if super::whole(l) && l.abs() < 1e9 => s.serialize_some(&(l as i64)),
            Some(l) => s.serialize_some(&l),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<f32>, D::Error> {
        Option::<f64>::deserialize(d).map(|v| v.map(|l| l as f32))
    }
}

/// Degrees over which the facing test softens at its limits.
pub const FACING_FADE: f32 = 12.0;
/// Slopes gentler than this (degrees) face nowhere.
pub const FACING_MIN_SLOPE: f32 = 4.0;

impl Default for Filter {
    fn default() -> Self {
        Self {
            above: None,
            below: None,
            beyond: false,
            fade: false,
            only_on: None,
            except_on: None,
            slope_above: false,
            slope_below: false,
            slope: 45.0,
            hollows: false,
            bumps: false,
            depth: 1.0,
            radius: 4,
            facing_on: false,
            facing: 180.0,
            facing_spread: 60.0,
            keep_away: None,
            only_near: None,
            layered: false,
        }
    }
}

/// What a filter knows of one column.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Column {
    pub height: f32,
    pub terrain: u16,
    pub biome: u16,
    pub wet: bool,
    /// Degrees.
    pub slope: f32,
    /// Height minus the mean height around.
    pub relief: f32,
    /// The way the slope faces, in degrees (0 north, 90 east); `None`
    /// when not worked out.
    pub aspect: Option<f32>,
    /// The layers painted on the column, by [`Painted`] (0 for none); read
    /// only when the filter asks for layers.
    pub painted: [u16; 5],
    /// The annotation layers over the column's annotation (the first
    /// [`NOTES`] of them; 0 for none), which overlap it.
    pub notes: [u16; NOTES],
}

/// How many annotation layers on one column a filter tells apart.
pub const NOTES: usize = 8;

impl Filter {
    /// Whether any test is on.
    pub fn is_active(&self) -> bool {
        self.above.is_some()
            || self.below.is_some()
            || self.only_on.is_some()
            || self.except_on.is_some()
            || self.slope_above
            || self.slope_below
            || self.hollows
            || self.bumps
            || self.facing_on
            || self.keeps_away()
            || self.only_near.as_ref().is_some_and(|k| k.is_active())
    }

    /// The "Keep away from…" test, when it is on.
    pub fn keeps_away(&self) -> bool {
        self.keep_away.as_ref().is_some_and(|k| k.is_active())
    }

    /// Read the layers each palette of "only on" and "except on" holds in
    /// `reg` now (see [`Match::Palette`]): before the filter weighs the
    /// columns, after the palettes changed; and whether the map is smoothed
    /// with layers, for its water.
    pub fn resolve(&mut self, world: &crate::world::World) {
        self.layered = world.meta.smooth.on;
        let reg = &world.registry;
        let near = [&mut self.keep_away, &mut self.only_near].into_iter().flatten().flat_map(|k| k.near.iter_mut()).filter_map(|n| if let crate::keep_away::Near::Column(m) = n { Some(m) } else { None });
        let lists = [&mut self.only_on, &mut self.except_on].into_iter().flatten().flat_map(|l| l.iter_mut());
        for m in lists.chain(near) {
            if let Match::Palette(p) = m {
                p.members = PaletteMatch::members_in(&p.name, reg);
            }
        }
    }

    /// Whether a test asks for the layers painted on the columns.
    fn needs_layers(&self) -> bool {
        let has = |l: &Option<Vec<Match>>| l.as_ref().is_some_and(|l| l.iter().any(|m| matches!(m, Match::Layer(..) | Match::Palette(_))));
        has(&self.only_on) || has(&self.except_on)
    }

    fn needs_slope(&self) -> bool {
        self.slope_above || self.slope_below || self.facing_on
    }

    /// Weight of the facing test for a slope of `slope` degrees that faces
    /// `aspect`: 1 within the spread, fading to 0 just outside it.
    pub fn facing_weight(&self, slope: f32, aspect: Option<f32>) -> f32 {
        if !self.facing_on {
            return 1.0;
        }
        let Some(aspect) = aspect.filter(|_| slope >= FACING_MIN_SLOPE) else { return 0.0 };
        let away = ((aspect - self.facing + 540.0).rem_euclid(360.0) - 180.0).abs();
        let spread = self.facing_spread.clamp(1.0, 180.0);
        ((spread - away) / FACING_FADE + 0.5).clamp(0.0, 1.0)
    }

    fn needs_relief(&self) -> bool {
        self.hollows || self.bumps
    }

    /// Weight of the height tests at height `h`.
    ///
    /// The tests are in whole blocks, as the game has the land: a column is
    /// at the height of its top ([`block_top`]), whatever fraction of a
    /// block it carries (a map from WorldPainter keeps them) — at 63.2 it is
    /// at 63, at or below 63 like one at 63.0. A limit with a fraction of a
    /// block (19.375, the top of three layers on block 19) is compared with
    /// the column's precise height: layered ground in eighths of a block.
    pub fn height_weight(&self, h: f32) -> f32 {
        let fade = if self.fade { FADE } else { 0.0 };
        // How far inside a limit the column is, in blocks: 1 well inside, 0
        // outside.
        let inside = |d: f32| {
            if fade > 0.0 {
                (d / fade + 0.5).clamp(0.0, 1.0)
            } else if d >= 0.0 {
                1.0
            } else {
                0.0
            }
        };
        let lo = self.above.map(|a| inside(at_limit(h, a) - a));
        let hi = self.below.map(|b| inside(b - at_limit(h, b)));
        match (lo, hi) {
            (None, None) => 1.0,
            (Some(w), None) | (None, Some(w)) => w,
            (Some(a), Some(b)) if self.beyond => (1.0 - a).max(1.0 - b),
            (Some(a), Some(b)) => a.min(b),
        }
    }

    /// The limits a height tool keeps to, when they are sharp (no fade):
    /// see [`Band::hold`].
    pub fn band(&self) -> Option<Band> {
        (!self.fade && (self.above.is_some() || self.below.is_some())).then_some(Band {
            above: self.above,
            below: self.below,
            beyond: self.beyond && self.above.is_some() && self.below.is_some(),
        })
    }

    pub(crate) fn matches(c: &Column, m: &Match) -> bool {
        match m {
            &Match::Terrain(t) => c.terrain == t,
            &Match::Biome(b) => c.biome == b,
            Match::Water => c.wet,
            Match::Land => !c.wet,
            &Match::Layer(p, n) => Self::painted(c, p, n),
            Match::Palette(p) => p.members.iter().any(|&(plane, n)| Self::painted(c, plane, n)),
        }
    }

    fn painted(c: &Column, p: Painted, n: u16) -> bool {
        match p {
            Painted::Annotation => c.painted[Painted::Annotation as usize] == n || (n != 0 && c.notes.contains(&n)),
            _ => c.painted[p as usize] == n,
        }
    }

    /// Whether `c` matches every kind of condition of `only`, as
    /// WorldPainter's "Only on" asks: its terrain, its biome, its water
    /// and each plane of layers listed. Conditions of one kind cannot hold
    /// together on a column (one terrain, one cover…), so any of them does.
    fn matches_all(c: &Column, only: &[Match]) -> bool {
        // The kinds: terrain, biome, water or land, then each plane.
        // A palette's layers lie in several planes: palettes are a kind
        // of their own, any of them doing.
        let kind = |m: &Match| match m {
            Match::Terrain(_) => 0,
            Match::Biome(_) => 1,
            Match::Water | Match::Land => 2,
            &Match::Layer(p, _) => 3 + p as usize,
            Match::Palette(_) => 3 + Painted::ALL.len(),
        };
        let mut asked = [false; 4 + Painted::ALL.len()];
        let mut met = asked;
        for m in only {
            let k = kind(m);
            asked[k] = true;
            met[k] |= Self::matches(c, m);
        }
        asked == met
    }

    /// The weight of one column, from 0 to 1.
    pub fn weight(&self, c: &Column) -> f32 {
        if let Some(only) = &self.only_on
            && !Self::matches_all(c, only)
        {
            return 0.0;
        }
        if let Some(except) = &self.except_on
            && except.iter().any(|m| Self::matches(c, m))
        {
            return 0.0;
        }
        if self.slope_above || self.slope_below {
            let ok = (self.slope_above && c.slope >= self.slope) || (self.slope_below && c.slope <= self.slope);
            if !ok {
                return 0.0;
            }
        }
        if self.needs_relief() {
            let ok = (self.hollows && -c.relief >= self.depth) || (self.bumps && c.relief >= self.depth);
            if !ok {
                return 0.0;
            }
        }
        self.height_weight(c.height) * self.facing_weight(c.slope, c.aspect)
    }

    /// The weights of the columns of `rect` (row-major), worked out by
    /// squares of tiles in parallel, each read with the ring around it, so
    /// that a brush of any size takes little memory at a time.
    pub fn mask(&self, dim: &Dimension, rect: BlockRect) -> Mask {
        self.mask_rows(dim, rect, &|_, x0, x1| x0..x1)
    }

    /// [`Filter::mask`], weighed only where it is wanted: on row `z`, at
    /// the columns `rows(z, x0, x1)` of `x0..x1` (0 elsewhere).
    pub fn mask_rows(&self, dim: &Dimension, rect: BlockRect, rows: &(dyn Fn(i32, i32, i32) -> std::ops::Range<i32> + Sync)) -> Mask {
        let mut ring = 0;
        if self.needs_relief() {
            ring = self.radius.clamp(1, 64);
        }
        if self.needs_slope() {
            ring = ring.max(SLOPE_REACH);
        }
        let (w, d) = (rect.width() as usize, rect.depth() as usize);
        let side = 4 * TILE_SIZE;
        let mut parts = Vec::new();
        let mut z = rect.z0;
        while z < rect.z1 {
            let z1 = ((z.div_euclid(side) + 1) * side).min(rect.z1);
            let mut x = rect.x0;
            while x < rect.x1 {
                let x1 = ((x.div_euclid(side) + 1) * side).min(rect.x1);
                parts.push(BlockRect::new(x, z, x1, z1));
                x = x1;
            }
            z = z1;
        }
        let done: Vec<(BlockRect, Vec<u8>)> = parts
            .into_par_iter()
            .map(|part| {
                let surface = Surface::gather(dim, part.expand(ring), self.needs_layers(), self.layered);
                let relief = self.needs_relief().then(|| surface.local_means(ring));
                // The slope of every column, from the heights alone.
                let (sw, sd) = (surface.rect.width() as usize, surface.rect.depth() as usize);
                let gradients = self.needs_slope().then(|| {
                    let heights: Vec<f32> = surface.columns.iter().map(|c| c.map_or(f32::NAN, |c| c.height)).collect();
                    trend_gradients(&heights, sw, sd, SLOPE_REACH)
                });
                let pw = part.width() as usize;
                let mut out = vec![0u8; pw * part.depth() as usize];
                out.par_chunks_mut(pw).enumerate().for_each(|(j, row)| {
                    let z = part.z0 + j as i32;
                    for x in rows(z, part.x0, part.x1) {
                        let v = &mut row[(x - part.x0) as usize];
                        let Some(mut c) = surface.column(x, z) else { continue };
                        if let Some(gradients) = &gradients {
                            let (gx, gz) = gradients[surface.index(x, z)];
                            c.slope = gx.hypot(gz).atan().to_degrees();
                            if self.facing_on {
                                c.aspect = aspect_of(gx, gz);
                            }
                        }
                        if let Some(means) = &relief {
                            let m = means[surface.index(x, z)];
                            c.relief = if m.is_nan() { 0.0 } else { c.height - m };
                        }
                        *v = (self.weight(&c) * 255.0).round() as u8;
                    }
                });
                if let Some(keep) = self.keep_away.as_ref().filter(|k| k.is_active()) {
                    let far = keep.weights_on(dim, part, self.layered);
                    for (v, f) in out.iter_mut().zip(far) {
                        *v = ((*v as u32 * f as u32 + 127) / 255) as u8;
                    }
                }
                if let Some(near) = self.only_near.as_ref().filter(|k| k.is_active()) {
                    let far = near.weights_on(dim, part, self.layered);
                    for (v, f) in out.iter_mut().zip(far) {
                        *v = ((*v as u32 * (255 - f) as u32 + 127) / 255) as u8;
                    }
                }
                (part, out)
            })
            .collect();
        let mut weights = vec![0u8; w * d];
        for (part, out) in done {
            let pw = part.width() as usize;
            for (j, row) in out.chunks(pw).enumerate() {
                let at = ((part.z0 - rect.z0) as usize + j) * w + (part.x0 - rect.x0) as usize;
                weights[at..at + pw].copy_from_slice(row);
            }
        }
        Mask { rect, weights }
    }
}

/// Blocks around a column the slope is measured over, each way.
pub const SLOPE_REACH: i32 = 4;

/// The height of the ground and its slope, in degrees, at every column of
/// `rect` (row-major; NaN for both where there is no column, the slope NaN
/// where the ground is under water), the slope measured as the slope filter
/// and the Slope view of the map measure it.
/// Without `slopes`, the heights alone (the slopes all NaN).
pub fn heights_and_slopes(dim: &Dimension, rect: BlockRect, slopes: bool) -> (Vec<f32>, Vec<f32>) {
    let ring = if slopes { SLOPE_REACH } else { 0 };
    let surface = Surface::gather(dim, rect.expand(ring), false, false);
    let (sw, sd) = (surface.rect.width() as usize, surface.rect.depth() as usize);
    let all: Vec<f32> = surface.columns.iter().map(|c| c.map_or(f32::NAN, |c| c.height)).collect();
    let gradients = slopes.then(|| trend_gradients(&all, sw, sd, SLOPE_REACH));
    let (w, d) = (rect.width().max(0) as usize, rect.depth().max(0) as usize);
    let (mut heights, mut out) = (vec![f32::NAN; w * d], vec![f32::NAN; w * d]);
    heights.par_chunks_mut(w.max(1)).zip(out.par_chunks_mut(w.max(1))).enumerate().for_each(|(j, (hs, ss))| {
        let z = rect.z0 + j as i32;
        for (i, (h, s)) in hs.iter_mut().zip(ss.iter_mut()).enumerate() {
            let at = surface.index(rect.x0 + i as i32, z);
            *h = all[at];
            if let Some(g) = &gradients
                && surface.columns[at].is_some_and(|c| !c.wet)
            {
                let (gx, gz) = g[at];
                *s = gx.hypot(gz).atan().to_degrees();
            }
        }
    });
    (heights, out)
}

/// The slope, in degrees, of the plane that best fits the heights around a
/// point (least squares over a square of `2 r + 1` samples a side): the
/// trend of the hillside there, not the steps between single blocks.
/// `h(dx, dz)` is the height `dx`, `dz` samples away (`None` off the map),
/// `spacing` the blocks between samples.
pub fn trend_slope(h: impl Fn(i32, i32) -> Option<f32>, r: i32, spacing: f32) -> f32 {
    let (gx, gz) = trend_gradient(h, r, spacing);
    gx.hypot(gz).atan().to_degrees()
}

/// The way a hillside faces, in degrees (0 north, 90 east), from the rise
/// of its heights toward the east (`gx`) and the south (`gz`): the way
/// water would run down it. `None` on level ground.
pub fn aspect_of(gx: f32, gz: f32) -> Option<f32> {
    if gx == 0.0 && gz == 0.0 {
        return None;
    }
    // Downhill is (−gx, −gz); north is −z.
    Some((-gx).atan2(gz).to_degrees().rem_euclid(360.0))
}

/// The rise of the best-fitting plane (see [`trend_slope`]) toward the east
/// and toward the south, in blocks per block.
pub fn trend_gradient(h: impl Fn(i32, i32) -> Option<f32>, r: i32, spacing: f32) -> (f32, f32) {
    let Some(centre) = h(0, 0) else { return (0.0, 0.0) };
    let (mut sx, mut sz, mut w) = (0.0f32, 0.0f32, 0.0f32);
    for dz in -r..=r {
        for dx in -r..=r {
            // Missing samples count as level with the centre.
            let v = h(dx, dz).unwrap_or(centre) - centre;
            sx += dx as f32 * v;
            sz += dz as f32 * v;
            w += (dx * dx) as f32;
        }
    }
    if w == 0.0 {
        return (0.0, 0.0);
    }
    (sx / w / spacing, sz / w / spacing)
}

/// [`trend_gradient`] at every point of a `w` × `d` grid of heights (row
/// by row, NaN where there is none), at once: the sums over each square
/// split into a pass along the rows and one along the columns, each a few
/// additions a point, rather than the whole square summed point by point.
/// Each pass runs over whole rows at a time, in parallel, the sums at
/// every point made in the same order as one point at a time would.
pub fn trend_gradients(heights: &[f32], w: usize, d: usize, r: i32) -> Vec<(f32, f32)> {
    let r = r as isize;
    // Along the rows: Σ dx·f and Σ f over the row's part of the square, for
    // the heights where there are some (0 elsewhere) and for where there
    // are (1 or 0).
    let (mut hm, mut hs, mut pm, mut ps) = (vec![0f32; w * d], vec![0f32; w * d], vec![0f32; w * d], vec![0f32; w * d]);
    hm.par_chunks_mut(w.max(1))
        .zip(hs.par_chunks_mut(w.max(1)))
        .zip(pm.par_chunks_mut(w.max(1)).zip(ps.par_chunks_mut(w.max(1))))
        .enumerate()
        .for_each(|(z, ((hm, hs), (pm, ps)))| {
            let row = &heights[z * w..][..w];
            let h: Vec<f32> = row.iter().map(|v| if v.is_nan() { 0.0 } else { *v }).collect();
            let p: Vec<f32> = row.iter().map(|v| if v.is_nan() { 0.0 } else { 1.0 }).collect();
            for dx in -r..=r {
                // The points x whose x + dx is on the row.
                let (x0, x1) = ((-dx).max(0) as usize, (w as isize - dx.max(0)).max(0) as usize);
                if x0 >= x1 {
                    continue;
                }
                let k = dx as f32;
                let at = (x0 as isize + dx) as usize;
                let (h, p) = (&h[at..at + (x1 - x0)], &p[at..at + (x1 - x0)]);
                for (((((hm, hs), pm), ps), &h), &p) in hm[x0..x1].iter_mut().zip(&mut hs[x0..x1]).zip(&mut pm[x0..x1]).zip(&mut ps[x0..x1]).zip(h).zip(p) {
                    *hm += k * h;
                    *hs += h;
                    *pm += k * p;
                    *ps += p;
                }
            }
        });
    // Then down the columns: Σ over dz of the first, Σ dz·(…) of the second.
    let weight = (2 * r + 1) as f32 * (-r..=r).map(|k| (k * k) as f32).sum::<f32>();
    let mut out = vec![(0f32, 0f32); w * d];
    out.par_chunks_mut(w.max(1)).enumerate().for_each(|(z, out)| {
        let (mut hx, mut hz, mut px, mut pz) = (vec![0f32; w], vec![0f32; w], vec![0f32; w], vec![0f32; w]);
        for dz in -r..=r {
            let j = z as isize + dz;
            if !(0..d as isize).contains(&j) {
                continue;
            }
            let k = dz as f32;
            let at = j as usize * w;
            let (hm, hs, pm, ps) = (&hm[at..at + w], &hs[at..at + w], &pm[at..at + w], &ps[at..at + w]);
            for x in 0..w {
                hx[x] += hm[x];
                px[x] += pm[x];
                hz[x] += k * hs[x];
                pz[x] += k * ps[x];
            }
        }
        // Σ dx (h − centre) over the heights there are: missing ones count
        // as level with the centre.
        for (x, o) in out.iter_mut().enumerate() {
            let c = heights[z * w + x];
            if !c.is_nan() {
                *o = ((hx[x] - c * px[x]) / weight, (hz[x] - c * pz[x]) / weight);
            }
        }
    });
    out
}

/// The weights of a filter over a rectangle.
#[derive(Debug, Clone)]
pub struct Mask {
    pub rect: BlockRect,
    weights: Vec<u8>,
}

impl Mask {
    /// A mask of the given weights (row-major over `rect`).
    pub(crate) fn from_weights(rect: BlockRect, weights: Vec<u8>) -> Self {
        debug_assert_eq!(weights.len(), rect.width() as usize * rect.depth() as usize);
        Self { rect, weights }
    }

    /// Multiply every weight by the matching one of `other` (the same rect).
    pub(crate) fn times(&mut self, other: &[u8]) {
        for (w, &o) in self.weights.iter_mut().zip(other) {
            *w = ((*w as u32 * o as u32 + 127) / 255) as u8;
        }
    }

    /// Weight of column `(x, z)`, 0 outside the rectangle.
    #[inline]
    pub fn get(&self, x: i32, z: i32) -> f32 {
        let r = &self.rect;
        if x < r.x0 || z < r.z0 || x >= r.x1 || z >= r.z1 {
            return 0.0;
        }
        self.weights[(z - r.z0) as usize * r.width() as usize + (x - r.x0) as usize] as f32 / 255.0
    }
}

/// The composed surface of a rectangle of columns.
pub(crate) struct Surface {
    pub(crate) rect: BlockRect,
    columns: Vec<Option<Column>>,
}

impl Surface {
    /// The columns of `rect`; their layers read with `layers`, their water
    /// as on a `layered` map or not (see [`crate::ops::under_water`]).
    pub(crate) fn gather(dim: &Dimension, rect: BlockRect, layers: bool, layered: bool) -> Self {
        let width = rect.width() as usize;
        let mut columns: Vec<Option<Column>> = vec![None; width * rect.depth() as usize];
        // In bands, one per row of tiles, filled in parallel; the ground
        // alone (most tiles) read from its planes as they are.
        let mut bands: Vec<(i32, &mut [Option<Column>])> = Vec::new();
        let mut rest: &mut [Option<Column>] = &mut columns;
        let mut z = rect.z0;
        while z < rect.z1 {
            let end = ((z.div_euclid(TILE_SIZE) + 1) * TILE_SIZE).min(rect.z1);
            let (band, tail) = std::mem::take(&mut rest).split_at_mut((end - z) as usize * width);
            bands.push((z, band));
            rest = tail;
            z = end;
        }
        bands.into_par_iter().for_each(|(z0, band)| {
            let tz = z0.div_euclid(TILE_SIZE);
            let mut spans: Vec<Span> = Vec::new();
            for tx in rect.x0.div_euclid(TILE_SIZE)..=(rect.x1 - 1).div_euclid(TILE_SIZE) {
                let pos = TilePos::new(tx, tz);
                let Some(stack) = TileStack::from_above(dim, pos, false) else { continue };
                let clip = rect.intersect(&pos.rect());
                let ground = stack.ground();
                let flat = stack.is_ground_only().then(|| (ground.top.dense(), ground.terrain.dense()));
                let (fluids, biomes) = (ground.fluid.dense(), ground.biome.dense());
                // The layers, of the level whose surface the top is.
                let painted = |cell: usize, spans: &[Span]| -> ([u16; 5], [u16; NOTES]) {
                    let mut out = [0u16; 5];
                    let mut notes = [0u16; NOTES];
                    if !layers {
                        return (out, notes);
                    }
                    if ground.stacked.has(cell) {
                        for (slot, n) in notes.iter_mut().zip(ground.stacked.notes(cell)) {
                            *slot = n;
                        }
                    }
                    let level = match (stack.is_ground_only(), spans.last()) {
                        (false, Some(top)) => stack.surface_level(cell, top).unwrap_or(0),
                        _ => 0,
                    };
                    let tile = stack.layers().find(|l| l.0 == level).map_or(ground, |l| l.2);
                    for p in Painted::ALL {
                        // Pockets and annotations are the ground's.
                        let from = if matches!(p, Painted::Pockets | Painted::Annotation) { ground } else { tile };
                        out[p as usize] = p.plane(from).get(cell);
                    }
                    (out, notes)
                };
                for z in clip.z0..clip.z1 {
                    let row = &mut band[(z - z0) as usize * width..][..width];
                    for x in clip.x0..clip.x1 {
                        let cell = local_index(x, z);
                        let (height, terrain) = match &flat {
                            Some((tops, terrains)) => (tops[cell], terrains[cell]),
                            None => match stack.surface(cell, &mut spans) {
                                Some((h, t)) => (h, t.0),
                                None => continue,
                            },
                        };
                        let fluid = fluids[cell];
                        let (painted, notes) = painted(cell, &spans);
                        row[(x - rect.x0) as usize] = Some(Column {
                            height,
                            terrain,
                            biome: biomes[cell],
                            wet: crate::ops::under_water(height, fluid, layered),
                            slope: 0.0,
                            relief: 0.0,
                            aspect: None,
                            painted,
                            notes,
                        });
                    }
                }
            }
        });
        Self { rect, columns }
    }

    #[inline]
    fn index(&self, x: i32, z: i32) -> usize {
        (z - self.rect.z0) as usize * self.rect.width() as usize + (x - self.rect.x0) as usize
    }

    pub(crate) fn column(&self, x: i32, z: i32) -> Option<Column> {
        let r = &self.rect;
        if x < r.x0 || z < r.z0 || x >= r.x1 || z >= r.z1 {
            return None;
        }
        self.columns[self.index(x, z)]
    }

    /// Mean height of the `(2k + 1)²` columns around each one (NaN where
    /// none is on the map).
    fn local_means(&self, k: i32) -> Vec<f32> {
        let (w, d) = (self.rect.width() as usize, self.rect.depth() as usize);
        let k = k as usize;
        let mut sum: Vec<f32> = self.columns.iter().map(|c| c.map_or(0.0, |c| c.height)).collect();
        let mut count: Vec<f32> = self.columns.iter().map(|c| c.is_some() as u8 as f32).collect();
        for buf in [&mut sum, &mut count] {
            let mut tmp = vec![0f32; w * d];
            // Rows, then columns: a box filter in two passes.
            crate::ops::box_pass(buf, &mut tmp, d, w, k, false, w);
            crate::ops::box_pass(&tmp, buf, w, d, k, true, w);
        }
        sum.iter().zip(&count).map(|(s, c)| if *c > 0.0 { s / c } else { f32::NAN }).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The gradients as they were first worked out, point by point down the
    /// columns: what [`trend_gradients`] must still give, bit for bit.
    fn trend_gradients_one_by_one(heights: &[f32], w: usize, d: usize, r: i32) -> Vec<(f32, f32)> {
        let r = r as isize;
        // Heights where there are some (0 elsewhere), and where there are.
        let h: Vec<f32> = heights.iter().map(|v| if v.is_nan() { 0.0 } else { *v }).collect();
        let p: Vec<f32> = heights.iter().map(|v| if v.is_nan() { 0.0 } else { 1.0 }).collect();
        // Along the rows: Σ dx·f and Σ f over the row's part of the square.
        let along = |f: &[f32]| -> (Vec<f32>, Vec<f32>) {
            let (mut moment, mut sum) = (vec![0f32; w * d], vec![0f32; w * d]);
            for z in 0..d {
                let row = &f[z * w..][..w];
                for x in 0..w as isize {
                    let (mut m, mut s) = (0.0, 0.0);
                    for dx in -r..=r {
                        let i = x + dx;
                        if (0..w as isize).contains(&i) {
                            let v = row[i as usize];
                            m += dx as f32 * v;
                            s += v;
                        }
                    }
                    moment[z * w + x as usize] = m;
                    sum[z * w + x as usize] = s;
                }
            }
            (moment, sum)
        };
        let (hm, hs) = along(&h);
        let (pm, ps) = along(&p);
        // Then down the columns: Σ over dz of the first, Σ dz·(…) of the second.
        let weight = (2 * r + 1) as f32 * (-r..=r).map(|k| (k * k) as f32).sum::<f32>();
        let mut out = vec![(0f32, 0f32); w * d];
        for z in 0..d as isize {
            for x in 0..w {
                let k = z as usize * w + x;
                if heights[k].is_nan() {
                    continue;
                }
                let (mut hx, mut hz, mut px, mut pz) = (0f32, 0f32, 0f32, 0f32);
                for dz in -r..=r {
                    let j = z + dz;
                    if (0..d as isize).contains(&j) {
                        let i = j as usize * w + x;
                        hx += hm[i];
                        px += pm[i];
                        hz += dz as f32 * hs[i];
                        pz += dz as f32 * ps[i];
                    }
                }
                // Σ dx (h − centre) over the heights there are: missing ones
                // count as level with the centre.
                let c = heights[k];
                out[k] = ((hx - c * px) / weight, (hz - c * pz) / weight);
            }
        }
        out
    }

    #[test]
    fn gradients_by_rows_are_bit_for_bit_those_point_by_point() {
        for (w, d, r) in [(1usize, 1usize, 4), (3, 40, 4), (61, 47, 4), (130, 9, 2), (9, 9, 6)] {
            let mut heights: Vec<f32> = (0..w * d).map(|i| (i as f32 * 0.37).sin() * 40.0 + 64.0 + (i % 7) as f32 * 0.125).collect();
            for k in (0..w * d).filter(|k| (k * 7919) % 11 == 3) {
                heights[k] = f32::NAN;
            }
            let (new, old) = (trend_gradients(&heights, w, d, r), trend_gradients_one_by_one(&heights, w, d, r));
            let bits = |g: &[(f32, f32)]| g.iter().map(|(a, b)| (a.to_bits(), b.to_bits())).collect::<Vec<_>>();
            assert_eq!(bits(&new), bits(&old), "{w} × {d}, r {r}");
        }
    }

    #[test]
    fn gradients_at_once_are_those_one_by_one() {
        let (w, d) = (23usize, 17usize);
        let mut heights: Vec<f32> = (0..w * d).map(|i| ((i % w) as f32 * 0.7 + (i / w) as f32 * 1.3 + ((i * 7919) % 13) as f32 * 0.4).floor()).collect();
        // Some columns missing.
        for k in [0, 5, 40, 41, 200, 390] {
            heights[k] = f32::NAN;
        }
        let all = trend_gradients(&heights, w, d, SLOPE_REACH);
        for z in 0..d as i32 {
            for x in 0..w as i32 {
                let k = z as usize * w + x as usize;
                if heights[k].is_nan() {
                    continue;
                }
                let one = trend_gradient(
                    |dx, dz| {
                        let (sx, sz) = (x + dx, z + dz);
                        if sx < 0 || sz < 0 || sx >= w as i32 || sz >= d as i32 {
                            return None;
                        }
                        let h = heights[sz as usize * w + sx as usize];
                        (!h.is_nan()).then_some(h)
                    },
                    SLOPE_REACH,
                    1.0,
                );
                assert!((all[k].0 - one.0).abs() < 1e-3 && (all[k].1 - one.1).abs() < 1e-3, "at {x}, {z}: {:?} vs {one:?}", all[k]);
            }
        }
    }

    #[test]
    fn slopes_follow_the_hillside_not_the_steps() {
        // A staircase of one block every two: 26.6° on the whole, though
        // every step is either flat or a vertical block.
        let stairs = |dx: i32, _dz: i32| Some((dx.div_euclid(2)) as f32);
        let s = trend_slope(stairs, SLOPE_REACH, 1.0);
        assert!((s - 26.57).abs() < 3.0, "{s}");
        // Flat ground, and a 45° plane, whatever the spacing.
        assert_eq!(trend_slope(|_, _| Some(64.0), 4, 1.0), 0.0);
        let plane = |dx: i32, dz: i32| Some((dx + dz) as f32 * 4.0);
        let s = trend_slope(plane, 2, 4.0);
        assert!((s - 54.74).abs() < 0.1, "{s}");
        // Off the map counts as level.
        assert_eq!(trend_slope(|dx, dz| (dx == 0 && dz == 0).then_some(10.0), 3, 1.0), 0.0);
    }
    use crate::tile::Tile;
    use crate::world::DimensionKind;

    fn column(height: f32) -> Column {
        Column {
            height,
            terrain: 1,
            biome: 0,
            wet: false,
            slope: 10.0,
            relief: 0.0,
            aspect: None,
            painted: [0; 5],
            notes: [0; NOTES],
        }
    }

    #[test]
    fn slopes_face_the_way_water_runs() {
        // Rising toward the south: the hillside faces north.
        assert_eq!(aspect_of(0.0, 1.0), Some(0.0));
        // Rising toward the east: it faces west.
        assert_eq!(aspect_of(1.0, 0.0), Some(270.0));
        assert_eq!(aspect_of(-1.0, 0.0), Some(90.0));
        assert_eq!(aspect_of(0.0, -1.0), Some(180.0));
        assert_eq!(aspect_of(0.0, 0.0), None);
        let south = Filter {
            facing_on: true,
            facing: 180.0,
            facing_spread: 45.0,
            ..Filter::default()
        };
        assert!(south.is_active());
        assert_eq!(south.facing_weight(30.0, Some(180.0)), 1.0);
        assert_eq!(south.facing_weight(30.0, Some(200.0)), 1.0);
        assert_eq!(south.facing_weight(30.0, Some(0.0)), 0.0, "the north side");
        assert_eq!(south.facing_weight(30.0, Some(270.0)), 0.0);
        assert_eq!(south.facing_weight(1.0, Some(180.0)), 0.0, "level ground faces nowhere");
        // The limit is soft.
        let edge = south.facing_weight(30.0, Some(225.0));
        assert!((edge - 0.5).abs() < 1e-4, "{edge}");
        // Across north: 350° is 20° from 10°.
        let north = Filter {
            facing_on: true,
            facing: 10.0,
            facing_spread: 30.0,
            ..Filter::default()
        };
        assert_eq!(north.facing_weight(20.0, Some(350.0)), 1.0);
    }

    #[test]
    fn the_facing_test_reads_the_map() {
        // A pyramid: each of its four sides faces its own way.
        let mut dim = Dimension::new(DimensionKind::Overworld, -64, 320);
        let mut tile = Tile::ground(60.0, 1, crate::tile::NO_FLUID);
        for z in 0..128i32 {
            for x in 0..128i32 {
                let d = (x - 64).abs().max((z - 64).abs());
                tile.top.set(local_index(x, z), 60.0 + (50 - d).max(0) as f32);
            }
        }
        dim.ground_mut().insert(TilePos::new(0, 0), tile);
        let rect = BlockRect::new(0, 0, 128, 128);
        let facing = |degrees: f32| {
            Filter {
                facing_on: true,
                facing: degrees,
                facing_spread: 40.0,
                ..Filter::default()
            }
            .mask(&dim, rect)
        };
        // North is −z: the north side is above the middle on the map.
        let north = facing(0.0);
        assert_eq!(north.get(64, 34), 1.0);
        assert_eq!(north.get(64, 94), 0.0);
        assert_eq!(north.get(34, 64), 0.0);
        let east = facing(90.0);
        assert_eq!(east.get(94, 64), 1.0);
        assert_eq!(east.get(34, 64), 0.0);
        let south = facing(180.0);
        assert_eq!(south.get(64, 94), 1.0);
        // The plain around faces nowhere.
        assert_eq!(south.get(5, 120), 0.0);
    }

    #[test]
    fn the_default_filter_lets_everything_through() {
        let f = Filter::default();
        assert!(!f.is_active());
        assert_eq!(f.weight(&column(-30.0)), 1.0);
    }

    #[test]
    fn height_bands_with_and_without_fade() {
        let mut f = Filter {
            above: Some(60.0),
            below: Some(100.0),
            ..Filter::default()
        };
        assert_eq!(f.height_weight(59.0), 0.0);
        assert_eq!(f.height_weight(60.0), 1.0);
        assert_eq!(f.height_weight(100.0), 1.0);
        assert_eq!(f.height_weight(101.0), 0.0);
        f.beyond = true;
        assert_eq!(f.height_weight(80.0), 0.0);
        assert_eq!(f.height_weight(30.0), 1.0);
        assert_eq!(f.height_weight(130.0), 1.0);
        f.beyond = false;
        f.fade = true;
        assert_eq!(f.height_weight(60.0), 0.5);
        assert!(f.height_weight(57.0) < 0.01);
        assert!(f.height_weight(63.0) > 0.99);
        let only_above = Filter {
            above: Some(70.0),
            ..Filter::default()
        };
        assert_eq!(only_above.height_weight(500.0), 1.0);
        assert_eq!(only_above.height_weight(69.4), 0.0);
        // In whole blocks: 69.9 and 63.2 are at 70 and 63.
        assert_eq!(only_above.height_weight(69.9), 1.0);
        let at_or_below = Filter {
            below: Some(63.0),
            ..Filter::default()
        };
        assert_eq!(at_or_below.height_weight(63.2), 1.0);
        assert_eq!(at_or_below.height_weight(63.0), 1.0);
        assert_eq!(at_or_below.height_weight(63.5), 0.0);
        assert_eq!(at_or_below.height_weight(63.8), 0.0);
    }

    /// Height tools stop at sharp limits, on whole blocks.
    #[test]
    fn height_tools_stop_at_the_limits() {
        let at_or_below = Filter {
            below: Some(63.0),
            ..Filter::default()
        }
        .band()
        .unwrap();
        // Flattened toward 63.8: stops at 63, from below or from 63.3.
        assert_eq!(at_or_below.hold(60.0, 63.1), 63.0);
        assert_eq!(at_or_below.hold(63.3, 63.5), 63.0);
        assert_eq!(at_or_below.hold(60.0, 62.4), 62.4);
        // Above the limit, the test does not act: left alone.
        assert_eq!(at_or_below.hold(70.0, 75.0), 75.0);
        let above = Filter {
            above: Some(70.0),
            ..Filter::default()
        }
        .band()
        .unwrap();
        assert_eq!(above.hold(74.0, 66.0), 70.0);
        let beyond = Filter {
            above: Some(60.0),
            below: Some(80.0),
            beyond: true,
            ..Filter::default()
        }
        .band()
        .unwrap();
        assert_eq!(beyond.hold(50.0, 65.0), 59.0);
        assert_eq!(beyond.hold(90.0, 70.0), 81.0);
        // Faded limits soften the tests: no sharp limit to keep to.
        let faded = Filter {
            below: Some(63.0),
            fade: true,
            ..Filter::default()
        };
        assert_eq!(faded.band(), None);
    }

    /// Jack (layered maps): "At or above" and "At or below" take a height
    /// with its fraction, as the Info panel shows them (19.375, three
    /// layers on block 19), compared with the column's precise height;
    /// whole numbers keep their whole blocks, and are saved as before.
    #[test]
    fn height_limits_take_decimals() {
        let above = Filter { above: Some(19.375), ..Filter::default() };
        assert_eq!(above.height_weight(19.375), 1.0);
        assert_eq!(above.height_weight(19.5), 1.0);
        assert_eq!(above.height_weight(19.25), 0.0, "two layers lie under three");
        // A whole 19 counts the layers on block 19 as at 19, or 20 from
        // half a block up.
        let whole = Filter { above: Some(20.0), ..Filter::default() };
        assert_eq!((whole.height_weight(19.25), whole.height_weight(19.5)), (0.0, 1.0));
        let below = Filter { below: Some(18.875), ..Filter::default() };
        assert_eq!((below.height_weight(18.875), below.height_weight(18.9)), (1.0, 0.0));
        let band = Filter { above: Some(19.125), below: Some(19.75), ..Filter::default() }.band().unwrap();
        assert_eq!(band.hold(19.5, 20.4), 19.75);
        assert_eq!(band.hold(19.5, 18.0), 19.125);
        let outside = Filter { above: Some(19.125), below: Some(19.75), beyond: true, ..Filter::default() }.band().unwrap();
        assert_eq!(outside.hold(18.0, 19.5), 19.0625);
        // Saved: whole numbers as integers, as always; read either way.
        let saved = serde_json::to_string(&Filter { above: Some(63.0), below: Some(19.375), ..Filter::default() }).unwrap();
        assert!(saved.contains("\"above\":63,") && saved.contains("\"below\":19.375"), "{saved}");
        let old: Filter = serde_json::from_str(r#"{"above":70,"below":90}"#).unwrap();
        assert_eq!((old.above, old.below), (Some(70.0), Some(90.0)));
        let back: Filter = serde_json::from_str(&saved).unwrap();
        assert_eq!((back.above, back.below), (Some(63.0), Some(19.375)));
    }

    #[test]
    fn only_on_except_on_slope_and_relief() {
        let mut c = column(64.0);
        let only_grass = Filter {
            only_on: Some(vec![Match::Terrain(1), Match::Water]),
            ..Filter::default()
        };
        // Terrain and water: both, as WorldPainter's Only on.
        assert_eq!(only_grass.weight(&c), 0.0);
        c.wet = true;
        assert_eq!(only_grass.weight(&c), 1.0);
        c.terrain = 5;
        assert_eq!(only_grass.weight(&c), 0.0);
        // Two terrains: either.
        let either = Filter { only_on: Some(vec![Match::Terrain(1), Match::Terrain(5)]), ..Filter::default() };
        assert_eq!(either.weight(&c), 1.0);
        let not_wet = Filter {
            except_on: Some(vec![Match::Water]),
            ..Filter::default()
        };
        assert_eq!(not_wet.weight(&c), 0.0);
        c.wet = false;
        let steep = Filter {
            slope_above: true,
            slope: 30.0,
            ..Filter::default()
        };
        assert_eq!(steep.weight(&c), 0.0);
        c.slope = 40.0;
        assert_eq!(steep.weight(&c), 1.0);
        let hollows = Filter {
            hollows: true,
            depth: 2.0,
            ..Filter::default()
        };
        c.relief = -3.0;
        assert_eq!(hollows.weight(&c), 1.0);
        c.relief = 3.0;
        assert_eq!(hollows.weight(&c), 0.0);
    }

    /// Jack's case: meadow fescue (a cover) on dirt (a terrain) asks for
    /// both on the same column; two covers, either.
    #[test]
    fn only_on_a_layer_and_a_terrain_needs_both() {
        let mut c = column(64.0);
        let (dirt, fescue, ferns) = (3, 7, 8);
        let filter = Filter { only_on: Some(vec![Match::Layer(Painted::Cover, fescue), Match::Terrain(dirt)]), ..Filter::default() };
        c.terrain = dirt;
        assert_eq!(filter.weight(&c), 0.0, "dirt without fescue");
        c.painted[Painted::Cover as usize] = fescue;
        assert_eq!(filter.weight(&c), 1.0, "fescue on dirt");
        c.terrain = 1;
        assert_eq!(filter.weight(&c), 0.0, "fescue on grass");
        let covers = Filter { only_on: Some(vec![Match::Layer(Painted::Cover, fescue), Match::Layer(Painted::Cover, ferns)]), ..Filter::default() };
        assert_eq!(covers.weight(&c), 1.0);
        c.painted[Painted::Cover as usize] = ferns;
        assert_eq!(covers.weight(&c), 1.0);
        c.painted[Painted::Cover as usize] = 0;
        assert_eq!(covers.weight(&c), 0.0);
        // A layer of another plane joins in: both again.
        c.painted[Painted::Cover as usize] = ferns;
        let trees = Filter { only_on: Some(vec![Match::Layer(Painted::Cover, ferns), Match::Layer(Painted::Objects, 2)]), ..Filter::default() };
        assert_eq!(trees.weight(&c), 0.0);
        c.painted[Painted::Objects as usize] = 2;
        assert_eq!(trees.weight(&c), 1.0);
    }

    #[test]
    fn masks_read_the_map() {
        // A tile at 60 with a 10-block-high square plateau in it, half of it
        // under water.
        let mut dim = Dimension::new(DimensionKind::Overworld, -64, 320);
        let mut tile = Tile::ground(60.0, 1, crate::tile::NO_FLUID);
        for z in 40..60 {
            for x in 40..60 {
                tile.top.set(local_index(x, z), 70.0);
            }
        }
        for z in 0..128 {
            for x in 0..20 {
                tile.fluid.set(local_index(x, z), 63);
            }
        }
        dim.ground_mut().insert(TilePos::new(0, 0), tile);
        let rect = BlockRect::new(0, 0, 128, 128);

        let high = Filter {
            above: Some(65.0),
            ..Filter::default()
        }
        .mask(&dim, rect);
        assert_eq!(high.get(50, 50), 1.0);
        assert_eq!(high.get(10, 10), 0.0);
        assert_eq!(high.get(500, 10), 0.0, "outside the mask");

        let dry = Filter {
            except_on: Some(vec![Match::Water]),
            ..Filter::default()
        }
        .mask(&dim, rect);
        assert_eq!(dry.get(5, 5), 0.0);
        assert_eq!(dry.get(30, 5), 1.0);

        // The plateau's edge is steep, its middle and the plain are flat.
        let steep = Filter {
            slope_above: true,
            slope: 30.0,
            ..Filter::default()
        }
        .mask(&dim, rect);
        assert_eq!(steep.get(40, 50), 1.0);
        assert_eq!(steep.get(50, 50), 0.0);
        assert_eq!(steep.get(90, 90), 0.0);

        // Next to the plateau, the plain is a hollow; on its rim, a bump.
        let hollows = Filter {
            hollows: true,
            depth: 1.0,
            radius: 4,
            ..Filter::default()
        }
        .mask(&dim, rect);
        assert_eq!(hollows.get(38, 50), 1.0);
        assert_eq!(hollows.get(90, 90), 0.0);
        let bumps = Filter {
            bumps: true,
            depth: 1.0,
            radius: 4,
            ..Filter::default()
        }
        .mask(&dim, rect);
        assert_eq!(bumps.get(40, 50), 1.0);
        assert_eq!(bumps.get(50, 50), 0.0);
    }
}
