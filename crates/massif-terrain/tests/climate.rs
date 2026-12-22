//! Climate: cold with height, a rain shadow behind a ridge, damp by the
//! sea, the right biomes.

use massif_terrain::compile::{Compiled, compile, compile_in};
use massif_terrain::engine::{Engine, Settings, never};
use massif_terrain::kernel::{Env, Grid};
use massif_terrain::model::Graph;
use massif_terrain::space::{Rect, Space};
use std::sync::Arc;

fn compiled(json: &str) -> Compiled {
    let (c, diags) = compile(&Graph::from_json(json).unwrap(), Space::new(2048), 512);
    assert!(diags.is_empty(), "{diags:?}");
    c
}

fn grid(c: &Compiled, id: &str, port: Option<&str>, lod: i8) -> Grid {
    Engine::new(Settings::default()).whole(c, c.source(id, port).unwrap(), lod, &never).unwrap()
}

#[test]
fn colder_with_height_and_toward_the_cold_side() {
    let c = compiled(r#"{ "nodes": {
        "low": { "type": "pattern.constant", "params": { "value": 62 } },
        "high": { "type": "pattern.constant", "params": { "value": 162 } },
        "t_low": { "type": "climate.temperature", "inputs": { "height": "low" }, "params": { "variation": 0, "toward": 90, "warm": 30, "cold": -10 } },
        "t_high": { "type": "climate.temperature", "inputs": { "height": "high" }, "params": { "variation": 0, "toward": 90, "warm": 30, "cold": -10 } }
    } }"#);
    let (lo, hi) = (grid(&c, "t_low", Some("celsius"), 3), grid(&c, "t_high", Some("celsius"), 3));
    // 100 blocks higher, 5 °C colder.
    assert!((lo.at(100, 100) - hi.at(100, 100) - 5.0).abs() < 1e-3);
    // The south (high z) is warm, the north cold.
    assert!((lo.at(128, 255) - 30.0).abs() < 0.5 && (lo.at(128, 0) + 10.0).abs() < 0.5, "{} {}", lo.at(128, 255), lo.at(128, 0));
    let mask = grid(&c, "t_low", None, 3);
    assert!((mask.at(128, 255) - (60.0 / 75.0)).abs() < 0.01);
}

#[test]
fn a_ridge_casts_a_rain_shadow() {
    // A north–south ridge in the middle, the wind blowing east over it.
    let c = compiled(r#"{ "nodes": {
        "ridge": { "type": "pattern.gradient", "params": { "ends": [[0, 0.5], [1, 0.5]], "profile": [[0, 0], [0.5, 1], [1, 0]], "height": 200, "base": 70 } },
        "rain": { "type": "climate.rainfall", "inputs": { "height": "ridge" }, "params": { "direction": 0 } }
    } }"#);
    let rain = grid(&c, "rain", None, 2);
    let windward: f32 = (60..120).map(|x| rain.at(x, 256)).sum::<f32>() / 60.0;
    let lee: f32 = (392..452).map(|x| rain.at(x, 256)).sum::<f32>() / 60.0;
    assert!(windward > 2.0 * lee, "windward {windward}, lee {lee}");
    let (lo, hi) = rain.range();
    assert!(lo >= 0.0 && hi <= 1.0);
}

#[test]
fn damp_by_the_sea_dry_inland() {
    // Sea in the west, land rising to the east.
    let c = compiled(r#"{ "nodes": {
        "land": { "type": "pattern.gradient", "params": { "ends": [[0, 0.5], [1, 0.5]], "height": 80, "base": 30 } },
        "hum": { "type": "climate.humidity", "inputs": { "height": "land" }, "params": { "inland": 300, "variation": 0, "irregularity": 0 } },
        "wavy": { "type": "climate.humidity", "inputs": { "height": "land" }, "params": { "inland": 300, "variation": 0 } }
    } }"#);
    let h = grid(&c, "hum", None, 2);
    // The shore is about 820 blocks from the west edge (sample 205).
    assert!(h.at(100, 200) > 0.99, "at sea");
    assert!(h.at(215, 200) > 0.8, "by the shore: {}", h.at(215, 200));
    // 1180 blocks from the shore.
    assert!(h.at(500, 200) < 0.03, "far inland: {}", h.at(500, 200));
    // Irregular: the band's width varies along the coast.
    let w = grid(&c, "wavy", None, 2);
    let along: Vec<f32> = (0..512).step_by(16).map(|z| w.at(260, z)).collect();
    let (lo, hi) = along.iter().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
    assert!(hi - lo > 0.1, "{lo} {hi}");
}

#[test]
fn the_wind_goes_round_high_ground() {
    let c = compiled(r#"{ "nodes": {
        "flat": { "type": "pattern.constant", "params": { "value": 70 } },
        "cone": { "type": "pattern.gradient", "params": { "kind": "radial", "ends": [[0.5, 0.5], [0.6, 0.5]], "profile": [[0, 1], [1, 0]], "height": 150, "base": 70 } },
        "calm": { "type": "climate.wind", "inputs": { "height": "flat" }, "params": { "direction": 0, "strength": 2 } },
        "round": { "type": "climate.wind", "inputs": { "height": "cone" }, "params": { "direction": 0, "deflection": 1 } }
    } }"#);
    let calm = grid(&c, "calm", None, 3);
    assert_eq!(calm.planes, 2);
    assert!((calm.at_plane(0, 50, 50) - 2.0).abs() < 1e-5 && calm.at_plane(1, 50, 50).abs() < 1e-5);
    // North of the cone's centre, on its upwind flank, the wind turns
    // north (−z) to go round.
    let round = grid(&c, "round", None, 3);
    let (x, z) = (128 - 10, 128 - 6);
    assert!(round.at_plane(1, x, z) < -0.2, "{}", round.at_plane(1, x, z));
}

/// The ids of a world's biomes: their place in the climate table, plus one.
struct Biomes;

impl Env for Biomes {
    fn biome_id(&self, name: &str) -> Option<u16> {
        massif_terrain_biomes().iter().position(|id| *id == name).map(|i| i as u16 + 1)
    }
}

fn massif_terrain_biomes() -> Vec<&'static str> {
    vec!["minecraft:warm_ocean", "minecraft:desert", "minecraft:snowy_plains", "minecraft:jungle", "minecraft:stony_peaks", "minecraft:beach", "minecraft:badlands"]
}

#[test]
fn biomes_follow_the_climate() {
    let g = Graph::from_json(r#"{ "nodes": {
        "relief": { "type": "pattern.gradient", "params": { "ends": [[0, 0.5], [1, 0.5]], "height": 300, "base": 0 } },
        "hot": { "type": "pattern.constant", "params": { "value": 0.85 } },
        "cold": { "type": "pattern.constant", "params": { "value": 0.1 } },
        "dry": { "type": "pattern.constant", "params": { "value": 0.05 } },
        "wet": { "type": "pattern.constant", "params": { "value": 0.9 } },
        "desert": { "type": "climate.biomes", "inputs": { "temperature": "hot", "humidity": "dry", "height": "relief" } },
        "jungle": { "type": "climate.biomes", "inputs": { "temperature": "hot", "humidity": "wet" } },
        "tundra": { "type": "climate.biomes", "inputs": { "temperature": "cold", "humidity": "dry" } }
    } }"#)
    .unwrap();
    let (c, diags) = compile_in(&g, Space::new(2048), 512, Arc::new(Biomes));
    assert!(diags.is_empty(), "{diags:?}");
    let e = Engine::new(Settings::default());
    let id = |node: &str, x: i32| e.region(&c, c.source(node, None).unwrap(), 3, Rect::new(0, 128, 256, 1), &never).unwrap().at(x, 128) as usize;
    let name = |i: usize| if i == 0 { "unknown" } else { massif_terrain_biomes()[i - 1] };
    // The relief rises from 0 (sea) to 300 west to east; the sea level is 62.
    assert_eq!(name(id("desert", 10)), "minecraft:warm_ocean");
    assert_eq!(name(id("desert", 54)), "minecraft:beach");
    assert_eq!(name(id("desert", 80)), "minecraft:desert");
    // Hot, dry and high: badlands.
    assert_eq!(name(id("desert", 120)), "minecraft:badlands");
    assert_eq!(name(id("desert", 250)), "minecraft:stony_peaks");
    assert_eq!(name(id("jungle", 120)), "minecraft:jungle");
    assert_eq!(name(id("tundra", 120)), "minecraft:snowy_plains");
    // Unknown to the world: 0, which lets the exporter decide.
    let colour = e.region(&c, c.source("desert", Some("color")).unwrap(), 3, Rect::new(0, 128, 256, 1), &never).unwrap();
    assert_eq!(colour.planes, 3);
}

// ------------------------------------------------- the second versions --

fn compiled_at(json: &str, size: u32, sims: u32) -> Compiled {
    let (c, diags) = compile(&Graph::from_json(json).unwrap(), Space::new(size), sims);
    assert!(diags.is_empty(), "{diags:?}");
    c
}

/// A north–south ridge 200 blocks high in the middle of 2,048 blocks.
const RIDGE: &str = r#""ridge": { "type": "pattern.gradient", "params": { "ends": [[0, 0.5], [1, 0.5]], "profile": [[0, 0], [0.4, 0], [0.5, 1], [0.6, 0], [1, 0]], "height": 200, "base": 70 } }"#;

#[test]
fn temperature_2_lapse_sun_and_heat() {
    // An east–west ridge: its south face looks at the sun (toward 90).
    let c = compiled(r#"{ "nodes": {
        "low": { "type": "pattern.constant", "params": { "value": 62 } },
        "high": { "type": "pattern.constant", "params": { "value": 162 } },
        "ridge": { "type": "pattern.gradient", "params": { "ends": [[0.5, 0], [0.5, 1]], "profile": [[0, 0], [0.3, 0], [0.5, 1], [0.7, 0], [1, 0]], "height": 300, "base": 62 } },
        "hot": { "type": "pattern.constant", "params": { "value": 1 } },
        "t_low": { "type": "climate.temperature@2", "inputs": { "height": "low" }, "params": { "variation": 0 } },
        "t_high": { "type": "climate.temperature@2", "inputs": { "height": "high" }, "params": { "variation": 0 } },
        "t_hot": { "type": "climate.temperature@2", "inputs": { "height": "low", "heat": "hot" }, "params": { "variation": 0 } },
        "t_ridge": { "type": "climate.temperature@2", "inputs": { "height": "ridge" }, "params": { "variation": 0, "warm": 15, "cold": 15 } }
    } }"#);
    let (lo, hi) = (grid(&c, "t_low", Some("celsius"), 2), grid(&c, "t_high", Some("celsius"), 2));
    // 100 blocks of 8 m: 800 m, 5.2 °C colder.
    assert!((lo.at(100, 100) - hi.at(100, 100) - 5.2).abs() < 1e-3, "{}", lo.at(100, 100) - hi.at(100, 100));
    let hot = grid(&c, "t_hot", Some("celsius"), 2);
    assert!((hot.at(100, 100) - lo.at(100, 100) - 20.0).abs() < 1e-3);
    // The same height on either face: the south one warmer.
    let r = grid(&c, "t_ridge", Some("celsius"), 2);
    let (north, south) = (r.at(256, 256 - 40), r.at(256, 256 + 40));
    assert!(south > north + 2.0, "south {south}, north {north}");
}

#[test]
fn wind_2_calms_in_the_lee_and_speeds_over_crests() {
    let c = compiled(&format!(r#"{{ "nodes": {{ {RIDGE},
        "flat": {{ "type": "pattern.constant", "params": {{ "value": 70 }} }},
        "calm": {{ "type": "climate.wind@2", "inputs": {{ "height": "flat" }}, "params": {{ "direction": 0, "speed": 40 }} }},
        "wind": {{ "type": "climate.wind@2", "inputs": {{ "height": "ridge" }}, "params": {{ "direction": 0, "speed": 40, "scale": 400 }} }}
    }} }}"#));
    let calm = grid(&c, "calm", Some("kmh"), 2);
    assert!((calm.at(100, 100) - 40.0).abs() < 1e-3);
    let v = grid(&c, "calm", None, 2);
    assert!((v.at_plane(0, 100, 100) - 1.0).abs() < 1e-4 && v.at_plane(1, 100, 100).abs() < 1e-4);
    let w = grid(&c, "wind", Some("kmh"), 2);
    // The crest is at sample 256; the lee east of it.
    let (crest, upwind, lee) = (w.at(256, 256), w.at(120, 256), w.at(300, 256));
    assert!(crest > 1.3 * upwind, "crest {crest}, upwind {upwind}");
    assert!(lee < 0.6 * upwind, "lee {lee}, upwind {upwind}");
}

#[test]
fn wind_2_runs_along_valleys() {
    // Two valleys 80 blocks deep: one lying with the wind (east–west), one
    // across it (north–south), far apart.
    let c = compiled(r#"{ "nodes": {
        "along": { "type": "pattern.gradient", "params": { "ends": [[0.5, 0], [0.5, 1]], "profile": [[0, 1], [0.15, 1], [0.25, 0], [0.35, 1], [1, 1]], "height": 80, "base": 70 } },
        "across": { "type": "pattern.gradient", "params": { "ends": [[0, 0.5], [1, 0.5]], "profile": [[0, 1], [0.65, 1], [0.75, 0], [0.85, 1], [1, 1]], "height": 80, "base": 70 } },
        "both": { "type": "combine.blend", "inputs": { "a": "along", "b": "across" }, "params": { "mode": "min" } },
        "wind": { "type": "climate.wind@2", "inputs": { "height": "both" }, "params": { "direction": 20, "speed": 30, "scale": 600, "lee": 0, "ridges": 0 } }
    } }"#);
    let v = grid(&c, "wind", None, 2);
    let s = grid(&c, "wind", Some("kmh"), 2);
    // In the valley lying east–west (z at 0.25), west of the other: the
    // wind turns east, along it, and blows faster than it does across the
    // other valley's floor.
    let (x, z) = (150, 128);
    let turn = v.at_plane(1, x, z).atan2(v.at_plane(0, x, z)).to_degrees();
    assert!(turn.abs() < 12.0, "{turn}");
    let (with, against) = (s.at(x, z), s.at(384, 400));
    assert!(with > 1.2 * against, "along {with}, across {against}");
}

#[test]
fn humidity_2_rains_on_the_windward_side() {
    // The sea west of 400 blocks, the ridge in the middle, the wind east.
    let c = compiled(&format!(r#"{{ "nodes": {{ {RIDGE},
        "sea": {{ "type": "pattern.gradient", "params": {{ "ends": [[0, 0.5], [1, 0.5]], "profile": [[0, 0], [0.2, 0], [0.21, 1], [1, 1]], "height": 70, "base": 0 }} }},
        "land": {{ "type": "combine.blend", "inputs": {{ "a": "sea", "b": "ridge" }}, "params": {{ "mode": "max" }} }},
        "wind": {{ "type": "climate.wind@2", "inputs": {{ "height": "land" }}, "params": {{ "direction": 0 }} }},
        "hum": {{ "type": "climate.humidity@2", "inputs": {{ "height": "land", "wind": "wind" }}, "params": {{ "variation": 0, "rivers": 0 }} }},
        "plain": {{ "type": "climate.humidity@2", "inputs": {{ "height": "sea" }}, "params": {{ "variation": 0, "rivers": 0 }} }}
    }} }}"#));
    let h = grid(&c, "hum", None, 2);
    let rain = grid(&c, "hum", Some("rain"), 2);
    let mean = |g: &Grid, x0: i32, x1: i32| (x0..x1).map(|x| g.at(x, 256)).sum::<f32>() / (x1 - x0) as f32;
    let (windward, lee) = (mean(&h, 180, 240), mean(&h, 300, 360));
    assert!(windward > lee + 0.15, "windward {windward}, lee {lee}");
    assert!(mean(&rain, 200, 250) > 2.0 * mean(&rain, 300, 400));
    // Over flat land, drier away from the sea.
    let p = grid(&c, "plain", None, 2);
    assert!(p.at(50, 256) > 0.99 && p.at(120, 256) > p.at(300, 256) && p.at(300, 256) > p.at(500, 256), "{} {} {}", p.at(120, 256), p.at(300, 256), p.at(500, 256));
}

#[test]
fn climate_2_is_the_same_at_every_resolution() {
    let json = format!(r#"{{ "nodes": {{ {RIDGE},
        "wind": {{ "type": "climate.wind@2", "inputs": {{ "height": "ridge" }}, "params": {{ "direction": 30, "scale": 500 }} }},
        "hum": {{ "type": "climate.humidity@2", "inputs": {{ "height": "ridge", "wind": "wind" }} }}
    }} }}"#);
    // The simulations run at 256 and at 1,024 samples a side.
    let (coarse, fine) = (compiled_at(&json, 2048, 256), compiled_at(&json, 2048, 1024));
    for (node, port, tol) in [("wind", Some("kmh"), 1.5), ("hum", None, 0.04)] {
        let (a, b) = (grid(&coarse, node, port, 3), grid(&fine, node, port, 3));
        let worst = a.data.iter().zip(&b.data).map(|(x, y)| (x - y).abs()).fold(0.0f32, f32::max);
        assert!(worst < tol, "{node}: {worst}");
        // And the same twice.
        assert_eq!(b.data, grid(&fine, node, port, 3).data);
    }
}

#[test]
fn biomes_2_follow_whittaker() {
    let g = Graph::from_json(r#"{ "nodes": {
        "hot": { "type": "pattern.constant", "params": { "value": 0.75 } },
        "cold": { "type": "pattern.constant", "params": { "value": 0.2 } },
        "dry": { "type": "pattern.constant", "params": { "value": 0.05 } },
        "wet": { "type": "pattern.constant", "params": { "value": 0.95 } },
        "desert": { "type": "climate.biomes@2", "inputs": { "temperature": "hot", "humidity": "dry" }, "params": { "wiggle": 0 } },
        "jungle": { "type": "climate.biomes@2", "inputs": { "temperature": "hot", "humidity": "wet" }, "params": { "wiggle": 0 } },
        "tundra": { "type": "climate.biomes@2", "inputs": { "temperature": "cold", "humidity": "dry" }, "params": { "wiggle": 0 } }
    } }"#)
    .unwrap();
    let (c, diags) = compile_in(&g, Space::new(2048), 512, Arc::new(Biomes));
    assert!(diags.is_empty(), "{diags:?}");
    let e = Engine::new(Settings::default());
    let at = |node: &str, port: Option<&str>| e.region(&c, c.source(node, port).unwrap(), 3, Rect::new(0, 128, 256, 1), &never).unwrap().at(100, 128);
    let name = |i: f32| if i == 0.0 { "unknown" } else { massif_terrain_biomes()[i as usize - 1] };
    assert_eq!(name(at("desert", None)), "minecraft:desert");
    assert_eq!(name(at("jungle", None)), "minecraft:jungle");
    assert_eq!(name(at("tundra", None)), "minecraft:snowy_plains");
    assert_eq!(at("desert", Some("trees")), 0.0);
    assert!(at("jungle", Some("trees")) > 0.9);
}

/// The climate example: it builds, its climate is sane, and each node's
/// time at the preview's 512 and Apply's 4,096 (`MASSIF_PERF=1` prints
/// them).
#[test]
fn the_climate_example_works() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/graphs/m5-climate.json");
    let g = Graph::from_json(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let perf = std::env::var_os("MASSIF_PERF").is_some();
    for sims in if perf { vec![512, 1024, 4096] } else { vec![512] } {
        let (c, diags) = compile(&g, Space::new(4096), sims);
        assert!(diags.is_empty(), "{diags:?}");
        let e = Engine::new(Settings::default());
        let lod = c.sim_lod();
        let mut line = format!("sims {sims}:");
        for (node, port) in [("land", None), ("wind", None), ("hum", None), ("temp", Some("celsius")), ("biomes", Some("trees"))] {
            let t0 = std::time::Instant::now();
            let grid = e.whole(&c, c.source(node, port).unwrap(), lod, &never).unwrap();
            line += &format!(" {node} {:.0} ms", t0.elapsed().as_secs_f64() * 1000.0);
            assert!(grid.data.iter().all(|v| v.is_finite()), "{node}");
        }
        if perf {
            eprintln!("{line}");
        }
        // The wind turns round the range and along its valleys: its way
        // spreads over tens of degrees, its speed by a factor of several.
        let w = e.whole(&c, c.source("wind", None).unwrap(), lod, &never).unwrap();
        let mut angles: Vec<f32> = (0..w.rect.area()).map(|k| w.plane(1)[k].atan2(w.plane(0)[k]).to_degrees()).collect();
        angles.sort_by(f32::total_cmp);
        let pick = |q: f32| angles[((angles.len() - 1) as f32 * q) as usize];
        let kmh = e.whole(&c, c.source("wind", Some("kmh")).unwrap(), lod, &never).unwrap();
        let (slow, fast) = kmh.range();
        if perf {
            eprintln!("sims {sims}: wind way {:.0}° to {:.0}° (5–95 %), {:.0}° to {:.0}° in all; {slow:.0} to {fast:.0} km/h", pick(0.05), pick(0.95), pick(0.0), pick(1.0));
        }
        assert!(pick(0.95) - pick(0.05) > 20.0 && fast > 2.5 * slow, "{} {} {slow} {fast}", pick(0.05), pick(0.95));
        let t = e.whole(&c, c.source("temp", Some("celsius")).unwrap(), lod, &never).unwrap();
        let (lo, hi) = t.range();
        assert!(lo > -25.0 && hi < 40.0 && hi - lo > 10.0, "{lo}..{hi}");
    }
}


/// `src` of `g` (an output of a composite as well), worked out whole.
fn made(g: &Graph, c: &Compiled, src: &str, lod: i8) -> Grid {
    let s = massif_terrain::lower::resolve(g, src).unwrap_or_else(|| panic!("{src}"));
    let (node, port) = s.split_once('.').map_or((s.as_str(), None), |(n, p)| (n, Some(p)));
    grid(c, node, port, lod)
}

/// A graph and what it compiles to.
fn both(json: &str) -> (Graph, Compiled) {
    let g = Graph::from_json(json).unwrap();
    let (c, diags) = compile(&g, Space::new(2048), 512);
    assert!(diags.is_empty(), "{diags:?}");
    (g, c)
}

/// A relief with sea, a coast and a range, for the Climate hub's tests.
const RELIEF: &str = r#""coast": { "type": "coast.coastline", "params": { "land": 0.55, "scale": 1500, "height": 70 } },
        "range": { "type": "mountain.range", "params": { "spine": [{"x":0.3,"z":0.2},{"x":0.5,"z":0.6},{"x":0.6,"z":0.9}], "height": 180, "width": 600, "base": 0 } },
        "land": { "type": "combine.blend", "inputs": { "a": "coast", "b": "range" }, "params": { "mode": "add" } }"#;

/// The hub and its outputs, as the nodes inside give them.
const HUB_PORTS: &[(&str, &str, &str)] = &[("wind", "wind", "wind"), ("temperature", "temp", "temperature"), ("humidity", "hum", "humidity"), ("rain", "hum", "rain"), ("biome", "biomes", "biome"), ("trees", "biomes", "trees"), ("color", "biomes", "color")];

/// The Climate hub gives the same maps as Wind, Humidity, Temperature and
/// Biomes wired by hand with the same settings.
#[test]
fn the_climate_hub_is_its_nodes_wired_by_hand() {
    let (g, c) = both(&format!(
        r#"{{ "nodes": {{ {RELIEF},
        "hub": {{ "type": "massif:climate", "inputs": {{ "height": "land" }}, "params": {{ "seed": 7, "direction": 20, "speed": 40, "warm": 25, "cold": 0, "inland": 2000, "peaks": 150 }} }},
        "wind": {{ "type": "climate.wind@2", "inputs": {{ "height": "land" }}, "params": {{ "direction": 20, "speed": 40 }} }},
        "hum": {{ "type": "climate.humidity@2", "inputs": {{ "height": "land", "wind": "wind.wind" }}, "params": {{ "direction": 20, "inland": 2000, "seed": 7 }} }},
        "temp": {{ "type": "climate.temperature@2", "inputs": {{ "height": "land", "humidity": "hum.humidity" }}, "params": {{ "warm": 25, "cold": 0, "seed": 7 }} }},
        "biomes": {{ "type": "climate.biomes@2", "inputs": {{ "temperature": "temp.temperature", "humidity": "hum.humidity", "height": "land" }}, "params": {{ "peaks": 150, "seed": 7 }} }}
    }} }}"#
    ));
    for lod in [3, 2] {
        for (out, node, port) in HUB_PORTS {
            let (a, b) = (made(&g, &c, &format!("hub.{out}"), lod), grid(&c, node, Some(port), lod));
            assert_eq!(a.data, b.data, "{out} at lod {lod}");
        }
    }
}

/// The same hub twice gives the same climate, and another seed another.
#[test]
fn the_climate_hub_is_deterministic() {
    let json = |seed: u32| format!(r#"{{ "nodes": {{ {RELIEF}, "hub": {{ "type": "massif:climate", "inputs": {{ "height": "land" }}, "params": {{ "seed": {seed} }} }} }} }}"#);
    let (a, b, other) = (both(&json(3)), both(&json(3)), both(&json(4)));
    let at = |(g, c): &(Graph, Compiled), out: &str| made(g, c, &format!("hub.{out}"), 3).data;
    for (out, _, _) in HUB_PORTS {
        assert_eq!(at(&a, out), at(&b, out), "{out}");
    }
    assert_ne!(at(&a, "temperature"), at(&other, "temperature"));
}

/// The example of Height → Climate → Forest builds, gives trees, and
/// MassifScript writes it and makes it again.
#[test]
fn the_climate_hub_example_feeds_a_forest_and_round_trips() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/graphs/climate-forest.terrain.json");
    let g = Graph::from_json(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let (c, diags) = compile(&g, Space::new(4096), 512);
    assert!(diags.is_empty(), "{diags:?}");
    let e = Engine::new(Settings::default());
    let lod = c.sim_lod();
    let src = massif_terrain::lower::resolve(&g, "climate.trees").unwrap();
    let (node, port) = src.split_once('.').unwrap();
    let trees = e.whole(&c, c.source(node, Some(port)).unwrap(), lod, &never).unwrap();
    let (lo, hi) = trees.range();
    assert!(lo >= 0.0 && hi > 0.5, "{lo}..{hi}");
    let coverage = e.whole(&c, c.source("forest", Some("coverage")).unwrap(), lod, &never).unwrap();
    assert!(coverage.data.iter().any(|v| *v > 0.5), "the forest grows");
    let script = massif_terrain::mscript::decompile(&g, Some("Climate"));
    assert!(script.contains("Climate("), "{script}");
    let again = massif_terrain::mscript::build(&script).unwrap_or_else(|e| panic!("{e:?}\n{script}"));
    assert_eq!(massif_terrain::mscript::decompile(&again, Some("Climate")), script);
    assert_eq!(again.nodes["climate"].kind, "massif:climate");
    assert_eq!(again.nodes["climate"].params, g.nodes["climate"].params);
}
