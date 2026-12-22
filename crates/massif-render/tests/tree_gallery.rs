//! Grown trees path-traced with the game's textures, to judge them beside
//! the hand-made trees they are meant to match (MASSIF_TREE_GALLERY=<dir>:
//! the images; nothing runs without it).
//!
//! Each tree stands alone on a pale floor before two pale walls, seen from
//! three quarters and a little above, then all of them stand in a row on
//! grass, seen from the ground. With MASSIF_TREE_SET=conquest the trees are
//! grown with the Conquest Trees block set and drawn with Conquest
//! Reforged's textures (its instance found here, or at
//! MASSIF_CONQUEST_INSTANCE). MASSIF_TREES picks the
//! trees: `key|wood|leaves` entries joined by `;`, the key as scripts
//! write species (`oak@grand`, `pine@grand+dead`), wood and leaves left
//! out to keep the species' own. MASSIF_TREE_SAMPLES sets the samples a
//! pixel (256).

use massif_core::species::{self, Recipe};
use massif_core::treegen::{TreeParams, grow};
use massif_render::chunk::{Chunk, Section, VOLUME};
use massif_render::scene::Patch;
use massif_render::{Camera, Extent, Light, Materials, Renderer};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

fn device() -> Option<(wgpu::Device, wgpu::Queue)> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::HighPerformance, ..Default::default() })).ok()?;
    pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor { required_limits: adapter.limits(), ..Default::default() })).ok()
}

/// A block state's name and properties.
fn split(state: &str) -> (&str, Vec<(&str, &str)>) {
    match state.split_once('[') {
        Some((name, rest)) => (name, rest.trim_end_matches(']').split(',').filter_map(|kv| kv.split_once('=')).collect()),
        None => (state, Vec::new()),
    }
}

/// The blocks of a scene, by position, as materials.
#[derive(Default)]
struct Blocks(Vec<(i32, i32, i32, u16)>);

impl Blocks {
    fn put(&mut self, x: i32, y: i32, z: i32, m: u16) {
        self.0.push((x, y, z, m));
    }

    /// A grown tree with its anchor at `(x, y, z)`.
    fn tree(&mut self, mat: &Materials, def: &massif_core::objects::ObjectDef, x: i32, y: i32, z: i32) {
        let ids: Vec<u16> = def.palette.iter().map(|s| if massif_core::objects::is_nothing(s) { 0 } else { let (n, p) = split(s); mat.id(n, &p) }).collect();
        let [w, h, l] = def.size.map(|v| v as usize);
        let [ax, ay, az] = def.anchor.map(|v| v as i32);
        for by in 0..h {
            for bz in 0..l {
                for bx in 0..w {
                    let k = def.at(bx, by, bz);
                    if k != 0 && ids[k as usize] != 0 {
                        self.put(x + bx as i32 - ax, y + by as i32 - ay, z + bz as i32 - az, ids[k as usize]);
                    }
                }
            }
        }
    }

    /// Path-trace the blocks over a floor of `floor` (with `under` below
    /// it) up to scene y 15, from each camera.
    #[allow(clippy::too_many_arguments)]
    fn render(&self, device: &wgpu::Device, queue: &wgpu::Queue, mat: &Materials, floor: u16, under: u16, shots: &[(String, Camera)], light: &Light, size: (u32, u32), samples: u32, dir: &std::path::Path) {
        let (mut x1, mut z1, mut y1) = (0, 0, 16);
        for &(x, y, z, _) in &self.0 {
            assert!(x >= 0 && z >= 0 && y >= 0, "inside the scene: {x} {y} {z}");
            (x1, y1, z1) = (x1.max(x), y1.max(y), z1.max(z));
        }
        let (cw, cd, sections) = (x1 as usize / 16 + 1, z1 as usize / 16 + 1, y1 as usize / 16 + 1);
        let mut patch = Patch::new(0, 0, cw, cd, sections);
        for cz in 0..cd as i32 {
            for cx in 0..cw as i32 {
                let mut secs: Vec<Box<[u16; VOLUME]>> = (0..sections).map(|_| Box::new([massif_render::materials::AIR; VOLUME])).collect();
                for (k, m) in secs[0].iter_mut().enumerate() {
                    *m = if k >= VOLUME - 256 { floor } else { under };
                }
                for &(x, y, z, m) in &self.0 {
                    let (lx, lz) = (x - cx * 16, z - cz * 16);
                    if (0..16).contains(&lx) && (0..16).contains(&lz) {
                        secs[y as usize / 16][((y as usize % 16) * 16 + lz as usize) * 16 + lx as usize] = m;
                    }
                }
                patch.put(Chunk { x: cx, z: cz, sections: secs.into_iter().map(Section::Mixed).collect() });
            }
        }
        patch.spread_models(mat);
        let built = patch.build(&mat.classes(), &mat.lights());
        let extent = Extent { x0: 0, z0: 0, width: cw as u32, depth: cd as u32, min_y: 0, sections: sections as u32 };
        let mut r = Renderer::new(device, queue, extent);
        r.sea_level = 0.0;
        r.sync_materials(mat);
        assert!(r.put(built));
        r.flush();
        r.resize(size.0, size.1);
        for (name, camera) in shots {
            r.restart();
            let t = Instant::now();
            while r.samples < samples {
                let cmd = r.render(camera, light, false).unwrap();
                queue.submit([cmd]);
            }
            device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
            let (iw, ih, rgba) = r.read_image().unwrap();
            image::save_buffer(dir.join(format!("{name}.png")), &rgba, iw, ih, image::ColorType::Rgba8).unwrap();
            eprintln!("{name}: {samples} samples at {iw}×{ih} in {:.1} s", t.elapsed().as_secs_f64());
        }
    }
}

/// The trees asked for: their name and settings.
fn trees(set: Option<&massif_core::blockset::BlockSet>) -> Vec<(String, TreeParams)> {
    let conquest = "oak@grand+growth|oak|conquest:beech_tree_leaves;birch@grand+growth|birch|conquest:aspen_leaves;beech@grand+growth|beech|conquest:beech_tree_leaves;pine@grand+growth|orange_pine|conquest:pine_needles;spruce@grand+growth|norway_spruce|conquest:dark_spruce_needles;fir@grand+growth|dark_spruce|conquest:light_spruce_needles;poplar@grand+growth|aspen|conquest:aspen_leaves;willow@grand+growth|willow|conquest:weeping_willow_leaves";
    let vanilla = "oak@grand+growth+detailed;birch@grand+growth+detailed;beech@grand+growth+detailed;pine@grand+growth+detailed;spruce@grand+growth+detailed;fir@grand+growth+detailed;poplar@grand+growth+detailed;willow@grand+growth+detailed";
    let list = std::env::var("MASSIF_TREES").unwrap_or_else(|_| if set.is_some() { conquest } else { vanilla }.to_owned());
    list.split(';')
        .filter(|e| !e.trim().is_empty())
        .map(|entry| {
            let mut parts = entry.split('|').map(str::trim);
            let key = parts.next().unwrap();
            let s = species::find(&[], key).unwrap_or_else(|| panic!("no species {key}"));
            let Recipe::Grown(mut p) = s.recipe else { panic!("{key} is not grown") };
            if let Some(w) = parts.next().filter(|w| !w.is_empty()) {
                p.wood = w.to_owned();
            }
            if let Some(l) = parts.next().filter(|l| !l.is_empty()) {
                p.leaves = l.to_owned();
            }
            if let Some(set) = set {
                p.block_set = Some(Box::new(set.clone()));
                p.survival = false;
            }
            (key.replace(['@', '+'], "-"), p)
        })
        .collect()
}

#[test]
fn grown_trees_beside_the_references() {
    let Some(dir) = std::env::var_os("MASSIF_TREE_GALLERY").map(PathBuf::from) else { return };
    let Some((device, queue)) = device() else {
        eprintln!("no GPU adapter: skipping");
        return;
    };
    let conquest = std::env::var("MASSIF_TREE_SET").is_ok_and(|v| v == "conquest");
    let (cat, set) = if conquest {
        let instance = match std::env::var_os("MASSIF_CONQUEST_INSTANCE") {
            Some(dir) => massif_assets::instance::Instance::read(std::path::Path::new(&dir)),
            None => massif_assets::instance::find_with_mod("conquest"),
        }
        .expect("a Conquest Reforged instance (MASSIF_CONQUEST_INSTANCE)");
        let jar = massif_assets::find_jars().into_iter().find(|j| Some(&j.version) == instance.minecraft.as_ref()).expect("its game's jar");
        let cat = massif_assets::load_with_mods(&jar.path, &jar.version, &instance.files()).unwrap();
        let json = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../massif-app/assets/workshop/conquest_trees.json")).unwrap();
        (cat, Some(serde_json::from_str::<massif_core::blockset::BlockSet>(&json).unwrap()))
    } else {
        let Some(Ok(cat)) = massif_assets::load_newest() else {
            eprintln!("Minecraft is not installed here: skipping");
            return;
        };
        (cat, None)
    };
    let look = if conquest { "conquest" } else { "vanilla" };
    std::fs::create_dir_all(&dir).unwrap();
    let mat = Materials::new(Some(Arc::new(cat)), device.limits().max_texture_array_layers as usize);
    let id = |state: &str| {
        let (n, p) = split(state);
        mat.id(n, &p)
    };
    let samples = std::env::var("MASSIF_TREE_SAMPLES").ok().and_then(|v| v.parse().ok()).unwrap_or(256);
    // (As bright as the hand-made references are shown: their pale walls.)
    let mut light = Light { haze: 1.5, exposure: 2.7, ..Light::default() };
    light.set_time(14.0, 172.0, 45.0, 0.0);
    let trees = trees(set.as_ref());
    let grown: Vec<_> = trees.iter().map(|(name, p)| (name.clone(), grow(p, name))).collect();
    // Alone, before a corner of pale walls, as the hand-made reference is
    // shown: the walls behind, the camera at three quarters from the
    // open side, a little above the middle of the tree.
    let sand = id("minecraft:smooth_sandstone");
    for (name, def) in &grown {
        let [w, h, l] = def.size.map(|v| v as i32);
        let room = w.max(l) + 16;
        let (cx, cz) = (room / 2 + 4, room / 2 + 4);
        let mut b = Blocks::default();
        b.tree(&mat, def, cx, 16, cz);
        for k in 0..room + 8 {
            for y in 16..16 + h + 6 {
                b.put(k, y, 0, sand);
                b.put(0, y, k, sand);
            }
        }
        let target = [cx as f64 + 0.5, 16.0 + h as f64 * 0.5, cz as f64 + 0.5];
        let distance = h.max(w) as f64 * 1.45 + 6.0;
        let camera = Camera::orbit(target, -0.785, -0.22, distance, 50f32.to_radians());
        b.render(&device, &queue, &mat, sand, sand, &[(format!("{look}-{name}"), camera)], &light, (900, 900), samples, &dir);
    }
    // All in a row on grass, seen from the ground a little way off, as an
    // avenue is: looking along it and a little up.
    let grass = id("minecraft:grass_block[snowy=false]");
    let dirt = id("minecraft:dirt");
    let mut b = Blocks::default();
    let (mut x, mut tallest) = (8, 0);
    for (_, def) in &grown {
        let w = def.size[0] as i32;
        b.tree(&mat, def, x + w / 2, 16, 70);
        x += w / 2 + 3;
        tallest = tallest.max(def.size[1] as i32);
    }
    // (Ground far enough round for the camera to stand on.)
    b.put(x + 24, 15, 110, grass);
    let eye = [x as f64 * 0.25, 18.0, 18.0];
    let to = [x as f64 * 0.55, 16.0 + tallest as f64 * 0.55, 70.0];
    let (dx, dy, dz) = (to[0] - eye[0], to[1] - eye[1], to[2] - eye[2]);
    let flat = dx.hypot(dz);
    let along = Camera { eye, yaw: (dx / flat).atan2(-dz / flat) as f32, pitch: (dy / flat).atan() as f32, fov_y: 60f32.to_radians() };
    b.render(&device, &queue, &mat, grass, dirt, &[(format!("{look}-row"), along)], &light, (1400, 800), samples, &dir);
}

/// Every species and form, four seeds each in a row on grass, in the
/// game's blocks and in Conquest Trees (its instance found as above), and
/// a patch of mixed forest (MASSIF_TREE_SPECIES=<dir>: the images; nothing
/// runs without it).
#[test]
fn every_species_in_both_sets() {
    let Some(dir) = std::env::var_os("MASSIF_TREE_SPECIES").map(PathBuf::from) else { return };
    let Some((device, queue)) = device() else {
        eprintln!("no GPU adapter: skipping");
        return;
    };
    std::fs::create_dir_all(&dir).unwrap();
    let samples = std::env::var("MASSIF_TREE_SAMPLES").ok().and_then(|v| v.parse().ok()).unwrap_or(128);
    // (As bright as the hand-made references are shown: their pale walls.)
    let mut light = Light { haze: 1.5, exposure: 2.7, ..Light::default() };
    light.set_time(14.0, 172.0, 45.0, 0.0);
    // (Key, Conquest wood, Conquest leaves.)
    let species = [
        ("oak", "oak", "conquest:beech_tree_leaves"),
        ("beech", "beech", "conquest:beech_tree_leaves"),
        ("birch", "birch", "conquest:aspen_leaves"),
        ("poplar", "aspen", "conquest:aspen_leaves"),
        ("willow", "willow", "conquest:weeping_willow_leaves"),
        ("pine", "orange_pine", "conquest:pine_needles"),
        ("spruce", "norway_spruce", "conquest:dark_spruce_needles"),
        ("fir", "dark_spruce", "conquest:light_spruce_needles"),
        ("palm", "palm", "conquest:date_palm_leaves"),
        ("oak+dead", "oak", "conquest:beech_tree_leaves"),
        ("pine+dead", "orange_pine", "conquest:pine_needles"),
        ("oak+fallen", "oak", "conquest:beech_tree_leaves"),
        ("beech+stump", "beech", "conquest:beech_tree_leaves"),
    ];
    for conquest in [false, true] {
        let (cat, set) = if conquest {
            let Some(instance) = (match std::env::var_os("MASSIF_CONQUEST_INSTANCE") {
                Some(dir) => massif_assets::instance::Instance::read(std::path::Path::new(&dir)),
                None => massif_assets::instance::find_with_mod("conquest"),
            }) else {
                eprintln!("no Conquest Reforged instance: skipping its set");
                continue;
            };
            let jar = massif_assets::find_jars().into_iter().find(|j| Some(&j.version) == instance.minecraft.as_ref()).expect("its game's jar");
            let cat = massif_assets::load_with_mods(&jar.path, &jar.version, &instance.files()).unwrap();
            let json = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../massif-app/assets/workshop/conquest_trees.json")).unwrap();
            (cat, Some(serde_json::from_str::<massif_core::blockset::BlockSet>(&json).unwrap()))
        } else {
            let Some(Ok(cat)) = massif_assets::load_newest() else {
                eprintln!("Minecraft is not installed here: skipping the game's set");
                continue;
            };
            (cat, None)
        };
        let look = if conquest { "conquest" } else { "vanilla" };
        let mat = Materials::new(Some(Arc::new(cat)), device.limits().max_texture_array_layers as usize);
        let id = |state: &str| {
            let (n, p) = split(state);
            mat.id(n, &p)
        };
        let (grass, dirt) = (id("minecraft:grass_block[snowy=false]"), id("minecraft:dirt"));
        let params = |key: &str, wood: &str, leaves: &str, seed: u64| {
            let (base, forms) = key.split_once('+').map_or((key, String::new()), |(b, f)| (b, format!("+{f}")));
            let full = format!("{base}@grand+growth{forms}{}", if conquest { "" } else { "+detailed" });
            let s = species::find(&[], &full).unwrap_or_else(|| panic!("no species {full}"));
            let Recipe::Grown(mut p) = s.recipe else { panic!("{full} is not grown") };
            p.seed = seed;
            if let Some(set) = &set {
                (p.wood, p.leaves) = (wood.to_owned(), leaves.to_owned());
                p.block_set = Some(Box::new(set.clone()));
                p.survival = false;
            }
            p
        };
        // Each species: four seeds in a row, seen from three quarters and
        // a little above, the sun over the camera's shoulder.
        for (k, (key, wood, leaves)) in species.iter().enumerate() {
            let defs: Vec<_> = (1..=4).map(|seed| grow(&params(key, wood, leaves, seed), key)).collect();
            let gap = defs.iter().map(|d| d.size[0].max(d.size[2]) as i32).max().unwrap_or(8) + 3;
            let tallest = defs.iter().map(|d| d.size[1] as i32).max().unwrap_or(8);
            let mut b = Blocks::default();
            let length = gap * 4;
            let distance = (length as f64 * 0.68).max(tallest as f64 * 1.2) + 6.0;
            // (The camera stands on the grass, south of the row.)
            let z = distance as i32 + 16;
            for (i, def) in defs.iter().enumerate() {
                b.tree(&mat, def, 24 + gap / 2 + i as i32 * gap, 16, z);
            }
            b.put(length + 48, 15, z + gap + 40, grass);
            let target = [24.0 + length as f64 * 0.5, 16.0 + tallest as f64 * 0.48, z as f64 + 0.5];
            let camera = Camera::orbit(target, std::f32::consts::PI - 0.3, -0.12, distance, 42f32.to_radians());
            let name = format!("{look}-{:02}-{}", k + 1, key.replace('+', "-"));
            b.render(&device, &queue, &mat, grass, dirt, &[(name, camera)], &light, (1600, 760), samples, &dir);
        }
        // A patch of mixed forest, seen from above its edge.
        let mix = ["oak", "beech", "birch", "pine", "spruce", "fir", "poplar", "oak", "beech", "spruce"];
        let mut b = Blocks::default();
        let mut rng = 0x9E37_79B9_7F4A_7C15u64;
        let mut next = || {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            rng
        };
        let (cols, rows, step, z0) = (7, 5, 13, 110);
        for row in 0..rows {
            for col in 0..cols {
                let pick = mix[(next() % mix.len() as u64) as usize];
                let (key, wood, leaves) = *species.iter().find(|s| s.0 == pick).unwrap();
                let def = grow(&params(key, wood, leaves, next() % 1000), key);
                let (jx, jz) = ((next() % 7) as i32 - 3, (next() % 7) as i32 - 3);
                b.tree(&mat, &def, 40 + col * step + jx, 16, z0 + row * step + jz);
            }
        }
        b.put(40 + cols * step + 40, 15, z0 + rows * step + 40, grass);
        let target = [40.0 + (cols * step) as f64 * 0.5, 22.0, z0 as f64 + (rows * step) as f64 * 0.5];
        let camera = Camera::orbit(target, std::f32::consts::PI - 0.5, -0.42, (cols * step) as f64 * 1.05, 45f32.to_radians());
        b.render(&device, &queue, &mat, grass, dirt, &[(format!("{look}-{:02}-forest", species.len() + 1), camera)], &light, (1600, 900), samples, &dir);
    }
}
