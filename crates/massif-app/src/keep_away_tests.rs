//! "Keep away from…" as a user sees it: a fence across the map, a tree
//! brush hovered over it with Keep away on, the columns it leaves alone
//! hatched under the brush; its settings in the brush options and in
//! Populate. With MASSIF_SNAPSHOT_DIR, drawn at 1× and 2×.

use super::tests::harness_with;
use super::*;
use egui::{Rect, vec2};
use massif_core::keep_away::{KeepAway, Near};
use massif_core::structures::{Section, Structure};

/// A structure of oak fences, one on top of each column of `posts`.
fn fence(posts: &[(i32, i32, i32)]) -> Structure {
    let palette = vec!["minecraft:air".to_owned(), "minecraft:oak_fence[east=true,west=true]".to_owned()];
    let mut sorted = posts.to_vec();
    sorted.sort_by_key(|&(x, y, z)| (x.div_euclid(16), z.div_euclid(16), y.div_euclid(16), Section::index(x, y, z)));
    let mut sections: Vec<Section> = Vec::new();
    for (x, y, z) in sorted {
        let pos = [x.div_euclid(16), y.div_euclid(16), z.div_euclid(16)];
        if sections.last().is_none_or(|s| s.pos != pos) {
            sections.push(Section { pos, blocks: Vec::new() });
        }
        sections.last_mut().unwrap().blocks.push((Section::index(x, y, z), 1));
    }
    let lo = |k: usize| posts.iter().map(|p| [p.0, p.1, p.2][k]).min().unwrap();
    let hi = |k: usize| posts.iter().map(|p| [p.0, p.1, p.2][k]).max().unwrap();
    Structure {
        id: 99,
        name: "Fence".into(),
        kind: String::new(),
        seed: 0,
        palette,
        sections,
        block_entities: Vec::new(),
        entities: Vec::new(),
        pieces: Vec::new(),
        min: [lo(0), lo(1), lo(2)],
        max: [hi(0), hi(1), hi(2)],
        waterlog: false,
        biome: None,
        data_version: 0,
        colors: Vec::new(),
        source: Default::default(),
        recipe: None,
        ground: Vec::new(),
        owner: None,
    }
}

/// The window drawn, cut to `r` (in points).
fn shot(image: &image::RgbaImage, ppp: f32, r: Rect) -> image::RgbaImage {
    let (w, hh) = (image.width() as f32, image.height() as f32);
    let (x0, y0) = ((r.min.x * ppp).clamp(0.0, w - 1.0), (r.min.y * ppp).clamp(0.0, hh - 1.0));
    let (x1, y1) = ((r.max.x * ppp).clamp(x0 + 1.0, w), (r.max.y * ppp).clamp(y0 + 1.0, hh));
    image::imageops::crop_imm(image, x0 as u32, y0 as u32, (x1 - x0) as u32, (y1 - y0) as u32).to_image()
}

/// A fence through the middle of the map, a tree brush of 40 over it with
/// Keep away 5 blocks: the brush hatches a band along the fence, and the
/// band is where the filter lets nothing through.
#[test]
fn the_brush_hatches_what_it_keeps_away_from() {
    let dir = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(std::path::PathBuf::from);
    for ppp in [1.0, 2.0] {
        let mut h = harness_with(ThemeChoice::Dark, ppp);
        h.run_steps(5);
        let (lo, hi) = h.state().doc.dimension().bounds().unwrap();
        let t = massif_core::TILE_SIZE;
        let (mx, mz) = ((lo.x + hi.x + 1) * t / 2, (lo.z + hi.z + 1) * t / 2);
        {
            let app = h.state_mut();
            let dim = app.doc.dimension();
            let posts: Vec<(i32, i32, i32)> = (mx - 60..mx + 60)
                .map(|x| {
                    let pos = massif_core::TilePos::new(x.div_euclid(t), mz.div_euclid(t));
                    let top = dim.ground().view(pos).map_or(64.0, |v| v.top.get(massif_core::coords::local_index(x, mz)));
                    (x, top.floor() as i32 + 1, mz)
                })
                .collect();
            let d = app.doc.dim;
            app.doc.world.dims[d].structures.push(std::sync::Arc::new(fence(&posts)));
            app.tools.select(Tool::Objects);
            app.tools.brush.radius = 40.0;
            app.tools.brush.strength = 1.0;
            app.tools.brush.shape = massif_core::BrushShape::Circle;
            app.tools.brush.mask = None;
            app.tools.filter.keep_away = Some(KeepAway { near: vec![Near::Block("fence".into())], distance: 5.0, soft: 3.0 });
            let m = app.maps.values_mut().next().unwrap();
            m.zoom = 4.0;
            m.center = [mx as f64, mz as f64];
        }
        h.run_steps(3);
        let m = h.state().maps.values().next().unwrap();
        let canvas = m.canvas();
        let p = m.screen_of(mx as f64 + 0.5, mz as f64 + 12.5);
        h.event(egui::Event::PointerMoved(p + vec2(0.0, 1.0)));
        h.run_steps(2);
        h.event(egui::Event::PointerMoved(p));
        h.run_steps(4);
        assert!(h.state().maps.values().next().unwrap().keep_hatched(), "{ppp}x: no hatching under the brush");
        let image = h.render().unwrap();
        // On the fence's line the hatching darkens or lightens the land
        // compared with 30 blocks to the south, under the brush too.
        if let Some(dir) = &dir {
            let r = 40.0 * 4.0;
            let around = Rect::from_center_size(p, vec2(2.0 * r + 80.0, 2.0 * r + 80.0)).intersect(canvas);
            shot(&image, ppp, around).save(dir.join(format!("keep-away-brush-{ppp}x.png"))).unwrap();
            image.save(dir.join(format!("keep-away-window-{ppp}x.png"))).unwrap();
        }
    }
}

/// The settings: in a brush's options (open, a fence and water listed),
/// and in Populate.
#[test]
fn keep_away_settings_render() {
    let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(std::path::PathBuf::from) else {
        return;
    };
    let world = massif_core::generate::generate(&massif_core::generate::GenParams { tiles_x: 2, tiles_z: 2, ..Default::default() });
    for ppp in [1.0f32, 2.0] {
        let reg = world.registry.clone();
        let mut keep = Some(KeepAway { near: vec![Near::Block("fence".into()), Near::Structures, Near::Column(massif_core::filter::Match::Water)], distance: 5.0, soft: 2.0 });
        let mut near = Some(KeepAway { near: vec![Near::Column(massif_core::filter::Match::Water)], distance: 6.0, soft: 4.0 });
        let mut h = egui_kittest::Harness::builder().with_size(vec2(340.0, 340.0)).with_pixels_per_point(ppp).with_accessibility_check(false).wgpu().build_ui(move |ui| {
            crate::theme::install(ui.ctx());
            egui::Frame::new().fill(crate::theme::Palette::of(ui).panel).inner_margin(12).show(ui, |ui| {
                crate::panels::section(ui, crate::theme::Icon::Ruler, tr!("Distance"));
                crate::keep_away_ui::keep_away_editor(ui, &mut keep, &reg, &Vec::new, "test keep away", true);
                crate::keep_away_ui::only_near_editor(ui, &mut near, &reg, &Vec::new, "test only near");
            });
        });
        h.run_steps(3);
        h.render().unwrap().save(dir.join(format!("keep-away-options-{ppp}x.png"))).unwrap();

        let map = world.dims[0].clone();
        let settings = massif_core::populate::Settings { keep_away: Some(KeepAway { near: vec![Near::Structures], ..Default::default() }), ..Default::default() };
        let mut form = crate::populate_ui::PopulateForm::new(map, world.registry.clone(), Default::default(), 62, Some(settings));
        let mut h = egui_kittest::Harness::builder().with_size(vec2(760.0, 760.0)).with_pixels_per_point(ppp).with_accessibility_check(false).wgpu().build_ui(move |ui| {
            crate::theme::install(ui.ctx());
            egui::Frame::popup(ui.style()).show(ui, |ui| {
                form.ui(ui, &crate::populate_ui::Villages::Ready);
            });
        });
        h.run_steps(4);
        h.render().unwrap().save(dir.join(format!("keep-away-populate-{ppp}x.png"))).unwrap();
    }
}
