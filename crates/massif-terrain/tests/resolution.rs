//! One graph, the same relief at every resolution: a terrain previewed at
//! 1K, 2K or 4K (and exported a sample a block) keeps its heights and
//! grows no needles as it is made finer, since every node's settings are in
//! blocks. Each simulation of a chain is measured on the same area at the
//! three resolutions: its range of heights, how far it lies from the
//! coarsest once brought to it, and its needles (samples standing more than
//! a few blocks over the ground around them).

use massif_terrain::compile::{Compiled, compile};
use massif_terrain::engine::{Engine, Settings, never};
use massif_terrain::kernel::Grid;
use massif_terrain::model::Graph;
use massif_terrain::space::{Rect, Space};

/// A sample's needle: how far it stands over the mean of the samples
/// `ring` blocks around it (eight ways).
fn needles(g: &Grid, ring: f64, over: f32) -> f64 {
    let sp = Space::spacing(g.lod);
    let r = (ring / sp).round().max(1.0) as isize;
    let (w, h) = (g.rect.w as isize, g.rect.h as isize);
    let at = |x: isize, z: isize| g.data[(z * w + x) as usize];
    let (mut n, mut count) = (0usize, 0usize);
    for z in r..h - r {
        for x in r..w - r {
            let around = [(-r, 0), (r, 0), (0, -r), (0, r), (-r, -r), (r, r), (-r, r), (r, -r)].iter().map(|&(dx, dz)| at(x + dx, z + dz)).sum::<f32>() / 8.0;
            n += 1;
            if at(x, z) - around > over {
                count += 1;
            }
        }
    }
    // Per million blocks², whatever the resolution.
    count as f64 / n as f64 * 1e6 / (sp * sp)
}

/// `fine` brought to `coarse`'s samples (the mean of those it covers),
/// against it: the mean difference, in blocks.
fn apart(coarse: &Grid, fine: &Grid) -> f64 {
    let k = 1usize << (coarse.lod - fine.lod) as u32;
    let (w, fw) = (coarse.rect.w as usize, fine.rect.w as usize);
    let mut sum = 0.0f64;
    for (i, v) in coarse.data[..coarse.rect.area()].iter().enumerate() {
        let (x, z) = (i % w, i / w);
        let mut m = 0.0f32;
        for j in 0..k {
            for q in 0..k {
                m += fine.data[(z * k + j) * fw + x * k + q];
            }
        }
        sum += (m / (k * k) as f32 - v).abs() as f64;
    }
    sum / coarse.rect.area() as f64
}

/// Each simulation's height (and the output's) over `area` (x, z, side in
/// blocks) of a terrain `size` blocks a side, made at `res` samples a side.
fn made(g: &Graph, size: u32, res: u32, area: (i32, i32, u32)) -> Vec<(String, Grid)> {
    let lod = (size / res).trailing_zeros() as i8;
    let (c, _): (Compiled, _) = compile(g, Space::new(size), res);
    let e = Engine::new(Settings { cache_mb: 8192 });
    let k = 1i32 << lod;
    let rect = Rect::new(area.0 / k, area.1 / k, area.2 / k as u32, area.2 / k as u32);
    let mut out = Vec::new();
    for (n, node) in c.nodes.iter().enumerate() {
        if node.spec.id.starts_with("erosion.") && node.spec.outputs.first().is_some_and(|o| o.name == "height") {
            out.push((node.id.clone(), e.region(&c, (n, 0), lod, rect, &never).unwrap()));
        }
    }
    out.push(("output".into(), e.region(&c, c.output("height").unwrap(), lod, rect, &never).unwrap()));
    out
}

/// What each resolution makes of `g`, node by node: range, distance from
/// the coarsest, needles. Gives the worst needles' ratio and distance.
fn agree(g: &Graph, size: u32, area: (i32, i32, u32), res: &[u32]) -> (f64, f64) {
    let all: Vec<Vec<(String, Grid)>> = res.iter().map(|&r| made(g, size, r, area)).collect();
    let (mut worst_needles, mut worst_apart) = (0.0f64, 0.0f64);
    for (i, (id, coarse)) in all[0].iter().enumerate() {
        let base = needles(coarse, 4.0, 6.0);
        for (r, grids) in res.iter().zip(&all) {
            let g = &grids[i].1;
            let range = g.data.iter().fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
            let (nd, ap) = (needles(g, 4.0, 6.0), apart(coarse, g));
            println!("{id:>24} {r:>5}: heights {:.1}–{:.1}, apart {ap:.2} b, needles {nd:.0} per km²", range.0, range.1);
            worst_needles = worst_needles.max(nd / base.max(10.0));
            worst_apart = worst_apart.max(ap);
        }
    }
    (worst_needles, worst_apart)
}

/// A caldera of 1024 blocks worn as the Caldera package wears its own: two
/// Erosions, Micro erosion and Rock slide, in the versions `erosion`,
/// `micro` and `slide`.
fn caldera(erosion: u32, micro: u32, slide: u32) -> Graph {
    let json = r#"{"format": "massif.terrain-graph", "version": 3, "terrain": {"seed": 0, "size": 1024}, "nodes": {
        "ground": {"type": "pattern.constant", "params": {"value": 70}},
        "cone": {"type": "mountain.volcano", "params": {"volcanoes": [{"x": 0.5, "z": 0.5, "height": 200, "radius": 420}], "kind": "collapsed", "base": 0, "crater": 0.5, "crater_depth": 90, "gullies": 1.0, "gully_count": 48, "cones": 1, "roughness": 0.7, "seed": 11}},
        "ridges": {"type": "noise.fbm", "params": {"style": "ridged", "scale": 200, "height": 60, "base": 0, "octaves": 7, "roughness": 0.55, "seed": 3}},
        "land": {"type": "combine.blend@2", "params": {"mode": "add"}, "inputs": {"in.a": "ground", "in.b": "cone.height", "in.c": "ridges"}},
        "carve": {"type": "erosion.stream@E", "inputs": {"height": "land"}, "params": {"duration": 2.5, "scale": 24, "downcutting": 0.85, "removal": 0.45, "seed": 5}},
        "erode": {"type": "erosion.stream@E", "inputs": {"height": "carve.height"}, "params": {"duration": 2.5, "scale": 12, "downcutting": 0.6, "removal": 0.35, "seed": 6}},
        "micro": {"type": "erosion.micro@M", "inputs": {"height": "erode.height"}, "params": {"strength": 1.8, "scale": 8, "debris": 0.4, "steps": 8, "seed": 7}},
        "slide": {"type": "erosion.rockslide@S", "inputs": {"height": "micro.height"}, "params": {"amount": 8, "chutes": 0.8, "seed": 8}},
        "out": {"type": "output.map", "inputs": {"height": "slide.height"}}
    }}"#;
    Graph::from_json(&json.replace("@E", &format!("@{erosion}")).replace("@M", &format!("@{micro}")).replace("@S", &format!("@{slide}"))).unwrap()
}

/// Erosion 4, Micro erosion 3 and Rock slide 3 give a caldera the same
/// relief at 4, 2 and 1 block a sample: its heights within a few blocks,
/// and no spikes (samples more than 10 blocks over the ground 4 blocks
/// around) at 1 block a sample, where Micro erosion 2 and Rock slide 2
/// stood up hundreds a square kilometre (rills and cascades of rock one
/// sample wide).
#[test]
fn a_caldera_is_the_same_at_every_resolution() {
    let (needles, apart) = agree(&caldera(4, 3, 3), 1024, (0, 0, 1024), &[256, 512, 1024]);
    assert!(needles <= 3.0, "needles ×{needles:.1} the coarsest's");
    assert!(apart < 8.0, "{apart:.2} blocks apart");
    let spikes = |g: &Graph| made(g, 1024, 1024, (0, 0, 1024)).iter().map(|(_, g)| self::needles(g, 4.0, 10.0)).fold(0.0, f64::max);
    let (new, old) = (spikes(&caldera(4, 3, 3)), spikes(&caldera(3, 2, 2)));
    println!("spikes at a block a sample: {new:.0} per km², {old:.0} with versions 2");
    assert!(new < 2.0 && old > 100.0, "{new:.0} spikes per km², {old:.0} with versions 2");
}

/// A graph from a file (MASSIF_RES_GRAPH, a .terrain.json with its
/// composites; MASSIF_RES_AREA "x, z, side" in blocks; MASSIF_RES_SIZES the
/// resolutions) at each resolution, node by node. For Caldera:
/// `MASSIF_RES_GRAPH=caldera.terrain.json cargo test --release -p massif-terrain --test resolution -- --nocapture`.
#[test]
fn a_graph_file_at_every_resolution() {
    let Some(path) = std::env::var_os("MASSIF_RES_GRAPH") else { return };
    let g = Graph::from_json(&std::fs::read_to_string(path).unwrap()).unwrap();
    let nums = |k: &str, d: &[u32]| -> Vec<u32> { std::env::var(k).ok().map(|v| v.split(',').map(|s| s.trim().parse().unwrap()).collect()).unwrap_or(d.to_vec()) };
    let size = g.terrain.size;
    let a = nums("MASSIF_RES_AREA", &[size / 2 - 512, size / 2 - 1024, 1024]);
    let res = nums("MASSIF_RES_SIZES", &[size / 4, size / 2, size]);
    let (n, d) = agree(&g, size, (a[0] as i32, a[1] as i32, a[2]), &res);
    println!("worst: needles ×{n:.1} the coarsest's, {d:.2} b apart");
}

