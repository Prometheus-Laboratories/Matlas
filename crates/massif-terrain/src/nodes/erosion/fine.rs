//! Fine erosion: what gives an already eroded relief its last look, at
//! the simulation's full resolution. Clean-room from the published models
//! of landscape evolution, written for speed (every pass is a parallel
//! pass over the grid or one walk along the samples sorted by height):
//!
//! - **Micro erosion** (`erosion.micro`): rills and gullies on every slope.
//!   The water's way is the steepest way down, chosen afresh at each step
//!   among the nearly steepest (so that rills wander and branch rather than
//!   follow the grid), and each bed is cut by stream power solved
//!   implicitly from the lowest sample up (as Braun and Willett 2013), its
//!   draining area capped at a few times the gully scale so that the large
//!   valleys the relief already has are left alone. What is cut runs down
//!   and settles where the slope eases: debris at the feet of slopes.
//! - **Rock slide** (`erosion.rockslide`): faces steeper than the cliff
//!   angle shed rock, more in their hollows (chutes) than on their ribs;
//!   the rock runs down the steepest way while the ground is steeper than
//!   the angle of repose, and the loose layer then slides (moving loose
//!   rock only, never the bedrock) until it stands at that angle: talus
//!   aprons and cones under bare, sharp faces.
//! - **Glacial valleys** (`ice.valleys`): every valley draining enough land
//!   is scoured into a trough, its floor lowered by a depth growing with
//!   the valley and its walls a U profile around its axis; the lowest of
//!   the troughs around each sample wins (jump flooding), so that spurs are
//!   truncated, side valleys left hanging over the main ones and floors
//!   made even, as glaciers leave them.

use super::common::{DIST, NB, NONE, coarser, down_avg, ease, neighbour, rand01, up_add, wnoise};
use super::flow;
use super::stream::{refs, soft_mask};
use super::{Strata, thermal_pass};
use crate::kernel::{Ctx, GlobalFn, Grid};
use crate::params::Params;
use crate::space::Rect;
use rayon::prelude::*;

/// The samples sorted by `h`, lowest first (ties by index, so that the
/// order is the same on every machine).
fn by_height(h: &[f32]) -> Vec<u32> {
    let mut keys: Vec<u64> = h.par_iter().enumerate().map(|(k, &v)| ((flow::ord(v) as u64) << 32) | k as u64).collect();
    keys.par_sort_unstable();
    keys.into_par_iter().map(|v| v as u32).collect()
}

/// Whether sample `k` lies on the terrain's edge.
#[inline]
fn on_edge(k: usize, n: usize) -> bool {
    let (x, z) = (k % n, k / n);
    x == 0 || z == 0 || x == n - 1 || z == n - 1
}

/// What [`flow::jitter`] varies sample `k` by: its index, or (`at` the
/// grid's corner on the terrain, from version 3 of Micro erosion and Rock
/// slide on) its place on the terrain, so that the windows and the whole
/// run over a place vary it alike.
#[inline]
fn key(k: usize, n: usize, at: Option<(i32, i32)>) -> usize {
    match at {
        None => k,
        Some((ox, oz)) => ((((oz + (k / n) as i32) as u32) << 16) ^ (ox + (k % n) as i32) as u32) as usize,
    }
}

/// Each sample's steepest way down, its slope varied by `seed` (the water
/// does not always take the very steepest): [`NONE`] on the edge (the
/// water leaves) and at the bottom of a hollow (it stops).
fn downhill(h: &[f32], n: usize, seed: u32, at: Option<(i32, i32)>) -> Vec<u32> {
    (0..n * n)
        .into_par_iter()
        .map(|k| {
            if on_edge(k, n) {
                return NONE;
            }
            let (x, z) = (k % n, k / n);
            let (mut best, mut s) = (NONE, 0.0f32);
            for (d, dist) in DIST.iter().enumerate() {
                let j = (z as i32 + NB[d].1) as usize * n + (x as i32 + NB[d].0) as usize;
                let t = (h[k] - h[j]) / dist * flow::jitter(key(k, n, at), d, seed);
                if t > s {
                    (s, best) = (t, j as u32);
                }
            }
            best
        })
        .collect()
}

/// Each sample's way down `h` steered by `guide` (a surface over it whose
/// hollows gather the water): of the neighbours lower in `h`, the one
/// steepest down `guide`, its slope varied by `seed`; the steepest down
/// `h` when `guide` rises everywhere below.
fn guided(h: &[f32], guide: &[f32], n: usize, seed: u32, at: Option<(i32, i32)>) -> Vec<u32> {
    (0..n * n)
        .into_par_iter()
        .map(|k| {
            if on_edge(k, n) {
                return NONE;
            }
            let (x, z) = (k % n, k / n);
            let (mut best, mut s) = (NONE, f32::MIN);
            let (mut low, mut ls) = (NONE, 0.0f32);
            for (d, dist) in DIST.iter().enumerate() {
                let j = (z as i32 + NB[d].1) as usize * n + (x as i32 + NB[d].0) as usize;
                let dh = (h[k] - h[j]) / dist;
                if dh <= 0.0 {
                    continue;
                }
                if dh > ls {
                    (ls, low) = (dh, j as u32);
                }
                let t = (guide[k] - guide[j]) / dist * flow::jitter(key(k, n, at), d, seed);
                if t > 0.0 && t > s {
                    (s, best) = (t, j as u32);
                }
            }
            if best == NONE { low } else { best }
        })
        .collect()
}

/// Smooth noise of three octaves, about −1 to 1, waves `size` samples
/// wide.
fn fbm(x: f32, z: f32, size: f32, seed: u32) -> f32 {
    let (mut v, mut a, mut f) = (0.0, 0.6, 1.0 / size);
    for o in 0..3 {
        v += a * wnoise(x * f + 17.3 * o as f32, z * f - 9.1 * o as f32, seed.wrapping_add(o));
        a *= 0.5;
        f *= 2.0;
    }
    v
}

/// `v` averaged over squares `2r + 1` samples a side: rows, then columns
/// as running sums down the grid, a whole row at a time.
fn box_blur(v: &[f32], n: usize, r: usize) -> Vec<f32> {
    let w = (2 * r + 1) as f32;
    let mut rows = vec![0.0f32; n * n];
    rows.par_chunks_mut(n).enumerate().for_each(|(z, row)| {
        let src = &v[z * n..(z + 1) * n];
        let mut acc: f32 = (0..=r).map(|i| src[i.min(n - 1)]).sum::<f32>() + r as f32 * src[0];
        for (x, o) in row.iter_mut().enumerate() {
            *o = acc / w;
            acc += src[(x + r + 1).min(n - 1)] - src[x.saturating_sub(r)];
        }
    });
    let mut out = vec![0.0f32; n * n];
    let row = |z: usize| &rows[z.min(n - 1) * n..(z.min(n - 1) + 1) * n];
    // Summed in the order the columns were, one by one, so the result
    // stays the same to the last bit.
    let mut acc = vec![0.0f32; n];
    for k in 0..=r {
        acc.iter_mut().zip(row(k)).for_each(|(a, &b)| *a += b);
    }
    acc.iter_mut().zip(row(0)).for_each(|(a, &b)| *a += r as f32 * b);
    for z in 0..n {
        out[z * n..(z + 1) * n].iter_mut().zip(&acc).for_each(|(o, &a)| *o = a / w);
        let (add, sub) = (row(z + r + 1), row(z.saturating_sub(r)));
        acc.iter_mut().zip(add.iter().zip(sub)).for_each(|(a, (&p, &m))| *a += p - m);
    }
    out
}

/// How far `r` lies from `k`, in samples.
#[inline]
fn dist(k: usize, r: usize, n: usize) -> f32 {
    if k % n != r % n && k / n != r / n { DIST[0] } else { 1.0 }
}

/// The samples draining through each (in samples), sources first along
/// `order` (lowest first).
fn areas(rcv: &[u32], order: &[u32], weight: Option<&[f32]>) -> Vec<f32> {
    let mut a: Vec<f32> = match weight {
        Some(w) => w.to_vec(),
        None => vec![1.0; rcv.len()],
    };
    for &k in order.iter().rev() {
        let r = rcv[k as usize];
        if r != NONE {
            a[r as usize] += a[k as usize];
        }
    }
    a
}

/// A mask input's plane, if wired.
fn plane<'a>(inputs: &[Option<&'a Grid>], i: usize) -> Option<&'a [f32]> {
    inputs.get(i).copied().flatten().map(|g| g.plane(0))
}

/// Micro erosion: rills and gullies cut into every slope, their debris at
/// the slopes' feet. Outputs height, flow, wear, deposition.
pub(super) fn micro_cpu(ctx: &Ctx, inputs: &[Option<&Grid>], cancel: &(dyn Fn() -> bool + Sync)) -> Option<Vec<Vec<f32>>> {
    let src = inputs[0].expect("micro erosion has its input");
    let n = src.rect.w as usize;
    let cells = n * n;
    let sp = ctx.spacing() as f32;
    let (hard, mask) = (plane(inputs, 1), plane(inputs, 2));
    let strength = ctx.params.f("strength").max(0.0);
    // Under two samples a gully cannot be drawn: it is as fine as the grid.
    let scale = ctx.params.f("scale").max(2.0 * sp);
    let debris = ctx.params.f("debris").clamp(0.0, 1.0);
    let steps = ctx.params.int("steps").max(1) as usize;
    let talus = ctx.params.f("talus").clamp(10.0, 85.0).to_radians().tan();
    let seed = ctx.seed;
    // Micro erosion 2 spreads each step's debris rather than leaving it
    // in beads down the gullies' beds.
    let spread_debris = ctx.params.spec().version >= 2;
    // Micro erosion 3 draws its noise and varies its ways down by the
    // samples' places on the terrain rather than in the grid.
    let at = (ctx.params.spec().version >= 3).then_some((ctx.rect.x, ctx.rect.z));
    let (ox, oz) = at.unwrap_or((0, 0));
    // Gullies begin where a few samples' worth of slope drains together,
    // and stop growing at sixteen times that: larger valleys are the
    // relief's own.
    let (start, most) = (scale, 16.0 * scale);
    let k_eff = 0.6 * strength / steps as f32;
    let soft: Vec<f32> = (0..cells).into_par_iter().map(|k| (1.0 - 0.9 * hard.map_or(0.0, |m| m[k].clamp(0.0, 1.0))) * mask.map_or(1.0, |m| m[k].clamp(0.0, 1.0))).collect();
    let drop = [talus * sp, talus * sp * DIST[0]];
    let mut h = src.plane(0).to_vec();
    let wave = 2.0 * scale / sp;
    let half_width = (0.25 * scale / sp).round() as usize;
    let bumps: Vec<f32> = (0..cells).into_par_iter().map(|k| 0.3 * scale * fbm((ox + (k % n) as i32) as f32, (oz + (k / n) as i32) as f32, wave, seed ^ 0x51ed)).collect();
    let (mut worn, mut laid) = (vec![0.0f32; cells], vec![0.0f32; cells]);
    let (mut next, mut shed, mut total) = (vec![0.0; cells], vec![0.0; cells], vec![0.0; cells]);
    let (mut qin, mut lowest, mut inflow) = (vec![0.0f32; cells], vec![0.0f32; cells], vec![0.0f32; cells]);
    let mut area = Vec::new();
    let mut order = Vec::new();
    for step in 0..steps {
        if cancel() {
            return None;
        }
        // The water follows the relief, gathered by a noise of hollows as
        // far apart as the gullies: rills join at the scale asked for,
        // then their own beds lead them.
        let guide: Vec<f32> = h.par_iter().enumerate().map(|(k, &v)| v + bumps[k]).collect();
        let rcv = guided(&h, &guide, n, seed ^ (step as u32 + 1).wrapping_mul(0x9e37_79b9), at);
        // The order by height, found again every third step: heights move
        // little in between, and a sample met before its receiver only
        // reads the receiver's height a step old.
        if step % 3 == 0 {
            order = by_height(&h);
        }
        area = areas(&rcv, &order, None);
        // Incision, lowest first: each bed lowered towards its receiver's
        // new height.
        let before = h.clone();
        for &k in &order {
            let k = k as usize;
            let r = rcv[k];
            if r == NONE {
                continue;
            }
            let side = (area[k] * sp * sp).sqrt().min(most);
            let f = k_eff * soft[k] * (side - start).max(0.0) / (dist(k, r as usize, n) * sp);
            let hr = h[r as usize];
            if f > 0.0 && h[k] > hr {
                h[k] = (h[k] + f * hr) / (1.0 + f);
            }
        }
        // Each bed cut as a V as wide as a quarter of the gullies' scale
        // either side: a gully one sample wide would only be filled again
        // by its walls sliding.
        if half_width > 0 {
            let cut: Vec<f32> = before.par_iter().zip(&h).map(|(b, a)| (b - a).max(0.0)).collect();
            let wide = box_blur(&box_blur(&cut, n, half_width), n, half_width);
            let gain = 0.8 * (2 * half_width + 1) as f32;
            h.par_iter_mut().zip(&before).zip(cut.par_iter().zip(&wide)).for_each(|((h, b), (c, w))| *h = b - c.max(gain * w));
        }
        // What was cut runs down and settles where the water slows (all of
        // it in a hollow), never above where it came from.
        qin.iter_mut().for_each(|v| *v = 0.0);
        lowest.iter_mut().for_each(|v| *v = f32::MAX);
        inflow.iter_mut().for_each(|v| *v = 0.0);
        let laid_before = spread_debris.then(|| laid.clone());
        for &k in order.iter().rev() {
            let k = k as usize;
            let e = (before[k] - h[k]).max(0.0);
            worn[k] += e;
            let q = qin[k] + e;
            let r = rcv[k];
            let slope = if r == NONE { 0.0 } else { ((h[k] - h[r as usize]) / (dist(k, r as usize, n) * sp)).max(0.0) };
            if r != NONE {
                inflow[r as usize] = inflow[r as usize].max(slope);
            }
            if q <= 0.0 {
                continue;
            }
            // Settles as the slope falls under the slope it came down:
            // nothing on an even slope, all of it where the slope falls
            // to a quarter.
            let frac = if r == NONE {
                if on_edge(k, n) { 0.0 } else { 1.0 }
            } else if inflow[k] > 0.0 {
                debris * ease(2.0 * (1.0 - slope / inflow[k]) - 0.5)
            } else {
                0.0
            };
            let top = if lowest[k] == f32::MAX { before[k] } else { lowest[k].max(before[k]) };
            let dep = (q * frac).min((top - h[k]).max(0.0));
            h[k] += dep;
            laid[k] += dep;
            if r != NONE {
                let r = r as usize;
                qin[r] += q - dep;
                lowest[r] = lowest[r].min(h[k]);
            }
        }
        // What settled this step spread over the samples around: laid
        // sample by sample down a gully's bed, it stood in beads.
        // (Micro erosion 2 on.)
        if let Some(laid_before) = &laid_before {
            let dep: Vec<f32> = laid.par_iter().zip(laid_before).map(|(a, b)| a - b).collect();
            let spread = box_blur(&box_blur(&dep, n, 1), n, 1);
            h.par_iter_mut().zip(dep.par_iter().zip(&spread)).for_each(|(h, (d, s))| *h += s - d);
            laid.par_iter_mut().zip(laid_before.par_iter().zip(&spread)).for_each(|(l, (b, s))| *l = b + s);
        }
        // The gullies' walls fall back to the talus angle.
        thermal_pass(&h, &mut next, &mut shed, &mut total, n, drop, 0.5, hard, &Strata::default());
        std::mem::swap(&mut h, &mut next);
    }
    let (wr, dr) = refs(&worn, &laid);
    let (wr, dr) = (wr.min(0.25 * scale), dr.min(0.25 * scale));
    let flow = area.par_iter().map(|&a| flow::flow_mask(a, n, 1.5)).collect();
    let wear = worn.par_iter().map(|&d| soft_mask(d, wr)).collect();
    let dep = laid.par_iter().map(|&d| soft_mask(d, dr)).collect();
    Some(vec![h, flow, wear, dep])
}

/// One slide of the loose layer: each sample sheds half its largest
/// excess over the angle of repose (no more than the loose rock it has)
/// to the neighbours below, in proportion to their excess; each then
/// gathers what its neighbours shed to it. The bedrock never moves.
fn slide(h: &[f32], loose: &mut [f32], next: &mut [f32], shed: &mut [f32], total: &mut [f32], n: usize, drop: [f32; 2]) {
    let excess = |h: &[f32], k: usize, j: usize, d: usize| h[k] - h[j] - drop[(DIST[d] > 1.0) as usize];
    {
        let lo: &[f32] = loose;
        shed.par_chunks_mut(n).zip(total.par_chunks_mut(n)).enumerate().for_each(|(z, (srow, trow))| {
            for x in 0..n {
                let k = z * n + x;
                let (mut sum, mut most) = (0.0f32, 0.0f32);
                if lo[k] > 0.0 {
                    for d in 0..8 {
                        if let Some(j) = neighbour(x, z, n, d) {
                            let e = excess(h, k, j, d);
                            if e > 0.0 {
                                sum += e;
                                most = most.max(e);
                            }
                        }
                    }
                }
                srow[x] = (0.5 * most).min(lo[k]);
                trow[x] = sum;
            }
        });
    }
    let lo: &[f32] = loose;
    next.par_chunks_mut(n).enumerate().for_each(|(z, row)| {
        for (x, out) in row.iter_mut().enumerate() {
            let k = z * n + x;
            let mut v = lo[k] - shed[k];
            for d in 0..8 {
                if let Some(j) = neighbour(x, z, n, d) {
                    // What the neighbour sheds to this sample: the same
                    // way back, so the same drop.
                    let e = excess(h, j, k, d);
                    if e > 0.0 && shed[j] > 0.0 && total[j] > 0.0 {
                        v += shed[j] * e / total[j];
                    }
                }
            }
            *out = v;
        }
    });
    loose.copy_from_slice(next);
}

/// The loose layer on `rock` slid to the angle of repose (`repose`, a
/// tangent), coarse to fine: on a grid half as fine first, where each
/// slide carries the rock twice as far, the change it made brought back
/// (its volume kept), then `passes` slides here. False when cancelled.
#[allow(clippy::too_many_arguments)]
fn settle(rock: &[f32], loose: &mut [f32], n: usize, sp: f32, repose: f32, passes: usize, levels: usize, cancel: &(dyn Fn() -> bool + Sync)) -> bool {
    if cancel() {
        return false;
    }
    if levels > 0 && n >= 96 {
        let m = coarser(n);
        let rc = down_avg(rock, n);
        let lc0 = down_avg(loose, n);
        let mut lc = lc0.clone();
        if !settle(&rc, &mut lc, m, 2.0 * sp, repose, passes, levels - 1, cancel) {
            return false;
        }
        let change: Vec<f32> = lc.par_iter().zip(&lc0).map(|(a, b)| a - b).collect();
        let before: f64 = loose.par_iter().map(|&v| v as f64).sum();
        let up = up_add(&change, Some(loose), n);
        loose.par_iter_mut().zip(up).for_each(|(l, u)| *l = u.max(0.0));
        let after: f64 = loose.par_iter().map(|&v| v as f64).sum();
        if after > 0.0 {
            let f = (before / after) as f32;
            loose.par_iter_mut().for_each(|l| *l *= f);
        }
    }
    let cells = n * n;
    let drop = [repose * sp, repose * sp * DIST[0]];
    let (mut h, mut next, mut shed, mut total) = (vec![0.0; cells], vec![0.0; cells], vec![0.0; cells], vec![0.0; cells]);
    for _ in 0..passes {
        h.par_iter_mut().zip(rock).zip(&*loose).for_each(|((h, r), l)| *h = r + l);
        slide(&h, loose, &mut next, &mut shed, &mut total, n, drop);
    }
    true
}

/// Rock slide: bare faces over talus aprons. Outputs height, scree,
/// rock, wear.
pub(super) fn rockslide_cpu(ctx: &Ctx, inputs: &[Option<&Grid>], cancel: &(dyn Fn() -> bool + Sync)) -> Option<Vec<Vec<f32>>> {
    let src = inputs[0].expect("rock slide has its input");
    let n = src.rect.w as usize;
    let cells = n * n;
    let sp = ctx.spacing() as f32;
    let hard = plane(inputs, 1);
    let face = ctx.params.f("angle").clamp(15.0, 85.0);
    let repose = ctx.params.f("talus").clamp(10.0, 80.0).to_radians().tan();
    let amount = ctx.params.f("amount").max(0.0);
    let chutes = ctx.params.f("chutes").clamp(0.0, 1.0);
    let removal = ctx.params.f("removal").clamp(0.0, 1.0);
    // Streams drain at least a square 32 blocks a side.
    let river = (32.0 / sp).powi(2).max(9.0);
    // Levels enough for the slides to carry the rock `reach` blocks.
    const SLIDES: usize = 12;
    let levels = (ctx.params.f("reach").max(sp) / sp / SLIDES as f32).log2().ceil().clamp(0.0, 6.0) as usize;
    let seed = ctx.seed;
    const ROUNDS: usize = 4;
    // Rock slide 3 varies its faces and ways down by the samples' places
    // on the terrain rather than in the grid.
    let at = (ctx.params.spec().version >= 3).then_some((ctx.rect.x, ctx.rect.z));
    let (ox, oz) = at.unwrap_or((0, 0));
    let h0 = src.plane(0);
    let mut rock = h0.to_vec();
    let mut loose = vec![0.0f32; cells];
    let mut h = rock.clone();
    let mut worn = vec![0.0f32; cells];
    let steep = |h: &[f32], k: usize| {
        let (x, z) = (k % n, k / n);
        let mut s = 0.0f32;
        for (d, dist) in DIST.iter().enumerate() {
            if let Some(j) = neighbour(x, z, n, d) {
                s = s.max((h[k] - h[j]) / (dist * sp));
            }
        }
        s
    };
    for round in 0..ROUNDS {
        if cancel() {
            return None;
        }
        // The faces shed: more where they are steeper, in their hollows
        // (chutes) than on their ribs, varied a little along them. Hollows
        // and steepness are read on the relief smoothed over a few blocks,
        // and the shedding smoothed too, so that no single sample sticks
        // out of a face.
        let r = (3.0 / sp).ceil() as usize;
        let hs = box_blur(&box_blur(&h, n, r), n, r);
        let d: Vec<f32> = (0..cells)
            .into_par_iter()
            .map(|k| {
                let (x, z) = (k % n, k / n);
                let deg = steep(&hs, k).atan().to_degrees();
                let w = ease((deg - face + 8.0) / 16.0);
                if w <= 0.0 {
                    return 0.0;
                }
                let at = |dx: i32, dz: i32| hs[((z as i32 + dz).clamp(0, n as i32 - 1) as usize) * n + (x as i32 + dx).clamp(0, n as i32 - 1) as usize];
                let w2 = (2 * r.max(1)) as i32;
                let hollow = (0.25 * (at(-w2, 0) + at(w2, 0) + at(0, -w2) + at(0, w2)) - hs[k]) / (w2 as f32 * sp);
                let wobble = wnoise((ox + x as i32) as f32 * sp / 24.0, (oz + z as i32) as f32 * sp / 24.0, seed);
                let c = (1.0 + chutes * (3.0 * hollow.clamp(-0.3, 0.6) + 0.6 * wobble)).max(0.0);
                amount / ROUNDS as f32 * w * c * (1.0 - hard.map_or(0.0, |m| m[k].clamp(0.0, 1.0)))
            })
            .collect();
        let d = box_blur(&box_blur(&d, n, 1), n, 1);
        rock.par_iter_mut().zip(loose.par_iter_mut()).zip(worn.par_iter_mut()).zip(&d).for_each(|(((r, l), w), &d)| {
            *r -= d;
            *l += d;
            *w += d;
        });
        // The loose rock runs down while the ground is steeper than the
        // angle of repose, highest first.
        let rcv = downhill(&h, n, seed ^ (round as u32 + 1).wrapping_mul(0x85eb_ca6b), at);
        let order = by_height(&h);
        let area = areas(&rcv, &order, None);
        for &k in order.iter().rev() {
            let k = k as usize;
            let r = rcv[k];
            if loose[k] <= 0.0 || r == NONE {
                continue;
            }
            // A river takes what falls in it, as much as Removal says.
            if area[k] >= river && removal > 0.0 {
                let gone = loose[k] * removal;
                loose[k] -= gone;
                h[k] -= gone;
            }
            let r = r as usize;
            if (h[k] - h[r]) / (dist(k, r, n) * sp) > repose {
                loose[r] += loose[k];
                h[r] += loose[k];
                h[k] -= loose[k];
                loose[k] = 0.0;
            }
        }
        // Then it slides until it stands at the angle of repose.
        if !settle(&rock, &mut loose, n, sp, repose, SLIDES, levels, cancel) {
            return None;
        }
        h.par_iter_mut().zip(&rock).zip(&loose).for_each(|((h, r), l)| *h = r + l);
    }
    // The scree's last settling, its little cones along the gullies run
    // together into fills.
    // Rock slide 2 on, over five samples a side rather than three.
    let r = if ctx.params.spec().version >= 2 { 2 } else { 1 };
    let loose = box_blur(&box_blur(&loose, n, r), n, r);
    h.par_iter_mut().zip(&rock).zip(&loose).for_each(|((h, r), l)| *h = r + l);
    let scree = loose.par_iter().map(|&l| soft_mask(l, 1.5)).collect();
    let bare: Vec<f32> = (0..cells).into_par_iter().map(|k| if loose[k] > 0.25 { 0.0 } else { ease((steep(&h, k).atan().to_degrees() - face + 8.0) / 16.0) }).collect();
    let wear = worn.par_iter().map(|&d| soft_mask(d, 0.5 * amount.max(0.5))).collect();
    Some(vec![h, scree, bare, wear])
}

/// The polynomial smooth minimum of `a` and `b` over `k`.
#[inline]
fn smin(a: f32, b: f32, k: f32) -> f32 {
    if k <= 0.0 {
        return a.min(b);
    }
    let t = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - t * t * k * 0.25
}

/// Glacial valleys: V valleys scoured into U troughs. Outputs height,
/// ice, wear.
pub(super) fn valleys_cpu(ctx: &Ctx, inputs: &[Option<&Grid>], cancel: &(dyn Fn() -> bool + Sync)) -> Option<Vec<Vec<f32>>> {
    valleys(ctx, inputs, cancel, false)
}

/// Version 2: troughs may be scoured below the lowest ground there was,
/// by up to Depth (fjords deepen with it), and narrow toward their heads
/// as they grow shallow, rather than ending in a round bowl.
pub(super) fn valleys2_cpu(ctx: &Ctx, inputs: &[Option<&Grid>], cancel: &(dyn Fn() -> bool + Sync)) -> Option<Vec<Vec<f32>>> {
    valleys(ctx, inputs, cancel, true)
}

fn valleys(ctx: &Ctx, inputs: &[Option<&Grid>], cancel: &(dyn Fn() -> bool + Sync), v2: bool) -> Option<Vec<Vec<f32>>> {
    let src = inputs[0].expect("glacial valleys have their input");
    let n = src.rect.w as usize;
    let cells = n * n;
    let sp = ctx.spacing() as f32;
    let h = src.plane(0);
    let snow = plane(inputs, 1);
    let depth = ctx.params.f("depth").max(0.0);
    let width = ctx.params.f("width").max(2.0 * sp);
    let smallest = ctx.params.f("smallest").max(sp);
    let p = 1.5 + 4.5 * ctx.params.f("shape").clamp(0.0, 1.0);
    let wall = ctx.params.f("walls").clamp(10.0, 80.0).to_radians().tan();
    let ela = ctx.params.f("ela");
    let seed = ctx.seed;
    // The valleys' beds, filled so that the troughs run through hollows
    // and lakes, and where the water goes: off the terrain's edge only
    // (the ice carves fjords below the sea).
    let w = super::hydraulic::flood(h, n, f32::MIN, 1e-3 * sp, seed);
    let rcv = flow::receivers(h, &w, n, f32::MIN, seed);
    let order = by_height(&w);
    let area = areas(&rcv, &order, snow);
    if cancel() {
        return None;
    }
    let amax = area.par_iter().cloned().reduce(|| 1.0, f32::max);
    let least = (smallest / sp).powi(2);
    // Below the snow line the ice thins out over a fade as tall as the
    // trough is deep (32 blocks at least).
    let fade = depth.max(32.0);
    // Nothing is scoured below the lowest ground there was.
    let (lo, hi) = h.par_iter().fold(|| (f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v))).reduce(|| (f32::MAX, f32::MIN), |(a, b), (c, d)| (a.min(c), b.max(d)));
    let lo = if v2 { lo - depth } else { lo };
    // How deep the ice scours at an axis sample: more down larger
    // valleys, fading in from the smallest glacier and below the line.
    let depth_at = |k: usize| depth * (area[k] / amax).powf(0.3) * ease((w[k] - ela) / fade + 0.5) * ease((area[k] / least - 1.0) / 4.0);
    // Each axis sample's trough: its floor, its depth and its half-width.
    let mut floor = vec![0.0f32; cells];
    let mut deep = vec![0.0f32; cells];
    let mut half = vec![1.0f32; cells];
    let seeds: Vec<u32> = (0..cells)
        .into_par_iter()
        .map(|k| {
            if area[k] < least {
                return NONE;
            }
            if depth_at(k) < 0.5 { NONE } else { k as u32 }
        })
        .collect();
    floor.par_iter_mut().zip(deep.par_iter_mut()).zip(half.par_iter_mut()).enumerate().for_each(|(k, ((f, d), hw))| {
        if seeds[k] != NONE {
            let rel = area[k] / amax;
            *d = depth_at(k);
            *f = (w[k] - *d).max(lo);
            *hw = 0.5 * (width * rel.powf(0.25)).max(3.0 * sp);
            if v2 {
                // Narrowing to the head as the ice thins, so that a trough
                // ends in a tapering valley, not a round bowl.
                *hw = (*hw * (0.25 + 0.75 * ease((area[k] / least - 1.0) / 6.0))).max(1.5 * sp);
            }
        }
    });
    // The floors eased down the valleys: each axis sample's floor drawn
    // towards the next one down, over about half a trough's width, so
    // that a valley does not step down where a larger one meets it and
    // its floor runs as evenly as a glacier leaves it.
    let passes = (0.5 * width / sp).ceil().clamp(1.0, 64.0) as usize;
    for _ in 0..passes {
        let prev = floor.clone();
        floor.par_iter_mut().enumerate().for_each(|(k, f)| {
            let r = rcv[k];
            if seeds[k] != NONE && r != NONE && seeds[r as usize] != NONE {
                *f = 0.5 * (prev[k] + prev[r as usize]).min(2.0 * prev[k]);
            }
        });
    }
    deep.par_iter_mut().enumerate().for_each(|(k, d)| {
        if seeds[k] != NONE {
            *d = (w[k] - floor[k]).max(0.0);
        }
    });
    let trough = |x: usize, z: usize, s: u32| -> f32 {
        if s == NONE {
            return f32::MAX;
        }
        let s = s as usize;
        let (dx, dz) = ((s % n) as f32 - x as f32, (s / n) as f32 - z as f32);
        // A U: a floor flat for about its half-width, then walls rising
        // at the wall angle ((rᵖ + 1)^(1/p) − 1 bends from rᵖ/p to r − 1).
        let r = (dx * dx + dz * dz).sqrt() * sp / half[s];
        floor[s] + wall * half[s] * ((r.powf(p) + 1.0).powf(1.0 / p) - 1.0)
    };
    // The lowest trough over each sample, by jump flooding from the axes
    // out to the widest trough's reach.
    let reach = ((2.0 * half.par_iter().cloned().reduce(|| 0.0, f32::max) + (hi - lo).max(0.0) / wall) / sp).ceil() as usize + 1;
    let mut best = seeds;
    let mut s = reach.next_power_of_two();
    let mut refine = 0;
    loop {
        if cancel() {
            return None;
        }
        let prev = best.clone();
        best.par_chunks_mut(n).enumerate().for_each(|(z, row)| {
            for (x, out) in row.iter_mut().enumerate() {
                let mut b = prev[z * n + x];
                let mut bt = trough(x, z, b);
                for dz in -1i64..=1 {
                    for dx in -1i64..=1 {
                        let (cx, cz) = (x as i64 + dx * s as i64, z as i64 + dz * s as i64);
                        if cx < 0 || cz < 0 || cx >= n as i64 || cz >= n as i64 {
                            continue;
                        }
                        let c = prev[cz as usize * n + cx as usize];
                        let t = trough(x, z, c);
                        if t < bt || (t == bt && c < b) {
                            (b, bt) = (c, t);
                        }
                    }
                }
                *out = b;
            }
        });
        // Two more passes one sample apart mend what the jumps missed
        // (the lowest trough is not always the nearest axis).
        if s == 1 {
            refine += 1;
            if refine == 3 {
                break;
            }
        } else {
            s /= 2;
        }
    }
    // The lowest trough over each sample (as high as the ground, at most a
    // little more, where none reaches), smoothed over a few samples so
    // that where troughs of different widths meet their walls run into one
    // another without creases; then the ground cut down to it, the lip
    // rounded over a fifth of the trough's depth or so. Smoothing the
    // trough rather than the cut keeps the V the river cut out of its
    // floor.
    let soft: Vec<f32> = (0..cells).into_par_iter().map(|k| if best[k] == NONE { 0.0 } else { (0.35 + 0.15 * rand01((k % n) as u32, (k / n) as u32, seed)) * deep[best[k] as usize] }).collect();
    let t: Vec<f32> = (0..cells).into_par_iter().map(|k| trough(k % n, k / n, best[k]).min(h[k] + depth.max(1.0))).collect();
    let r = (0.08 * width / sp).ceil().clamp(2.0, 64.0) as usize;
    let t = box_blur(&box_blur(&t, n, r), n, r);
    // A glacier leaves its floor uneven, not planed: the relief's own
    // detail (what lies above its smoothing over a trough's quarter width)
    // is kept on the floor at half its height, its hollows at a tenth (the
    // river's V is what the ice planed away), and hummocks of moraine a
    // twentieth of the trough's depth high are strewn over it, so that
    // Micro erosion and Rock slide find slopes to work on.
    let rd = (0.25 * width / sp).ceil().clamp(2.0, 64.0) as usize;
    let smooth = box_blur(&box_blur(h, n, rd), n, rd);
    let hummock = |k: usize| {
        let (x, z) = ((k % n) as f32 * sp, (k / n) as f32 * sp);
        let w = 0.25 * width.max(8.0);
        0.5 + 0.5 * (0.65 * wnoise(x / w, z / w, seed ^ 0x6d6f) + 0.35 * wnoise(2.1 * x / w, 2.1 * z / w, seed ^ 0x7261))
    };
    let height: Vec<f32> = (0..cells)
        .into_par_iter()
        .map(|k| {
            let v = smin(h[k], t[k], soft[k]).min(h[k]);
            let cut = h[k] - v;
            if cut <= 0.0 {
                return v;
            }
            let on = ease(cut / (0.25 * depth.max(1.0)));
            let b = best[k];
            let d = if b == NONE { 0.0 } else { deep[b as usize] };
            (v + on * (0.5 * (h[k] - smooth[k]).max(0.0) + 0.1 * (h[k] - smooth[k]).min(0.0) + 0.05 * d * hummock(k))).min(h[k])
        })
        .collect();
    let ice = height.par_iter().zip(h).map(|(a, b)| ease((b - a) / (0.15 * depth.max(1.0)))).collect();
    let wear = height.par_iter().zip(h).map(|(a, b)| soft_mask(b - a, 0.1 * depth.max(1.0))).collect();
    Some(vec![height, ice, wear])
}

/// Micro erosion over a window finer than the simulations': it is local,
/// so it runs on the window's own input, the whole run's result left.
pub(super) fn micro_refine(ctx: &Ctx, inputs: &[Option<&Grid>], _: &[Grid], _: i8, cancel: &(dyn Fn() -> bool + Sync)) -> Option<Vec<Vec<f32>>> {
    micro_cpu(ctx, inputs, cancel)
}

/// Rock slide over a window finer than the simulations', likewise.
pub(super) fn rockslide_refine(ctx: &Ctx, inputs: &[Option<&Grid>], _: &[Grid], _: i8, cancel: &(dyn Fn() -> bool + Sync)) -> Option<Vec<Vec<f32>>> {
    rockslide_cpu(ctx, inputs, cancel)
}

/// The finest spacing version 3 of Micro erosion and Rock slide work at,
/// in blocks. Finer, their steps from sample to sample (a rill one sample
/// wide, loose rock cascading down one sample's way) stood up needles a
/// block or two wide and up to some 40 blocks high: Caldera seen at 4096
/// samples a side of its 4096 blocks had 337 a square kilometre where at
/// 1024 or 2048 it had none or 2. A finer grid takes the change made at
/// this spacing, brought to it over its own detail.
pub(super) const FINEST: f64 = 2.0;

/// Whether version 3's refinement changes anything when the simulations
/// run `spacing` blocks apart: not at [`FINEST`] or finer, where the whole
/// run worked at that spacing already.
pub(super) fn refines3(_: &Params, spacing: f64) -> bool {
    spacing > FINEST
}

/// `f` run at a spacing of [`FINEST`] blocks or more: on a finer grid, on
/// its inputs averaged down to that spacing, the change it makes to the
/// height (output 0) brought back up over the grid's own heights and its
/// masks brought up smoothly.
fn at_finest(ctx: &Ctx, inputs: &[Option<&Grid>], cancel: &(dyn Fn() -> bool + Sync), f: GlobalFn) -> Option<Vec<Vec<f32>>> {
    let k = (FINEST / ctx.spacing()).log2().ceil().max(0.0) as usize;
    if k == 0 {
        return f(ctx, inputs, cancel);
    }
    let src = inputs[0].expect("a height input");
    let mut sizes = vec![src.rect.w as usize];
    for _ in 0..k {
        sizes.push(coarser(sizes[sizes.len() - 1]));
    }
    let down = |v: &[f32]| sizes[..k].iter().fold(v.to_vec(), |v, &s| down_avg(&v, s));
    let (lod, m) = (ctx.lod + k as i8, sizes[k] as u32);
    let rect = Rect::new(ctx.rect.x >> k, ctx.rect.z >> k, m, m);
    let grids: Vec<Option<Grid>> = inputs.iter().map(|g| g.map(|g| Grid::new(lod, rect, down(g.plane(0))))).collect();
    let ins: Vec<Option<&Grid>> = grids.iter().map(Option::as_ref).collect();
    let mut outs = f(&Ctx { lod, rect, driven: &[], reads: &[], ..*ctx }, &ins, cancel)?;
    let up = |v: Vec<f32>, base: Option<&[f32]>| sizes[..k].iter().enumerate().rev().fold(v, |v, (i, &s)| up_add(&v, if i == 0 { base } else { None }, s));
    let before = grids[0].as_ref().expect("a height input").plane(0);
    let change: Vec<f32> = outs[0].par_iter().zip(before).map(|(a, b)| a - b).collect();
    outs[0] = up(change, Some(src.plane(0)));
    for o in &mut outs[1..] {
        *o = up(std::mem::take(o), None);
    }
    Some(outs)
}

/// Micro erosion 3: at [`FINEST`] blocks or more.
pub(super) fn micro3_cpu(ctx: &Ctx, inputs: &[Option<&Grid>], cancel: &(dyn Fn() -> bool + Sync)) -> Option<Vec<Vec<f32>>> {
    at_finest(ctx, inputs, cancel, micro_cpu)
}

/// Micro erosion 3 over a window finer than the simulations' (run at
/// [`FINEST`] blocks or more, when [`refines3`]).
pub(super) fn micro3_refine(ctx: &Ctx, inputs: &[Option<&Grid>], _: &[Grid], _: i8, cancel: &(dyn Fn() -> bool + Sync)) -> Option<Vec<Vec<f32>>> {
    at_finest(ctx, inputs, cancel, micro_cpu)
}

/// Rock slide 3: at [`FINEST`] blocks or more.
pub(super) fn rockslide3_cpu(ctx: &Ctx, inputs: &[Option<&Grid>], cancel: &(dyn Fn() -> bool + Sync)) -> Option<Vec<Vec<f32>>> {
    at_finest(ctx, inputs, cancel, rockslide_cpu)
}

/// Rock slide 3 over a window finer than the simulations', likewise.
pub(super) fn rockslide3_refine(ctx: &Ctx, inputs: &[Option<&Grid>], _: &[Grid], _: i8, cancel: &(dyn Fn() -> bool + Sync)) -> Option<Vec<Vec<f32>>> {
    at_finest(ctx, inputs, cancel, rockslide_cpu)
}
