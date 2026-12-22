//! A released node version gives the same results forever: graphs leave
//! defaults out and exports are deterministic, so a change to a released
//! kernel would change maps already made. Each version's outputs with its
//! default settings, on the CPU, are summed up in `golden.txt` (mean,
//! spread and sixteen samples); a change fails here — make a new version of
//! the node instead. `MASSIF_WRITE_GOLDEN=1` writes the file again, for new
//! node versions only.

use massif_terrain::compile::compile;
use massif_terrain::engine::{Engine, never};
use massif_terrain::format;
use massif_terrain::model::Graph;
use massif_terrain::registry::PortKind;
use massif_terrain::space::Space;
use std::collections::BTreeMap;
use std::path::PathBuf;

/// The village pack the village nodes are pinned with: Massif's test
/// boxes, written once.
fn village_pack() -> String {
    static PACK: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    PACK.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("massif-golden-pack-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let root = massif_structures::village::testpack::write_pack(&dir).unwrap();
        serde_json::to_string(&root.to_string_lossy()).unwrap()
    })
    .clone()
}

/// Each output of each node version, summed up.
fn fingerprints() -> BTreeMap<String, Vec<f64>> {
    let mut out = BTreeMap::new();
    for spec in format::public().filter(|s| !s.is_output()) {
        let village = spec.id.starts_with("village.");
        let mut inputs = Vec::new();
        for port in spec.inputs.iter().filter(|p| !p.optional) {
            let src = match port.kind {
                PortKind::Color => "paint",
                PortKind::Terrain => "lay",
                PortKind::Points if village => "sq",
                PortKind::Points => "pts",
                PortKind::Splines => "rd",
                PortKind::Footprints => "lt",
                PortKind::Instances => "bd",
                PortKind::Density => "vol",
                PortKind::Layer => "cav",
                _ => "feed",
            };
            inputs.push(format!(r#""{}": "{src}""#, port.name));
        }
        // A node whose inputs grow: two reliefs, the second through a mask.
        if spec.grows() {
            inputs.extend([r#""in.1": "feed""#.to_owned(), r#""in.2": "feed2""#.to_owned(), r#""mask.2": "mask2""#.to_owned()]);
        }
        // A graph of version 3, as maps already made saved them: their
        // Forests keep the Grand trees of then through the upgrade.
        let json = format!(
            r#"{{ "version": 3, "nodes": {{ "feed": {{ "type": "noise.fbm", "params": {{ "scale": 400, "height": 120, "base": 40, "seed": 1 }} }},
            "feed2": {{ "type": "noise.fbm", "params": {{ "scale": 900, "height": 200, "base": 20, "seed": 9 }} }},
            "mask2": {{ "type": "pattern.gradient" }},
            "paint": {{ "type": "color.gradient", "inputs": {{ "in": "feed" }} }}, "lay": {{ "type": "terrain.layers" }}, "pts": {{ "type": "points.scatter", "inputs": {{ "height": "feed" }}, "params": {{ "spacing": 128, "seed": 2 }} }},
            "sq": {{ "type": "village.site", "inputs": {{ "height": "feed" }}, "params": {{ "houses": 30, "seed": 4 }} }},
            "rd": {{ "type": "village.roads", "inputs": {{ "height": "feed", "squares": "sq" }}, "params": {{ "pack": {pack}, "seed": 5 }} }},
            "lt": {{ "type": "village.plots", "inputs": {{ "squares": "sq", "roads": "rd" }}, "params": {{ "pack": {pack}, "seed": 6 }} }},
            "bd": {{ "type": "village.buildings", "inputs": {{ "height": "feed", "squares": "sq", "roads": "rd", "plots": "lt" }}, "params": {{ "pack": {pack}, "seed": 7 }} }},
            "vol": {{ "type": "volume.from_height", "inputs": {{ "height": "feed" }} }}, "cav": {{ "type": "caves.layer", "params": {{ "seed": 4 }} }},
            "n": {{ "type": "{}", "inputs": {{ {} }}, "params": {{ "seed": 3 }} }} }} }}"#,
            spec.type_name(),
            inputs.join(", "),
            pack = village_pack()
        );
        let mut g = Graph::from_json(&json).unwrap();
        if !spec.has_seed() {
            g.nodes.get_mut("n").unwrap().params.clear();
        }
        if spec.param("pack").is_some() {
            g.nodes.get_mut("n").unwrap().params.insert("pack".into(), serde_json::from_str(&village_pack()).unwrap());
        }
        let (c, _) = compile(&g, Space::new(2048), 256);
        let e = Engine::new(Default::default());
        for port in spec.outputs {
            if port.kind.is_volume() {
                // A volume: four bricks about the terrain, their means.
                let bricks = e.bricks(&c, c.source("n", Some(port.name)).unwrap(), &[[0, 48, 0], [512, 64, 512], [1024, 96, 256], [256, 0, 1536]], &never).unwrap();
                let f: Vec<f64> = bricks.iter().map(|b| b.data.iter().map(|v| *v as f64).sum::<f64>() / b.data.len() as f64).collect();
                out.insert(format!("{}.{}", spec.type_name(), port.name), f);
                continue;
            }
            if port.kind.is_geometry() {
                // Geometry: how many, and where they are on the whole.
                let geo = e.geometry(&c, c.source("n", Some(port.name)).unwrap(), &never).unwrap();
                let pos: Vec<[f64; 3]> = match &*geo {
                    massif_terrain::kernel::Geo::Points(p) => p.items.iter().map(|p| p.pos).collect(),
                    massif_terrain::kernel::Geo::Splines(s) => s.lines.iter().flat_map(|l| l.points.iter().copied()).collect(),
                    massif_terrain::kernel::Geo::Footprints(f) => f.items.iter().map(|f| [f.min[0] as f64, 0.0, f.min[1] as f64]).collect(),
                    massif_terrain::kernel::Geo::Instances(i) => i.items.iter().map(|i| i.origin.map(f64::from)).collect(),
                };
                let n = pos.len().max(1) as f64;
                let mut f = vec![pos.len() as f64];
                f.extend((0..3).map(|k| pos.iter().map(|p| p[k]).sum::<f64>() / n));
                out.insert(format!("{}.{}", spec.type_name(), port.name), f);
                continue;
            }
            let grid = e.whole(&c, c.source("n", Some(port.name)).unwrap(), 4, &never).unwrap();
            let d = &grid.data;
            let mean = d.iter().map(|v| *v as f64).sum::<f64>() / d.len() as f64;
            let sd = (d.iter().map(|v| (*v as f64 - mean).powi(2)).sum::<f64>() / d.len() as f64).sqrt();
            let n = grid.rect.w as usize;
            let mut f = vec![mean, sd];
            f.extend((0..16).map(|k| d[((k / 4) * n / 4 + n / 8) * n + (k % 4) * n / 4 + n / 8] as f64));
            out.insert(format!("{}.{}", spec.type_name(), port.name), f);
        }
    }
    out
}

#[test]
fn released_nodes_give_the_same_results() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/golden.txt");
    let now = fingerprints();
    if std::env::var_os("MASSIF_WRITE_GOLDEN").is_some() {
        let text: String = now.iter().map(|(k, f)| format!("{k} {}\n", f.iter().map(|v| format!("{v:.6}")).collect::<Vec<_>>().join(" "))).collect();
        std::fs::write(&path, text).unwrap();
    }
    let pinned: BTreeMap<String, Vec<f64>> = std::fs::read_to_string(&path)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            let mut parts = l.split_whitespace();
            let key = parts.next()?.to_owned();
            Some((key, parts.map(|v| v.parse().unwrap()).collect()))
        })
        .collect();
    let mut changed = Vec::new();
    for (key, f) in &now {
        match pinned.get(key) {
            // A new node version: pinned when the file is written again.
            None => changed.push(format!("{key}: not pinned yet")),
            Some(p) => {
                if p.len() != f.len() || p.iter().zip(f).any(|(a, b)| (a - b).abs() > 2e-3 * b.abs().max(1.0)) {
                    changed.push(format!("{key}: {p:?} → {f:?}"));
                }
            }
        }
    }
    assert!(changed.is_empty(), "released nodes changed their results (make new versions instead):\n{}", changed.join("\n"));
}
