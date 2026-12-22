//! "Keep away from…": a brush filter that keeps a brush a distance from
//! what the map holds — a structure's fences or paths, any structure, water,
//! a terrain or a layer.
//!
//! The columns the brush must keep away from are its *sources*. The
//! distance from every column to the nearest source is worked out exactly
//! (the Euclidean distance transform of Felzenszwalb and Huttenlocher, two
//! passes of lower envelopes of parabolas), over the rectangle asked plus
//! the reach of the filter around it, so a brush of any size costs a few
//! passes over its own square. The blocks of each structure that match are
//! found once and kept (by the structure, which never changes once placed),
//! so that dab after dab of a stroke reads them from that cache.

use crate::coords::BlockRect;
use crate::filter::{Match, Surface};
use crate::structures::Structure;
use crate::world::Dimension;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, Weak};

/// The farthest a brush keeps away, distance and soft edge together.
pub const MAX_REACH: f32 = 128.0;

/// Something a brush keeps away from.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Near {
    /// A column of the map: its terrain, biome, water, or a layer painted
    /// on it.
    Column(Match),
    /// A block set by a structure (a village, a road, a building): an id
    /// with its namespace (`minecraft:oak_fence`) is that block; a word
    /// alone (`fence`) any block whose name holds it (every fence and
    /// fence gate).
    Block(String),
    /// Any block a structure sets over the ground (not its halls under it).
    Structures,
}

impl Near {
    /// Whether the block state `state` is one this asks for.
    pub fn takes_block(&self, state: &str) -> bool {
        if crate::objects::is_nothing(state) {
            return false;
        }
        match self {
            Near::Structures => true,
            Near::Block(pattern) => block_matches(pattern, state),
            Near::Column(_) => false,
        }
    }
}

/// Whether block state `state` (`minecraft:oak_fence[east=true,…]`) is the
/// block `pattern` names: the same id, or with a word alone, a name that
/// holds it.
pub fn block_matches(pattern: &str, state: &str) -> bool {
    let pattern = pattern.trim().to_ascii_lowercase();
    if pattern.is_empty() {
        return false;
    }
    let name = state.split('[').next().unwrap_or(state);
    if pattern.contains(':') {
        name.eq_ignore_ascii_case(&pattern)
    } else {
        let path = name.rsplit(':').next().unwrap_or(name);
        path.to_ascii_lowercase().contains(&pattern)
    }
}

/// The settings of "Keep away from…".
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct KeepAway {
    /// What to keep away from; any of them.
    pub near: Vec<Near>,
    /// Blocks within which the brush does nothing at all.
    pub distance: f32,
    /// Blocks beyond `distance` over which the brush comes back in full
    /// (0: at once).
    pub soft: f32,
}

impl Default for KeepAway {
    fn default() -> Self {
        Self { near: Vec::new(), distance: 5.0, soft: 0.0 }
    }
}

impl KeepAway {
    /// Whether it keeps the brush away from anything.
    pub fn is_active(&self) -> bool {
        !self.near.is_empty()
    }

    /// `distance` and `soft`, kept within [`MAX_REACH`].
    fn limits(&self) -> (f32, f32) {
        let d = self.distance.clamp(0.0, MAX_REACH);
        (d, self.soft.clamp(0.0, MAX_REACH - d))
    }

    /// Blocks around a column where a source changes its weight.
    pub fn reach(&self) -> i32 {
        let (d, s) = self.limits();
        (d + s).ceil() as i32 + 1
    }

    /// The weight of a column `dist` blocks from the nearest source: 0
    /// within `distance` (a column right next to a fence is 1 away, one
    /// on it 0), back to 1 over `soft` blocks beyond.
    pub fn weight(&self, dist: f32) -> f32 {
        let (d, s) = self.limits();
        if dist <= d {
            0.0
        } else if s <= 0.0 {
            1.0
        } else {
            ((dist - d) / s).clamp(0.0, 1.0)
        }
    }

    /// The weights of the columns of `rect` (row-major, 0 to 255).
    pub fn weights(&self, dim: &Dimension, rect: BlockRect) -> Vec<u8> {
        self.weights_on(dim, rect, false)
    }

    /// As [`KeepAway::weights`], water judged as on a `layered` map (see
    /// [`crate::ops::under_water`]).
    pub fn weights_on(&self, dim: &Dimension, rect: BlockRect, layered: bool) -> Vec<u8> {
        let (w, d) = (rect.width().max(0) as usize, rect.depth().max(0) as usize);
        let dist = self.distances(dim, rect, layered);
        let mut out = vec![255u8; w * d];
        for (o, &q) in out.iter_mut().zip(&dist) {
            *o = (self.weight(q) * 255.0).round() as u8;
        }
        out
    }

    /// The columns of `rect` (row-major) that are sources, water judged
    /// as on a `layered` map or not.
    pub fn sources(&self, dim: &Dimension, rect: BlockRect, layered: bool) -> Vec<bool> {
        let (w, d) = (rect.width().max(0) as usize, rect.depth().max(0) as usize);
        let mut src = vec![false; w * d];
        if w == 0 || d == 0 || !self.is_active() {
            return src;
        }
        let columns: Vec<&Match> = self.near.iter().filter_map(|n| if let Near::Column(m) = n { Some(m) } else { None }).collect();
        let blocks: Vec<&Near> = self.near.iter().filter(|n| !matches!(n, Near::Column(_))).collect();
        let over_ground = blocks.iter().any(|n| matches!(n, Near::Structures));
        let surface = (!columns.is_empty() || over_ground).then(|| {
            let layers = columns.iter().any(|m| matches!(m, Match::Layer(..) | Match::Palette(_)));
            Surface::gather(dim, rect, layers, layered)
        });
        if let Some(surface) = &surface
            && !columns.is_empty()
        {
            for z in rect.z0..rect.z1 {
                for x in rect.x0..rect.x1 {
                    if let Some(c) = surface.column(x, z)
                        && columns.iter().any(|m| crate::filter::Filter::matches(&c, m))
                    {
                        src[(z - rect.z0) as usize * w + (x - rect.x0) as usize] = true;
                    }
                }
            }
        }
        for near in blocks {
            for s in &dim.structures {
                if s.columns().intersect(&rect).is_empty() {
                    continue;
                }
                for &[x, top, z] in matched(s, near).iter() {
                    if !rect.contains(x, z) {
                        continue;
                    }
                    if matches!(near, Near::Structures) {
                        // Over the ground only: a hall under it is no fence.
                        let ground = surface.as_ref().and_then(|s| s.column(x, z)).map_or(f32::MIN, |c| c.height);
                        if (top as f32) < ground.floor() - 1.0 {
                            continue;
                        }
                    }
                    src[(z - rect.z0) as usize * w + (x - rect.x0) as usize] = true;
                }
            }
        }
        src
    }

    /// The distance, in blocks, from each column of `rect` (row-major) to
    /// the nearest source, those up to [`KeepAway::reach`] around it
    /// counted; farther than the reach reads as `f32::INFINITY`.
    pub fn distances(&self, dim: &Dimension, rect: BlockRect, layered: bool) -> Vec<f32> {
        let (w, d) = (rect.width().max(0) as usize, rect.depth().max(0) as usize);
        if !self.is_active() || w == 0 || d == 0 {
            return vec![f32::INFINITY; w * d];
        }
        let reach = self.reach();
        let wide = rect.expand(reach);
        let src = self.sources(dim, wide, layered);
        let (ww, wd) = (wide.width() as usize, wide.depth() as usize);
        let sq = distance_squared(&src, ww, wd);
        let limit = (reach as f32) * (reach as f32);
        let mut out = vec![f32::INFINITY; w * d];
        for j in 0..d {
            let row = &sq[(j + reach as usize) * ww + reach as usize..][..w];
            for (o, &q) in out[j * w..][..w].iter_mut().zip(row) {
                if q <= limit {
                    *o = q.sqrt();
                }
            }
        }
        out
    }
}

/// The blocks of `s` that `near` asks for, as `[x, top, z]` with each
/// column once (its highest such block): worked out once per structure.
fn matched(s: &Arc<Structure>, near: &Near) -> Arc<Vec<[i32; 3]>> {
    type Key = (usize, Near);
    type Found = (Weak<Structure>, Arc<Vec<[i32; 3]>>);
    static CACHE: Mutex<Option<HashMap<Key, Found>>> = Mutex::new(None);
    let key = (Arc::as_ptr(s) as usize, near.clone());
    if let Some((weak, found)) = CACHE.lock().expect("no panic while held").get_or_insert_with(HashMap::new).get(&key)
        && weak.upgrade().is_some_and(|w| Arc::ptr_eq(&w, s))
    {
        return found.clone();
    }
    let takes: Vec<bool> = s.palette.iter().map(|p| near.takes_block(p)).collect();
    let mut tops: HashMap<(i32, i32), i32> = HashMap::new();
    if takes.iter().any(|&t| t) {
        for sec in &s.sections {
            for &(i, k) in &sec.blocks {
                if takes.get(k as usize).copied().unwrap_or(false) {
                    let [x, y, z] = sec.block(i);
                    let e = tops.entry((x, z)).or_insert(y);
                    *e = (*e).max(y);
                }
            }
        }
    }
    let found: Arc<Vec<[i32; 3]>> = Arc::new(tops.into_iter().map(|((x, z), y)| [x, y, z]).collect());
    let mut cache = CACHE.lock().expect("no panic while held");
    let cache = cache.get_or_insert_with(HashMap::new);
    if cache.len() > 4096 {
        cache.retain(|_, (w, _)| w.strong_count() > 0);
        if cache.len() > 4096 {
            cache.clear();
        }
    }
    cache.insert(key, (Arc::downgrade(s), found.clone()));
    found
}

/// The squared distance from each cell of a `w` × `d` grid (row-major) to
/// the nearest cell of `src`, `f32::INFINITY` where there is none: exact,
/// in two passes of lower envelopes (Felzenszwalb and Huttenlocher).
pub fn distance_squared(src: &[bool], w: usize, d: usize) -> Vec<f32> {
    use rayon::prelude::*;
    const FAR: f32 = 1e20;
    if !src.iter().any(|&s| s) {
        return vec![f32::INFINITY; w * d];
    }
    // Down the columns first, then along the rows.
    let mut cols = vec![FAR; w * d];
    let mut f = vec![0f32; d];
    let mut out = vec![0f32; d];
    let mut v = vec![0usize; d];
    let mut zs = vec![0f32; d + 1];
    for x in 0..w {
        for z in 0..d {
            f[z] = if src[z * w + x] { 0.0 } else { FAR };
        }
        envelope(&f, &mut out, &mut v, &mut zs);
        for z in 0..d {
            cols[z * w + x] = out[z];
        }
    }
    let mut grid = vec![0f32; w * d];
    grid.par_chunks_mut(w.max(1)).zip(cols.par_chunks(w.max(1))).for_each(|(row, f)| {
        let (mut v, mut zs) = (vec![0usize; w], vec![0f32; w + 1]);
        envelope(f, row, &mut v, &mut zs);
        for q in row.iter_mut() {
            if *q >= FAR * 0.5 {
                *q = f32::INFINITY;
            }
        }
    });
    grid
}

/// One pass of the transform: `out[q] = min over p of (q − p)² + f[p]`.
fn envelope(f: &[f32], out: &mut [f32], v: &mut [usize], z: &mut [f32]) {
    let n = f.len();
    if n == 0 {
        return;
    }
    let mut k = 0usize;
    v[0] = 0;
    z[0] = f32::NEG_INFINITY;
    z[1] = f32::INFINITY;
    for q in 1..n {
        loop {
            let p = v[k];
            let s = ((f[q] + (q * q) as f32) - (f[p] + (p * p) as f32)) / (2.0 * (q as f32 - p as f32));
            if s <= z[k] && k > 0 {
                k -= 1;
                continue;
            }
            if s <= z[k] {
                // k == 0: the new parabola is lower everywhere.
                v[0] = q;
                z[0] = f32::NEG_INFINITY;
                z[1] = f32::INFINITY;
                break;
            }
            k += 1;
            v[k] = q;
            z[k] = s;
            z[k + 1] = f32::INFINITY;
            break;
        }
    }
    let mut k = 0usize;
    for (q, o) in out.iter_mut().enumerate() {
        while z[k + 1] < q as f32 {
            k += 1;
        }
        let p = v[k];
        let dq = q as f32 - p as f32;
        *o = dq * dq + f[p];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distances_are_exact() {
        let (w, d) = (37usize, 23usize);
        let mut src = vec![false; w * d];
        for k in [3usize, 100, 101, 400, 777, 850] {
            src[k] = true;
        }
        let got = distance_squared(&src, w, d);
        for z in 0..d {
            for x in 0..w {
                let mut best = f32::INFINITY;
                for (k, _) in src.iter().enumerate().filter(|s| *s.1) {
                    let (sx, sz) = ((k % w) as f32, (k / w) as f32);
                    best = best.min((x as f32 - sx).powi(2) + (z as f32 - sz).powi(2));
                }
                assert_eq!(got[z * w + x], best, "{x}, {z}");
            }
        }
        assert!(distance_squared(&[false; 12], 4, 3).iter().all(|q| q.is_infinite()));
    }

    #[test]
    fn blocks_match_by_id_or_word() {
        assert!(block_matches("fence", "minecraft:oak_fence[east=true]"));
        assert!(block_matches("FENCE", "minecraft:spruce_fence_gate"));
        assert!(block_matches("minecraft:oak_fence", "minecraft:oak_fence[north=false]"));
        assert!(!block_matches("minecraft:oak_fence", "minecraft:oak_fence_gate"));
        assert!(!block_matches("", "minecraft:stone"));
        assert!(!Near::Structures.takes_block("minecraft:air"));
    }

    #[test]
    fn weight_is_zero_within_and_soft_beyond() {
        let k = KeepAway { near: vec![Near::Structures], distance: 5.0, soft: 0.0 };
        assert_eq!(k.weight(5.0), 0.0);
        assert_eq!(k.weight(5.01), 1.0);
        let k = KeepAway { soft: 4.0, ..k };
        assert_eq!(k.weight(7.0), 0.5);
        assert_eq!(k.weight(f32::INFINITY), 1.0);
    }
}
