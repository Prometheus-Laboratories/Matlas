//! Erosion, version 2 (`erosion.stream@2`): the rivers of the relief cut
//! their beds by stream power, carry what they cut and lay it down where
//! they slow, while the slopes between them creep and slide: dendritic
//! valleys with sharp ridges between them, flat floors and fans at their
//! feet. Clean-room from the published models:
//!
//! - incision `∂h/∂t = −K·A^m·S` (A the area draining through a sample, S
//!   its slope), solved implicitly along the drainage from the outlets up
//!   (Braun and Willett 2013), so that a step may be as long as the run
//!   needs: a bed never digs below where it drains to;
//! - deposition after Davy and Lague (2009): the sediment a river carries
//!   settles over a length that grows with the river, faster where it is
//!   gentle, so that small streams fill their valley floors and large
//!   rivers carry their load out;
//! - hillslopes: linear creep, then loose rock steeper than the talus
//!   angle sliding down (the thermal passes of [`super::thermal_pass`]).
//!
//! It runs coarse to fine: the drainage of the whole terrain is organised
//! on a grid of [`COARSEST`] samples or so, each finer level taking the
//! change the coarser made and refining it, so that a river runs on from
//! one valley to the next at every scale. Every sample's water way comes
//! from the filled relief ([`super::flow::fill`]), so that nothing stops
//! in a hollow. Everything is in sequence or in deterministic parallel
//! passes: the same input gives the same output, on any machine.

use super::common::{DIST, NONE, coarser, down_avg, down_max, rand01, up_add, wnoise};
use super::flow::{self, receivers};
use super::stream::{refs, sediment_of, soft_mask};
use super::{Strata, thermal_pass};
use crate::kernel::{Ctx, Grid};
use rayon::prelude::*;

/// Levels go no coarser than this many samples a side.
const COARSEST: usize = 96;

/// The finest level simulated has at least this many samples a side.
const FINEST_SIDE: usize = 128;

/// The draining area the strength is measured against, blocks²: a river
/// draining this much cuts back about Duration × its side over the run.
const A0: f32 = 1024.0 * 1024.0;

/// The settings, read once.
#[derive(Clone, Copy, Debug)]
pub(super) struct P {
    /// K·T over the whole run, per block of √A0.
    pub kt: f32,
    pub m: f32,
    /// Draining area under which rivers do not cut, blocks².
    pub channel: f32,
    /// The width of the smallest valleys, blocks.
    pub width: f32,
    /// How readily sediment settles (0: carried out).
    pub settle: f32,
    /// Creep over the run, blocks².
    pub creep: f32,
    /// tan of the talus angle.
    pub talus: f32,
    pub steps: usize,
    pub seed: u32,
    /// Below this the water has left: the sea or the base level.
    pub base: f32,
    /// How far each finer level takes its change from, in samples of the
    /// coarser level (0: from where it lies; version 3 warps it so that
    /// the large valleys wind rather than follow the coarse grid).
    pub warp: f32,
    /// Whether what settles under the base level stops at it (version 3):
    /// without, a river's whole load could pile on one sample of the sea.
    pub cap: bool,
    /// Whether the levels finer than the simulated ones are let slide to
    /// the talus angle once enlarged (version 4): the coarse change brought
    /// there can leave a needle standing in a valley cut deep beside it.
    pub settle_fine: bool,
    /// Whether a coarse level takes the hardness of the hardest of the fine
    /// samples it covers (version 6): a mesa whose cap is hard is hard
    /// whole where it is a sample or two, rather than worn down as a hill.
    pub hard_max: bool,
    /// The finest level simulated is as fine as the smallest valleys'
    /// width times this: 1 before version 6, a quarter in it, so that
    /// gullies are cut into walls a few samples wide.
    pub fineness: f32,
}

impl P {
    pub fn of(ctx: &Ctx) -> Self {
        let down = ctx.params.f("downcutting").clamp(0.0, 1.0);
        let soft = ctx.params.f("softness").clamp(0.0, 1.0);
        let scale = ctx.params.f("scale").max(1.0);
        Self {
            kt: ctx.params.f("duration").max(0.0) * (0.25 + 1.5 * soft),
            m: 0.35 + 0.25 * down,
            channel: scale * scale,
            width: scale,
            settle: 1.0 - ctx.params.f("removal").clamp(0.0, 1.0),
            // Creep rounds what is smaller than about the erosion scale,
            // less as the rivers cut down more.
            creep: (0.5 * scale * (1.0 - down) * (0.5 + soft)).powi(2),
            talus: ctx.params.f("talus").clamp(5.0, 85.0).to_radians().tan(),
            steps: ctx.params.int("steps").max(1) as usize,
            seed: ctx.seed,
            base: ctx.params.f("base").max(ctx.space.sea_level),
            warp: 0.0,
            cap: false,
            settle_fine: false,
            hard_max: false,
            fineness: 1.0,
        }
    }

    /// Version 6: version 4's, its coarse levels as hard as their hardest
    /// sample and its finest simulated level four times finer.
    pub fn of6(ctx: &Ctx) -> Self {
        Self { hard_max: true, fineness: 0.25, ..Self::of4(ctx) }
    }

    /// Version 4: creep rounds only what is well under the erosion scale,
    /// so ridges and summits stay sharp where version 3 wore them into
    /// domes; the rivers cut, carry and lay as in version 3, its levels
    /// warped, nothing laid above the base level, and the finest levels
    /// let slide to the talus angle.
    pub fn of4(ctx: &Ctx) -> Self {
        let p = Self::of(ctx);
        let down = ctx.params.f("downcutting").clamp(0.0, 1.0);
        let soft = ctx.params.f("softness").clamp(0.0, 1.0);
        Self { creep: (0.15 * p.width * (1.0 - down) * (0.5 + soft)).powi(2), warp: WARP, cap: true, settle_fine: true, ..p }
    }
}

/// `base` (`n` a side) plus the coarse grid `c` brought to it as
/// [`up_add`] does, each fine sample reading `c` a little away from where
/// it lies: up to `amp` coarse samples along a smooth noise of `seed`
/// about four coarse samples wide. A change made on the coarse grid comes
/// out winding: its valleys, drawn from sample to sample in eight
/// directions, bend as rivers do, and the bends of every level add up.
fn up_warp(c: &[f32], base: Option<&[f32]>, n: usize, amp: f32, seed: u32) -> Vec<f32> {
    if amp <= 0.0 {
        return up_add(c, base, n);
    }
    let m = coarser(n);
    let at = |x: usize, z: usize| c[z.min(m - 1) * m + x.min(m - 1)];
    (0..n * n)
        .into_par_iter()
        .map(|k| {
            let (fx, fz) = ((k % n) as f32 * 0.5, (k / n) as f32 * 0.5);
            let wave = |s: u32| wnoise(fx * 0.25, fz * 0.25, s) + 0.5 * wnoise(fx * 0.5 + 7.1, fz * 0.5 - 3.3, s ^ 0x9e37);
            let x = (fx + amp * wave(seed)).clamp(0.0, (m - 1) as f32);
            let z = (fz + amp * wave(seed ^ 0x5bd1_e995)).clamp(0.0, (m - 1) as f32);
            let (x0, z0) = (x.floor() as usize, z.floor() as usize);
            let (tx, tz) = (x - x0 as f32, z - z0 as f32);
            let a = at(x0, z0) + (at(x0 + 1, z0) - at(x0, z0)) * tx;
            let b = at(x0, z0 + 1) + (at(x0 + 1, z0 + 1) - at(x0, z0 + 1)) * tx;
            a + (b - a) * tz + base.map_or(0.0, |b| b[k])
        })
        .collect()
}

/// The levels: samples a side of each, finest first.
fn levels(n: usize) -> Vec<usize> {
    let mut v = vec![n];
    while *v.last().unwrap() > COARSEST {
        let m = coarser(*v.last().unwrap());
        v.push(m);
    }
    v
}

/// The samples in an order where each comes after the one it drains to
/// (outlets first): breadth first up the drainage from every outlet.
fn stack(rcv: &[u32]) -> Vec<u32> {
    let len = rcv.len();
    let mut start = vec![0u32; len + 1];
    for &r in rcv {
        if r != NONE {
            start[r as usize + 1] += 1;
        }
    }
    for k in 0..len {
        start[k + 1] += start[k];
    }
    let mut fill = start.clone();
    let mut donors = vec![0u32; start[len] as usize];
    for (k, &r) in rcv.iter().enumerate() {
        if r != NONE {
            donors[fill[r as usize] as usize] = k as u32;
            fill[r as usize] += 1;
        }
    }
    let mut order: Vec<u32> = (0..len as u32).filter(|&k| rcv[k as usize] == NONE).collect();
    let mut i = 0;
    while i < order.len() {
        let k = order[i] as usize;
        order.extend_from_slice(&donors[start[k] as usize..start[k + 1] as usize]);
        i += 1;
    }
    order
}

/// The filled surface of `h`: hollows filled to where they spill, each
/// sample a little above the one it was reached from (`eps`, varied by
/// the seed), so that water crosses flats and lakes (priority flood,
/// Barnes et al. 2014): outlets first, then always the lowest sample
/// reached.
pub(super) fn flood(h: &[f32], n: usize, base: f32, eps: f32, seed: u32) -> Vec<f32> {
    use std::cmp::Reverse;
    let mut w = vec![f32::MAX; n * n];
    let mut heap = std::collections::BinaryHeap::with_capacity(4 * n);
    for k in 0..n * n {
        if flow::outlet(h, k % n, k / n, n, base) {
            w[k] = h[k];
            heap.push(Reverse((flow::ord(h[k]), k as u32)));
        }
    }
    while let Some(Reverse((_, k))) = heap.pop() {
        let k = k as usize;
        let (x, z) = (k % n, k / n);
        for d in 0..8 {
            if let Some(j) = super::common::neighbour(x, z, n, d)
                && w[j] == f32::MAX
            {
                w[j] = h[j].max(w[k] + eps * (0.25 + 1.5 * rand01((j % n) as u32, (j / n) as u32, seed)));
                heap.push(Reverse((flow::ord(w[j]), j as u32)));
            }
        }
    }
    w
}

/// The rain at each sample, varied by the seed by up to a tenth so that
/// two seeds drain differently.
fn rain_of(rain: Option<&[f32]>, n: usize, seed: u32) -> Vec<f32> {
    (0..n * n).into_par_iter().map(|k| rain.map_or(1.0, |r| r[k].clamp(0.0, 1.0)) * (0.9 + 0.2 * rand01((k % n) as u32, (k / n) as u32, seed))).collect()
}

/// How far `r` lies from `k`, in samples.
#[inline]
fn dist(k: usize, r: usize, n: usize) -> f32 {
    if k % n != r % n && k / n != r / n { DIST[0] } else { 1.0 }
}

/// What a run gives.
pub(super) struct Run {
    pub h: Vec<f32>,
    /// Samples draining through each (rain-weighted).
    pub area: Vec<f32>,
    /// Sediment each sample sends on at the last step, blocks over a sample.
    pub qs: Vec<f32>,
    /// Blocks worn away and laid down at each sample.
    pub worn: Vec<f32>,
    pub laid: Vec<f32>,
}

/// One level of the run: `steps` steps of `dt` on `h` (`n` a side, `sp`
/// blocks between samples).
#[allow(clippy::too_many_arguments)]
fn level(p: &P, h: &mut [f32], worn: &mut [f32], laid: &mut [f32], n: usize, sp: f32, dt: f32, l: usize, hard: Option<&[f32]>, rain: &[f32], cancel: &(dyn Fn() -> bool + Sync)) -> Option<(Vec<f32>, Vec<f32>)> {
    let cells = n * n;
    let eps = 1e-3 * sp;
    let cell = sp * sp;
    let drop = [p.talus * sp, p.talus * sp * DIST[0]];
    let (mut next, mut shed, mut total) = (vec![0.0; cells], vec![0.0; cells], vec![0.0; cells]);
    let mut area = vec![0.0f32; cells];
    let mut qs = vec![0.0f32; cells];
    let mut qin = vec![0.0f32; cells];
    let mut lowest = vec![0.0f32; cells];
    // The strength at each sample once its draining area is known.
    let mut f = vec![0.0f32; cells];
    let soft: Vec<f32> = (0..cells).into_par_iter().map(|k| 1.0 - 0.95 * hard.map_or(0.0, |m| m[k].clamp(0.0, 1.0))).collect();
    let k_eff = p.kt * A0.sqrt() * dt / A0.powf(p.m);
    let ac = p.channel.powf(p.m);
    let creep = p.creep * dt / cell;
    let substeps = (creep / 0.2).ceil().max(1.0) as usize;
    let mut rcv = Vec::new();
    let mut order = Vec::new();
    for it in 0..p.steps {
        if cancel() {
            return None;
        }
        // The water's way, found again every other step (the implicit
        // solution holds on a way a step old).
        if it % 2 == 0 {
            let w = flood(h, n, p.base, eps, p.seed ^ l as u32);
            rcv = receivers(h, &w, n, p.base, p.seed ^ (it as u32).wrapping_mul(0x9e37_79b9) ^ ((l as u32) << 24));
            order = stack(&rcv);
            area.copy_from_slice(rain);
            for &k in order.iter().rev() {
                let r = rcv[k as usize];
                if r != NONE {
                    area[r as usize] += area[k as usize];
                }
            }
            f.par_iter_mut().enumerate().for_each(|(k, v)| {
                let r = rcv[k];
                *v = if r == NONE { 0.0 } else { k_eff * soft[k] * ((area[k] * cell).powf(p.m) - ac).max(0.0) / (dist(k, r as usize, n) * sp) };
            });
        }
        // Incision, outlets first: each bed lowered towards its receiver's
        // new height.
        let before = h.to_vec();
        for &k in &order {
            let k = k as usize;
            let r = rcv[k];
            if r == NONE || f[k] == 0.0 {
                continue;
            }
            let hr = h[r as usize];
            if h[k] > hr {
                h[k] = (h[k] + f[k] * hr) / (1.0 + f[k]);
            }
        }
        // Sediment, sources first: what was cut runs down and settles
        // over a length that grows with the river, at once where the
        // water stops (a hollow, the sea).
        qin.iter_mut().for_each(|v| *v = 0.0);
        lowest.iter_mut().for_each(|v| *v = f32::MAX);
        for &k in order.iter().rev() {
            let k = k as usize;
            let e = (before[k] - h[k]).max(0.0);
            worn[k] += e;
            let q = qin[k] + e;
            let r = rcv[k];
            let frac = if r == NONE {
                if flow::outlet(h, k % n, k / n, n, p.base) { if h[k] < p.base { 0.5 * p.settle } else { 0.0 } } else { 1.0 }
            } else if h[k] < p.base {
                0.5 * p.settle
            } else {
                let slope = ((h[k] - h[r as usize]) / (dist(k, r as usize, n) * sp)).max(0.0);
                let len = dist(k, r as usize, n) * sp;
                (p.settle * 4.0 * len / (area[k] * cell).sqrt() / (1.0 + slope / 0.05)).min(1.0)
            };
            // Never above where the water came from: no dams.
            let room = if r == NONE {
                f32::MAX
            } else {
                let top = if lowest[k] == f32::MAX { before[k] } else { lowest[k].max(before[k]) };
                (top - h[k]).max(0.0)
            };
            let room = if p.cap && h[k] < p.base { room.min(p.base - h[k]) } else { room };
            let dep = (q * frac).min(room);
            h[k] += dep;
            laid[k] += dep;
            let out = q - dep;
            qs[k] = out;
            if r != NONE {
                let r = r as usize;
                qin[r] += out;
                lowest[r] = lowest[r].min(h[k]);
            }
        }
        // Creep, then loose rock sliding.
        for _ in 0..substeps {
            let c = creep / substeps as f32;
            if c <= 0.0 {
                break;
            }
            let src: &[f32] = h;
            next.par_chunks_mut(n).enumerate().for_each(|(z, row)| {
                for (x, o) in row.iter_mut().enumerate() {
                    let at = |dx: i32, dz: i32| src[((z as i32 + dz).clamp(0, n as i32 - 1) as usize) * n + (x as i32 + dx).clamp(0, n as i32 - 1) as usize];
                    let v = src[z * n + x];
                    *o = v + c * soft[z * n + x] * (at(-1, 0) + at(1, 0) + at(0, -1) + at(0, 1) - 4.0 * v);
                }
            });
            h.copy_from_slice(&next);
        }
        thermal_pass(h, &mut next, &mut shed, &mut total, n, drop, 0.5, hard, &Strata::default());
        h.copy_from_slice(&next);
    }
    Some((area, qs))
}

/// The run over the whole terrain: `h0` (`n` a side, `sp0` blocks between
/// samples), coarse to fine.
pub(super) fn run(p: &P, h0: &[f32], n: usize, sp0: f32, hard: Option<&[f32]>, rain: Option<&[f32]>, cancel: &(dyn Fn() -> bool + Sync)) -> Option<Run> {
    run_levels(p, h0, n, sp0, hard, rain, usize::MAX, None, cancel)
}

/// [`run`] on at most `top` levels from the finest, each step `dt` long
/// (by default the run's length shared over the levels simulated).
#[allow(clippy::too_many_arguments)]
fn run_levels(p: &P, h0: &[f32], n: usize, sp0: f32, hard: Option<&[f32]>, rain: Option<&[f32]>, top: usize, dt: Option<f32>, cancel: &(dyn Fn() -> bool + Sync)) -> Option<Run> {
    let mut sizes = levels(n);
    sizes.truncate(top.max(1));
    let mut hin = vec![h0.to_vec()];
    let mut hards = vec![hard.map(<[f32]>::to_vec)];
    let mut rains = vec![rain.map(<[f32]>::to_vec)];
    for l in 1..sizes.len() {
        let m = sizes[l - 1];
        hin.push(down_avg(&hin[l - 1], m));
        hards.push(hards[l - 1].as_ref().map(|v| if p.hard_max { down_max(v, m) } else { down_avg(v, m) }));
        rains.push(rains[l - 1].as_ref().map(|v| down_avg(v, m)));
    }
    // The finest level simulated: as fine as the smallest valleys are
    // wide (Erosion scale), up to two levels coarser than the grid and
    // never under [`FINEST_SIDE`] samples a side, so that rivers end two
    // or more samples wide rather than notches of one.
    let mut finest = 0;
    if dt.is_some() {
        // A refinement window (finer than the whole run): no level finer
        // than the smallest valleys is simulated, however many that skips,
        // and none at all when the whole run's grid is already that fine.
        // On a level finer than the valleys' width each river is cut one
        // sample wide, along the steepest of eight ways down the smooth
        // enlarged relief: grooves of one block running straight across
        // the slopes.
        while finest < sizes.len() && sp0 * (2u32 << finest) as f32 <= p.width {
            finest += 1;
        }
    } else {
        while finest < 2 && finest + 1 < sizes.len() && sizes[finest + 1] >= FINEST_SIDE && sp0 * (2u32 << finest) as f32 <= p.width * p.fineness {
            finest += 1;
        }
    }
    if finest >= sizes.len() {
        let z = vec![0.0; n * n];
        return Some(Run { h: h0.to_vec(), area: vec![1.0; n * n], qs: z.clone(), worn: z.clone(), laid: z });
    }
    let dt = dt.unwrap_or(1.0 / (p.steps * (sizes.len() - finest)) as f32);
    let mut h: Vec<f32> = Vec::new();
    let (mut worn, mut laid): (Vec<f32>, Vec<f32>) = (Vec::new(), Vec::new());
    let mut last = (Vec::new(), Vec::new());
    for l in (finest..sizes.len()).rev() {
        let n = sizes[l];
        let sp = sp0 * (1u32 << l) as f32;
        if l + 1 == sizes.len() {
            h = hin[l].clone();
            (worn, laid) = (vec![0.0; n * n], vec![0.0; n * n]);
        } else {
            let change: Vec<f32> = h.par_iter().zip(&hin[l + 1]).map(|(a, b)| a - b).collect();
            let up = |c: &[f32], b: Option<&[f32]>| up_warp(c, b, n, p.warp, p.seed ^ (l as u32).wrapping_mul(0x2545_f491));
            h = up(&change, Some(&hin[l]));
            (worn, laid) = (up(&worn, None), up(&laid, None));
        }
        let rain = rain_of(rains[l].as_deref(), n, p.seed ^ l as u32);
        last = level(p, &mut h, &mut worn, &mut laid, n, sp, dt, l, hards[l].as_deref(), &rain, cancel)?;
    }
    for l in (0..finest).rev() {
        let n = sizes[l];
        let change: Vec<f32> = h.par_iter().zip(&hin[l + 1]).map(|(a, b)| a - b).collect();
        let up = |c: &[f32], b: Option<&[f32]>| up_warp(c, b, n, p.warp, p.seed ^ (l as u32).wrapping_mul(0x2545_f491));
        h = up(&change, Some(&hin[l]));
        (worn, laid) = (up(&worn, None), up(&laid, None));
        // A coarse sample drains four fine ones.
        last = (up(&last.0, None).into_iter().map(|a| 4.0 * a).collect(), up(&last.1, None));
        if p.settle_fine {
            let sp = sp0 * (1u32 << l) as f32;
            settle(&mut h, n, [p.talus * sp, p.talus * sp * DIST[0]], hards[l].as_deref());
        }
    }
    Some(Run { h, area: last.0, qs: last.1, worn, laid })
}

/// A few passes of loose rock sliding over `h` (`n` a side) where it stands
/// steeper than `drop` (straight and diagonal), so that nothing the
/// enlarged change left stands as a needle.
fn settle(h: &mut [f32], n: usize, drop: [f32; 2], hard: Option<&[f32]>) {
    let (mut next, mut shed, mut total) = (vec![0.0; n * n], vec![0.0; n * n], vec![0.0; n * n]);
    for _ in 0..SETTLE_PASSES {
        thermal_pass(h, &mut next, &mut shed, &mut total, n, drop, 1.0, hard, &Strata::default());
        h.copy_from_slice(&next);
    }
}

/// Passes of [`settle`] on each level finer than the simulated ones.
const SETTLE_PASSES: usize = 6;

/// The node's outputs: height, flow, wear, deposition, sediment.
fn outputs(r: Run, n: usize) -> Vec<Vec<f32>> {
    let flow: Vec<f32> = r.area.par_iter().map(|&a| flow::flow_mask(a, n, 1.5)).collect();
    let (wr, dr) = refs(&r.worn, &r.laid);
    let wear = r.worn.par_iter().map(|&d| soft_mask(d, wr)).collect();
    let dep = r.laid.par_iter().map(|&d| soft_mask(d, dr)).collect();
    let sed = r.qs.par_iter().map(|&q| sediment_of(q)).collect();
    vec![r.h, flow, wear, dep, sed]
}

pub(super) fn erosion_cpu(ctx: &Ctx, inputs: &[Option<&Grid>], cancel: &(dyn Fn() -> bool + Sync)) -> Option<Vec<Vec<f32>>> {
    erode(ctx, inputs, cancel, P::of(ctx))
}

/// Version 3: the same, each level's change warped as it is brought to
/// the finer one ([`up_warp`]), and nothing laid above the base level
/// where the water has left.
pub(super) fn erosion3_cpu(ctx: &Ctx, inputs: &[Option<&Grid>], cancel: &(dyn Fn() -> bool + Sync)) -> Option<Vec<Vec<f32>>> {
    erode(ctx, inputs, cancel, P { warp: WARP, cap: true, ..P::of(ctx) })
}

/// Version 4: the same as version 3, with less creep and the finest levels
/// let slide ([`P::of4`]).
pub(super) fn erosion4_cpu(ctx: &Ctx, inputs: &[Option<&Grid>], cancel: &(dyn Fn() -> bool + Sync)) -> Option<Vec<Vec<f32>>> {
    erode(ctx, inputs, cancel, P::of4(ctx))
}

/// Version 6: as version 4, the water drawn together on flat ground. A
/// gentle relief of the terrain's own (a tenth of the erosion scale high,
/// six scales across, by place) is laid under the run and taken off its
/// result: water on a plateau's flat top gathers into rills as on real
/// ground, where it spread and wandered, and they cut gullies back into
/// its rim. Cap rock hardens flat ground standing over the land around
/// ([`caps`]), so that a mesa's top stays flat and its walls are cut back,
/// where version 5 wore the whole mesa down as a hill. Its refinement is
/// version 4's: the whole run's result has the relief taken off already.
pub(super) fn erosion6_cpu(ctx: &Ctx, inputs: &[Option<&Grid>], cancel: &(dyn Fn() -> bool + Sync)) -> Option<Vec<Vec<f32>>> {
    let src = inputs[0].expect("erosion has its input");
    let scale = ctx.params.f("scale").max(1.0) as f64;
    let rolls = crate::noise::Fbm::down_to(scale * 6.0, scale, 0.5, ctx.seed ^ 0x1a7e_5eed);
    let amp = (0.1 * scale) as f32;
    let w = src.rect.w as usize;
    let lay: Vec<f32> = (0..src.rect.area())
        .into_par_iter()
        .map(|k| {
            let (x, z) = ctx.world(src.rect.x + (k % w) as i32, src.rect.z + (k / w) as i32);
            amp * rolls.at(x, z)
        })
        .collect();
    let mut laid = src.clone();
    for (v, l) in laid.data.iter_mut().zip(&lay) {
        *v += l;
    }
    let mut given = inputs.to_vec();
    given[0] = Some(&laid);
    // The cap rock, with the hardness given where it is harder.
    let caprock = ctx.params.f("caprock").clamp(0.0, 1.0);
    let hard = (caprock > 0.0).then(|| {
        let mut caps = caps(src.plane(0), w, ctx.spacing() as f32, scale as f32, caprock);
        if let Some(g) = inputs.get(1).copied().flatten() {
            for (c, &h) in caps.iter_mut().zip(g.plane(0)) {
                *c = c.max(h);
            }
        }
        Grid { lod: src.lod, rect: src.rect, planes: 1, data: caps }
    });
    if let Some(h) = &hard {
        given[1] = Some(h);
    }
    let mut out = erode(ctx, &given, cancel, P::of6(ctx))?;
    for (v, l) in out[0].iter_mut().zip(&lay) {
        *v -= l;
    }
    Some(out)
}

/// How much each sample of `h` (`n` a side, `sp` blocks apart) stands as
/// a cap rock, from 0 to `k`: flat ground (under 4°, none past 10°)
/// standing over the land around it (half the erosion `scale` over the
/// mean of eight scales around): the tops of mesas, buttes and plateaus,
/// not plains nor the rounded tops of hills.
fn caps(h: &[f32], n: usize, sp: f32, scale: f32, k: f32) -> Vec<f32> {
    let mut sat = vec![0.0f64; (n + 1) * (n + 1)];
    for z in 0..n {
        let mut row = 0.0;
        for x in 0..n {
            row += h[z * n + x] as f64;
            sat[(z + 1) * (n + 1) + x + 1] = sat[z * (n + 1) + x + 1] + row;
        }
    }
    let r = ((8.0 * scale / sp) as usize).clamp(2, n / 2);
    let smooth = |t: f32| {
        let t = t.clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    (0..n * n)
        .into_par_iter()
        .map(|i| {
            let (x, z) = (i % n, i / n);
            let at = |x: usize, z: usize| h[z.min(n - 1) * n + x.min(n - 1)];
            let dx = (at(x + 1, z) - at(x.saturating_sub(1), z)) / (2.0 * sp);
            let dz = (at(x, z + 1) - at(x, z.saturating_sub(1))) / (2.0 * sp);
            let slope = dx.hypot(dz).atan().to_degrees();
            let (x0, x1, z0, z1) = (x.saturating_sub(r), (x + r + 1).min(n), z.saturating_sub(r), (z + r + 1).min(n));
            let sum = sat[z1 * (n + 1) + x1] - sat[z0 * (n + 1) + x1] - sat[z1 * (n + 1) + x0] + sat[z0 * (n + 1) + x0];
            let mean = (sum / ((x1 - x0) * (z1 - z0)) as f64) as f32;
            k * smooth((10.0 - slope) / 6.0) * smooth((h[i] - mean) / (0.5 * scale))
        })
        .collect()
}

/// Version 4 refined over a window, as [`erosion3_refine`].
pub(super) fn erosion4_refine(ctx: &Ctx, inputs: &[Option<&Grid>], coarse: &[Grid], coarse_lod: i8, cancel: &(dyn Fn() -> bool + Sync)) -> Option<Vec<Vec<f32>>> {
    refine(ctx, inputs, coarse, coarse_lod, cancel, P::of4(ctx))
}

/// Version 3 at a level finer than the simulations', over a window: the
/// whole run's result brought there (`coarse`) eroded further on the
/// levels finer than the simulations', each step as long as the whole
/// run's, so that valleys narrower than its samples are cut. The masks
/// stay the whole run's, the same across windows.
pub(super) fn erosion3_refine(ctx: &Ctx, inputs: &[Option<&Grid>], coarse: &[Grid], coarse_lod: i8, cancel: &(dyn Fn() -> bool + Sync)) -> Option<Vec<Vec<f32>>> {
    refine(ctx, inputs, coarse, coarse_lod, cancel, P { warp: WARP, cap: true, ..P::of(ctx) })
}

fn refine(ctx: &Ctx, inputs: &[Option<&Grid>], coarse: &[Grid], coarse_lod: i8, cancel: &(dyn Fn() -> bool + Sync), p: P) -> Option<Vec<Vec<f32>>> {
    let n = ctx.rect.w as usize;
    let plane = |i: usize| inputs.get(i).copied().flatten().map(|g| g.plane(0));
    let finer = coarse_lod.saturating_sub(ctx.lod) as usize;
    // The whole run's levels: from its grid down to the coarsest.
    let whole = ctx.space.samples(coarse_lod) as usize;
    let dt = 1.0 / (p.steps * levels(whole).len()) as f32;
    let r = run_levels(&p, coarse[0].plane(0), n, ctx.spacing() as f32, plane(1), plane(2), finer, Some(dt), cancel)?;
    let mut out = vec![r.h];
    out.extend(coarse[1..].iter().map(|g| g.data.clone()));
    Some(out)
}

/// How far version 3 warps each level's change, in coarse samples.
const WARP: f32 = 0.8;

fn erode(ctx: &Ctx, inputs: &[Option<&Grid>], cancel: &(dyn Fn() -> bool + Sync), p: P) -> Option<Vec<Vec<f32>>> {
    let src = inputs[0].expect("erosion has its input");
    let n = src.rect.w as usize;
    let plane = |i: usize| inputs.get(i).copied().flatten().map(|g| g.plane(0));
    let r = run(&p, src.plane(0), n, ctx.spacing() as f32, plane(1), plane(2), cancel)?;
    Some(outputs(r, n))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stack_puts_each_sample_after_its_receiver() {
        // A 3 × 3 grid draining to its corner 0 along rows then the column.
        let rcv = vec![NONE, 0, 1, 0, 3, 4, 3, 6, 7];
        let order = stack(&rcv);
        assert_eq!(order.len(), 9);
        let pos: Vec<usize> = (0..9).map(|k| order.iter().position(|&o| o as usize == k).unwrap()).collect();
        for (k, &r) in rcv.iter().enumerate() {
            if r != NONE {
                assert!(pos[r as usize] < pos[k]);
            }
        }
    }
}
