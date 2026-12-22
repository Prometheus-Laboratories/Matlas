//! What Apply costs as a map grows (MASSIF_PERF): a terrain graph
//! (MASSIF_APPLY_GRAPH, a `.terrain.json`, or a mountain range with
//! erosion and SatMap) written over flat maps of MASSIF_APPLY_SIZES blocks
//! a side, its own size taken away so that it covers the map: the time,
//! where it went, the most resident memory and the nodes that took most.
//! MASSIF_APPLY_WORLD (a `.massif`) applies that map's own graph over it,
//! at its own size, instead.
//! `MASSIF_PERF=1 cargo test --release -p massif-app apply_cost -- --nocapture`.

use massif_core::generate::{GenParams, Landform, generate};
use massif_terrain::engine::Engine;
use massif_terrain::model::Graph;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

fn rss_mb() -> f64 {
    let out = std::process::Command::new("ps").args(["-o", "rss=", "-p", &std::process::id().to_string()]).output().unwrap();
    String::from_utf8_lossy(&out.stdout).trim().parse::<f64>().unwrap_or(0.0) / 1024.0
}

const RANGE: &str = r#"{ "nodes": {
    "m": { "type": "mountain.range", "params": { "height": 220 } },
    "e": { "type": "erosion.stream@3", "inputs": { "height": "m.height" } },
    "c": { "type": "color.satmap", "inputs": { "height": "e.height", "flow": "e.flow", "wear": "e.wear" } },
    "out": { "type": "output.map", "inputs": { "height": "e.height", "albedo": "c.color" } } } }"#;

#[test]
fn apply_cost() {
    if std::env::var_os("MASSIF_PERF").is_none() {
        return;
    }
    let text = match std::env::var_os("MASSIF_APPLY_GRAPH") {
        Some(f) => std::fs::read_to_string(f).unwrap(),
        None => RANGE.to_owned(),
    };
    let mut graph = Graph::from_json(&text).unwrap();
    let world_file = std::env::var_os("MASSIF_APPLY_WORLD");
    let sizes: Vec<u32> = std::env::var("MASSIF_APPLY_SIZES").ok().map(|v| v.split(',').filter_map(|s| s.trim().parse().ok()).collect()).unwrap_or(vec![2048, 4096]);
    let blocks = crate::blocks::BlockLibrary::default();
    for size in sizes {
        let tiles = size.div_ceil(massif_core::TILE_SIZE as u32) as i32;
        let world = match &world_file {
            Some(f) => {
                let w = massif_format::load(std::path::Path::new(f)).unwrap();
                graph = massif_terrain::world::graph_of(&w).expect("a terrain graph").0;
                w
            }
            None => generate(&GenParams { tiles_x: tiles, tiles_z: tiles, landform: Landform::Flat, ..GenParams::default() }),
        };
        println!("{} nodes", graph.nodes.len());
        let mut doc = crate::doc::Document::new(world, None, 1);
        let before = rss_mb();
        let most = Arc::new(AtomicU64::new(0));
        let done = Arc::new(AtomicBool::new(false));
        let (m, d) = (most.clone(), done.clone());
        let watch = std::thread::spawn(move || {
            while !d.load(Ordering::Relaxed) {
                m.fetch_max(rss_mb() as u64, Ordering::Relaxed);
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
        });
        let engine = Arc::new(Engine::new(Default::default()));
        let env: Arc<dyn massif_terrain::kernel::Env> = Arc::new(massif_terrain::world::MapEnv::new(&doc.world, 0, 1, "."));
        let t0 = std::time::Instant::now();
        let cpu0 = cpu_seconds();
        let mut a = crate::terrain::apply::Applying::start(engine.clone(), &graph, &mut doc, env, 1, false, None).unwrap();
        let mut said = 0;
        let r = loop {
            if let Some(r) = a.step(&mut doc, &blocks, None) {
                break r.unwrap();
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
            let s = t0.elapsed().as_secs();
            if std::env::var_os("MASSIF_TRACE").is_some() && s >= said + 10 {
                said = s;
                println!("  {s} s: {:.0} %, {:.0} MB", a.progress() * 100.0, rss_mb());
            }
        };
        done.store(true, Ordering::Relaxed);
        watch.join().unwrap();
        let mut nodes: Vec<(String, (u64, f64))> = engine.counters.by_node.lock().unwrap().iter().map(|(k, v)| (k.clone(), *v)).collect();
        nodes.sort_by(|a, b| b.1.1.total_cmp(&a.1.1));
        for (id, (tiles, ms)) in nodes.iter().take(15) {
            println!("  {:8.1} s  {tiles:6} tiles  {id}", ms / 1000.0);
        }
        println!("{size}: {:.1} s ({:.0} s CPU), {} windows, {:?}, resident {before:.0} MB before, {} MB at most", t0.elapsed().as_secs_f64(), cpu_seconds() - cpu0, r.windows, r.timings, most.load(Ordering::Relaxed));
    }
}

/// CPU seconds this process has used.
fn cpu_seconds() -> f64 {
    let out = std::process::Command::new("ps").args(["-o", "time=", "-p", &std::process::id().to_string()]).output().unwrap();
    let s = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    s.split(':').fold(0.0, |acc, p| acc * 60.0 + p.parse::<f64>().unwrap_or(0.0))
}
