//! The relief bench (ignored by default: it needs the real tiles, fetched
//! once with `tools/relief_bench.sh fetch`): each real landform of
//! `bench::CASES` against Massif's nodes at the same size and range of
//! heights, measure by measure, with a board of hillshades side by side.
//!
//! `tools/relief_bench.sh run`, or
//! `MASSIF_BENCH_DIR=<tiles> cargo test --release -p massif-terrain --test bench -- --ignored --nocapture`.
//! The report (`relief-bench.md`) and the board (`relief-bench.png`) go to
//! `MASSIF_BENCH_OUT` (default the tiles' folder).

use massif_terrain::bench::{CASES, Measures, Relief, gaps, hillshade, measure, percentile};
use massif_terrain::compile::compile;
use massif_terrain::engine::{Engine, Settings, never};
use massif_terrain::model::Graph;
use massif_terrain::space::Space;
use std::fmt::Write as _;
use std::path::PathBuf;
use std::time::Instant;

/// The terrain the nodes are worked on: as wide as a case's window.
const SIZE: u32 = 16384;
/// Its level: 32 blocks a sample, 512 samples a side.
const LOD: i8 = 5;
const N: usize = 512;

/// Massif's candidates, each a graph whose Map Output's height is
/// measured, brought to the real range of heights.
fn candidates() -> Vec<(&'static str, String)> {
    let one = |body: &str| format!(r#"{{ "nodes": {{ {body}, "out": {{ "type": "output.map", "inputs": {{ "height": "h" }} }} }} }}"#);
    vec![
        ("Mountain", one(r#""h": { "type": "mountain.single", "params": { "scale": 15000, "height": 1000, "style": "alpine", "bulk": "high" } }"#)),
        (
            "3 Mountains",
            one(r#""a": { "type": "mountain.single", "params": { "scale": 9000, "height": 1000, "style": "alpine", "bulk": "high", "seed": 1 } },
            "b": { "type": "mountain.single", "params": { "scale": 7000, "height": 800, "style": "eroded", "seed": 2 } },
            "c": { "type": "mountain.single", "params": { "scale": 8000, "height": 700, "style": "basic", "seed": 3 } },
            "tb": { "type": "adjust.transform@2", "params": { "offset_x": 0.28, "offset_z": 0.2, "rotate": 40 }, "inputs": { "in": "b.height" } },
            "tc": { "type": "adjust.transform@2", "params": { "offset_x": -0.25, "offset_z": 0.25, "rotate": -30, "deform": 300 }, "inputs": { "in": "c.height" } },
            "h": { "type": "combine.layers", "inputs": { "in.1": "a.height", "in.2": "tb", "in.3": "tc" } }"#),
        ),
        ("Alpine mountains", one(r#""h": { "type": "mountain.alpine", "params": { "height": 1000, "peak_spacing": 3000, "coverage": 1, "detail": 600 } }"#)),
        ("Rounded mountains", one(r#""h": { "type": "mountain.rounded", "params": { "height": 1000, "peak_spacing": 4000, "coverage": 1, "detail": 800 } }"#)),
        ("Eroded noise", one(r#""h": { "type": "noise.eroded", "params": { "height": 1000, "scale": 6000 } }"#)),
        ("Alpine + erosion", one(r#""m": { "type": "mountain.alpine", "params": { "height": 1000, "peak_spacing": 3000, "coverage": 1, "detail": 600 } }, "h": { "type": "erosion.stream", "inputs": { "height": "m.height" } }"#)),
        ("Mountain + Erosion", one(r#""m": { "type": "mountain.single", "params": { "scale": 15000, "height": 1000, "style": "alpine", "bulk": "high" } }, "h": { "type": "erosion.stream@2", "inputs": { "height": "m.height" } }"#)),
        ("Alpine + Erosion 4", one(r#""m": { "type": "mountain.alpine", "params": { "height": 1000, "peak_spacing": 3000, "coverage": 1, "detail": 600 } }, "h": { "type": "erosion.stream@4", "inputs": { "height": "m.height" } }"#)),
        ("Alpine + Erosion 3", one(r#""m": { "type": "mountain.alpine", "params": { "height": 1000, "peak_spacing": 3000, "coverage": 1, "detail": 600 } }, "h": { "type": "erosion.stream@3", "inputs": { "height": "m.height" } }"#)),
        ("Alpine + Erosion 2", one(r#""m": { "type": "mountain.alpine", "params": { "height": 1000, "peak_spacing": 3000, "coverage": 1, "detail": 600 } }, "h": { "type": "erosion.stream@2", "inputs": { "height": "m.height" } }"#)),
        ("Noise + Erosion 2", one(r#""m": { "type": "noise.fbm", "params": { "scale": 6000, "height": 1000 } }, "h": { "type": "erosion.stream@2", "inputs": { "height": "m.height" } }"#)),
        ("Rounded + Erosion 2", one(r#""m": { "type": "mountain.rounded", "params": { "height": 1000, "peak_spacing": 4000, "coverage": 1, "detail": 800 } }, "h": { "type": "erosion.stream@2", "inputs": { "height": "m.height" } }"#)),
        ("Plateau + Erosion 2", one(r#""m": { "type": "noise.fbm", "params": { "scale": 5000, "height": 250, "base": 800 } }, "h": { "type": "erosion.stream@2", "inputs": { "height": "m.height" }, "params": { "duration": 3 } }"#)),
        ("Volcano + Erosion 2", one(r#""v": { "type": "mountain.volcano", "params": { "volcanoes": [{ "x": 0.5, "z": 0.5, "height": 1000, "radius": 7000 }] } }, "r": { "type": "noise.fbm", "params": { "style": "ridged", "scale": 1500, "height": 80 } }, "m": { "type": "combine.blend", "inputs": { "a": "v.height", "b": "r" }, "params": { "mode": "add" } }, "h": { "type": "erosion.stream@2", "inputs": { "height": "m" }, "params": { "downcutting": 0.3, "scale": 16, "removal": 0 } }"#)),
        ("Hills + Erosion 2", one(r#""m": { "type": "noise.fbm", "params": { "scale": 2000, "height": 40, "base": 400 } }, "h": { "type": "erosion.stream@2", "inputs": { "height": "m.height" }, "params": { "downcutting": 0.9, "scale": 32, "duration": 6, "removal": 0.8 } }"#)),
        ("Alpine broad + Erosion 2", one(r#""m": { "type": "mountain.alpine", "params": { "height": 1000, "peak_spacing": 3000, "coverage": 1, "detail": 600 } }, "h": { "type": "erosion.stream@2", "inputs": { "height": "m.height" }, "params": { "downcutting": 0.2, "removal": 0, "scale": 128 } }"#)),
        ("Eroded noise + Erosion 2", one(r#""m": { "type": "noise.eroded", "params": { "height": 1000, "scale": 6000 } }, "h": { "type": "erosion.stream@2", "inputs": { "height": "m" }, "params": { "downcutting": 0.2, "removal": 0, "scale": 128, "duration": 0.5 } }"#)),
        ("Broad + Erosion 2", one(r#""m": { "type": "mountain.rounded", "params": { "height": 1000, "peak_spacing": 4000, "coverage": 1, "detail": 800 } }, "h": { "type": "erosion.stream@2", "inputs": { "height": "m.height" }, "params": { "downcutting": 0.15, "removal": 0 } }"#)),
        ("Alpine + Erosion 2 + G2", one(r#""m": { "type": "mountain.alpine", "params": { "height": 1000, "peak_spacing": 3000, "coverage": 1, "detail": 600 } }, "e": { "type": "erosion.stream@2", "inputs": { "height": "m.height" } }, "g": { "type": "ice.valleys", "inputs": { "height": "e.height" }, "params": { "depth": 150, "width": 800, "smallest": 1500 } }, "mi": { "type": "erosion.micro", "inputs": { "height": "g.height" }, "params": { "scale": 96 } }, "h": { "type": "erosion.rockslide", "inputs": { "height": "mi.height" }, "params": { "amount": 24, "reach": 600 } }"#)),
        ("Alpine + Erosion 2 + G2 v2", one(r#""m": { "type": "mountain.alpine", "params": { "height": 1000, "peak_spacing": 3000, "coverage": 1, "detail": 600 } }, "e": { "type": "erosion.stream@2", "inputs": { "height": "m.height" } }, "g": { "type": "ice.valleys", "inputs": { "height": "e.height" }, "params": { "depth": 150, "width": 800, "smallest": 1500 } }, "mi": { "type": "erosion.micro@2", "inputs": { "height": "g.height" }, "params": { "scale": 96 } }, "h": { "type": "erosion.rockslide@2", "inputs": { "height": "mi.height" }, "params": { "amount": 24, "reach": 600 } }"#)),
        ("Alpine + Erosion 2 + U valleys", one(r#""m": { "type": "mountain.alpine", "params": { "height": 1000, "peak_spacing": 3000, "coverage": 1, "detail": 600 } }, "e": { "type": "erosion.stream@2", "inputs": { "height": "m.height" } }, "h": { "type": "ice.valleys", "inputs": { "height": "e.height" }, "params": { "depth": 150, "width": 800, "smallest": 1500 } }"#)),
        ("Alpine + Erosion 3 + glaciers", one(r#""m": { "type": "mountain.alpine", "params": { "height": 1000, "peak_spacing": 3000, "coverage": 1, "detail": 600 } }, "e": { "type": "erosion.stream@3", "inputs": { "height": "m.height" } }, "h": { "type": "ice.valleys", "inputs": { "height": "e.height" }, "params": { "depth": 200, "width": 1000, "smallest": 800 } }"#)),
        ("Canyon Lands", one(r#""plateau": { "type": "noise.fbm", "params": { "scale": 24000, "height": 160, "base": 1920 } }, "tilt": { "type": "pattern.gradient", "params": { "ends": [{ "x": 0.0, "z": 0.3 }, { "x": 1.0, "z": 0.7 }], "height": -320 } }, "land": { "type": "combine.blend", "inputs": { "a": "plateau", "b": "tilt" }, "params": { "mode": "add" } }, "crust": { "type": "noise.fbm", "params": { "style": "ridged", "scale": 4000, "height": 112 } }, "bowl": { "type": "adjust.blur", "inputs": { "in": "basin.height" }, "params": { "radius": 2400 } }, "rough": { "type": "combine.blend", "inputs": { "a": "bowl", "b": "crust" }, "params": { "mode": "add" } }, "basin": { "type": "valley.canyon", "inputs": { "height": "land" }, "params": { "path": [{ "x": 0.0, "z": 0.38, "depth": 0.6, "width": 0.7 }, { "x": 0.22, "z": 0.52 }, { "x": 0.42, "z": 0.4 }, { "x": 0.62, "z": 0.62, "depth": 1.1, "width": 1.2 }, { "x": 0.82, "z": 0.55, "depth": 1.2, "width": 1.4 }, { "x": 1.0, "z": 0.7, "depth": 1.2, "width": 1.6 }], "depth": 960, "width": 14400, "floor": 0, "steps": 0, "meander": 0 } }, "guide": { "type": "valley.canyon", "inputs": { "height": "rough" }, "params": { "path": [{ "x": 0.0, "z": 0.38, "depth": 0.6, "width": 0.7 }, { "x": 0.22, "z": 0.52 }, { "x": 0.42, "z": 0.4 }, { "x": 0.62, "z": 0.62, "depth": 1.1, "width": 1.2 }, { "x": 0.82, "z": 0.55, "depth": 1.2, "width": 1.4 }, { "x": 1.0, "z": 0.7, "depth": 1.2, "width": 1.6 }], "depth": 200, "width": 1600, "floor": 0.25, "steps": 0, "scale": 9600, "branches": 0.5 } }, "carve": { "type": "erosion.stream@3", "inputs": { "height": "guide.height" }, "params": { "duration": 8, "scale": 768, "downcutting": 0.95, "removal": 0.9, "talus": 70, "base": 512 } }, "micro": { "type": "erosion.micro", "inputs": { "height": "carve.height" }, "params": { "scale": 96, "strength": 1.5 } }, "benches": { "type": "erosion.thermal", "inputs": { "height": "micro.height" }, "params": { "angle": 30, "iterations": 80, "strata": 128, "strata_hardness": 0.9, "strata_share": 0.3, "strata_warp": 0.4 } }, "rills": { "type": "erosion.micro", "inputs": { "height": "benches.height" }, "params": { "scale": 80, "strength": 0.8, "talus": 80 } }, "h": { "type": "erosion.rockslide", "inputs": { "height": "rills.height" }, "params": { "angle": 52, "talus": 34, "amount": 64, "reach": 1280 } }"#)),
        ("Canyon", one(r#""p": { "type": "pattern.constant", "params": { "value": 1000 } }, "h": { "type": "valley.canyon", "params": { "depth": 700, "width": 1800, "scale": 6000 }, "inputs": { "height": "p" } }"#)),
        ("Volcano", one(r#""h": { "type": "mountain.volcano", "params": { "volcanoes": [{ "x": 0.5, "z": 0.5, "height": 1000, "radius": 7000 }] } }"#)),
    ]
}

fn ours(json: &str) -> (Relief, f64) {
    // MASSIF_BENCH_EROSION=<"name": value, …>: settings given to every Erosion, to tune it.
    let json = match std::env::var("MASSIF_BENCH_EROSION") {
        Ok(p) if !p.is_empty() => json.replace(r#""type": "erosion.stream@2""#, &format!(r#""type": "erosion.stream@2", "params": {{ {p} }}"#)),
        _ => json.to_owned(),
    };
    let g = Graph::from_json(&json).unwrap();
    let (c, _) = compile(&g, Space::new(SIZE), 512);
    let e = Engine::new(Settings::default());
    let t = Instant::now();
    let grid = e.whole(&c, c.output("height").unwrap(), LOD, &never).unwrap();
    let ms = t.elapsed().as_secs_f64() * 1000.0;
    let n = grid.rect.w as usize;
    // The first N × N samples (the level may hold one more).
    let data = (0..N * N).map(|k| grid.data[(k / N) * n + k % N]).collect();
    (Relief { w: N, h: N, spacing: (1u32 << LOD) as f64, data }, ms)
}

fn row(name: &str, m: &Measures) -> String {
    format!(
        "| {name} | {:.0} | {:.1} | {:.1} | {} | {:.2} | {:.2} | {:.2} | {:.1} | {:.1} |",
        m.relief,
        m.slope_mean,
        m.slope_p90,
        m.slopes.iter().map(|s| format!("{:.0}", s * 100.0)).collect::<Vec<_>>().join("/"),
        m.hypsometric_integral,
        m.drainage_density,
        m.ridge_density,
        m.valley_curvature,
        m.ridge_curvature
    )
}

#[test]
#[ignore]
fn relief_bench() {
    let Some(dir) = std::env::var_os("MASSIF_BENCH_DIR").map(PathBuf::from) else {
        eprintln!("MASSIF_BENCH_DIR is not set: run tools/relief_bench.sh fetch, then tools/relief_bench.sh run");
        return;
    };
    let out = std::env::var_os("MASSIF_BENCH_OUT").map_or(dir.clone(), PathBuf::from);
    // MASSIF_BENCH_ONLY=<a,b>: only the candidates whose names hold one of these.
    let only = std::env::var("MASSIF_BENCH_ONLY").ok();
    let cands: Vec<_> = candidates().into_iter().filter(|(name, _)| only.as_ref().is_none_or(|o| o.split(',').any(|w| name.contains(w)))).collect();
    // Each candidate made once (they do not depend on the case), fitted
    // to each case's range.
    let made: Vec<(&str, Relief, f64)> = cands.iter().map(|(name, json)| {
        let (r, ms) = ours(json);
        (*name, r, ms)
    }).collect();
    let mut report = String::from("# Relief bench\n\nEach real landform (Copernicus GLO-30, a window 16.4 km wide resampled to 512² cells of 32 m) against Massif's nodes on a terrain as wide, their heights stretched to the same 2nd–98th percentile range. Gaps: 0 is the same; 1 is far (slopes: half the L1 distance of the slope bins; hypsometry: 4 × the mean gap of the curve; drainage, ridges, valley shape: |log₂| of the ratio).\n\n");
    let _ = writeln!(report, "Columns of measures: relief (m), mean and 90th percentile slope (°), % of the land at <5/5–15/15–25/25–35/35–45/>45°, hypsometric integral, drainage and ridge density (km/km²), curvature of valley floors and crests (1/km).\n");
    let tile = 256;
    let cols = 1 + made.len();
    let mut board = image::GrayImage::new((cols * tile) as u32, (CASES.len() * tile) as u32);
    let mut summary = Vec::new();
    for (ci, case) in CASES.iter().enumerate() {
        let path = dir.join(case.file());
        let t = match massif_core::real::read_tiff(&path) {
            Ok(t) => t,
            Err(e) => {
                eprintln!("{}: {e} (run tools/relief_bench.sh fetch)", path.display());
                continue;
            }
        };
        let real = case.cut(&t.map.data, t.map.width, t.map.height, N);
        let rm = measure(&real);
        let (lo, hi) = (percentile(&real.data, 0.02), percentile(&real.data, 0.98));
        let _ = writeln!(report, "## {} — {}\n\n| | relief | slope | p90 | slope bins % | HI | drainage | ridges | valleys | crests |\n|---|---|---|---|---|---|---|---|---|---|", case.name, case.what);
        let _ = writeln!(report, "{}", row("**real**", &rm));
        let mut table = String::from("\n| Node | slopes | hypsometry | drainage | ridges | valley shape | **overall** |\n|---|---|---|---|---|---|---|\n");
        let mut best = (f32::MAX, "");
        let paste = |board: &mut image::GrayImage, r: &Relief, col: usize| {
            let shade = hillshade(r, 1.0);
            for y in 0..tile {
                for x in 0..tile {
                    let v = shade[(y * N / tile) * N + x * N / tile];
                    board.put_pixel((col * tile + x) as u32, (ci * tile + y) as u32, image::Luma([v]));
                }
            }
        };
        paste(&mut board, &real, 0);
        for (k, (name, r, _)) in made.iter().enumerate() {
            let f = r.fitted(lo, hi);
            let m = measure(&f);
            let g = gaps(&rm, &m);
            let _ = writeln!(report, "{}", row(name, &m));
            let _ = writeln!(table, "| {name} | {} |", g.iter().map(|(_, v)| format!("{v:.2}")).collect::<Vec<_>>().join(" | "));
            if g[5].1 < best.0 {
                best = (g[5].1, name);
            }
            paste(&mut board, &f, k + 1);
        }
        report.push_str(&table);
        let _ = writeln!(report, "\nClosest: {} ({:.2}).\n", best.1, best.0);
        summary.push(format!("{}: closest {} ({:.2})", case.name, best.1, best.0));
    }
    let _ = writeln!(report, "## Board\n\n`relief-bench.png`: a row per landform, the real one first, then the nodes in the order above, lit alike from the north-west.\n\n## Time to make each node (512² at 32 blocks a sample)\n");
    for (name, _, ms) in &made {
        let _ = writeln!(report, "- {name}: {ms:.0} ms");
    }
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(out.join("relief-bench.md"), &report).unwrap();
    board.save(out.join("relief-bench.png")).unwrap();
    println!("{report}");
    println!("{}", summary.join("\n"));
}

/// How much the Alpine Range's Erosion changes it, on a terrain of 4,096
/// blocks at a sample every 8: its mean slope, drainage density and the
/// depth the rivers cut (mean over the terrain, and the 95th percentile),
/// at each Erosion. MASSIF_ALPINE=<"name": value, …> sets more of its
/// settings, MASSIF_ALPINE_TYPE its type (massif:alpine-range@5).
#[test]
#[ignore]
fn alpine_erosion_strength() {
    let e = Engine::new(Settings::default());
    let extra = std::env::var("MASSIF_ALPINE").map(|s| format!(", {s}")).unwrap_or_default();
    let kind = std::env::var("MASSIF_ALPINE_TYPE").unwrap_or_else(|_| "massif:alpine-range@5".into());
    let mut first: Option<Vec<f32>> = None;
    for erosion in [0.0, 1.0, 2.0, 4.0, 8.0] {
        let mut g = Graph::from_json(&format!(r#"{{ "terrain": {{ "sea": false }}, "nodes": {{ "a": {{ "type": "{kind}", "params": {{ "erosion": {erosion}{extra} }} }}, "out": {{ "type": "output.map", "inputs": {{ "height": "a.height" }} }} }} }}"#)).unwrap();
        // MASSIF_ALPINE_FILE: a composite of one's own, as project:alpine.
        if let Ok(file) = std::env::var("MASSIF_ALPINE_FILE") {
            g.components.insert("project:alpine".into(), serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap());
        }
        let (c, _) = compile(&g, Space::new(4096), 512);
        let t = Instant::now();
        let grid = e.whole(&c, c.output("height").unwrap(), 3, &never).unwrap();
        let n = grid.rect.w as usize;
        let data: Vec<f32> = (0..N * N).map(|k| grid.data[(k / N) * n + k % N]).collect();
        let m = measure(&Relief { w: N, h: N, spacing: 8.0, data: data.clone() });
        let cut: Vec<f32> = first.as_ref().map_or(vec![0.0], |f| f.iter().zip(&data).map(|(a, b)| (a - b).max(0.0)).collect());
        let mean = cut.iter().sum::<f32>() / cut.len() as f32;
        eprintln!("Erosion {erosion}: slope {:.1}°, drainage {:.2}, cut {mean:.1} blocks (95 %: {:.1}), {:.1} s", m.slope_mean, m.drainage_density, percentile(&cut, 0.95), t.elapsed().as_secs_f64());
        first.get_or_insert(data);
    }
}

/// How much the Erosion node's Duration changes Mesas and an Alpine Range
/// left uneroded, measured as the Alpine Range's Erosion is (mean slope,
/// drainage density, the depth the rivers cut). MASSIF_EROSION=<"name":
/// value, …> sets more of its settings, MASSIF_EROSION_TYPE its type
/// (erosion.stream@5).
#[test]
#[ignore]
fn erosion_node_strength() {
    let e = Engine::new(Settings::default());
    let extra = std::env::var("MASSIF_EROSION").map(|s| format!(", {s}")).unwrap_or_default();
    let kind = std::env::var("MASSIF_EROSION_TYPE").unwrap_or_else(|_| "erosion.stream@5".into());
    for (name, base) in [("Mesas", r#"{ "type": "plateau.mesa@2", "params": { "height": 95 } }"#), ("Alpine Range", r#"{ "type": "massif:alpine-range@6", "params": { "erosion": 0 } }"#)] {
        let mut first: Option<Vec<f32>> = None;
        for duration in [0.0, 1.0, 2.0, 3.0, 4.0, 8.0] {
            let g = Graph::from_json(&format!(r#"{{ "terrain": {{ "sea": false }}, "nodes": {{ "a": {base}, "e": {{ "type": "{kind}", "inputs": {{ "height": "a.height" }}, "params": {{ "duration": {duration}{extra} }} }}, "out": {{ "type": "output.map", "inputs": {{ "height": "e.height" }} }} }} }}"#)).unwrap();
            let (c, _) = compile(&g, Space::new(4096), 512);
            let t = Instant::now();
            let grid = e.whole(&c, c.output("height").unwrap(), 3, &never).unwrap();
            let n = grid.rect.w as usize;
            let data: Vec<f32> = (0..N * N).map(|k| grid.data[(k / N) * n + k % N]).collect();
            let m = measure(&Relief { w: N, h: N, spacing: 8.0, data: data.clone() });
            let cut: Vec<f32> = first.as_ref().map_or(vec![0.0], |f| f.iter().zip(&data).map(|(a, b)| (a - b).max(0.0)).collect());
            let mean = cut.iter().sum::<f32>() / cut.len() as f32;
            eprintln!("{name}, Duration {duration}: slope {:.1}°, drainage {:.2}, cut {mean:.1} blocks (95 %: {:.1}), {:.1} s", m.slope_mean, m.drainage_density, percentile(&cut, 0.95), t.elapsed().as_secs_f64());
            first.get_or_insert(data);
        }
    }
}

/// The feet of Mesas' walls and the floors of a Canyon network, measured:
/// how far the ground rises again past a wall's foot (a lip), and the
/// steepest step between two samples of a canyon's floor (a seam where a
/// side canyon meets a main one). MASSIF_FEET_V: the versions (default
/// 1 and 2 for Mesas, 2 and 3 for Canyon).
#[test]
#[ignore]
fn feet_and_seams() {
    let e = Engine::new(Settings::default());
    for v in [1, 2] {
        let g = Graph::from_json(&format!(r#"{{ "terrain": {{ "sea": false }}, "nodes": {{ "m": {{ "type": "plateau.mesa@{v}", "params": {{ "height": 95 }} }}, "out": {{ "type": "output.map", "inputs": {{ "height": "m.height" }} }} }} }}"#)).unwrap();
        let (c, _) = compile(&g, Space::new(4096), 512);
        let grid = e.whole(&c, c.output("height").unwrap(), 0, &never).unwrap();
        let n = grid.rect.w as usize;
        let h = |x: usize, z: usize| grid.data[z * n + x];
        let mut rebounds = Vec::new();
        for z in 0..n {
            for x in 17..n - 17 {
                for dir in [1i64, -1] {
                    let at = |k: i64| h((x as i64 + dir * k).clamp(0, n as i64 - 1) as usize, z);
                    if at(-1) - at(0) < 15.0 {
                        continue;
                    }
                    // A wall's foot: how far the ground a few samples out
                    // stands over the ground at the foot (a trench and its
                    // lip), none where it only goes down.
                    let foot = (0..=2).map(at).fold(f32::MAX, f32::min);
                    let out = (2..=10).map(at).fold(f32::MIN, f32::max);
                    rebounds.push((out - foot).max(0.0));
                }
            }
        }
        // MASSIF_FEET_PROFILE=z: the heights across the first walls of row z.
        if let Some(z) = std::env::var("MASSIF_FEET_PROFILE").ok().and_then(|z| z.parse::<usize>().ok()) {
            let mut shown = 0;
            let mut x = 40;
            while x < n - 40 && shown < 3 {
                if (h(x - 1, z) - h(x, z)).abs() > 15.0 {
                    let row: Vec<String> = (x - 12..x + 24).map(|i| format!("{:.0}", h(i, z))).collect();
                    eprintln!("  v{v} x {x}: {}", row.join(" "));
                    shown += 1;
                    x += 60;
                }
                x += 1;
            }
        }
        // Lips: the ground rising again 2 to 30 blocks (more is the next
        // wall, a butte's or a terrace's).
        let mut lips: Vec<f32> = rebounds.iter().copied().filter(|&r| r > 2.0 && r < 30.0).collect();
        lips.sort_by(f32::total_cmp);
        eprintln!("Mesas {v}: {} feet, {:.1} % with a lip, {:.1} blocks high in the middle", rebounds.len(), 100.0 * lips.len() as f32 / rebounds.len().max(1) as f32, lips.get(lips.len() / 2).copied().unwrap_or(0.0));
    }
    for v in [2, 3] {
        let g = Graph::from_json(&format!(r#"{{ "terrain": {{ "sea": false }}, "nodes": {{ "p": {{ "type": "pattern.constant", "params": {{ "value": 160 }} }}, "c": {{ "type": "valley.canyon@{v}", "inputs": {{ "height": "p" }} }}, "out": {{ "type": "output.map", "inputs": {{ "height": "c.height" }} }} }} }}"#)).unwrap();
        let (c, _) = compile(&g, Space::new(2048), 512);
        let node = c.nodes.iter().position(|n| n.id == "c").unwrap();
        let height = e.whole(&c, (node, 0), 0, &never).unwrap();
        let mask = e.whole(&c, (node, 1), 0, &never).unwrap();
        let n = height.rect.w as usize;
        // The floor: carved through, the mask at 1.
        let floor = |k: usize| mask.data[k] > 0.999;
        let (mut worst, mut steps) = (0.0f32, 0usize);
        for z in 0..n - 1 {
            for x in 0..n - 1 {
                let k = z * n + x;
                for o in [k + 1, k + n] {
                    if floor(k) && floor(o) {
                        let d = (height.data[k] - height.data[o]).abs();
                        worst = worst.max(d);
                        steps += (d > 5.0) as usize;
                    }
                }
            }
        }
        eprintln!("Canyon {v}: steepest step on the floors {worst:.1} blocks, {steps} steps over 5 blocks");
    }
}

/// Where a Caldera composite's rim crest falls at a Size
/// (MASSIF_CALDERA_SIZE, default 1): the median radius, over rays toward
/// the terrain's corners (long enough to hold a rim on its edges), of the
/// highest ground, as a share of half the terrain's side. The composite is
/// MASSIF_CALDERA_FILE's.
#[test]
#[ignore]
fn caldera_rim() {
    let Ok(file) = std::env::var("MASSIF_CALDERA_FILE") else { return };
    let size: f64 = std::env::var("MASSIF_CALDERA_SIZE").ok().and_then(|s| s.parse().ok()).unwrap_or(1.0);
    let e = Engine::new(Settings::default());
    let mut g = Graph::from_json(&format!(r#"{{ "terrain": {{ "sea": false }}, "nodes": {{ "c": {{ "type": "project:caldera", "params": {{ "size": {size} }} }}, "out": {{ "type": "output.map", "inputs": {{ "height": "c.height" }} }} }} }}"#)).unwrap();
    // As a copy picked from the Workshop: version 1 in the graph.
    let mut comp: massif_terrain::model::Component = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
    comp.version = 1;
    // MASSIF_CALDERA_PART: what to measure instead of its height (the
    // cone's, "cone_s.out", its crest the rim's).
    if let Ok(part) = std::env::var("MASSIF_CALDERA_PART") {
        comp.outputs.iter_mut().find(|o| o.name == "height").unwrap().from = part;
    }
    g.components.insert("project:caldera".into(), comp);
    let (c, diags) = compile(&g, Space::new(4096), 512);
    let grid = e.whole(&c, c.output("height").unwrap_or_else(|| panic!("{diags:?}")), 2, &never).unwrap();
    let n = grid.rect.w as usize;
    let half = n as f64 / 2.0;
    let mut radii = Vec::new();
    // At a Size under 0.7, the whole rim is in: every way round.
    let all = size < 0.7;
    for k in 0..4 {
        for d in -12..=12 {
            let a = if all { (90.0 * k as f64 + (d + 12) as f64 * 3.6).to_radians() } else { (45.0 + 90.0 * k as f64 + d as f64 * 2.0).to_radians() };
            let (dx, dz) = (a.cos(), a.sin());
            let end = (half / dx.abs().max(dz.abs())).min(half * 1.41) - 1.0;
            let mut best = (f32::MIN, 0.0);
            let mut r = 0.3 * half;
            while r < end {
                let (x, z) = ((half + dx * r) as usize, (half + dz * r) as usize);
                let h = grid.data[z * n + x];
                if h > best.0 {
                    best = (h, r);
                }
                r += 0.5;
            }
            radii.push(best.1 / half);
        }
    }
    // MASSIF_CALDERA_PROFILE: the ground along the axes and the diagonals.
    if std::env::var("MASSIF_CALDERA_PROFILE").is_ok() {
        for (name, dx, dz) in [("east", 1.0, 0.0), ("north", 0.0, -1.0), ("diagonal", std::f64::consts::FRAC_1_SQRT_2, std::f64::consts::FRAC_1_SQRT_2)] {
            let line: Vec<String> = (0..=28).map(|i| i as f64 * 0.05).filter(|r| r * half * f64::max(dx, f64::abs(dz)) < half - 1.0).map(|r| format!("{:.0}", grid.data[((half + dz * r * half) as usize) * n + (half + dx * r * half) as usize])).collect();
            eprintln!("{name}, every 0.05 of the half side: {}", line.join(" "));
        }
    }
    radii.sort_by(|a, b| a.total_cmp(b));
    eprintln!("Size {size}: rim at {:.3} of the half side (quartiles {:.3} – {:.3})", radii[radii.len() / 2], radii[radii.len() / 4], radii[3 * radii.len() / 4]);
}

/// What Erosion does to Mesas' tops at a Duration of 3 and 8, as the
/// user's graph had it (Mesas at their defaults, simulations of 1,024
/// samples): the share of the tops (Duration 0's ground within 4 blocks of
/// the highest) cut deeper than 10 blocks (gullies into their rims) and
/// left within 2 blocks (kept flat). MASSIF_EROSION_TYPE: the Erosion's
/// type (erosion.stream@6).
#[test]
#[ignore]
fn mesa_rims() {
    let e = Engine::new(Settings::default());
    let kind = std::env::var("MASSIF_EROSION_TYPE").unwrap_or_else(|_| "erosion.stream@6".into());
    let mut first: Option<Vec<f32>> = None;
    for duration in [0.0, 3.0, 8.0] {
        let sea = std::env::var("MASSIF_MESA_SEA").is_ok();
        let more = std::env::var("MASSIF_EROSION_PARAMS").map(|p| format!(", {p}")).unwrap_or_default();
        let g = Graph::from_json(&format!(r#"{{ "terrain": {{ "sea": {sea} }}, "nodes": {{ "a": {{ "type": "plateau.mesa@2" }}, "e": {{ "type": "{kind}", "inputs": {{ "height": "a.height" }}, "params": {{ "duration": {duration}{more} }} }}, "out": {{ "type": "output.map", "inputs": {{ "height": "e.height" }} }} }} }}"#)).unwrap();
        let (c, _) = compile(&g, Space::new(4096), 1024);
        let t = Instant::now();
        let grid = e.whole(&c, c.output("height").unwrap(), 2, &never).unwrap();
        let data = grid.data[..grid.rect.area()].to_vec();
        let Some(f) = &first else {
            first = Some(data);
            continue;
        };
        let top = f.iter().cloned().fold(f32::MIN, f32::max);
        let caps: Vec<usize> = (0..f.len()).filter(|&k| f[k] >= top - 4.0).collect();
        let cut = |d: f32| caps.iter().filter(|&&k| f[k] - data[k] > d).count() as f64 / caps.len() as f64 * 100.0;
        // MASSIF_MESA_CUT: a folder for maps of the cut (white 40 blocks)
        // and of the ground, as PGM.
        if let Ok(dir) = std::env::var("MASSIF_MESA_CUT") {
            let n = grid.rect.w as usize;
            let (lo, hi) = (f.iter().cloned().fold(f32::MAX, f32::min), top);
            let pgm = |name: &str, v: &dyn Fn(usize) -> f32| {
                let mut bytes = format!("P5 {n} {n} 255\n").into_bytes();
                bytes.extend((0..n * n).map(|k| (v(k).clamp(0.0, 1.0) * 255.0) as u8));
                std::fs::write(format!("{dir}/{name}-{duration}.pgm"), bytes).unwrap();
            };
            pgm("cut", &|k| (f[k] - data[k]) / 40.0);
            pgm("ground", &|k| (data[k] - lo) / (hi - lo));
            let at = c.output("height").unwrap();
            let flow = e.whole(&c, (at.0, 1), 2, &never).unwrap();
            let fw = flow.rect.w as usize;
            pgm("flow", &|k| flow.data[((k / n) * flow.rect.h as usize / n) * fw + (k % n) * fw / n]);
        }
        let mean_cut = caps.iter().map(|&k| f[k] - data[k]).sum::<f32>() / caps.len() as f32;
        eprintln!("tops' mean cut {mean_cut:.1} blocks");
        eprintln!("{kind}, Duration {duration}: tops cut over 10 blocks {:.1} %, kept within 2 blocks {:.1} % ({} top samples), {:.1} s", cut(10.0), 100.0 - cut(2.0), caps.len(), t.elapsed().as_secs_f64());
    }
}
