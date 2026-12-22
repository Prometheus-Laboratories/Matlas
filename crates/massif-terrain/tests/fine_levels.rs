//! Levels finer than a block: a terrain asked for more samples than it has
//! blocks keeps its size and shape in blocks and gains detail, and the
//! levels of a block and coarser are what they were.

use massif_terrain::compile::compile;
use massif_terrain::engine::{Engine, Settings, never};
use massif_terrain::kernel::Grid;
use massif_terrain::model::Graph;
use massif_terrain::space::{Rect, Space};

/// The mean square of the discrete Laplacian, per block²: detail.
fn detail(g: &Grid) -> f64 {
    let spacing = Space::spacing(g.lod) as f32;
    let (w, h) = (g.rect.w as usize, g.rect.h as usize);
    let (mut s, mut n) = (0.0f64, 0usize);
    for z in 1..h - 1 {
        for x in 1..w - 1 {
            let v = |dx: isize, dz: isize| g.data[(z as isize + dz) as usize * w + (x as isize + dx) as usize];
            let l = (v(1, 0) + v(-1, 0) + v(0, 1) + v(0, -1) - 4.0 * v(0, 0)) / (spacing * spacing);
            s += (l as f64).powi(2);
            n += 1;
        }
    }
    (s / n as f64).sqrt()
}

/// `fine`'s samples that lie on `coarse`'s, against them: the mean
/// difference, in blocks.
fn apart(coarse: &Grid, fine: &Grid) -> f64 {
    let k = 1usize << (coarse.lod - fine.lod) as u32;
    let (w, fw) = (coarse.rect.w as usize, fine.rect.w as usize);
    let mut sum = 0.0f64;
    for (i, v) in coarse.data[..coarse.rect.area()].iter().enumerate() {
        let (x, z) = (i % w, i / w);
        sum += (fine.data[z * k * fw + x * k] - v).abs() as f64;
    }
    sum / coarse.rect.area() as f64
}

/// The same area of `blocks` blocks at a block a sample, four and sixteen
/// samples a block.
fn levels(g: &Graph, size: u32, sim_res: u32, area: (i32, i32, u32)) -> Vec<Grid> {
    let mut out = Vec::new();
    for lod in [0i8, -2, -4] {
        let (mut c, _) = compile(g, Space::new(size), sim_res << (-lod) as u32);
        c.fine = true;
        let e = Engine::new(Settings::default());
        let k = 1i32 << (-lod) as u32;
        out.push(e.region(&c, c.output("height").unwrap(), lod, Rect::new(area.0 * k, area.1 * k, area.2 * k as u32, area.2 * k as u32), &never).unwrap());
    }
    out
}

/// Noise and shapes: the same relief at 1, 4 and 16 samples a block, with
/// more detail. A level finer than a block was never made before 1.5.
#[test]
fn a_finer_level_is_the_same_terrain_with_more_detail() {
    for nodes in [r#""m": { "type": "mountain.range", "params": { "height": 220 } }"#, r#""m": { "type": "noise.fbm", "params": { "scale": 64, "height": 40 } }"#] {
    let g = Graph::from_json(&format!(r#"{{ "nodes": {{ {nodes}, "out": {{ "type": "output.map", "inputs": {{ "height": "m.height" }} }} }} }}"#)).unwrap();
    let grids = levels(&g, 1024, 1024, (448, 448, 128));
    let range = grids[0].data.iter().fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
    let relief = (range.1 - range.0) as f64;
    let (d4, d16) = (apart(&grids[0], &grids[1]), apart(&grids[0], &grids[2]));
    let (l1, l4, l16) = (detail(&grids[0]), detail(&grids[1]), detail(&grids[2]));
    println!("relief {relief:.1} b; apart at 4 a block {d4:.3} b, at 16 {d16:.3} b; detail {l1:.4} {l4:.4} {l16:.4}");
    assert!(relief > 10.0, "an area with relief: {relief}");
    assert!(d4 < 0.02 * relief && d16 < 0.02 * relief, "the same terrain: {d4} {d16} of {relief}");
    assert!(l4 >= l1 * 0.9 && l16 >= l4 * 0.9, "not smoother: {l1} {l4} {l16}");
    }
}

/// Erosion run at 1, 4 and 16 samples a block over a small terrain keeps
/// its valleys where they were: a simulation's constants are in blocks.
#[test]
fn erosion_finer_than_a_block_keeps_its_shape() {
    let g = Graph::from_json(r#"{ "nodes": { "m": { "type": "mountain.range", "params": { "height": 120 } }, "e": { "type": "erosion.stream@3", "inputs": { "height": "m.height" } }, "out": { "type": "output.map", "inputs": { "height": "e.height" } } } }"#).unwrap();
    let grids = levels(&g, 128, 128, (32, 32, 64));
    let range = grids[0].data.iter().fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
    let relief = (range.1 - range.0) as f64;
    let (d4, d16) = (apart(&grids[0], &grids[1]), apart(&grids[0], &grids[2]));
    println!("eroded: relief {relief:.1} b; apart at 4 a block {d4:.3} b, at 16 {d16:.3} b");
    assert!(d4 < 0.08 * relief && d16 < 0.08 * relief, "the same eroded terrain: {d4} {d16} of {relief}");
}

/// A block a sample and coarser, a graph made fine gives what it gave:
/// what Apply and the exports read is untouched.
#[test]
fn levels_of_a_block_and_coarser_are_unchanged() {
    let g = Graph::from_json(r#"{ "nodes": { "m": { "type": "mountain.range", "params": { "height": 220 } }, "e": { "type": "erosion.stream@3", "inputs": { "height": "m.height" } }, "out": { "type": "output.map", "inputs": { "height": "e.height" } } } }"#).unwrap();
    let space = Space::new(256);
    let (c, _) = compile(&g, space, 256);
    let (mut f, _) = compile(&g, space, 256);
    f.fine = true;
    for lod in [0i8, 1, 3] {
        let a = Engine::new(Settings::default()).whole(&c, c.output("height").unwrap(), lod, &never).unwrap();
        let b = Engine::new(Settings::default()).whole(&f, f.output("height").unwrap(), lod, &never).unwrap();
        assert!(a.data == b.data, "level {lod}");
    }
}

/// A caldera filling its terrain fills it at every resolution: made at
/// half a sample a block and at two, the whole terrain holds the same
/// shape, its rim at the same place. A finer resolution adds samples over
/// the terrain's extent and never makes the terrain larger.
#[test]
fn a_caldera_fills_its_terrain_at_every_resolution() {
    let g = Graph::from_json(r#"{ "terrain": { "size": 2048 }, "nodes": { "v": { "type": "mountain.volcano", "params": { "volcanoes": [{ "x": 0.5, "z": 0.5, "height": 320, "radius": 700 }], "kind": "caldera", "crater": 0.5, "crater_depth": 200 } }, "out": { "type": "output.map", "inputs": { "height": "v.height" } } } }"#).unwrap();
    let whole = |lod: i8| {
        let (mut c, _) = compile(&g, Space::new(2048), 1024);
        c.fine = true;
        Engine::new(Settings::default()).whole(&c, c.output("height").unwrap(), lod, &never).unwrap()
    };
    let (coarse, fine) = (whole(1), whole(-1));
    assert_eq!((coarse.rect.w, fine.rect.w), (1024, 4096), "1K and 4K over the same 2,048 blocks");
    // The fine one brought down to the coarse one's samples, four by four.
    let mut down = vec![0.0f32; 1024 * 1024];
    for (i, d) in down.iter_mut().enumerate() {
        let (x, z) = (i % 1024, i / 1024);
        *d = (0..4).flat_map(|a| (0..4).map(move |b| (a, b))).map(|(a, b)| fine.data[(z * 4 + a) * 4096 + x * 4 + b]).sum::<f32>() / 16.0;
    }
    let mean = coarse.data[..1024 * 1024].iter().zip(&down).map(|(a, b)| (a - b).abs() as f64).sum::<f64>() / (1024.0 * 1024.0);
    // The rim: the highest sample along the middle row, from the centre out.
    let rim = |row: &[f32]| (512..1024).max_by(|&a, &b| row[a].total_cmp(&row[b])).unwrap();
    let (r1, r4) = (rim(&coarse.data[512 * 1024..513 * 1024]), rim(&down[512 * 1024..513 * 1024]));
    let top = coarse.data[..1024 * 1024].iter().fold(f32::MIN, |a, &b| a.max(b));
    println!("mean apart {mean:.2} b of {top:.0}; rim at {r1} and {r4} of 1,024 samples");
    assert!(mean < 2.0, "the same caldera: {mean} b apart");
    assert!(r1.abs_diff(r4) <= 2, "the rim where it was: {r1} {r4}");
    // The crater's rim, half the volcano's radius of 700 blocks from the
    // middle, two blocks a sample: the caldera keeps its size in blocks.
    assert!((r1 as f32 - 512.0) * 2.0 > 300.0 && (r1 as f32 - 512.0) * 2.0 < 400.0, "the rim 350 blocks from the middle: {r1}");
}
