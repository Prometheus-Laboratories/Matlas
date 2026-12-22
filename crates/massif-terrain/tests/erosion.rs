//! The erosion nodes: what they do to a relief, the graphics card against
//! the CPU, and renders of the shapes before and after (ignored by
//! default; `MASSIF_EROSION_RENDERS=<dir> cargo test --release -p
//! massif-terrain --test erosion -- --ignored --nocapture renders`).

use massif_terrain::compile::{Compiled, compile};
use massif_terrain::engine::{Engine, Settings, never};
use massif_terrain::gpu::Gpu;
use massif_terrain::kernel::Grid;
use massif_terrain::model::Graph;
use massif_terrain::space::Space;
use std::time::Instant;

fn compiled(g: &Graph, size: u32, sim: u32) -> Compiled {
    let (c, diags) = compile(g, Space::new(size), sim);
    assert!(diags.iter().all(|d| d.severity != massif_terrain::compile::Severity::Error), "{diags:?}");
    c
}

fn engine(gpu: bool) -> Engine {
    match gpu.then(Gpu::headless).flatten() {
        Some(g) => Engine::with_gpu(g, Settings { cache_mb: 2048 }),
        None => Engine::new(Settings { cache_mb: 2048 }),
    }
}

fn shade(g: &Grid, sea: f32, mask: Option<&Grid>) -> Vec<[u8; 3]> {
    let mut rgb = massif_terrain::preview::shade(g, sea);
    if let Some(m) = mask {
        massif_terrain::preview::overlay(&mut rgb, m, [236, 192, 64], 0.75);
    }
    rgb
}

fn write(path: &std::path::Path, rgb: &[[u8; 3]], w: u32, h: u32) {
    let file = std::fs::File::create(path).expect("the picture can be written");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(rgb.as_flattened()).unwrap();
}

/// Pictures `n` a side laid out in `cols` columns, each halved.
fn sheet(path: &std::path::Path, pics: &[Vec<[u8; 3]>], n: u32, cols: u32) {
    let h = n / 2;
    let rows = (pics.len() as u32).div_ceil(cols);
    let (w, ht) = (h * cols, h * rows);
    let mut out = vec![[24u8; 3]; (w * ht) as usize];
    for (i, p) in pics.iter().enumerate() {
        let (ox, oz) = ((i as u32 % cols) * h, (i as u32 / cols) * h);
        for z in 0..h {
            for x in 0..h {
                let s = |dx: u32, dz: u32| p[((2 * z + dz) * n + 2 * x + dx) as usize];
                let c = [0, 1, 2].map(|q| ((s(0, 0)[q] as u32 + s(1, 0)[q] as u32 + s(0, 1)[q] as u32 + s(1, 1)[q] as u32) / 4) as u8);
                out[((oz + z) * w + ox + x) as usize] = c;
            }
        }
    }
    write(path, &out, w, ht);
}

/// A graph from JSON text, with `{node}` standing for the erosion chain's
/// input.
fn graph(text: &str) -> Graph {
    Graph::from_json(text).unwrap_or_else(|e| panic!("{e}: {text}"))
}

/// Renders a graph's `before` and `after` nodes (and masks of `after`)
/// into `MASSIF_EROSION_RENDERS`, named `<name>-*.png`.
fn render(name: &str, text: &str, before: &str, after: &str, masks: &[&str]) {
    let Ok(dir) = std::env::var("MASSIF_EROSION_RENDERS") else { return };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    let px: u32 = std::env::var("MASSIF_EROSION_PX").ok().and_then(|s| s.parse().ok()).unwrap_or(1024);
    let sim: u32 = std::env::var("MASSIF_EROSION_SIM").ok().and_then(|s| s.parse().ok()).unwrap_or(2048);
    let gpu = std::env::var("MASSIF_EROSION_CPU").is_err();
    let g = graph(text);
    let c = compiled(&g, 8192, sim);
    let e = engine(gpu);
    let lod = c.space.lod_for(px);
    let whole = c.space.whole(lod);
    let b = e.region(&c, c.source(before, None).unwrap(), lod, whole, &never).unwrap();
    let started = Instant::now();
    let a = e.region(&c, c.source(after, None).unwrap(), lod, whole, &never).unwrap();
    let ms = started.elapsed().as_secs_f64() * 1000.0;
    let sea = c.space.sea_level;
    let (pb, pa) = (shade(&b, sea, None), shade(&a, sea, None));
    write(&dir.join(format!("{name}-before.png")), &pb, b.rect.w, b.rect.h);
    write(&dir.join(format!("{name}-after.png")), &pa, a.rect.w, a.rect.h);
    let mut pics = vec![pb, pa];
    for m in masks {
        if *m == "~water" {
            // The water, in blue, where it lies over the ground.
            let w = e.region(&c, c.source(after, Some("water")).unwrap(), lod, whole, &never).unwrap();
            let wet = Grid::new(lod, whole, w.data.iter().zip(&a.data).map(|(w, h)| if w - h > 0.25 { 1.0 } else { 0.0 }).collect());
            let mut rgb = shade(&a, sea, None);
            massif_terrain::preview::overlay(&mut rgb, &wet, [40, 110, 200], 0.85);
            pics.push(rgb);
            continue;
        }
        let g = e.region(&c, c.source(after, Some(m)).unwrap(), lod, whole, &never).unwrap();
        let mean = g.data.iter().sum::<f32>() / g.data.len() as f32;
        println!("  {m}: {:?}, mean {mean:.3}", g.range());
        pics.push(shade(&a, sea, Some(&g)));
    }
    sheet(&dir.join(format!("{name}-sheet.png")), &pics, a.rect.w, 2);
    let (lo, hi) = b.range();
    let (alo, ahi) = a.range();
    let on = if e.counters.gpu_globals.load(std::sync::atomic::Ordering::Relaxed) > 0 { e.gpu_name().unwrap_or("?") } else { "the CPU" };
    println!("{name}: {ms:.0} ms on {on}; before {lo:.0}–{hi:.0}, after {alo:.0}–{ahi:.0}");
}

/// Extra settings for the node `er`, from `MASSIF_EROSION_PARAMS`
/// (`"strength": 2, …`), to try settings without rebuilding.
fn extra() -> String {
    std::env::var("MASSIF_EROSION_PARAMS").map(|s| format!(", \"params\": {{ {s} }}")).unwrap_or_default()
}

/// The shapes of M2 the erosion is judged on.
const ALPINE: &str = r#""shape": { "type": "mountain.alpine" }"#;
const RANGE: &str = r#""shape": { "type": "mountain.range", "params": { "spine": [ { "x": 0.1, "z": 0.7 }, { "x": 0.35, "z": 0.45, "height": 1.3 }, { "x": 0.6, "z": 0.42, "width": 1.4 }, { "x": 0.9, "z": 0.2, "height": 0.7 } ], "height": 240, "width": 1900 } }"#;
const SEA: &str = r#""coast": { "type": "coast.coastline", "params": { "land": 0.6, "scale": 7000, "height": 90 } },
    "alps": { "type": "mountain.alpine", "inputs": { "area": "inner" }, "params": { "base": 0, "height": 200 } },
    "inner": { "type": "adjust.levels", "inputs": { "in": "coast.land" }, "params": { "in_low": 0.5, "in_high": 1, "out_low": 0, "out_high": 1 } },
    "far": { "type": "adjust.blur", "inputs": { "in": "inner" }, "params": { "radius": 900 } },
    "shape": { "type": "combine.blend", "inputs": { "a": "coast", "b": "alps", "mask": "far" }, "params": { "mode": "add" } }"#;
const MESAS: &str = r#""m": { "type": "plateau.mesa", "params": { "height": 70, "scale": 1200, "base": 110 } },
    "shape": { "type": "valley.canyon", "inputs": { "height": "m" }, "params": { "depth": 40, "width": 180, "scale": 2400 } }"#;

/// Renders of every erosion node on the shapes it suits (ignored by
/// default; `MASSIF_EROSION_RENDERS=<dir>`, `MASSIF_EROSION_ONLY=<names>`).
#[test]
#[ignore]
fn node_renders() {
    let only = std::env::var("MASSIF_EROSION_ONLY").unwrap_or_default();
    // Name, shape, seed, the chain from `shape` to `er` (more nodes), the
    // node shown before, masks of `er`.
    type Case<'a> = (&'a str, &'a str, u32, &'a str, &'a str, &'a [&'a str]);
    let cases: &[Case] = &[
        ("stream-alpine", ALPINE, 13, r#""er": { "type": "erosion.stream", "inputs": { "height": "shape" } }"#, "shape", &["flow", "wear", "deposition"]),
        ("stream-range", RANGE, 11, r#""er": { "type": "erosion.stream", "inputs": { "height": "shape" } }"#, "shape", &["flow", "wear", "deposition"]),
        ("stream-sea", SEA, 18, r#""er": { "type": "erosion.stream", "inputs": { "height": "shape" } }"#, "shape", &["flow", "wear", "deposition"]),
        ("stream-mesas", MESAS, 22, r#""er": { "type": "erosion.stream", "inputs": { "height": "shape" }, "params": { "rebuild": 0, "strength": 0.05 } }"#, "shape", &["flow", "wear", "deposition"]),
        ("particle-alpine", ALPINE, 13, r#""st": { "type": "erosion.stream", "inputs": { "height": "shape" } }, "er": { "type": "erosion.particle", "inputs": { "height": "st" } }"#, "st", &["flow", "wear", "deposition"]),
        ("particle-mesas", MESAS, 22, r#""er": { "type": "erosion.particle", "inputs": { "height": "shape" }, "params": { "rain": 2 } }"#, "shape", &["flow", "wear", "deposition"]),
        ("deposit-range", RANGE, 11, r#""st": { "type": "erosion.stream", "inputs": { "height": "shape" } }, "er": { "type": "sediment.deposit", "inputs": { "height": "st" } }"#, "st", &["deposition", "wear", "sediment"]),
        ("glacier-alpine", ALPINE, 13, r#""st": { "type": "erosion.stream", "inputs": { "height": "shape" } }, "er": { "type": "ice.glacier", "inputs": { "height": "st" }, "params": { "ela": 170 } }"#, "st", &["ice", "wear", "deposition"]),
        ("glacier-sea", SEA, 18, r#""st": { "type": "erosion.stream", "inputs": { "height": "shape" } }, "er": { "type": "ice.glacier", "inputs": { "height": "st" }, "params": { "ela": 130 } }"#, "st", &["ice", "wear", "deposition"]),
        ("wind-mesas", MESAS, 22, r#""er": { "type": "wind.erosion", "inputs": { "height": "shape" }, "params": { "direction": 30, "abrasion": 1 } }"#, "shape", &["sand", "wear"]),
        ("rivers-sea", SEA, 18, r#""st": { "type": "erosion.stream", "inputs": { "height": "shape" } }, "er": { "type": "water.rivers", "inputs": { "height": "st" } }"#, "st", &["rivers", "~water"]),
        ("lakes-alpine", ALPINE, 13, r#""er": { "type": "water.lakes", "inputs": { "height": "shape" } }"#, "shape", &["lakes", "~water"]),
        ("sea-sea", SEA, 18, r#""er": { "type": "water.sea", "inputs": { "height": "shape" }, "params": { "level": 75 } }"#, "shape", &["shore", "~water"]),
        ("thermal-mesas", MESAS, 22, r#""cap": { "type": "mask.height", "inputs": { "height": "shape" }, "params": { "from": 160, "to": 400, "softness": 4 } }, "er": { "type": "erosion.thermal", "inputs": { "height": "shape", "hardness": "cap" }, "params": { "angle": 30, "iterations": 200 } }"#, "shape", &["talus"]),
        ("strata-range", RANGE, 11, r#""st": { "type": "erosion.stream", "inputs": { "height": "shape" } }, "er": { "type": "erosion.thermal", "inputs": { "height": "st" }, "params": { "angle": 32, "iterations": 300, "strata": 10 } }"#, "st", &["talus"]),
        ("alps-chain", ALPINE, 13, r#""st": { "type": "erosion.stream", "inputs": { "height": "shape" } },
            "th": { "type": "erosion.thermal", "inputs": { "height": "st" }, "params": { "angle": 34, "iterations": 200, "strata": 8 } },
            "pa": { "type": "erosion.particle", "inputs": { "height": "th" } },
            "er": { "type": "water.rivers", "inputs": { "height": "pa" }, "params": { "threshold": 0.45 } }"#, "shape", &["rivers", "~water"]),
    ];
    for (name, shape, seed, chain, before, masks) in cases {
        if !only.is_empty() && !only.split(',').any(|o| o == *name) {
            continue;
        }
        let text = format!(r#"{{ "terrain": {{ "size": 8192, "seed": {seed} }}, "nodes": {{ {shape}, {chain},
            "out": {{ "type": "output.map", "inputs": {{ "height": "er" }} }} }} }}"#);
        render(name, &text, before, "er", masks);
    }
}

#[test]
#[ignore]
fn renders() {
    let only = std::env::var("MASSIF_EROSION_ONLY").unwrap_or_default();
    let node = std::env::var("MASSIF_EROSION_NODE").unwrap_or_else(|_| "erosion.stream".into());
    let shapes: &[(&str, &str, u32)] = &[
        ("alpine", r#""shape": { "type": "mountain.alpine" }"#, 13),
        ("hills", r#""shape": { "type": "noise.fbm", "params": { "scale": 3000, "height": 250, "base": 60, "octaves": 4 } }"#, 3),
        ("range", r#""shape": { "type": "mountain.range", "params": { "spine": [ { "x": 0.1, "z": 0.7 }, { "x": 0.35, "z": 0.45, "height": 1.3 }, { "x": 0.6, "z": 0.42, "width": 1.4 }, { "x": 0.9, "z": 0.2, "height": 0.7 } ], "height": 240, "width": 1900 } }"#, 11),
        ("sea", r#""coast": { "type": "coast.coastline", "params": { "land": 0.6, "scale": 7000, "height": 90 } },
            "alps": { "type": "mountain.alpine", "inputs": { "area": "inner" }, "params": { "base": 0, "height": 200 } },
            "inner": { "type": "adjust.levels", "inputs": { "in": "coast.land" }, "params": { "in_low": 0.5, "in_high": 1, "out_low": 0, "out_high": 1 } },
            "far": { "type": "adjust.blur", "inputs": { "in": "inner" }, "params": { "radius": 900 } },
            "shape": { "type": "combine.blend", "inputs": { "a": "coast", "b": "alps", "mask": "far" }, "params": { "mode": "add" } }"#, 18),
        ("mesas", r#""m": { "type": "plateau.mesa", "params": { "height": 70, "scale": 1200, "base": 110 } },
            "shape": { "type": "valley.canyon", "inputs": { "height": "m" }, "params": { "depth": 40, "width": 180, "scale": 2400 } }"#, 22),
    ];
    for (name, nodes, seed) in shapes {
        if !only.is_empty() && !only.split(',').any(|o| o == *name) {
            continue;
        }
        let text = format!(r#"{{ "terrain": {{ "size": 8192, "seed": {seed} }}, "nodes": {{ {nodes},
            "er": {{ "type": "{node}", "inputs": {{ "height": "shape" }}{} }},
            "out": {{ "type": "output.map", "inputs": {{ "height": "er" }} }} }} }}"#, extra());
        let masks: Vec<&str> = std::env::var("MASSIF_EROSION_MASKS").map(|s| s.split(',').map(|m| &*m.to_string().leak()).collect()).unwrap_or_else(|_| vec!["flow", "wear", "deposition"]);
        render(&format!("{}-{name}", node.replace('.', "-")), &text, "shape", "er", &masks);
    }
}

/// The share of samples farther apart than `tolerance`.
fn off(a: &Grid, b: &Grid, tolerance: f32) -> f32 {
    assert_eq!(a.rect, b.rect);
    a.data.iter().zip(&b.data).filter(|(x, y)| (*x - *y).abs() > tolerance).count() as f32 / a.data.len() as f32
}

fn whole(e: &Engine, c: &Compiled, node: &str, port: Option<&str>) -> Grid {
    let lod = c.sim_lod();
    e.region(c, c.source(node, port).unwrap(), lod, c.space.whole(lod), &never).unwrap()
}

/// Ridged peaks over a tilted plane, 2048 blocks simulated at 256.
fn peaks(more: &str) -> Graph {
    graph(&format!(
        r#"{{ "terrain": {{ "size": 2048, "seed": 5 }}, "nodes": {{
            "peaks": {{ "type": "noise.fbm", "params": {{ "style": "ridged", "scale": 400, "height": 120, "base": 70 }} }},
            "tilt": {{ "type": "pattern.gradient", "params": {{ "height": 40 }} }},
            "land": {{ "type": "combine.blend", "inputs": {{ "a": "peaks", "b": "tilt" }}, "params": {{ "mode": "add" }} }}{more} }} }}"#
    ))
}

#[test]
fn flow_drains_the_whole_terrain_alike_on_the_card() {
    let g = peaks(r#", "flow": { "type": "water.flow", "inputs": { "height": "land" } }"#);
    let c = compiled(&g, 2048, 256);
    let cpu = whole(&engine(false), &c, "flow", None);
    let (lo, hi) = cpu.range();
    assert!(lo >= 0.0 && hi <= 1.0 && hi > 0.8, "{lo} {hi}");
    let gpu_engine = engine(true);
    if gpu_engine.gpu_name().is_none() {
        return;
    }
    let gpu = whole(&gpu_engine, &c, "flow", None);
    // The card's relief differs from the CPU's by 1e-4 or so, which turns
    // the water at a few flat places: the masks agree but there.
    assert!(off(&cpu, &gpu, 0.01) < 0.002, "{}", off(&cpu, &gpu, 0.01));
    assert_eq!(gpu_engine.counters.gpu_globals.load(std::sync::atomic::Ordering::Relaxed), 1);
}

fn mean(g: &Grid) -> f32 {
    g.data.iter().map(|&v| v as f64).sum::<f64>() as f32 / g.data.len() as f32
}

#[test]
fn stream_erosion_rebuilds_or_cuts_and_matches_on_the_card() {
    let g = peaks(
        r#", "built": { "type": "erosion.stream", "inputs": { "height": "land" }, "params": { "iterations": 60 } },
            "cut": { "type": "erosion.stream", "inputs": { "height": "land" }, "params": { "iterations": 60, "rebuild": 0, "strength": 0.2 } }"#,
    );
    let c = compiled(&g, 2048, 256);
    let cpu = engine(false);
    let land = whole(&cpu, &c, "land", None);
    let built = whole(&cpu, &c, "built", None);
    let cut = whole(&cpu, &c, "cut", None);
    // Rebuilt, as much land stands as before; cut, less.
    assert!((mean(&built) - mean(&land)).abs() < 0.03 * mean(&land), "{} {}", mean(&built), mean(&land));
    assert!(mean(&cut) < mean(&land) - 1.0, "{} {}", mean(&cut), mean(&land));
    for port in ["flow", "wear", "deposition", "sediment"] {
        let (lo, hi) = whole(&cpu, &c, "built", Some(port)).range();
        assert!(lo >= 0.0 && hi <= 1.0 && hi > 0.3, "{port}: {lo} {hi}");
    }
    let gpu = engine(true);
    if gpu.gpu_name().is_none() {
        return;
    }
    for node in ["built", "cut"] {
        let a = whole(&cpu, &c, node, None);
        let b = whole(&gpu, &c, node, None);
        // Erosion amplifies the card's small differences in the relief it
        // starts from where water hesitates between two ways: most of the
        // terrain agrees within a block.
        let share = off(&a, &b, 1.0);
        assert!(share < 0.05, "{node}: {share} of the samples differ by more than a block");
        assert!((mean(&a) - mean(&b)).abs() < 0.5, "{node}: {} {}", mean(&a), mean(&b));
    }
    assert_eq!(gpu.counters.gpu_globals.load(std::sync::atomic::Ordering::Relaxed), 2);
}

/// Evaluates `node` (port `port`) of the peaks graph extended by `more` on
/// the CPU and, when there is one, on the graphics card; the card's
/// engine is given back to check its counters.
fn both(more: &str, node: &str, port: Option<&str>) -> (Grid, Option<Grid>, Engine) {
    let g = peaks(more);
    let c = compiled(&g, 2048, 256);
    let cpu = whole(&engine(false), &c, node, port);
    let gpu_engine = engine(true);
    let gpu = gpu_engine.gpu_name().is_some().then(|| whole(&gpu_engine, &c, node, port));
    (cpu, gpu, gpu_engine)
}

fn ran_on_card(e: &Engine) -> bool {
    e.counters.gpu_globals.load(std::sync::atomic::Ordering::Relaxed) > 0
}

#[test]
#[ignore = "written before builds resumed and not yet tuned: part of 1.2's erosion milestone (T3)"]
fn particles_wear_gullies_and_match_on_the_card() {
    let more = r#", "er": { "type": "erosion.particle", "inputs": { "height": "land" }, "params": { "rain": 0.5 } }"#;
    let g = peaks(more);
    let c = compiled(&g, 2048, 256);
    let cpu = engine(false);
    let land = whole(&cpu, &c, "land", None);
    let er = whole(&cpu, &c, "er", None);
    // Soil moves; what drops into the sea and off the edges goes.
    assert!((mean(&er) - mean(&land)).abs() < 1.0, "{} {}", mean(&er), mean(&land));
    assert!(er.data.iter().zip(&land.data).any(|(a, b)| (a - b).abs() > 0.5), "the drops wore nothing");
    for port in ["flow", "wear", "deposition"] {
        let (lo, hi) = whole(&cpu, &c, "er", Some(port)).range();
        assert!(lo >= 0.0 && hi <= 1.0 && hi > 0.5, "{port}: {lo} {hi}");
    }
    let (a, b, e) = both(more, "er", None);
    if let Some(b) = b {
        assert!(ran_on_card(&e));
        let share = off(&a, &b, 0.5);
        assert!(share < 0.05, "{share} of the samples differ by more than half a block");
    }
}

#[test]
fn the_sea_comes_in_from_the_edge_only() {
    let more = r#", "sea": { "type": "water.sea", "inputs": { "height": "land" }, "params": { "level": 120 } },
        "open": { "type": "water.sea", "inputs": { "height": "land" }, "params": { "level": 120, "connected": false } }"#;
    let g = peaks(more);
    let c = compiled(&g, 2048, 256);
    let cpu = engine(false);
    let land = whole(&cpu, &c, "land", None);
    let (sea, open) = (whole(&cpu, &c, "sea", Some("water")), whole(&cpu, &c, "open", Some("water")));
    let wet = |w: &Grid| w.data.iter().zip(&land.data).filter(|(w, h)| *w > *h).count();
    assert!(wet(&sea) > 0 && wet(&sea) <= wet(&open), "{} {}", wet(&sea), wet(&open));
    for ((s, o), h) in sea.data.iter().zip(&open.data).zip(&land.data) {
        assert!(*s == 120.0 || *s <= h - 63.0);
        assert!((*h < 120.0) == (*o == 120.0));
    }
    let (a, b, e) = both(more, "sea", Some("water"));
    if let Some(b) = b {
        assert!(ran_on_card(&e));
        assert!(off(&a, &b, 1e-3) < 0.002, "{}", off(&a, &b, 1e-3));
    }
}

#[test]
fn lakes_fill_hollows_to_where_they_spill() {
    let more = r#", "lakes": { "type": "water.lakes", "inputs": { "height": "land" } },
        "full": { "type": "water.lakes", "inputs": { "height": "land" }, "params": { "amount": 1 } }"#;
    let g = peaks(more);
    let c = compiled(&g, 2048, 256);
    let cpu = engine(false);
    let land = whole(&cpu, &c, "land", None);
    let (lakes, ground, full) = (whole(&cpu, &c, "lakes", Some("water")), whole(&cpu, &c, "lakes", None), whole(&cpu, &c, "full", None));
    assert_eq!(ground.data, land.data, "lakes leave the ground as it is at amount 0");
    let wet = lakes.data.iter().zip(&land.data).filter(|(w, h)| *w > *h).count();
    assert!(wet > 0, "no lake");
    // Filled with ground, the hollows are gone: the ground only rose.
    assert!(full.data.iter().zip(&land.data).all(|(f, h)| f >= h));
    assert!(mean(&full) > mean(&land));
    let (a, b, e) = both(more, "lakes", Some("water"));
    if let Some(b) = b {
        assert!(ran_on_card(&e));
        assert!(off(&a, &b, 1e-3) < 0.002, "{}", off(&a, &b, 1e-3));
    }
}

#[test]
fn rivers_dig_their_beds_and_hold_water() {
    let more = r#", "riv": { "type": "water.rivers", "inputs": { "height": "land" }, "params": { "threshold": 0.3, "width": 24, "depth": 6 } }"#;
    let g = peaks(more);
    let c = compiled(&g, 2048, 256);
    let cpu = engine(false);
    let land = whole(&cpu, &c, "land", None);
    let (dug, mask, water) = (whole(&cpu, &c, "riv", None), whole(&cpu, &c, "riv", Some("rivers")), whole(&cpu, &c, "riv", Some("water")));
    assert!(dug.data.iter().zip(&land.data).all(|(d, h)| d <= h), "rivers never raise the ground");
    assert!(mask.data.iter().filter(|&&m| m >= 1.0).count() > 50, "no river");
    let wet: Vec<usize> = (0..water.data.len()).filter(|&k| water.data[k] > dug.data[k]).collect();
    assert!(wet.len() > 50, "no water in the rivers");
    let (a, b, e) = both(more, "riv", None);
    if let Some(b) = b {
        assert!(ran_on_card(&e));
        assert!(off(&a, &b, 0.5) < 0.05, "{}", off(&a, &b, 0.5));
    }
}

#[test]
#[ignore = "written before builds resumed and not yet tuned: part of 1.2's erosion milestone (T3)"]
fn sediment_settles_at_the_feet_of_slopes() {
    let more = r#", "sed": { "type": "sediment.deposit", "inputs": { "height": "land" }, "params": { "amount": 10, "iterations": 60 } }"#;
    let g = peaks(more);
    let c = compiled(&g, 2048, 256);
    let cpu = engine(false);
    let land = whole(&cpu, &c, "land", None);
    let sed = whole(&cpu, &c, "sed", None);
    let dep = whole(&cpu, &c, "sed", Some("deposition"));
    assert!((mean(&sed) - mean(&land)).abs() < 1.0, "{} {}", mean(&sed), mean(&land));
    assert!(dep.range().1 > 0.3, "nothing settled: {:?}", dep.range());
    let (a, b, e) = both(more, "sed", None);
    if let Some(b) = b {
        assert!(ran_on_card(&e));
        assert!(off(&a, &b, 1.0) < 0.05, "{}", off(&a, &b, 1.0));
    }
}

#[test]
fn glaciers_grow_above_the_snow_line_and_scour() {
    let more = r#", "ice": { "type": "ice.glacier", "inputs": { "height": "land" }, "params": { "ela": 120, "iterations": 300 } }"#;
    let g = peaks(more);
    let c = compiled(&g, 2048, 256);
    let cpu = engine(false);
    let land = whole(&cpu, &c, "land", None);
    let carved = whole(&cpu, &c, "ice", None);
    let ice = whole(&cpu, &c, "ice", Some("ice"));
    assert!(ice.range().1 > 0.2, "no ice: {:?}", ice.range());
    assert!(mean(&carved) < mean(&land) + 0.5, "{} {}", mean(&carved), mean(&land));
    assert!(carved.data.iter().zip(&land.data).any(|(a, b)| b - a > 1.0), "the ice wore nothing");
    let (a, b, e) = both(more, "ice", None);
    if let Some(b) = b {
        assert!(ran_on_card(&e));
        assert!(off(&a, &b, 1.0) < 0.05, "{}", off(&a, &b, 1.0));
    }
}

#[test]
fn wind_blows_sand_into_dunes() {
    let more = r#", "flat": { "type": "pattern.constant", "params": { "value": 80 } },
        "dunes": { "type": "wind.erosion", "inputs": { "height": "flat" }, "params": { "iterations": 200, "sand_depth": 6 } }"#;
    let g = peaks(more);
    let c = compiled(&g, 2048, 256);
    let cpu = engine(false);
    let d = whole(&cpu, &c, "dunes", None);
    let (lo, hi) = d.range();
    // Sand gathered into ridges and hollows, not left as a sheet.
    assert!(hi - lo > 3.0, "{lo} {hi}");
    let sand: f32 = d.data.iter().map(|v| v - 80.0).sum::<f32>() / d.data.len() as f32;
    assert!(sand > 2.0 && sand < 7.5, "{sand} blocks of sand left on average");
    let (a, b, e) = both(more, "dunes", None);
    if let Some(b) = b {
        assert!(ran_on_card(&e));
        assert!((mean(&a) - mean(&b)).abs() < 0.2, "{} {}", mean(&a), mean(&b));
    }
}

#[test]
fn hard_rock_does_not_crumble() {
    let more = r#", "one": { "type": "pattern.constant", "params": { "value": 1 } },
        "worn": { "type": "erosion.thermal", "inputs": { "height": "land", "hardness": "one" }, "params": { "angle": 20 } }"#;
    let g = peaks(more);
    let c = compiled(&g, 2048, 256);
    let cpu = engine(false);
    let land = whole(&cpu, &c, "land", None);
    assert_eq!(whole(&cpu, &c, "worn", None).data, land.data);
    let (a, b, e) = both(more, "worn", None);
    if let Some(b) = b {
        assert!(ran_on_card(&e));
        assert!(off(&a, &b, 0.01) == 0.0);
    }
}

/// The share of samples steeper than `degrees`.
fn steeper(g: &Grid, spacing: f32, degrees: f32) -> f32 {
    let n = g.rect.w as usize;
    let limit = degrees.to_radians().tan() * spacing;
    let mut count = 0;
    for z in 0..n - 1 {
        for x in 0..n - 1 {
            let k = z * n + x;
            if (g.data[k + 1] - g.data[k]).abs().max((g.data[k + n] - g.data[k]).abs()) > limit {
                count += 1;
            }
        }
    }
    count as f32 / ((n - 1) * (n - 1)) as f32
}

#[test]
#[ignore = "written before builds resumed and not yet tuned: part of 1.2's erosion milestone (T3)"]
fn strata_stand_as_cliffs_between_benches() {
    let more = r#", "plain": { "type": "erosion.thermal", "inputs": { "height": "land" }, "params": { "angle": 30, "iterations": 150 } },
        "beds": { "type": "erosion.thermal", "inputs": { "height": "land" }, "params": { "angle": 30, "iterations": 150, "strata": 12 } }"#;
    let g = peaks(more);
    let c = compiled(&g, 2048, 256);
    let cpu = engine(false);
    let (plain, beds) = (whole(&cpu, &c, "plain", None), whole(&cpu, &c, "beds", None));
    // Hard beds keep cliffs where one rock throughout wears down to its
    // talus; the soft beds between are benches.
    let (sp, sb) = (steeper(&plain, 8.0, 45.0), steeper(&beds, 8.0, 45.0));
    assert!(sb > sp * 1.5 + 0.001, "cliffs: {sb} with strata, {sp} without");
    let (a, b, e) = both(more, "beds", None);
    if let Some(b) = b {
        assert!(ran_on_card(&e));
        assert!(off(&a, &b, 0.5) < 0.02, "{}", off(&a, &b, 0.5));
    }
}

/// Erosion (version 2): it cuts valleys, lays down what it cut, gives
/// masks from 0 to 1, the same each time and window by window.
#[test]
fn erosion_cuts_and_lays_down_the_same_each_time_and_window_by_window() {
    use massif_terrain::space::Rect;
    let g = peaks(
        r#", "er": { "type": "erosion.stream@2", "inputs": { "height": "land" }, "params": { "duration": 2 } },
            "kept": { "type": "erosion.stream@2", "inputs": { "height": "land" }, "params": { "duration": 2, "removal": 0 } },
            "gone": { "type": "erosion.stream@2", "inputs": { "height": "land" }, "params": { "duration": 2, "removal": 1 } }"#,
    );
    let c = compiled(&g, 2048, 256);
    let e = engine(false);
    let land = whole(&e, &c, "land", None);
    let er = whole(&e, &c, "er", None);
    assert!(mean(&er) < mean(&land) - 1.0, "{} {}", mean(&er), mean(&land));
    // Kept sediment fills the valleys: more land stands than when all of it leaves.
    assert!(mean(&whole(&e, &c, "kept", None)) > mean(&whole(&e, &c, "gone", None)) + 0.5);
    for port in ["flow", "wear", "deposition", "sediment"] {
        let (lo, hi) = whole(&e, &c, "er", Some(port)).range();
        assert!(lo >= 0.0 && hi <= 1.0 && hi > 0.3, "{port}: {lo} {hi}");
    }
    assert_eq!(whole(&engine(false), &c, "er", None).data, er.data, "the same each time");
    // At full detail, two windows side by side are the window over both.
    let out = c.source("er", None).unwrap();
    let both = engine(false).region(&c, out, 0, Rect::new(900, 700, 256, 128), &never).unwrap();
    for x in [900, 1028] {
        let w = engine(false).region(&c, out, 0, Rect::new(x, 700, 128, 128), &never).unwrap();
        for z in 700..828 {
            for dx in 0..128 {
                assert_eq!(w.at(x + dx, z), both.at(x + dx, z), "({}, {z})", x + dx);
            }
        }
    }
}

/// Erosion makes dendritic valleys out of noise in a fraction of a second.
#[test]
fn erosion_is_quick() {
    let g = peaks(r#", "er": { "type": "erosion.stream@2", "inputs": { "height": "land" } }"#);
    let c = compiled(&g, 4096, 512);
    // The best of two runs, each on an engine of its own, under a bound
    // loose enough for a machine busy with other builds (it takes about
    // 0.15 s alone): what it guards against is a hundred times slower.
    let mut ms = f64::MAX;
    for _ in 0..2 {
        let e = engine(false);
        whole(&e, &c, "land", None);
        let t = Instant::now();
        whole(&e, &c, "er", None);
        ms = ms.min(t.elapsed().as_secs_f64() * 1000.0);
    }
    eprintln!("erosion at 512²: {ms:.0} ms");
    assert!(ms < 15000.0, "{ms} ms");
}

/// Timings of Erosion against Stream erosion (ignored):
/// `MASSIF_EROSION_SIDE=1024 MASSIF_EROSION_NODE=erosion.stream@2 cargo
/// test --release -p massif-terrain --test erosion -- --ignored
/// --nocapture erosion_timing`, under `/usr/bin/time` for the CPU time.
#[test]
#[ignore]
fn erosion_timing() {
    let side: u32 = std::env::var("MASSIF_EROSION_SIDE").ok().and_then(|s| s.parse().ok()).unwrap_or(1024);
    let node = std::env::var("MASSIF_EROSION_NODE").unwrap_or_else(|_| "erosion.stream@2".into());
    let g = graph(&format!(
        r#"{{ "terrain": {{ "size": {size}, "seed": 5 }}, "nodes": {{
            "land": {{ "type": "mountain.rounded", "params": {{ "height": 200, "peak_spacing": 1500, "coverage": 1 }} }},
            "er": {{ "type": "{node}", "inputs": {{ "height": "land.height" }} }} }} }}"#,
        size = side * 8
    ));
    let c = compiled(&g, side * 8, side);
    let mut best = f64::MAX;
    for _ in 0..3 {
        let e = engine(false);
        whole(&e, &c, "land", None);
        let t = Instant::now();
        whole(&e, &c, "er", None);
        best = best.min(t.elapsed().as_secs_f64() * 1000.0);
    }
    println!("{node} at {side}²: best of 3 {best:.0} ms");
}

/// Peaks steep enough for rock to fall, 2048 blocks simulated at 512.
fn steep(more: &str) -> Graph {
    graph(&format!(
        r#"{{ "terrain": {{ "size": 2048, "seed": 5 }}, "nodes": {{
            "peaks": {{ "type": "noise.fbm", "params": {{ "style": "ridged", "scale": 500, "height": 260, "base": 70 }} }},
            "land": {{ "type": "erosion.stream@2", "inputs": {{ "height": "peaks" }}, "params": {{ "scale": 16 }} }}{more} }} }}"#
    ))
}

#[test]
fn micro_erosion_cuts_gullies_and_leaves_the_relief_whole() {
    let g = steep(r#", "micro": { "type": "erosion.micro", "inputs": { "height": "land.height" } }"#);
    let c = compiled(&g, 2048, 512);
    let e = engine(false);
    let land = whole(&e, &c, "land", None);
    let cut = whole(&e, &c, "micro", None);
    let gullies = whole(&e, &c, "micro", Some("wear"));
    // Gullies a few blocks deep on many slopes…
    let deep = cut.data.iter().zip(&land.data).filter(|(a, b)| *b - *a > 2.0).count() as f32 / cut.data.len() as f32;
    assert!(deep > 0.02, "{deep}");
    assert!(gullies.range().1 > 0.5, "{:?}", gullies.range());
    // …but the relief stays as it was: no sample moved further than the
    // scale, and the mean height barely.
    assert!(cut.data.iter().zip(&land.data).all(|(a, b)| (a - b).abs() < 64.0));
    assert!((mean(&cut) - mean(&land)).abs() < 1.5, "{} {}", mean(&cut), mean(&land));
    // The same again.
    let again = whole(&engine(false), &c, "micro", None);
    assert_eq!(cut.data, again.data);
}

#[test]
fn rock_slides_into_scree_at_the_angle_of_repose() {
    let g = steep(r#", "slide": { "type": "erosion.rockslide", "inputs": { "height": "land.height" }, "params": { "amount": 8, "removal": 0 } }"#);
    let c = compiled(&g, 2048, 512);
    let e = engine(false);
    let land = whole(&e, &c, "land", None);
    let slid = whole(&e, &c, "slide", None);
    let scree = whole(&e, &c, "slide", Some("scree"));
    let rock = whole(&e, &c, "slide", Some("rock"));
    assert!(scree.range().1 > 0.5, "no scree: {:?}", scree.range());
    assert!(rock.range().1 > 0.5, "no bare rock: {:?}", rock.range());
    // Faces worn back, their feet buried.
    assert!(slid.data.iter().zip(&land.data).any(|(a, b)| b - a > 2.0));
    assert!(slid.data.iter().zip(&land.data).any(|(a, b)| a - b > 2.0));
    // Rock is moved, not made or lost (none removed by rivers here, and
    // only what leaves at the terrain's edge).
    assert!((mean(&slid) - mean(&land)).abs() < 0.25, "{} {}", mean(&slid), mean(&land));
}

#[test]
fn glacial_valleys_scour_troughs_and_raise_nothing() {
    let g = steep(r#", "ice": { "type": "ice.valleys", "inputs": { "height": "land.height" }, "params": { "depth": 30, "width": 120, "smallest": 200 } }"#);
    let c = compiled(&g, 2048, 512);
    let e = engine(false);
    let land = whole(&e, &c, "land", None);
    let carved = whole(&e, &c, "ice", None);
    let troughs = whole(&e, &c, "ice", Some("ice"));
    assert!(troughs.range().1 > 0.9, "{:?}", troughs.range());
    assert!(carved.data.iter().zip(&land.data).all(|(a, b)| a <= &(b + 1e-3)), "the ice raised ground");
    let scoured = carved.data.iter().zip(&land.data).filter(|(a, b)| *b - *a > 5.0).count() as f32 / land.data.len() as f32;
    assert!(scoured > 0.01 && scoured < 0.6, "{scoured}");
    // The troughs' floors are broad: a sample scoured deepest has its
    // neighbours scoured nearly as deep across the trough.
    let n = land.rect.w as usize;
    let (k, _) = carved.data.iter().zip(&land.data).enumerate().map(|(k, (a, b))| (k, b - a)).filter(|(k, _)| k % n > 8 && k % n < n - 8 && k / n > 8 && k / n < n - 8).max_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
    let cut = |k: usize| land.data[k] - carved.data[k];
    let around = [k - 2, k + 2, k - 2 * n, k + 2 * n].iter().map(|&j| cut(j)).fold(f32::MAX, f32::min);
    assert!(around > 0.3 * cut(k), "{} around {}", cut(k), around);
}

/// The Eroded Massif composite at 2048² simulated in full: `cargo test
/// --release -p massif-terrain --test erosion -- --ignored --nocapture
/// eroded_massif_timing` (the best of three runs, each on a fresh engine).
#[test]
#[ignore]
fn eroded_massif_timing() {
    let g = graph(r#"{ "terrain": { "size": 2048, "seed": 5 }, "nodes": { "m": { "type": "massif:eroded-massif" }, "out": { "type": "output.map", "inputs": { "height": "m.height" } } } }"#);
    let c = compiled(&g, 2048, 2048);
    let mut best = f64::MAX;
    for _ in 0..3 {
        let e = engine(std::env::var("MASSIF_EROSION_CPU").is_err());
        let started = Instant::now();
        let lod = c.sim_lod();
        let h = e.region(&c, c.output("height").unwrap(), lod, c.space.whole(lod), &never).unwrap();
        best = best.min(started.elapsed().as_secs_f64());
        assert_eq!(h.rect.w, 2048);
    }
    println!("Eroded Massif, 2048² at a block a sample: {best:.2} s");
}

/// Erosion over a map finer than its simulation is refined window by
/// window: deeper detail than the simulation's grid, no seam where two
/// windows meet, and the same again.
#[test]
fn regional_erosion_refines_without_seams() {
    let g = graph(
        r#"{ "terrain": { "size": 4096, "seed": 5 }, "nodes": {
            "peaks": { "type": "noise.fbm", "params": { "style": "ridged", "scale": 900, "height": 200, "base": 70 } },
            "e": { "type": "erosion.stream@3", "inputs": { "height": "peaks" }, "params": { "scale": 8 } } } }"#,
    );
    let c = compiled(&g, 4096, 512);
    assert!(c.sim_lod() == 3);
    let e = engine(false);
    // Across the junction of the first two windows' cores, at x = 2048.
    let rect = massif_terrain::space::Rect::new(1920, 1920, 256, 256);
    let fine = e.region(&c, c.source("e", None).unwrap(), 0, rect, &never).unwrap();
    let coarse = e.whole(&c, c.source("e", None).unwrap(), 3, &never).unwrap();
    // Refined: it differs from the simulation brought smoothly to the blocks.
    let off = (0..rect.area()).filter(|&k| (fine.data[k] - coarse.bicubic((1920 + (k % 256) as i32) as f64 / 8.0, (1920 + (k / 256) as i32) as f64 / 8.0)).abs() > 0.5).count();
    assert!(off > rect.area() / 50, "{off}");
    // No seam: the steps across x = 2048 are no larger than elsewhere.
    let step = |x: usize| (0..256).map(|z| (fine.data[z * 256 + x + 1] - fine.data[z * 256 + x]).abs()).sum::<f32>() / 256.0;
    let at = step(127);
    let mut all: Vec<f32> = (0..255).filter(|&x| x != 127).map(step).collect();
    all.sort_by(f32::total_cmp);
    assert!(at <= all[all.len() - 3] * 1.2, "across the junction {at}, elsewhere up to {}", all[all.len() - 1]);
    let again = engine(false).region(&c, c.source("e", None).unwrap(), 0, rect, &never).unwrap();
    assert_eq!(fine.data, again.data);
}

/// Thermal erosion over a map finer than its simulation slides again in
/// each window at the blocks: slopes come to the talus angle a block at a
/// time, where the simulation's change brought to the blocks left the
/// input's steep detail standing; no seam where two windows meet.
#[test]
fn thermal_erosion_refines_to_the_talus_angle() {
    let g = graph(
        r#"{ "terrain": { "size": 4096, "seed": 5 }, "nodes": {
            "peaks": { "type": "noise.fbm", "params": { "style": "ridged", "scale": 300, "height": 300, "base": 70 } },
            "t": { "type": "erosion.thermal", "inputs": { "height": "peaks" }, "params": { "angle": 35, "iterations": 50 } } } }"#,
    );
    let c = compiled(&g, 4096, 512);
    assert!(c.sim_lod() == 3);
    let e = engine(false);
    let rect = massif_terrain::space::Rect::new(1920, 1920, 256, 256);
    let fine = e.region(&c, c.source("t", None).unwrap(), 0, rect, &never).unwrap();
    let input = e.region(&c, c.source("peaks", None).unwrap(), 0, rect, &never).unwrap();
    // Samples steeper than 1.5 × the talus slope to a neighbour.
    let steep = |h: &[f32]| (0..255 * 256).filter(|&k| k % 256 < 255 && ((h[k + 1] - h[k]).abs() > 1.05 || (h[k + 256] - h[k]).abs() > 1.05)).count();
    // The simulation's change brought to the blocks over the input, as
    // the window was before it slid again.
    let (t3, p3) = (e.whole(&c, c.source("t", None).unwrap(), 3, &never).unwrap(), e.whole(&c, c.source("peaks", None).unwrap(), 3, &never).unwrap());
    let enlarged: Vec<f32> = (0..rect.area()).map(|k| {
        let (u, v) = ((1920 + (k % 256) as i32) as f64 / 8.0, (1920 + (k / 256) as i32) as f64 / 8.0);
        input.data[k] + t3.bicubic(u, v) - p3.bicubic(u, v)
    }).collect();
    // The same erosion run whole at the blocks.
    let whole = compiled(&g, 4096, 4096);
    let native = engine(false).region(&whole, whole.source("t", None).unwrap(), 0, rect, &never).unwrap();
    let (before, after, real) = (steep(&enlarged), steep(&fine.data), steep(&native.data));
    eprintln!("steep: input {}, enlarged {before}, refined {after}, whole at the blocks {real}", steep(&input.data));
    // A few passes (the whole run slid the large slopes): a quarter fewer.
    assert!(after * 5 < before * 4, "steep enlarged {before}, refined {after}");
    let step = |x: usize| (0..256).map(|z| (fine.data[z * 256 + x + 1] - fine.data[z * 256 + x]).abs()).sum::<f32>() / 256.0;
    let at = step(127);
    let mut all: Vec<f32> = (0..255).filter(|&x| x != 127).map(step).collect();
    all.sort_by(f32::total_cmp);
    assert!(at <= all[all.len() - 3] * 1.2, "across the junction {at}, elsewhere up to {}", all[all.len() - 1]);
    let again = engine(false).region(&c, c.source("t", None).unwrap(), 0, rect, &never).unwrap();
    assert_eq!(fine.data, again.data);
}

/// A baked result reads back number for number, at its level, and the
/// Baked node gives it.
#[test]
fn a_baked_result_reads_back_the_same() {
    let dir = std::env::temp_dir().join(format!("massif-bake-{}", std::process::id()));
    let g = graph(r#"{ "terrain": { "size": 1024, "seed": 5 }, "nodes": { "peaks": { "type": "noise.fbm", "params": { "style": "ridged", "scale": 300, "height": 120, "base": 70 } }, "e": { "type": "erosion.stream@3", "inputs": { "height": "peaks" } } } }"#);
    let c = compiled(&g, 1024, 512);
    let e = engine(false);
    let path = dir.join("e.mbake");
    let lod = e.bake(&c, c.source("e", None).unwrap(), 512, &path, &never).unwrap();
    assert_eq!(lod, 1);
    let made = e.whole(&c, c.source("e", None).unwrap(), lod, &never).unwrap();
    let b = graph(&format!(r#"{{ "terrain": {{ "size": 1024 }}, "nodes": {{ "b": {{ "type": "input.baked", "params": {{ "file": "{}" }} }} }} }}"#, path.display()));
    let (cb, d) = massif_terrain::compile::compile_in(&b, massif_terrain::space::Space::new(1024), 512, std::sync::Arc::new(massif_terrain::files::DiskEnv::new(&dir)));
    assert!(d.is_empty(), "{d:?}");
    let read = engine(false).whole(&cb, cb.source("b", None).unwrap(), lod, &never).unwrap();
    assert_eq!(made.data, read.data);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Rivers' and lakes' water read at the blocks, finer than the simulation
/// that made it: no water stands more than a block above the ground of a
/// dry neighbour, as the game's water steps down (it hung in the air at
/// lakes' rims, the surface worked out coarser than the ground it lay on).
#[test]
fn water_does_not_hang_above_finer_ground() {
    let g = peaks(r#", "riv": { "type": "water.rivers", "inputs": { "height": "land" }, "params": { "lakes": 1.0, "threshold": 0.4 } }"#);
    let c = compiled(&g, 2048, 256);
    let e = engine(false);
    let rect = massif_terrain::space::Rect::new(512, 512, 512, 512);
    let ground = e.region(&c, c.source("riv", None).unwrap(), 0, rect, &never).unwrap();
    let water = e.region(&c, c.source("riv", Some("water")).unwrap(), 0, rect, &never).unwrap();
    let n = 512usize;
    let (mut wet, mut worst) = (0, 0.0f32);
    for z in 1..n - 1 {
        for x in 1..n - 1 {
            let k = z * n + x;
            let w = water.data[k];
            // Wet as the map is written: a hundredth of a block over its ground.
            if w <= ground.data[k] + 0.01 {
                continue;
            }
            wet += 1;
            for (dx, dz) in [(-1i32, 0i32), (1, 0), (0, -1), (0, 1)] {
                let j = (z as i32 + dz) as usize * n + (x as i32 + dx) as usize;
                // Over a dry neighbour: a block above its ground at most (a
                // river's water may fall from one wet sample to the next).
                if water.data[j] <= ground.data[j] + 0.01 {
                    worst = worst.max(w - ground.data[j]);
                }
            }
        }
    }
    assert!(wet > 100, "some water: {wet}");
    assert!(worst <= 1.01, "water hangs {worst} blocks over a dry neighbour");
}

/// The map's water as written holds on the map's own ground, whatever made
/// it: Rivers' water blended with none under a soft mask (a desert going
/// dry) stood at heights between the two, over lower dry columns.
#[test]
fn written_water_never_stands_over_a_lower_dry_column() {
    let g = peaks(
        r#", "riv": { "type": "water.rivers", "inputs": { "height": "land" }, "params": { "lakes": 1.0, "threshold": 0.4 } },
            "none": { "type": "pattern.constant", "params": { "value": -64 } },
            "dry": { "type": "pattern.gradient", "params": { "height": 1 } },
            "water": { "type": "combine.blend", "inputs": { "a": "riv.water", "b": "none", "mask": "dry" } },
            "out": { "type": "output.map", "inputs": { "height": "riv.height", "water": "water" } }"#,
    );
    let c = compiled(&g, 2048, 256);
    let e = engine(false);
    let (extent, out) = massif_terrain::world::outputs_in(&e, &c, 0, massif_terrain::space::Rect::new(256, 256, 1024, 1024), &never).unwrap();
    let (h, w) = (out.heights.unwrap(), out.water.unwrap());
    // The columns as Apply writes them, block x at the middle of its cell
    // half a block past the first sample: the ground sampled between the
    // samples, the water the nearest sample's.
    let n = w.n;
    let column = |x: usize, z: usize| {
        let (u, v) = extent.grid(extent.x0 + x as f64 + 1.0, extent.z0 + z as f64 + 1.0);
        (h.sample(u, v), w.at(u.round().max(0.0) as usize, v.round().max(0.0) as usize))
    };
    let (mut wet, mut worst) = (0, 0.0f32);
    for z in 1..n - 1 {
        for x in 1..n - 1 {
            let (g, l) = column(x, z);
            if l <= g + 0.3 {
                continue;
            }
            wet += 1;
            for (dx, dz) in [(-1i32, -1i32), (0, -1), (1, -1), (-1, 0), (1, 0), (-1, 1), (0, 1), (1, 1)] {
                let (gn, ln) = column((x as i32 + dx) as usize, (z as i32 + dz) as usize);
                if ln <= gn + 0.3 {
                    worst = worst.max(l - gn);
                }
            }
        }
    }
    assert!(wet > 100, "some water: {wet}");
    // Running water steps down a block at most over a dry sample; water is
    // written 0.3 over the ground or not at all: a column just under that
    // is dry beside the same water; and a block's water is its nearest
    // sample's while its ground lies between samples, lower on a slope.
    assert!(worst <= 2.0, "water stands {worst} blocks over a dry column beside it");
}

/// The same crop of a terrain of 16,384 blocks made at 8K (a sample every
/// 2 blocks, shown doubled) and at 16K (a sample a block), side by side, the
/// simulations run whole at 4096 and refined as Apply does:
/// `MASSIF_PROOF_GRAPH=<.terrain.json> MASSIF_EROSION_RENDERS=<dir> cargo
/// test --release -p massif-terrain --test erosion -- --ignored
/// --nocapture resolution_proof` (`MASSIF_PROOF_AT=x,z` the crop's centre
/// in fractions of the side, `MASSIF_PROOF_SIDE` its side in blocks).
#[test]
#[ignore]
fn resolution_proof() {
    let (Ok(path), Ok(dir)) = (std::env::var("MASSIF_PROOF_GRAPH"), std::env::var("MASSIF_EROSION_RENDERS")) else { return };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    let mut g = graph(&std::fs::read_to_string(path).unwrap());
    g.terrain.size = 16384;
    let c = compiled(&g, 16384, 4096);
    for n in &c.nodes {
        if matches!(n.spec.kernel, massif_terrain::registry::Kernel::Global { .. }) {
            println!("  simulation {} ({}): {}", n.id, n.spec.id, if n.spec.refine.is_some() { "refined" } else { "enlarged" });
        }
    }
    let e = engine(false);
    let out = c.output("height").unwrap();
    let sea = c.space.sea_level;
    let over = e.region(&c, out, 5, c.space.whole(5), &never).unwrap();
    write(&dir.join("proof-overview.png"), &shade(&over, sea, None), over.rect.w, over.rect.h);
    let at: Vec<f64> = std::env::var("MASSIF_PROOF_AT").ok().map(|s| s.split(',').filter_map(|v| v.trim().parse().ok()).collect()).unwrap_or(vec![0.5, 0.5]);
    let side: u32 = std::env::var("MASSIF_PROOF_SIDE").ok().and_then(|s| s.parse().ok()).unwrap_or(768);
    let (x0, z0) = (((at[0] * 16384.0) as i32 - side as i32 / 2) & !1, ((at[1] * 16384.0) as i32 - side as i32 / 2) & !1);
    let t0 = Instant::now();
    let fine = e.region(&c, out, 0, massif_terrain::space::Rect::new(x0, z0, side, side), &never).unwrap();
    let t_fine = t0.elapsed().as_secs_f64();
    let t0 = Instant::now();
    let half = e.region(&c, out, 1, massif_terrain::space::Rect::new(x0 / 2, z0 / 2, side / 2, side / 2), &never).unwrap();
    let t_half = t0.elapsed().as_secs_f64();
    // 8K doubled to the blocks, sample for sample.
    let n = side as usize;
    let doubled = Grid::new(0, fine.rect, (0..n * n).map(|k| half.data[(k / n / 2) * (n / 2) + (k % n) / 2]).collect());
    // Sharpness: the mean change of slope from a block to the next.
    let curv = |g: &Grid| (1..n - 1).flat_map(|z| (1..n - 1).map(move |x| (z, x))).map(|(z, x)| (g.data[z * n + x + 1] + g.data[z * n + x - 1] + g.data[(z + 1) * n + x] + g.data[(z - 1) * n + x] - 4.0 * g.data[z * n + x]).abs() as f64).sum::<f64>() / ((n - 2) * (n - 2)) as f64;
    let (p8, p16) = (shade(&doubled, sea, None), shade(&fine, sea, None));
    write(&dir.join("proof-8k.png"), &p8, side, side);
    write(&dir.join("proof-16k.png"), &p16, side, side);
    sheet(&dir.join("proof-8k-16k.png"), &[p8, p16], side, 2);
    println!("crop {side}² blocks at ({x0}, {z0}): 8K {t_half:.1} s, 16K {t_fine:.1} s; mean |Laplacian| 8K {:.3}, 16K {:.3}", curv(&doubled), curv(&fine));
}

/// Drawn range's flanks are smooth, their slope included: on a spine with
/// elbows the slope bends a few times as sharply as on a straight one (the
/// bends' own curve), never a hundred. Version 1 broke the slope in seams:
/// straight from each elbow where a segment's share dropped, arcs inside
/// each bend where the true distance to the spine creases, and arcs along
/// the contours of the ridge network where its octaves' weight is clamped
/// (1.69 blocks a block² against 0.015 on a straight spine and 0.050 for
/// version 2; with the network, 1.06 against 0.154 and 0.150).
#[test]
fn a_drawn_range_has_no_seams_across_its_flanks() {
    // The steepest change of slope over the flanks (cross profile 0.05 to
    // 0.9), in blocks a block².
    let bend = |kind: &str, spine: &str, more: &str| {
        let g = graph(&format!(
            r#"{{ "terrain": {{ "size": 1024, "seed": 3 }}, "nodes": {{
                "r": {{ "type": "{kind}", "params": {{ "spine": {spine}, "height": 200, "width": 600, "roughness": 0, "warp": 0, {more} }} }} }} }}"#
        ));
        let c = compiled(&g, 1024, 1024);
        let e = engine(false);
        let whole = c.space.whole(0);
        let h = e.region(&c, c.source("r", None).unwrap(), 0, whole, &never).unwrap();
        let m = e.region(&c, c.source("r", Some("mask")).unwrap(), 0, whole, &never).unwrap();
        let n = 1024usize;
        let mut most = 0.0f32;
        for z in 1..n - 1 {
            for x in 1..n - 1 {
                let k = z * n + x;
                if m.data[k] < 0.05 || m.data[k] > 0.9 {
                    continue;
                }
                let dxx = h.data[k + 1] + h.data[k - 1] - 2.0 * h.data[k];
                let dzz = h.data[k + n] + h.data[k - n] - 2.0 * h.data[k];
                most = most.max(dxx.abs()).max(dzz.abs());
            }
        }
        most
    };
    let elbows = r#"[ { "x": 0.1, "z": 0.75 }, { "x": 0.4, "z": 0.4 }, { "x": 0.6, "z": 0.65 }, { "x": 0.9, "z": 0.3 } ]"#;
    let straight = r#"[ { "x": 0.1, "z": 0.75 }, { "x": 0.9, "z": 0.3 } ]"#;
    let plain = r#""spurs": 0, "saddles": 0, "sharpness": 0, "peak_spacing": 16000"#;
    let (reference, v1, v2) = (bend("mountain.range@2", straight, plain), bend("mountain.range", elbows, plain), bend("mountain.range@2", elbows, plain));
    eprintln!("steepest change of slope over the flanks: straight {reference:.3}, elbows version 1 {v1:.3}, version 2 {v2:.3}");
    // The ridge network over it (in the world's own space) bends no more
    // sharply over elbows than over a straight spine. Spurs are left out:
    // inside a tight elbow they gather towards its middle, as they should.
    let network = r#""spurs": 0"#;
    let (n0, n1, n2) = (bend("mountain.range@2", straight, network), bend("mountain.range", elbows, network), bend("mountain.range@2", elbows, network));
    eprintln!("with the ridge network: straight {n0:.3}, elbows version 1 {n1:.3}, version 2 {n2:.3}");
    assert!(v1 > 20.0 * reference, "the test sees version 1's seams: {v1} against {reference}");
    assert!(v2 <= 5.0 * reference, "version 2 bends {v2} against {reference} on a straight spine");
    assert!(n1 > 3.0 * n0, "the test sees the network's seams in version 1: {n1} against {n0}");
    assert!(n2 <= 1.5 * n0, "version 2's network bends {n2} against {n0} on a straight spine");
}
