//! Where samples lie: the terrain, its levels of detail and its tiles.
//!
//! A terrain is a square of the world `size` blocks a side. At level of
//! detail `lod` there is a sample every `2^lod` blocks, sample `(i, j)` lying
//! at `(i·2^lod, j·2^lod)` blocks from the terrain's north-west corner. Level
//! 0 is a sample a block, what Apply lays; the levels under it, down to
//! [`MIN_LOD`], are finer than a block, which the viewer and the height maps
//! saved reach when asked for more samples than the terrain has blocks: the
//! terrain keeps its size in blocks and gains detail. The
//! samples of a coarser level are samples of the finer ones, so a preview
//! that sharpens keeps the heights it showed. Samples are grouped in tiles
//! of [`TILE`] × [`TILE`]. Tiles exist past the terrain's edges too (the
//! neighbourhood of an edge sample reaches out of it), which procedural
//! nodes simply compute and nodes over the whole terrain clamp.
//!
//! The terrain's blocks are its own: a graph is made at its own scale (its
//! size, 4,096 blocks unless given another), never the map's. Apply lays it
//! over the map stretched by [`Space::scale`] (the map's side over the
//! terrain's), heights kept: the same relief over any map, with more or
//! less detail a block. What lies in the map (map inputs, the geometry,
//! volumes) goes through [`Space::world`] and [`Space::sample_at`].

/// Samples a side of a tile.
pub const TILE: u32 = 256;

/// A level of detail: a sample every `2^lod` blocks.
pub type Lod = i8;

/// The finest level of detail, 2^5 = 32 samples a block (32K samples over
/// a terrain of 1,024 blocks); the coarsest kept is one per 2^15 blocks.
pub const MIN_LOD: Lod = -5;
pub const MAX_LOD: Lod = 15;

/// The square of the world a graph makes, and what all its nodes share.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Space {
    /// North-west corner in world blocks (where map inputs read).
    pub x0: i32,
    pub z0: i32,
    /// Side, in blocks.
    pub size: u32,
    /// The seed all randomness starts from.
    pub seed: u64,
    /// The world's sea level, in blocks.
    pub sea_level: f32,
    /// Blocks of the map a block of the terrain spans: 1 at its own scale,
    /// the map's side over the terrain's when Apply stretches it over the
    /// map. Heights are kept.
    pub scale: f64,
    /// Where the graph's heights stand in the world: the world's height of
    /// the graph's `h` is `ground.0 + h · ground.1`, as its Map Output says
    /// (see [`crate::compile::ground_range`]); (0, 1) a unit a block.
    pub ground: (f32, f32),
}

impl Space {
    /// Whether there is a sea: not for a graph without one (see
    /// [`crate::model::Terrain::sea`]).
    /// The world's height of the graph's height `h`.
    pub fn world_y(&self, h: f32) -> f32 {
        self.ground.0 + h * self.ground.1
    }

    /// The graph's height of the world's height `y`.
    pub fn graph_y(&self, y: f32) -> f32 {
        (y - self.ground.0) / self.ground.1
    }

    pub fn has_sea(&self) -> bool {
        self.sea_level > crate::model::NO_SEA
    }

    pub fn new(size: u32) -> Self {
        Self { x0: 0, z0: 0, size: size.max(1), seed: 0, sea_level: 62.0, scale: 1.0, ground: (0.0, 1.0) }
    }

    /// The block of the map at `(u, v)` blocks of the terrain from its
    /// corner.
    pub fn world(&self, u: f64, v: f64) -> (f64, f64) {
        (self.x0 as f64 + u * self.scale, self.z0 as f64 + v * self.scale)
    }

    /// Where block `(x, z)` of the map lies in the terrain, in its blocks
    /// from its corner.
    pub fn terrain(&self, x: f64, z: f64) -> (f64, f64) {
        ((x - self.x0 as f64) / self.scale, (z - self.z0 as f64) / self.scale)
    }

    /// The sample of level 0 block `(x, z)` of the map takes: the one its
    /// middle lies on (`(x − x0, z − z0)` at the terrain's own scale).
    pub fn sample_at(&self, x: i32, z: i32) -> (i32, i32) {
        let (u, v) = self.terrain(x as f64 + 0.5, z as f64 + 0.5);
        (u.floor() as i32, v.floor() as i32)
    }

    /// The samples of level 0 blocks `[x0, x1) × [z0, z1)` of the map take.
    pub fn samples_under(&self, x0: i32, z0: i32, x1: i32, z1: i32) -> Rect {
        let (a, b) = self.sample_at(x0, z0);
        let (c, d) = self.sample_at(x1 - 1, z1 - 1);
        Rect::new(a, b, (c - a + 1).max(0) as u32, (d - b + 1).max(0) as u32)
    }

    /// The terrain's side in blocks of the map.
    pub fn world_side(&self) -> f64 {
        self.size as f64 * self.scale
    }

    /// The far corner of the blocks of the map the terrain covers (`x0 +
    /// size, z0 + size` at its own scale).
    pub fn world_end(&self) -> (i32, i32) {
        let side = self.world_side().round() as i32;
        (self.x0 + side, self.z0 + side)
    }

    /// The level Apply makes the terrain at: about a sample a block of the
    /// map (0 at the terrain's own scale).
    pub fn apply_lod(&self) -> Lod {
        ((-self.scale.log2()).round() as i32).clamp(MIN_LOD as i32, MAX_LOD as i32) as Lod
    }

    /// Samples a side at `lod`: enough to reach the far edge.
    pub fn samples(&self, lod: Lod) -> u32 {
        if lod < 0 {
            return ((self.size as u64) << -lod).min(u32::MAX as u64) as u32;
        }
        let step = 1u64 << lod;
        (self.size as u64).div_ceil(step).max(1) as u32
    }

    /// Blocks between samples at `lod`.
    pub fn spacing(lod: Lod) -> f64 {
        2f64.powi(lod as i32)
    }

    /// The finest level with at most `max` samples a side, never finer
    /// than a sample a block: what Apply and the map's own views use.
    pub fn lod_for(&self, max: u32) -> Lod {
        (0..=MAX_LOD).find(|&l| self.samples(l) <= max.max(1)).unwrap_or(MAX_LOD)
    }

    /// The finest level with at most `max` samples a side, finer than a
    /// block where `max` is more than the terrain has blocks (down to
    /// [`MIN_LOD`]): what the viewer and the height maps saved use.
    pub fn lod_for_fine(&self, max: u32) -> Lod {
        (MIN_LOD..=MAX_LOD).find(|&l| self.samples(l) <= max.max(1)).unwrap_or(MAX_LOD)
    }

    /// Tiles a side at `lod`.
    pub fn tiles(&self, lod: Lod) -> u32 {
        self.samples(lod).div_ceil(TILE)
    }

    /// The whole terrain at `lod`, as a rectangle of samples.
    pub fn whole(&self, lod: Lod) -> Rect {
        let n = self.samples(lod);
        Rect::new(0, 0, n, n)
    }
}

/// A rectangle of samples at some level of detail: `[x, x + w) × [z, z + h)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Rect {
    pub x: i32,
    pub z: i32,
    pub w: u32,
    pub h: u32,
}

impl Rect {
    pub const fn new(x: i32, z: i32, w: u32, h: u32) -> Self {
        Self { x, z, w, h }
    }

    /// The samples of tile `(tx, tz)`.
    pub const fn tile(tx: i32, tz: i32) -> Self {
        Self::new(tx * TILE as i32, tz * TILE as i32, TILE, TILE)
    }

    pub fn area(&self) -> usize {
        self.w as usize * self.h as usize
    }

    pub fn x1(&self) -> i32 {
        self.x + self.w as i32
    }

    pub fn z1(&self) -> i32 {
        self.z + self.h as i32
    }

    pub fn is_empty(&self) -> bool {
        self.w == 0 || self.h == 0
    }

    /// Grown by `m` samples on every side.
    pub fn expand(&self, m: u32) -> Self {
        Self::new(self.x - m as i32, self.z - m as i32, self.w + 2 * m, self.h + 2 * m)
    }

    pub fn contains(&self, x: i32, z: i32) -> bool {
        x >= self.x && x < self.x1() && z >= self.z && z < self.z1()
    }

    pub fn intersect(&self, o: &Rect) -> Rect {
        let (x, z) = (self.x.max(o.x), self.z.max(o.z));
        let (x1, z1) = (self.x1().min(o.x1()), self.z1().min(o.z1()));
        Rect::new(x, z, (x1 - x).max(0) as u32, (z1 - z).max(0) as u32)
    }

    /// The tiles holding these samples, row by row.
    pub fn tiles(&self) -> Vec<(i32, i32)> {
        if self.is_empty() {
            return Vec::new();
        }
        let t = TILE as i32;
        let (tx0, tz0) = (self.x.div_euclid(t), self.z.div_euclid(t));
        let (tx1, tz1) = ((self.x1() - 1).div_euclid(t), (self.z1() - 1).div_euclid(t));
        let mut out = Vec::with_capacity(((tx1 - tx0 + 1) * (tz1 - tz0 + 1)) as usize);
        for tz in tz0..=tz1 {
            for tx in tx0..=tx1 {
                out.push((tx, tz));
            }
        }
        out
    }

    /// The samples at level `to` that cover these samples at level `from`,
    /// with what interpolating between them needs: one more sample past the
    /// last when `to` is coarser, so that every position lies between two
    /// samples.
    pub fn at_lod(&self, from: Lod, to: Lod) -> Rect {
        if from == to {
            return *self;
        }
        if to < from {
            // Finer: each sample becomes 2^(from - to) of them.
            let k = (from - to) as u32;
            return Rect::new(self.x << k, self.z << k, self.w << k, self.h << k);
        }
        let k = (to - from) as u32;
        let d = 1i64 << k;
        let lo = |v: i32| (v as i64).div_euclid(d) as i32;
        let hi = |v: i32| (v as i64 + d - 1).div_euclid(d) as i32;
        let (x0, z0) = (lo(self.x), lo(self.z));
        let (x1, z1) = (hi(self.x1() - 1) + 1, hi(self.z1() - 1) + 1);
        Rect::new(x0, z0, (x1 - x0) as u32, (z1 - z0) as u32)
    }
}

/// A tile of samples of one level of detail.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TileKey {
    pub lod: Lod,
    pub x: i32,
    pub z: i32,
}

impl TileKey {
    pub const fn new(lod: Lod, x: i32, z: i32) -> Self {
        Self { lod, x, z }
    }

    pub const fn rect(&self) -> Rect {
        Rect::tile(self.x, self.z)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn samples_and_levels() {
        let s = Space::new(16384);
        assert_eq!(s.samples(0), 16384);
        assert_eq!(s.samples(6), 256);
        assert_eq!(s.tiles(0), 64);
        assert_eq!(s.lod_for(4096), 2);
        assert_eq!(s.lod_for(32768), 0, "never finer than a block");
        assert_eq!(Space::new(1024).lod_for_fine(16384), -4);
        assert_eq!(Space::new(1024).samples(-4), 16384);
        assert_eq!(Space::spacing(-3), 0.125);
        assert_eq!(Space::new(1024).lod_for_fine(1 << 20), MIN_LOD);
        assert_eq!(Rect::new(1, 2, 3, 4).at_lod(-1, -3), Rect::new(4, 8, 12, 16));
        let odd = Space::new(1000);
        assert_eq!(odd.samples(3), 125);
        assert_eq!(odd.tiles(0), 4);
    }

    #[test]
    fn rects_across_levels() {
        let r = Rect::new(10, -3, 7, 5);
        assert_eq!(r.at_lod(2, 0), Rect::new(40, -12, 28, 20));
        // Samples 10..17 at level 0 lie between samples 2 and 4 at level 2.
        assert_eq!(Rect::new(10, 0, 7, 1).at_lod(0, 2), Rect::new(2, 0, 3, 1));
        assert_eq!(Rect::new(-5, 0, 2, 1).at_lod(0, 1), Rect::new(-3, 0, 2, 1));
        assert_eq!(Rect::new(-1, -1, 258, 2).tiles(), vec![(-1, -1), (0, -1), (1, -1), (-1, 0), (0, 0), (1, 0)]);
    }
}
