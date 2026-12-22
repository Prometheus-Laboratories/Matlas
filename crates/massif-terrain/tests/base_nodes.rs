//! Renders of the base shape nodes alone, lit from above, to compare them
//! with the pictures they aim at (ignored by default:
//! `MASSIF_BASE_RENDERS=<dir> cargo test --release -p massif-terrain --test
//! base_nodes -- --ignored --nocapture`). MASSIF_BASE_ONLY picks cases,
//! MASSIF_BASE_SIZE the terrain's size (1024), MASSIF_BASE_PX the
//! pictures' (1024), MASSIF_BASE_CASES adds `name=node json` cases.

use massif_terrain::compile::compile;
use massif_terrain::engine::{Engine, Settings, never};
use massif_terrain::model::Graph;
use massif_terrain::space::Space;
use std::time::Instant;

fn write(path: &std::path::Path, rgb: &[[u8; 3]], w: u32, h: u32) {
    let file = std::fs::File::create(path).expect("the picture can be written");
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w, h);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(rgb.as_flattened()).unwrap();
}

const CASES: &[(&str, &str)] = &[
    ("volcano-1", r#"{ "type": "mountain.volcano" }"#),
    ("volcano-2", r#"{ "type": "mountain.volcano@2" }"#),
    ("volcano-2-caldera", r#"{ "type": "mountain.volcano@2", "params": { "kind": "collapsed", "size": 0.35, "volcanoes": [{ "x": 0.5, "z": 0.5, "height": 360, "radius": 3000 }], "crater": 0.36, "crater_depth": 220, "gullies": 0.8, "gully_count": 40, "erosion": 0.5, "lake": 24 } }"#),
    ("volcano-2-shield", r#"{ "type": "mountain.volcano@2", "params": { "kind": "shield" } }"#),
    ("alpine-range-3", r#"{ "type": "massif:alpine-range@3" }"#),
    ("alpine-range-4", r#"{ "type": "massif:alpine-range@4" }"#),
    ("canyon-lands", r#"{ "type": "massif:canyon-lands" }"#),
    ("canyon-lands-2", r#"{ "type": "massif:canyon-lands@2" }"#),
    ("rounded", r#"{ "type": "mountain.rounded" }"#),
    ("full-range-eroded", r#"{ "type": "mountain.full_range", "params": { "style": "eroded", "bulk": "low" } }"#),
];

#[test]
#[ignore]
fn renders() {
    let Ok(dir) = std::env::var("MASSIF_BASE_RENDERS") else { return };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    let only = std::env::var("MASSIF_BASE_ONLY").unwrap_or_default();
    let size: u32 = std::env::var("MASSIF_BASE_SIZE").ok().and_then(|s| s.parse().ok()).unwrap_or(1024);
    let px: u32 = std::env::var("MASSIF_BASE_PX").ok().and_then(|s| s.parse().ok()).unwrap_or(1024);
    let seeds: Vec<u32> = std::env::var("MASSIF_BASE_SEEDS").map(|s| s.split(',').map(|v| v.parse().unwrap()).collect()).unwrap_or(vec![1]);
    let extra: Vec<(String, String)> = std::env::var("MASSIF_BASE_CASES").map(|s| s.split(';').filter_map(|c| c.split_once('=')).map(|(a, b)| (a.to_owned(), b.to_owned())).collect()).unwrap_or_default();
    let cases = CASES.iter().map(|(a, b)| (a.to_string(), b.to_string())).chain(extra);
    let e = Engine::new(Settings { cache_mb: 1024 });
    for (name, node) in cases {
        if !only.is_empty() && !only.split(',').any(|o| o == name) {
            continue;
        }
        for &seed in &seeds {
            let text = format!(r#"{{ "terrain": {{ "size": {size}, "seed": {seed} }}, "nodes": {{ "shape": {node}, "out": {{ "type": "output.map", "inputs": {{ "height": "shape" }} }} }} }}"#);
            let g = Graph::from_json(&text).unwrap_or_else(|e| panic!("{e}: {text}"));
            let (c, diags) = compile(&g, Space::new(size), 1024);
            assert!(diags.iter().all(|d| d.severity != massif_terrain::compile::Severity::Error), "{name}: {diags:?}");
            let lod = c.space.lod_for(px);
            let whole = c.space.whole(lod);
            let started = Instant::now();
            let h = e.region(&c, c.source("out", None).unwrap(), lod, whole, &never).unwrap();
            let ms = started.elapsed().as_secs_f64() * 1000.0;
            let rgb = massif_terrain::preview::shade(&h, 0.0);
            write(&dir.join(format!("{name}-s{seed}.png")), &rgb, h.rect.w, h.rect.h);
            let (ow, oh) = (1280, 720);
            let o = oblique(&h.data, h.rect.w as usize, &rgb, size as f32 / h.rect.w as f32, ow, oh);
            write(&dir.join(format!("{name}-s{seed}-3d.png")), &o, ow as u32, oh as u32);
            let (lo, hi) = h.range();
            println!("{name} s{seed}: {}² in {ms:.0} ms, {lo:.0}–{hi:.0}", h.rect.w);
        }
    }
}

/// The relief seen from above one side, as a landscape: each column of the
/// picture marched from near to far, a sample drawn where it rises over
/// what is drawn below it (heights times MASSIF_BASE_EXAGGERATION, 1.5).
fn oblique(h: &[f32], n: usize, rgb: &[[u8; 3]], spacing: f32, w: usize, ht: usize) -> Vec<[u8; 3]> {
    let ex: f32 = std::env::var("MASSIF_BASE_EXAGGERATION").ok().and_then(|s| s.parse().ok()).unwrap_or(1.5);
    let mut out = vec![[12u8, 12, 16]; w * ht];
    let side = n as f32;
    // The camera south of the terrain, above it, looking north and down.
    let (cx, cz, cy) = (side * 0.5, side * 1.38, side * 0.62);
    let (pitch, focal) = (0.5f32, w as f32 * 0.85);
    let (sp, cp) = pitch.sin_cos();
    let base = h.iter().copied().fold(f32::MAX, f32::min);
    for col in 0..w {
        let mut top = ht as f32;
        let dx = (col as f32 - w as f32 * 0.5) / focal;
        let mut d = 1.0f32;
        while d < side * 2.6 {
            // Along the ray's ground track: forward d, sideways d·dx.
            let (x, z) = (cx + d * dx, cz - d);
            if x >= 0.0 && z >= 0.0 && x < side - 1.0 && z < side - 1.0 {
                let k = z as usize * n + x as usize;
                let y = (h[k] - base) * ex / spacing;
                // Camera space: depth and height after the pitch.
                let (ry, rz) = (y - cy, d);
                let depth = rz * cp - ry * sp;
                let up = rz * sp + ry * cp;
                let sy = ht as f32 * 0.5 - up / depth * focal;
                if sy < top {
                    let fog = (d / (side * 2.4)).min(1.0) * 0.35;
                    let c = rgb[k].map(|v| (v as f32 * (1.0 - fog) + 150.0 * fog) as u8);
                    for row in sy.max(0.0) as usize..top as usize {
                        out[row * w + col] = c;
                    }
                    top = sy.max(0.0);
                }
            }
            d += (d * 0.002).max(0.5);
        }
    }
    out
}

/// What each Shapes node and Massif composite makes fresh, at its
/// defaults, on a terrain of MASSIF_BASE_SIZE (4,096): its heights and how
/// much of the terrain its relief covers (ignored by default).
#[test]
#[ignore]
fn footprints() {
    let size: u32 = std::env::var("MASSIF_BASE_SIZE").ok().and_then(|s| s.parse().ok()).unwrap_or(4096);
    let e = Engine::new(Settings { cache_mb: 1024 });
    let mut kinds: Vec<String> = massif_terrain::registry::all().iter().filter(|s| s.family == massif_terrain::registry::Family::Shape && massif_terrain::registry::latest(s.id).map(|l| l.version) == Some(s.version)).map(|s| s.type_name()).collect();
    kinds.extend(["massif:mountain", "massif:alpine-range", "massif:canyon-lands", "massif:eroded-massif"].map(|k| format!("{k}@{}", massif_terrain::components::latest(k).unwrap().0)));
    for kind in kinds {
        let text = format!(r#"{{ "terrain": {{ "size": {size}, "seed": 1 }}, "nodes": {{ "shape": {{ "type": "{kind}" }}, "out": {{ "type": "output.map", "inputs": {{ "height": "shape" }} }} }} }}"#);
        let Ok(g) = Graph::from_json(&text) else { println!("{kind}: does not read"); continue };
        let (c, diags) = compile(&g, Space::new(size), 1024);
        if diags.iter().any(|d| d.severity == massif_terrain::compile::Severity::Error) {
            println!("{kind}: {:?}", diags.iter().map(|d| &d.message).collect::<Vec<_>>());
            continue;
        }
        let lod = c.space.lod_for(512);
        let Ok(h) = e.region(&c, c.source("out", None).unwrap(), lod, c.space.whole(lod), &never) else { println!("{kind}: fails"); continue };
        let (lo, hi) = h.range();
        let n = h.rect.w as usize;
        let cut = lo + 0.15 * (hi - lo);
        let (mut count, mut x0, mut x1, mut z0, mut z1) = (0usize, n, 0, n, 0);
        for z in 0..n {
            for x in 0..n {
                if h.data[z * n + x] > cut {
                    count += 1;
                    (x0, x1, z0, z1) = (x0.min(x), x1.max(x), z0.min(z), z1.max(z));
                }
            }
        }
        let extent = if count == 0 { 0.0 } else { (x1 - x0 + 1).max(z1 - z0 + 1) as f32 / n as f32 };
        println!("{kind:32} {lo:6.0}–{hi:4.0}  covers {:4.0} %  spans {:4.0} %", 100.0 * count as f32 / (n * n) as f32, 100.0 * extent);
    }
}
