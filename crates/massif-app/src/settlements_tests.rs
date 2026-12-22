//! The Village, Building and Selection tools (1.6, a preview), as a user
//! drives them: a village drawn with its districts, buildings placed and
//! walls laid, a selection moved, turned, spread, copied, pasted and
//! deleted, each as one step to undo; the Building Designer, the Asset
//! Library's Villages tab and the 3D view's volumes. With
//! MASSIF_SNAPSHOT_DIR, each is rendered (MASSIF_SNAPSHOT_PPP=2 for a
//! Retina screen).

use super::tests::harness_with;
use super::*;
use egui::{Modifiers, PointerButton, Pos2};
use egui_kittest::Harness;
use massif_core::generate::{GenParams, Landform, generate};
use massif_core::settlements::Item;

fn ppp() -> f32 {
    std::env::var("MASSIF_SNAPSHOT_PPP").ok().and_then(|v| v.parse().ok()).unwrap_or(1.0)
}

fn save(h: &mut Harness<'_, MassifApp>, name: &str) {
    if let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(|d| PathBuf::from(d).join("villages-ui")) {
        std::fs::create_dir_all(&dir).unwrap();
        let ppp = h.ctx.pixels_per_point();
        h.render().unwrap().save(dir.join(format!("{name}-{ppp}x.png"))).unwrap();
    }
}

/// The whole app on a map of gentle hills, `tool` in hand, the map at
/// `(200, 200)`.
fn app(tool: Tool) -> Harness<'static, MassifApp> {
    let mut h = harness_with(ThemeChoice::Dark, ppp());
    h.run_steps(3);
    {
        let app = h.state_mut();
        let world = generate(&GenParams { tiles_x: 8, tiles_z: 8, landform: Landform::Hills, ..GenParams::default() });
        app.doc = crate::doc::Document::new(world, None, 51);
        app.map_cache.invalidate_all();
        app.view3d.invalidate_all();
        app.tools = crate::tools::ToolState::default();
        app.tools.select(tool);
    }
    h.run_steps(5);
    zoom(&mut h, 3.0, [200.0, 200.0]);
    h
}

/// The map at `zoom`, centred on `centre`.
fn zoom(h: &mut Harness<'_, MassifApp>, zoom: f32, centre: [f64; 2]) {
    for _ in 0..2 {
        let m = h.state_mut().maps.values_mut().next().unwrap();
        m.zoom = zoom;
        m.center = centre;
        h.run_steps(2);
    }
}

fn screen_of(h: &Harness<'_, MassifApp>, x: f64, z: f64) -> Pos2 {
    h.state().maps.values().next().expect("a map").screen_of(x, z)
}

fn press(h: &mut Harness<'_, MassifApp>, p: Pos2, pressed: bool, modifiers: Modifiers) {
    h.event(egui::Event::PointerButton { pos: p, button: PointerButton::Primary, pressed, modifiers });
    h.step();
}

/// A drag on the map from `(x0, z0)` to `(x1, z1)`.
fn drag(h: &mut Harness<'_, MassifApp>, from: (f64, f64), to: (f64, f64)) {
    let a = screen_of(h, from.0, from.1);
    h.event(egui::Event::PointerMoved(a));
    h.step();
    press(h, a, true, Modifiers::NONE);
    for k in 1..=6 {
        let t = k as f64 / 6.0;
        h.event(egui::Event::PointerMoved(screen_of(h, from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t)));
        h.step();
    }
    let b = screen_of(h, to.0, to.1);
    press(h, b, false, Modifiers::NONE);
    h.run_steps(2);
}

fn click(h: &mut Harness<'_, MassifApp>, x: f64, z: f64) {
    let p = screen_of(h, x, z);
    h.event(egui::Event::PointerMoved(p));
    h.step();
    super::tests::click_on(h, p, PointerButton::Primary);
    h.run_steps(2);
}

fn key(h: &mut Harness<'_, MassifApp>, k: egui::Key) {
    h.event(egui::Event::Key { key: k, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE });
    h.step();
    h.event(egui::Event::Key { key: k, physical_key: None, pressed: false, repeat: false, modifiers: Modifiers::NONE });
    h.run_steps(2);
}

fn settlements(h: &Harness<'_, MassifApp>) -> massif_core::settlements::Settlements {
    (*h.state().doc.dimension().settlements).clone()
}

/// A village of `(150, 150)`–`(250, 250)` with a district in its north
/// west quarter, drawn with the Village tool.
fn village(h: &mut Harness<'_, MassifApp>) {
    h.state_mut().tools.select(Tool::VillagePlan);
    h.step();
    drag(h, (150.0, 150.0), (250.0, 250.0));
    h.state_mut().tools.settle.draws = crate::settlements_ui::Draws::District;
    drag(h, (155.0, 155.0), (198.0, 198.0));
}

#[test]
fn a_village_its_district_and_its_buildings_make_a_tree() {
    let mut h = app(Tool::VillagePlan);
    let steps = h.state().doc.history.undo_count();
    village(&mut h);
    let s = settlements(&h);
    assert_eq!(s.villages.len(), 1, "one village drawn");
    assert_eq!(s.villages[0].districts.len(), 1, "one district in it");
    assert_eq!(h.state().doc.history.undo_count(), steps + 2, "a step each");
    // Buildings: one in the district, one elsewhere in the village, one
    // outside it.
    h.state_mut().tools.select(Tool::BuildingPlace);
    h.step();
    click(&mut h, 175.0, 175.0);
    click(&mut h, 225.0, 225.0);
    click(&mut h, 300.0, 200.0);
    let s = settlements(&h);
    assert_eq!(s.buildings.len(), 3);
    let (v, d) = (s.villages[0].id, s.villages[0].districts[0].id);
    assert_eq!((s.buildings[0].village, s.buildings[0].district), (Some(v), Some(d)), "in the district");
    assert_eq!((s.buildings[1].village, s.buildings[1].district), (Some(v), None), "in the village");
    assert_eq!(s.buildings[2].village, None, "on its own");
    // Their blocks are structures the building owns.
    let owned = h.state().doc.dimension().structures.iter().filter(|st| matches!(st.owner, Some(Item::Building(_)))).count();
    assert_eq!(owned, 3);
    // Filled: more buildings, none overlapping.
    let vid = v;
    {
        let app = h.state_mut();
        crate::settlements_ui::fill_village(&mut app.doc, &mut app.tools, vid);
    }
    let s = settlements(&h);
    assert!(s.buildings.len() > 10, "filled ({})", s.buildings.len());
    for (i, a) in s.buildings.iter().enumerate() {
        for b in &s.buildings[i + 1..] {
            assert!(!a.footprint().overlaps(&b.footprint()), "{} and {} overlap", a.id, b.id);
        }
    }
    h.state_mut().tools.select(Tool::VillagePlan);
    h.state_mut().tools.settle.selected = vec![Item::Village(vid)];
    zoom(&mut h, 5.0, [200.0, 200.0]);
    save(&mut h, "village-tool");
}

#[test]
fn the_building_tool_previews_turns_and_lays_walls() {
    let mut h = app(Tool::BuildingPlace);
    h.state_mut().tools.settle.across = 3;
    let p = screen_of(&h, 200.0, 200.0);
    h.event(egui::Event::PointerMoved(p));
    h.run_steps(3);
    save(&mut h, "building-tool-preview");
    key(&mut h, egui::Key::R);
    assert_eq!(h.state().tools.settle.turns, 1, "R turns the building in hand");
    click(&mut h, 200.0, 200.0);
    let s = settlements(&h);
    assert_eq!(s.buildings.len(), 1);
    let f = s.buildings[0].footprint();
    assert_eq!((f.max[0] - f.min[0] + 1, f.max[1] - f.min[1] + 1), (5, 15), "turned: 3 cells deep now");
    // A building on another is refused.
    click(&mut h, 201.0, 201.0);
    assert_eq!(settlements(&h).buildings.len(), 1, "no overlap");
    // Random types from a list.
    {
        let st = &mut h.state_mut().tools.settle;
        st.random = true;
        st.styles = vec!["Tower".into(), "Market stall".into()];
        st.turns = 0;
    }
    for k in 0..4 {
        click(&mut h, 240.0 + 20.0 * k as f64, 160.0);
    }
    let s = settlements(&h);
    assert!(s.buildings[1..].iter().all(|b| matches!(b.source.label(), "Tower" | "Market stall")), "types of the list");
    // A wall: three points and Enter.
    h.state_mut().tools.settle.places = crate::settlements_ui::Places::Wall;
    for (x, z) in [(150.0, 240.0), (190.0, 240.0), (190.0, 270.0)] {
        click(&mut h, x, z);
    }
    key(&mut h, egui::Key::Enter);
    let s = settlements(&h);
    assert_eq!(s.walls.len(), 1, "a wall laid");
    assert!(s.walls[0].columns().len() >= 70, "along its line ({})", s.walls[0].columns().len());
    let p = screen_of(&h, 170.0, 200.0);
    h.event(egui::Event::PointerMoved(p));
    h.state_mut().tools.settle.places = crate::settlements_ui::Places::Building;
    h.run_steps(3);
    save(&mut h, "building-tool");
}

#[test]
fn a_selection_moves_turns_spreads_copies_and_deletes_as_steps() {
    let mut h = app(Tool::BuildingPlace);
    for (x, z) in [(180.0, 190.0), (210.0, 190.0), (195.0, 215.0)] {
        click(&mut h, x, z);
    }
    h.state_mut().tools.select(Tool::Selection);
    h.state_mut().tools.settle.selected.clear();
    h.step();
    // A box round all three.
    drag(&mut h, (160.0, 170.0), (235.0, 235.0));
    assert_eq!(h.state().tools.settle.selected.len(), 3, "the box picks the three");
    save(&mut h, "selection-box");
    let steps = h.state().doc.history.undo_count();
    let before = settlements(&h);
    // Dragged by one of them: all three move together, one step.
    let c = before.buildings[0].footprint().centre();
    drag(&mut h, (c[0], c[1]), (c[0] + 20.0, c[1] + 10.0));
    let after = settlements(&h);
    assert_eq!(h.state().doc.history.undo_count(), steps + 1, "one step for the move");
    for (a, b) in before.buildings.iter().zip(&after.buildings) {
        assert_eq!((b.origin[0] - a.origin[0], b.origin[2] - a.origin[2]), (20, 10), "moved together");
    }
    // R turns the group a quarter.
    key(&mut h, egui::Key::R);
    assert_eq!(h.state().doc.history.undo_count(), steps + 2);
    assert!(settlements(&h).buildings.iter().all(|b| b.turns == 1));
    // Spread from a corner of the box: further apart.
    let f = crate::settlements_ui::selection_bounds(&settlements(&h), &h.state().tools.settle.selected).unwrap();
    let mid = f.centre();
    let spread = |s: &massif_core::settlements::Settlements| s.buildings.iter().map(|b| (b.footprint().centre()[0] - mid[0]).abs()).sum::<f64>();
    let was = spread(&settlements(&h));
    // The corner as the box is drawn: 4 points out from the footprints.
    let corner = screen_of(&h, (f.max[0] + 1) as f64, (f.max[1] + 1) as f64) + egui::vec2(4.0, 4.0);
    let far = screen_of(&h, (f.max[0] + 1) as f64 + 30.0, (f.max[1] + 1) as f64 + 30.0);
    h.event(egui::Event::PointerMoved(corner));
    h.step();
    press(&mut h, corner, true, Modifiers::NONE);
    for k in 1..=5 {
        h.event(egui::Event::PointerMoved(corner + (far - corner) * (k as f32 / 5.0)));
        h.step();
    }
    save(&mut h, "selection-spread");
    press(&mut h, far, false, Modifiers::NONE);
    h.run_steps(2);
    assert!(spread(&settlements(&h)) > was * 1.3, "spread out: {} → {}", was, spread(&settlements(&h)));
    // Copy and paste: three more, selected.
    h.event(egui::Event::Copy);
    h.step();
    let p = screen_of(&h, 300.0, 300.0);
    h.event(egui::Event::PointerMoved(p));
    h.step();
    h.event(egui::Event::Paste(String::new()));
    h.run_steps(2);
    assert_eq!(settlements(&h).buildings.len(), 6, "pasted");
    // Delete takes the pasted ones; Undo brings them back.
    key(&mut h, egui::Key::Delete);
    assert_eq!(settlements(&h).buildings.len(), 3, "deleted");
    h.state_mut().doc.undo();
    assert_eq!(settlements(&h).buildings.len(), 6, "undone");
    // One selected: its settings in Tool Settings.
    let id = settlements(&h).buildings[0].id;
    h.state_mut().tools.settle.selected = vec![Item::Building(id)];
    let c = settlements(&h).buildings[0].footprint().centre();
    zoom(&mut h, 6.0, c);
    save(&mut h, "selection-one");
}

#[test]
fn the_building_designer_edits_one_building() {
    let mut h = app(Tool::BuildingPlace);
    click(&mut h, 200.0, 200.0);
    let s = settlements(&h);
    let id = s.buildings[0].id;
    h.state_mut().tools.select(Tool::Selection);
    h.state_mut().tools.settle.selected = vec![Item::Building(id)];
    h.state_mut().tools.settle.open_designer = Some(id);
    h.run_steps(4);
    assert!(matches!(h.state().dialog, Some(Dialog::BuildingDesigner(_))), "the Designer opened");
    // A floor more over the first room, then applied.
    let mut d = crate::settlements_ui::Designer::new(s.buildings[0].clone());
    d.building.cells.push(massif_core::settlements::Cell { at: [0, 1, 0], kind: massif_core::settlements::CellKind::Room });
    d.building.cells.push(massif_core::settlements::Cell { at: [1, 0, 1], kind: massif_core::settlements::CellKind::Garden });
    h.state_mut().dialog = Some(Dialog::BuildingDesigner(Box::new(d.clone())));
    h.run_steps(4);
    save(&mut h, "building-designer");
    let steps = h.state().doc.history.undo_count();
    let app = h.state_mut();
    crate::settlements_ui::apply_designer(&mut app.doc, &d);
    let s = settlements(&h);
    assert_eq!(s.buildings[0].cells.len(), 4);
    assert_eq!(h.state().doc.history.undo_count(), steps + 1);
    let st = h.state().doc.dimension().structures.iter().find(|st| st.owner == Some(Item::Building(id))).unwrap();
    assert!(st.max[1] - st.min[1] >= 10, "two floors high");
}

#[test]
fn the_asset_library_lists_village_and_architecture_packs() {
    let mut h = app(Tool::VillagePlan);
    h.state_mut().tools.open_library = Some(crate::asset_library::Tab::Villages);
    h.run_steps(5);
    assert_eq!(h.state().tools.library_tab, crate::asset_library::Tab::Villages);
    let assets = crate::settlements_ui::assets();
    assert!(assets.iter().any(|(t, _, e)| *t == "Architecture Packs" && e.iter().any(|e| e.name == "Massif Preview")));
    save(&mut h, "asset-library-villages");
}

#[test]
fn apply_keeps_the_land_of_placed_buildings() {
    let mut h = app(Tool::BuildingPlace);
    click(&mut h, 200.0, 200.0);
    let doc = &h.state().doc;
    let w = crate::terrain::apply::kept(doc, 0).expect("buildings keep their land");
    let f = doc.dimension().settlements.buildings[0].footprint();
    assert!(w.get(f.min[0], f.min[1]) > 0.99, "its footprint whole");
    assert!(w.get(f.max[0] + 3, f.min[1]) > 0.0, "a fade round it");
    assert_eq!(w.get(f.max[0] + 40, f.min[1]), 0.0, "the land away from it is Apply's");
}

#[test]
fn the_3d_view_shows_the_buildings_volumes() {
    let mut h = app(Tool::BuildingPlace);
    h.state_mut().tools.settle.floors = 2;
    for (x, z) in [(190.0, 190.0), (215.0, 195.0), (200.0, 215.0)] {
        click(&mut h, x, z);
    }
    {
        let app = h.state_mut();
        let id = *app.maps.keys().next().expect("a map area");
        app.layout.current_mut().root.set_editor(id, crate::layout::EditorKind::View3d);
        let doc = &app.doc;
        app.view3d.go_to(doc, 202.0, 202.0, false);
        app.view3d.camera.distance = 70.0;
        app.view3d.camera.pitch = 0.6;
    }
    for _ in 0..120 {
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    save(&mut h, "view3d-buildings");
}
