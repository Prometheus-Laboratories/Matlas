//! The Growth engine: a tree grown towards the light rather than laid by
//! rules, after the methods of plant modelling.
//!
//! - The crown is an envelope of the species' shape, lobed and set a little
//!   off the trunk's line, filled with points of open space. Buds grow
//!   towards the points near them and take them as they come (space
//!   colonisation: Runions, Lane and Prusinkiewicz, 2007), so that the
//!   branches share the space between them, leave gaps, and never repeat.
//! - Each shoot keeps on its way, turns to the sun, sags under gravity,
//!   bends downwind and wanders as crooked as the species' wood.
//! - Each piece of wood is as thick as the twigs it carries make it (the
//!   pipe model: rⁿ = Σ r_childⁿ), from the foot of the trunk to the twigs.
//! - The leaves grow in small tufts along the last shoots. Each tuft casts
//!   a cone of shade below it, and one too deep in the shade of the others
//!   does not grow (shadow propagation: Palubicki et al., 2009): the crown
//!   is a shell, its limbs showing within.
//! - A conifer's tufts are flat pads of needles, and a trunk keeps the
//!   stubs of the limbs it shed under its crown.

use super::*;

/// A bud's way: where it grew, from which, which way, and later how thick.
struct Node {
    pos: V,
    parent: usize,
    dir: V,
    kids: Vec<usize>,
    r: f32,
    /// On the trunk or its leader: it takes no open space from the limbs.
    axis: bool,
}

const NONE: usize = usize::MAX;

/// A small tuft of leaves: its centre, its radius, how flat it is (its
/// height over its width), and whether it is a pad of needles.
#[derive(Clone, Copy)]
pub(super) struct Tuft {
    pub c: V,
    pub r: f32,
    pub flat: f32,
    pub needles: bool,
}

/// The crown's envelope: from `lo` to `hi` up, at most `wide` from its axis.
struct Envelope {
    lo: f32,
    hi: f32,
    wide: f32,
    crown: Crown,
    /// The axis' foot, and how far it leans by the top.
    foot: [f32; 2],
    off: [f32; 2],
    seed: u64,
}

impl Envelope {
    /// How wide the crown is at `t`, 0 at its base to 1 at its top, as a
    /// share of `wide`.
    fn profile(&self, t: f32) -> f32 {
        if !(0.0..=1.0).contains(&t) {
            return 0.0;
        }
        match self.crown {
            // Widest near the base, to a point.
            Crown::Cone => (1.0 - t).powf(0.9).max(0.0),
            // Flat on top and below: a cushion.
            Crown::Umbrella => (1.0 - (2.0 * t - 1.0).abs().powi(3)).sqrt(),
            // Widest a little under the middle.
            _ => {
                let u = if t < 0.42 { t / 0.42 } else { (1.0 - t) / 0.58 };
                (1.0 - (1.0 - u) * (1.0 - u)).sqrt()
            }
        }
    }

    /// Whether `q` lies in the crown.
    fn holds(&self, q: V) -> bool {
        let t = (q[2] - self.lo) / (self.hi - self.lo).max(1e-3);
        let (ax, ay) = (self.foot[0] + self.off[0] * t, self.foot[1] + self.off[1] * t);
        let (dx, dy, dz) = (q[0] - ax, q[1] - ay, (t - 0.45) * (self.hi - self.lo));
        let l = (dx * dx + dy * dy + dz * dz).sqrt().max(1e-3);
        // Lobes: wider one way than another, the same for the same seed.
        let lobe = 0.5 + 0.95 * vnoise(dx / l * 1.2 + 9.0, dy / l * 1.2 + 9.0, dz / l * 1.2 + 9.0, self.seed ^ 0xC20);
        dx.hypot(dy) <= self.wide * self.profile(t) * lobe
    }
}

/// Grow the wood and leaves of a tree `h` high.
pub(super) fn grow(p: &TreeParams, fine: bool, mut rng: Rng, h: f32) -> Skeleton {
    let r0 = (p.trunk * 0.5).max(0.5);
    let centre = if (p.trunk.round() as i32).max(1) % 2 == 0 { 0.0 } else { 0.5 };
    // A trunk to the top (a conifer's, a pine's, a poplar's), or one that
    // ends in its limbs within the crown (an oak's).
    let excurrent = p.trunk_share >= 0.99;
    let step = if h < 12.0 { 0.8 } else { 1.0 };
    let base = (h * p.trunk_share.clamp(0.1, 1.0) * p.start).clamp(1.5, (h - 3.0).max(1.5));
    let lo = match p.crown {
        // A pine's crown is its upper half and more, however low the limbs
        // reach.
        Crown::Umbrella => base.clamp(h * 0.36, h * 0.48),
        // A weeping crown hangs below its limbs.
        Crown::Weeping => base * 0.6,
        // A birch's, an aspen's crown, light, goes most of the way down its
        // trunk: no tuft on a pole.
        Crown::Round if p.trunk_share >= 0.9 => base * 0.55,
        _ => base * 0.85,
    };
    // (A columnar tree's limbs rise close to the trunk; a birch's spread.)
    let wide = (h * p.length * (0.4 + 0.6 * p.angle.to_radians().sin())).max(h * if p.angle < 30.0 { 0.1 } else { 0.2 }).max(2.5);
    let wide = match p.crown {
        // A pine's crown wider than it is tall.
        Crown::Umbrella => wide.max((h - lo) * 0.6),
        // A broadleaf's no wider than tall: lobes, not a dome.
        Crown::Round => wide.min(((h - lo) * 0.5).max(2.5)),
        _ => wide,
    };
    let azimuth = rng.f() * PI * 2.0;
    let lop = 0.12 + 0.12 * rng.f();
    let env = Envelope {
        lo,
        hi: h,
        wide,
        crown: p.crown,
        foot: [centre, centre],
        off: [azimuth.cos() * wide * lop + p.lean * wide * 0.5, azimuth.sin() * wide * lop],
        seed: p.seed,
    };

    // The open space, as points, gathered in pockets of the crown: the
    // branches reach for the pockets and leave gaps between them.
    let volume = PI * wide * wide * (h - lo) * 0.55;
    let count = (volume * 0.6 / (step * step * step)).clamp(150.0, 6000.0) as usize;
    let pocket = (wide * 0.42).max(1.5);
    let pockets = ((volume / (pocket * pocket * pocket * 4.2)) * 1.3).ceil().clamp(3.0, 60.0) as usize;
    let mut centres: Vec<V> = Vec::with_capacity(pockets);
    let mut tries = 0;
    let anywhere = |rng: &mut Rng| [centre + rng.s() * (wide * 1.4 + p.lean * wide * 0.5), centre + rng.s() * wide * 1.4, lo + rng.f() * (h - lo)];
    while centres.len() < pockets && tries < pockets * 200 {
        tries += 1;
        let q = anywhere(&mut rng);
        if env.holds(q) {
            centres.push(q);
        }
    }
    let mut pts: Vec<V> = Vec::with_capacity(count);
    tries = 0;
    while pts.len() < count && tries < count * 40 && !centres.is_empty() {
        tries += 1;
        let c = centres[(rng.f() * centres.len() as f32) as usize % centres.len()];
        let r = pocket * (0.6 + 0.4 * rng.f());
        let q = add(c, mul(norm([rng.s(), rng.s(), rng.s()]), r * rng.f().cbrt()));
        if env.holds(q) {
            pts.push(q);
        }
    }

    // The trunk, grown first: to the crown (a conifer's to its top).
    let cone = p.crown == Crown::Cone;
    let mut nodes: Vec<Node> = vec![Node { pos: [centre, centre, 0.0], parent: NONE, dir: [0.0, 0.0, 1.0], kids: Vec::new(), r: 0.0, axis: true }];
    let top = if cone { h - 0.5 } else { lo + step };
    // (A pine's trunk winds its way up.)
    let wander = match p.crown {
        Crown::Cone => 0.0,
        Crown::Umbrella => (p.crook * 0.08 + 0.05) * h.min(30.0),
        _ => p.crook * 0.08 * h.min(30.0),
    };
    let (phase, phase2, waves) = (rng.f() * PI * 2.0, rng.f() * PI * 2.0, 1.0 + rng.f() * 1.5);
    let steps = (top / step).ceil().max(1.0) as usize;
    for i in 0..steps {
        let t = (i as f32 + 1.0) / steps as f32;
        let off = [(phase + t * waves * PI).sin() - phase.sin(), (phase2 + t * waves * 0.8 * PI).sin() - phase2.sin()];
        // Bent by the wind, more the higher.
        let bend = p.lean * h * 0.18 * t * t;
        let pos = [centre + off[0] * wander * t + bend, centre + off[1] * wander * t, t * top];
        let last = nodes.len() - 1;
        let dir = norm(sub(pos, nodes[last].pos));
        let i = nodes.len();
        nodes[last].kids.push(i);
        nodes.push(Node { pos, parent: last, dir, kids: Vec::new(), r: 0.0, axis: true });
    }

    if cone {
        whorls(&mut nodes, p, &env, &mut rng, step);
    } else {
        colonise(&mut nodes, pts, p, &mut rng, step, h, wide, excurrent);
    }

    // The pipe model: each piece as thick as all the twigs beyond it.
    let exponent = 2.4;
    for i in (0..nodes.len()).rev() {
        nodes[i].r = if nodes[i].kids.is_empty() { 1.0 } else { nodes[i].kids.iter().map(|&k| nodes[k].r.powf(exponent)).sum::<f32>().powf(1.0 / exponent) };
    }
    let scale = r0 / nodes[0].r.max(1e-3);
    let tip = if fine { 0.1 } else { 0.5 };
    let flare_height = 2.0 + r0 * 1.5;
    for n in &mut nodes {
        let z = n.pos[2];
        let flare = if z < flare_height { p.flare * 1.3 * (1.0 - z / flare_height).powi(2) } else { 0.0 };
        n.r = (n.r * scale * (1.0 + flare)).max(tip);
    }

    // Branches: the thickest shoot goes on, the others start branches of
    // their own, one level further.
    let mut branch = vec![0u32; nodes.len()];
    let mut level = vec![0u8; nodes.len()];
    let mut along = vec![0f32; nodes.len()];
    let mut lengths: Vec<f32> = vec![0.0];
    for i in 0..nodes.len() {
        let mut kids = nodes[i].kids.clone();
        kids.sort_by(|&a, &b| nodes[b].r.total_cmp(&nodes[a].r).then(a.cmp(&b)));
        for (j, &k) in kids.iter().enumerate() {
            if j == 0 {
                (branch[k], level[k], along[k]) = (branch[i], level[i], along[i] + step);
            } else {
                lengths.push(0.0);
                (branch[k], level[k], along[k]) = ((lengths.len() - 1) as u32, level[i].saturating_add(1), step);
            }
            let b = branch[k] as usize;
            lengths[b] = lengths[b].max(along[k]);
        }
    }
    let mut sk = Skeleton::default();
    for i in 1..nodes.len() {
        let pa = nodes[i].parent;
        let goes_on = branch[i] == branch[pa];
        sk.wood.push(Segment { a: nodes[pa].pos, b: nodes[i].pos, ra: if goes_on { nodes[pa].r } else { nodes[i].r }, rb: nodes[i].r, branch: branch[i], level: level[i], along: along[i], length: lengths[branch[i] as usize] });
    }
    sk.trunk = (0..nodes.len()).filter(|&i| branch[i] == 0).map(|i| (nodes[i].pos, nodes[i].r)).collect();

    // Roots, on a trunk of two blocks or more: buttresses that sink into
    // the ground.
    if r0 >= 1.0 {
        let n = 3 + (rng.f() * 2.0) as usize + (r0 as usize).saturating_sub(1).min(4);
        let a0 = rng.f() * PI * 2.0;
        for k in 0..n {
            let a = a0 + k as f32 * PI * 2.0 / n as f32 + rng.s() * 0.35;
            let reach = 1.0 + r0 * (0.5 + p.flare * 0.5) + rng.f();
            let rise = (r0 * 0.8 + p.flare).min(4.0);
            sk.roots.push((a, reach, rise));
        }
    }

    // The stubs of the limbs shed under the crown.
    let shed = match p.crown {
        Crown::Umbrella => 0.22,
        Crown::Cone => 0.12,
        _ => 0.04,
    };
    if fine {
        let mut id = lengths.len() as u32;
        for i in 0..nodes.len() {
            let z = nodes[i].pos[2];
            if branch[i] != 0 || z < 2.0 || z > lo - 0.5 || rng.f() >= shed {
                continue;
            }
            let a = rng.f() * PI * 2.0;
            let length = 0.8 + rng.f() * 1.4;
            let out = norm([a.cos(), a.sin(), -0.15 + rng.s() * 0.2]);
            let from = nodes[i].pos;
            let to = add(from, mul(out, length + nodes[i].r));
            sk.wood.push(Segment { a: from, b: to, ra: 0.15, rb: 0.12, branch: id, level: 1, along: length, length });
            id += 1;
        }
    }

    // The leaves, in tufts on the last shoots of each twig.
    if p.leaf_density > 0.0 && p.leaf_size > 0.0 {
        // How many shoots each node is from its farthest tip.
        let mut out = vec![0u16; nodes.len()];
        for i in (0..nodes.len()).rev() {
            out[i] = nodes[i].kids.iter().map(|&k| out[k] + 1).max().unwrap_or(0);
        }
        let (flat, needles) = match p.crown {
            Crown::Umbrella => (0.45, true),
            Crown::Cone => (0.5, true),
            // Clumps round, not slabs.
            _ => (0.95, false),
        };
        let size = match p.crown {
            Crown::Cone => (p.leaf_size * 0.6).clamp(1.0, 1.6),
            // A pine's pads, many and apart.
            Crown::Umbrella => (p.leaf_size * 0.9).clamp(1.4, 2.3),
            // (A tuft smaller than a block would lay hardly any.)
            _ => (p.leaf_size * 0.45).clamp(1.25, 1.8),
        };
        // The last shoots bear the leaves; a conifer's sprays all along.
        let last = match p.crown {
            Crown::Cone => 3,
            Crown::Umbrella => 2,
            Crown::Round => 1,
            _ => 2,
        };
        // How far apart clumps keep, so that the sky shows between them (a
        // broadleaf's, a pine's pads).
        // (A bush, a sapling, stays dense.)
        let apart = match p.crown {
            Crown::Round | Crown::Umbrella if h >= 8.0 => size * (1.7 - 0.6 * p.leaf_density),
            _ => 0.0,
        };
        let mut tufts: Vec<Tuft> = Vec::new();
        let mut bare = vec![true; nodes.len()];
        for i in 0..nodes.len() {
            if out[i] > last || nodes[i].pos[2] < lo - 1.0 || (branch[i] == 0 && !excurrent && out[i] > 0) {
                continue;
            }
            // Here and there a bare twig shows past the leaves.
            if out[i] == 0 && rng.f() < 0.08 {
                continue;
            }
            if rng.f() > 0.55 + 0.45 * p.leaf_density {
                continue;
            }
            let r = size * (0.75 + 0.5 * rng.f());
            let c = add(nodes[i].pos, [0.0, 0.0, if needles { r * flat * 0.5 } else { 0.0 }]);
            tufts.push(Tuft { c, r, flat, needles });
            bare[i] = false;
        }
        // A small tree of few shoots (a narrow one, the game's size) leafs
        // along its older wood too, from the top down.
        let want = (h * 0.6).ceil() as usize + 2;
        let mut older: Vec<usize> = (0..nodes.len()).filter(|&i| bare[i] && out[i] <= last + 4 && nodes[i].pos[2] >= lo - 1.0).collect();
        older.sort_by(|&a, &b| nodes[b].pos[2].total_cmp(&nodes[a].pos[2]).then(a.cmp(&b)));
        for i in older.into_iter().step_by(2) {
            if tufts.len() >= want {
                break;
            }
            let r = size * (0.75 + 0.5 * rng.f());
            let c = add(nodes[i].pos, [0.0, 0.0, if needles { r * flat * 0.5 } else { 0.0 }]);
            tufts.push(Tuft { c, r, flat, needles });
        }
        // Shade: from the top down, each tuft's cone of shade under it; a
        // tuft in deep shade does not grow.
        tufts.sort_by(|a, b| b.c[2].total_cmp(&a.c[2]).then(a.c[0].total_cmp(&b.c[0])).then(a.c[1].total_cmp(&b.c[1])));
        let mut shade: HashMap<(i32, i32, i32), f32> = HashMap::new();
        let mut kept: HashMap<(i32, i32, i32), Vec<V>> = HashMap::new();
        let cell = apart.max(1.0);
        let key = |q: V| ((q[0] / cell).floor() as i32, (q[1] / cell).floor() as i32, (q[2] / cell).floor() as i32);
        // (A tall, narrow crown takes its light from the sides too.)
        let deep = (3.0 + 3.0 * p.leaf_density) * if cone { 1.8 } else { 1.0 } * ((h - lo) / (2.0 * wide)).clamp(1.0, 4.0);
        for t in tufts {
            let (x, y, z) = (t.c[0].floor() as i32, t.c[1].floor() as i32, t.c[2].floor() as i32);
            if shade.get(&(x, y, z)).copied().unwrap_or(0.0) > deep {
                continue;
            }
            if apart > 0.0 {
                let (kx, ky, kz) = key(t.c);
                let near = (-1..=1).any(|dx| (-1..=1).any(|dy| (-1..=1).any(|dz| kept.get(&(kx + dx, ky + dy, kz + dz)).is_some_and(|l| l.iter().any(|&q| dot(sub(q, t.c), sub(q, t.c)) < apart * apart)))));
                if near {
                    continue;
                }
                kept.entry((kx, ky, kz)).or_default().push(t.c);
            }
            for q in 1..=4 {
                let w = (q as f32 * 0.5) as i32;
                for dx in -w..=w {
                    for dy in -w..=w {
                        *shade.entry((x + dx, y + dy, z - q)).or_insert(0.0) += 0.75f32.powi(q);
                    }
                }
            }
            sk.tufts.push(t);
        }
    }
    sk
}

/// Grow shoots into the open space `pts` (space colonisation), a leader on
/// up to the top by itself when `excurrent`.
#[allow(clippy::too_many_arguments)]
fn colonise(nodes: &mut Vec<Node>, mut pts: Vec<V>, p: &TreeParams, rng: &mut Rng, step: f32, h: f32, wide: f32, excurrent: bool) {
    // Reaching far, so that the pockets of the crown are all reached.
    let reach = (wide * 1.1).clamp(4.0, 14.0);
    let kill = step * 1.4;
    let mut leader = if excurrent { nodes.len() - 1 } else { NONE };
    let cell = reach;
    let key = |q: V| ((q[0] / cell).floor() as i32, (q[1] / cell).floor() as i32, (q[2] / cell).floor() as i32);
    let mut grid: HashMap<(i32, i32, i32), Vec<usize>> = HashMap::new();
    for (i, n) in nodes.iter().enumerate() {
        grid.entry(key(n.pos)).or_default().push(i);
    }
    let rounds = ((h + wide) / step * 2.5) as usize;
    let mut pull: Vec<(V, u32)> = Vec::new();
    for _ in 0..rounds {
        pull.clear();
        pull.resize(nodes.len(), ([0.0; 3], 0));
        pts.retain(|&q| {
            let (kx, ky, kz) = key(q);
            let mut best = (f32::MAX, NONE);
            for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        if let Some(list) = grid.get(&(kx + dx, ky + dy, kz + dz)) {
                            for &n in list {
                                let d = sub(q, nodes[n].pos);
                                let d2 = dot(d, d);
                                if d2 < best.0 || (d2 == best.0 && n < best.1) {
                                    best = (d2, n);
                                }
                            }
                        }
                    }
                }
            }
            if best.1 == NONE || best.0 > reach * reach {
                return true;
            }
            if best.0 < kill * kill && !nodes[best.1].axis {
                return false;
            }
            let d = norm(sub(q, nodes[best.1].pos));
            let e = &mut pull[best.1];
            e.0 = add(e.0, d);
            e.1 += 1;
            true
        });
        let mut grown = 0;
        if leader != NONE && nodes[leader].pos[2] < h - 1.0 {
            let n = leader;
            let (sum, k) = pull[n];
            let towards = if k > 0 { mul(norm(sum), 0.25) } else { [0.0; 3] };
            let d = norm(add(add([p.lean * 0.15, 0.0, 1.0], towards), mul([rng.s(), rng.s(), 0.0], p.crook * 0.12)));
            let pos = add(nodes[n].pos, mul(d, step));
            let i = nodes.len();
            nodes[n].kids.push(i);
            nodes.push(Node { pos, parent: n, dir: d, kids: Vec::new(), r: 0.0, axis: true });
            grid.entry(key(pos)).or_default().push(i);
            pull[n].1 = 0;
            leader = i;
            grown += 1;
        }
        for n in 0..pull.len() {
            let (sum, k) = pull[n];
            if k == 0 || nodes[n].kids.len() >= 3 {
                continue;
            }
            let mut d = norm(sum);
            // Its way so far, the sun, its weight, the wind, its crook.
            let tropism = [p.lean * 0.3, 0.0, p.sun * 0.3 - p.gravity * 0.35];
            d = norm(add(add(d, mul(nodes[n].dir, 0.5)), tropism));
            d = norm(add(d, mul([rng.s(), rng.s(), rng.s() * 0.5], p.crook * 0.35)));
            // Not where a shoot of its own already went.
            if nodes[n].kids.iter().any(|&c| dot(nodes[c].dir, d) > 0.8) {
                continue;
            }
            let pos = add(nodes[n].pos, mul(d, step));
            if pos[2] < 1.0 {
                continue;
            }
            let i = nodes.len();
            nodes[n].kids.push(i);
            nodes.push(Node { pos, parent: n, dir: d, kids: Vec::new(), r: 0.0, axis: false });
            grid.entry(key(pos)).or_default().push(i);
            grown += 1;
        }
        if grown == 0 {
            break;
        }
    }

}

/// A conifer's limbs: in whorls up its leader, as long as the cone is wide
/// there, sagging and turned up at their tips, each with flat sprays of
/// twigs to its sides.
fn whorls(nodes: &mut Vec<Node>, p: &TreeParams, env: &Envelope, rng: &mut Rng, step: f32) {
    let leader: Vec<usize> = (0..nodes.len()).collect();
    let (lo, hi) = (env.lo, env.hi);
    let spacing = ((hi - lo) / (p.branches.max(4) as f32 / 2.5)).clamp(0.9, 1.6);
    let mut z = lo;
    let mut turn0 = rng.f() * PI * 2.0;
    while z < hi - 1.2 {
        let t = (z - lo) / (hi - lo);
        let at = *leader.iter().min_by(|&&a, &&b| (nodes[a].pos[2] - z).abs().total_cmp(&(nodes[b].pos[2] - z).abs())).unwrap();
        let count = 4 + (rng.f() * 2.5) as usize;
        turn0 += 0.7 + rng.s() * 0.3;
        for j in 0..count {
            let az = turn0 + j as f32 * PI * 2.0 / count as f32 + rng.s() * 0.35;
            let length = (env.wide * env.profile(t) * (0.75 + 0.4 * rng.f())).max(1.0);
            limb(nodes, at, az, length, p, rng, step);
        }
        z += spacing * (0.8 + 0.4 * rng.f());
    }
}

/// A new shoot from `from` along `d`.
fn shoot(nodes: &mut Vec<Node>, from: usize, d: V, step: f32) -> usize {
    let i = nodes.len();
    let pos = add(nodes[from].pos, mul(d, step));
    nodes[from].kids.push(i);
    nodes.push(Node { pos, parent: from, dir: d, kids: Vec::new(), r: 0.0, axis: false });
    i
}

/// A conifer's limb `length` long out from the leader's node `at`.
fn limb(nodes: &mut Vec<Node>, at: usize, azimuth: f32, length: f32, p: &TreeParams, rng: &mut Rng, step: f32) {
    let mut d = turn([0.0, 0.0, 1.0], p.angle.to_radians(), azimuth);
    let n = (length / step).ceil().max(1.0) as usize;
    let mut cur = at;
    for k in 0..n {
        let u = (k as f32 + 1.0) / n as f32;
        // Sagging out along it, then turned up at its tip.
        let lift = if u > 0.7 { p.sun * 0.35 } else { 0.0 };
        d = norm(add(d, [p.lean * 0.1, 0.0, -p.gravity * 0.22 * u + lift]));
        d = norm(add(d, mul([rng.s(), rng.s(), rng.s() * 0.3], p.crook * 0.2 + 0.03)));
        cur = shoot(nodes, cur, d, step);
        // Sprays of twigs to either side, flat.
        if k % 2 == 1 && u > 0.2 && u < 0.92 {
            let flat = norm([d[0], d[1], 0.0]);
            let side = [-flat[1], flat[0], 0.0];
            let rest = length * (1.0 - u);
            for s in [-1.0f32, 1.0] {
                if rng.f() >= 0.85 {
                    continue;
                }
                let mut sd = norm(add(mul(flat, 0.5), mul(side, s * 0.87)));
                let m = ((rest * 0.5 * (0.7 + 0.3 * rng.f())) / step).ceil().max(1.0) as usize;
                let mut tip = cur;
                for _ in 0..m {
                    sd = norm(add(sd, [0.0, 0.0, -p.gravity * 0.1]));
                    tip = shoot(nodes, tip, sd, step);
                }
            }
        }
    }
}
