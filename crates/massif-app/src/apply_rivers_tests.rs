//! The water a terrain graph makes, written into the map by Apply: the
//! rivers the Generator Viewer shows end up as water on the World side,
//! not only its lakes. With MASSIF_SNAPSHOT_DIR, the World map after
//! applying the Canyon country quick start is drawn.

use super::*;
use massif_core::TILE_SIZE;
use massif_core::generate::{GenParams, Landform, generate};
use massif_terrain::engine::Engine;
use massif_terrain::model::Graph;
use std::sync::Arc;

/// Writes `graph` over `doc`'s map as Apply does, to the end.
fn apply(doc: &mut crate::doc::Document, graph: &Graph) {
    let blocks = crate::blocks::BlockLibrary::default();
    let engine = Arc::new(Engine::new(Default::default()));
    let env: Arc<dyn massif_terrain::kernel::Env> = Arc::new(massif_terrain::world::MapEnv::new(&doc.world, 0, 1, "."));
    let mut a = crate::terrain::apply::Applying::start(engine, graph, doc, env, 1, false, None).unwrap();
    let t0 = std::time::Instant::now();
    loop {
        if let Some(r) = a.step(doc, &blocks, None) {
            r.unwrap();
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
        assert!(t0.elapsed().as_secs() < 600, "Apply never finished");
    }
}

/// The columns holding water above the sea: water over their ground at
/// another level than the sea's. Also how many of them stand in water
/// sloping down (a neighbour wet lower): running water, not a lake.
fn wet_columns(doc: &crate::doc::Document) -> (usize, usize) {
    let dim = doc.dimension();
    let sea = doc.world.meta.sea_level as i16;
    let ground = dim.ground();
    let mut levels = std::collections::HashMap::new();
    for pos in ground.positions() {
        let t = ground.view(pos).unwrap();
        let (ox, oz) = pos.origin();
        for lz in 0..TILE_SIZE {
            for lx in 0..TILE_SIZE {
                let i = massif_core::coords::local_index(ox + lx, oz + lz);
                let (top, fluid) = (t.top.get(i), t.fluid.get(i));
                if fluid != sea && fluid as f32 > top {
                    levels.insert((ox + lx, oz + lz), fluid);
                }
            }
        }
    }
    let running = levels.iter().filter(|((x, z), l)| [(1, 0), (-1, 0), (0, 1), (0, -1)].iter().any(|(dx, dz)| levels.get(&(x + dx, z + dz)).is_some_and(|o| o < l))).count();
    (levels.len(), running)
}

/// Edit ▸ Populate whole map with its settings as they come: the columns
/// given trees, by the biome and terrain under them, most first.
fn populate_trees(doc: &mut crate::doc::Document) -> Vec<(String, String, usize)> {
    let reg = doc.world.registry.clone();
    let sea = doc.world.meta.sea_level;
    doc.history.begin("Populate", doc.dim);
    let laid = massif_core::populate::lay(&mut doc.history.edit(&mut doc.world, 0), &reg, &massif_core::auto::AutoRules::default(), sea, &massif_core::populate::Settings::default(), None, &Default::default());
    doc.commit();
    if let Some(r) = laid.registry {
        doc.world.registry = r;
    }
    let reg = &doc.world.registry;
    let ground = doc.dimension().ground();
    let mut by: std::collections::HashMap<(String, String), usize> = std::collections::HashMap::new();
    for pos in ground.positions() {
        let t = ground.view(pos).unwrap();
        for i in 0..massif_core::coords::TILE_AREA {
            if t.objects.get(i) != 0 {
                let biome = reg.biomes.get(t.biome.get(i) as usize).map_or("?".into(), |b| b.id.clone());
                let terrain = reg.terrains.get(t.terrain.get(i) as usize).map_or("?".into(), |b| b.name.clone());
                *by.entry((biome, terrain)).or_default() += 1;
            }
        }
    }
    let mut by: Vec<(String, String, usize)> = by.into_iter().map(|((b, t), n)| (b, t, n)).collect();
    by.sort_by_key(|e| std::cmp::Reverse(e.2));
    by
}

/// Hills worn into valleys, Rivers traced down them, their Height and
/// Water wired to the Map Output: after Apply the map holds the rivers'
/// water, running down their beds, not only the still water of lakes.
#[test]
fn rivers_reach_the_map_on_apply() {
    let world = generate(&GenParams { tiles_x: 4, tiles_z: 4, landform: Landform::Flat, ..Default::default() });
    let mut doc = crate::doc::Document::new(world, None, 1);
    let graph = Graph::from_json(r#"{ "nodes": {
        "land": { "type": "noise.fbm", "params": { "scale": 300, "height": 60, "base": 100 } },
        "rivers": { "type": "water.rivers", "inputs": { "height": "land" }, "params": { "threshold": 0.5, "width": 6, "depth": 2, "lakes": 0.0 } },
        "out": { "type": "output.map", "inputs": { "height": "rivers.height", "water": "rivers.water" } } } }"#).unwrap();
    // The terrain at the map's size: its rivers' widths in the map's blocks.
    let mut graph = graph;
    graph.terrain.size = 512;
    apply(&mut doc, &graph);
    let (wet, running) = wet_columns(&doc);
    eprintln!("rivers on a map of 512²: {wet} columns of water above the sea, {running} of them running down");
    assert!(wet > 600, "the rivers' water is on the map: {wet} columns");
    assert!(running > 10, "running water, not only lakes: {running} columns");
}

/// The Canyon country quick start applied to a map of 2048²: how many
/// columns hold water, and the World map drawn (MASSIF_SNAPSHOT_DIR).
#[test]
#[ignore = "a probe: 2048² of Canyon Lands"]
fn canyon_country_rivers_on_the_world_map() {
    let json = std::fs::read_to_string(std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../massif-terrain/examples/graphs/canyon-country.terrain.json")).unwrap();
    let graph = Graph::from_json(&json).unwrap();
    let mut h = tests::harness_with(ThemeChoice::Dark, 1.0);
    h.run_steps(3);
    {
        let app = h.state_mut();
        let world = generate(&GenParams { tiles_x: 16, tiles_z: 16, landform: Landform::Flat, ..GenParams::default() });
        app.doc = crate::doc::Document::new(world, None, 9);
        let t = std::time::Instant::now();
        apply(&mut app.doc, &graph);
        let (wet, running) = wet_columns(&app.doc);
        eprintln!("Canyon country on 2048²: applied in {:.1} s, {wet} columns of water above the sea, {running} of them running down", t.elapsed().as_secs_f32());
        if std::env::var_os("MASSIF_POPULATE").is_some() {
            let trees = populate_trees(&mut app.doc);
            eprintln!("Populate with its defaults: trees by biome {trees:?}");
        }
        app.map_cache.invalidate_all();
        app.view3d.invalidate_all();
    }
    h.run_steps(5);
    if let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(std::path::PathBuf::from) {
        let (lo, hi) = h.state().doc.dimension().bounds().unwrap();
        let middle = (((lo.x + hi.x + 1) * TILE_SIZE) as f64 / 2.0, ((lo.z + hi.z + 1) * TILE_SIZE) as f64 / 2.0);
        // The whole map, then the canyon's lake with the gullies over it
        // (the user's view), closer.
        for (name, zoom, shift) in [("whole", 0.42, (0.0, 0.0)), ("close", 1.2, (-250.0, -150.0)), ("corner", 0.42, (1024.0 - middle.0, 1024.0 - middle.1))] {
            {
                let m = h.state_mut().maps.values_mut().next().unwrap();
                m.zoom = zoom;
                m.center = [middle.0 + shift.0, middle.1 + shift.1];
            }
            h.run_steps(30);
            let canvas = h.state().maps.values().next().unwrap().canvas();
            let image = h.render().unwrap();
            let (x0, y0) = (canvas.min.x.max(0.0) as u32, canvas.min.y.max(0.0) as u32);
            let (x1, y1) = ((canvas.max.x as u32).min(image.width()), (canvas.max.y as u32).min(image.height()));
            let tag = std::env::var("MASSIF_RIVERS_TAG").unwrap_or_else(|_| "after".into());
            image::imageops::crop_imm(&image, x0, y0, x1 - x0, y1 - y0).to_image().save(dir.join(format!("canyon-world-{name}-{tag}.png"))).unwrap();
        }
    }
}
