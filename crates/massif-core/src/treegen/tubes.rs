//! A grown tree laid in a mod's pieces of wood by their shape ([`Tubes`]),
//! as a builder of the mod lays one by hand: the trunk as thin as theirs,
//! standing in one block's pillar or in four quarter logs round a corner,
//! stepping a block aside where the trunk leans; each limb a chain of
//! pieces of diagonal branch, each piece starting where the one before
//! ends and running on the way the limb runs, as thick; a spray of twigs
//! at each limb's end; and the leaves few, where the twigs gather, round
//! the sprays. A piece joined to nothing is left out, and its limb's rest
//! with it.

use super::*;
use crate::blockset::{Faced, Needles, Resolved, Tubes};

/// A branch thinner than this at its foot (in blocks, once the tree is
/// thinned to a hand-built one's) is twigs: leaves, not pieces. A thicker
/// one is laid in pieces out to its last block, as a builder of the mod
/// carries a limb out to the crown's edge.
const TWIG: f32 = 0.055;

/// How near two pieces' ends are to be joined.
const JOIN: f32 = 0.42;

/// A piece laid: its block, what it is and the ends of its tube.
#[derive(Clone)]
struct Put {
    block: String,
    kind: Kind,
    ends: [V; 2],
    /// Its radius (a column's half width).
    r: f32,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Trunk,
    Limb,
    Tip,
}

type Key = (i32, i32, i32);

/// The crown's shape, as a builder of the mod gives it: an egg round the
/// trunk from about a quarter of the height to the top, a third of the
/// height across. The limbs end at it, and the leaves fill it.
#[derive(Debug, Clone, Copy)]
struct Crown {
    c: [f32; 2],
    low: f32,
    top: f32,
    r: f32,
}

impl Crown {
    fn of(lines: &[Vec<(V, f32)>], broadleaf: bool) -> Crown {
        let c = lines.first().and_then(|l| l.first()).map_or([0.0; 2], |(v, _)| [v[0], v[1]]);
        let top = lines.iter().flatten().map(|(v, _)| v[2]).fold(1.0f32, f32::max);
        // (A pine's narrower: its limbs end in their needles.)
        Crown { c, low: top * 0.27, top, r: top * if broadleaf { 0.3 } else { 0.22 } + 1.0 }
    }

    /// How far out `v` is, 1 on the crown's surface (`grow` blocks wider
    /// all round).
    fn out(&self, v: V, grow: f32) -> f32 {
        let (mid, half) = ((self.low + self.top) / 2.0, (self.top - self.low) / 2.0 + 1.0 + grow);
        let r = self.r + grow;
        ((v[0] - self.c[0]).powi(2) + (v[1] - self.c[1]).powi(2)) / (r * r) + ((v[2] - mid) / half).powi(2)
    }
}

/// Lay the grown skeleton `sk` (its height `height`) in the pieces `t` of
/// the set `set`.
pub(super) fn lay(sk: &Skeleton, p: &TreeParams, height: f32, set: &Resolved, t: &Tubes, name: &str) -> ObjectDef {
    // Its branches' lines, from the trunk (branch 0) out.
    let mut by: HashMap<u32, Vec<&Segment>> = HashMap::new();
    for s in &sk.wood {
        by.entry(s.branch).or_default().push(s);
    }
    let mut ids: Vec<u32> = by.keys().copied().collect();
    ids.sort_unstable();
    let lines: Vec<Vec<(V, f32)>> = ids
        .iter()
        .map(|id| {
            let mut segs = by.remove(id).unwrap_or_default();
            segs.sort_by(|a, b| a.along.total_cmp(&b.along));
            let mut line: Vec<(V, f32)> = Vec::new();
            for s in &segs {
                if line.is_empty() {
                    line.push((s.a, s.ra));
                }
                line.push((s.b, s.rb));
            }
            line
        })
        .collect();
    // As thick as a hand-built tree of its height (an oak 17 high three
    // quarters of a block, on one block; one 30 high on four), measured
    // above the flare.
    let above = sk.trunk.iter().find(|(v, _)| v[2] >= 1.5).or(sk.trunk.first()).map_or(0.5, |&(_, r)| r).max(0.05);
    let thick = ((0.017 * height + 0.09) * (p.trunk / 2.0).clamp(0.7, 1.3)).clamp(0.12, 0.7);
    let k = thick / above;
    let lines: Vec<Vec<(V, f32)>> = lines.into_iter().map(|l| l.into_iter().map(|(v, r)| (v, r * k)).collect()).collect();
    // (Needles the set lays in pads, or leaves.)
    let kit = t.needles.iter().find(|n| n.leaves == p.leaves);
    let lines = straight(lines, p.seed, kit.is_none());
    let crown = Crown::of(&lines, kit.is_none());
    let mut put: HashMap<Key, Put> = HashMap::new();
    let mut twigs: HashMap<Key, f32> = HashMap::new();
    if let Some(first) = lines.first() {
        let samples = sampled(first);
        let stop = trunk(&samples, thick, height, kit.is_some(), p, t, &mut put);
        limb(&samples[stop.min(samples.len())..], &crown, p, t, &mut put, &mut twigs);
    }
    for line in lines.iter().skip(1) {
        limb(&sampled(line), &crown, p, t, &mut put, &mut twigs);
    }
    joined(&mut put);
    if let Some(kit) = kit {
        let pads = leaves(&put, &twigs, &crown, p, 0.65, false);
        let needles = needles(&put, &pads, &crown, p, kit);
        let all: Vec<Key> = needles.iter().map(|(k, _)| *k).collect();
        hide(&mut put, &all, t, true);
        prune(&mut put, &all, 3);
        let needles = cover(&put, needles, &crown, p, kit);
        let needles = trim(&mut put, needles, p, kit);
        return write(&put, &[], needles, p, set, name);
    }
    let leaves = leaves(&put, &twigs, &crown, p, 1.5, true);
    hide(&mut put, &leaves, t, false);
    prune(&mut put, &leaves, 1);
    write(&put, &leaves, Vec::new(), p, set, name)
}

/// The tree with its trunk straightened, as a builder of the mod stands
/// one: the trunk drawn three quarters of the way to the straight line
/// through it, and the rest of the tree moved with it at each height.
fn straight(lines: Vec<Vec<(V, f32)>>, seed: u64, broadleaf: bool) -> Vec<Vec<(V, f32)>> {
    let Some(trunk) = lines.first() else { return lines };
    // The standing part of the trunk.
    let mut stand: Vec<V> = Vec::new();
    for w in trunk.windows(2) {
        let d = sub(w[1].0, w[0].0);
        if len(d) > 1e-4 && d[2] / len(d) < 0.6 {
            break;
        }
        stand.push(w[0].0);
    }
    if stand.len() < 2 {
        return lines;
    }
    // The straight line through it, x and y against z.
    let n = stand.len() as f32;
    let mz = stand.iter().map(|v| v[2]).sum::<f32>() / n;
    let (mx, my) = (stand.iter().map(|v| v[0]).sum::<f32>() / n, stand.iter().map(|v| v[1]).sum::<f32>() / n);
    let vz = stand.iter().map(|v| (v[2] - mz).powi(2)).sum::<f32>().max(1e-4);
    let (bx, by) = (stand.iter().map(|v| (v[2] - mz) * (v[0] - mx)).sum::<f32>() / vz, stand.iter().map(|v| (v[2] - mz) * (v[1] - my)).sum::<f32>() / vz);
    // (And a broadleaf a slight lean of its own: no oak stands as a post.
    // A pine's trunk stands plumb, all the way onto its line: one column,
    // never a block aside.)
    let (az, lean) = (hash3(0, 0, 0, seed ^ 0x1EA2) * std::f32::consts::TAU, if broadleaf { 0.05 + 0.05 * hash3(0, 0, 1, seed ^ 0x1EA2) } else { 0.0 });
    let pull = if broadleaf { 0.7 } else { 1.0 };
    let (bx, by) = if broadleaf { (bx + lean * az.cos(), by + lean * az.sin()) } else { (0.0, 0.0) };
    // How far to move what is at height z.
    let (lo, hi) = (stand[0][2], stand[stand.len() - 1][2]);
    let shift = |z: f32| -> V {
        let z = z.clamp(lo, hi);
        let at = stand.windows(2).find(|w| w[0][2] <= z && z <= w[1][2]).map_or(stand[stand.len() - 1], |w| {
            let t = if (w[1][2] - w[0][2]).abs() < 1e-4 { 0.0 } else { (z - w[0][2]) / (w[1][2] - w[0][2]) };
            add(w[0], mul(sub(w[1], w[0]), t))
        });
        let line = [mx + bx * (z - mz), my + by * (z - mz), z];
        [(line[0] - at[0]) * pull, (line[1] - at[1]) * pull, 0.0]
    };
    lines.into_iter().map(|l| l.into_iter().map(|(v, r)| (add(v, shift(v[2])), r)).collect()).collect()
}

/// A line's points a fifth of a block apart.
fn sampled(line: &[(V, f32)]) -> Vec<(V, f32)> {
    let mut out: Vec<(V, f32)> = Vec::new();
    for w in line.windows(2) {
        let ((a, ra), (b, rb)) = (w[0], w[1]);
        let n = (len(sub(b, a)) / 0.2).ceil().max(1.0) as usize;
        for i in 0..n {
            let s = i as f32 / n as f32;
            out.push((add(a, mul(sub(b, a), s)), ra + (rb - ra) * s));
        }
    }
    if let Some(&last) = line.last() {
        out.push(last);
    }
    out
}

/// The trunk, from its foot up while it stands: a block of it at each
/// height, thinning up the tree, on one block as a builder of the mod
/// stands one, its lean taken by which corner of the block its quarter log
/// fills, and only now and then a block aside; `upright` (a pine's), one
/// column of pillars round the middle of its block, or of quarter logs
/// round one corner, all the way up. Where it stops standing (the sample
/// its line goes on from as a limb).
#[allow(clippy::too_many_arguments)]
fn trunk(samples: &[(V, f32)], thick: f32, height: f32, upright: bool, p: &TreeParams, t: &Tubes, put: &mut HashMap<Key, Put>) -> usize {
    if t.pillars.is_empty() || samples.is_empty() {
        return 0;
    }
    // The axis, smoothed over three blocks: a hand-built trunk does not
    // wander.
    let axis = |i: usize| {
        let z = samples[i].0[2];
        let near: Vec<V> = samples.iter().filter(|q| (q.0[2] - z).abs() <= 1.5).map(|q| q.0).collect();
        mul(near.iter().fold([0.0; 3], |a, &v| add(a, v)), 1.0 / near.len().max(1) as f32)
    };
    let mut level = -1;
    let mut stop = samples.len();
    let mut tile: Option<(i32, i32)> = None;
    // (The corner a trunk of four quarter logs stands round.)
    let mut vertex: Option<(i32, i32)> = None;
    let mut corner: Option<[i8; 2]> = None;
    let mut half: Option<f32> = None;
    // (How much of the line is left past each sample: its top ends in
    // twigs, not a bare post.)
    let mut left = vec![0.0f32; samples.len()];
    for j in (0..samples.len().saturating_sub(1)).rev() {
        left[j] = left[j + 1] + dist(samples[j].0, samples[j + 1].0);
    }
    for i in 0..samples.len() {
        let (c, r) = samples[i];
        if left[i] < 1.5 {
            stop = i;
            break;
        }
        // Standing: on the way up over the next block.
        let ahead = samples[(i + 5).min(samples.len() - 1)].0;
        let d = sub(ahead, c);
        if i + 1 < samples.len() && len(d) > 1e-3 && d[2] / len(d) < 0.6 {
            stop = i;
            break;
        }
        let z = c[2].floor() as i32;
        if z <= level {
            continue;
        }
        // (A hand-built trunk keeps its girth up into the crown.)
        let r = r.max(thick * (1.0 - 0.6 * (z as f32 / height).min(1.0)));
        if r < 0.05 {
            stop = i;
            break;
        }
        level = z;
        let c = axis(i);
        // A trunk thicker than one block (above its flare): four quarter
        // logs round a corner, and on up round it as it thins, to half a
        // block, with no step aside where it would show, under the crown.
        if !t.quarters.is_empty() && thick >= 0.42 && (r >= 0.2 || upright && vertex.is_some()) && (vertex.is_some() || tile.is_none()) {
            let (mut vx, mut vy) = vertex.unwrap_or((c[0].round() as i32, c[1].round() as i32));
            for (v, at) in [(c[0], &mut vx), (c[1], &mut vy)] {
                if (v - *at as f32).abs() > 0.65 {
                    *at += (v - *at as f32).signum() as i32;
                }
            }
            vertex = Some((vx, vy));
            quarters((vx, vy), z, r, half, p, t, put);
            (corner, half) = (None, Some(r.min(half.unwrap_or(r))));
            tile = Some((if c[0] < vx as f32 { vx - 1 } else { vx }, if c[1] < vy as f32 { vy - 1 } else { vy }));
            continue;
        }
        // A block aside only once the axis is well into the next.
        let (mut tx, mut ty) = tile.unwrap_or((c[0].floor() as i32, c[1].floor() as i32));
        for (v, at) in [(c[0], &mut tx), (c[1], &mut ty)] {
            let o = v - (*at as f32 + 0.5);
            if o.abs() > 0.65 {
                *at += o.signum() as i32;
            }
        }
        tile = Some((tx, ty));
        (corner, half) = column(c, (tx, ty), z, r, (corner, half), upright, p, t, put);
    }
    // (From the top of the last block it stands in.)
    samples.iter().position(|(v, _)| v[2] >= (level + 1) as f32).map_or(stop, |i| i.min(stop).max(1) - 1)
}

/// Four quarter logs at height `z` round the corner `v`, each about `r`
/// wide and none wider than the trunk `below`.
#[allow(clippy::too_many_arguments)]
fn quarters(v: (i32, i32), z: i32, r: f32, below: Option<f32>, p: &TreeParams, t: &Tubes, put: &mut HashMap<Key, Put>) {
    let (vx, vy) = v;
    let mut corners: Vec<[i8; 2]> = t.quarters.iter().map(|q| q.corner).collect();
    corners.sort_unstable();
    corners.dedup();
    for k in corners {
        let (x, y) = (if k[0] == 1 { vx - 1 } else { vx }, if k[1] == 1 { vy - 1 } else { vy });
        // (Each quarter a size of its own, now and then: a trunk with
        // ribs, not a square post.)
        let h = hash3(x, y, z, p.seed ^ 0x7B1);
        let want = if h < 0.3 { r * 0.7 } else if h > 0.85 { r * 1.4 } else { r };
        let want = want.min(below.unwrap_or(f32::INFINITY) * 1.4);
        let Some(q) = t.quarters.iter().filter(|q| q.corner == k).min_by(|a, b| (a.half - want).abs().total_cmp(&(b.half - want).abs())) else { continue };
        let at = [vx as f32, vy as f32, z as f32];
        let moss = q.mossy.as_ref().filter(|_| z < 3 && hash3(x, y, z, p.seed ^ 0x7B0) < 0.55 - 0.2 * z as f32);
        put.insert((x, y, z), Put { block: moss.unwrap_or(&q.block).clone(), kind: Kind::Trunk, ends: [at, add(at, [0.0, 0.0, 1.0])], r: r.max(q.half) });
    }
}

/// A block of the trunk at height `z` round the axis `c`, `r` thick, on the
/// block `tile`: the corner its quarter log fills, if one does, and its
/// half width (`was`, the block below's). It keeps the width and corner of
/// the block below unless the trunk leans or thins well away from them,
/// and never widens going up; `upright`, always a pillar round the middle.
#[allow(clippy::too_many_arguments)]
fn column(c: V, tile: (i32, i32), z: i32, r: f32, was: (Option<[i8; 2]>, Option<f32>), upright: bool, p: &TreeParams, t: &Tubes, put: &mut HashMap<Key, Put>) -> (Option<[i8; 2]>, Option<f32>) {
    let (was, below) = was;
    // (Over the foot's flare, its own width is no guide.)
    let below = if z == 1 { None } else { below };
    let width = |h: f32| if below.is_some_and(|b| h > b + 1e-3) { f32::INFINITY } else if below.is_some_and(|b| (h - b).abs() > 1e-3) { 0.15 } else { 0.0 };
    // Moss on the old wood near the foot.
    let mossy = |x: i32, y: i32, z: i32| z < 3 && hash3(x, y, z, p.seed ^ 0x7B0) < 0.55 - 0.2 * z as f32;
    let pick = |block: &String, moss: &Option<String>, x: i32, y: i32, z: i32| match moss {
        Some(m) if mossy(x, y, z) => m.clone(),
        _ => block.clone(),
    };
    // On one block: a pillar round its middle, or a quarter log filling
    // the corner the axis leans to, whichever stands most as the trunk.
    let (tx, ty) = tile;
    let o = [c[0] - tx as f32 - 0.5, c[1] - ty as f32 - 0.5];
    let columns = if z == 0 && !t.feet.is_empty() { &t.feet } else { &t.pillars };
    #[allow(clippy::type_complexity)]
    let mut best: Option<(f32, &str, &Option<String>, [f32; 2], f32, Option<[i8; 2]>)> = None;
    for col in columns {
        let cost = o[0].hypot(o[1]) + 2.0 * (col.half - r).abs() + width(col.half);
        if best.is_none_or(|b| cost < b.0) {
            best = Some((cost, &col.block, &col.mossy, [0.0, 0.0], col.half, None));
        }
    }
    if z > 0 && !upright {
        for q in &t.quarters {
            let off = [q.corner[0] as f32 * (0.5 - q.half / 2.0), q.corner[1] as f32 * (0.5 - q.half / 2.0)];
            let cost = (o[0] - off[0]).hypot(o[1] - off[1]) + 2.0 * (q.half / 2.0 - r).abs() + width(q.half / 2.0) + if was == Some(q.corner) { 0.0 } else { 0.12 };
            if best.is_none_or(|b| cost < b.0) {
                best = Some((cost, &q.block, &q.mossy, off, q.half / 2.0, Some(q.corner)));
            }
        }
    }
    let Some((_, block, moss, off, half, k)) = best else { return (None, below) };
    let at = [tx as f32 + 0.5 + off[0], ty as f32 + 0.5 + off[1], z as f32];
    let block = pick(&block.to_owned(), moss, tx, ty, z);
    put.insert((tx, ty, z), Put { block, kind: Kind::Trunk, ends: [at, add(at, [0.0, 0.0, 1.0])], r: half });
    // The foot spreads into the ground: small quarter logs against it on
    // two or three sides.
    if z == 0 && r >= 0.42 {
        for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let (x, y) = (tx + dx, ty + dy);
            let h = hash3(x, y, 0, p.seed ^ 0x7B2);
            if h > 0.65 || put.contains_key(&(x, y, 0)) {
                continue;
            }
            let side = if h < 0.25 { 0.25 } else { 0.125 };
            let k = [if dx != 0 { -dx as i8 } else if h < 0.4 { 1 } else { -1 }, if dy != 0 { -dy as i8 } else if h < 0.5 { 1 } else { -1 }];
            let Some(q) = t.quarters.iter().filter(|q| q.corner == k).min_by(|a, b| (a.half - side).abs().total_cmp(&(b.half - side).abs())) else { continue };
            let s = 0.5 - q.half / 2.0;
            let at = [x as f32 + 0.5 + k[0] as f32 * s, y as f32 + 0.5 + k[1] as f32 * s, 0.0];
            put.insert((x, y, 0), Put { block: pick(&q.block, &q.mossy, x, y, 0), kind: Kind::Trunk, ends: [at, add(at, [0.0, 0.0, 1.0])], r: q.half / 2.0 });
        }
    }
    (k, Some(half))
}

fn cell(v: V) -> Key {
    (v[0].floor() as i32, v[1].floor() as i32, v[2].floor() as i32)
}

/// One limb (its samples, from where it leaves its parent): a chain of
/// pieces, each starting where the one before ends; a spray of twigs past
/// the last; where its twigs gather.
fn limb<'a>(s: &[(V, f32)], crown: &Crown, p: &TreeParams, t: &'a Tubes, put: &mut HashMap<Key, Put>, twigs: &mut HashMap<Key, f32>) {
    if s.len() < 2 {
        return;
    }
    // Twigs: the thin of it, leaves.
    for w in s.windows(2) {
        if w[1].1 < TWIG {
            *twigs.entry(cell(w[1].0)).or_default() += 0.2;
        }
    }
    // Out of the wood it grows from (its first piece joins that one's
    // side).
    let mut i = 0;
    while i + 1 < s.len() && put.contains_key(&cell(s[i].0)) {
        i += 1;
    }
    // It grows from the piece of wood nearest its foot (none near: it is
    // twigs), its first piece starting within reach of its own line there.
    let from = s[i.saturating_sub(1)].0;
    let mut near: Option<(f32, Key)> = None;
    let c0 = cell(from);
    for dx in -1..=1 {
        for dy in -1..=1 {
            for dz in -1..=1 {
                let k = (c0.0 + dx, c0.1 + dy, c0.2 + dz);
                if let Some(q) = put.get(&k).filter(|q| q.kind != Kind::Tip) {
                    let d = off(from, q.ends) - q.r;
                    if near.is_none_or(|n| d < n.0) {
                        near = Some((d, k));
                    }
                }
            }
        }
    }
    let grows = near.filter(|n| n.0 < 0.8);
    let (mut base, mut port, reach) = match grows {
        Some((_, k)) => (k, from, 0.75),
        None => (c0, from, 0.0),
    };
    // (How much of the limb is left past each sample: its last block ends
    // in a spray, not a bare piece.)
    let mut left = vec![0.0f32; s.len()];
    for j in (0..s.len().saturating_sub(1)).rev() {
        left[j] = left[j + 1] + dist(s[j].0, s[j + 1].0);
    }
    let mut first = true;
    let mut last: Option<(Key, V)> = None;
    let limb = s[0].1 >= TWIG && grows.is_some();
    // (A limb that turns past where its last piece left it takes that
    // piece back and lays its block another way; if that fails too, the
    // piece goes back and the limb ends there. A few times a limb at most.)
    #[allow(clippy::type_complexity)]
    let mut undo: Option<(Key, Put, V, usize, Option<(Key, V)>, bool)> = None;
    #[allow(clippy::type_complexity)]
    let mut back: Option<(Key, V, usize, Option<(Key, V)>, bool)> = None;
    let mut banned: HashSet<Key> = HashSet::new();
    let mut retries = 0;
    let mut moved = false;
    // (A limb in wood to a block past the crown's shape: no lobe on a
    // stalk.)
    while limb && i + 1 < s.len() && left[i] > 1.0 && crown.out(s[i].0, 1.0) <= 1.0 {
        // The way on: toward the limb a little ahead, never back along it
        // (where the last piece's end overshot it).
        let tangent = norm(sub(s[(i + 4).min(s.len() - 1)].0, s[i].0));
        let ahead = (i..s.len()).find(|&j| dist(s[j].0, port) > 0.4 && dot(sub(s[j].0, port), tangent) > 0.0).unwrap_or(s.len() - 1);
        let dir = norm(add(norm(sub(s[ahead].0, port)), tangent));
        let r = s[i].1;
        let tol = if first { reach } else { JOIN };
        // (The limb from here on, to measure a piece's far end against.)
        let rest = &s[i..(i + 12).min(s.len())];
        // Of the free blocks round the last one, on the way on, the piece
        // that best carries the limb on from where the last ends.
        let here = last.map_or(base, |(c, _)| c);
        let mut pick: Option<(f32, &str, V, usize, f32, Key)> = None;
        let mut free = 0;
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let into = (here.0 + dx, here.1 + dy, here.2 + dz);
                    let o = [into.0 as f32, into.1 as f32, into.2 as f32];
                    let toward = dot(sub(add(o, [0.5; 3]), port), dir);
                    if into == here || toward <= 0.0 || put.contains_key(&into) || banned.contains(&into) {
                        continue;
                    }
                    free += 1;
                    let mut weigh = |a: V, b: V, pr: f32, block: &'a str| {
                        if let Some((cost, far, k)) = fit(o, (a, b, pr), port, dir, tol, rest, r)
                            && pick.is_none_or(|x| cost < x.0)
                        {
                            pick = Some((cost, block, far, k, pr, into));
                        }
                    };
                    for piece in &t.pieces {
                        weigh(piece.a, piece.b, piece.r, &piece.block);
                    }
                    // A limb standing up: a pillar.
                    if dir[2].abs() > 0.8 {
                        for pillar in &t.pillars {
                            weigh([0.5, 0.5, 0.0], [0.5, 0.5, 1.0], pillar.half, &pillar.block);
                        }
                    }
                }
            }
        }
        // (A limb that leaves through other wood: from the block it leaves
        // by.)
        if free == 0 && first && !moved && cell(port) != base && put.get(&cell(port)).is_some_and(|q| q.kind != Kind::Tip) {
            (base, moved) = (cell(port), true);
            continue;
        }
        if free == 0 {
            break;
        }
        if pick.is_none() {
            if let Some((c, q, p1, i1, l1, f1)) = undo.take() {
                // (The other way failed too: the piece back.)
                put.insert(c, q);
                (port, i, last, first) = (p1, i1, l1, f1);
            } else if retries < 4
                && let Some((c, p0, i0, l0, f0)) = back.take()
                && let Some(q) = put.remove(&c)
            {
                undo = Some((c, q, port, i, last, first));
                banned.insert(c);
                (port, i, last, first) = (p0, i0, l0, f0);
                retries += 1;
                continue;
            }
        }
        let Some((_, block, far, k, pr, into)) = pick else {
            break;
        };
        back = Some((into, port, i, last, first));
        undo = None;
        put.insert(into, Put { block: block.to_owned(), kind: Kind::Limb, ends: [port, far], r: pr });
        last = Some((into, dir));
        port = far;
        i = (i + k).max(i + 1);
        first = false;
    }
    // The rest is twigs.
    for q in &s[i.min(s.len())..] {
        *twigs.entry(cell(q.0)).or_default() += 0.2;
    }
    match last {
        // A spray of twigs past its end, the way it reaches.
        Some((c, dir)) => {
            let mut next = cell(add(port, mul(dir, 0.3)));
            if next == c {
                next = cell(add(port, mul(dir, 0.7)));
            }
            if next != c {
                spray(next, port, dir, p, t, put);
            }
        }
        // Twigs straight from the wood: a spray where they leave it.
        None if i > 0 && s.len() > 4 => {
            let dir = norm(sub(s[(i + 3).min(s.len() - 1)].0, s[i - 1].0));
            spray(cell(s[i].0), s[i - 1].0, dir, p, t, put);
        }
        None => {}
    }
}

/// A spray of twigs in the block `at`, from `port` on the wood it grows
/// from, reaching `dir`: of the sprays that reach most that way, one. None
/// where the block is taken or beside another spray.
fn spray(at: Key, port: V, dir: V, p: &TreeParams, t: &Tubes, put: &mut HashMap<Key, Put>) {
    if t.tips.is_empty() || put.contains_key(&at) {
        return;
    }
    let near = (-1..=1).any(|dx| (-1..=1).any(|dy| (-1..=1).any(|dz| put.get(&(at.0 + dx, at.1 + dy, at.2 + dz)).is_some_and(|q| q.kind == Kind::Tip))));
    if near {
        return;
    }
    let flat = norm([dir[0], dir[1], 0.0]);
    let h = hash3(at.0, at.1, at.2, p.seed ^ 0x71B);
    let mut ranked: Vec<(f32, &str)> = t.tips.iter().map(|tip| (dot(norm([tip.reach[0], tip.reach[1], 0.0]), flat), tip.block.as_str())).collect();
    ranked.sort_by(|x, y| y.0.total_cmp(&x.0));
    let close: Vec<&(f32, &str)> = ranked.iter().filter(|x| x.0 > ranked[0].0 - 0.15).collect();
    let pick = close[(h * close.len() as f32) as usize % close.len()].1;
    put.insert(at, Put { block: pick.to_owned(), kind: Kind::Tip, ends: [port, port], r: 0.1 });
}

/// How well a piece's tube (`piece`: its ends in its block at `o`, its
/// radius) carries a limb `r` thick on from `port`, going `dir`, along
/// `rest`: its cost, its far end and how far along `rest` that is; none if
/// it does not start at `port` (within `tol`) or does not follow the limb.
fn fit(o: V, piece: (V, V, f32), port: V, dir: V, tol: f32, rest: &[(V, f32)], r: f32) -> Option<(f32, V, usize)> {
    let (a, b, pr) = piece;
    let (a, b) = (add(o, a), add(o, b));
    let (near, far) = if dist(a, port) <= dist(b, port) { (a, b) } else { (b, a) };
    let gap = dist(near, port);
    if gap > tol || dot(sub(far, port), dir) < 0.3 {
        return None;
    }
    let (k, dev) = rest.iter().enumerate().map(|(k, q)| (k, dist(q.0, far))).min_by(|x, y| x.1.total_cmp(&y.1))?;
    if dev > 0.8 {
        return None;
    }
    Some((dev + gap * 0.8 + (pr - r).abs() * 1.5, far, k))
}

fn len(v: V) -> f32 {
    dot(v, v).sqrt()
}

fn dist(a: V, b: V) -> f32 {
    len(sub(a, b))
}

/// The point of the segment `ends` nearest `v`.
fn foot(v: V, [a, b]: [V; 2]) -> V {
    let d = sub(b, a);
    let l = dot(d, d);
    let t = if l < 1e-6 { 0.0 } else { (dot(sub(v, a), d) / l).clamp(0.0, 1.0) };
    add(a, mul(d, t))
}

/// How far `v` is from the segment `ends`.
fn off(v: V, ends: [V; 2]) -> f32 {
    dist(v, foot(v, ends))
}

/// Whether two pieces touch: an end of one at the other's tube.
fn touch(a: &Put, b: &Put) -> bool {
    a.ends.iter().any(|&e| off(e, b.ends) <= b.r + JOIN) || b.ends.iter().any(|&e| off(e, a.ends) <= a.r + JOIN)
}

/// Keep only the pieces joined to the trunk, piece to piece.
fn joined(put: &mut HashMap<Key, Put>) {
    let mut seen: HashSet<Key> = HashSet::new();
    let mut roots: Vec<Key> = put.iter().filter(|(_, q)| q.kind == Kind::Trunk).map(|(&k, _)| k).collect();
    roots.sort_unstable();
    let mut queue: VecDeque<Key> = roots.into_iter().collect();
    seen.extend(queue.iter().copied());
    while let Some(k) = queue.pop_front() {
        let (x, y, z) = k;
        // (Two blocks round: a piece's end reaches past its block.)
        for dx in -2..=2 {
            for dy in -2..=2 {
                for dz in -2..=2 {
                    let n = (x + dx, y + dy, z + dz);
                    if !seen.contains(&n) && put.get(&n).is_some_and(|b| touch(&put[&k], b)) {
                        seen.insert(n);
                        queue.push_back(n);
                    }
                }
            }
        }
    }
    put.retain(|k, _| seen.contains(k));
}

/// The leaves, as a builder of the mod lays them: each against the wood
/// (the sprays most, then the limbs, the trunk from a fifth of its
/// height), most where the twigs gather, never two face to face but
/// touching at their edges, each leaf's model reaching a block round it:
/// about half as many again as the wood. Then the crown's hollows, a block
/// further from the wood among leaves all round, so that it stands as one
/// mass.
#[allow(clippy::too_many_arguments)]
fn leaves(put: &HashMap<Key, Put>, twigs: &HashMap<Key, f32>, crown: &Crown, p: &TreeParams, per: f32, broadleaf: bool) -> Vec<Key> {
    if p.leaf_density <= 0.0 {
        return Vec::new();
    }
    let low = crown.low.round() as i32;
    let mut score: HashMap<Key, f32> = HashMap::new();
    for (&(x, y, z), q) in put {
        let w = match q.kind {
            Kind::Tip => 1.0,
            // (A broadleaf's main limbs show where they leave the trunk; a
            // pine's are needles all along.)
            Kind::Limb if broadleaf && q.r >= 0.17 && z < low + 4 => 0.2,
            Kind::Limb => 0.8,
            Kind::Trunk if z >= low + 3 || !broadleaf && z >= low => 0.6,
            Kind::Trunk if z >= low => 0.25,
            Kind::Trunk => continue,
        };
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let n = (x + dx, y + dy, z + dz);
                    if !put.contains_key(&n) {
                        *score.entry(n).or_default() += w;
                    }
                }
            }
        }
    }
    for (k, w) in twigs {
        if let Some(s) = score.get_mut(k) {
            *s += w.min(1.5) * 0.5;
        }
    }
    let centre = |k: Key| [k.0 as f32 + 0.5, k.1 as f32 + 0.5, k.2 as f32 + 0.5];
    // (Most within the crown's shape.)
    let shaped = |k: Key, s: f32| if crown.out(centre(k), 0.0) <= 1.0 { s + 0.2 } else { s * 0.5 };
    // (Notches between the clumps, and here and there the sky through.)
    let notch = |k: Key| broadleaf && vnoise(k.0 as f32 * 0.38, k.1 as f32 * 0.38, k.2 as f32 * 0.38, p.seed ^ 0x40C) < 0.34;
    let mut spots: Vec<(f32, Key)> = score.into_iter().filter(|(k, s)| k.2 >= low && (*s >= 1.8 || !notch(*k))).map(|(k, s)| (shaped(k, s) + hash3(k.0, k.1, k.2, p.seed ^ 0x1EA) * 0.4, k)).collect();
    spots.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let want = (put.len() as f32 * per * (p.leaf_density / 0.7).clamp(0.4, 1.6)).round() as usize;
    // (A pine's pads, about three a block of its height, however long its
    // limbs.)
    let want = if broadleaf { want } else { want.min((crown.top * 2.8) as usize) };
    let mut taken: HashSet<Key> = HashSet::new();
    let alone = |taken: &HashSet<Key>, k: Key| !SIDES.iter().any(|&(dx, dy, dz)| taken.contains(&(k.0 + dx, k.1 + dy, k.2 + dz)));
    for (_, k) in spots {
        if taken.len() >= want {
            break;
        }
        if alone(&taken, k) {
            taken.insert(k);
        }
    }
    // The hollows: free blocks within the crown's shape with leaves or
    // wood on many sides round them.
    let mut hollows: Vec<(usize, Key)> = Vec::new();
    for &(x, y, z) in taken.iter().chain(put.keys()) {
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    let k = (x + dx, y + dy, z + dz);
                    if put.contains_key(&k) || taken.contains(&k) || k.2 < low || crown.out(centre(k), 0.0) > 1.0 {
                        continue;
                    }
                    let round = (-1..=1).flat_map(|a| (-1..=1).flat_map(move |b| (-1..=1).map(move |c| (a, b, c)))).filter(|&(a, b, c)| taken.contains(&(k.0 + a, k.1 + b, k.2 + c)) || put.contains_key(&(k.0 + a, k.1 + b, k.2 + c))).count();
                    if round >= 8 && !notch(k) {
                        hollows.push((round, k));
                    }
                }
            }
        }
    }
    hollows.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    hollows.dedup_by_key(|h| h.1);
    for (_, k) in hollows {
        if taken.len() >= want + want / 8 {
            break;
        }
        if alone(&taken, k) {
            taken.insert(k);
        }
    }
    let mut out: Vec<Key> = taken.into_iter().collect();
    out.sort_unstable();
    out
}

/// The needles of a pine, as a builder of the mod lays them, at the
/// leaves' blocks `pads`: a clump in each (over the top, its tip), and
/// round it, facing out from the trunk, a rim or twigs hanging under it
/// and needles standing up beside it.
fn needles(put: &HashMap<Key, Put>, pads: &[Key], crown: &Crown, p: &TreeParams, kit: &Needles) -> Vec<(Key, String)> {
    let pick = |v: &[String], k: Key, salt: u64| (!v.is_empty()).then(|| v[(hash3(k.0, k.1, k.2, p.seed ^ salt) * v.len() as f32) as usize % v.len()].clone());
    let faced = |v: &[Faced], o: [i8; 2], k: Key, salt: u64| {
        let fit: Vec<&Faced> = v.iter().filter(|f| f.out == o).collect();
        (!fit.is_empty()).then(|| fit[(hash3(k.0, k.1, k.2, p.seed ^ salt) * fit.len() as f32) as usize % fit.len()].block.clone())
    };
    let padded: HashSet<Key> = pads.iter().copied().collect();
    let top = pads.iter().map(|k| k.2).max().unwrap_or(0);
    let mut out: HashMap<Key, String> = HashMap::new();
    for &k in pads {
        let over = (k.0, k.1, k.2 + 1);
        let clump = if k.2 >= top - 1 && !padded.contains(&over) && !put.contains_key(&over) { pick(&kit.top, k, 0x70A) } else { pick(&kit.pad, k, 0x70B) };
        if let Some(b) = clump {
            out.insert(k, b);
        }
    }
    let free = |k: Key, out: &HashMap<Key, String>| !put.contains_key(&k) && !padded.contains(&k) && !out.contains_key(&k);
    for &k in pads {
        // (Out from the trunk, on the nearer of the four sides.)
        let (dx, dy) = (k.0 as f32 + 0.5 - crown.c[0], k.1 as f32 + 0.5 - crown.c[1]);
        let o: [i8; 2] = if dx.abs() >= dy.abs() { [dx.signum() as i8, 0] } else { [0, dy.signum() as i8] };
        let h = hash3(k.0, k.1, k.2, p.seed ^ 0x70C);
        let under = (k.0, k.1, k.2 - 1);
        if free(under, &out) && h < 0.5 {
            let b = if h < 0.3 { faced(&kit.rim, o, under, 0x70D) } else { faced(&kit.under, o, under, 0x70E) };
            if let Some(b) = b {
                out.insert(under, b);
            }
        }
        let side = (k.0 + o[0] as i32, k.1 + o[1] as i32, k.2);
        if free(side, &out) && hash3(side.0, side.1, side.2, p.seed ^ 0x70F) < 0.3
            && let Some(b) = faced(&kit.up, o, side, 0x710)
        {
            out.insert(side, b);
        }
    }
    let mut out: Vec<(Key, String)> = out.into_iter().collect();
    out.sort_unstable();
    out
}

/// A pine's needles once its bare wood is taken off: a clump over each
/// spray and over the wood near the top, and a tuft beyond and over each
/// limb's end, so that no cut end of a limb shows; none more than two
/// blocks from the wood.
fn cover(put: &HashMap<Key, Put>, needles: Vec<(Key, String)>, crown: &Crown, p: &TreeParams, kit: &Needles) -> Vec<(Key, String)> {
    let mut out: HashMap<Key, String> = needles.into_iter().collect();
    let top = put.keys().map(|k| k.2).max().unwrap_or(0);
    let mut over: Vec<Key> = put.iter().filter(|(k, q)| q.kind == Kind::Tip || q.kind == Kind::Limb && k.2 >= top - 2).map(|(&(x, y, z), _)| (x, y, z + 1)).collect();
    let wood = |k: Key| (-1..=1).flat_map(|a| (-1..=1).flat_map(move |b| (-1..=1).map(move |c| (k.0 + a, k.1 + b, k.2 + c)))).filter(|n| *n != k && put.contains_key(n)).count();
    for (&(x, y, z), q) in put {
        if q.kind != Kind::Limb || wood((x, y, z)) > 1 {
            continue;
        }
        let (dx, dy) = (x as f32 + 0.5 - crown.c[0], y as f32 + 0.5 - crown.c[1]);
        let (sx, sy) = if dx.abs() >= dy.abs() { (dx.signum() as i32, 0) } else { (0, dy.signum() as i32) };
        over.extend([(x + sx, y + sy, z), (x + sx, y + sy, z + 1), (x, y, z + 1)]);
    }
    over.sort_unstable();
    for k in over {
        if !put.contains_key(&k) && !out.contains_key(&k) && !kit.pad.is_empty() {
            out.insert(k, kit.pad[(hash3(k.0, k.1, k.2, p.seed ^ 0x711) * kit.pad.len() as f32) as usize % kit.pad.len()].clone());
        }
    }
    let near = |k: &Key| (-2..=2).any(|a| (-2..=2).any(|b| (-2..=2).any(|c| put.contains_key(&(k.0 + a, k.1 + b, k.2 + c)))));
    let mut out: Vec<(Key, String)> = out.into_iter().filter(|(k, _)| near(k)).collect();
    out.sort_unstable();
    out
}

/// A pine's last word on its wood. Each limb, followed piece by piece from
/// where the last one ends, loses its end while that end has fewer than
/// three needles round it, so that no limb ends bare (the end and the
/// piece before it with no needle within a block go first); the trunk and
/// whatever else rises to the top needles stops under them, a clump on
/// the trunk's top; and needles left more than two blocks from the wood go.
fn trim(put: &mut HashMap<Key, Put>, needles: Vec<(Key, String)>, p: &TreeParams, kit: &Needles) -> Vec<(Key, String)> {
    let mut out: HashMap<Key, String> = needles.into_iter().collect();
    let at = |v: V| ((v[0] * 64.0).round() as i32, (v[1] * 64.0).round() as i32, (v[2] * 64.0).round() as i32);
    let round = |k: Key| (-1..=1).flat_map(move |a| (-1..=1).flat_map(move |b| (-1..=1).map(move |c| (k.0 + a, k.1 + b, k.2 + c)))).filter(move |&n| n != k);
    for _ in 0..24 {
        // (Where each piece of a limb or spray starts: a limb piece that
        // nothing starts from is the limb's end, as a spray always is.)
        let starts: HashSet<(i32, i32, i32)> = put.values().filter(|w| w.kind != Kind::Trunk).map(|w| at(w.ends[0])).collect();
        let bare: Vec<Key> = put.iter().filter(|(_, w)| w.kind == Kind::Tip || w.kind == Kind::Limb && !starts.contains(&at(w.ends[1]))).filter(|&(&k, _)| round(k).filter(|n| out.contains_key(n)).count() < 3).map(|(&k, _)| k).collect();
        if bare.is_empty() {
            break;
        }
        for k in bare {
            put.remove(&k);
        }
    }
    if let Some(top) = out.keys().map(|k| k.2).max() {
        put.retain(|k, _| k.2 < top);
    }
    // (And the block past each limb's end in needles, so that its cut end
    // never shows: a limb ends in its needles.)
    let starts: HashSet<(i32, i32, i32)> = put.values().filter(|w| w.kind != Kind::Trunk).map(|w| at(w.ends[0])).collect();
    let mut caps: Vec<Key> = Vec::new();
    for (&k, w) in put.iter() {
        if w.kind != Kind::Limb || starts.contains(&at(w.ends[1])) {
            continue;
        }
        let d = sub(w.ends[1], w.ends[0]);
        if len(d) < 1e-4 {
            continue;
        }
        let d = norm(d);
        let past = [0.35, 0.7, 1.05].into_iter().map(|s| cell(add(w.ends[1], mul(d, s)))).find(|&c| c != k);
        if let Some(c) = past.filter(|c| !put.contains_key(c) && !out.contains_key(c)) {
            caps.push(c);
        }
    }
    caps.sort_unstable();
    for c in caps {
        if !kit.pad.is_empty() {
            out.insert(c, kit.pad[(hash3(c.0, c.1, c.2, p.seed ^ 0x712) * kit.pad.len() as f32) as usize % kit.pad.len()].clone());
        }
    }
    let near = |k: &Key| (-2..=2).any(|a| (-2..=2).any(|b| (-2..=2).any(|c| put.contains_key(&(k.0 + a, k.1 + b, k.2 + c)))));
    out.retain(|k, _| near(k));
    if let Some((&(x, y, z), _)) = put.iter().filter(|(_, w)| w.kind == Kind::Trunk).max_by_key(|(k, _)| k.2)
        && !out.contains_key(&(x, y, z + 1))
    {
        let blocks = if kit.top.is_empty() { &kit.pad } else { &kit.top };
        if !blocks.is_empty() {
            out.insert((x, y, z + 1), blocks[(hash3(x, y, z + 1, p.seed ^ 0x70C) * blocks.len() as f32) as usize % blocks.len()].clone());
        }
    }
    let mut out: Vec<(Key, String)> = out.into_iter().collect();
    out.sort_unstable();
    out
}

/// Take off the bare ends of limbs, with fewer than `need` leaves round
/// them: a builder of the mod ends each limb in leaves (a pine's in its
/// needles).
fn prune(put: &mut HashMap<Key, Put>, foliage: &[Key], need: usize) {
    let leafy: HashSet<Key> = foliage.iter().copied().collect();
    let round = |k: Key| (-1..=1).flat_map(move |a| (-1..=1).flat_map(move |b| (-1..=1).map(move |c| (k.0 + a, k.1 + b, k.2 + c)))).filter(move |&n| n != k);
    for _ in 0..12 {
        // (Beside the trunk, it counts as one piece, however many blocks of
        // it are round.)
        let held = |k: Key| round(k).filter(|n| put.get(n).is_some_and(|q| q.kind != Kind::Trunk)).count() + usize::from(round(k).any(|n| put.get(&n).is_some_and(|q| q.kind == Kind::Trunk)));
        let bare: Vec<Key> = put.iter().filter(|&(&k, q)| q.kind == Kind::Limb && held(k) <= 1 && round(k).filter(|n| leafy.contains(n)).count() < need).map(|(&k, _)| k).collect();
        if bare.is_empty() {
            break;
        }
        for k in bare {
            put.remove(&k);
        }
    }
}

/// Take off the sprays of twigs the leaves do not hide (fewer than three
/// round them): a builder of the mod never leaves bare twigs sticking out
/// of the crown.
fn hide(put: &mut HashMap<Key, Put>, leaves: &[Key], t: &Tubes, needles: bool) {
    let leafy: HashSet<Key> = leaves.iter().copied().collect();
    let reach: HashMap<&str, [f32; 2]> = t.tips.iter().map(|tip| (tip.block.as_str(), tip.reach)).collect();
    put.retain(|&(x, y, z), q| {
        if q.kind != Kind::Tip {
            return true;
        }
        let r = reach.get(q.block.as_str()).copied().unwrap_or([0.0, 0.0]);
        let s = r.map(|v| if v.abs() > 0.15 { v.signum() as i32 } else { 0 });
        let round: Vec<(i32, i32, i32)> = (-1..=1).flat_map(|a| (-1..=1).flat_map(move |b| (-1..=1).map(move |c| (a, b, c)))).filter(|&(a, b, c)| leafy.contains(&(x + a, y + b, z + c))).collect();
        // (Round it, on the side it reaches to, and over it: among needles,
        // more of them.)
        let (most, over) = if needles { (4, 0) } else { (3, 0) };
        round.len() >= most && (s == [0, 0] || round.iter().filter(|&&(a, b, _)| a * s[0] + b * s[1] > 0).count() >= 2) && round.iter().any(|&(_, _, c)| c >= over)
    });
}

/// The object: the pieces, and the leaves with their distance from wood.
fn write(put: &HashMap<Key, Put>, leaves: &[Key], more: Vec<(Key, String)>, p: &TreeParams, set: &Resolved, name: &str) -> ObjectDef {
    let leafy: HashSet<Key> = leaves.iter().copied().collect();
    // How far each leaf is from wood, through leaves, as the game counts.
    let mut dist: HashMap<Key, u8> = HashMap::new();
    let mut queue: VecDeque<Key> = VecDeque::new();
    for &k in leaves {
        if SIDES.iter().any(|&(dx, dy, dz)| put.contains_key(&(k.0 + dx, k.1 + dy, k.2 + dz))) {
            dist.insert(k, 1);
            queue.push_back(k);
        }
    }
    while let Some(k) = queue.pop_front() {
        let d = dist[&k];
        for &(dx, dy, dz) in &SIDES {
            let n = (k.0 + dx, k.1 + dy, k.2 + dz);
            if leafy.contains(&n) && !dist.contains_key(&n) {
                dist.insert(n, (d + 1).min(7));
                queue.push_back(n);
            }
        }
    }
    let mut states: Vec<(Key, String)> = put.iter().map(|(&k, q)| (k, q.block.clone())).collect();
    for &k in leaves {
        let mut cell = Cell { distance: dist.get(&k).copied().unwrap_or(7), ..Cell::default() };
        if p.foliage != 0.0 && vnoise(k.0 as f32 * 0.3, k.1 as f32 * 0.3, k.2 as f32 * 0.3, p.seed ^ 0x70E) < p.foliage.abs() * 0.9 {
            cell.tone = p.foliage.signum() as i8;
        }
        let beside = |_: usize| None;
        if let Some(s) = set.state(Role::Leaves, cell, &beside, false) {
            states.push((k, s));
        }
    }
    states.extend(more);
    let reach = states.iter().map(|((x, y, _), _)| x.abs().max(y.abs())).max().unwrap_or(0);
    let depth = -states.iter().map(|((_, _, z), _)| *z).min().unwrap_or(0).min(0);
    let height = states.iter().map(|((_, _, z), _)| z + 1 + depth).max().unwrap_or(1).max(1);
    let width = 2 * reach + 1;
    let mut palette = vec!["minecraft:air".to_owned()];
    let mut index: HashMap<String, u16> = HashMap::new();
    let mut data = vec![0u16; (width * width * height) as usize];
    states.sort_unstable();
    for ((x, y, z), s) in states {
        let n = *index.entry(s.clone()).or_insert_with(|| {
            palette.push(s);
            (palette.len() - 1) as u16
        });
        let (bx, bz, by) = ((x + reach) as usize, (y + reach) as usize, (z + depth) as usize);
        data[bx + bz * width as usize + by * (width * width) as usize] = n;
    }
    let mut def = ObjectDef::new(name, [width as u16, height as u16, width as u16], palette, data);
    def.anchor = [reach as u16, depth as u16, reach as u16];
    def.source = SOURCE.to_owned();
    def
}

#[cfg(test)]
mod tests {
    use super::*;

    fn conquest() -> BlockSet {
        serde_json::from_str(include_str!("../../../massif-app/assets/workshop/conquest_trees.json")).unwrap()
    }

    /// The trees the Conquest boards compare with hand-built ones: oaks and
    /// Scots pines, their heights and seeds, and the blocks of a hand-built
    /// one of the species.
    fn compared() -> Vec<(TreeParams, usize)> {
        let set = conquest();
        let at = |preset: TreePreset, wood: &str, leaves: &str, height: f32, seed: u64| TreeParams { engine: Engine::Growth, block_set: Some(Box::new(set.clone())), height, seed, wood: wood.into(), leaves: leaves.into(), ..preset.params_at(TreeScale::Grand) };
        // (By hand, the oaks 226 and 152 blocks, the pines 151 and 128.)
        vec![(at(TreePreset::Oak, "oak", "oak", 17.0, 1), 189), (at(TreePreset::Oak, "oak", "oak", 16.0, 2), 189), (at(TreePreset::Pine, "orange_pine", "conquest:pine_needles", 17.0, 1), 140), (at(TreePreset::Pine, "orange_pine", "conquest:pine_needles", 18.0, 2), 140)]
    }

    fn cells(def: &ObjectDef) -> Vec<((i32, i32, i32), &str)> {
        let [w, h, l] = def.size.map(|v| v as usize);
        let mut out = Vec::new();
        for y in 0..h {
            for z in 0..l {
                for x in 0..w {
                    let b = def.blocks[x + z * w + y * w * l] as usize;
                    if b != 0 {
                        out.push(((x as i32, z as i32, y as i32), def.palette[b].as_str()));
                    }
                }
            }
        }
        out
    }

    /// Every piece of wood of a Conquest tree hangs from its trunk: none
    /// floats, a block or two from the next at most, as a piece's end
    /// reaches past its block.
    #[test]
    fn conquest_trees_hang_from_their_trunk() {
        for (p, _) in compared() {
            let def = grow(&p, "tree");
            let wood: HashSet<Key> = cells(&def).into_iter().filter(|(_, b)| !b.contains("leaves") && !b.contains("needles") && !b.contains("underbranches")).map(|(k, _)| k).collect();
            let foot = def.anchor[1] as i32;
            let mut seen: HashSet<Key> = wood.iter().copied().filter(|k| k.2 == foot).collect();
            assert!(!seen.is_empty(), "{} {}: no foot", p.wood, p.seed);
            let mut queue: Vec<Key> = seen.iter().copied().collect();
            while let Some(k) = queue.pop() {
                for dx in -2..=2 {
                    for dy in -2..=2 {
                        for dz in -2..=2 {
                            let n = (k.0 + dx, k.1 + dy, k.2 + dz);
                            if wood.contains(&n) && seen.insert(n) {
                                queue.push(n);
                            }
                        }
                    }
                }
            }
            assert_eq!(seen.len(), wood.len(), "{} {}: {} of {} pieces float", p.wood, p.seed, wood.len() - seen.len(), wood.len());
        }
    }

    /// A Conquest pine's trunk stands as one column: from its foot up, its
    /// pillars on the one block over its stump, none a block aside nor in a
    /// corner of its block.
    #[test]
    fn a_conquest_pines_trunk_is_one_column() {
        for (p, _) in compared().into_iter().filter(|(p, _)| p.wood == "orange_pine") {
            let def = grow(&p, "tree");
            let cells = cells(&def);
            let foot = cells.iter().find(|(k, b)| k.2 == 0 && b.contains("_log_stump")).map(|(k, _)| (k.0, k.1)).expect("a stump");
            let trunk: Vec<&((i32, i32, i32), &str)> = cells.iter().filter(|(k, b)| k.2 > 0 && (b.contains("_log_pillar") || b.contains("_log_vertical_quarter")) && (k.0 - foot.0).abs() <= 1 && (k.1 - foot.1).abs() <= 1).collect();
            let top = trunk.iter().filter(|(k, _)| (k.0, k.1) == foot).map(|(k, _)| k.2).max().unwrap_or(0);
            assert!(top >= 8, "{} {}: a trunk {top} high", p.wood, p.seed);
            for z in 1..=top {
                let here: Vec<&&((i32, i32, i32), &str)> = trunk.iter().filter(|(k, _)| k.2 == z).collect();
                assert!(here.len() == 1 && (here[0].0.0, here[0].0.1) == foot && here[0].1.contains("_log_pillar"), "{} {}: at {z}, {here:?}", p.wood, p.seed);
            }
        }
    }

    /// A Conquest oak or pine takes about the blocks a builder of the mod
    /// lays for one of its height: within a third or so of the hand-built
    /// trees of its species.
    #[test]
    fn conquest_trees_take_a_hand_built_trees_blocks() {
        for (p, hand) in compared() {
            let n = grow(&p, "tree").blocks.iter().filter(|&&b| b != 0).count();
            let ours = n as f32 / hand as f32;
            assert!((0.65..=1.45).contains(&ours), "{} {}: {n} blocks against {hand} by hand", p.wood, p.seed);
        }
    }

    /// The pieces change nothing but the grown trees of the woods that have
    /// them: trees by the rules, and grown ones of a wood without them, come
    /// out block for block as without the pieces.
    #[test]
    fn trees_without_the_pieces_stay_the_same() {
        let with = conquest();
        let without = BlockSet { tubes: None, ..with.clone() };
        for (preset, engine, wood, leaves) in [(TreePreset::Oak, Engine::Rules, "oak", "oak"), (TreePreset::Pine, Engine::Rules, "orange_pine", "conquest:pine_needles"), (TreePreset::Spruce, Engine::Growth, "norway_spruce", "conquest:dark_spruce_needles"), (TreePreset::Birch, Engine::Growth, "dark_oak", "birch")] {
            for seed in 1..3 {
                let at = |set: &BlockSet| TreeParams { engine, block_set: Some(Box::new(set.clone())), seed, wood: wood.into(), leaves: leaves.into(), ..preset.params_at(TreeScale::Grand) };
                let (a, b) = (grow(&at(&with), "tree"), grow(&at(&without), "tree"));
                assert_eq!((a.size, &a.palette, &a.blocks), (b.size, &b.palette, &b.blocks), "{wood} {engine:?} {seed}");
            }
        }
    }
}
