//! The Forest node: as dense as its mask asks, never on steep slopes or
//! in water, the same each time and at any resolution.

use massif_core::geometry::Points;
use massif_terrain::compile::{Severity, compile};
use massif_terrain::engine::{Engine, never};
use massif_terrain::kernel::Geo;
use massif_terrain::model::Graph;
use massif_terrain::space::Space;

/// The trees of graph `json`'s node `forest`, at `sim` samples.
fn trees(json: &str, size: u32, sim: u32) -> Points {
    let g = Graph::from_json(json).unwrap();
    let (c, diags) = compile(&g, Space::new(size), sim);
    assert!(diags.iter().all(|d| d.severity != Severity::Error), "{diags:#?}");
    let geo = Engine::new(Default::default()).geometry(&c, c.source("forest", Some("trees")).unwrap(), &never).unwrap();
    match &*geo {
        Geo::Points(p) => p.clone(),
        _ => panic!("points"),
    }
}

const FLAT: &str = r#"{ "nodes": {
    "ground": { "type": "pattern.gradient", "params": { "base": 80, "height": 0 } },
    "density": { "type": "pattern.gradient", "params": { "ends": [{ "x": 0, "z": 0.5 }, { "x": 1, "z": 0.5 }] } },
    "forest": { "type": "points.forest", "inputs": { "density": "density", "height": "ground" }, "params": { "spacing": 8, "seed": 4 } } } }"#;

#[test]
fn the_trees_follow_the_density() {
    let t = trees(FLAT, 2048, 512);
    // Four bands west to east, the mask 0.125, 0.375, 0.625, 0.875 in
    // their middles.
    let mut bands = [0usize; 4];
    for p in &t.items {
        bands[((p.pos[0] / 512.0) as usize).min(3)] += 1;
    }
    let total: usize = bands.iter().sum();
    assert!(total > 10_000, "{total} trees");
    for (k, &n) in bands.iter().enumerate() {
        let share = n as f64 / total as f64;
        let asked = (0.125 + 0.25 * k as f64) / 2.0;
        assert!((share - asked).abs() < 0.02, "band {k}: {share:.3} of the trees, {asked:.3} asked ({bands:?})");
    }
    // Never two trunks closer than the spacing.
    let mut grid: std::collections::HashMap<(i64, i64), Vec<[f64; 3]>> = Default::default();
    for p in &t.items {
        grid.entry(((p.pos[0] / 8.0) as i64, (p.pos[2] / 8.0) as i64)).or_default().push(p.pos);
    }
    for p in &t.items {
        let (i, j) = ((p.pos[0] / 8.0) as i64, (p.pos[2] / 8.0) as i64);
        for q in (-1..=1).flat_map(|a| (-1..=1).map(move |b| (i + a, j + b))).filter_map(|k| grid.get(&k)).flatten() {
            let d = ((q[0] - p.pos[0]).powi(2) + (q[2] - p.pos[2]).powi(2)).sqrt();
            assert!(d == 0.0 || d >= 8.0 - 1e-3, "two trunks {d} blocks apart");
        }
    }
}

#[test]
fn no_tree_on_steep_ground_or_in_water() {
    // Hills across the sea level, steep in places.
    let json = r#"{ "nodes": {
        "ground": { "type": "noise.fbm", "params": { "scale": 160, "height": 90, "base": 20, "seed": 3 } },
        "forest": { "type": "points.forest", "inputs": { "height": "ground" }, "params": { "spacing": 7, "slope": 30, "seed": 2 } } } }"#;
    let g = Graph::from_json(json).unwrap();
    let (c, _) = compile(&g, Space::new(1024), 1024);
    let e = Engine::new(Default::default());
    let t = match &*e.geometry(&c, c.source("forest", Some("trees")).unwrap(), &never).unwrap() {
        Geo::Points(p) => p.clone(),
        _ => unreachable!(),
    };
    let h = e.whole(&c, c.source("ground", None).unwrap(), 0, &never).unwrap();
    let (mut steep, mut land) = (0, 0);
    for k in 0..h.data.len() {
        let (x, z) = ((k % 1024) as i32, (k / 1024) as i32);
        if x > 2 && z > 2 && x < 1021 && z < 1021 && h.at(x, z) >= 62.0 {
            land += 1;
            let s = ((h.at(x + 2, z) - h.at(x - 2, z)).hypot(h.at(x, z + 2) - h.at(x, z - 2))) / 4.0;
            steep += usize::from(s > 30f32.to_radians().tan());
        }
    }
    assert!(steep * 20 > land, "the test's ground has steep slopes: {steep} of {land}");
    assert!(t.items.len() > 2000, "{} trees", t.items.len());
    for p in &t.items {
        let (x, z) = (p.pos[0], p.pos[2]);
        let y = h.bilinear(x, z);
        assert!(y >= 62.0, "a tree in the sea at {x}, {z}: ground {y}");
        let d = 2.0;
        let s = ((h.bilinear(x + d, z) - h.bilinear(x - d, z)).hypot(h.bilinear(x, z + d) - h.bilinear(x, z - d))) / (2.0 * d as f32);
        assert!(s <= 30f32.to_radians().tan() + 1e-3, "a tree on a slope of {:.1}° at {x}, {z}", s.atan().to_degrees());
    }
}

#[test]
fn the_same_forest_each_time_and_at_any_resolution() {
    let json = r#"{ "nodes": {
        "ground": { "type": "noise.fbm", "params": { "scale": 900, "height": 60, "base": 70, "seed": 8 } },
        "density": { "type": "noise.fbm", "params": { "scale": 600, "height": 1, "base": 0.2, "seed": 9 } },
        "forest": { "type": "points.forest", "inputs": { "density": "density", "height": "ground" }, "params": { "spacing": 10, "seed": 6 } } } }"#;
    let a = trees(json, 4096, 1024);
    assert_eq!(a, trees(json, 4096, 1024), "the same trees each time");
    // At a quarter of the resolution, nearly every trunk is where it was,
    // of the same species, size and turn.
    let b = trees(json, 4096, 256);
    let key = |p: &massif_core::geometry::Point| ((p.pos[0] * 16.0) as i64, (p.pos[2] * 16.0) as i64, p.id, p.kind.clone());
    let at: std::collections::HashSet<_> = a.items.iter().map(key).collect();
    let same = b.items.iter().filter(|p| at.contains(&key(p))).count();
    let (na, nb) = (a.items.len(), b.items.len());
    assert!(na > 20_000, "{na} trees");
    assert!(same as f64 >= 0.93 * na.max(nb) as f64, "{same} trees the same of {na} and {nb}");
}

#[test]
fn the_coverage_lies_under_the_crowns() {
    let g = Graph::from_json(FLAT).unwrap();
    let (c, _) = compile(&g, Space::new(1024), 512);
    let e = Engine::new(Default::default());
    let cover = e.whole(&c, c.source("forest", Some("coverage")).unwrap(), 1, &never).unwrap();
    let mean = |x0: usize, x1: usize| {
        let n = cover.rect.w as usize;
        let (mut s, mut k) = (0.0, 0);
        for z in 0..n {
            for x in x0 * n / 4..x1 * n / 4 {
                s += cover.data[z * n + x] as f64;
                k += 1;
            }
        }
        s / k as f64
    };
    // Game trees (the default species' scale) have crowns of 3 to 4 blocks:
    // a quarter of the ground at a density of 0.875 and a spacing of 8.
    let (west, east) = (mean(0, 1), mean(3, 4));
    assert!(west < 0.1 && east > 0.2 && east > 4.0 * west, "covered: {west:.2} west, {east:.2} east");
}

#[test]
fn species_are_found_by_their_old_ids_by_pack_ids_and_by_names() {
    // A graph of 1.5.0: its species written as the fixed choices were,
    // "none" for an empty slot.
    let old = r#"{ "nodes": {
        "ground": { "type": "pattern.gradient", "params": { "base": 80, "height": 0 } },
        "forest": { "type": "points.forest", "inputs": { "height": "ground" }, "params": { "spacing": 8, "seed": 4,
            "species.1": "spruce", "species.2": "giant_sequoia", "species.3": "none", "species.4": "none" } } } }"#;
    let t = trees(old, 512, 256);
    let kinds: std::collections::BTreeSet<&str> = t.items.iter().map(|p| p.kind.as_str()).collect();
    assert_eq!(kinds, ["giant_sequoia", "spruce"].into_iter().collect(), "the old ids are species ids");
    // Saved again, the same words.
    let g = Graph::from_json(old).unwrap();
    let again = g.to_json();
    assert!(again.contains(r#""species.1":"spruce""#) || again.contains(r#""species.1": "spruce""#), "{again}");
    // A tree pack species by its id, another by its name, slots left empty.
    let pack = old.replace(r#""species.1": "spruce", "species.2": "giant_sequoia""#, r#""species.1": "tall_spruces", "species.2": "Big oaks""#);
    let t = trees(&pack, 512, 256);
    let kinds: std::collections::BTreeSet<&str> = t.items.iter().map(|p| p.kind.as_str()).collect();
    assert_eq!(kinds, ["big_oaks", "tall_spruces"].into_iter().collect());
    // A species the map does not have: no trees of it, the others kept.
    let gone = old.replace(r#""species.2": "giant_sequoia""#, r#""species.2": "my_fir""#);
    assert!(trees(&gone, 512, 256).items.iter().all(|p| p.kind == "spruce"));
}

