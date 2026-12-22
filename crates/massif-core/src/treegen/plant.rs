//! The tree as fine as a picture of it needs: the tree its blocks come near
//! to. Its wood runs smooth from the foot of the trunk to the twigs, and its
//! leaves are cards, each a small spray of leaves or needles, where they
//! grow on a tree.
//!
//! - The skeleton's branches (either engine's) are drawn smooth through
//!   their joints (Catmull-Rom), a little crooked between them.
//! - The thin wood carries shoots and the shoots twigs, set round their
//!   stem by the golden angle, turning to the light and away from the
//!   trunk, as straight or zigzag, stiff or hanging as the species'; each
//!   twig ends in a card.
//! - The light is each card's and each piece of wood's share of the sky
//!   through the leaves around it (Beer-Lambert, through a grid of how much
//!   leaf fills each cell). The cards in deep shade fall, as leaves do on a
//!   tree: the crown is a shell, its limbs showing inside.

use super::*;
use std::f32::consts::{PI, TAU};

/// How a species' leaves look and grow.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Leaf {
    /// Lobed leaves in rosettes at the ends of zigzag shoots.
    Oak,
    /// Oval leaves in flat sprays.
    Beech,
    /// Small toothed leaves on hanging twigs.
    Birch,
    /// Long needles in brushes at the ends of upturned shoots.
    Pine,
    /// Short needles all along drooping sprays.
    Spruce,
}

impl Leaf {
    /// The leaves of `p`'s species, by its crown and leaves.
    pub fn of(p: &TreeParams) -> Leaf {
        let (l, w) = (p.leaves.as_str(), p.wood.as_str());
        let conifer = ["spruce", "pine", "fir", "larch", "cypress", "cedar", "yew", "juniper"].iter().any(|n| l.contains(n));
        match p.crown {
            Crown::Cone => Leaf::Spruce,
            Crown::Umbrella if conifer => Leaf::Pine,
            _ if conifer => Leaf::Spruce,
            _ if l.contains("birch") || l.contains("aspen") => Leaf::Birch,
            _ if w.contains("pale_oak") || l.contains("beech") => Leaf::Beech,
            _ => Leaf::Oak,
        }
    }

    pub fn needles(self) -> bool {
        matches!(self, Leaf::Pine | Leaf::Spruce)
    }
}

/// A point of a branch: where, how thick, and its share of the sky (0 to 1).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Joint {
    pub at: [f32; 3],
    pub r: f32,
    pub light: f32,
}

/// A card of leaves: where its stem is, which way it grows (`along`, its
/// length) and the way its face turns (`face`, square to `along`), as long
/// and wide as `size`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Card {
    pub at: [f32; 3],
    pub along: [f32; 3],
    pub face: [f32; 3],
    pub size: f32,
    /// Its share of the sky (0 to 1).
    pub light: f32,
    /// Which of its species' sprays it shows (0 to 3), and how much darker
    /// or lighter its leaves are than their kind's (-1 to 1).
    pub variant: u8,
    pub tone: f32,
}

/// A tree as fine as a picture of it needs (see the module's notes). In
/// blocks, z up, the foot at the origin as in the blocks it is laid in.
#[derive(Debug, Clone)]
pub struct Plant {
    /// Its wood, each branch from its foot (on the one it grows from) to
    /// its end, the trunk first.
    pub limbs: Vec<Vec<Joint>>,
    pub cards: Vec<Card>,
    pub leaf: Leaf,
    pub height: f32,
}

/// How a species' shoots grow.
struct Habit {
    /// Turn at each node of a shoot (radians), how much it bends to the
    /// light, away from the trunk and down, and its shoots' angle off the
    /// stem.
    zigzag: f32,
    up: f32,
    out: f32,
    droop: f32,
    angle: f32,
    /// Cards at a shoot's end, and along it (each twig's end).
    tip_cards: usize,
    twigs: usize,
    /// How long a card is, of a shoot.
    card: f32,
    /// How flat the cards lie (their faces up): 1 flat, 0 any way.
    flat: f32,
}

fn habit(leaf: Leaf) -> Habit {
    match leaf {
        Leaf::Oak => Habit { zigzag: 0.32, up: 0.18, out: 0.3, droop: 0.06, angle: 0.95, tip_cards: 2, twigs: 2, card: 0.7, flat: 0.35 },
        Leaf::Beech => Habit { zigzag: 0.22, up: 0.02, out: 0.4, droop: 0.12, angle: 1.05, tip_cards: 1, twigs: 3, card: 0.66, flat: 0.75 },
        Leaf::Birch => Habit { zigzag: 0.2, up: -0.05, out: 0.25, droop: 0.55, angle: 0.8, tip_cards: 1, twigs: 3, card: 0.6, flat: 0.2 },
        Leaf::Pine => Habit { zigzag: 0.12, up: 0.55, out: 0.25, droop: 0.0, angle: 0.75, tip_cards: 3, twigs: 1, card: 0.8, flat: 0.0 },
        Leaf::Spruce => Habit { zigzag: 0.1, up: 0.05, out: 0.4, droop: 0.35, angle: 1.0, tip_cards: 1, twigs: 4, card: 0.55, flat: 0.55 },
    }
}

/// The tree `p` grows, as fine as a picture needs (see [`Plant`]).
pub fn plant(p: &TreeParams) -> Plant {
    // (Thin wood whatever blocks it is laid in: the picture is the tree
    // before its blocks.)
    let fine = TreeParams { block_set: None, survival: false, ..p.clone() };
    let q = if p.form.is_alive() { fine } else { TreeParams { leaf_density: 0.0, ..fine } };
    let (sk, height, ..) = skeleton(&q);
    let leaf = Leaf::of(&q);
    let h = habit(leaf);
    let mut rng = Rng(q.seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x91A_4757);
    let mut limbs: Vec<Vec<(V, f32)>> = chains(&sk.wood).iter().map(|c| smooth(c, q.crook, &mut rng)).collect();
    let branches = limbs.len();
    limbs.extend(roots(&sk, &mut rng));

    // The shoots, their twigs and cards, on the thin wood.
    let shoot = (height * 0.045).clamp(0.3, 1.1) * (q.leaf_size / 2.0).clamp(0.7, 1.3);
    let thinnest = limbs[..branches].iter().flatten().map(|j| j.1).fold(f32::MAX, f32::min);
    let leafy = (thinnest * 2.2).max(0.06);
    let foot = sk.trunk.first().map_or([0.5, 0.5, 0.0], |t| t.0);
    let leaves = q.leaf_density > 0.0 && q.leaf_size > 0.0;
    let mut g = Sprout { h: &h, rng: &mut rng, twigs: Vec::new(), cards: Vec::new(), foot, sun: q.sun, gravity: q.gravity, leaves, size: shoot * h.card, shoot };
    let mut phi = 0.0f32;
    for limb in &limbs[..branches] {
        let mut gone = 0.0;
        let gap = shoot * 0.6;
        let mut next = gap * g.rng.f();
        for w in limb.windows(2) {
            let ((a, ra), (b, rb)) = (w[0], w[1]);
            let d = sub(b, a);
            let len = dot(d, d).sqrt();
            if len < 1e-4 {
                continue;
            }
            let d = mul(d, 1.0 / len);
            while next < gone + len {
                let t = (next - gone) / len;
                let r = ra + (rb - ra) * t;
                if r <= leafy {
                    phi += 2.3999;
                    let at = add(a, mul(d, len * t));
                    let dir = turn(d, h.angle + g.rng.s() * 0.2, phi);
                    let l = shoot * (1.2 + 1.2 * g.rng.f());
                    g.branchlet(at, dir, l, r.min(0.06));
                }
                next += gap * (0.75 + 0.5 * g.rng.f());
            }
            gone += len;
        }
        // The end's bud and those round it: a shoot on, and a few aside.
        let n = limb.len();
        let &(end, r) = limb.last().expect("a limb has points");
        if n >= 2 && r <= leafy {
            let d = norm(sub(end, limb[n - 2].0));
            let k = 3 + (g.rng.f() < 0.4) as usize;
            for j in 0..k {
                let angle = if j == 0 { 0.1 } else { h.angle * 0.7 + g.rng.s() * 0.15 };
                let dir = turn(d, angle, phi + j as f32 * TAU / (k - 1) as f32);
                let l = shoot * if j == 0 { 1.8 + 0.6 * g.rng.f() } else { 1.0 + 0.6 * g.rng.f() };
                g.branchlet(end, dir, l, r.min(0.06));
            }
            phi += 1.3;
        }
    }
    let (twigs, mut cards) = (std::mem::take(&mut g.twigs), std::mem::take(&mut g.cards));

    // The light, and the leaves in deep shade fallen (twice: the light
    // again once they are).
    let cell = (shoot * 0.7).max(0.35);
    let mut grid = Grid::new(&cards, cell);
    for c in &mut cards {
        c.light = grid.light(c.at);
    }
    let before = cards.len();
    cards.retain(|c| {
        let keep = (c.light / 0.14).clamp(0.0, 1.0);
        hash3((c.at[0] * 97.0) as i32, (c.at[1] * 97.0) as i32, (c.at[2] * 97.0) as i32, q.seed ^ 0x5AD) < keep * keep
    });
    if cards.len() < before {
        grid = Grid::new(&cards, cell);
        for c in &mut cards {
            c.light = grid.light(c.at);
        }
    }
    let mut out: Vec<Vec<Joint>> = Vec::with_capacity(limbs.len() + twigs.len());
    for limb in limbs.into_iter().chain(twigs) {
        out.push(limb.into_iter().map(|(at, r)| Joint { at, r, light: grid.light(at) }).collect());
    }
    Plant { limbs: out, cards, leaf, height }
}

/// The branches of `wood` as lines of points and radii, each from its
/// foot: its pieces in order, a new line where one does not go on from
/// the last.
fn chains(wood: &[Segment]) -> Vec<Vec<(V, f32)>> {
    let mut by: HashMap<u32, Vec<&Segment>> = HashMap::new();
    for s in wood {
        by.entry(s.branch).or_default().push(s);
    }
    let mut ids: Vec<u32> = by.keys().copied().collect();
    ids.sort_unstable();
    let mut out = Vec::new();
    for id in ids {
        let mut segs = by.remove(&id).unwrap_or_default();
        segs.sort_by(|a, b| a.along.total_cmp(&b.along));
        let mut line: Vec<(V, f32)> = Vec::new();
        for s in segs {
            let joins = line.last().is_some_and(|&(p, _)| dot(sub(p, s.a), sub(p, s.a)) < 0.01);
            if !joins {
                if line.len() >= 2 {
                    out.push(std::mem::take(&mut line));
                }
                line = vec![(s.a, s.ra)];
            }
            line.push((s.b, s.rb));
        }
        if line.len() >= 2 {
            out.push(line);
        }
    }
    out
}

/// `line` smooth through its points (Catmull-Rom, a point every third of a
/// block or so), a little crooked between them by `crook`.
fn smooth(line: &[(V, f32)], crook: f32, rng: &mut Rng) -> Vec<(V, f32)> {
    let n = line.len();
    let at = |i: isize| -> V {
        if i < 0 {
            sub(mul(line[0].0, 2.0), line[1].0)
        } else if i as usize >= n {
            sub(mul(line[n - 1].0, 2.0), line[n - 2].0)
        } else {
            line[i as usize].0
        }
    };
    let mut out = vec![line[0]];
    for i in 0..n - 1 {
        let (p0, p1, p2, p3) = (at(i as isize - 1), at(i as isize), at(i as isize + 1), at(i as isize + 2));
        let len = dot(sub(p2, p1), sub(p2, p1)).sqrt();
        let pieces = (len / 0.33).ceil().clamp(1.0, 6.0) as usize;
        // (A bend of its own between each two joints.)
        let d = norm(sub(p2, p1));
        let wob = mul(turn(d, PI / 2.0, rng.f() * TAU), crook * 0.1 * len.min(2.0));
        for k in 1..=pieces {
            let t = k as f32 / pieces as f32;
            let (t2, t3) = (t * t, t * t * t);
            let c = |a: f32, b: f32, c: f32, d: f32| 0.5 * (2.0 * b + (-a + c) * t + (2.0 * a - 5.0 * b + 4.0 * c - d) * t2 + (-a + 3.0 * b - 3.0 * c + d) * t3);
            let mut p = [c(p0[0], p1[0], p2[0], p3[0]), c(p0[1], p1[1], p2[1], p3[1]), c(p0[2], p1[2], p2[2], p3[2])];
            if k < pieces {
                p = add(p, mul(wob, (PI * t).sin()));
            }
            out.push((p, line[i].1 + (line[i + 1].1 - line[i].1) * t));
        }
    }
    out
}

/// The roots a trunk stands on: from its side down and out into the ground.
fn roots(sk: &Skeleton, rng: &mut Rng) -> Vec<Vec<(V, f32)>> {
    let Some(&(foot, r)) = sk.trunk.first() else { return Vec::new() };
    sk.roots
        .iter()
        .map(|&(a, reach, rise)| {
            let out = [a.cos(), a.sin(), 0.0];
            let p = |k: f32, z: f32| add(foot, add(mul(out, k), [0.0, 0.0, z]));
            // A buttress: it flares from the trunk and dives into the
            // ground within a trunk's width or so, never lies along it.
            let reach = reach.min(r * 1.6);
            let bend = rng.s() * 0.2;
            let side = mul([-out[1], out[0], 0.0], bend * r);
            vec![(p(r * 0.3, rise.max(r) * 0.9), r * 0.62), (add(p(r * 0.85 + reach * 0.2, rise.max(r) * 0.35), side), r * 0.42), (add(p(r * 1.05 + reach * 0.45, 0.05), mul(side, 1.5)), r * 0.24), (p(r * 1.1 + reach * 0.6, -0.4), r * 0.12)]
        })
        .collect()
}

/// Grows shoots, their twigs and cards.
struct Sprout<'a> {
    h: &'a Habit,
    rng: &'a mut Rng,
    twigs: Vec<Vec<(V, f32)>>,
    cards: Vec<Card>,
    foot: V,
    sun: f32,
    gravity: f32,
    leaves: bool,
    /// A card's length, and a shoot's.
    size: f32,
    shoot: f32,
}

impl Sprout<'_> {
    /// Which way a shoot at `at` growing `d` turns: to the light, away
    /// from the trunk, down under its weight (more the further along).
    fn tropism(&self, at: V, d: V, along: f32) -> V {
        let away = norm([at[0] - self.foot[0], at[1] - self.foot[1], 0.0]);
        let h = self.h;
        norm(add(d, add(mul(away, h.out * 0.35), [0.0, 0.0, (h.up + self.sun * 0.1) * 0.35 - (h.droop + self.gravity * 0.15) * along * 0.6])))
    }

    /// A thin branch of length `len` from `at`: shoots from each of its
    /// nodes, a shoot on from its end and two aside.
    fn branchlet(&mut self, at: V, dir: V, len: f32, r: f32) {
        let h = self.h;
        let nodes = 4;
        let mut line = vec![(at, r)];
        let (mut p, mut d) = (at, dir);
        let zig = self.rng.f() * TAU;
        for k in 0..nodes {
            let t = (k + 1) as f32 / nodes as f32;
            let z = h.zigzag * 0.5 * (0.6 + 0.6 * self.rng.f());
            d = self.tropism(p, turn(d, z, zig + k as f32 * PI), t * 0.6);
            p = add(p, mul(d, len / nodes as f32));
            line.push((p, r + (0.025f32.min(r) - r) * t));
            if k + 1 < nodes {
                for j in 0..1 + (self.rng.f() < 0.5) as usize {
                    let (a, l) = (h.angle * (0.85 + 0.3 * self.rng.f()), self.shoot * (0.55 + 0.45 * self.rng.f()));
                    let sd = self.tropism(p, turn(d, a, zig + k as f32 * 2.4 + j as f32 * PI), 0.3);
                    self.shoot(p, sd, l, r.min(0.025) * 0.7);
                }
            }
        }
        for j in 0..3 {
            let (a, l) = (if j == 0 { 0.1 } else { h.angle * 0.75 }, self.shoot * if j == 0 { 0.9 + 0.3 * self.rng.f() } else { 0.6 + 0.3 * self.rng.f() });
            let sd = turn(d, a, zig + j as f32 * 2.1);
            self.shoot(p, sd, l, 0.018);
        }
        self.twigs.push(line);
    }

    /// A shoot of length `len` from `at`, its twigs and cards.
    fn shoot(&mut self, at: V, dir: V, len: f32, r: f32) {
        let h = self.h;
        let nodes = 3;
        let mut line = vec![(at, r)];
        let (mut p, mut d) = (at, dir);
        let zig = self.rng.f() * TAU;
        for k in 0..nodes {
            let t = (k + 1) as f32 / nodes as f32;
            let z = h.zigzag * (0.6 + 0.6 * self.rng.f());
            d = self.tropism(p, turn(d, z, zig + k as f32 * PI), t);
            p = add(p, mul(d, len / nodes as f32));
            line.push((p, r + (0.006 - r) * t));
            // A twig from each node but the last, alternate sides.
            if k + 1 < nodes || h.twigs > nodes {
                for j in 0..(h.twigs / nodes + (k < h.twigs % nodes) as usize) {
                    let side = zig + k as f32 * PI + PI / 2.0 + j as f32 * PI;
                    let (a, l) = (h.angle * (0.8 + 0.3 * self.rng.f()), len * (0.38 + 0.2 * self.rng.f()));
                    let td = self.tropism(p, turn(d, a, side), 0.5);
                    self.twig(p, td, l);
                }
            }
        }
        if self.leaves {
            for j in 0..h.tip_cards {
                let (spread, k) = (0.55 + 0.25 * self.rng.f(), 1.0 + 0.25 * self.rng.f());
                let a = if j == 0 { d } else { turn(d, spread, zig + j as f32 * TAU / h.tip_cards as f32) };
                self.card(p, a, k);
            }
        }
        self.twigs.push(line);
    }

    /// A twig ending in a card.
    fn twig(&mut self, at: V, d: V, len: f32) {
        let end = add(at, mul(d, len));
        self.twigs.push(vec![(at, 0.009), (end, 0.004)]);
        if self.leaves {
            let k = 0.8 + 0.3 * self.rng.f();
            self.card(end, d, k);
        }
    }

    /// A card from `at` growing `d`, of `k` times the size, its face up as
    /// flat as the species' lie.
    fn card(&mut self, at: V, d: V, k: f32) {
        let size = self.size * k;
        let along = norm(add(d, [0.0, 0.0, 0.25 - self.h.droop * 0.3]));
        let up = sub([0.0, 0.0, 1.0], mul(along, along[2]));
        let face = if dot(up, up) < 0.05 { turn(along, PI / 2.0, self.rng.f() * TAU) } else { norm(up) };
        // Tipped about its length, less the flatter the species' lie.
        let tip = self.rng.s() * (1.0 - self.h.flat) * 1.3;
        let side = cross(along, face);
        let face = norm(add(mul(face, tip.cos()), mul(side, tip.sin())));
        let back = mul(along, size * 0.12);
        self.cards.push(Card { at: sub(at, back), along, face, size, light: 1.0, variant: (self.rng.f() * 4.0) as u8 & 3, tone: self.rng.s() });
    }
}

/// How much leaf fills each cell of a grid round the crown, for the light
/// through it.
struct Grid {
    lo: V,
    cell: f32,
    n: [usize; 3],
    leaf: Vec<f32>,
}

/// The light: the sun high in the south-west (as the preview's), and the
/// sky all round.
const SUN: V = [-0.375, 0.458, 0.806];

impl Grid {
    fn new(cards: &[Card], cell: f32) -> Grid {
        let mut lo = [f32::MAX; 3];
        let mut hi = [f32::MIN; 3];
        for c in cards {
            for i in 0..3 {
                lo[i] = lo[i].min(c.at[i]);
                hi[i] = hi[i].max(c.at[i]);
            }
        }
        if cards.is_empty() {
            (lo, hi) = ([0.0; 3], [1.0; 3]);
        }
        let lo = sub(lo, [cell * 2.0; 3]);
        let n = [0, 1, 2].map(|i| ((hi[i] + cell * 2.0 - lo[i]) / cell).ceil().max(1.0) as usize);
        let mut leaf = vec![0.0; n[0] * n[1] * n[2]];
        let mut g = Grid { lo, cell, n, leaf: Vec::new() };
        for c in cards {
            if let Some(i) = g.index(add(c.at, mul(c.along, c.size * 0.5))) {
                // (A spray of leaves covers about half its card.)
                leaf[i] += c.size * c.size * 0.5;
            }
        }
        g.leaf = leaf;
        g
    }

    fn index(&self, q: V) -> Option<usize> {
        let mut k = [0usize; 3];
        for i in 0..3 {
            let f = (q[i] - self.lo[i]) / self.cell;
            if f < 0.0 || f >= self.n[i] as f32 {
                return None;
            }
            k[i] = f as usize;
        }
        Some((k[2] * self.n[1] + k[1]) * self.n[0] + k[0])
    }

    /// How much leaf there is between `q` and the sky along `d`: the light
    /// let through (Beer-Lambert, half a leaf's area across the way).
    fn through(&self, q: V, d: V) -> f32 {
        let mut depth = 0.0;
        let mut s = 0.8;
        while let Some(i) = self.index(add(q, mul(d, s * self.cell))) {
            depth += self.leaf[i];
            s += 1.0;
        }
        (-0.5 * depth / (self.cell * self.cell)).exp()
    }

    /// `q`'s share of the light: of the sun and of the sky round.
    fn light(&self, q: V) -> f32 {
        let e = 0.57f32;
        let c = (1.0 - e * e).sqrt();
        let sky: f32 = (0..6).map(|k| {
            let a = k as f32 * TAU / 6.0 + 0.3;
            self.through(q, [a.cos() * c, a.sin() * c, e])
        }).sum::<f32>()
            + 2.0 * self.through(q, [0.0, 0.0, 1.0]);
        0.4 * self.through(q, SUN) + 0.6 * sky / 8.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn oak() -> TreeParams {
        TreeParams { engine: Engine::Growth, ..TreePreset::Oak.params_at(TreeScale::Grand) }
    }

    #[test]
    fn an_oak_is_fine_wood_and_thousands_of_leaves() {
        let t = std::time::Instant::now();
        let pl = plant(&oak());
        let joints: usize = pl.limbs.iter().map(Vec::len).sum();
        eprintln!("oak: {} limbs of {joints} joints, {} cards in {:?}", pl.limbs.len(), pl.cards.len(), t.elapsed());
        assert_eq!(pl.leaf, Leaf::Oak);
        assert!(pl.cards.len() > 2000, "{} cards", pl.cards.len());
        let thinnest = pl.limbs.iter().flatten().map(|j| j.r).fold(f32::MAX, f32::min);
        assert!(thinnest < 0.01, "twigs as thin as twigs: {thinnest}");
        // The trunk thick at its foot, its pieces short enough to bend.
        let trunk = &pl.limbs[0];
        assert!(trunk[0].r > 0.9 && trunk.windows(2).all(|w| dot(sub(w[1].at, w[0].at), sub(w[1].at, w[0].at)) < 0.5 * 0.5));
        // Shade: the leaves inside darker than those outside, and the light
        // between nothing and all.
        let (lo, hi) = pl.cards.iter().fold((1.0f32, 0.0f32), |(lo, hi), c| (lo.min(c.light), hi.max(c.light)));
        assert!(lo < 0.4 && hi > 0.8 && hi <= 1.0, "light {lo}..{hi}");
        // The same seed, the same tree.
        assert_eq!(plant(&oak()).cards, pl.cards);
    }

    #[test]
    fn a_bare_tree_has_twigs_and_no_leaves() {
        let p = TreeParams { form: Form::Dead, ..oak() };
        let pl = plant(&p);
        assert!(pl.cards.is_empty() && pl.limbs.len() > 50);
    }

    #[test]
    fn each_species_has_its_leaves() {
        assert_eq!(Leaf::of(&TreePreset::Spruce.params()), Leaf::Spruce);
        assert_eq!(Leaf::of(&TreePreset::Pine.params()), Leaf::Pine);
        assert_eq!(Leaf::of(&TreePreset::Beech.params()), Leaf::Beech);
        assert_eq!(Leaf::of(&TreePreset::Birch.params()), Leaf::Birch);
        assert_eq!(Leaf::of(&TreePreset::Oak.params()), Leaf::Oak);
    }
}
