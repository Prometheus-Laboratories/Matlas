//! The tools the ArdaCraft team's terraformers asked for in 1.1, driven as
//! a user drives them: the Info panel as an inspector of the column under
//! the cursor and File ▸ World Information…, the word said when a stroke
//! falls all outside the selection, the filters' eyedropper and their
//! menu, Find on a layer, the Pencil, Alt and the wheel turning the brush,
//! and the region files' borders on the grid. With MASSIF_SNAPSHOT_DIR,
//! each is rendered at 1× and 2×.

use super::tests::harness_with;
use super::*;
use egui::{Modifiers, PointerButton, Pos2, vec2};
use egui_kittest::Harness;
use massif_core::coords::local_index;
use massif_core::filter::{Match, Painted};
use massif_core::generate::{GenParams, Landform, generate};

/// The terrain of the ground at `(x, z)`.
fn terrain_at(dim: &massif_core::Dimension, x: i32, z: i32) -> Option<u16> {
    dim.ground().view(massif_core::TilePos::containing(x, z)).map(|t| t.terrain.get(local_index(x, z)))
}

fn snapshot_dir() -> Option<PathBuf> {
    std::env::var_os("MASSIF_SNAPSHOT_DIR").map(|d| {
        let dir = PathBuf::from(d).join("jack-tools");
        std::fs::create_dir_all(&dir).unwrap();
        dir
    })
}

/// The pixel densities to test at: 1× and 2× when rendering, 1× else.
fn densities() -> Vec<f32> {
    if snapshot_dir().is_some() { vec![1.0, 2.0] } else { vec![1.0] }
}

fn save(h: &mut Harness<'_, MassifApp>, name: &str, ppp: f32) {
    if let Some(dir) = snapshot_dir() {
        h.render().unwrap().save(dir.join(format!("{name}-{ppp}x.png"))).unwrap();
    }
}

/// A map of hills, a cover, a tree layer, pockets and an annotation
/// painted at a few columns.
fn painted_world() -> massif_core::World {
    let mut world = generate(&GenParams { tiles_x: 16, tiles_z: 16, landform: Landform::Hills, ..GenParams::default() });
    let reg = &mut world.registry;
    let trees = reg.add_object_layer(massif_core::objects::ObjectLayerDef::new("Oak wood", &[], reg));
    let stone = reg.terrain_by_name("Stone").unwrap().0;
    let pockets = reg.add_pocket(massif_core::pockets::PocketDef::new("Iron veins", [180, 120, 90], &[], 0.2, 4.0, 0, 60));
    let ground = world.dims[0].ground_mut();
    for (x, z) in [(300, 300), (301, 300), (302, 300), (900, 700)] {
        let tile = ground.tile_mut(massif_core::TilePos::containing(x, z)).unwrap();
        let i = local_index(x, z);
        tile.cover.set(i, 1);
        tile.objects.set(i, trees);
        tile.pockets.set(i, pockets);
        tile.annotations.set(i, 4);
        tile.terrain.set(i, stone);
    }
    world
}

/// The whole app on a painted map, `tool` in hand.
fn app(ppp: f32, tool: Tool) -> Harness<'static, MassifApp> {
    let mut h = harness_with(ThemeChoice::Dark, ppp);
    h.run_steps(3);
    {
        let app = h.state_mut();
        app.doc = crate::doc::Document::new(painted_world(), None, 41);
        app.map_cache.invalidate_all();
        app.view3d.invalidate_all();
        app.tools = crate::tools::ToolState::default();
        app.tools.select(tool);
    }
    h.run_steps(5);
    h
}

fn map<'a>(h: &'a Harness<'_, MassifApp>) -> &'a crate::map_view::MapView {
    h.state().maps.values().next().expect("a map")
}

/// The map looking at `(x, z)` at `zoom` pixels a block.
fn look(h: &mut Harness<'_, MassifApp>, x: f64, z: f64, zoom: f32) {
    let m = h.state_mut().maps.values_mut().next().unwrap();
    m.zoom = zoom;
    m.center = [x, z];
    h.run_steps(3);
}

fn press(h: &mut Harness<'_, MassifApp>, p: Pos2, pressed: bool, modifiers: Modifiers) {
    h.event(egui::Event::PointerButton { pos: p, button: PointerButton::Primary, pressed, modifiers });
    h.step();
}

// ------------------------------------------------------------ the Info box --

/// What the inspector reads of a column: its height, terrain, water,
/// biome, selection, and every layer painted there.
#[test]
fn the_inspector_reads_every_layer_of_a_column() {
    let mut doc = crate::doc::Document::new(painted_world(), None, 1);
    let info = crate::inspect::ColumnInfo::read(&doc, 300, 300).expect("on the map");
    let reg = &doc.world.registry;
    assert_eq!((info.x, info.z), (300, 300));
    assert!(info.height.is_some());
    assert_eq!(reg.terrain(info.terrain.unwrap()).name, "Stone");
    assert_eq!(info.selected, None, "no selection");
    let kinds: Vec<&str> = info.layers.iter().map(|l| l.kind).collect();
    for kind in ["Cover", "Trees", "Pockets", "Annotation"] {
        assert!(kinds.contains(&kind), "{kind} in {kinds:?}");
    }
    assert!(info.layers.iter().any(|l| l.name == "Oak wood"));
    assert!(info.layers.iter().any(|l| l.name == "Iron veins" && l.intensity == Some(0.2)));
    // What the eyedropper offers: the terrain, water or land, the layers.
    let choices = info.choices(reg);
    assert!(choices.iter().any(|c| c.0 == Match::Terrain(reg.terrain_by_name("Stone").unwrap().0)));
    assert!(choices.iter().any(|c| c.0 == Match::Layer(Painted::Cover, 1)));
    assert!(choices.iter().any(|c| matches!(c.0, Match::Layer(Painted::Objects, _))));
    assert!(choices.iter().any(|c| c.0 == Match::Layer(Painted::Annotation, 4)));
    // A selection: said, in or out.
    doc.select("Select", Some(massif_core::selection::Selection::shape(&massif_core::selection::Shape::Rect(massif_core::BlockRect::new(290, 290, 310, 310)))));
    assert_eq!(crate::inspect::ColumnInfo::read(&doc, 300, 300).unwrap().selected, Some(1.0));
    assert_eq!(crate::inspect::ColumnInfo::read(&doc, 900, 700).unwrap().selected, Some(0.0));
    assert!(crate::inspect::ColumnInfo::read(&doc, -5000, 0).is_none(), "off the map");
}

/// The Info panel follows the cursor over the map, and the world's
/// settings are in File ▸ World Information… (rendered at 1× and 2×).
#[test]
fn the_info_panel_follows_the_cursor_and_the_world_has_its_dialog() {
    use egui_kittest::kittest::Queryable;
    for ppp in densities() {
        let mut h = app(ppp, Tool::Pan);
        // The default workspace shows the Info panel.
        let mut areas = Vec::new();
        h.state().layout.current().root.areas(&mut areas);
        assert!(areas.iter().any(|(_, k)| *k == EditorKind::Info));
        look(&mut h, 301.0, 300.0, 6.0);
        let p = map(&h).screen_of(301.5, 300.5);
        h.event(egui::Event::PointerMoved(p));
        h.run_steps(4);
        assert_eq!(h.state().hover, Some((301, 300)));
        // (Named in the Layers panel too.)
        let named = |h: &Harness<'_, MassifApp>, name: &str| h.query_all_by_label(name).count();
        let (oak, iron) = (named(&h, "Oak wood"), named(&h, "Iron veins"));
        assert!(oak >= 1 && iron >= 1, "the tree layer and the pockets named");
        assert!(h.query_all_by_label("301, 300").next().is_some(), "the coordinates");
        save(&mut h, "info-panel", ppp);
        // Moved to a column without layers: they go.
        let q = map(&h).screen_of(320.5, 330.5);
        h.event(egui::Event::PointerMoved(q));
        h.run_steps(4);
        assert_eq!(named(&h, "Oak wood"), oak - 1, "no longer in the Info panel");
        assert_eq!(named(&h, "Iron veins"), iron - 1);
        assert!(h.query_by_label_contains("No layer is painted here").is_some());
        // File ▸ World Information…
        let ctx = h.ctx.clone();
        h.state_mut().command(&ctx, Command::WorldInfo);
        h.run_steps(4);
        assert!(matches!(h.state().dialog, Some(Dialog::WorldInfo)));
        assert!(h.query_by_label("World Information").is_some());
        assert!(h.query_by_label("Seed").is_some());
        assert!(h.query_by_label_contains("Map cache").is_some());
        save(&mut h, "world-info", ppp);
        h.get_by_label("Close").click();
        h.run_steps(3);
        assert!(h.state().dialog.is_none());
    }
}

// --------------------------------------------- outside the selection toast --

/// A stroke all outside the selection says why nothing happens, once; one
/// that reaches it says nothing.
#[test]
fn a_stroke_outside_the_selection_says_so_once() {
    let mut doc = crate::doc::Document::new(painted_world(), None, 1);
    doc.select("Select", Some(massif_core::selection::Selection::shape(&massif_core::selection::Shape::Rect(massif_core::BlockRect::new(100, 100, 140, 140)))));
    let mut tools = crate::tools::ToolState::default();
    tools.select(Tool::PaintTerrain);
    tools.brush.radius = 4.0;
    let (stroke, _) = crate::tools::begin_stroke(&mut doc, &tools, (400.0, 400.0), false, false);
    let mut stroke = stroke.unwrap();
    crate::tools::continue_stroke(&mut doc, &tools, &mut stroke, (400.0, 400.0), 0.02);
    let note = stroke.take_note().expect("said");
    assert!(note.contains("selection"), "{note}");
    for k in 1..20 {
        crate::tools::continue_stroke(&mut doc, &tools, &mut stroke, (400.0 + k as f32, 400.0), 0.02);
        assert!(stroke.take_note().is_none(), "said once");
    }
    let _ = crate::tools::end_stroke(&mut doc, stroke);
    // Begun over its edge: nothing said.
    let (stroke, _) = crate::tools::begin_stroke(&mut doc, &tools, (143.0, 120.0), false, false);
    let mut stroke = stroke.unwrap();
    crate::tools::continue_stroke(&mut doc, &tools, &mut stroke, (143.0, 120.0), 0.02);
    crate::tools::continue_stroke(&mut doc, &tools, &mut stroke, (130.0, 120.0), 0.02);
    assert!(stroke.take_note().is_none());
    let _ = crate::tools::end_stroke(&mut doc, stroke);
}

/// The word at the foot of the window, a stroke on the map outside the
/// selection (rendered at 1× and 2×).
#[test]
fn the_selection_toast_shows_on_the_map() {
    for ppp in densities() {
        let mut h = app(ppp, Tool::PaintTerrain);
        h.state_mut().doc.select("Select", Some(massif_core::selection::Selection::shape(&massif_core::selection::Shape::Rect(massif_core::BlockRect::new(200, 200, 260, 260)))));
        look(&mut h, 400.0, 400.0, 2.0);
        let (a, b) = (map(&h).screen_of(380.0, 400.0), map(&h).screen_of(430.0, 420.0));
        super::tests::drag_on(&mut h, a, b);
        h.run_steps(3);
        let said = h.state().status.as_ref().map(|s| s.text.clone()).unwrap_or_default();
        assert!(said.contains("selection"), "{said:?}");
        save(&mut h, "selection-toast", ppp);
    }
}

// ----------------------------------------------------- filters' eyedropper --

/// The filters' menu: searched by name or kind, what the map holds first,
/// the latest picked first, or by name.
#[test]
fn the_filter_menu_sorts_and_searches() {
    use crate::panels::{FilterRow, filter_items, filter_rows};
    use crate::tools::FilterSort;
    let world = painted_world();
    let reg = &world.registry;
    let mut presence = massif_core::presence::Presence::default();
    presence.update(&world.dims[0]);
    let used = presence.used();
    let items = filter_items(reg, Some(&used));
    assert!(items.iter().any(|i| i.what == Match::Layer(Painted::Annotation, 4)), "the annotation used is offered");
    assert!(!items.iter().any(|i| i.what == Match::Layer(Painted::Annotation, 9)), "not one unused");
    let name = |row: &FilterRow| match row {
        FilterRow::Item(i) => items[*i].name.clone(),
        FilterRow::Heading(h) => format!("# {h}"),
    };
    // On the map first.
    let rows: Vec<String> = filter_rows(&items, "", FilterSort::Used, &[], Some(&used)).iter().map(name).collect();
    let (here, away) = (rows.iter().position(|r| r == "# On this map").unwrap(), rows.iter().position(|r| r == "# Not on this map").unwrap());
    let at = |n: &str| rows.iter().position(|r| r == n).unwrap_or_else(|| panic!("{n} in {rows:?}"));
    assert!(here < at("Stone") && at("Stone") < away, "Stone is on the map");
    assert!(here < at("Oak wood") && at("Oak wood") < away);
    assert!(at("Badlands") > away, "no badlands painted on these hills");
    // Searched.
    let rows: Vec<String> = filter_rows(&items, "oak", FilterSort::Name, &[], Some(&used)).iter().map(name).collect();
    assert_eq!(rows, ["Oak wood"]);
    let rows: Vec<String> = filter_rows(&items, "pockets", FilterSort::Name, &[], Some(&used)).iter().map(name).collect();
    assert_eq!(rows, ["Iron veins"], "by kind too");
    // Lately first.
    let recent = [Match::Layer(Painted::Cover, 1), Match::Water];
    let rows: Vec<String> = filter_rows(&items, "", FilterSort::Recent, &recent, Some(&used)).iter().map(name).collect();
    assert_eq!(rows[0], "# Lately");
    assert_eq!(rows[1], reg.cover(1).unwrap().name);
    assert_eq!(rows[2], "Water");
    assert_eq!(rows[3], "# All");
}

/// The eyedropper, from Brush Settings: a click on the map shows what is
/// there by the pointer; a click on one makes it the filter, and the
/// brush is back in hand (rendered at 1× and 2×).
#[test]
fn the_filter_eyedropper_picks_on_the_map() {
    use egui_kittest::kittest::Queryable;
    for ppp in densities() {
        let mut h = app(ppp, Tool::Cover);
        look(&mut h, 300.0, 300.0, 6.0);
        h.state_mut().tools.filter_pick = Some(true);
        h.run_steps(2);
        let revision = h.state().doc.revision;
        let p = map(&h).screen_of(300.5, 300.5);
        super::tests::click_on(&mut h, p, PointerButton::Primary);
        assert_eq!(h.state().doc.revision, revision, "the tool did nothing");
        assert!(h.query_by_label_contains("Act only on").is_some(), "the choices shown");
        assert!(h.query_by_label("Trees: Oak wood").is_some());
        save(&mut h, "eyedropper-popup", ppp);
        h.get_by_label("Trees: Oak wood").click();
        h.run_steps(3);
        let tools = &h.state().tools;
        assert!(tools.filter_pick.is_none(), "one shot");
        assert!(matches!(tools.filter.only_on.as_deref(), Some([Match::Layer(Painted::Objects, _)])), "{:?}", tools.filter.only_on);
        assert_eq!(tools.tool, Tool::Cover, "the brush back in hand");
        assert!(matches!(tools.filter_recent.first(), Some(Match::Layer(Painted::Objects, _))));
        // Esc puts the eyedropper down.
        h.state_mut().tools.filter_pick = Some(false);
        h.run_steps(2);
        h.key_press(egui::Key::Escape);
        h.run_steps(2);
        assert!(h.state().tools.filter_pick.is_none());
    }
}

/// A layer as the filter: the brush acts only where it is painted.
#[test]
fn a_layer_filter_keeps_the_brush_to_it() {
    let world = painted_world();
    let dim = &world.dims[0];
    let filter = massif_core::filter::Filter { only_on: Some(vec![Match::Layer(Painted::Cover, 1)]), ..Default::default() };
    let rect = massif_core::BlockRect::new(296, 296, 306, 304);
    let mask = filter.mask(dim, rect);
    assert_eq!(mask.get(301, 300), 1.0);
    assert_eq!(mask.get(303, 300), 0.0);
    let except = massif_core::filter::Filter { except_on: Some(vec![Match::Layer(Painted::Annotation, 4)]), ..Default::default() };
    let mask = except.mask(dim, rect);
    assert_eq!(mask.get(301, 300), 0.0);
    assert_eq!(mask.get(303, 300), 1.0);
}

// ------------------------------------------------------------------- Find --

/// Find on a layer: the map goes to the nearest place it is painted, then
/// to the next, and round again.
#[test]
fn find_goes_from_place_to_place() {
    let mut h = app(1.0, Tool::Pan);
    look(&mut h, 800.0, 650.0, 2.0);
    let ctx = h.ctx.clone();
    let what = Match::Layer(Painted::Cover, 1);
    h.state_mut().find_on_map(&ctx, what.clone());
    let first = h.state().finding.clone().unwrap();
    assert_eq!(first.1.len(), 2, "two patches: {:?}", first.1);
    assert_eq!(first.1[0], (900, 700), "the nearest first");
    h.run_steps(60);
    let c = map(&h).center;
    assert!((c[0] - 900.5).abs() < 2.0 && (c[1] - 700.5).abs() < 2.0, "the map went there: {c:?}");
    h.state_mut().find_on_map(&ctx, what.clone());
    assert_eq!(h.state().finding.as_ref().unwrap().2, 1);
    h.run_steps(60);
    let c = map(&h).center;
    assert!((c[0] - 300.0).abs() < 4.0 && (c[1] - 300.5).abs() < 2.0, "then the next: {c:?}");
    h.state_mut().find_on_map(&ctx, what.clone());
    assert_eq!(h.state().finding.as_ref().unwrap().2, 0, "round again");
    // A layer painted nowhere: said.
    h.state_mut().find_on_map(&ctx, Match::Layer(Painted::Cover, 3));
    assert!(h.state().status.as_ref().unwrap().text.contains("not painted anywhere"));
}

// ----------------------------------------------------------------- Pencil --

/// The Pencil's path: every block beside the last by a side, from one end
/// to the other, at any slope.
#[test]
fn the_pencil_path_is_joined_up() {
    for to in [(0, 0), (7, 0), (0, -5), (9, 4), (-3, 11), (-13, -13), (25, -2)] {
        let path = crate::tools::pencil_path((0, 0), to);
        assert_eq!(path[0], (0, 0));
        assert_eq!(*path.last().unwrap(), to);
        assert_eq!(path.len() as i32, to.0.abs() + to.1.abs() + 1, "as few blocks as can be");
        for w in path.windows(2) {
            assert_eq!((w[1].0 - w[0].0).abs() + (w[1].1 - w[0].1).abs(), 1, "{to:?}: {w:?} joined by a side");
        }
    }
}

/// The Pencil draws an unbroken line one block wide however far the
/// mouse jumped between two frames, at full strength.
#[test]
fn the_pencil_draws_without_gaps() {
    let mut doc = crate::doc::Document::new(painted_world(), None, 1);
    let mut tools = crate::tools::ToolState::default();
    tools.select(Tool::PaintTerrain);
    let sand = doc.world.registry.terrain_by_name("Sand").unwrap();
    tools.terrain = sand.0;
    tools.brush.strength = 0.2;
    tools.pencil = true;
    let (stroke, _) = crate::tools::begin_stroke(&mut doc, &tools, (500.5, 500.5), false, false);
    let mut stroke = stroke.unwrap();
    crate::tools::continue_stroke(&mut doc, &tools, &mut stroke, (500.5, 500.5), 0.02);
    // Two jumps of 40 blocks: two frames of a fast mouse.
    crate::tools::continue_stroke(&mut doc, &tools, &mut stroke, (540.2, 517.9), 0.02);
    crate::tools::continue_stroke(&mut doc, &tools, &mut stroke, (560.7, 550.3), 0.02);
    let _ = crate::tools::end_stroke(&mut doc, stroke);
    let dim = doc.dimension();
    let painted: std::collections::HashSet<(i32, i32)> = (480..580).flat_map(|z| (480..580).map(move |x| (x, z))).filter(|&(x, z)| terrain_at(dim, x, z) == Some(sand.0)).collect();
    let path: Vec<(i32, i32)> = crate::tools::pencil_path((500, 500), (540, 517)).into_iter().chain(crate::tools::pencil_path((540, 517), (560, 550)).into_iter().skip(1)).collect();
    for p in &path {
        assert!(painted.contains(p), "{p:?} painted, at full strength");
    }
    assert_eq!(painted.len(), path.len(), "one block wide, nothing else");
}

/// The Pencil on the map: lines drawn with fast moves of the mouse, one
/// and three blocks wide (rendered at 1× and 2×).
#[test]
fn pencil_lines_on_the_map() {
    for ppp in densities() {
        let mut h = app(ppp, Tool::PaintTerrain);
        let sand = h.state().doc.world.registry.terrain_by_name("Sand").unwrap().0;
        h.state_mut().tools.terrain = sand;
        h.state_mut().tools.pencil = true;
        look(&mut h, 520.0, 520.0, 8.0);
        for (width, z) in [(1u16, 510.0), (3, 530.0)] {
            h.state_mut().tools.pencil_width = width;
            let (a, b) = (map(&h).screen_of(500.5, z), map(&h).screen_of(545.5, z + 9.0));
            h.event(egui::Event::PointerMoved(a));
            h.step();
            press(&mut h, a, true, Modifiers::NONE);
            // Three frames for 45 blocks: fifteen blocks a frame.
            for k in 1..=3 {
                h.event(egui::Event::PointerMoved(a + (b - a) * (k as f32 / 3.0)));
                h.step();
            }
            press(&mut h, b, false, Modifiers::NONE);
            h.run_steps(3);
        }
        let dim = h.state().doc.dimension();
        for x in 501..545 {
            assert!((509..=520).any(|z| terrain_at(dim, x, z) == Some(sand)), "column {x} of the thin line");
        }
        h.event(egui::Event::PointerGone);
        h.run_steps(8);
        save(&mut h, "pencil-lines", ppp);
    }
}

// --------------------------------------------------------- Alt and wheel --

/// Alt and the wheel turn the brush, as in WorldPainter, rather than zoom.
#[test]
fn alt_and_the_wheel_turn_the_brush() {
    let mut h = app(1.0, Tool::Raise);
    look(&mut h, 400.0, 400.0, 2.0);
    let p = map(&h).screen_of(400.0, 400.0);
    h.event(egui::Event::PointerMoved(p));
    h.step();
    let (a0, z0) = (h.state().tools.brush.rotation, map(&h).zoom);
    h.event(egui::Event::ModifiersChanged(Modifiers::ALT));
    h.event(egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, 80.0), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel, modifiers: Modifiers::ALT });
    h.run_steps(10);
    h.event(egui::Event::ModifiersChanged(Modifiers::NONE));
    h.run_steps(2);
    assert_eq!(h.state().tools.brush.rotation, (a0 + 20.0).rem_euclid(360.0));
    assert_eq!(map(&h).zoom, z0, "no zoom");
}

// ------------------------------------------------------------ region grid --

#[test]
fn regions_are_named_as_the_game_names_their_files() {
    assert_eq!(crate::map_view::region_name(0, 0), "r.0.0.mca");
    assert_eq!(crate::map_view::region_name(-1, 2), "r.-1.2.mca");
    assert_eq!((-1i32).div_euclid(crate::map_view::REGION_SIZE), -1);
    assert_eq!(511i32.div_euclid(crate::map_view::REGION_SIZE), 0);
}

/// The grid with the region files' borders and names, near and far
/// (rendered at 1× and 2×).
#[test]
fn the_grid_shows_the_region_files() {
    use egui_kittest::kittest::Queryable;
    for ppp in densities() {
        let mut h = app(ppp, Tool::Pan);
        h.state_mut().maps.values_mut().next().unwrap().grid = true;
        look(&mut h, 512.0, 512.0, 0.6);
        let p = map(&h).screen_of(700.0, 300.0);
        h.event(egui::Event::PointerMoved(p));
        h.run_steps(8);
        assert!(h.query_by_label_contains("r.1.0.mca").is_some(), "the footer names the region");
        save(&mut h, "region-grid", ppp);
        look(&mut h, 512.0, 512.0, 2.0);
        h.run_steps(8);
        save(&mut h, "region-grid-near", ppp);
    }
}

// ------------------------------------------------- Test Export by regions --

/// A press takes a region, or leaves one taken; a drag goes on the way the
/// press went.
#[test]
fn regions_are_picked_by_click_and_drag() {
    let mut pick = crate::tools::RegionPick::default();
    pick.press(10, 10);
    pick.drag = None;
    assert!(pick.regions.contains(&(0, 0)));
    pick.press(-1, 600);
    for x in [100, 600, 1100] {
        pick.press(x, 600);
    }
    pick.drag = None;
    assert_eq!(pick.regions.iter().copied().collect::<Vec<_>>(), [(-1, 1), (0, 0), (0, 1), (1, 1), (2, 1)]);
    // Pressed on a region taken: the drag leaves them.
    pick.press(700, 700);
    pick.press(1100, 700);
    pick.drag = None;
    assert_eq!(pick.regions.iter().copied().collect::<Vec<_>>(), [(-1, 1), (0, 0), (0, 1)]);
    assert_eq!(super::regions_of(massif_core::BlockRect::new(-10, 0, 520, 100)).into_iter().collect::<Vec<_>>(), [(-1, 0), (0, 0), (1, 0)]);
}

/// Test Export ▸ Regions: the dialog makes way for the map, whole regions
/// are picked on it with a click and a drag, Done comes back to the
/// dialog, which lists the region files; the test world has those files
/// and no others. Snap to regions rounds the view out to them (rendered at
/// 1× and 2×).
#[test]
fn test_export_writes_the_regions_picked() {
    use egui_kittest::kittest::Queryable;
    for ppp in densities() {
        let out = std::env::temp_dir().join(format!("massif-region-test-{}-{ppp}", std::process::id()));
        let _ = std::fs::remove_dir_all(&out);
        std::fs::create_dir_all(&out).unwrap();
        let mut h = app(ppp, Tool::Raise);
        look(&mut h, 0.0, 0.0, 0.35);
        h.state_mut().open_export_dialog();
        if let Some(Dialog::Export(form)) = &mut h.state_mut().dialog {
            form.parent = out.clone();
            form.name = "Regions".into();
            form.testing = true;
            form.test_area = TestArea::Regions;
        }
        h.run_steps(12);
        assert!(h.query_all_by_label_contains("No region picked yet").next().is_some());
        h.query_all_by_label_contains("Pick on the map…").next().expect("the button").click();
        h.run_steps(4);
        assert!(h.state().dialog.is_none(), "the map is free to click");
        assert!(h.state().tools.region_pick.is_some());
        // A click on r.0.0, then a drag over r.-1.-1 and r.0.-1.
        let revision = h.state().doc.revision;
        let p = map(&h).screen_of(200.0, 200.0);
        super::tests::click_on(&mut h, p, PointerButton::Primary);
        let (a, b) = (map(&h).screen_of(-300.0, -300.0), map(&h).screen_of(300.0, -300.0));
        super::tests::drag_on(&mut h, a, b);
        assert_eq!(h.state().doc.revision, revision, "the tool did nothing");
        assert_eq!(h.state().tools.region_pick.as_ref().unwrap().regions.iter().copied().collect::<Vec<_>>(), [(-1, -1), (0, -1), (0, 0)]);
        h.event(egui::Event::PointerMoved(map(&h).screen_of(-200.0, 300.0)));
        h.run_steps(6);
        assert!(h.query_by_label_contains("3 regions picked").is_some());
        save(&mut h, "test-export-pick-regions", ppp);
        h.get_by_label("Done").click();
        h.run_steps(12);
        let Some(Dialog::Export(form)) = &h.state().dialog else { panic!("back to the dialog") };
        assert_eq!(form.test_area, TestArea::Regions);
        let region_dir = form.target.region_dir();
        assert!(h.query_all_by_label_contains("r.-1.-1.mca  r.0.-1.mca  r.0.0.mca").next().is_some(), "the files listed");
        assert!(h.query_all_by_label_contains("3 whole region files").next().is_some());
        save(&mut h, "test-export-regions", ppp);
        // Snap to regions, around the view: the 3 × 3 tiles round out to
        // the four regions they reach.
        if let Some(Dialog::Export(form)) = &mut h.state_mut().dialog {
            form.test_area = TestArea::View;
            form.test_centre = (0, 0);
            form.snap_regions = true;
            assert_eq!(form.test_region_files().into_iter().collect::<Vec<_>>(), [(-1, -1), (-1, 0), (0, -1), (0, 0)]);
            form.snap_regions = false;
            form.test_area = TestArea::Regions;
        }
        h.run_steps(4);
        h.get_by_label("Export the test").click();
        h.run_steps(2);
        while !h.state().jobs.is_empty() {
            std::thread::sleep(std::time::Duration::from_millis(10));
            h.run_steps(1);
        }
        let world = out.join("Regions test");
        let mut files: Vec<String> = std::fs::read_dir(world.join(region_dir)).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).filter(|n| n.ends_with(".mca")).collect();
        files.sort();
        assert_eq!(files, ["r.-1.-1.mca", "r.0.-1.mca", "r.0.0.mca"], "those picked and no others");
        let _ = std::fs::remove_dir_all(&out);
    }
}

// ------------------------------------------------------- the Eyedropper tool --

/// The Eyedropper tool, as WorldPainter's (Jack: "Pick whatever is under
/// the cursor and paint with that terrain/layer/biome"): clicked where
/// several things are, it offers them by the pointer, and the one picked
/// is painted with, its tool in hand; where there is only a terrain, it is
/// picked at once; Shift-click takes the terrain, height and water and
/// goes back to the tool before; Esc puts the choices away (rendered at 1×
/// and 2×).
#[test]
fn the_eyedropper_tool_paints_with_what_it_picks() {
    use egui_kittest::kittest::Queryable;
    for ppp in densities() {
        let mut h = app(ppp, Tool::Eyedropper);
        look(&mut h, 300.0, 300.0, 6.0);
        let revision = h.state().doc.revision;
        let p = map(&h).screen_of(300.5, 300.5);
        super::tests::click_on(&mut h, p, PointerButton::Primary);
        assert_eq!(h.state().doc.revision, revision, "nothing painted");
        assert_eq!(h.state().tools.eyedrop_at, Some((300, 300)));
        assert!(h.query_by_label("Paint with…").is_some(), "the choices shown");
        for name in ["Terrain: Stone", "Trees: Oak wood", "Pockets: Iron veins"] {
            assert!(h.query_by_label(name).is_some(), "{name}");
        }
        save(&mut h, "eyedropper-tool", ppp);
        h.get_by_label("Trees: Oak wood").click();
        h.run_steps(3);
        let tools = &h.state().tools;
        let oaks = h.state().doc.world.registry.object_layers.iter().position(|l| l.name == "Oak wood").unwrap() as u16 + 1;
        assert_eq!((tools.tool, tools.object_layer, tools.eyedrop_at), (Tool::Objects, oaks, None), "the trees in hand");
        assert!(h.query_by_label("Paint with…").is_none());

        // Another pick: its terrain, with Paint terrain.
        h.state_mut().tools.select(Tool::Eyedropper);
        super::tests::click_on(&mut h, p, PointerButton::Primary);
        h.get_by_label("Terrain: Stone").click();
        h.run_steps(3);
        let stone = h.state().doc.world.registry.terrain_by_name("Stone").unwrap().0;
        assert_eq!((h.state().tools.tool, h.state().tools.terrain), (Tool::PaintTerrain, stone));

        // Esc puts the choices away, the eyedropper still in hand.
        h.state_mut().tools.select(Tool::Eyedropper);
        super::tests::click_on(&mut h, p, PointerButton::Primary);
        assert!(h.query_by_label("Paint with…").is_some());
        h.key_press(egui::Key::Escape);
        h.run_steps(2);
        assert!(h.query_by_label("Paint with…").is_none() && h.state().tools.eyedrop_at.is_none());
        assert_eq!(h.state().tools.tool, Tool::Eyedropper);

        // Shift-click: terrain, height and water at once, back to the tool
        // before.
        h.state_mut().tools.select(Tool::Raise);
        h.state_mut().tools.select(Tool::Eyedropper);
        h.state_mut().tools.terrain = 0;
        h.event(egui::Event::PointerMoved(p));
        h.event(egui::Event::ModifiersChanged(Modifiers::SHIFT));
        h.step();
        press(&mut h, p, true, Modifiers::SHIFT);
        press(&mut h, p, false, Modifiers::SHIFT);
        h.event(egui::Event::ModifiersChanged(Modifiers::NONE));
        h.run_steps(3);
        let tools = &h.state().tools;
        assert_eq!((tools.tool, tools.terrain, tools.eyedrop_at), (Tool::Raise, stone, None));

        // Bare ground (a terrain, its biome automatic): offered all the
        // same, the eyedropper kept in hand until a choice.
        let bare = (200..1800).step_by(37).flat_map(|x| (200..1800).step_by(41).map(move |z| (x, z))).find(|&(x, z)| {
            let info = crate::inspect::ColumnInfo::read(&h.state().doc, x, z).unwrap();
            info.biome.is_none() && info.layers.iter().all(|l| l.paint.is_none())
        });
        if let Some((x, z)) = bare {
            look(&mut h, x as f64, z as f64, 6.0);
            h.state_mut().tools.select(Tool::Eyedropper);
            let q = map(&h).screen_of(x as f64 + 0.5, z as f64 + 0.5);
            super::tests::click_on(&mut h, q, PointerButton::Primary);
            let terrain = crate::inspect::ColumnInfo::read(&h.state().doc, x, z).unwrap().terrain.unwrap().0;
            assert_eq!((h.state().tools.tool, h.state().tools.eyedrop_at), (Tool::Eyedropper, Some((x, z))), "at {x}, {z}");
            assert!(h.query_by_label("Paint with…").is_some());
            let name = format!("Terrain: {}", h.state().doc.world.registry.terrain(massif_core::registry::TerrainId(terrain)).name);
            h.get_by_label(&name).click();
            h.run_steps(3);
            assert_eq!((h.state().tools.tool, h.state().tools.terrain, h.state().tools.eyedrop_at), (Tool::PaintTerrain, terrain, None), "at {x}, {z}");
        }
    }
}

// ------------------------------------------------------------ Game & mods --

/// Jack: "I don't really understand the difference between the Terrain and
/// Blocks menus." The game and mods are set up in File ▸ Game & mods…,
/// which the Blocks panel's button opens too; the panel keeps the blocks
/// to paint with (rendered at 1× and 2×).
#[test]
fn the_game_and_mods_are_set_up_in_their_window() {
    use egui_kittest::kittest::Queryable;
    for ppp in densities() {
        let mut h = app(ppp, Tool::PaintTerrain);
        let ctx = h.ctx.clone();
        h.state_mut().command(&ctx, Command::GameAndMods);
        h.run_steps(3);
        assert!(matches!(h.state().dialog, Some(Dialog::GameAndMods(None))));
        for label in ["Add mods…", "Instance…", "Choose…"] {
            assert!(h.query_by_label_contains(label).is_some(), "{label}");
        }
        save(&mut h, "game-and-mods", ppp);
        h.get_by_label("Close").click();
        h.run_steps(3);
        assert!(h.state().dialog.is_none());
    }
}

/// The Blocks panel: what it is for, the game read, and the button to set
/// it up; no setup rows in it any more.
#[test]
fn the_blocks_panel_says_what_it_is_for() {
    use egui_kittest::kittest::Queryable;
    let mut lib = crate::blocks::BlockLibrary::default();
    let mut tools = crate::tools::ToolState::default();
    let mut doc = crate::doc::Document::new(painted_world(), None, 1);
    let mut h = egui_kittest::Harness::builder().with_size(vec2(300.0, 400.0)).build_ui(|ui| {
        crate::theme::install(ui.ctx());
        crate::panels::blocks_panel(ui, &mut tools, &mut doc, &mut lib);
    });
    h.run_steps(2);
    assert!(h.query_by_label_contains("Every block of your game").is_some());
    assert!(h.query_by_label_contains("Add mods…").is_none(), "set up in its window");
    h.get_by_label_contains("Game & mods…").click();
    h.run_steps(2);
    drop(h);
    assert!(lib.open_setup);
}

// -------------------------------------------------------- Replace terrain --

/// Edit ▸ Replace terrain…: every column of one terrain painted with
/// another, the terrain replaced chosen by its menu or the one in hand, in
/// one step to undo (Jack: merge an imported terrain into a mod's own).
/// Rendered at 1× and 2×.
#[test]
fn a_terrain_is_replaced_by_another() {
    use egui_kittest::kittest::Queryable;
    for ppp in densities() {
        let mut h = app(ppp, Tool::PaintTerrain);
        let ctx = h.ctx.clone();
        let reg = &h.state().doc.world.registry;
        let (stone, gravel) = (reg.terrain_by_name("Stone").unwrap().0, reg.terrain_by_name("Gravel").unwrap().0);
        h.state_mut().command(&ctx, Command::ReplaceTerrain(Some(stone)));
        h.run_steps(3);
        assert!(matches!(h.state().dialog, Some(Dialog::ReplaceTerrain(f, _)) if f == stone));
        if let Some(Dialog::ReplaceTerrain(_, to)) = &mut h.state_mut().dialog {
            *to = gravel;
        }
        h.run_steps(2);
        save(&mut h, "replace-terrain", ppp);
        h.get_by_label("Replace").click();
        h.run_steps(2);
        let started = std::time::Instant::now();
        while terrain_at(h.state().doc.dimension(), 300, 300) != Some(gravel) {
            assert!(started.elapsed().as_secs() < 60, "replaced");
            h.step();
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(terrain_at(h.state().doc.dimension(), 900, 700), Some(gravel));
        assert_eq!(h.state().doc.history.undo_label(), Some("Replace terrain"));
        h.state_mut().command(&ctx, Command::Undo);
        h.run_steps(2);
        assert_eq!(terrain_at(h.state().doc.dimension(), 300, 300), Some(stone), "one step undoes it");
    }
}

/// A WorldPainter world made of a mod's blocks: its import report names the
/// mod not read yet and offers to read it first; Game & mods… opens the
/// window, and closing it comes back to the report (rendered at 1× and 2×).
#[test]
fn the_import_report_offers_to_read_the_worlds_mods() {
    use egui_kittest::kittest::Queryable;
    for ppp in densities() {
        let mut h = app(ppp, Tool::PaintTerrain);
        h.state_mut().doc.world.registry.intern_block("conquest:loamy_dirt", [110, 80, 60]);
        let report = massif_legacy::ImportReport { name: "Arda".into(), ..Default::default() };
        h.state_mut().dialog = Some(Dialog::ImportReport(Box::new(report), None, Vec::new()));
        h.run_steps(3);
        assert!(h.query_by_label_contains("This world is made of the blocks of conquest").is_some());
        save(&mut h, "import-reads-mods", ppp);
        // Through accessibility: a pointer's click is caught over the
        // report in the test's window.
        h.get_by_label_contains("Set up the game and mods…").click_accesskit();
        h.run_steps(3);
        assert!(matches!(h.state().dialog, Some(Dialog::GameAndMods(_))));
        h.get_by_label("Close").click();
        h.run_steps(3);
        assert!(matches!(h.state().dialog, Some(Dialog::ImportReport(..))), "back to the report");
    }
}

/// Jack's import of a Conquest Reforged world (issue 004): opening a
/// WorldPainter world first asks for its mods, whether to make its covers
/// of layers the ground's own and whether to smooth it; imported so, the
/// map opens with those covers already made ground at the land's own
/// height and the whole map smoothed, the report offering nothing more.
#[test]
fn a_worldpainter_import_makes_its_covers_of_layers_ground() {
    use egui_kittest::kittest::Queryable;
    for ppp in densities() {
        let mut h = app(ppp, Tool::PaintTerrain);
        let ctx = h.ctx.clone();
        let path = std::env::temp_dir().join("massif-no-such-map").join("Arda.world");
        h.state_mut().run(&ctx, Pending::Open(Some(path.clone())));
        h.run_steps(3);
        assert!(matches!(&h.state().dialog, Some(Dialog::WpImport(p)) if *p == path), "the options first");
        assert!(h.state().jobs.is_empty(), "nothing read yet");
        save(&mut h, "wp-import-options", ppp);
        h.get_by_label("Import").click_accesskit();
        h.run_steps(2);
        assert_eq!(h.state().wp_import, Some(WpImportOptions { ground: true, smooth: true }));
        // The file is not there: what its import would bring instead.
        while !h.state().jobs.is_empty() {
            h.step();
        }
        h.state_mut().wp_import = Some(WpImportOptions { ground: true, smooth: false });
        let mut world = generate(&GenParams { tiles_x: 2, tiles_z: 2, landform: Landform::Hills, seed: 3, ..GenParams::default() });
        let mut c = massif_core::registry::CoverDef::new("Grass Layer", [60, 120, 40], &[("conquest:grass_block_layer[layers=8]", 1)], 1.0);
        (c.soil_only, c.height, c.smooth) = (false, [1, 1], true);
        let cover = world.registry.add_cover(c);
        let positions: Vec<massif_core::TilePos> = world.dims[0].ground().positions().collect();
        let mut tops = Vec::new();
        for pos in &positions {
            let tile = world.dims[0].ground_mut().tile_mut(*pos).unwrap();
            for i in 0..massif_core::TILE_AREA / 2 {
                tile.cover.set(i, cover);
            }
            tops.push(tile.top.get(0));
        }
        let report = massif_legacy::ImportReport { name: "Arda".into(), ground_covers: vec![cover], ..Default::default() };
        let outcome = jobs::Outcome::Imported { world, report: Box::new(report), source: path.clone() };
        h.state_mut().jobs.push(Job::ready(&ctx, jobs::JobKind::Import, outcome));
        let started = std::time::Instant::now();
        while started.elapsed().as_secs() < 120 {
            h.step();
            if h.state().jobs.is_empty() && h.state().ground_after_import.is_none() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        h.run_steps(3);
        let app = h.state();
        assert!(matches!(&app.dialog, Some(Dialog::ImportReport(_, _, layers)) if layers.is_empty()), "the report offers nothing more");
        assert!(app.doc.world.registry.covers[cover as usize - 1].removed, "the cover made ground");
        assert!(app.doc.world.meta.smooth.on, "smoothed with the covers made ground");
        for (pos, top) in positions.iter().zip(&tops) {
            let t = app.doc.dimension().ground().view(*pos).unwrap();
            assert_eq!((t.top.get(0), t.cover.get(0)), (*top, 0), "at the land's own height");
        }
        assert!(app.doc.history.can_undo(), "one step to undo");
    }
}

// ------------------------------------------------------------ the Measure --

/// The Measure tool driven on the map: a line dragged, its results and
/// profile in the Info panel; an area clicked corner by corner and closed
/// on its first one, its area, volume and cover; kept on screen with
/// another tool; Esc clears it (rendered at 1× and 2×).
#[test]
fn the_measure_tool_measures_lines_and_areas() {
    use egui_kittest::kittest::Queryable;
    for ppp in densities() {
        let mut h = app(ppp, Tool::Measure);
        look(&mut h, 300.0, 300.0, 2.0);
        // A line, dragged.
        let (a, b) = (map(&h).screen_of(240.5, 280.5), map(&h).screen_of(380.5, 330.5));
        h.event(egui::Event::PointerMoved(a));
        h.step();
        press(&mut h, a, true, Modifiers::NONE);
        for k in 1..=8 {
            h.event(egui::Event::PointerMoved(a + (b - a) * (k as f32 / 8.0)));
            h.step();
        }
        press(&mut h, b, false, Modifiers::NONE);
        h.run_steps(4);
        let m = &h.state().tools.measure;
        assert!(m.done && !m.closed && m.points.len() == 2, "{m:?}");
        let length = 140f32.hypot(50.0);
        let measured = (m.points[1].0 - m.points[0].0).hypot(m.points[1].1 - m.points[0].1);
        assert!((measured - length).abs() < 1.0, "{measured}");
        assert!(h.query_by_label("Along the ground").is_some(), "the line's results in the Info panel");
        assert!(h.query_by_label("Steepest").is_some());
        save(&mut h, "measure-line", ppp);
        // An area: its corners clicked, closed on the first.
        h.state_mut().tools.measure_kind = crate::measure::Kind::Area;
        h.state_mut().tools.measure.clear();
        let corners = [(250.5, 260.5), (360.5, 270.5), (350.5, 350.5), (260.5, 340.5), (250.5, 260.5)];
        for (x, z) in corners {
            let p = map(&h).screen_of(x, z);
            h.event(egui::Event::PointerMoved(p));
            h.step();
            press(&mut h, p, true, Modifiers::NONE);
            press(&mut h, p, false, Modifiers::NONE);
            h.run_steps(6);
        }
        let m = &h.state().tools.measure;
        assert!(m.done && m.closed && m.points.len() == 4, "{m:?}");
        assert!(h.query_by_label("Perimeter").is_some(), "the area's results");
        assert!(h.query_by_label_contains("Oak wood").is_some() || h.query_by_label("Terrains").is_some(), "what covers it");
        save(&mut h, "measure-area", ppp);
        // Kept on screen, another tool: still in the Info panel.
        h.state_mut().tools.measure.pinned = true;
        h.state_mut().tools.select(Tool::Pan);
        h.run_steps(4);
        assert!(h.query_by_label("Perimeter").is_some(), "pinned");
        // Unpinned, it goes with the tool; back, Esc clears it.
        h.state_mut().tools.measure.pinned = false;
        h.run_steps(3);
        assert!(h.query_by_label("Perimeter").is_none(), "only with the tool in hand");
        h.state_mut().tools.select(Tool::Measure);
        h.run_steps(3);
        let p = map(&h).screen_of(300.5, 300.5);
        h.event(egui::Event::PointerMoved(p));
        h.key_press(egui::Key::Escape);
        h.run_steps(3);
        assert!(h.state().tools.measure.is_empty(), "Esc clears it");
    }
}

// ------------------------------------------------------- the Travel range --

/// The Measure label names its values and tells the travel times (in its
/// tooltip and in the Info panel); the Travel range tool draws its rings
/// round the pointer, a click pins them, Esc lets them go (rendered at 1×
/// and 2×).
#[test]
fn travel_times_and_the_travel_range_tool() {
    use egui_kittest::kittest::Queryable;
    for ppp in densities() {
        // A line measured: its label, its travel times.
        let mut h = app(ppp, Tool::Measure);
        look(&mut h, 700.0, 600.0, 0.5);
        h.state_mut().tools.measure.points = vec![(300.5, 350.5), (900.5, 700.5)];
        h.state_mut().tools.measure.done = true;
        h.run_steps(3);
        assert!(h.query_by_label("Fast horse").is_some(), "the travel times in the Info panel");
        assert!(h.query_by_label("Elytra with rockets").is_some());
        let end = map(&h).screen_of(900.5, 700.5);
        h.event(egui::Event::PointerMoved(end + egui::vec2(90.0, -14.0)));
        h.run_steps(3);
        h.event(egui::Event::PointerMoved(end + egui::vec2(92.0, -14.0)));
        h.run_steps(30);
        save(&mut h, "measure-travel-label", ppp);
        // The rings, round the pointer.
        h.state_mut().tools.select(Tool::TravelRange);
        h.state_mut().tools.travel.rings.insert(0, crate::travel::Ring { amount: 5.0, unit: crate::travel::Unit::Minutes, mode: crate::travel::Mode::Walk, terrain: false });
        h.state_mut().tools.travel.rings.push(crate::travel::Ring { amount: 3.0, unit: crate::travel::Unit::Minutes, mode: crate::travel::Mode::Elytra, terrain: false });
        look(&mut h, 1000.0, 1000.0, 0.03);
        let p = map(&h).screen_of(1000.5, 1000.5);
        h.event(egui::Event::PointerMoved(p));
        h.run_steps(4);
        assert!(h.state().tools.travel.pin.is_none());
        save(&mut h, "travel-range", ppp);
        // The five minutes' walk follows the land, worked out away from the
        // interface; imperial units.
        h.state_mut().tools.travel.rings[0].terrain = true;
        h.state_mut().tools.travel.imperial = true;
        for _ in 0..100 {
            h.run_steps(1);
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(h.query_all_by_label("Follow the land").next().is_some());
        save(&mut h, "travel-range-land", ppp);
        // A click pins them; they stay as the pointer goes; Esc unpins.
        press(&mut h, p, true, Modifiers::NONE);
        press(&mut h, p, false, Modifiers::NONE);
        h.run_steps(3);
        let pin = h.state().tools.travel.pin.expect("pinned");
        assert!((pin.0 - 1000.5).abs() < 40.0 && (pin.1 - 1000.5).abs() < 40.0, "{pin:?}");
        h.event(egui::Event::PointerMoved(p + egui::vec2(120.0, 60.0)));
        h.run_steps(3);
        assert_eq!(h.state().tools.travel.pin, Some(pin), "the pin stays");
        h.key_press(egui::Key::Escape);
        h.run_steps(3);
        assert!(h.state().tools.travel.pin.is_none(), "Esc lets it go");
    }
}

// ---------------------------------------------------- Restore a zone --

/// Versions ▸ Restore a zone…: chunks picked on the map with a click and a
/// Shift click, the version shown in them, then restored as one step; the
/// chunks around keep the map as it is, and undo brings the land back.
#[test]
fn a_zone_of_chunks_is_restored_from_a_version() {
    use egui_kittest::kittest::Queryable;
    for ppp in densities() {
        let mut h = app(ppp, Tool::Raise);
        let ctx = h.ctx.clone();
        let tile = massif_core::TilePos::new(2, 2);
        let top = |h: &Harness<'_, MassifApp>, x: i32, z: i32| h.state().doc.world.dims[0].ground().view(massif_core::TilePos::containing(x, z)).unwrap().top.get(local_index(x, z));
        {
            let app = h.state_mut();
            let point = massif_core::versions::SavePoint::new(&mut app.doc.world, "Before the hill", 0);
            app.doc.world.points.push(point);
            // The tile of blocks 256 to 384 raised by 20 blocks.
            let doc = &mut app.doc;
            doc.history.begin("Raise", 0);
            let mut edit = doc.history.edit(&mut doc.world, 0);
            let t = edit.tile_mut(tile).unwrap();
            for i in 0..massif_core::coords::TILE_AREA {
                t.top.set(i, t.top.get(i) + 20.0);
            }
            doc.commit();
            app.map_cache.invalidate_all();
        }
        let then = |x: i32, z: i32, h: &Harness<'_, MassifApp>| h.state().doc.world.points[0].world.dims[0].ground().view(massif_core::TilePos::containing(x, z)).unwrap().top.get(local_index(x, z));
        let raised = top(&h, 330, 300);
        assert_eq!(raised, then(330, 300, &h) + 20.0);
        look(&mut h, 310.0, 300.0, 4.0);
        h.state_mut().versions_action(&ctx, crate::versions::Action::RestoreZone(0));
        h.run_steps(4);
        // Chunk (18, 18), then (21, 18) added with Shift.
        let revision = h.state().doc.revision;
        let p = map(&h).screen_of(300.0, 300.0);
        super::tests::click_on(&mut h, p, PointerButton::Primary);
        let p = map(&h).screen_of(340.0, 300.0);
        h.event(egui::Event::PointerMoved(p));
        h.step();
        h.event(egui::Event::ModifiersChanged(Modifiers::SHIFT));
        press(&mut h, p, true, Modifiers::SHIFT);
        press(&mut h, p, false, Modifiers::SHIFT);
        h.event(egui::Event::ModifiersChanged(Modifiers::NONE));
        h.run_steps(4);
        assert_eq!(h.state().doc.revision, revision, "the tool did nothing");
        assert_eq!(h.state().tools.chunk_pick.as_ref().unwrap().chunks.iter().copied().collect::<Vec<_>>(), [(18, 18), (21, 18)]);
        assert!(h.query_by_label_contains("2 chunks to restore from “Before the hill”").is_some());
        save(&mut h, "restore-zone-pick", ppp);
        // The version shown in them: the restore itself, taken back on Now.
        h.get_by_label("Version").click();
        h.run_steps(6);
        assert_eq!(top(&h, 300, 300), then(300, 300, &h), "the version in the chunks");
        assert_eq!(top(&h, 330, 300), raised, "the map around");
        save(&mut h, "restore-zone-preview", ppp);
        h.get_by_label("Now").click();
        h.run_steps(6);
        assert_eq!(top(&h, 300, 300), then(300, 300, &h) + 20.0, "the map as it is again");
        assert_eq!(h.state().doc.history.undo_label(), Some("Raise"));
        h.get_by_label("Restore").click();
        h.run_steps(4);
        assert!(h.state().tools.chunk_pick.is_none());
        for (x, z) in [(288, 288), (303, 303), (336, 288), (351, 303)] {
            assert_eq!(top(&h, x, z), then(x, z, &h), "restored at {x}, {z}");
        }
        for (x, z) in [(287, 300), (304, 300), (320, 300), (335, 300), (352, 300), (300, 287), (300, 304), (260, 260)] {
            assert_eq!(top(&h, x, z), then(x, z, &h) + 20.0, "untouched at {x}, {z}");
        }
        assert_eq!(h.state().doc.history.undo_label(), Some("Restore a zone of “Before the hill”"));
        h.state_mut().undo(&ctx);
        h.run_steps(2);
        assert_eq!(top(&h, 300, 300), then(300, 300, &h) + 20.0, "undone");
        assert_eq!(h.state().doc.history.undo_label(), Some("Raise"));
    }
}

/// Versions ▸ a contribution's review: tiles of an area picked on the map
/// with a click and a Shift click, accepted, the rest of the area left out
/// of the merge (Fenrir).
#[test]
fn tiles_of_an_area_are_accepted_apart() {
    for ppp in densities() {
        let mut h = app(ppp, Tool::Raise);
        let ctx = h.ctx.clone();
        let top = |h: &Harness<'_, MassifApp>, x: i32, z: i32| h.state().doc.world.dims[0].ground().view(massif_core::TilePos::containing(x, z)).unwrap().top.get(local_index(x, z));
        // The Versions panel beside the map.
        let mut areas = Vec::new();
        h.state().layout.current().root.areas(&mut areas);
        let panel = areas.iter().find(|a| a.1 != crate::layout::EditorKind::Map).expect("an area beside the map").0;
        h.state_mut().layout.current_mut().root.set_editor(panel, crate::layout::EditorKind::Versions);
        let (before, revision) = {
            let app = h.state_mut();
            app.doc.world.map_id();
            let base = massif_core::versions::SavePoint::new(&mut app.doc.world, "Before the hill", 1);
            app.doc.world.points.push(base.clone());
            // The contributor raised four tiles, (2, 2) to (3, 3), by 20.
            let mut theirs = app.doc.world.snapshot();
            for (x, z) in [(2, 2), (3, 2), (2, 3), (3, 3)] {
                let t = theirs.dims[0].ground_mut().tile_mut(massif_core::TilePos::new(x, z)).unwrap();
                for i in 0..massif_core::coords::TILE_AREA {
                    t.top.set(i, t.top.get(i) + 20.0);
                }
            }
            let patch = massif_core::patch::Patch::since(&base, &theirs.snapshot(), massif_core::patch::Kind::Contribution, "Fenrir", "A hill", 2).unwrap();
            let map = app.doc.world.snapshot();
            let ready = crate::collab::ReviewReady::of(patch, &map, "hill.massifpatch".into(), true, app.doc.revision);
            app.versions.reviewing = Some(crate::collab::Reviewing::new(ready));
            (map, app.doc.revision)
        };
        let was = |x: i32, z: i32| before.dims[0].ground().view(massif_core::TilePos::containing(x, z)).unwrap().top.get(local_index(x, z));
        {
            let r = h.state_mut().versions.reviewing.as_mut().unwrap();
            assert_eq!(r.review.areas.len(), 1, "one area of four tiles");
            assert_eq!(r.review.areas[0].tiles.len(), 4);
            r.picking = true;
        }
        look(&mut h, 384.0, 384.0, 1.5);
        // Tile (2, 2), then (3, 2) added with Shift.
        let p = map(&h).screen_of(300.0, 300.0);
        super::tests::click_on(&mut h, p, PointerButton::Primary);
        let p = map(&h).screen_of(440.0, 300.0);
        h.event(egui::Event::PointerMoved(p));
        h.step();
        h.event(egui::Event::ModifiersChanged(Modifiers::SHIFT));
        press(&mut h, p, true, Modifiers::SHIFT);
        press(&mut h, p, false, Modifiers::SHIFT);
        h.event(egui::Event::ModifiersChanged(Modifiers::NONE));
        h.run_steps(4);
        assert_eq!(h.state().doc.revision, revision, "the tool did nothing");
        assert_eq!(h.state().tools.tile_pick.as_ref().unwrap().tiles.iter().copied().collect::<Vec<_>>(), [(2, 2), (3, 2)]);
        assert_eq!(h.state().versions.reviewing.as_ref().unwrap().picked_in(0), 2);
        save(&mut h, "versions-tiles-picked", ppp);
        h.state_mut().layout.toggle_maximize(panel);
        h.run_steps(3);
        save(&mut h, "versions-tiles-picked-panel", ppp);
        h.state_mut().layout.toggle_maximize(panel);
        h.run_steps(3);
        h.state_mut().versions.reviewing.as_mut().unwrap().decide_picked(0, true);
        h.run_steps(4);
        {
            let r = h.state().versions.reviewing.as_ref().unwrap();
            assert!(matches!(&r.verdicts[0], crate::collab::Verdict::Tiles(t) if t.len() == 2), "{:?}", r.verdicts[0]);
            assert_eq!(r.taken(), 1);
            assert!(h.state().tools.tile_pick.as_ref().unwrap().tiles.is_empty(), "the pick cleared");
        }
        save(&mut h, "versions-tiles-accepted", ppp);
        h.state_mut().layout.toggle_maximize(panel);
        h.run_steps(3);
        save(&mut h, "versions-tiles-accepted-panel", ppp);
        h.state_mut().layout.toggle_maximize(panel);
        h.run_steps(3);
        // Tile (3, 2) rejected, then accepted again.
        h.state_mut().versions.reviewing.as_mut().unwrap().picked.insert((3, 2));
        h.state_mut().versions.reviewing.as_mut().unwrap().decide_picked(0, false);
        h.state_mut().versions.reviewing.as_mut().unwrap().picked.insert((3, 2));
        h.state_mut().versions.reviewing.as_mut().unwrap().decide_picked(0, true);
        h.state_mut().review_action(&ctx, crate::collab::ReviewAction::Apply);
        let started = std::time::Instant::now();
        while !h.state().jobs.is_empty() {
            h.step();
            assert!(started.elapsed().as_secs() < 120, "a job never ended");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        h.run_steps(4);
        assert!(h.state().versions.reviewing.is_none());
        assert!(h.state().tools.tile_pick.is_none(), "the pick ends with the review");
        for (x, z) in [(300, 300), (420, 300)] {
            assert_eq!(top(&h, x, z), was(x, z) + 20.0, "accepted at {x}, {z}");
        }
        for (x, z) in [(300, 420), (420, 420)] {
            assert_eq!(top(&h, x, z), was(x, z), "left out at {x}, {z}");
        }
    }
}

// ------------------------------------------------------ palettes as filters --

/// Jack's palettes as one entry of the filter: "only on Pines" stands for
/// the three pine layers of the palette, the brush acts on each of them
/// and nowhere else, and a layer put in the palette later counts too. The
/// menu lists the palette, searched by its name, and its chip says it is
/// one (rendered at 1× and 2×).
#[test]
fn a_palette_filter_stands_for_its_layers() {
    use egui_kittest::kittest::Queryable;
    use massif_core::filter::{Filter, PaletteMatch};
    for ppp in densities() {
        let mut h = app(ppp, Tool::Cover);
        let pines: Vec<u16> = {
            let reg = &mut h.state_mut().doc.world.registry;
            reg.palettes.push("Pines".into());
            (1..=3)
                .map(|k| {
                    let mut def = massif_core::objects::ObjectLayerDef::new(&format!("Pine {k}"), &[], reg);
                    def.palette = "Pines".into();
                    reg.add_object_layer(def)
                })
                .collect()
        };
        {
            let ground = h.state_mut().doc.world.dims[0].ground_mut();
            for (k, &n) in pines.iter().enumerate() {
                let (x, z) = (310 + k as i32, 300);
                ground.tile_mut(massif_core::TilePos::containing(x, z)).unwrap().objects.set(local_index(x, z), n);
            }
        }
        // The menu, searched: the palette among its layers, said to be one.
        {
            let app = h.state_mut();
            app.tools.filter.only_on = Some(Vec::new());
            let mut areas = Vec::new();
            app.layout.current().root.areas(&mut areas);
            let id = areas.iter().find(|(_, e)| *e == crate::layout::EditorKind::BrushSettings).unwrap().0;
            app.layout.toggle_maximize(id);
        }
        h.run_steps(3);
        h.ctx.data_mut(|d| d.insert_temp(egui::Id::unique("filter search").with("only on"), "pine".to_owned()));
        h.get_by_label(&theme::with_icon(Icon::Plus, "Add")).click();
        h.run_steps(3);
        for k in 1..=3 {
            assert!(h.query_by_label(&format!("Pine {k}")).is_some(), "Pine {k} in the menu");
        }
        assert!(h.query_by_label("Palette").is_some(), "the palette said to be one");
        save(&mut h, "palette-menu", ppp);
        h.get_by_label("Pines").click();
        h.run_steps(3);
        egui::Popup::close_all(&h.ctx);
        h.run_steps(3);
        let only = h.state().tools.filter.only_on.clone().unwrap();
        assert_eq!(only, [Match::Palette(PaletteMatch::new("Pines"))]);
        let Match::Palette(p) = &only[0] else { unreachable!() };
        assert_eq!(p.members, pines.iter().map(|&n| (Painted::Objects, n)).collect::<Vec<_>>(), "read when shown");
        assert!(h.query_by_label_contains("Pines").is_some(), "its chip");
        save(&mut h, "palette-chip", ppp);
        // Saved by its name only.
        let json = serde_json::to_string(&h.state().tools.filter).unwrap();
        assert!(json.contains(r#"{"Palette":"Pines"}"#), "{json}");
        let back: Filter = serde_json::from_str(&json).unwrap();
        assert_eq!(back.only_on, Some(vec![Match::Palette(PaletteMatch::new("Pines"))]));
    }
}

/// A palette in the filter weighs the columns of each of its layers, none
/// else, and follows the palette: a layer moved into it counts at once.
#[test]
fn a_palette_filter_follows_the_palette() {
    use massif_core::filter::{Filter, PaletteMatch};
    let mut world = painted_world();
    let reg = &mut world.registry;
    let mut layer = |name: &str, palette: &str| {
        let mut def = massif_core::objects::ObjectLayerDef::new(name, &[], reg);
        def.palette = palette.into();
        reg.add_object_layer(def)
    };
    let (a, b, c) = (layer("Pine 1", "Pines"), layer("Pine 2", "Pines"), layer("Birch", ""));
    let ground = world.dims[0].ground_mut();
    for (x, n) in [(310, a), (311, b), (312, c)] {
        ground.tile_mut(massif_core::TilePos::containing(x, 300)).unwrap().objects.set(local_index(x, 300), n);
    }
    let rect = massif_core::BlockRect::new(309, 300, 314, 301);
    let weights = |f: &Filter, world: &massif_core::World| (309..314).map(|x| f.mask(&world.dims[0], rect).get(x, 300)).collect::<Vec<f32>>();
    let mut only = Filter { only_on: Some(vec![Match::Palette(PaletteMatch::new("Pines"))]), ..Default::default() };
    only.resolve(&world);
    assert_eq!(weights(&only, &world), [0.0, 1.0, 1.0, 0.0, 0.0], "on the two pines only");
    let mut except = Filter { except_on: Some(vec![Match::Palette(PaletteMatch::new("Pines"))]), ..Default::default() };
    except.resolve(&world);
    assert_eq!(weights(&except, &world), [1.0, 0.0, 0.0, 1.0, 1.0], "everywhere but on them");
    // The birch put in the palette: the filter follows.
    world.registry.object_layers[c as usize - 1].palette = "Pines".into();
    only.resolve(&world);
    assert_eq!(weights(&only, &world), [0.0, 1.0, 1.0, 1.0, 0.0]);
    // With a terrain: the palette's layers on that terrain.
    let stone = world.registry.terrain_by_name("Stone").unwrap().0;
    only.only_on.as_mut().unwrap().push(Match::Terrain(stone));
    assert_eq!(weights(&only, &world), [0.0, 0.0, 0.0, 0.0, 0.0], "no pine on stone here");
}

// ------------------------------------------------- water over layered ground --

/// A smoothed map with a shallow pond of layers (19.6, five eighths of
/// block 19) around a deeper middle (17), flooded at 20 as Flood lays it,
/// on grass at 23.
fn shallow_pond() -> massif_core::World {
    use massif_core::ops::{self, Surface};
    use massif_core::{Brush, BrushShape, Profile};
    let mut meta = massif_core::world::WorldMeta::default();
    meta.smooth.on = true;
    let mut w = massif_core::World::new(meta);
    let t = w.registry.terrain_by_name("Grass").unwrap();
    for z in -1..1 {
        for x in -1..1 {
            w.dims[0].ground_mut().insert(massif_core::TilePos::new(x, z), massif_core::tile::Tile::ground(23.0, t.0, massif_core::NO_FLUID));
        }
    }
    let mut h = massif_core::history::History::default();
    h.begin("flood", 0);
    {
        let mut e = h.edit(&mut w, 0);
        let hard = |radius: f32| Brush { shape: BrushShape::Circle, radius, profile: Profile::Constant, strength: 1.0, rotation: 0.0, mask: None, filter: None, repeat: 1.0 };
        ops::set_height(&mut e, &hard(60.0), 0.0, 0.0, 19.6, Surface::Top);
        ops::set_height(&mut e, &hard(20.0), 0.0, 0.0, 17.0, Surface::Top);
        ops::flood_fill(&mut e, 0, 0, ops::Flood::Fill(20), usize::MAX).unwrap();
    }
    h.commit();
    w
}

/// Jack: "Massif doesn't know water is there despite it displaying in the
/// 3D view". Over the shallow layers Flood filled, the brush filter's Only
/// on Water paints, Except on Water does not, and Info says water, as the
/// 2D map, the 3D view and the export have it; on the dry shore, none.
/// With MASSIF_SNAPSHOT_DIR, the app after a cover painted only on water.
#[test]
fn shallow_water_over_layers_is_water_for_the_filter() {
    use massif_core::filter::Filter;
    let world = shallow_pond();
    let dim = &world.dims[0];
    assert_eq!(massif_core::ops::water_at(dim, 40, 0), Some(20), "Flood filled the layers");
    let rect = massif_core::BlockRect::new(0, 0, 80, 1);
    // At 10 the deep middle, at 40 the layers under the water, at 70 dry.
    let at = |f: &Filter| [10, 40, 70].map(|x| f.mask(dim, rect).get(x, 0));
    let mut only = Filter { only_on: Some(vec![Match::Water]), ..Default::default() };
    only.resolve(&world);
    assert_eq!(at(&only), [1.0, 1.0, 0.0], "only on water: the shallow layers too");
    let mut except = Filter { except_on: Some(vec![Match::Water]), ..Default::default() };
    except.resolve(&world);
    assert_eq!(at(&except), [0.0, 0.0, 1.0]);
    let mut doc = crate::doc::Document::new(world, None, 1);
    let info = crate::inspect::ColumnInfo::read(&doc, 40, 0).unwrap();
    assert_eq!(info.water, Some((20, 1)), "Info: water at 20 over block 19");
    assert_eq!(crate::inspect::ColumnInfo::read(&doc, 70, 0).unwrap().water, None);
    // Unsmoothed, the export keeps the layers whole blocks at 20: dry.
    doc.world.meta.smooth.on = false;
    only.resolve(&doc.world);
    assert_eq!(at2(&only, &doc.world), [1.0, 0.0, 0.0]);
    assert_eq!(crate::inspect::ColumnInfo::read(&doc, 40, 0).unwrap().water, None);
    fn at2(f: &Filter, w: &massif_core::World) -> [f32; 3] {
        [10, 40, 70].map(|x| f.mask(&w.dims[0], massif_core::BlockRect::new(0, 0, 80, 1)).get(x, 0))
    }

    // In the app: a ground cover painted only on water over the pond.
    let mut h = harness_with(ThemeChoice::Dark, 1.0);
    h.run_steps(3);
    {
        let app = h.state_mut();
        app.doc = crate::doc::Document::new(shallow_pond(), None, 41);
        app.map_cache.invalidate_all();
        app.view3d.invalidate_all();
        app.tools = crate::tools::ToolState::default();
        app.tools.select(Tool::Cover);
        app.tools.filter.only_on = Some(vec![Match::Water]);
    }
    // Snow, white, painted where the water is; the map's water hidden to
    // see it.
    let snow = h.state().doc.world.registry.covers.iter().position(|c| c.name == "Snow").unwrap() as u16 + 1;
    h.state_mut().maps.values_mut().next().unwrap().show_water = false;
    h.run_steps(3);
    let brush = massif_core::Brush { radius: 90.0, strength: 1.0, profile: massif_core::Profile::Constant, ..h.state().tools.stroke_brush() };
    // Before: water judged by the layers' rounded height, the shallow
    // ring left bare (for the eye, then undone).
    if snapshot_dir().is_some() {
        let mut old = (**brush.filter.as_ref().unwrap()).clone();
        old.layered = false;
        let before = massif_core::Brush { filter: Some(std::sync::Arc::new(old)), ..brush.clone() };
        let app = h.state_mut();
        app.doc.history.begin("cover", 0);
        massif_core::ops::paint_cover(&mut app.doc.history.edit(&mut app.doc.world, 0), &before, 0.0, 0.0, snow, 1);
        app.doc.commit();
        app.map_cache.invalidate_all();
        app.view3d.invalidate_all();
        look(&mut h, 0.0, 0.0, 3.0);
        h.run_steps(10);
        save(&mut h, "shallow-pond-before", 1.0);
        let app = h.state_mut();
        app.doc.undo();
        app.map_cache.invalidate_all();
        app.view3d.invalidate_all();
    }
    {
        let app = h.state_mut();
        app.doc.history.begin("cover", 0);
        massif_core::ops::paint_cover(&mut app.doc.history.edit(&mut app.doc.world, 0), &brush, 0.0, 0.0, snow, 1);
        app.doc.commit();
        app.map_cache.invalidate_all();
        app.view3d.invalidate_all();
    }
    let cover = |h: &Harness<'_, MassifApp>, x: i32| h.state().doc.world.dims[0].ground().view(massif_core::TilePos::containing(x, 0)).unwrap().cover.get(local_index(x, 0));
    assert_eq!([10, 40, 70].map(|x| cover(&h, x)), [snow, snow, 0], "painted on the shallow water, not the shore");
    look(&mut h, 0.0, 0.0, 3.0);
    h.run_steps(10);
    save(&mut h, "shallow-pond-after", 1.0);
}

// ------------------------------------------------------ digging into the sea --

/// Icon and Jack: lowering the land into the sea left a dry pit walled by
/// banks at the sea's level. The sea now runs into the land lowered under
/// its level beside it: the 2D map and the 3D view show the sea widened,
/// no wall. With MASSIF_SNAPSHOT_DIR, the app after the dig.
#[test]
fn digging_into_the_sea_widens_it() {
    let mut w = massif_core::World::new(massif_core::world::WorldMeta::default());
    let sea = w.meta.sea_level as i16;
    let (grass, sand) = (w.registry.terrain_by_name("Grass").unwrap().0, w.registry.terrain_by_name("Sand").unwrap().0);
    for z in -1..1 {
        for x in -1..1 {
            // The sea west, its bed at 50 of sand; grass at 70 east, the
            // sea's level kept under it.
            let (h, t) = if x < 0 { (50.0, sand) } else { (70.0, grass) };
            w.dims[0].ground_mut().insert(massif_core::TilePos::new(x, z), massif_core::tile::Tile::ground(h, t, sea));
        }
    }
    let mut h = harness_with(ThemeChoice::Dark, 1.0);
    h.run_steps(3);
    {
        let app = h.state_mut();
        app.doc = crate::doc::Document::new(w, None, 41);
        app.tools = crate::tools::ToolState::default();
        app.tools.select(Tool::Raise);
        let brush = massif_core::Brush { radius: 24.0, strength: 1.0, profile: massif_core::Profile::Constant, ..app.tools.stroke_brush() };
        app.doc.history.begin("lower", 0);
        for z in [-30.0, 0.0, 30.0] {
            massif_core::ops::raise(&mut app.doc.history.edit(&mut app.doc.world, 0), &brush, 10.0, z, -25.0, massif_core::ops::Surface::Top);
        }
        app.doc.commit();
        app.map_cache.invalidate_all();
        app.view3d.invalidate_all();
    }
    look(&mut h, 0.0, 0.0, 3.0);
    h.run_steps(10);
    save(&mut h, "sea-dig", 1.0);
    let dim = &h.state().doc.world.dims[0];
    for x in 0..30 {
        assert_eq!(massif_core::ops::water_at(dim, x, 0), Some(sea), "the sea over {x}");
    }
}
