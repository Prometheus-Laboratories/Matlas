//! The Region node over a real caldera (MASSIF_REGION_GRAPH, a
//! `.terrain.json` whose node "caldera" has a height): its outline, drawn
//! over the relief's shading into MASSIF_SNAPSHOT_DIR.

use massif_terrain::compile::compile;
use massif_terrain::engine::{Engine, never};
use massif_terrain::model::Graph;
use massif_terrain::space::Space;

#[test]
fn a_regions_outline_on_a_caldera() {
    let Some(file) = std::env::var_os("MASSIF_REGION_GRAPH") else { return };
    let dir = std::path::PathBuf::from(std::env::var_os("MASSIF_SNAPSHOT_DIR").expect("MASSIF_SNAPSHOT_DIR"));
    std::fs::create_dir_all(&dir).unwrap();
    let size = 1024u32;
    let mut v: serde_json::Value = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
    v["terrain"]["size"] = size.into();
    v["nodes"]["region"] = serde_json::json!({ "type": "mask.region", "params": { "keep": "inside", "fade": 8, "rim_width": 48, "floor": 0.25 }, "inputs": { "height": "caldera.height" } });
    let g: Graph = serde_json::from_value(v).unwrap();
    let (c, _) = compile(&g, Space::new(size), size);
    let e = Engine::new(Default::default());
    let h = e.whole(&c, c.source("out", None).unwrap(), 0, &never).unwrap();
    let t0 = std::time::Instant::now();
    let r = e.whole(&c, c.source("region", None).unwrap(), 0, &never).unwrap();
    eprintln!("region in {:.2} s", t0.elapsed().as_secs_f64());
    let n = h.rect.w as usize;
    let raw: Vec<u8> = h.data.iter().flat_map(|v| v.to_le_bytes()).collect();
    std::fs::write(dir.join("caldera-height.f32"), raw).unwrap();
    let tag = std::env::var("MASSIF_REGION_TAG").unwrap_or_else(|_| "region".into());
    let mut rgb = vec![0u8; n * n * 3];
    for z in 0..n {
        for x in 0..n {
            let k = z * n + x;
            let dx = h.data[z * n + (x + 1).min(n - 1)] - h.data[z * n + x.saturating_sub(1)];
            let dz = h.data[(z + 1).min(n - 1) * n + x] - h.data[z.saturating_sub(1) * n + x];
            let shade = (0.55 + (-dx * 0.7 - dz * 0.7) * 0.04).clamp(0.05, 1.0);
            let m = r.data[k];
            let edge = (m - 0.5).abs() < 0.12;
            let base = shade * 230.0;
            let px = if edge { [255.0, 30.0, 30.0] } else { [base * (1.0 - 0.35 * m) + 255.0 * 0.35 * m, base * (1.0 - 0.35 * m) + 150.0 * 0.35 * m, base * (1.0 - 0.35 * m)] };
            for c in 0..3 {
                rgb[k * 3 + c] = px[c].clamp(0.0, 255.0) as u8;
            }
        }
    }
    image::save_buffer(dir.join(format!("caldera-{tag}.png")), &rgb, n as u32, n as u32, image::ColorType::Rgb8).unwrap();
}
