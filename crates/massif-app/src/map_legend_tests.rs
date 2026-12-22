//! The Info panel's Legend (what the map's colours mean), Auto paint's
//! styles in their terrains' colours and the Eyedropper's settings. With
//! MASSIF_SNAPSHOT_DIR, rendered at 1× and 2× in `map-legend/`.

use super::*;
use crate::inspect::{LegendKey, legend, legend_ui};
use crate::map_render::MapMode;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use massif_core::generate::{GenParams, Landform, generate};

fn snapshot_dir() -> Option<PathBuf> {
    std::env::var_os("MASSIF_SNAPSHOT_DIR").map(|d| {
        let dir = PathBuf::from(d).join("map-legend");
        std::fs::create_dir_all(&dir).unwrap();
        dir
    })
}

fn densities() -> Vec<f32> {
    if snapshot_dir().is_some() { vec![1.0, 2.0] } else { vec![1.0] }
}

fn doc() -> crate::doc::Document {
    let world = generate(&GenParams { tiles_x: 8, tiles_z: 8, landform: Landform::Hills, ..GenParams::default() });
    crate::doc::Document::new(world, None, 1)
}

/// A panel of `w` points rendered with `add`, dark and light.
fn render(name: &str, ppp: f32, size: egui::Vec2, add: impl Fn(&mut egui::Ui) + Clone + 'static, open: Option<&str>) {
    let Some(dir) = snapshot_dir() else { return };
    for dark in [true, false] {
        let add = add.clone();
        let mut h = Harness::builder().with_size(size).with_pixels_per_point(ppp).with_accessibility_check(false).wgpu().build_ui(move |ui| {
            crate::theme::install(ui.ctx());
            ui.ctx().set_theme(if dark { egui::Theme::Dark } else { egui::Theme::Light });
            let pal = crate::theme::Palette::of(ui);
            egui::Frame::new().fill(pal.panel).inner_margin(12).show(ui, |ui| {
                ui.set_width(size.x - 24.0);
                add(ui);
            });
        });
        h.run_steps(3);
        if open.is_some() {
            // The Style menu: the select beside its label.
            let at = h.get_by_label("Style").rect().right_center() + egui::vec2(60.0, 0.0);
            h.event(egui::Event::PointerMoved(at));
            h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: true, modifiers: Default::default() });
            h.event(egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed: false, modifiers: Default::default() });
            h.run_steps(4);
        }
        h.render().unwrap().save(dir.join(format!("{name}-{}-{ppp}x.png", if dark { "dark" } else { "light" }))).unwrap();
    }
}

/// The legend of the Terrain and Biome views: every colour on screen, its
/// shares adding up to the whole, the most seen first; none for the views
/// whose colours are a scale.
#[test]
fn the_legend_lists_what_shows() {
    let doc = doc();
    let area = [0.0, 0.0, 1024.0, 1024.0];
    for mode in [MapMode::Terrain, MapMode::Biome] {
        let rows = legend(&doc, mode, area).expect("a legend");
        assert!(!rows.is_empty(), "{mode:?}");
        let sum: f32 = rows.iter().map(|r| r.share).sum();
        assert!((sum - 1.0).abs() < 1e-3, "{mode:?}: {sum}");
        assert!(rows.windows(2).all(|w| w[0].share >= w[1].share), "{mode:?} sorted");
        assert!(rows.iter().all(|r| matches!((mode, r.key), (MapMode::Terrain, LegendKey::Terrain(_)) | (MapMode::Biome, LegendKey::Biome(_)))));
    }
    for mode in [MapMode::Height, MapMode::Slope, MapMode::Relief, MapMode::TrueColour] {
        assert!(legend(&doc, mode, area).is_none());
    }
    // Off the map: nothing.
    assert!(legend(&doc, MapMode::Biome, [5000.0, 5000.0, 6000.0, 6000.0]).unwrap().is_empty());
}

/// The Info panel in the Biome view: the column under the cursor, then
/// the Legend, the cursor's biome marked.
#[test]
fn info_panel_with_its_legend() {
    let doc = doc();
    let reg = doc.world.registry.clone();
    let info = crate::inspect::ColumnInfo::read(&doc, 300, 300).unwrap();
    for (mode, name) in [(MapMode::Biome, "info-biome"), (MapMode::Terrain, "info-terrain"), (MapMode::Slope, "info-slope")] {
        let rows = legend(&doc, mode, [0.0, 0.0, 1024.0, 1024.0]);
        let here = match mode {
            MapMode::Biome => info.auto_biome.or(info.biome).map(|b| LegendKey::Biome(b.0)),
            _ => info.terrain.map(|t| LegendKey::Terrain(t.0)),
        };
        for ppp in densities() {
            let (info, reg, rows) = (info.clone(), reg.clone(), rows.clone());
            render(name, ppp, egui::vec2(300.0, 900.0), move |ui| {
                crate::inspect::panel(ui, Some(&info), &reg, None, None, &mut |ui| {
                    ui.add_space(6.0);
                    legend_ui(ui, mode, rows.as_deref(), here);
                });
            }, None);
        }
    }
}

/// Auto paint's Tool Settings, its Style menu open, and the Eyedropper's.
#[test]
fn style_menu_and_eyedropper_settings() {
    for ppp in densities() {
        for (tool, name, open) in [(crate::tools::Tool::AutoPaint, "auto-paint-style", Some("auto paint style")), (crate::tools::Tool::Eyedropper, "eyedropper-settings", None)] {
            let doc = std::rc::Rc::new(std::cell::RefCell::new(doc()));
            let tools = std::rc::Rc::new(std::cell::RefCell::new(crate::tools::ToolState::default()));
            tools.borrow_mut().select(tool);
            tools.borrow_mut().auto.style = "Taiga".to_owned();
            let blocks = std::rc::Rc::new(std::cell::RefCell::new(crate::blocks::BlockLibrary::default()));
            render(name, ppp, egui::vec2(380.0, if open.is_some() { 760.0 } else { 260.0 }), move |ui| {
                crate::panels::tool_settings(ui, &mut tools.borrow_mut(), &mut doc.borrow_mut(), &mut blocks.borrow_mut());
            }, open);
        }
    }
}

/// A map as large as the largest testers make (53,888 × 43,008 blocks,
/// 421 × 336 tiles, all cold as when just opened), its tiles copies of
/// those of a generated map of hills.
fn huge_doc() -> crate::doc::Document {
    use massif_core::world::{World, WorldMeta};
    use massif_core::{TILE_SIZE, TilePos};
    let mut src = doc();
    src.world.dims[0].ground_mut().freeze();
    let blobs = src.world.dims[0].ground().blobs().unwrap();
    let mut world = World::new(WorldMeta { name: "Huge".into(), ..Default::default() });
    world.registry = src.world.registry.clone();
    let (w, d) = (53_888 / TILE_SIZE, 43_008 / TILE_SIZE);
    let ground = world.dims[0].ground_mut();
    for z in 0..d {
        for x in 0..w {
            let blob = blobs[((x * 7 + z * 3) as usize) % blobs.len()].1.clone();
            ground.insert_blob(TilePos::new(x - w / 2, z - d / 2), blob);
        }
    }
    crate::doc::Document::new(world, None, 1)
}

/// The Legend of the whole of a huge map, or of a part, reads a bounded
/// number of tiles: it froze the interface for up to 5.7 s at each zoom
/// on a map of 53,888 × 43,008 blocks, decoding every tile in view.
#[test]
fn the_legend_of_a_huge_map_is_quick() {
    let doc = huge_doc();
    let (hw, hd) = (53_888.0 / 2.0, 43_008.0 / 2.0);
    for (name, f) in [("whole map", 1.0), ("half", 0.5), ("a tenth", 0.1), ("a fiftieth", 0.02)] {
        let area = [-hw * f, -hd * f, hw * f, hd * f];
        let (mut best, mut best_cpu) = (f64::MAX, f64::MAX);
        let mut rows = Vec::new();
        for _ in 0..3 {
            let (t, c) = (std::time::Instant::now(), crate::big_map_tests::cpu_seconds());
            rows = legend(&doc, MapMode::Terrain, area).unwrap();
            best = best.min(t.elapsed().as_secs_f64());
            best_cpu = best_cpu.min(crate::big_map_tests::cpu_seconds() - c);
        }
        println!("legend of {name}: {:.1} ms ({:.1} ms CPU), {} terrains", best * 1e3, best_cpu * 1e3, rows.len());
        assert!(!rows.is_empty(), "{name}");
        let sum: f32 = rows.iter().map(|r| r.share).sum();
        assert!((sum - 1.0).abs() < 1e-3, "{name}: {sum}");
        assert!(best < 0.25, "{name}: {:.0} ms", best * 1e3);
    }
}

/// With Heights with decimals, the Info panel gives the ground's height as
/// stored (18.875, a layered WorldPainter map's) and the water's depth
/// from it; without, the block one stands on and whole blocks of water.
/// With MASSIF_SNAPSHOT_DIR, renders the panel both ways (info-decimals-*).
#[test]
fn info_panel_heights_with_decimals() {
    use massif_core::world::{World, WorldMeta};
    use massif_core::{Tile, TilePos};
    let mut world = World::new(WorldMeta { name: "Layered".into(), ..Default::default() });
    world.dims[0].ground_mut().insert(TilePos::new(0, 0), Tile::ground(18.875, 0, 20));
    let doc = crate::doc::Document::new(world, None, 1);
    let reg = doc.world.registry.clone();
    let info = crate::inspect::ColumnInfo::read(&doc, 10, 10).unwrap();
    assert_eq!((info.height, info.exact_height, info.water), (Some(19), Some(18.875), Some((20, 1))));
    for on in [false, true] {
        let text = |h: &mut Harness| {
            h.run_steps(2);
            (h.query_by_label("18.875").is_some(), h.query_by_label_contains("1.125 deep").is_some(), h.query_by_label("19").is_some())
        };
        let (info2, reg2) = (info.clone(), reg.clone());
        let mut h = Harness::builder().with_size(egui::vec2(300.0, 420.0)).build_ui(move |ui| {
            crate::theme::install(ui.ctx());
            crate::inspect::set_decimals(ui.ctx(), on);
            crate::inspect::panel(ui, Some(&info2), &reg2, None, None, &mut |_| {});
        });
        let (exact, deep, whole) = text(&mut h);
        assert_eq!((exact, deep, whole), (on, on, !on), "decimals {on}");
        for ppp in densities() {
            let (info, reg) = (info.clone(), reg.clone());
            render(&format!("info-decimals-{}", if on { "on" } else { "off" }), ppp, egui::vec2(300.0, 420.0), move |ui| {
                crate::inspect::set_decimals(ui.ctx(), on);
                crate::inspect::panel(ui, Some(&info), &reg, None, None, &mut |_| {});
            }, None);
        }
    }
}
