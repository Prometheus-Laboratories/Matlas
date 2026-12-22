//! The undergrowth of a forest: tall grass, ferns, flowers and bushes on
//! the ground under and around its trees, as ground covers and a
//! sub-canopy layer, so that a Forest node's woods are not bare.
//!
//! Each column near a trunk may grow some: the more so the nearer the
//! trees stand (a dense wood has a full floor, a lone tree a ring under
//! its crown), and the wetter the climate where the trunks carry one. The
//! columns grow it in patches a few blocks wide, each patch one of the
//! floor's plants, picked by their shares and by how wet they like it.
//! Nothing grows under water, under the sea or on ground steeper than the
//! forest's slope. It depends on the trunks, the seed and the ground
//! alone: the same forest over the same ground lays the same floor.

use crate::coords::{BlockRect, TILE_SIZE, TilePos, local_index};
use crate::history::Edit;
use crate::tile::NO_FLUID;
use std::collections::HashMap;

/// A tree the floor grows around.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Trunk {
    pub x: f32,
    pub z: f32,
    /// How far from the trunk its floor reaches, in blocks.
    pub reach: f32,
    /// The climate where it stands, when the forest was given one: the
    /// humidity from 0 to 1, the temperature in °C.
    pub humidity: Option<f32>,
    pub temperature: Option<f32>,
}

/// One plant of the floor: a ground cover, its share, and the humidity
/// it likes best (from 0 to 1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Plant {
    pub cover: u16,
    pub share: f32,
    pub wet: f32,
}

/// What a forest's floor grows.
#[derive(Debug, Clone, PartialEq)]
pub struct Floor {
    /// How much of the floor of a dense wood grows plants, from 0 to 1.
    pub density: f32,
    pub plants: Vec<Plant>,
    /// The share of the floor bushes stand on, and their sub-canopy layer.
    pub bushes: f32,
    pub bush_layer: Option<u16>,
    /// The steepest ground plants grow on, as a rise per block.
    pub max_slope: f32,
    pub sea_level: i32,
    pub seed: u64,
}

/// A well-mixed hash of a column and a seed.
fn hash2(x: u32, z: u32, seed: u32) -> u32 {
    let mut h = x.wrapping_mul(0x8da6_b343) ^ z.wrapping_mul(0xd816_3841) ^ seed;
    h ^= h >> 16;
    h = h.wrapping_mul(0x7feb_352d);
    h ^= h >> 15;
    h = h.wrapping_mul(0x846c_a68b);
    h ^ (h >> 16)
}

/// The blocks across a patch of one plant.
const PATCH: i32 = 6;

/// A number from 0 to 1 drawn from a column (or a cell) and a salt.
fn draw(x: i32, z: i32, salt: u32, seed: u64) -> f32 {
    let s = (seed as u32) ^ (seed >> 32) as u32;
    hash2(hash2(x as u32, z as u32, s), salt, s) as f32 / u32::MAX as f32
}

/// Smooth noise from 0 to 1 over cells of `cell` blocks.
fn smooth(x: i32, z: i32, cell: i32, salt: u32, seed: u64) -> f32 {
    let (cx, cz) = (x.div_euclid(cell), z.div_euclid(cell));
    let (fx, fz) = ((x.rem_euclid(cell) as f32 + 0.5) / cell as f32, (z.rem_euclid(cell) as f32 + 0.5) / cell as f32);
    let s = |t: f32| t * t * (3.0 - 2.0 * t);
    let (sx, sz) = (s(fx), s(fz));
    let v = |i: i32, j: i32| draw(cx + i, cz + j, salt, seed);
    let top = v(0, 0) + (v(1, 0) - v(0, 0)) * sx;
    let bottom = v(0, 1) + (v(1, 1) - v(0, 1)) * sx;
    top + (bottom - top) * sz
}

impl Floor {
    /// The plant a patch grows, in a climate of humidity `wet`.
    fn pick(&self, x: i32, z: i32, wet: Option<f32>) -> Option<u16> {
        let weight = |p: &Plant| p.share.max(0.0) * wet.map_or(1.0, |w| (-((w - p.wet) / 0.3).powi(2)).exp());
        let total: f32 = self.plants.iter().map(weight).sum();
        if total <= 0.0 {
            return None;
        }
        // Patches of irregular outlines: the cell taken from a column
        // nudged by noise.
        let jx = ((smooth(x, z, PATCH, 21, self.seed) - 0.5) * PATCH as f32 * 1.6) as i32;
        let jz = ((smooth(x, z, PATCH, 22, self.seed) - 0.5) * PATCH as f32 * 1.6) as i32;
        let mut left = draw((x + jx).div_euclid(PATCH), (z + jz).div_euclid(PATCH), 23, self.seed) * total;
        self.plants.iter().find(|p| {
            left -= weight(p);
            left < 0.0
        }).map(|p| p.cover)
    }
}

/// How much floor column (`x`, `z`) has from `trunks` (from 0 to 1), and
/// the climate of the trunk that gives it most.
fn shade(x: i32, z: i32, trunks: &[&Trunk]) -> (f32, Option<f32>, Option<f32>) {
    let (cx, cz) = (x as f32 + 0.5, z as f32 + 0.5);
    let mut sum = 0.0f32;
    let mut best = (0.0f32, None, None);
    for t in trunks {
        let d = ((t.x - cx).powi(2) + (t.z - cz).powi(2)).sqrt();
        let v = (1.0 - d / t.reach.max(1.0)).max(0.0);
        if v > 0.0 {
            sum += v;
            if v > best.0 {
                best = (v, t.humidity, t.temperature);
            }
        }
    }
    // Two trees' floors meeting make a full one.
    (sum.min(1.0), best.1, best.2)
}

/// Lay `floor` around `trunks` over the tiles of `edit` that `inside`
/// keeps (columns it says no to stay as they are). The covers of
/// `ours` and the sub-canopy layers of `our_bushes` (the floor of an
/// earlier Apply) are taken off the columns first. Gives the columns
/// that grew something.
pub fn lay(edit: &mut Edit, trunks: &[Trunk], floor: &Floor, inside: &(dyn Fn(i32, i32) -> bool + Sync), ours: &[u16], our_bushes: &[u16]) -> usize {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let t = TILE_SIZE;
    // The trunks reaching each tile.
    let mut near: HashMap<TilePos, Vec<&Trunk>> = HashMap::new();
    for tr in trunks {
        let r = tr.reach.ceil() as i32 + 1;
        for tz in (tr.z as i32 - r).div_euclid(t)..=(tr.z as i32 + r).div_euclid(t) {
            for tx in (tr.x as i32 - r).div_euclid(t)..=(tr.x as i32 + r).div_euclid(t) {
                near.entry(TilePos::new(tx, tz)).or_default().push(tr);
            }
        }
    }
    let mut tiles: Vec<TilePos> = edit.dim().ground().positions().collect();
    tiles.sort_unstable_by_key(|p| (p.z, p.x));
    let grown = AtomicUsize::new(0);
    let everywhere = BlockRect::new(i32::MIN, i32::MIN, i32::MAX, i32::MAX);
    let sea = floor.sea_level as f32;
    edit.par_tiles(tiles, everywhere, false, |pos, _, tile| {
        let empty = Vec::new();
        let trees = near.get(&pos).unwrap_or(&empty);
        let had = tile.cover.dense().iter().any(|v| ours.contains(v)) || tile.understory.dense().iter().any(|v| our_bushes.contains(v));
        if trees.is_empty() && !had {
            return;
        }
        let (x0, z0) = (pos.x * t, pos.z * t);
        let top = |i: i32, j: i32| tile.top.get(local_index(i.clamp(0, t - 1), j.clamp(0, t - 1)));
        let mut cover = Vec::with_capacity((t * t) as usize);
        let mut under = Vec::with_capacity((t * t) as usize);
        let mut n = 0;
        for j in 0..t {
            for i in 0..t {
                let (x, z) = (x0 + i, z0 + j);
                let k = local_index(i, j);
                let (mut c, mut u) = (tile.cover.get(k), tile.understory.get(k));
                if !inside(x, z) {
                    cover.push(c);
                    under.push(u);
                    continue;
                }
                if ours.contains(&c) {
                    c = 0;
                }
                if our_bushes.contains(&u) {
                    u = 0;
                }
                let (amount, wet, warm) = shade(x, z, trees);
                let h = top(i, j);
                let fluid = tile.fluid.get(k);
                let dry = h >= sea && (fluid == NO_FLUID || (fluid as f32) <= h.floor());
                let rise = ((top(i + 1, j) - top(i - 1, j)).powi(2) + (top(i, j + 1) - top(i, j - 1)).powi(2)).sqrt() / 2.0;
                if amount > 0.0 && dry && rise <= floor.max_slope {
                    // Wetter climates grow fuller floors; frozen ones little.
                    let climate = wet.map_or(1.0, |w| 0.45 + 0.75 * w.clamp(0.0, 1.0)) * warm.map_or(1.0, |t| ((t + 8.0) / 10.0).clamp(0.15, 1.0));
                    let want = (floor.density * amount * climate).clamp(0.0, 1.0);
                    if c == 0 && smooth(x, z, 4, 11, floor.seed) * 0.7 + draw(x, z, 12, floor.seed) * 0.3 < want
                        && let Some(p) = floor.pick(x, z, wet)
                    {
                        c = p;
                        n += 1;
                    }
                    if u == 0
                        && let Some(b) = floor.bush_layer
                        && draw(x, z, 13, floor.seed) < floor.bushes * want * 0.25
                    {
                        u = b;
                        n += 1;
                    }
                }
                cover.push(c);
                under.push(u);
            }
        }
        for j in 0..t {
            for i in 0..t {
                let k = local_index(i, j);
                let at = (j * t + i) as usize;
                tile.cover.set(k, cover[at]);
                tile.understory.set(k, under[at]);
            }
        }
        tile.compact();
        grown.fetch_add(n, Ordering::Relaxed);
    });
    grown.load(Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::History;
    use crate::tile::Tile;
    use crate::world::{World, WorldMeta};

    /// Four tiles at height 64: one under a lake, one a steep ramp.
    fn world() -> World {
        let mut w = World::new(WorldMeta::default());
        for (x, z) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            let mut tile = Tile::ground(64.0, 1, NO_FLUID);
            if (x, z) == (1, 0) {
                tile.fluid = crate::plane::Plane::Uniform(66);
            }
            if (x, z) == (0, 1) {
                for j in 0..TILE_SIZE {
                    for i in 0..TILE_SIZE {
                        tile.top.set(local_index(i, j), 64.0 + 2.0 * i as f32);
                    }
                }
            }
            w.dims[0].ground_mut().insert(TilePos::new(x, z), tile);
        }
        w
    }

    fn trunks() -> Vec<Trunk> {
        let t = TILE_SIZE as f32;
        (0..64).map(|k| Trunk { x: (k % 8) as f32 * t / 4.0 + 3.0, z: (k / 8) as f32 * t / 4.0 + 3.0, reach: 9.0, humidity: Some(0.6), temperature: Some(15.0) }).collect()
    }

    fn floor() -> Floor {
        Floor { density: 0.8, plants: vec![Plant { cover: 3, share: 1.0, wet: 0.5 }, Plant { cover: 4, share: 0.6, wet: 0.8 }], bushes: 0.5, bush_layer: Some(7), max_slope: 38f32.to_radians().tan(), sea_level: 62, seed: 9 }
    }

    fn laid() -> (World, usize) {
        let mut w = world();
        let mut h = History::default();
        h.begin("floor", 0);
        let n = lay(&mut h.edit(&mut w, 0), &trunks(), &floor(), &|_, _| true, &[3, 4], &[7]);
        (w, n)
    }

    fn planes(w: &World) -> Vec<(TilePos, Vec<u16>, Vec<u16>)> {
        let g = w.dims[0].ground();
        let mut out: Vec<_> = g.positions().map(|p| {
            let t = g.view(p).unwrap();
            (p, t.cover.dense().to_vec(), t.understory.dense().to_vec())
        }).collect();
        out.sort_by_key(|(p, ..)| (p.z, p.x));
        out
    }

    /// The same trunks over the same ground lay the same floor, again the
    /// same when laid over it.
    #[test]
    fn the_floor_is_the_same_each_time() {
        let (a, n) = laid();
        let (b, m) = laid();
        assert!(n > 1000, "{n} columns");
        assert_eq!(n, m);
        assert_eq!(planes(&a), planes(&b));
        let mut c = a.clone();
        let mut h = History::default();
        h.begin("floor", 0);
        lay(&mut h.edit(&mut c, 0), &trunks(), &floor(), &|_, _| true, &[3, 4], &[7]);
        assert_eq!(planes(&a), planes(&c));
        // Both plants and bushes grow.
        let all: Vec<u16> = planes(&a).into_iter().flat_map(|(_, c, u)| c.into_iter().chain(u)).collect();
        for v in [3, 4, 7] {
            assert!(all.contains(&v), "{v} grows");
        }
    }

    /// Nothing grows under the lake nor on the steep ramp.
    #[test]
    fn no_floor_in_water_or_on_steep_ground() {
        let (w, _) = laid();
        for (p, cover, under) in planes(&w) {
            let bare = cover.iter().chain(&under).all(|&v| v == 0);
            if p == TilePos::new(1, 0) || p == TilePos::new(0, 1) {
                assert!(bare, "{p:?} grew a floor");
            } else {
                assert!(!bare, "{p:?} grew none");
            }
        }
    }

    /// A floor laid again with no trunks takes off the one laid before,
    /// and leaves other covers.
    #[test]
    fn a_floor_laid_again_replaces_the_one_before() {
        let (mut w, _) = laid();
        w.dims[0].ground_mut().tile_mut(TilePos::new(1, 1)).unwrap().cover.set(local_index(5, 5), 1);
        let mut h = History::default();
        h.begin("floor", 0);
        let floor = Floor { density: 0.8, ..floor() };
        lay(&mut h.edit(&mut w, 0), &[], &floor, &|_, _| true, &[3, 4], &[7]);
        let kept: Vec<u16> = planes(&w).into_iter().flat_map(|(_, c, u)| c.into_iter().chain(u)).filter(|&v| v != 0).collect();
        assert!(kept.iter().all(|&v| v == 1) && !kept.is_empty(), "{kept:?}");
    }
}
