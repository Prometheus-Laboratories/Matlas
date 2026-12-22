//! Arranging the graph: a layered layout (Sugiyama's) that flows from the
//! sources on the left to the output on the right. Each frame is laid out
//! as a block of its own, its nodes inside it, and placed in its parent's
//! layout as one piece; layers come from the longest path, their order
//! from barycentres swept back and forth (the order with the fewest
//! crossings kept), their heights from each node's real size, each piece
//! drawn toward what it is wired to without overlapping its neighbours.
//! Each piece then takes the layer, between what feeds it and what it
//! feeds, where its wires are shortest, and a wire crossing layers runs
//! through reroute points in the gaps between them, not over the nodes.
//! What is wired to nothing at a level waits in rows under the rest.

use std::collections::BTreeMap;

/// Between layers, and between pieces of a layer.
const GAP_X: f32 = 72.0;
const GAP_Y: f32 = 24.0;
/// Room a frame keeps round a node it holds (left, top, right, bottom),
/// and round a frame it holds, as the canvas draws it.
const NODE_PAD: [f32; 4] = [16.0, 40.0, 16.0, 16.0];
const FRAME_PAD: [f32; 4] = [14.0, 38.0, 14.0, 14.0];
/// A wire's stand-in in a layer it crosses.
const DUMMY_H: f32 = 8.0;

/// A node to place: its size and where it is now.
#[derive(Debug, Clone)]
pub struct NodeIn {
    pub id: String,
    pub size: [f32; 2],
    pub pos: [f32; 2],
    /// The innermost frame of the layout holding it.
    pub frame: Option<String>,
}

/// A frame of the layout: the frame it sits in, and, folded, its
/// rectangle (it then moves as one piece, its nodes with it).
#[derive(Debug, Clone)]
pub struct FrameIn {
    pub parent: Option<String>,
    pub folded: Option<[f32; 4]>,
}

#[derive(Debug, Clone, Default)]
pub struct Input {
    pub nodes: Vec<NodeIn>,
    pub frames: BTreeMap<String, FrameIn>,
    /// Wires, by the nodes' indices: from, to.
    pub wires: Vec<(usize, usize)>,
}

/// Where the nodes go, and the frames' rectangles, from (0, 0).
#[derive(Debug, Clone, Default)]
pub struct Output {
    pub pos: Vec<[f32; 2]>,
    pub frames: BTreeMap<String, [f32; 4]>,
    /// Each wire's reroute points (none for a wire between neighbouring
    /// layers).
    pub routes: Vec<Vec<[f32; 2]>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Unit {
    Node(usize),
    Frame(usize),
}

struct Lay<'a> {
    inp: &'a Input,
    frame_ids: Vec<&'a String>,
    /// Each frame's parent (index), `None` at the top.
    parent: Vec<Option<usize>>,
    node_frame: Vec<Option<usize>>,
}

/// A laid-out level: each piece's rectangle (top left, as drawn) from the
/// block's corner, and the block's size.
struct Block {
    place: Vec<(Unit, [f32; 2])>,
    size: [f32; 2],
    /// Long wires between two of its pieces, through the layers between.
    routes: Vec<(Unit, Unit, Vec<[f32; 2]>)>,
}

impl<'a> Lay<'a> {
    fn new(inp: &'a Input) -> Self {
        let frame_ids: Vec<&String> = inp.frames.keys().collect();
        let frame_ix: BTreeMap<&str, usize> = frame_ids.iter().enumerate().map(|(k, id)| (id.as_str(), k)).collect();
        let mut parent: Vec<Option<usize>> = frame_ids.iter().map(|id| inp.frames[*id].parent.as_deref().and_then(|p| frame_ix.get(p).copied())).collect();
        // A loop of parents is cut.
        for k in 0..parent.len() {
            let mut at = parent[k];
            for _ in 0..=parent.len() {
                match at {
                    Some(a) if a == k => {
                        parent[k] = None;
                        break;
                    }
                    Some(a) => at = parent[a],
                    None => break,
                }
            }
        }
        let node_frame = inp.nodes.iter().map(|n| n.frame.as_deref().and_then(|f| frame_ix.get(f).copied())).collect();
        Self { inp, frame_ids, parent, node_frame }
    }

    /// The piece of container `c` (a frame, or the top) node `n` is in.
    fn unit_in(&self, n: usize, c: Option<usize>) -> Option<Unit> {
        let mut f = self.node_frame[n];
        if f == c {
            return Some(Unit::Node(n));
        }
        for _ in 0..=self.parent.len() {
            let fi = f?;
            if self.parent[fi] == c {
                return Some(Unit::Frame(fi));
            }
            f = self.parent[fi];
        }
        None
    }

    /// Where a piece stood: the top of its node, or of its frame's nodes.
    fn hint(&self, u: Unit) -> f32 {
        match u {
            Unit::Node(n) => self.inp.nodes[n].pos[1],
            Unit::Frame(f) => {
                let ys = (0..self.inp.nodes.len()).filter(|&n| self.unit_in(n, self.parent[f]) == Some(Unit::Frame(f))).map(|n| self.inp.nodes[n].pos[1]);
                ys.fold(f32::MAX, f32::min)
            }
        }
    }

    fn folded(&self, f: usize) -> Option<[f32; 4]> {
        self.inp.frames[self.frame_ids[f]].folded
    }

    /// Lays out what container `c` holds.
    fn level(&self, c: Option<usize>, blocks: &mut BTreeMap<usize, Block>) -> Block {
        let mut units: Vec<Unit> = Vec::new();
        for n in 0..self.inp.nodes.len() {
            if let Some(u) = self.unit_in(n, c)
                && !units.contains(&u)
            {
                units.push(u);
            }
        }
        units.sort();
        // Each piece's size: a node's, a frame's from its own block (or
        // folded, as drawn).
        let sizes: Vec<[f32; 2]> = units
            .iter()
            .map(|u| match *u {
                Unit::Node(n) => self.inp.nodes[n].size,
                Unit::Frame(f) => match self.folded(f) {
                    Some(r) => [r[2], r[3]],
                    None => {
                        let b = self.level(Some(f), blocks);
                        let s = b.size;
                        blocks.insert(f, b);
                        s
                    }
                },
            })
            .collect();
        // Inside a frame each piece keeps the frame's margin round it.
        let pad = |u: Unit| if c.is_none() { [0.0; 4] } else if matches!(u, Unit::Node(_)) { NODE_PAD } else { FRAME_PAD };
        let foot: Vec<[f32; 2]> = units.iter().zip(&sizes).map(|(u, s)| {
            let p = pad(*u);
            [s[0] + p[0] + p[2], s[1] + p[1] + p[3]]
        }).collect();
        let index: BTreeMap<Unit, usize> = units.iter().enumerate().map(|(k, u)| (*u, k)).collect();
        let mut edges: Vec<(usize, usize)> = Vec::new();
        for &(a, b) in &self.inp.wires {
            if let (Some(ua), Some(ub)) = (self.unit_in(a, c), self.unit_in(b, c))
                && ua != ub
            {
                let e = (index[&ua], index[&ub]);
                if !edges.contains(&e) {
                    edges.push(e);
                }
            }
        }
        let hints: Vec<f32> = units.iter().map(|u| self.hint(*u)).collect();
        let (at, size, routes) = layered(&foot, &edges, &hints);
        let routes = routes.into_iter().map(|((a, b), pts)| (units[a], units[b], pts)).collect();
        let place = units.iter().zip(at).map(|(u, a)| {
            let p = pad(*u);
            (*u, [a[0] + p[0], a[1] + p[1]])
        }).collect();
        Block { place, size, routes }
    }

    fn run(&self) -> Output {
        let mut blocks = BTreeMap::new();
        let top = self.level(None, &mut blocks);
        let mut out = Output { pos: self.inp.nodes.iter().map(|n| n.pos).collect(), frames: BTreeMap::new(), routes: vec![Vec::new(); self.inp.wires.len()] };
        self.put(None, &top, [0.0, 0.0], &blocks, &mut out);
        out
    }

    fn put(&self, c: Option<usize>, b: &Block, at: [f32; 2], blocks: &BTreeMap<usize, Block>, out: &mut Output) {
        for (ua, ub, pts) in &b.routes {
            for (k, &(a, w)) in self.inp.wires.iter().enumerate() {
                if self.unit_in(a, c) == Some(*ua) && self.unit_in(w, c) == Some(*ub) {
                    out.routes[k] = pts.iter().map(|p| [at[0] + p[0], at[1] + p[1]]).collect();
                }
            }
        }
        for (u, p) in &b.place {
            let p = [at[0] + p[0], at[1] + p[1]];
            match *u {
                Unit::Node(n) => out.pos[n] = p,
                Unit::Frame(f) => {
                    if let Some(r) = self.folded(f) {
                        // Moved as one piece, what it holds with it.
                        let d = [p[0] - r[0], p[1] - r[1]];
                        for n in 0..self.inp.nodes.len() {
                            if self.unit_in(n, self.parent[f]) == Some(Unit::Frame(f)) {
                                out.pos[n] = [self.inp.nodes[n].pos[0] + d[0], self.inp.nodes[n].pos[1] + d[1]];
                            }
                        }
                        out.frames.insert(self.frame_ids[f].clone(), [p[0], p[1], r[2], r[3]]);
                    } else if let Some(inner) = blocks.get(&f) {
                        out.frames.insert(self.frame_ids[f].clone(), [p[0], p[1], inner.size[0], inner.size[1]]);
                        self.put(Some(f), inner, p, blocks, out);
                    }
                }
            }
        }
    }
}

/// The layout of `inp`, from (0, 0).
pub fn layout(inp: &Input) -> Output {
    Lay::new(inp).run()
}

/// Pieces of sizes `size` wired by `edges` (from, to), laid out in layers
/// from left to right; `hint` (where each stood, top to bottom) orders
/// them at first. Each piece's top left, and the whole's size.
pub fn layered(size: &[[f32; 2]], edges: &[(usize, usize)], hint: &[f32]) -> (Vec<[f32; 2]>, [f32; 2], Vec<Route>) {
    let n = size.len();
    let mut out = vec![[0.0f32; 2]; n];
    if n == 0 {
        return (out, [0.0, 0.0], Vec::new());
    }
    // Wires that would close a loop are left out.
    let mut succ: Vec<Vec<usize>> = vec![Vec::new(); n];
    {
        let mut all: Vec<Vec<usize>> = vec![Vec::new(); n];
        for &(a, b) in edges {
            all[a].push(b);
        }
        // 0 unseen, 1 on the path, 2 done.
        let mut state = vec![0u8; n];
        for s in 0..n {
            if state[s] != 0 {
                continue;
            }
            let mut stack: Vec<(usize, usize)> = vec![(s, 0)];
            state[s] = 1;
            while let Some(&mut (v, ref mut k)) = stack.last_mut() {
                if *k < all[v].len() {
                    let w = all[v][*k];
                    *k += 1;
                    match state[w] {
                        0 => {
                            succ[v].push(w);
                            state[w] = 1;
                            stack.push((w, 0));
                        }
                        2 => succ[v].push(w),
                        _ => {}
                    }
                } else {
                    state[v] = 2;
                    stack.pop();
                }
            }
        }
    }
    let mut pred: Vec<Vec<usize>> = vec![Vec::new(); n];
    for (a, s) in succ.iter().enumerate() {
        for &b in s {
            pred[b].push(a);
        }
    }
    let wired: Vec<bool> = (0..n).map(|v| !succ[v].is_empty() || !pred[v].is_empty()).collect();
    // Layers: the longest path from a source; a source then sits just
    // before the first piece it feeds.
    let mut layer = vec![0usize; n];
    let mut indeg: Vec<usize> = pred.iter().map(Vec::len).collect();
    let mut queue: Vec<usize> = (0..n).filter(|&v| indeg[v] == 0).collect();
    let mut topo = Vec::with_capacity(n);
    while let Some(v) = queue.pop() {
        topo.push(v);
        for &w in &succ[v] {
            layer[w] = layer[w].max(layer[v] + 1);
            indeg[w] -= 1;
            if indeg[w] == 0 {
                queue.push(w);
            }
        }
    }
    for &v in topo.iter().rev() {
        if pred[v].is_empty() && !succ[v].is_empty() {
            layer[v] = succ[v].iter().map(|&w| layer[w]).min().unwrap_or(1).saturating_sub(1);
        }
    }
    // Then each piece moves, between what feeds it and what it feeds, to
    // the layer where its wires are shortest: an input used only near the
    // output sits near the output.
    let top = (0..n).filter(|&v| wired[v]).map(|v| layer[v]).max().unwrap_or(0);
    for _ in 0..8 {
        let mut moved = false;
        for &v in topo.iter().rev().chain(topo.iter()) {
            let lo = pred[v].iter().map(|&u| layer[u] + 1).max().unwrap_or(0);
            let hi = succ[v].iter().map(|&w| layer[w]).min().map_or(top, |m| m.saturating_sub(1));
            // A piece wired to nothing has no neighbours to sit between.
            if lo >= hi || (pred[v].is_empty() && succ[v].is_empty()) {
                continue;
            }
            let mut near: Vec<usize> = pred[v].iter().chain(&succ[v]).map(|&u| layer[u]).collect();
            near.sort_unstable();
            let (a, b) = (near[(near.len() - 1) / 2], near[near.len() / 2]);
            let want = layer[v].clamp(a.min(b), a.max(b)).clamp(lo, hi);
            if want != layer[v] {
                layer[v] = want;
                moved = true;
            }
        }
        if !moved {
            break;
        }
    }
    let layers = (0..n).filter(|&v| wired[v]).map(|v| layer[v] + 1).max().unwrap_or(0);
    // Vertices: the pieces, then a stand-in for each layer a wire crosses.
    struct V {
        layer: usize,
        h: f32,
        real: Option<usize>,
        hint: f32,
    }
    let mut vs: Vec<V> = Vec::new();
    let mut vix = vec![usize::MAX; n];
    for v in 0..n {
        if wired[v] {
            vix[v] = vs.len();
            vs.push(V { layer: layer[v], h: size[v][1], real: Some(v), hint: hint[v] });
        }
    }
    let mut up: Vec<Vec<usize>> = vec![Vec::new(); vs.len()];
    let mut down: Vec<Vec<usize>> = vec![Vec::new(); vs.len()];
    // Each long wire's stand-ins, in order.
    let mut long: Vec<((usize, usize), Vec<usize>)> = Vec::new();
    for (a, s) in succ.iter().enumerate() {
        for &b in s {
            if layer[b] > layer[a] + 1 {
                long.push(((a, b), (vs.len()..vs.len() + layer[b] - layer[a] - 1).collect()));
            }
            let mut from = vix[a];
            for l in layer[a] + 1..layer[b] {
                let d = vs.len();
                vs.push(V { layer: l, h: DUMMY_H, real: None, hint: hint[a] + (hint[b] - hint[a]) * (l - layer[a]) as f32 / (layer[b] - layer[a]) as f32 });
                up.push(Vec::new());
                down.push(Vec::new());
                down[from].push(d);
                up[d].push(from);
                from = d;
            }
            down[from].push(vix[b]);
            up[vix[b]].push(from);
        }
    }
    let mut order: Vec<Vec<usize>> = vec![Vec::new(); layers];
    for (k, v) in vs.iter().enumerate() {
        order[v.layer].push(k);
    }
    for l in &mut order {
        l.sort_by(|a, b| vs[*a].hint.total_cmp(&vs[*b].hint));
    }
    // Barycentre sweeps, the order with the fewest crossings kept.
    let mut rank = vec![0usize; vs.len()];
    let set_rank = |order: &Vec<Vec<usize>>, rank: &mut Vec<usize>| {
        for l in order {
            for (i, &v) in l.iter().enumerate() {
                rank[v] = i;
            }
        }
    };
    set_rank(&order, &mut rank);
    let count = |order: &Vec<Vec<usize>>, rank: &Vec<usize>| -> usize {
        let mut c = 0;
        for l in order.iter().take(layers.saturating_sub(1)) {
            let mut e: Vec<(usize, usize)> = Vec::new();
            for &v in l {
                for &w in &down[v] {
                    e.push((rank[v], rank[w]));
                }
            }
            for i in 0..e.len() {
                for j in i + 1..e.len() {
                    if (e[i].0 < e[j].0 && e[i].1 > e[j].1) || (e[i].0 > e[j].0 && e[i].1 < e[j].1) {
                        c += 1;
                    }
                }
            }
        }
        c
    };
    let mut best = (count(&order, &rank), order.clone());
    for sweep in 0..24 {
        let downward = sweep % 2 == 0;
        let ls: Vec<usize> = if downward { (1..layers).collect() } else { (0..layers.saturating_sub(1)).rev().collect() };
        for l in ls {
            let key: Vec<(usize, f32)> = order[l]
                .iter()
                .map(|&v| {
                    let nb = if downward { &up[v] } else { &down[v] };
                    let k = if nb.is_empty() { rank[v] as f32 } else { nb.iter().map(|&w| rank[w] as f32).sum::<f32>() / nb.len() as f32 };
                    (v, k)
                })
                .collect();
            let mut sorted = key.clone();
            sorted.sort_by(|a, b| a.1.total_cmp(&b.1));
            order[l] = sorted.into_iter().map(|(v, _)| v).collect();
            for (i, &v) in order[l].iter().enumerate() {
                rank[v] = i;
            }
        }
        let c = count(&order, &rank);
        if c < best.0 {
            best = (c, order.clone());
        }
    }
    order = best.1;
    set_rank(&order, &mut rank);
    // Heights: each layer stacked, then each piece drawn toward the middle
    // of what it is wired to, in order, never closer than the gap.
    let mut y = vec![0.0f32; vs.len()];
    for l in &order {
        let mut at = 0.0;
        for &v in l {
            y[v] = at;
            at += vs[v].h + GAP_Y;
        }
    }
    let gap = |v: usize| if vs[v].real.is_some() { GAP_Y } else { GAP_Y * 0.5 };
    for pass in 0..16 {
        let ls: Vec<usize> = if pass % 2 == 0 { (0..layers).collect() } else { (0..layers).rev().collect() };
        for l in ls {
            let want: Vec<f32> = order[l]
                .iter()
                .map(|&v| {
                    let nb: Vec<usize> = match pass % 4 {
                        0 => up[v].clone(),
                        2 => down[v].clone(),
                        _ => up[v].iter().chain(&down[v]).copied().collect(),
                    };
                    if nb.is_empty() { y[v] } else { nb.iter().map(|&w| y[w] + vs[w].h * 0.5).sum::<f32>() / nb.len() as f32 - vs[v].h * 0.5 }
                })
                .collect();
            let hs: Vec<f32> = order[l].iter().map(|&v| vs[v].h + gap(v)).collect();
            let put = closest_in_order(&want, &hs);
            for (k, &v) in order[l].iter().enumerate() {
                y[v] = put[k];
            }
        }
    }
    // Widths: each layer as wide as its widest piece.
    let mut xs = vec![0.0f32; layers + 1];
    for l in 0..layers {
        let w = order[l].iter().filter_map(|&v| vs[v].real).map(|r| size[r][0]).fold(0.0, f32::max);
        xs[l + 1] = xs[l] + w + if w > 0.0 { GAP_X } else { GAP_X * 0.5 };
    }
    let top = order.iter().flatten().filter(|&&v| vs[v].real.is_some()).map(|&v| y[v]).fold(f32::MAX, f32::min);
    let top = if top == f32::MAX { 0.0 } else { top };
    let (mut w, mut h) = (0.0f32, 0.0f32);
    for v in &vs {
        if let Some(r) = v.real {
            let k = vix[r];
            out[r] = [xs[v.layer], y[k] - top];
            w = w.max(out[r][0] + size[r][0]);
            h = h.max(out[r][1] + size[r][1]);
        }
    }
    // A long wire runs level through each layer it crosses, in the slot
    // its stand-in keeps there: a point where the layer starts and one where
    // it ends.
    let routes: Vec<Route> = long
        .into_iter()
        .map(|(e, ds)| {
            let pts = ds.iter().flat_map(|&d| {
                let l = vs[d].layer;
                let yy = y[d] - top + DUMMY_H * 0.5;
                let x1 = (xs[l + 1] - GAP_X).max(xs[l]);
                [[xs[l], yy], [x1, yy]]
            });
            // Only where it turns: a point on the level between two others
            // is left out.
            let pts: Vec<[f32; 2]> = pts.collect();
            let keep = (0..pts.len()).filter(|&k| k == 0 || k + 1 == pts.len() || (pts[k - 1][1] - pts[k][1]).abs() > 0.5 || (pts[k + 1][1] - pts[k][1]).abs() > 0.5);
            let pts = keep.map(|k| pts[k]).collect();
            (e, pts)
        })
        .collect();
    // What is wired to nothing: in rows under the rest, in the order it
    // stood.
    let mut lone: Vec<usize> = (0..n).filter(|&v| !wired[v]).collect();
    lone.sort_by(|a, b| hint[*a].total_cmp(&hint[*b]));
    if !lone.is_empty() {
        let width = w.max(lone.iter().map(|&v| size[v][0]).fold(0.0, f32::max)).max(600.0);
        let (mut x, mut y0, mut row) = (0.0f32, if h > 0.0 { h + GAP_Y * 3.0 } else { 0.0 }, 0.0f32);
        for v in lone {
            if x > 0.0 && x + size[v][0] > width {
                x = 0.0;
                y0 += row + GAP_Y;
                row = 0.0;
            }
            out[v] = [x, y0];
            x += size[v][0] + GAP_Y;
            row = row.max(size[v][1]);
            w = w.max(out[v][0] + size[v][0]);
            h = h.max(y0 + size[v][1]);
        }
    }
    (out, [w, h], routes)
}

/// A long wire's way between two pieces: from, to, and the points it
/// passes through, from the block's corner.
pub type Route = ((usize, usize), Vec<[f32; 2]>);

/// Tops as near `want` as can be (least squares), in their order, each at
/// least its `step` (height and gap) under the one before: pool adjacent
/// violators over the tops less what the steps before them take.
fn closest_in_order(want: &[f32], step: &[f32]) -> Vec<f32> {
    let n = want.len();
    let mut offset = vec![0.0f32; n];
    for k in 1..n {
        offset[k] = offset[k - 1] + step[k - 1];
    }
    // Blocks of (sum, count), each block's mean the value of its members.
    let mut blocks: Vec<(f32, usize)> = Vec::new();
    for k in 0..n {
        blocks.push((want[k] - offset[k], 1));
        while blocks.len() > 1 {
            let (s1, c1) = blocks[blocks.len() - 1];
            let (s0, c0) = blocks[blocks.len() - 2];
            if s0 / c0 as f32 > s1 / c1 as f32 {
                blocks.pop();
                *blocks.last_mut().expect("two") = (s0 + s1, c0 + c1);
            } else {
                break;
            }
        }
    }
    let mut out = Vec::with_capacity(n);
    for (s, c) in blocks {
        for _ in 0..c {
            out.push(s / c as f32);
        }
    }
    out.iter().zip(&offset).map(|(z, o)| z + o).collect()
}

/// The wires' total length, as straight lines from an output's side to an
/// input's.
pub fn wire_length(nodes: &[([f32; 2], [f32; 2], Option<String>)], wires: &[(usize, usize)], via: &[Vec<[f32; 2]>]) -> f32 {
    paths(nodes, wires, via).iter().flatten().map(|(p, q)| (q[0] - p[0]).hypot(q[1] - p[1])).sum()
}

/// Each wire as straight pieces from an output's side to an input's,
/// through its reroute points.
fn paths(nodes: &[([f32; 2], [f32; 2], Option<String>)], wires: &[(usize, usize)], via: &[Vec<[f32; 2]>]) -> Vec<Vec<([f32; 2], [f32; 2])>> {
    wires
        .iter()
        .enumerate()
        .map(|(k, &(a, b))| {
            let mut stops = vec![[nodes[a].0[0] + nodes[a].1[0], nodes[a].0[1] + nodes[a].1[1] * 0.5]];
            stops.extend(via.get(k).into_iter().flatten().copied());
            stops.push([nodes[b].0[0], nodes[b].0[1] + nodes[b].1[1] * 0.5]);
            stops.windows(2).map(|w| (w[0], w[1])).collect()
        })
        .collect()
}

/// Wires drawn over a node they do not touch.
pub fn over_nodes(nodes: &[([f32; 2], [f32; 2], Option<String>)], wires: &[(usize, usize)], via: &[Vec<[f32; 2]>]) -> usize {
    let through = |(p, q): ([f32; 2], [f32; 2]), r: [f32; 4]| {
        (0..=16).any(|k| {
            let t = k as f32 / 16.0;
            let (x, y) = (p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t);
            x > r[0] && x < r[0] + r[2] && y > r[1] && y < r[1] + r[3]
        })
    };
    let seg = paths(nodes, wires, via);
    let mut n = 0;
    for (k, &(a, b)) in wires.iter().enumerate() {
        n += (0..nodes.len()).filter(|&m| m != a && m != b && seg[k].iter().any(|s| through(*s, [nodes[m].0[0], nodes[m].0[1], nodes[m].1[0], nodes[m].1[1]]))).count();
    }
    n
}

/// How readable a layout is: wires crossing (as straight lines from an
/// output's side to an input's), and pieces overlapping (two nodes, a node
/// and a frame it is not in, two frames neither in the other).
pub fn measure(nodes: &[([f32; 2], [f32; 2], Option<String>)], wires: &[(usize, usize)], via: &[Vec<[f32; 2]>], frames: &BTreeMap<String, ([f32; 4], Vec<String>)>) -> (usize, usize) {
    let seg = paths(nodes, wires, via);
    let cross = |p: ([f32; 2], [f32; 2]), q: ([f32; 2], [f32; 2])| {
        let o = |a: [f32; 2], b: [f32; 2], c: [f32; 2]| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        let (d1, d2, d3, d4) = (o(q.0, q.1, p.0), o(q.0, q.1, p.1), o(p.0, p.1, q.0), o(p.0, p.1, q.1));
        d1 * d2 < 0.0 && d3 * d4 < 0.0
    };
    let mut crossings = 0;
    for i in 0..seg.len() {
        for j in i + 1..seg.len() {
            if seg[i].iter().any(|p| seg[j].iter().any(|q| cross(*p, *q))) {
                crossings += 1;
            }
        }
    }
    let hit = |a: [f32; 4], b: [f32; 4]| a[0] < b[0] + b[2] && b[0] < a[0] + a[2] && a[1] < b[1] + b[3] && b[1] < a[1] + a[3];
    let rect = |k: usize| [nodes[k].0[0], nodes[k].0[1], nodes[k].1[0], nodes[k].1[1]];
    let mut overlaps = 0;
    for i in 0..nodes.len() {
        for j in i + 1..nodes.len() {
            if hit(rect(i), rect(j)) {
                overlaps += 1;
            }
        }
    }
    // A frame holds its nodes and the frames inside it.
    let inside = |f: &str, node: usize| frames.get(f).is_some_and(|(_, m)| nodes[node].2.as_deref().is_some_and(|nf| nf == f || m.iter().any(|x| x == nf)));
    let contains = |r: [f32; 4], s: [f32; 4]| s[0] >= r[0] && s[1] >= r[1] && s[0] + s[2] <= r[0] + r[2] && s[1] + s[3] <= r[1] + r[3];
    for (f, (r, _)) in frames {
        for k in 0..nodes.len() {
            if !inside(f, k) && hit(*r, rect(k)) {
                overlaps += 1;
            }
        }
    }
    let fl: Vec<[f32; 4]> = frames.values().map(|(r, _)| *r).collect();
    for i in 0..fl.len() {
        for j in i + 1..fl.len() {
            let (a, b) = (fl[i], fl[j]);
            if hit(a, b) && !contains(a, b) && !contains(b, a) {
                overlaps += 1;
            }
        }
    }
    (crossings, overlaps)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Least squares in order: two pieces wanting the same place share it
    /// out round it.
    #[test]
    fn pieces_keep_their_order_and_gap() {
        let y = closest_in_order(&[100.0, 100.0, 300.0], &[50.0, 50.0, 50.0]);
        assert_eq!(y, vec![75.0, 125.0, 300.0]);
    }

    /// A chain with a branch: left to right, no crossing, no overlap.
    #[test]
    fn a_tree_flows_left_to_right() {
        let size = vec![[100.0, 60.0]; 5];
        let edges = [(0, 2), (1, 2), (2, 4), (3, 4)];
        let (at, _, _) = layered(&size, &edges, &[0.0, 1.0, 2.0, 3.0, 4.0]);
        assert!(at[0][0] < at[2][0] && at[2][0] < at[4][0]);
        assert_eq!(at[3][0], at[2][0], "a source sits just before what it feeds");
        let nodes: Vec<([f32; 2], [f32; 2], Option<String>)> = at.iter().zip(&size).map(|(a, s)| (*a, *s, None)).collect();
        assert_eq!(measure(&nodes, &edges, &[], &BTreeMap::new()), (0, 0));
    }

    /// A node wired to nothing beside a chain is placed, not a crash.
    #[test]
    fn a_lone_node_beside_a_chain() {
        let size = vec![[100.0, 60.0]; 4];
        let (at, _, _) = layered(&size, &[(0, 1), (1, 2)], &[0.0, 1.0, 2.0, 3.0]);
        assert_eq!(at.len(), 4);
    }
}
