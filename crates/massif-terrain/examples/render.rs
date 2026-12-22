//! Renders a terrain graph's height output to a shaded PNG.
//!
//! `cargo run --release -p massif-terrain --example render -- graph.json out.png [pixels] [--cpu] [--mask node.output] [--oblique]`
//!
//! The whole terrain is drawn at the finest level of detail with at most
//! `pixels` samples a side (1024 by default), coloured by the Map Output's
//! Albedo when it has one; `--mask` lays a mask over it in amber.
//! `--oblique` draws it in perspective from the south-east, 1600 × 900, as
//! a terrain tool's viewport shows it. The Map Output's Water is drawn
//! blue where it lies over the ground.

use massif_terrain::compile::{Severity, compile};
use massif_terrain::engine::{Engine, Settings, never};
use massif_terrain::model::Graph;
use massif_terrain::space::Space;
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cpu_only = args.iter().any(|a| a == "--cpu");
    let oblique = args.iter().any(|a| a == "--oblique");
    let mask_of = args.iter().position(|a| a == "--mask").and_then(|i| args.get(i + 1)).cloned();
    let args: Vec<&String> = args.iter().enumerate().filter(|(i, a)| !a.starts_with("--") && !(*i > 0 && args[i - 1] == "--mask")).map(|(_, a)| a).collect();
    let (Some(input), Some(output)) = (args.first(), args.get(1)) else {
        eprintln!("usage: render <graph.json> <out.png> [pixels] [--cpu]");
        std::process::exit(2);
    };
    let pixels: u32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1024);
    let text = std::fs::read_to_string(input).expect("the graph reads");
    let graph = Graph::from_json(&text).unwrap_or_else(|e| panic!("{input}: {e}"));
    let size = graph.terrain.size;
    // MASSIF_RENDER_SIM: the simulations' resolution (2048 by default).
    let sim: u32 = std::env::var("MASSIF_RENDER_SIM").ok().and_then(|v| v.parse().ok()).unwrap_or(2048);
    let (c, diags) = compile(&graph, Space::new(size), sim);
    for d in &diags {
        eprintln!("{d}");
    }
    if diags.iter().any(|d| d.severity == Severity::Error) {
        std::process::exit(1);
    }
    let gpu = if cpu_only { None } else { massif_terrain::gpu::Gpu::headless() };
    let engine = match gpu {
        Some(gpu) => Engine::with_gpu(gpu, Settings::default()),
        None => Engine::new(Settings::default()),
    };
    let out = c.output("height").expect("the graph’s Map Output has a Height");
    let mut lod = c.space.lod_for(pixels);
    // MASSIF_RENDER_RECT=x,z,w: only that square, a block a sample.
    let rect = match std::env::var("MASSIF_RENDER_RECT").ok().map(|v| v.split(',').filter_map(|t| t.trim().parse::<i32>().ok()).collect::<Vec<_>>()) {
        Some(v) if v.len() == 3 => {
            lod = 0;
            massif_terrain::space::Rect::new(v[0], v[1], v[2] as u32, v[2] as u32)
        }
        _ => c.space.whole(lod),
    };
    let started = Instant::now();
    let grid = engine.region(&c, out, lod, rect, &never).expect("the graph evaluates");
    let ms = started.elapsed().as_secs_f64() * 1000.0;
    let (lo, hi) = grid.range();
    if std::env::var_os("MASSIF_RENDER_PITS").is_some() {
        // Pits: samples lower than all eight neighbours by a quarter block.
        let n = grid.rect.w as usize;
        let h = grid.plane(0);
        let mut pits = 0;
        for z in 1..n - 1 {
            for x in 1..n - 1 {
                let c = h[z * n + x];
                if (-1i32..=1).all(|dz| (-1i32..=1).all(|dx| (dx == 0 && dz == 0) || h[(z as i32 + dz) as usize * n + (x as i32 + dx) as usize] > c + 0.25)) {
                    pits += 1;
                }
            }
        }
        let mut bumps = 0;
        for z in 1..n - 1 {
            for x in 1..n - 1 {
                let c = h[z * n + x];
                if (-1i32..=1).all(|dz| (-1i32..=1).all(|dx| (dx == 0 && dz == 0) || h[(z as i32 + dz) as usize * n + (x as i32 + dx) as usize] < c - 0.25)) {
                    bumps += 1;
                }
            }
        }
        eprintln!("pits: {pits}, bumps: {bumps} ({:.3} and {:.3} per 1000 samples)", pits as f64 * 1000.0 / (n * n) as f64, bumps as f64 * 1000.0 / (n * n) as f64);
    }
    eprintln!("{}² at level {lod} on {} in {ms:.0} ms; heights {lo:.0} to {hi:.0}", grid.rect.w, engine.gpu_name().unwrap_or("the CPU"));
    let mut nodes: Vec<(String, (u64, f64))> = engine.counters.by_node.lock().unwrap().iter().map(|(k, v)| (k.clone(), *v)).collect();
    nodes.sort_by(|a, b| b.1.1.total_cmp(&a.1.1));
    for (id, (tiles, ms)) in nodes {
        eprintln!("  {id}: {tiles} tiles, {ms:.0} ms");
    }
    let albedo = c.output("albedo").map(|src| engine.region(&c, src, lod, rect, &never).expect("the albedo evaluates"));
    let mut rgb = massif_terrain::preview::shade_with(&grid, c.space.sea_level, albedo.as_ref());
    // The Map Output's Water (rivers, lakes), drawn blue by its depth.
    let water = c.output("water").map(|src| engine.region(&c, src, lod, rect, &never).expect("the water evaluates"));
    if let Some(w) = &water {
        for (k, px) in rgb.iter_mut().enumerate() {
            let (x, z) = (rect.x + (k as u32 % grid.rect.w) as i32, rect.z + (k as u32 / grid.rect.w) as i32);
            let depth = w.at(x, z) - grid.at(x, z);
            if depth > 0.25 && w.at(x, z) > c.space.sea_level + 0.25 {
                let t = (0.55 + depth / 12.0).min(0.9);
                *px = [(px[0] as f32 * (1.0 - t) + 38.0 * t) as u8, (px[1] as f32 * (1.0 - t) + 92.0 * t) as u8, (px[2] as f32 * (1.0 - t) + 150.0 * t) as u8];
            }
        }
    }
    // MASSIF_RENDER_BLOCKS=node.port: a Terrain output's blocks, each in
    // its map colour, lit from the north-west (or by the oblique view);
    // MASSIF_RENDER_ROCKS=1 tells the rock blocks apart: stone dark,
    // andesite blue-grey, gravel ochre-grey, calcite white, snow pale blue.
    let rocks = std::env::var_os("MASSIF_RENDER_ROCKS").is_some();
    if let Ok(spec) = std::env::var("MASSIF_RENDER_BLOCKS") {
        let (node, port) = spec.split_once('.').map_or((spec.as_str(), None), |(n, p)| (n, Some(p)));
        let src = c.source(node, port).unwrap_or_else(|| panic!("no output {spec}"));
        let blocks = engine.region(&c, src, lod, rect, &never).expect("the blocks evaluate");
        let sp = (1u32 << grid.lod) as f32;
        for (k, px) in rgb.iter_mut().enumerate() {
            let (x, z) = (rect.x + (k as u32 % grid.rect.w) as i32, rect.z + (k as u32 / grid.rect.w) as i32);
            let (dx, dz) = ((grid.at(x + 1, z) - grid.at(x - 1, z)) / (2.0 * sp), (grid.at(x, z + 1) - grid.at(x, z - 1)) / (2.0 * sp));
            let lit = ((dx + dz) * -0.7 + 1.0) / (1.0 + dx * dx + dz * dz).sqrt();
            let col = massif_core::graph::materials::material(blocks.at(x, z) as u16).map_or([255, 0, 255], |m| match m.block {
                "minecraft:stone" if rocks => [96, 96, 100],
                "minecraft:andesite" if rocks => [140, 160, 190],
                "minecraft:gravel" if rocks => [176, 150, 110],
                "minecraft:calcite" if rocks => [250, 250, 245],
                "minecraft:snow_block" if rocks => [200, 230, 255],
                _ => m.color,
            });
            let f = if oblique { 1.0 } else { (0.35 + 0.7 * lit).clamp(0.0, 1.4) };
            *px = col.map(|q| (q as f32 * f).min(255.0) as u8);
        }
    }
    if let Some(spec) = &mask_of {
        let (node, port) = spec.split_once('.').map_or((spec.as_str(), None), |(n, p)| (n, Some(p)));
        let src = c.source(node, port).unwrap_or_else(|| panic!("no output {spec}"));
        let mask = engine.region(&c, src, lod, rect, &never).expect("the mask evaluates");
        massif_terrain::preview::overlay(&mut rgb, &mask, [236, 192, 64], 0.75);
    }
    let grid = match &water {
        Some(w) => {
            let mut g = grid.clone();
            let n = g.rect.area();
            for (k, v) in g.data[..n].iter_mut().enumerate() {
                let (x, z) = (rect.x + (k as u32 % grid.rect.w) as i32, rect.z + (k as u32 / grid.rect.w) as i32);
                *v = v.max(w.at(x, z));
            }
            g
        }
        None => grid,
    };
    let coloured = albedo.is_some() || mask_of.is_some() || std::env::var_os("MASSIF_RENDER_BLOCKS").is_some();
    let (rgb, pw, ph) = if oblique { (view(&grid, &if coloured { rgb } else { grey(&grid) }, 1600, 900), 1600, 900) } else { (rgb, grid.rect.w, grid.rect.h) };
    let file = std::fs::File::create(output).expect("the picture can be written");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), pw, ph);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    let mut w = enc.write_header().expect("png header");
    w.write_image_data(rgb.as_flattened()).expect("png data");
}

/// The terrain in perspective, `w` × `h` pixels: a camera south-east of
/// it looking down at 28°, each column of pixels marched front to back
/// over the heights (a heightfield raster), coloured by `rgb`, on a dark
/// ground with a grid.
fn view(grid: &massif_terrain::kernel::Grid, rgb: &[[u8; 3]], w: u32, h: u32) -> Vec<[u8; 3]> {
    let n = grid.rect.w as usize;
    let hs = grid.plane(0);
    let sp = (1u32 << grid.lod) as f32;
    let (lo, hi) = grid.range();
    let size = n as f32;
    // The camera, in samples and blocks of height.
    let yaw = 25f32.to_radians();
    let pitch = 28f32.to_radians();
    let zoom: f32 = std::env::var("MASSIF_VIEW_ZOOM").ok().and_then(|z| z.parse().ok()).unwrap_or(1.0);
    let dist = 1.05 * size / zoom;
    let (fx, fz) = (-yaw.sin(), -yaw.cos());
    let (cx, cz) = (0.5 * size - fx * dist * pitch.cos(), 0.5 * size - fz * dist * pitch.cos());
    // MASSIF_VIEW_EXAGGERATION: heights drawn this many times taller.
    let ex: f32 = std::env::var("MASSIF_VIEW_EXAGGERATION").ok().and_then(|v| v.parse().ok()).unwrap_or(1.0);
    let hs: Vec<f32> = hs.iter().map(|&v| lo + (v - lo) * ex).collect();
    let hs = &hs[..];
    let hi = lo + (hi - lo) * ex;
    let cy = lo + 0.3 * (hi - lo) + dist * pitch.sin() * sp;
    let focal = 0.5 * w as f32 / 26f32.to_radians().tan();
    let horizon = 0.5 * h as f32 - focal * pitch.tan();
    let mut out = vec![[22u8, 23, 25]; (w * h) as usize];
    let at = |x: f32, z: f32| -> Option<(f32, [u8; 3])> {
        if x < 0.0 || z < 0.0 || x >= size - 1.0 || z >= size - 1.0 {
            return None;
        }
        let (x0, z0) = (x as usize, z as usize);
        let (tx, tz) = (x - x0 as f32, z - z0 as f32);
        let k = z0 * n + x0;
        let v = (hs[k] * (1.0 - tx) + hs[k + 1] * tx) * (1.0 - tz) + (hs[k + n] * (1.0 - tx) + hs[k + n + 1] * tx) * tz;
        let mix = |q: usize| ((rgb[k][q] as f32 * (1.0 - tx) + rgb[k + 1][q] as f32 * tx) * (1.0 - tz) + (rgb[k + n][q] as f32 * (1.0 - tx) + rgb[k + n + 1][q] as f32 * tx) * tz) as u8;
        Some((v, [mix(0), mix(1), mix(2)]))
    };
    for px in 0..w {
        let a = ((px as f32 + 0.5) / w as f32 - 0.5) * 2.0 * 26f32.to_radians();
        let (dx, dz) = (fx * a.cos() - fz * a.sin(), fz * a.cos() + fx * a.sin());
        let mut ybuf = h as f32;
        let mut t = 1.0f32;
        while t < 3.0 * size && ybuf > 0.0 {
            let (x, z) = (cx + dx * t, cz + dz * t);
            let depth = t * a.cos();
            let (v, c) = match at(x, z) {
                Some(s) => s,
                None => {
                    // The ground around, with a grid every 512 blocks.
                    let on = ((x * sp / 512.0).fract().abs() < 0.02 * t / size * 4.0) || ((z * sp / 512.0).fract().abs() < 0.02 * t / size * 4.0);
                    (lo - 2.0 * sp, if on { [52, 54, 58] } else { [30, 31, 34] })
                }
            };
            let y = horizon + focal * (cy - v) / sp / depth;
            if y < ybuf {
                let top = y.max(0.0) as u32;
                for py in top..ybuf as u32 {
                    out[(py * w + px) as usize] = c;
                }
                ybuf = y;
            }
            t += if std::env::var_os("MASSIF_VIEW_COARSE").is_some() { (0.0015 * t).max(0.25) } else { (0.0004 * t).clamp(0.1, 0.5) };
        }
    }
    out
}

/// The relief lit from the north-west in neutral grey, as a terrain
/// tool's viewport draws it before it is coloured.
fn grey(grid: &massif_terrain::kernel::Grid) -> Vec<[u8; 3]> {
    let n = grid.rect.w as usize;
    let h = grid.plane(0);
    let sp = (1u32 << grid.lod) as f32;
    let sun = { let v = [0.75f32, 0.55, 0.2]; let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt(); [v[0] / l, v[1] / l, v[2] / l] };
    (0..n * n)
        .map(|k| {
            let (x, z) = (k % n, k / n);
            let at = |x: usize, z: usize| h[z.min(n - 1) * n + x.min(n - 1)];
            let dx = (at(x + 1, z) - at(x.saturating_sub(1), z)) / (2.0 * sp);
            let dz = (at(x, z + 1) - at(x, z.saturating_sub(1))) / (2.0 * sp);
            let l = (dx * dx + dz * dz + 1.0).sqrt();
            let lit = ((-dx * sun[0] + sun[1] - dz * sun[2]) / l).max(0.0);
            let v = (24.0 + 205.0 * lit.powf(1.6)).min(255.0) as u8;
            [v, v, (v as f32 * 1.04).min(255.0) as u8]
        })
        .collect()
}
