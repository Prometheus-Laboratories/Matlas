//! Whether a terrain made at 32K samples a side holds more detail than at
//! 16K: one area of a 32,768-block terrain with erosion, made at a sample
//! a block and at one every two, timed, compared and pictured.
//! `MASSIF_32K_PROBE=<dir> cargo test --release -p massif-terrain --test viewer_32k_probe -- --nocapture`.

use massif_terrain::compile::compile;
use massif_terrain::engine::{Engine, Settings, never};
use massif_terrain::gpu::Gpu;
use massif_terrain::kernel::Grid;
use massif_terrain::model::Graph;
use massif_terrain::space::{Rect, Space};
use std::time::Instant;

/// The mean square of the discrete Laplacian, per block²: detail.
fn detail(g: &Grid, spacing: f32) -> f64 {
    let (w, h) = (g.rect.w as usize, g.rect.h as usize);
    let (mut s, mut n) = (0.0f64, 0usize);
    for z in 1..h - 1 {
        for x in 1..w - 1 {
            let v = |dx: isize, dz: isize| g.data[(z as isize + dz) as usize * w + (x as isize + dx) as usize];
            let l = (v(1, 0) + v(-1, 0) + v(0, 1) + v(0, -1) - 4.0 * v(0, 0)) / (spacing * spacing);
            s += (l as f64).powi(2);
            n += 1;
        }
    }
    (s / n as f64).sqrt()
}

#[test]
fn a_32k_terrain_holds_more_than_16k() {
    let Some(dir) = std::env::var_os("MASSIF_32K_PROBE") else { return };
    let dir = std::path::PathBuf::from(dir);
    let g = Graph::from_json(r#"{ "nodes": { "m": { "type": "mountain.range", "params": { "height": 220 } }, "e": { "type": "erosion.stream@3", "inputs": { "height": "m.height" } } } }"#).unwrap();
    let (c, _) = compile(&g, Space::new(32768), 8192);
    let e = match Gpu::headless() {
        Some(gpu) => Engine::with_gpu(gpu, Settings { cache_mb: 2048 }),
        None => Engine::new(Settings { cache_mb: 2048 }),
    };
    let src = c.source("e", None).unwrap();
    let side = 768u32;
    let at = |k: &str, d: i32| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
    // By default on the slopes: halfway up from the sea to the highest
    // sample of a coarse picture, where the relief is.
    let coarse = e.region(&c, src, 6, c.space.whole(6), &never).unwrap();
    let top = coarse.data.iter().cloned().fold(f32::MIN, f32::max);
    let mid = (top + c.space.sea_level) / 2.0;
    let k = coarse.data.iter().position(|v| (*v - mid).abs() < (top - mid) * 0.1).unwrap_or(0);
    let n6 = coarse.rect.w as i32;
    let (cx, cz) = ((k as i32 % n6) * 64, (k as i32 / n6) * 64);
    println!("highest {top:.1}, slope at ({cx}, {cz})");
    let (x0, z0) = (at("MASSIF_32K_X", (cx - 384).clamp(0, 32768 - 768)), at("MASSIF_32K_Z", (cz - 384).clamp(0, 32768 - 768)));
    let t = Instant::now();
    let h16 = e.region(&c, src, 1, Rect::new(x0 / 2, z0 / 2, side / 2, side / 2), &never).unwrap();
    let t16 = t.elapsed().as_secs_f64();
    let t = Instant::now();
    let h32 = e.region(&c, src, 0, Rect::new(x0, z0, side, side), &never).unwrap();
    let t32 = t.elapsed().as_secs_f64();
    let t = Instant::now();
    let _ = e.region(&c, src, 0, Rect::new(x0, z0, side, side), &never).unwrap();
    let again = t.elapsed().as_secs_f64();
    // 16K brought up to 32K by its nearest samples, and the difference.
    let n = side as usize;
    let up: Vec<f32> = (0..n * n).map(|i| h16.data[(i / n / 2) * (n / 2) + (i % n) / 2]).collect();
    let diff = (h32.data.iter().zip(&up).map(|(a, b)| ((a - b) as f64).powi(2)).sum::<f64>() / (n * n) as f64).sqrt();
    let same = h32.data.iter().zip(&up).filter(|(a, b)| (*a - *b).abs() < 1e-3).count() as f64 / (n * n) as f64;
    println!("sim lod {} ({} samples); 16K area {t16:.2} s (sims included), 32K area {t32:.2} s, again {again:.3} s", c.sim_lod(), c.space.samples(c.sim_lod()));
    let (lo, hi) = h32.data.iter().fold((f32::MAX, f32::MIN), |(a, b), v| (a.min(*v), b.max(*v)));
    println!("heights {lo:.1} – {hi:.1} at ({x0}, {z0})");
    println!("detail (rms Laplacian, per block²): 16K {:.4}, 32K {:.4}; rms 32K − 16K {diff:.3} blocks; samples equal {:.1}%", detail(&h16, 2.0), detail(&h32, 1.0), same * 100.0);
    let sea = c.space.sea_level;
    let a = massif_terrain::preview::shade(&h32, sea);
    let b16 = massif_terrain::preview::shade(&Grid { lod: 0, rect: h32.rect, planes: 1, data: up }, sea);
    let mut out = vec![[24u8; 3]; n * 2 * n];
    for z in 0..n {
        for x in 0..n {
            out[z * 2 * n + x] = b16[z * n + x];
            out[z * 2 * n + n + x] = a[z * n + x];
        }
    }
    std::fs::create_dir_all(&dir).unwrap();
    let file = std::fs::File::create(dir.join("16k-vs-32k.png")).unwrap();
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), 2 * side, side);
    enc.set_color(png::ColorType::Rgb);
    enc.set_depth(png::BitDepth::Eight);
    enc.write_header().unwrap().write_image_data(out.as_flattened()).unwrap();
}
