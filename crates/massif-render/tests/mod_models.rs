//! A mod's block models path-traced up close: Conquest Reforged's needles
//! and leaf plates, OBJ models that reach past their block, around logs in
//! each of their facings (MASSIF_SNAPSHOT_DIR=<dir>: the image; Conquest
//! Reforged's instance found here, or at MASSIF_CONQUEST_INSTANCE; nothing
//! runs without both).

use massif_render::chunk::{Chunk, Section, VOLUME};
use massif_render::scene::Patch;
use massif_render::{Camera, Extent, Light, Materials, Renderer};
use std::path::PathBuf;
use std::sync::Arc;

fn device() -> Option<(wgpu::Device, wgpu::Queue)> {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions { power_preference: wgpu::PowerPreference::HighPerformance, ..Default::default() })).ok()?;
    pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor { required_limits: adapter.limits(), ..Default::default() })).ok()
}

#[test]
fn conquest_needles_and_plates() {
    let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(PathBuf::from) else { return };
    let instance = match std::env::var_os("MASSIF_CONQUEST_INSTANCE") {
        Some(dir) => massif_assets::instance::Instance::read(std::path::Path::new(&dir)),
        None => massif_assets::instance::find_with_mod("conquest"),
    };
    let Some(instance) = instance else {
        eprintln!("no Conquest Reforged instance here: skipping");
        return;
    };
    let Some(jar) = massif_assets::find_jars().into_iter().find(|j| Some(&j.version) == instance.minecraft.as_ref()) else { return };
    let Some((device, queue)) = device() else { return };
    let cat = massif_assets::load_with_mods(&jar.path, &jar.version, &instance.files()).unwrap();
    let materials = Materials::new(Some(Arc::new(cat)), device.limits().max_texture_array_layers as usize);
    let id = |state: &str| {
        let (name, props) = match state.split_once('[') {
            Some((n, rest)) => (n, rest.trim_end_matches(']').split(',').filter_map(|kv| kv.split_once('=')).collect()),
            None => (state, Vec::new()),
        };
        materials.id(name, &props)
    };
    let floor = id("minecraft:grass_block[snowy=false]");
    let mut blocks: Vec<(i32, i32, i32, u16)> = Vec::new();
    // Logs with plates on each side, facing away from them: spruce leaf
    // branches (two toggles) and pine needle edges, and tips on top.
    let sides = [("north", 0, -1), ("east", 1, 0), ("south", 0, 1), ("west", -1, 0)];
    for (k, (block, log, top)) in [("conquest:spruce_leaf_branch", "minecraft:spruce_log[axis=y]", "conquest:spruce_leaf_top"), ("conquest:pine_needles_edge", "conquest:orange_pine_log[axis=y]", "conquest:pine_needles_top[layers=8,toggle=1]")].into_iter().enumerate() {
        let (x, z) = (6 + k as i32 * 8, 8);
        for y in 1..6 {
            blocks.push((x, y, z, id(log)));
        }
        blocks.push((x, 6, z, id(top)));
        for (y, toggle) in [(2, 1), (4, 2)] {
            for (facing, dx, dz) in sides {
                blocks.push((x + dx, y, z + dz, id(&format!("{block}[facing={facing},toggle={toggle}]"))));
            }
        }
    }
    let mut patch = Patch::new(0, 0, 2, 2, 1);
    for cz in 0..2 {
        for cx in 0..2 {
            let mut section = Box::new([0u16; VOLUME]);
            for x in 0..16 {
                for z in 0..16 {
                    section[z * 16 + x] = floor;
                }
            }
            for &(x, y, z, m) in &blocks {
                let (lx, lz) = (x - cx * 16, z - cz * 16);
                if (0..16).contains(&lx) && (0..16).contains(&lz) {
                    section[((y as usize) * 16 + lz as usize) * 16 + lx as usize] = m;
                }
            }
            patch.put(Chunk { x: cx, z: cz, sections: vec![Section::Mixed(section)] });
        }
    }
    patch.spread_models(&materials);
    let built = patch.build(&materials.classes(), &materials.lights());
    let mut r = Renderer::new(&device, &queue, Extent { x0: 0, z0: 0, width: 2, depth: 2, min_y: 0, sections: 1 });
    r.sea_level = -10.0;
    r.sync_materials(&materials);
    assert!(r.put(built));
    r.flush();
    let mut light = Light { haze: 1.5, exposure: 1.35, ..Light::default() };
    light.set_time(14.0, 172.0, 45.0, 0.0);
    r.resize(1200, 700);
    for (name, camera) in [("conquest-models", Camera::orbit([10.0, 4.0, 8.5], -0.6, -0.25, 13.0, 50f32.to_radians())), ("conquest-models-above", Camera::orbit([10.0, 3.0, 8.5], 0.0, -1.1, 14.0, 50f32.to_radians()))] {
        r.restart();
        while r.samples < 128 {
            let cmd = r.render(&camera, &light, false).unwrap();
            queue.submit([cmd]);
        }
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let (w, h, rgba) = r.read_image().unwrap();
        image::save_buffer(dir.join(format!("{name}.png")), &rgba, w, h, image::ColorType::Rgba8).unwrap();
    }
}
