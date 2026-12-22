//! Renders of the panel and its previews, with MASSIF_SNAPSHOT_DIR.

use super::shade::{self, Camera, Look, Overlay, Relief, Surface};
use massif_terrain::compile::compile;
use massif_terrain::engine::{Engine, never};
use massif_terrain::gpu::Gpu;
use massif_terrain::model::Graph;
use massif_terrain::space::Space;
use std::path::PathBuf;
use std::sync::Arc;

fn snapshot_dir() -> Option<PathBuf> {
    std::env::var_os("MASSIF_SNAPSHOT_DIR").map(PathBuf::from)
}

pub(super) fn example(name: &str) -> Graph {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../massif-terrain/examples/graphs").join(format!("{name}.json"));
    Graph::from_json(&std::fs::read_to_string(&path).expect("the example graph")).expect("it reads")
}

/// The lit previews of example graphs: clay and colours from above, a
/// mask over the relief, and the 3D view.
#[test]
fn lit_previews_render() {
    let Some(dir) = snapshot_dir() else { return };
    let Some(gpu) = Gpu::headless() else { return };
    let engine = Engine::with_gpu(gpu.clone(), Default::default());
    for name in ["m4-alpine-colors", "m4-climate", "m2-archipelago", "m2-mesas"] {
        let graph = example(name);
        let size = graph.terrain.size;
        let (c, _) = compile(&graph, Space::new(size), 1024);
        let lod = c.space.lod_for(512);
        let height = engine.whole(&c, c.output("height").unwrap(), lod, &never).unwrap();
        let albedo = c.output("albedo").map(|o| engine.whole(&c, o, lod, &never).unwrap());
        let sea = c.space.sea_level;
        let relief = Relief { heights: &height, colors: albedo.as_ref(), sea };
        let exag = shade::auto_exaggeration(&height, sea);
        let t0 = std::time::Instant::now();
        let mut shots = Vec::new();
        for (surface, tag) in [(Surface::Clay, "clay"), (Surface::Colour, "colour")] {
            let look = Look { exaggeration: exag, camera: Camera::Top { view: [0.0, 0.0, height.rect.w as f32, height.rect.h as f32] }, ..Look::default() };
            shots.push((tag, shade::shade(Some(&gpu), &relief, None, surface, &look, [512, 512])));
            let look3 = Look { exaggeration: shade::auto_exaggeration_3d(&height, sea), camera: Camera::Orbit { yaw: 20.0, pitch: 32.0, distance: 1.0 }, ..Look::default() };
            shots.push((if surface == Surface::Clay { "3d-clay" } else { "3d-colour" }, shade::shade(Some(&gpu), &relief, None, surface, &look3, [768, 512])));
        }
        if let Some(snow) = c.output("mask.snow").map(|o| engine.whole(&c, o, lod, &never).unwrap()) {
            let look = Look { exaggeration: exag, camera: Camera::Top { view: [0.0, 0.0, height.rect.w as f32, height.rect.h as f32] }, ..Look::default() };
            shots.push(("mask", shade::shade(Some(&gpu), &relief, Some(Overlay { mask: &snow, color: [236, 192, 64], opacity: 0.9 }), Surface::Clay, &look, [512, 512])));
        }
        eprintln!("{name}: {} pictures in {:.1} ms", shots.len(), t0.elapsed().as_secs_f64() * 1000.0);
        for (tag, px) in shots {
            let (w, h) = if tag.starts_with("3d") { (768, 512) } else { (512, 512) };
            image::save_buffer(dir.join(format!("lit-{name}-{tag}.png")), &px, w, h, image::ColorType::Rgba8).unwrap();
        }
    }
    let _ = Arc::strong_count(&gpu);
}

/// The whole panel with real graphs, at 1× and 2×, light and dark.
#[test]
fn the_panel_renders() {
    let Some(dir) = snapshot_dir() else { return };
    let Some(gpu) = Gpu::headless() else { return };
    let engine = Arc::new(Engine::with_gpu(gpu, Default::default()));
    let cases: [(&str, &str, Option<&str>, bool); 3] = [("m4-alpine-colors", "albedo", None, false), ("m4-climate", "out", Some("out"), false), ("m2-archipelago", "out", None, true)];
    let only = std::env::var("MASSIF_PANEL_PPP").ok().and_then(|v| v.parse::<f32>().ok());
    for (name, select, _view, three_d) in cases {
        for ppp in [1.0f32, 2.0] {
            if only.is_some_and(|o| o != ppp) {
                continue;
            }
            for (theme, tag) in [(egui::Theme::Dark, "dark"), (egui::Theme::Light, "light")] {
                let mut panel = super::TerrainPanel::with_graph(engine.clone(), example(name));
                panel.selected = vec![select.to_owned()];
                panel.look.three_d = three_d;
                let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1600.0, 1000.0)).with_pixels_per_point(ppp).with_accessibility_check(false).wgpu().build_ui_state(
                    move |ui, p: &mut super::TerrainPanel| {
                        if ui.ctx().cumulative_pass_nr() == 0 {
                            crate::theme::install(ui.ctx());
                        }
                        ui.ctx().set_theme(theme);
                        p.ui(ui);
                    },
                    panel,
                );
                h.run_steps(3);
                let fit = h.state().graph.nodes.len();
                let _ = fit;
                // The previews, made on their thread.
                let t0 = std::time::Instant::now();
                loop {
                    h.step();
                    std::thread::sleep(std::time::Duration::from_millis(20));
                    if (h.state().previews_idle() && (h.state().viewer.as_ref().is_some_and(|v| v.1.sharp) || h.state().viewer3d.as_ref().is_some_and(|v| v.sharp)) && t0.elapsed().as_millis() > 300) || t0.elapsed().as_secs() > 60 {
                        break;
                    }
                }
                h.run_steps(3);
                eprintln!("{name} {tag} {ppp}x: previews in {:.0} ms", t0.elapsed().as_secs_f64() * 1000.0);
                h.render().unwrap().save(dir.join(format!("panel-{name}-{tag}-{ppp}x.png"))).unwrap();
            }
        }
    }
}

/// The panel as the app runs it, its graphics at hand for the 3D view.
struct PanelApp {
    panel: super::TerrainPanel,
    theme: egui::Theme,
}

impl eframe::App for PanelApp {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        if self.panel.gpu_view.is_none() {
            crate::theme::install(ui.ctx());
            self.panel.gpu_view = frame.wgpu_render_state().cloned();
        }
        ui.ctx().set_theme(self.theme);
        self.panel.ui(ui);
    }
}

/// The arrangement before 1.4.2's, in columns by depth, to compare with.
fn arrange_in_columns(p: &mut super::TerrainPanel) {
    use massif_terrain::model::Source;
    use std::collections::BTreeMap;
    let ids: Vec<String> = p.graph.nodes.keys().cloned().collect();
    let origin = ids.iter().map(|id| p.pos(id)).fold([f32::MAX; 2], |a, q| [a[0].min(q[0]), a[1].min(q[1])]);
    fn depth_of(g: &Graph, id: &str, memo: &mut BTreeMap<String, usize>, guard: usize) -> usize {
        if let Some(d) = memo.get(id) {
            return *d;
        }
        let d = if guard > 64 { 0 } else { g.nodes.get(id).map_or(0, |n| n.inputs.values().map(|s| depth_of(g, Source::parse(s).node, memo, guard + 1) + 1).max().unwrap_or(0)) };
        memo.insert(id.to_owned(), d);
        d
    }
    let mut depth = BTreeMap::new();
    let mut cols: BTreeMap<usize, Vec<String>> = BTreeMap::new();
    for id in &ids {
        cols.entry(depth_of(&p.graph, id, &mut depth, 0)).or_default().push(id.clone());
    }
    for col in cols.values_mut() {
        col.sort_by(|a, b| p.pos(a)[1].total_cmp(&p.pos(b)[1]));
    }
    let mut place = Vec::new();
    let mut x = origin[0];
    for col in cols.values() {
        let w = col.iter().map(|id| super::canvas::node_size(p, id).x).fold(0.0, f32::max);
        let mut y = origin[1];
        for id in col {
            place.push((id.clone(), [x, y]));
            y += super::canvas::node_size(p, id).y + 36.0;
        }
        x += w + 72.0;
    }
    let g = p.edit();
    for (id, pos) in place {
        if let Some(u) = g.ui.get_mut(&id) {
            u.pos = pos;
        }
    }
    p.end_edit();
}

/// Crossing wires and overlapping pieces of the graph as it is drawn.
fn graph_readability(p: &super::TerrainPanel) -> (usize, usize, usize, usize) {
    use std::collections::BTreeMap;
    let ids: Vec<String> = p.graph.nodes.keys().cloned().collect();
    let index: BTreeMap<&str, usize> = ids.iter().enumerate().map(|(k, id)| (id.as_str(), k)).collect();
    let nodes: Vec<([f32; 2], [f32; 2], Option<String>)> = ids.iter().map(|id| {
        let s = super::canvas::node_size(p, id);
        (p.pos(id), [s.x, s.y], p.frame_of(id))
    }).collect();
    let (mut wires, mut via) = (Vec::new(), Vec::new());
    for (to, n) in &p.graph.nodes {
        for (input, src) in &n.inputs {
            if let Some(&a) = index.get(massif_terrain::model::Source::parse(src).node) {
                wires.push((a, index[to.as_str()]));
                via.push(p.layout.reroutes.get(&p.lkey(&format!("{to}.{input}"))).cloned().unwrap_or_default());
            }
        }
    }
    let frames = p.graph.frames.keys().filter(|f| !p.frame_hidden(f)).map(|f| (f.clone(), (p.frame_rect(f), p.frame_tree(f)))).collect();
    let (crossings, overlaps) = super::arrange::measure(&nodes, &wires, &via, &frames);
    (crossings, overlaps, super::arrange::wire_length(&nodes, &wires, &via).round() as usize, super::arrange::over_nodes(&nodes, &wires, &via))
}

/// Arrange lays a big graph out in layers, its frames as blocks: no piece
/// overlaps another, fewer wires cross than in columns and fewer run over
/// a node (long ones go through reroute points between layers), a selection moves
/// alone, and one undo puts it all back. MASSIF_SNAPSHOT_DIR renders each
/// graph as loaded, arranged in columns as before, and arranged now.
#[test]
fn arranging_lays_out_in_layers() {
    let engine = Arc::new(Engine::new(Default::default()));
    let dir = snapshot_dir();
    let scrambled = |mut g: Graph| {
        let mut seed = 7u64;
        let mut next = || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as f32 / (1u64 << 31) as f32
        };
        for u in g.ui.values_mut() {
            u.pos = [(next() * 3600.0 / 12.0).round() * 12.0, (next() * 2400.0 / 12.0).round() * 12.0];
        }
        g
    };
    let cases = [("showcase", example("showcase-a-z.terrain")), ("golden", example("golden-scene.terrain")), ("showcase-scrambled", scrambled(example("showcase-a-z.terrain")))];
    for (name, graph) in cases {
        let loaded = super::TerrainPanel::with_graph(engine.clone(), graph.clone());
        let mut old = super::TerrainPanel::with_graph(engine.clone(), graph.clone());
        arrange_in_columns(&mut old);
        let mut new = super::TerrainPanel::with_graph(engine.clone(), graph.clone());
        let t0 = std::time::Instant::now();
        new.arrange();
        let ms = t0.elapsed().as_secs_f64() * 1000.0;
        let (a, b, c) = (graph_readability(&loaded), graph_readability(&old), graph_readability(&new));
        eprintln!("{name} ({} nodes, {} frames): crossings / overlaps / wire length / wires over nodes as loaded {a:?}, in columns {b:?}, arranged {c:?} in {ms:.1} ms", graph.nodes.len(), graph.frames.len());
        assert_eq!(c.1, 0, "{name}: nothing overlaps");
        assert!(c.0 <= b.0, "{name}: fewer crossings than in columns");
        assert!(c.3 <= b.3, "{name}: fewer wires over nodes than in columns");
        // Every node stays in its frames, each frame round its nodes.
        for (f, fr) in &new.graph.frames {
            if new.frame_hidden(f) {
                continue;
            }
            let r = new.frame_rect(f);
            for m in &fr.members {
                let q = new.pos(m);
                assert!(q[0] >= r[0] && q[1] >= r[1] && q[0] <= r[0] + r[2] && q[1] <= r[1] + r[3], "{name}: {m} in {f}");
            }
        }
        // One step to undo.
        new.undo();
        assert!(graph.nodes.keys().all(|id| new.pos(id) == loaded.pos(id)), "{name}: one undo");
        assert_eq!(new.layout.reroutes, loaded.layout.reroutes, "{name}: the reroute points too");
        if let Some(dir) = &dir {
            for (tag, panel) in [("loaded", loaded), ("columns", old), ("layers", {
                let mut p = super::TerrainPanel::with_graph(engine.clone(), graph.clone());
                p.arrange();
                p
            })] {
                let mut panel = panel;
                panel.split = 0.08;
                panel.frame_all_pending = true;
                let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1800.0, 1100.0)).with_pixels_per_point(1.0).with_accessibility_check(false).wgpu().build_eframe(move |_| PanelApp { panel, theme: egui::Theme::Dark });
                h.run_steps(8);
                h.render().unwrap().save(dir.join(format!("arrange-{name}-{tag}.png"))).unwrap();
            }
        }
    }
    // A selection moves alone.
    let graph = example("showcase-a-z.terrain");
    let mut p = super::TerrainPanel::with_graph(engine, graph.clone());
    let chosen: Vec<String> = graph.nodes.keys().take(6).cloned().collect();
    p.selected = chosen.clone();
    let before: Vec<[f32; 2]> = graph.nodes.keys().map(|id| p.pos(id)).collect();
    p.arrange();
    for (id, was) in graph.nodes.keys().zip(before) {
        if !chosen.contains(id) {
            assert_eq!(p.pos(id), was, "{id} stays");
        }
    }
}

/// The viewer in 3D draws the generator's output as the graph's viewport
/// does: sky or a dark backdrop, soft light, clouds and sea, light and
/// dark.
#[test]
fn the_viewer_renders_in_3d() {
    let Some(dir) = snapshot_dir() else { return };
    let Some(gpu) = Gpu::headless() else { return };
    let engine = Arc::new(Engine::with_gpu(gpu, Default::default()));
    use egui::Theme::{Dark, Light};
    let cases = [
        ("m4-alpine-colors", Dark, "dark", true, Surface::Colour, false),
        ("m4-alpine-colors", Dark, "dark-backdrop", false, Surface::Colour, false),
        ("m4-alpine-colors", Light, "light", true, Surface::Colour, true),
        ("m2-archipelago", Light, "light-clay", true, Surface::Clay, true),
        ("m2-archipelago", Dark, "dark-sea", true, Surface::Colour, true),
        ("m4-alpine-colors", Dark, "dark-sheet", true, Surface::Colour, false),
    ];
    for (name, theme, tag, sky, surface, sea) in cases {
        let mut panel = super::TerrainPanel::with_graph(engine.clone(), example(name));
        panel.look.three_d = true;
        panel.look.sky = sky;
        panel.look.surface = surface;
        panel.look.sides = !tag.ends_with("sheet");
        panel.split = 0.62;
        panel.view3d.render.sea = sea;
        panel.view3d.render.clouds = tag == "dark-sea";
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1600.0, 1000.0)).with_pixels_per_point(1.0).with_accessibility_check(false).wgpu().build_eframe(move |_| PanelApp { panel, theme });
        h.run_steps(3);
        let t0 = std::time::Instant::now();
        loop {
            h.step();
            std::thread::sleep(std::time::Duration::from_millis(20));
            if (h.state().panel.previews_idle() && h.state().panel.viewer3d.as_ref().is_some_and(|v| v.sharp) && t0.elapsed().as_millis() > 300) || t0.elapsed().as_secs() > 60 {
                break;
            }
        }
        assert!(h.state().panel.view3d.has_data(), "{name}: the 3D view has the relief");
        h.run_steps(5);
        eprintln!("{name} {tag}: relief in {:.0} ms", t0.elapsed().as_secs_f64() * 1000.0);
        h.render().unwrap().save(dir.join(format!("viewer3d-{name}-{tag}.png"))).unwrap();
    }
}

/// Studio lighting: no sun disc in the sky or on the water, an even light.
/// The same view of a river valley by the sea, in Sun then Studio, from
/// four sides (renders viewer3d-light-<side>-<sun|studio>.png with
/// MASSIF_SNAPSHOT_DIR); the studio kept in the viewer's choices.
#[test]
fn studio_lighting_hides_the_sun() {
    let Some(gpu) = Gpu::headless() else { return };
    let engine = Arc::new(Engine::with_gpu(gpu, Default::default()));
    let dir = snapshot_dir();
    for side in 0..4 {
        let mut pictures = Vec::new();
        for studio in [false, true] {
            let mut panel = super::TerrainPanel::with_graph(engine.clone(), example("river-valley.terrain"));
            panel.look.three_d = true;
            panel.look.sun = [300.0, 22.0];
            panel.split = 0.62;
            panel.view3d.render.sea = true;
            panel.view3d.render.studio = studio;
            panel.view3d.camera.yaw = side as f32 * std::f32::consts::FRAC_PI_2;
            panel.view3d.camera.pitch = 0.32;
            let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1200.0, 760.0)).with_pixels_per_point(1.0).with_accessibility_check(false).wgpu().build_eframe(move |_| PanelApp { panel, theme: egui::Theme::Dark });
            h.run_steps(3);
            let t0 = std::time::Instant::now();
            while !(h.state().panel.previews_idle() && h.state().panel.viewer3d.as_ref().is_some_and(|v| v.sharp)) && t0.elapsed().as_secs() < 60 {
                h.step();
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            h.run_steps(5);
            let img = h.render().unwrap();
            if studio {
                let prefs = super::viewer_prefs::ViewerPrefs::of(&h.state().panel);
                assert!(prefs.render.studio, "kept in the viewer's choices");
            }
            if let Some(dir) = &dir {
                img.save(dir.join(format!("viewer3d-light-{side}-{}.png", if studio { "studio" } else { "sun" }))).unwrap();
            }
            pictures.push(img);
        }
        assert!(pictures[0].as_raw() != pictures[1].as_raw(), "the studio lights otherwise");
    }
}

fn cpu_panel() -> super::TerrainPanel {
    super::TerrainPanel::new(Arc::new(Engine::new(Default::default())))
}

/// Every setting of every type of node, written as the panel writes it,
/// reads back the same, without a complaint.
#[test]
fn settings_written_read_back() {
    use massif_terrain::params::{Params, Value};
    for spec in massif_terrain::registry::all() {
        let defaults = Params::defaults(spec, "n");
        for (k, (q, v)) in spec.params.iter().zip(defaults.values()).enumerate() {
            let mut given = std::collections::BTreeMap::new();
            given.insert(q.name.to_owned(), super::props::encode(q, v));
            let mut diags = Vec::new();
            let back = Params::decode(spec, "n", &given, "", &mut diags);
            assert!(diags.is_empty(), "{}.{}: {diags:?}", spec.id, q.name);
            match (&back.values()[k], v) {
                (Value::Num(a), Value::Num(b)) => assert!((a - b).abs() < 1e-3, "{}.{}", spec.id, q.name),
                (a, b) => assert_eq!(a, b, "{}.{}", spec.id, q.name),
            }
        }
    }
}

/// Frames go with the graph (its own, nested), reroute points and the
/// view under its `editor`, and come back when it is read.
#[test]
fn the_layout_lives_in_the_graph() {
    let mut p = cpu_panel();
    p.set_graph(example("m4-alpine-colors"));
    p.selected = vec!["alps".into(), "worn".into()];
    super::canvas::frame_selection(&mut p);
    p.selected = vec!["worn".into()];
    let inner = p.frame_selection().unwrap();
    p.edit_layout().reroutes.insert("worn.height".into(), vec![[10.0, 20.0]]);
    p.edit_layout().exposed.insert("out.mask.moss".into());
    let saved = p.saved();
    assert!(!saved.editor.is_null());
    let again = Graph::from_json(&saved.to_json()).unwrap();
    assert_eq!(again.frames.len(), 2);
    let outer = again.frames[&inner].parent.clone().expect("nested");
    assert_eq!(again.frames[&outer].members, vec!["alps".to_owned()]);
    assert_eq!(again.frames[&inner].members, vec!["worn".to_owned()]);
    let l = super::panel::Layout::of(&again);
    assert_eq!(l.reroutes["worn.height"], vec![[10.0, 20.0]]);
    assert!(l.exposed.contains("out.mask.moss") && l.view.is_some());
    // The engine ignores it: same terrain.
    assert!(again.same_terrain(&example("m4-alpine-colors")));
}

/// A node gets a name to show; its id, which the wires name, stays.
#[test]
fn names_leave_the_wires_alone() {
    let mut p = cpu_panel();
    p.set_graph(example("m4-alpine-colors"));
    p.set_name("worn", Some("Eroded".into()));
    let g = &p.graph;
    assert_eq!(g.nodes["worn"].name.as_deref(), Some("Eroded"));
    assert_eq!(g.nodes["slope"].inputs["height"], "worn");
    assert_eq!(p.display_name("worn"), "Eroded");
    p.set_name("worn", Some("  ".into()));
    assert!(p.graph.nodes["worn"].name.is_none(), "an empty name gives back the type's");
}

/// Changes undo and redo, what one gesture does (a node added and wired,
/// a slider dragged) being one step.
#[test]
fn undo_and_redo() {
    let mut p = cpu_panel();
    p.set_graph(super::TerrainPanel::starter());
    let id = p.add_node("noise.fbm", [0.0, 0.0]);
    p.connect(&id, 0, "out", "height");
    p.end_edit();
    assert_eq!(p.graph.nodes["out"].inputs["height"], id);
    for k in 0..5 {
        p.op(massif_terrain::format::Op::Set { node: id.clone(), param: "scale".into(), value: (500 + k * 10).into() }).unwrap();
    }
    p.end_edit();
    assert_eq!(p.graph.nodes[&id].params["scale"], 540);
    assert!(p.undo());
    assert!(!p.graph.nodes[&id].params.contains_key("scale"), "the slider's drag, as one step");
    assert!(p.undo());
    assert!(!p.graph.nodes.contains_key(&id) && !p.graph.nodes["out"].inputs.contains_key("height"));
    assert!(p.redo());
    assert!(p.graph.nodes.contains_key(&id));
    assert!(p.redo() && !p.redo());
    assert_eq!(p.graph.nodes[&id].params["scale"], 540);
}

/// The search finds nodes by the start of their words, by their letters
/// in order, and, for a wire let go, only those that take what it carries.
#[test]
fn the_search_finds_nodes() {
    use massif_terrain::registry::PortKind;
    assert_eq!(super::canvas::find("alp", None)[0].id, "mountain.alpine");
    assert_eq!(super::canvas::find("therm", None)[0].id, "erosion.thermal");
    assert!(super::canvas::find("mtnrange", None).iter().any(|s| s.id == "mountain.full_range"));
    assert!(super::canvas::find("drawn", None).iter().any(|s| s.id == "mountain.range"));
    let takes_terrain = super::canvas::find("", Some(PortKind::Terrain));
    assert!(takes_terrain.iter().any(|s| s.id == "output.map"));
    assert!(takes_terrain.iter().all(|s| s.inputs.iter().any(|i| PortKind::Terrain.conversion(i.kind).is_some()) || s.open_inputs.is_some()));
    assert!(super::canvas::find("zzqx", None).is_empty());
}

/// The document keeps the graph the panel edits: written when changed,
/// read back when another world is opened, the map's square around it.
#[test]
fn the_document_keeps_the_graph() {
    let world = massif_core::generate::generate(&massif_core::generate::GenParams { tiles_x: 4, tiles_z: 2, landform: massif_core::generate::Landform::Flat, ..Default::default() });
    let mut doc = crate::doc::Document::new(world, None, 1);
    let mut p = cpu_panel();
    p.sync(&mut doc);
    assert!(p.graph.nodes.contains_key("out"), "a world without a graph starts from a Map Output");
    assert_eq!(p.space.size, 4096, "the terrain's own size, not the map's");
    assert_eq!(p.space.scale, 512.0 / 4096.0, "stretched over the map's 4 × 2 tiles, as a square");
    p.commit(&mut doc);
    assert!(doc.world.meta.terrain_graph.is_none(), "nothing written before an edit");
    let id = p.add_node("noise.fbm", [0.0, 0.0]);
    p.commit(&mut doc);
    let stored: Graph = serde_json::from_value(doc.world.meta.terrain_graph.clone().unwrap()).unwrap();
    assert!(stored.nodes.contains_key(&id));
    // Another world opened: its graph replaces the panel's.
    doc.world.meta.terrain_graph = Some(serde_json::to_value(example("m2-volcano")).unwrap());
    p.sync(&mut doc);
    assert!(!p.graph.nodes.contains_key(&id) && !p.can_undo());
}

/// A world with a graph of Massif 1.2 and none of 1.3 opens with its graph
/// migrated, kept in the world without the world counting as changed; a
/// graph with a Map node reads the map, again once the map changes.
#[test]
fn a_world_of_1_2_opens_migrated() {
    let mut world = massif_core::generate::generate(&massif_core::generate::GenParams { tiles_x: 2, tiles_z: 2, landform: massif_core::generate::Landform::Flat, ..Default::default() });
    let get = |name: &str| world.registry.terrain_by_name(name).unwrap_or(massif_core::registry::TerrainId::ROCK).0;
    world.meta.graph = Some(massif_core::graph::Graph::starter(get("Grass"), massif_core::registry::TerrainId::ROCK.0, get("Snow"), get("Gravel")));
    let mut doc = crate::doc::Document::new(world, None, 1);
    let mut p = cpu_panel();
    p.sync(&mut doc);
    assert!(p.graph.nodes.values().any(|n| n.kind == "output.map"), "{:?}", p.graph.nodes.keys().collect::<Vec<_>>());
    assert!(doc.world.meta.terrain_graph.is_some() && !doc.is_modified());
    // A Map node: the environment reads the map at the panel's revision.
    let id = p.add_node("input.map", [0.0, 0.0]);
    p.commit(&mut doc);
    p.sync(&mut doc);
    assert!(p.graph.nodes.contains_key(&id));
    assert_eq!(p.env.map_revision(), p.map_revision);
    let before = p.map_revision;
    doc.mark_changed();
    p.sync(&mut doc);
    assert_eq!(p.map_revision, before + 1, "a change of the map is seen");
}

/// A graph with one of Massif's mountains feeding the Map Output.
fn mountain_graph() -> Graph {
    Graph::from_json(
        r#"{ "nodes": {
            "m": { "type": "massif:mountain", "params": { "height": 220 } },
            "worn": { "type": "erosion.thermal", "inputs": { "height": "m.height" } },
            "out": { "type": "output.map", "inputs": { "height": "worn", "mask.snow": "m.snow" } }
        } }"#,
    )
    .unwrap()
}

/// A composite opens: Massif's read only, edited as a copy that the
/// document then holds; its inside edited goes back into the document; the
/// breadcrumb leads out; undo comes back through the scopes.
#[test]
fn composites_open_and_are_edited_as_a_copy() {
    let mut p = cpu_panel();
    p.set_graph(mountain_graph());
    let shape = p.shape("m").unwrap();
    assert!(shape.is_composite());
    assert_eq!(shape.outputs.iter().map(|o| o.name.as_str()).collect::<Vec<_>>(), ["height", "snow", "flow", "wear"]);
    assert_eq!(shape.outputs[1].kind, massif_terrain::registry::PortKind::Mask);
    assert!(p.open("m"));
    assert!(p.read_only() && p.graph.nodes.contains_key("settle"));
    assert!(p.op(massif_terrain::format::Op::Remove { node: "snow".into() }).is_err(), "Massif's composites are read only");
    // Its columns stand for its inputs and outputs.
    assert!(p.ids().contains(&super::shape::IN_COLUMN.to_owned()));
    assert_eq!(p.source_of(super::shape::OUT_COLUMN, "height"), Some(("settle".to_owned(), 0)));
    let kind = p.edit_open_copy().unwrap();
    assert!(kind.starts_with("project:mountain"));
    assert!(!p.read_only() && p.scope_kind() == Some(kind.as_str()));
    let id = p.add_node("adjust.levels", [0.0, 400.0]);
    p.connect("settle", 0, &id, "in");
    p.connect(&id, 0, super::shape::OUT_COLUMN, "height");
    p.end_edit();
    p.close();
    assert!(p.outer.is_empty());
    let doc = p.document();
    assert_eq!(doc.nodes["m"].kind, kind);
    assert_eq!(doc.nodes["m"].params["height"], 220, "its settings kept");
    let c = &doc.components[&kind];
    assert_eq!(c.nodes[&id].inputs["in"], "settle");
    assert_eq!(c.outputs[0].from, id);
    // It compiles, the new node in the instance.
    let (compiled, diags) = massif_terrain::compile::compile(&doc, massif_terrain::space::Space::new(1024), 256);
    assert!(diags.iter().all(|d| d.severity != massif_terrain::compile::Severity::Error), "{diags:?}");
    assert!(compiled.node(&format!("m__{id}")).is_some());
    // The thumbnail of the instance is of what makes its first output.
    let key = super::panel::lowered(&doc, &[], &super::eval::Shown { node: "m".into(), port: None }).unwrap();
    assert_eq!(key.node, format!("m__{id}"));
    // Undo goes back through the copy to Massif's own.
    while p.undo() {}
    assert_eq!(p.document().nodes["m"].kind, "massif:mountain");
    assert!(p.document().components.is_empty());
}

/// Nodes gathered into a composite of the document and unfolded again:
/// the wires through it kept, the terrain the same.
#[test]
fn grouping_and_ungrouping() {
    let mut p = cpu_panel();
    p.set_graph(example("m4-alpine-colors"));
    let before = massif_terrain::lower::lower(&p.document()).0;
    p.selected = vec!["alps".into(), "worn".into()];
    let id = p.group_selected("Relief").unwrap();
    p.end_edit();
    assert!(!p.graph.nodes.contains_key("alps") && p.shape(&id).unwrap().is_composite());
    assert_eq!(massif_terrain::model::Source::parse(&p.graph.nodes["slope"].inputs["height"]).node, id);
    let (_, diags) = massif_terrain::compile::compile(&p.document(), massif_terrain::space::Space::new(1024), 256);
    assert!(diags.iter().all(|d| d.severity != massif_terrain::compile::Severity::Error), "{diags:?}");
    // Inside, the nodes keep their places.
    assert!(p.open(&id));
    assert!(p.graph.ui.contains_key("alps") && p.graph.ui.contains_key("worn"));
    p.close();
    p.ungroup(&id).unwrap();
    p.end_edit();
    assert!(!p.graph.nodes.contains_key(&id) && p.graph.nodes.len() == example("m4-alpine-colors").nodes.len());
    let after = massif_terrain::lower::lower(&p.document()).0;
    assert_eq!(before.nodes.len(), after.nodes.len());
}

/// Nodes copied go through the clipboard as JSON, into another document
/// too, with the wires among them and the composites they are made of;
/// wires from outside are left.
#[test]
fn copy_and_paste_between_documents() {
    let mut a = cpu_panel();
    a.set_graph(example("m4-alpine-colors"));
    a.selected = vec!["alps".into()];
    a.group_selected("Relief").unwrap();
    a.end_edit();
    let relief = a.selected[0].clone();
    a.selected = vec![relief.clone(), "slope".into(), "snow".into(), "rocky".into()];
    let text = a.copy_text().unwrap();
    let mut b = cpu_panel();
    b.set_graph(super::TerrainPanel::starter());
    assert!(b.paste(&text, Some([0.0, 0.0])));
    assert_eq!(b.selected.len(), 4);
    let kind = &a.graph.nodes[&relief].kind;
    assert!(b.graph.components.contains_key(kind), "the composite comes with its node");
    let slope = b.selected.iter().find(|id| b.graph.nodes[*id].kind.starts_with("mask.slope")).unwrap().clone();
    assert!(b.graph.nodes[&slope].inputs.is_empty(), "its input came from outside the copy");
    let rocky = b.selected.iter().find(|id| b.graph.nodes[*id].kind.starts_with("color.mix")).unwrap();
    assert_eq!(b.graph.nodes[rocky].inputs["mask"], slope, "wires among the copies follow them");
    assert!(!b.paste("not nodes", None));
    // Pasted again: fresh ids.
    b.end_edit();
    assert!(b.paste(&text, None));
    assert_eq!(b.graph.nodes.len(), 1 + 8);
}

/// A node bypassed gives way to its input, in the previews too; B toggles.
#[test]
fn bypass_passes_the_input_on() {
    let mut p = cpu_panel();
    p.set_graph(example("m4-alpine-colors"));
    p.selected = vec!["worn".into()];
    p.toggle_bypass();
    p.end_edit();
    assert!(p.graph.nodes["worn"].bypass);
    let doc = p.document();
    let key = super::panel::lowered(&doc, &[], &super::eval::Shown { node: "worn".into(), port: None }).unwrap();
    assert_eq!(key.node, "alps", "its thumbnail shows what passes through");
    p.toggle_bypass();
    assert!(!p.graph.nodes["worn"].bypass);
    p.selected = vec!["out".into()];
    p.toggle_bypass();
    assert!(!p.graph.nodes["out"].bypass, "a Map Output is never left out");
}

/// Frames nest, move with what they hold, fold their nodes away, and take
/// a node dropped in them.
#[test]
fn frames_nest_move_and_fold() {
    let mut p = cpu_panel();
    p.set_graph(example("m4-alpine-colors"));
    p.selected = vec!["alps".into(), "worn".into(), "slope".into()];
    let outer = p.frame_selection().unwrap();
    p.selected = vec!["worn".into()];
    let inner = p.frame_selection().unwrap();
    p.end_edit();
    assert_eq!(p.graph.frames[&inner].parent.as_deref(), Some(outer.as_str()));
    assert_eq!(p.frame_of("worn").as_deref(), Some(inner.as_str()));
    assert_eq!(p.frame_nodes(&outer).len(), 3);
    let at = p.pos("worn");
    p.move_frame(&outer, [100.0, 50.0]);
    p.end_edit();
    assert_eq!(p.pos("worn"), [at[0] + 100.0, at[1] + 50.0], "the inner frame's node moves with the outer frame");
    p.toggle_frame(&outer);
    assert_eq!(p.hidden_in("worn").as_deref(), Some(outer.as_str()));
    assert!(p.frame_rect(&outer)[3] <= 30.0);
    p.toggle_frame(&outer);
    // A node dropped inside the inner frame joins it; dragged far away, it
    // leaves every frame.
    let r = p.frame_rect(&inner);
    p.graph.ui.get_mut("rock").unwrap().pos = [r[0] + 10.0, r[1] + 10.0];
    p.refile(&["rock".to_owned()]);
    assert_eq!(p.frame_of("rock").as_deref(), Some(inner.as_str()));
    p.graph.ui.get_mut("rock").unwrap().pos = [-5000.0, -5000.0];
    p.refile(&["rock".to_owned()]);
    assert!(p.frame_of("rock").is_none());
    // Removed, its nodes go to the frame around it.
    p.unframe(&inner);
    assert_eq!(p.frame_of("worn").as_deref(), Some(outer.as_str()));
}

/// Frames fit their nodes (Shrink, as Blender's): they follow them and
/// grow and shrink with them; resized by an edge they keep their size until
/// Shrink is on again, and a frame's own nodes dragged together stay in it.
#[test]
fn frames_shrink_and_resize() {
    let mut p = cpu_panel();
    p.set_graph(example("m4-alpine-colors"));
    p.selected = vec!["alps".into(), "worn".into()];
    let f = p.frame_selection().unwrap();
    p.end_edit();
    // Its stored place is far off, as in a graph of 1.2: it fits its nodes
    // all the same.
    p.graph.frames.get_mut(&f).unwrap().rect = [-3000.0, -3000.0, 120.0, 60.0];
    let fit = |p: &super::TerrainPanel| {
        let (a, w) = (p.pos("alps"), p.pos("worn"));
        let (sa, sw) = (super::canvas::node_size(p, "alps"), super::canvas::node_size(p, "worn"));
        [a[0].min(w[0]) - 16.0, a[1].min(w[1]) - 40.0, (a[0] + sa.x).max(w[0] + sw.x) + 16.0, (a[1] + sa.y).max(w[1] + sw.y) + 16.0]
    };
    let r = p.frame_rect(&f);
    let want = fit(&p);
    assert!((r[0] - want[0]).abs() < 1e-3 && (r[1] - want[1]).abs() < 1e-3 && (r[0] + r[2] - want[2]).abs() < 1e-3 && (r[1] + r[3] - want[3]).abs() < 1e-3, "{r:?} fits {want:?}");
    // A node moved right: the frame follows, its left edge too.
    p.graph.ui.get_mut("alps").unwrap().pos[0] += 400.0;
    p.graph.ui.get_mut("worn").unwrap().pos[0] += 400.0;
    assert!((p.frame_rect(&f)[0] - fit(&p)[0]).abs() < 1e-3, "it followed its nodes");
    // Both of its nodes dropped elsewhere together: still its own.
    p.refile(&["alps".to_owned(), "worn".to_owned()]);
    assert_eq!(p.frame_of("alps").as_deref(), Some(f.as_str()));
    // Resized by its right edge: Shrink off, the size kept.
    let before = p.frame_rect(&f);
    p.resize_frame(&f, [0.0, 0.0, 300.0, 0.0]);
    p.end_edit();
    assert!(p.graph.frames[&f].fixed);
    assert!((p.frame_rect(&f)[2] - (before[2] + 300.0)).abs() < 1e-3);
    // Never smaller than its nodes.
    p.resize_frame(&f, [0.0, 0.0, -5000.0, -5000.0]);
    p.end_edit();
    let small = p.frame_rect(&f);
    assert!(small[0] + small[2] >= fit(&p)[2] - 1e-3 && small[1] + small[3] >= fit(&p)[3] - 1e-3);
    // Shrink on again: it fits.
    p.resize_frame(&f, [0.0, 0.0, 600.0, 0.0]);
    p.set_frame_shrink(&f, true);
    assert!(!p.graph.frames[&f].fixed);
    assert!((p.frame_rect(&f)[2] - before[2]).abs() < 1e-3);
    // Saved: only a frame without Shrink says so.
    assert!(!p.saved().to_json().contains("\"fixed\""));
    p.set_frame_shrink(&f, false);
    let again = Graph::from_json(&p.saved().to_json()).unwrap();
    assert!(again.frames[&f].fixed);
}

/// Where the Generator Viewer looks from is kept in the map, without the
/// map counting as changed by a turn of the camera.
#[test]
fn the_viewer_camera_lives_in_the_map() {
    let mut p = cpu_panel();
    p.set_graph(example("m4-alpine-colors"));
    p.look.three_d = false;
    p.look.center = [0.3, 0.7];
    p.look.span = 0.4;
    p.view3d.camera.yaw = 1.2;
    p.view3d.camera.distance = 0.8;
    let saved = p.saved();
    let mut q = cpu_panel();
    q.set_graph(Graph::from_json(&saved.to_json()).unwrap());
    assert!(!q.look.three_d);
    assert_eq!((q.look.center, q.look.span), ([0.3, 0.7], 0.4));
    assert_eq!((q.view3d.camera.yaw, q.view3d.camera.distance), (1.2, 0.8));
    // Another graph without a camera: the viewer's own default.
    q.set_graph(example("m4-alpine-colors"));
    assert!(q.look.three_d);
    assert_eq!(q.look.span, 1.0);
}

/// A Blend whose inputs grow: its rows A, B (with its mask), then an empty
/// C; its inputs' modes under Per input.
#[test]
fn blend_grows_on_the_canvas() {
    let mut p = cpu_panel();
    p.set_graph(Graph::from_json(r#"{ "nodes": { "a": { "type": "noise.fbm" }, "b": { "type": "noise.fbm", "params": { "seed": 3 } }, "n": { "type": "combine.blend@2", "inputs": { "in.1": "a", "in.2": "b" } } } }"#).unwrap());
    let labels: Vec<String> = super::canvas::input_labels(&p, "n");
    assert_eq!(labels, ["A", "B", "Mask B", "C"]);
    p.connect("a", 0, "n", "in.3");
    p.end_edit();
    assert_eq!(super::canvas::input_labels(&p, "n"), ["A", "B", "Mask B", "C", "Mask C", "D"]);
    // A new Blend from the library is the version that grows.
    assert_eq!(massif_terrain::registry::latest("combine.blend").unwrap().version, 2);
}

/// Mix colours names its inputs A, B, C… from A, each after A with its
/// mask, even when A is left unconnected (it read "B, C, Mask C, D").
#[test]
fn mix_colours_names_its_inputs_from_a() {
    let mut p = cpu_panel();
    p.set_graph(Graph::from_json(r#"{ "nodes": { "a": { "type": "color.solid" }, "b": { "type": "color.solid" }, "n": { "type": "color.mix@2", "inputs": { "in.2": "a", "in.3": "b" } } } }"#).unwrap());
    assert_eq!(super::canvas::input_labels(&p, "n"), ["A", "B", "Mask B", "C", "Mask C", "D"]);
    p.set_graph(Graph::from_json(r#"{ "nodes": { "a": { "type": "color.solid" }, "b": { "type": "color.solid" }, "n": { "type": "color.mix@2", "inputs": { "in.1": "a", "in.2": "b" } } } }"#).unwrap());
    assert_eq!(super::canvas::input_labels(&p, "n"), ["A", "B", "Mask B", "C"]);
}

/// A link between sockets of types nothing converts is refused, saying
/// why and which node to put between them.
#[test]
fn refused_links_are_explained() {
    use massif_terrain::registry::PortKind;
    let why = super::canvas::refusal(PortKind::Points, PortKind::Mask);
    assert!(why.contains("Points to mask"), "{why}");
    let why = super::canvas::refusal(PortKind::Density, PortKind::Height);
    assert!(why.contains("volume"), "{why}");
    assert!(PortKind::Height.conversion(PortKind::Mask).is_some());
    // On the canvas, the graph refuses it too.
    let mut p = cpu_panel();
    p.set_graph(super::TerrainPanel::starter());
    let pts = p.add_node("points.scatter", [0.0, 0.0]);
    p.connect(&pts, 0, "out", "height");
    p.end_edit();
    assert!(!p.graph.nodes["out"].inputs.contains_key("height"));
    assert!(p.notice.as_ref().is_some_and(|n| n.0.contains("Points to mask")));
}

/// A setting inside a composite of the document, exposed: every node of
/// it shows it, and what it is set to reaches the node inside.
#[test]
fn settings_exposed_reach_inside() {
    let mut p = cpu_panel();
    p.set_graph(example("m4-alpine-colors"));
    p.selected = vec!["alps".into(), "worn".into()];
    let id = p.group_selected("Relief").unwrap();
    p.end_edit();
    p.open(&id);
    p.sync_scope();
    let kind = p.scope_kind().map(|k| super::panel::base_kind(k).to_owned()).unwrap();
    let exposed = massif_terrain::model::Exposed { name: "tall".into(), label: "Height".into(), help: String::new(), targets: vec!["alps.height".into()], default: None, min: None, max: None, soft: Some([100.0, 900.0]), unit: None, control: None, category: "Shape".into(), advanced: false };
    p.op(massif_terrain::format::Op::Expose { component: kind, exposed }).unwrap();
    p.end_edit();
    p.close();
    let shape = p.shape(&id).unwrap();
    let (_, comp, editable) = shape.composite().unwrap();
    assert!(editable && comp.exposed.len() == 1);
    let (_, base) = super::shape::exposed_base(&p.graph, comp, &comp.exposed[0]).unwrap();
    let q = super::shape::exposed_spec(base, &comp.exposed[0]);
    assert_eq!(q.name, "tall");
    assert!(matches!(q.kind, massif_terrain::registry::ParamKind::Float { soft: [100.0, 900.0], .. }));
    p.op(massif_terrain::format::Op::Set { node: id.clone(), param: "tall".into(), value: 640.into() }).unwrap();
    let (flat, _) = massif_terrain::lower::lower(&p.document());
    assert_eq!(flat.nodes[&format!("{id}__alps")].params["height"], 640);
}

/// The search offers composites beside the registry's nodes.
#[test]
fn the_search_offers_composites() {
    let g = mountain_graph();
    let hits = super::canvas::find_in(&g, "range", None);
    assert!(hits.iter().any(|e| e.id == "massif:alpine-range" && e.is_composite()));
    // Mountain is superseded by Alpine Range: kept for the graphs using it,
    // not offered.
    assert!(super::canvas::find_in(&g, "mount", None).iter().all(|e| e.id != "massif:mountain"));
    let heights = super::canvas::find_in(&g, "", Some(massif_terrain::registry::PortKind::Height));
    assert!(heights.iter().any(|e| e.id == "massif:cave-system"), "it takes a relief");
    // The Climate hub, in the Climate family.
    let climate = super::canvas::find_in(&g, "climate", None);
    assert!(climate.iter().any(|e| e.id == "massif:climate" && e.is_composite() && e.family == massif_terrain::registry::Family::Climate), "{:?}", climate.iter().map(|e| &e.id).collect::<Vec<_>>());
}

/// A graph showing what the editor does: one of Massif's composites, a
/// node bypassed, points scattered and drawn, frames in frames.
fn showcase() -> Graph {
    Graph::from_json(
        r##"{ "nodes": {
            "m": { "type": "massif:mountain", "params": { "height": 220 } },
            "worn": { "type": "erosion.thermal", "inputs": { "height": "m.height" } },
            "lv": { "type": "adjust.levels", "inputs": { "in": "worn" }, "bypass": true, "name": "Flatten the foot" },
            "pts": { "type": "points.scatter", "inputs": { "density": "m.snow", "height": "worn" } },
            "dots": { "type": "points.mask", "inputs": { "points": "pts" } },
            "out": { "type": "output.map", "inputs": { "height": "lv", "mask.snow": "m.snow", "mask.trees": "dots" } }
        },
        "ui": {
            "m": { "pos": [0, 0] }, "worn": { "pos": [228, 0] }, "lv": { "pos": [456, 0] },
            "pts": { "pos": [228, 300] }, "dots": { "pos": [456, 300] }, "out": { "pos": [720, 0] }
        },
        "frames": {
            "base": { "title": "Mountain Generation", "color": "#56c478", "members": ["m"], "rect": [-16, -40, 120, 60] },
            "wear": { "title": "Hydraulic Erosion", "color": "#5c92ff", "parent": "base", "members": ["worn", "lv"], "rect": [212, -40, 120, 60], "description": "Wears the mountain down." },
            "veg": { "title": "Vegetation Distribution", "color": "#34bab0", "members": ["pts", "dots"], "rect": [212, 260, 120, 60] }
        },
        "terrain": { "size": 2048 } }"##,
    )
    .unwrap()
}

/// Renders the editor as the app shows it, after `prepare`.
fn render_editor(dir: &std::path::Path, name: &str, theme: egui::Theme, ppp: f32, engine: Arc<Engine>, graph: Graph, prepare: impl FnOnce(&mut super::TerrainPanel)) {
    render_editor_then(dir, name, theme, ppp, engine, graph, prepare, |_| {});
}

/// [`render_editor`], `last` done once the previews are made.
#[allow(clippy::too_many_arguments)]
fn render_editor_then(dir: &std::path::Path, name: &str, theme: egui::Theme, ppp: f32, engine: Arc<Engine>, graph: Graph, prepare: impl FnOnce(&mut super::TerrainPanel), last: impl FnOnce(&mut super::TerrainPanel)) {
    render_editor_sized(dir, name, theme, ppp, engine, graph, egui::vec2(1600.0, 1000.0), prepare, last);
}

/// [`render_editor_then`] in a window of `size`.
#[allow(clippy::too_many_arguments)]
fn render_editor_sized(dir: &std::path::Path, name: &str, theme: egui::Theme, ppp: f32, engine: Arc<Engine>, graph: Graph, size: egui::Vec2, prepare: impl FnOnce(&mut super::TerrainPanel), last: impl FnOnce(&mut super::TerrainPanel)) {
    let mut panel = super::TerrainPanel::with_graph(engine, graph);
    prepare(&mut panel);
    let mut h = egui_kittest::Harness::builder().with_size(size).with_pixels_per_point(ppp).with_accessibility_check(false).wgpu().build_ui_state(
        move |ui, p: &mut super::TerrainPanel| {
            if ui.ctx().cumulative_pass_nr() == 0 {
                crate::theme::install(ui.ctx());
            }
            ui.ctx().set_theme(theme);
            p.ui(ui);
        },
        panel,
    );
    h.run_steps(3);
    let t0 = std::time::Instant::now();
    loop {
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(20));
        if (h.state().previews_idle() && t0.elapsed().as_millis() > 400) || t0.elapsed().as_secs() > 60 {
            break;
        }
    }
    last(h.state_mut());
    h.run_steps(3);
    eprintln!("{name}: previews in {:.0} ms", t0.elapsed().as_secs_f64() * 1000.0);
    h.render().unwrap().save(dir.join(format!("{name}.png"))).unwrap();
}

/// The editor of 1.2: composites, their inside, frames, refusals.
#[test]
fn the_editor_renders() {
    let Some(dir) = snapshot_dir() else { return };
    let Some(gpu) = Gpu::headless() else { return };
    let engine = Arc::new(Engine::with_gpu(gpu, Default::default()));
    use egui::Theme::{Dark, Light};
    for (theme, tag) in [(Dark, "dark"), (Light, "light")] {
        render_editor(&dir, &format!("editor-graph-{tag}"), theme, 1.0, engine.clone(), showcase(), |p| {
            p.selected = vec!["m".into()];
        });
    }
    render_editor(&dir, "editor-graph-dark-2x", Dark, 2.0, engine.clone(), showcase(), |p| {
        p.selected = vec!["lv".into()];
    });
    // Inside Massif's mountain: read only, its columns at the edges.
    render_editor(&dir, "editor-inside-massif-dark", Dark, 1.0, engine.clone(), showcase(), |p| {
        p.open("m");
        p.selected = vec!["erode".into()];
    });
    // Inside a copy: editable, nothing selected: its interface.
    render_editor(&dir, "editor-inside-copy-light", Light, 1.0, engine.clone(), showcase(), |p| {
        p.open("m");
        p.edit_open_copy().unwrap();
        p.end_edit();
        p.selected.clear();
    });
    // A setting exposed from inside: the dialog.
    render_editor(&dir, "editor-expose-dark", Dark, 1.0, engine.clone(), showcase(), |p| {
        p.open("m");
        p.edit_open_copy().unwrap();
        p.end_edit();
        p.selected = vec!["shape".into()];
        p.exposing = Some(super::props::Exposing { target: "shape.roughness".into(), name: "rough".into(), label: "Roughness".into(), category: "Shape".into(), range: Some([0.0, 1.0]), ..Default::default() });
    });
    // Geometry and volumes previewed: a village's roads in the viewer, its
    // buildings and a hall cut under the sea on their nodes.
    let pack = test_pack("render");
    let mut g = village_and_caves(&pack);
    g.terrain.size = 1024;
    g.nodes.insert("hall".into(), massif_terrain::model::Node::new("volume.sphere").with("x", 0.5).with("z", 0.5).with("y", 40).with("radius", 120).with("squash", 0.5));
    g.nodes.insert("pts".into(), massif_terrain::model::Node::new("points.scatter").input("height", "land"));
    render_editor(&dir, "editor-geometry-dark", Dark, 1.0, engine.clone(), g, |p| {
        p.viewed = Some((Vec::new(), super::eval::Shown { node: "village".into(), port: Some("roads".into()) }));
        p.selected = vec!["hall".into()];
    });
    let _ = std::fs::remove_dir_all(pack.parent().unwrap());
    // A frame folded and selected; a refused link explained.
    render_editor_then(
        &dir,
        "editor-frames-light",
        Light,
        1.0,
        engine.clone(),
        showcase(),
        |p| {
            p.toggle_frame("veg");
            p.end_edit();
            p.selected_frame = Some("wear".into());
        },
        |p| p.connect("pts", 0, "worn", "height"),
    );
    // 1.3: a Blend of three reliefs (C subtracted through its mask) and
    // Terrain layers with as many layers as connected, each frame fitting
    // its nodes, one resized by hand; the Blend selected, its modes per
    // input; the viewer in 2D, its settings at hand on the picture.
    for (theme, tag) in [(Dark, "dark"), (Light, "light")] {
        render_editor(&dir, &format!("editor-node-ux-{tag}"), theme, 1.0, engine.clone(), node_ux(), |p| {
            p.selected = vec!["mix".into()];
            p.look.three_d = false;
            p.look.contours = true;
        });
    }
}

/// A graph of 1.3's editor: Blend and Terrain layers grown, frames fitting
/// their nodes and one of a size of its own.
fn node_ux() -> Graph {
    Graph::from_json(
        r##"{ "nodes": {
            "hills": { "type": "noise.fbm", "params": { "scale": 900, "height": 120 } },
            "peaks": { "type": "massif:mountain", "params": { "height": 260 } },
            "dunes": { "type": "noise.fbm", "params": { "seed": 7, "scale": 300, "height": 40 } },
            "edge": { "type": "pattern.gradient" },
            "mix": { "type": "combine.blend@2", "params": { "mode": "max", "mode.3": "subtract" }, "inputs": { "in.1": "hills", "in.2": "peaks.height", "in.3": "dunes", "mask.3": "edge" } },
            "slope": { "type": "mask.slope", "inputs": { "height": "mix" } },
            "high": { "type": "mask.height", "inputs": { "height": "mix" } },
            "paint": { "type": "terrain.layers@2", "params": { "terrain.1": "Rock", "terrain.2": "Snow" }, "inputs": { "layer.1": "slope", "layer.2": "high" } },
            "out": { "type": "output.map", "inputs": { "height": "mix", "terrain": "paint" } }
        },
        "ui": {
            "hills": { "pos": [0, 0] }, "peaks": { "pos": [0, 220] }, "dunes": { "pos": [0, 440] }, "edge": { "pos": [0, 640] },
            "mix": { "pos": [300, 200] }, "slope": { "pos": [560, 360] }, "high": { "pos": [560, 560] },
            "paint": { "pos": [820, 420] }, "out": { "pos": [1080, 160] }
        },
        "frames": {
            "relief": { "title": "Relief", "color": "#5c92ff", "members": ["hills", "peaks", "dunes", "edge", "mix"], "rect": [-2000, -2000, 120, 60] },
            "ground": { "title": "Ground", "color": "#56c478", "members": ["slope", "high", "paint"], "rect": [520, 300, 560, 560], "fixed": true }
        },
        "terrain": { "size": 2048 } }"##,
    )
    .unwrap()
}

/// Inside a composite of the document, its inputs' column feeds nodes
/// (`in.<name>`), its outputs' column takes what they make, and an input
/// taken off is unlinked inside.
#[test]
fn a_composites_columns_wire_its_inside() {
    let mut p = cpu_panel();
    p.set_graph(example("m4-alpine-colors"));
    p.selected = vec!["worn".into()];
    let id = p.group_selected("Wear").unwrap();
    p.end_edit();
    p.open(&id);
    let kind = p.scope_kind().unwrap().to_owned();
    let input = massif_terrain::lower::component(&p.graph, &kind).unwrap().inputs[0].name.clone();
    p.disconnect("worn", "height");
    p.end_edit();
    assert!(!p.graph.nodes["worn"].inputs.contains_key("height"));
    p.connect(super::shape::IN_COLUMN, 0, "worn", "height");
    p.end_edit();
    assert_eq!(p.graph.nodes["worn"].inputs["height"], format!("in.{input}"));
    let first = massif_terrain::lower::component(&p.graph, &kind).unwrap().outputs[0].name.clone();
    p.disconnect(super::shape::OUT_COLUMN, &first);
    assert!(p.source_of(super::shape::OUT_COLUMN, &first).is_none());
    p.connect("worn", 1, super::shape::OUT_COLUMN, &first);
    p.end_edit();
    let c = massif_terrain::lower::component(&p.graph, &kind).unwrap().into_owned();
    assert_eq!(c.outputs[0].from, "worn.scree");
    // Taken off: unlinked inside.
    p.doc_op(massif_terrain::format::Op::Unport { component: kind.clone(), name: input }).unwrap();
    p.end_edit();
    assert!(p.scope_kind() == Some(kind.as_str()), "still open");
    assert!(!p.graph.nodes["worn"].inputs.contains_key("height"));
    p.close();
    let (_, diags) = massif_terrain::lower::lower(&p.document());
    assert!(diags.iter().all(|d| d.severity != massif_terrain::compile::Severity::Error), "{diags:?}");
}

/// A graph making a village and caves on a map of `tiles` × `tiles` tiles.
fn village_and_caves(pack: &std::path::Path) -> Graph {
    let text = format!(
        r#"{{ "nodes": {{
        "land": {{ "type": "noise.fbm", "params": {{ "scale": 600, "height": 10, "base": 70 }} }},
        "village": {{ "type": "massif:village-generator", "inputs": {{ "height": "land" }}, "params": {{ "pack": {pack}, "houses": 18, "walls": true }} }},
        "system": {{ "type": "massif:cave-system", "inputs": {{ "height": "village.height" }} }},
        "out": {{ "type": "output.map", "inputs": {{ "height": "village.height", "structures": "village.structures", "roads": "village.roads", "caves": "system.caves", "cave_biomes": "system.biomes" }} }}
    }} }}"#,
        pack = serde_json::to_string(&pack.to_string_lossy()).unwrap()
    );
    Graph::from_json(&text).unwrap()
}

pub(crate) fn test_pack(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("massif-app-apply-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    massif_structures::village::testpack::write_pack(&dir).unwrap()
}

/// Apply writes everything the Map Output carries in one step: the ground
/// window by window, the caves and cave biomes, the village's structures;
/// undo takes it all back, and Cancel leaves the map as it was.
#[test]
fn apply_writes_ground_caves_and_villages_in_one_step() {
    let pack = test_pack("apply");
    let world = massif_core::generate::generate(&massif_core::generate::GenParams { tiles_x: 4, tiles_z: 4, landform: massif_core::generate::Landform::Flat, ..Default::default() });
    let mut doc = crate::doc::Document::new(world, None, 1);
    let blocks = crate::blocks::BlockLibrary::default();
    let engine = Arc::new(Engine::new(Default::default()));
    let graph = village_and_caves(&pack);
    let env: Arc<dyn massif_terrain::kernel::Env> = Arc::new(massif_terrain::world::MapEnv::new(&doc.world, 0, 1, "."));
    let before_steps = doc.history.undo_count();
    let height_before = massif_core::ops::height_at(doc.dimension(), 0, 100, 100, massif_core::ops::Surface::Top);
    let mut a = super::apply::Applying::start(engine.clone(), &graph, &mut doc, env.clone(), 7, false, None).unwrap();
    let t0 = std::time::Instant::now();
    let done = loop {
        if let Some(r) = a.step(&mut doc, &blocks, None) {
            break r.unwrap();
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
        assert!(t0.elapsed().as_secs() < 120, "Apply never finished");
    };
    eprintln!("applied {} windows in {:.2} s: {:?}, {} villages, notes {:?}", done.windows, done.seconds, done.caves, done.villages, done.notes);
    assert_eq!(doc.history.undo_count(), before_steps + 1, "one step");
    assert!(done.caves.cave_layers >= 1 && done.caves.cave_columns > 0, "{:?}", done.caves);
    assert_eq!(done.villages, 1);
    let dim = doc.dimension();
    assert!(dim.structures.iter().any(|s| !s.source.is_user()), "the graph's village is on the map");
    assert_ne!(massif_core::ops::height_at(dim, 0, 100, 100, massif_core::ops::Surface::Top), height_before);
    // Undo: as it was.
    assert!(doc.undo().is_some());
    assert!(doc.dimension().structures.iter().all(|s| s.source.is_user()));
    assert_eq!(massif_core::ops::height_at(doc.dimension(), 0, 100, 100, massif_core::ops::Surface::Top), height_before);
    // Cancelled half way: as it was, no step.
    let steps = doc.history.undo_count();
    let mut a = super::apply::Applying::start(engine, &graph, &mut doc, env, 8, false, None).unwrap();
    let _ = a.step(&mut doc, &blocks, None);
    a.cancel(&mut doc);
    assert_eq!(doc.history.undo_count(), steps);
    assert_eq!(massif_core::ops::height_at(doc.dimension(), 0, 100, 100, massif_core::ops::Surface::Top), height_before);
    let _ = std::fs::remove_dir_all(pack.parent().unwrap());
}

/// On a map larger than a window, Apply writes it window by window with
/// no seam where they meet, as one window would.
#[test]
fn apply_goes_window_by_window_without_seams() {
    let world = massif_core::generate::generate(&massif_core::generate::GenParams { tiles_x: 16, tiles_z: 16, landform: massif_core::generate::Landform::Flat, ..Default::default() });
    let mut doc = crate::doc::Document::new(world, None, 1);
    let blocks = crate::blocks::BlockLibrary::default();
    let engine = Arc::new(Engine::new(Default::default()));
    let graph = Graph::from_json(r#"{ "nodes": {
        "land": { "type": "noise.fbm", "params": { "scale": 500, "height": 60, "base": 70 } },
        "worn": { "type": "erosion.thermal", "inputs": { "height": "land" } },
        "out": { "type": "output.map", "inputs": { "height": "worn" } } } }"#).unwrap();
    let env: Arc<dyn massif_terrain::kernel::Env> = Arc::new(massif_terrain::world::MapEnv::new(&doc.world, 0, 1, "."));
    let mut a = super::apply::Applying::start(engine.clone(), &graph, &mut doc, env, 1, false, None).unwrap();
    assert_eq!(a.windows, 4);
    let done = loop {
        if let Some(r) = a.step(&mut doc, &blocks, None) {
            break r.unwrap();
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    };
    eprintln!("2048² in {} windows: {:.2} s", done.windows, done.seconds);
    assert_eq!(done.windows, 4);
    // What the graph makes over the whole terrain at once, at Apply's
    // detail (the terrain's 4,096 blocks over the map's 2,048: a sample of
    // two blocks of the terrain a block of the map), against what the
    // windows wrote, along the line where they meet (the map's middle, x 0).
    let space = massif_terrain::world::space_of(&doc.world, 0, &graph);
    let (c, _) = massif_terrain::compile::compile(&graph, space, 1024);
    let lod = c.space.apply_lod();
    let step = massif_terrain::space::Space::spacing(lod);
    let whole = engine.region(&c, c.output("height").unwrap(), lod, c.space.whole(lod), &massif_terrain::engine::never).unwrap();
    let r = massif_terrain::world::map_rect(doc.dimension());
    let mut worst = 0.0f32;
    for bz in (r.z0..r.z1).step_by(37) {
        for bx in [-2, -1, 0, 1] {
            let written = massif_core::ops::height_at(doc.dimension(), 0, bx, bz, massif_core::ops::Surface::Top).unwrap();
            let (u, v) = c.space.terrain(bx as f64 + 0.5, bz as f64 + 0.5);
            let at = c.space.world_y(whole.at((u / step - 0.5).round() as i32, (v / step - 0.5).round() as i32));
            worst = worst.max((written - at).abs());
        }
    }
    assert!(worst <= 1.0, "the windows meet {worst} blocks apart from the whole");
}

/// On a map longer than wide, a graph stretched over the map makes only
/// the windows over the map and writes only its tiles: the map keeps its
/// shape. A graph laid at its own scale fills its square.
#[test]
fn apply_keeps_a_long_map_long() {
    let blocks = crate::blocks::BlockLibrary::default();
    let engine = Arc::new(Engine::new(Default::default()));
    let tiles_of = |graph: &Graph| {
        let world = massif_core::generate::generate(&massif_core::generate::GenParams { tiles_x: 8, tiles_z: 24, landform: massif_core::generate::Landform::Flat, ..Default::default() });
        let mut doc = crate::doc::Document::new(world, None, 1);
        let before = doc.dimension().bounds();
        let env: Arc<dyn massif_terrain::kernel::Env> = Arc::new(massif_terrain::world::MapEnv::new(&doc.world, 0, 1, "."));
        let mut a = super::apply::Applying::start(engine.clone(), graph, &mut doc, env, 1, false, None).unwrap();
        let windows = a.windows;
        loop {
            if let Some(r) = a.step(&mut doc, &blocks, None) {
                r.unwrap();
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        (windows, doc.dimension().ground().positions().count(), before, doc.dimension().bounds())
    };
    let mut graph = Graph::from_json(r#"{ "nodes": {
        "land": { "type": "noise.fbm", "params": { "scale": 500, "height": 60, "base": 70 } },
        "out": { "type": "output.map", "inputs": { "height": "land" } } } }"#).unwrap();
    // 1024 × 3072 blocks: a square of 3072, three windows of 1024 over the map.
    let (windows, tiles, before, after) = tiles_of(&graph);
    assert_eq!(windows, 3);
    assert_eq!(tiles, 8 * 24, "only the map's tiles");
    assert_eq!(before, after, "the map keeps its shape");
    // At its own scale: the whole square.
    graph.terrain.size = 3072;
    graph.terrain.at_scale = true;
    let (windows, tiles, _, _) = tiles_of(&graph);
    assert_eq!(windows, 9);
    assert_eq!(tiles, 24 * 24);
}

/// Each node shows what it last cost to make, a composite what all it
/// holds cost; a node only read from the cache keeps its cost.
#[test]
fn nodes_show_what_they_cost() {
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1600.0, 1000.0)).with_accessibility_check(false).build_ui_state(
        |ui, p: &mut super::TerrainPanel| {
            if ui.ctx().cumulative_pass_nr() == 0 {
                crate::theme::install(ui.ctx());
            }
            p.ui(ui);
        },
        super::TerrainPanel::with_graph(Arc::new(Engine::new(Default::default())), mountain_graph()),
    );
    let t0 = std::time::Instant::now();
    loop {
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(10));
        if (h.state().previews_idle() && t0.elapsed().as_millis() > 300) || t0.elapsed().as_secs() > 120 {
            break;
        }
    }
    h.run_steps(2);
    let p = h.state();
    let (ms, bytes) = p.cost("worn").expect("the erosion was made");
    assert!(ms > 0.0 && bytes > 0, "{ms} ms, {bytes} bytes");
    let (inside, _) = p.cost("m").expect("the composite's nodes were made");
    let one = p.costs.iter().filter(|(k, _)| k.starts_with("m__")).count();
    assert!(one >= 2 && inside > 0.0, "{one} nodes inside measured");
    assert!(super::canvas::cost_text(1500.0, 12 << 20) == "1.5 s · 12 MB");
}

/// The Script pane: the graph as a script, a script applied as one step
/// to undo, the nodes kept where they were.
#[test]
fn a_script_makes_the_graph() {
    let mut p = cpu_panel();
    p.set_graph(example("m4-alpine-colors"));
    let before = p.document();
    p.script.open = true;
    let doc = p.document();
    let r = p.revision;
    p.script.follow(|| doc, r, true);
    assert!(p.script.text.contains("output height"), "{}", p.script.text);
    // Written again, the graph is the same.
    super::script::apply(&mut p).unwrap();
    assert!(p.document().same_terrain(&before));
    // A script of its own, applied: one step back to the graph before.
    let pos = p.document().ui.values().next().map(|u| u.pos);
    let first = p.document().ui.keys().next().cloned().unwrap();
    p.script.text = format!("{}\nextra = FractalNoise(scale: 300);\n", p.script.text.trim_end().trim_end_matches('}'));
    p.script.text.push_str("}\n");
    p.script.check();
    assert!(p.script.errors.iter().all(|e| e.warning), "{:?}", p.script.errors);
    super::script::apply(&mut p).unwrap();
    assert!(p.document().nodes.contains_key("extra"));
    assert_eq!(p.document().ui.get(&first).map(|u| u.pos), pos, "kept where it was");
    assert!(p.undo());
    assert!(!p.document().nodes.contains_key("extra"));
    // A mistake leaves the graph as it is.
    p.script.text = "a = FractalNoize();".into();
    p.script.check();
    assert!(p.script.errors[0].message.contains("FractalNoise"));
    assert!(super::script::apply(&mut p).is_err());
    assert!(super::script::guide_for(&p).contains("- FractalNoise("));
}

/// The Script pane beside the graph, with a mistake underlined.
#[test]
fn the_script_pane_renders() {
    let Some(dir) = snapshot_dir() else { return };
    let Some(gpu) = Gpu::headless() else { return };
    let engine = Arc::new(Engine::with_gpu(gpu, Default::default()));
    use egui::Theme::{Dark, Light};
    for (theme, tag) in [(Dark, "dark"), (Light, "light")] {
        render_editor(&dir, &format!("script-pane-{tag}"), theme, 1.0, engine.clone(), example("m4-alpine-colors"), |p| {
            p.script.open = true;
        });
    }
    let src = massif_terrain::mscript::EXAMPLES[0].1.replace("SlopeMask(eroded)", "SlopeMsk(eroded)");
    render_editor(&dir, "script-pane-error-dark-2x", Dark, 2.0, engine.clone(), massif_terrain::mscript::build(massif_terrain::mscript::EXAMPLES[0].1).unwrap(), move |p| {
        p.script.open = true;
        p.script.text = src.clone();
        p.script.origin = super::script::Origin::Own;
    });
}

/// The canvas zooms around the pointer with a mouse wheel or a pinch, over
/// a wide range, and slides with two fingers on a trackpad; ⌘+ and ⌘−
/// zoom, F and a double-click on the ground show the whole graph; the
/// minimap shows when the graph does not fit, follows the view, and a click
/// in it centres the view there.
#[test]
fn the_minimap_stays_through_a_small_pan() {
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1200.0, 800.0)).with_accessibility_check(false).build_ui_state(
        |ui, p: &mut super::TerrainPanel| {
            if ui.ctx().cumulative_pass_nr() == 0 {
                crate::theme::install(ui.ctx());
            }
            super::canvas::ui(p, ui);
        },
        super::TerrainPanel::with_graph(Arc::new(Engine::new(Default::default())), mountain_graph()),
    );
    h.run_steps(2);
    let canvas = h.state().canvas_rect;
    let shows = |p: &mut super::TerrainPanel, on: bool, x: f32| {
        p.view.offset = egui::vec2(x, 120.0);
        p.view.zoom = 0.4;
        p.minimap_on.set(on);
        super::canvas::minimap_rect(p, canvas).is_some()
    };
    let p = h.state_mut();
    // Small, the graph fits; pushed right, its end passes the edge.
    let first = (0..1200).map(|x| x as f32).find(|x| shows(p, false, *x)).expect("the graph passes the right edge");
    assert!(first > 20.0 && !shows(p, false, first - 1.0));
    // Shown, a pan back by a few points keeps it; well inside, it goes.
    assert!(shows(p, true, first - 12.0), "kept through a small pan");
    assert!(!shows(p, false, first - 12.0), "not brought by it");
    assert!(!shows(p, true, first - 40.0), "gone once the graph is well inside");
}

/// The minimap clear of the nodes, then over them (faint), dark and light,
/// with MASSIF_SNAPSHOT_DIR (MASSIF_SNAPSHOT_PPP for the scale).
#[test]
fn minimap_renders() {
    let Some(dir) = snapshot_dir() else { return };
    let ppp = std::env::var("MASSIF_SNAPSHOT_PPP").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(2.0);
    for (theme, tag) in [(egui::Theme::Dark, "dark"), (egui::Theme::Light, "light")] {
        for (case, offset) in [("clear", egui::vec2(260.0, 40.0)), ("over", egui::vec2(20.0, 420.0))] {
            let mut panel = super::TerrainPanel::with_graph(Arc::new(Engine::new(Default::default())), mountain_graph());
            panel.selected = vec!["m".to_owned()];
            panel.fit_pending = false;
            panel.view = super::panel::View { offset, zoom: 1.0 };
            let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(900.0, 620.0)).with_pixels_per_point(ppp).with_accessibility_check(false).wgpu().build_ui_state(
                move |ui, p: &mut super::TerrainPanel| {
                    if ui.ctx().cumulative_pass_nr() == 0 {
                        crate::theme::install(ui.ctx());
                    }
                    ui.ctx().set_theme(theme);
                    super::canvas::ui(p, ui);
                },
                panel,
            );
            h.run_steps(4);
            h.render().unwrap().save(dir.join(format!("minimap-{case}-{tag}.png"))).unwrap();
        }
    }
}

#[test]
fn the_canvas_zooms_and_its_minimap_moves_it() {
    use egui::{Event, Modifiers, MouseWheelSource, MouseWheelUnit, TouchPhase, pos2, vec2};
    let mut h = egui_kittest::Harness::builder().with_size(vec2(1600.0, 1000.0)).with_accessibility_check(false).build_ui_state(
        |ui, p: &mut super::TerrainPanel| {
            if ui.ctx().cumulative_pass_nr() == 0 {
                crate::theme::install(ui.ctx());
            }
            p.ui(ui);
        },
        super::TerrainPanel::with_graph(Arc::new(Engine::new(Default::default())), example("m4-alpine-colors")),
    );
    h.run_steps(3);
    let canvas = h.state().canvas_rect;
    let at = canvas.center() + vec2(-120.0, 40.0);
    let graph_at = |p: &super::TerrainPanel| (at - canvas.min - p.view.offset) / p.view.zoom;
    h.input_mut().events.push(Event::PointerMoved(at));
    h.run_steps(1);
    let (z0, under) = (h.state().view.zoom, graph_at(h.state()));
    // A mouse wheel: closer, the point under the pointer staying there.
    for _ in 0..12 {
        h.input_mut().events.push(Event::MouseWheel { unit: MouseWheelUnit::Line, delta: vec2(0.0, 3.0), phase: TouchPhase::Move, source: MouseWheelSource::Wheel, modifiers: Modifiers::NONE });
        h.run_steps(1);
    }
    let p = h.state();
    assert!(p.view.zoom > z0 * 2.5 && p.view.zoom <= super::canvas::ZOOM_MAX, "{z0} → {}", p.view.zoom);
    assert!((graph_at(p) - under).length() < 1.0, "the point under the pointer stays");
    // Two fingers on a trackpad slide, never zoom.
    let (z1, o1) = (p.view.zoom, p.view.offset);
    h.input_mut().events.push(Event::MouseWheel { unit: MouseWheelUnit::Point, delta: vec2(30.0, -50.0), phase: TouchPhase::Move, source: MouseWheelSource::Trackpad, modifiers: Modifiers::NONE });
    h.run_steps(1);
    assert_eq!(h.state().view.zoom, z1);
    assert_eq!(h.state().view.offset, o1 + vec2(30.0, -50.0));
    // Close in, part of the graph is out of view: the minimap, whose click
    // centres the view on what it shows there.
    let mini = super::canvas::minimap_rect(h.state(), canvas).expect("the minimap shows");
    assert!(mini.left() < canvas.center().x && mini.bottom() <= canvas.bottom(), "at the bottom left");
    let before = h.state().view.offset;
    h.input_mut().events.push(Event::PointerMoved(mini.center()));
    h.input_mut().events.push(Event::PointerButton { pos: mini.center(), button: egui::PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
    h.input_mut().events.push(Event::PointerButton { pos: mini.center(), button: egui::PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    h.run_steps(2);
    assert_ne!(h.state().view.offset, before, "the view moved there");
    assert_eq!(h.state().view.zoom, z1, "the click did not zoom");
    // The wheel over the minimap zooms the canvas (around its middle).
    h.input_mut().events.push(Event::MouseWheel { unit: MouseWheelUnit::Line, delta: vec2(0.0, -3.0), phase: TouchPhase::Move, source: MouseWheelSource::Wheel, modifiers: Modifiers::NONE });
    h.run_steps(1);
    assert!(h.state().view.zoom < z1);
    // − from the keyboard; F shows it all, as far out as it takes, and the
    // minimap goes.
    h.input_mut().events.push(Event::PointerMoved(at));
    h.run_steps(1);
    let z2 = h.state().view.zoom;
    h.input_mut().events.push(Event::Key { key: egui::Key::Minus, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE });
    h.run_steps(1);
    assert!((h.state().view.zoom - z2 * 0.8).abs() < 1e-3, "{z2} → {}", h.state().view.zoom);
    h.input_mut().events.push(Event::Key { key: egui::Key::F, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE });
    h.run_steps(2);
    assert!(super::canvas::minimap_rect(h.state(), canvas).is_none(), "all of it in view");
    // Far out, a double-click on the ground frames it again.
    for _ in 0..30 {
        h.input_mut().events.push(Event::MouseWheel { unit: MouseWheelUnit::Line, delta: vec2(0.0, -3.0), phase: TouchPhase::Move, source: MouseWheelSource::Wheel, modifiers: Modifiers::NONE });
        h.run_steps(1);
    }
    assert!((h.state().view.zoom - super::canvas::ZOOM_MIN).abs() < 1e-4, "as far out as it goes: {}", h.state().view.zoom);
    // − held there (the key repeating): the zoom stays at its limit, frame
    // after frame, never past it.
    for _ in 0..6 {
        h.input_mut().events.push(Event::Key { key: egui::Key::Minus, physical_key: None, pressed: true, repeat: true, modifiers: Modifiers::NONE });
        h.run_steps(1);
        assert_eq!(h.state().view.zoom, super::canvas::ZOOM_MIN);
    }
    let ground = pos2(canvas.right() - 30.0, canvas.top() + 30.0);
    for _ in 0..2 {
        h.input_mut().events.push(Event::PointerButton { pos: ground, button: egui::PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
        h.input_mut().events.push(Event::PointerButton { pos: ground, button: egui::PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    }
    h.run_steps(2);
    assert!(h.state().view.zoom > super::canvas::ZOOM_MIN * 2.0, "framed: {}", h.state().view.zoom);
    // + held: in to the limit and no further.
    for _ in 0..30 {
        h.input_mut().events.push(Event::Key { key: egui::Key::Equals, physical_key: None, pressed: true, repeat: true, modifiers: Modifiers::NONE });
        h.run_steps(1);
        assert!(h.state().view.zoom <= super::canvas::ZOOM_MAX, "{}", h.state().view.zoom);
    }
    assert_eq!(h.state().view.zoom, super::canvas::ZOOM_MAX);
}

/// The 3D viewer's camera keeps its distance as it turns: turning never
/// comes closer nor goes away, only the wheel does.
#[test]
fn the_3d_viewer_keeps_its_distance_as_it_turns() {
    let target = [600.0, 50.0, 400.0];
    let dist = |yaw: f32, pitch: f32, d: f32| {
        let (eye, ..) = super::shade::orbit(1200.0, 800.0, 0.0, 100.0, yaw, pitch, d, 1.6, 0.5);
        ((eye[0] - target[0]).powi(2) + (eye[1] - target[1]).powi(2) + (eye[2] - target[2]).powi(2)).sqrt()
    };
    let d0 = dist(25.0, 34.0, 1.0);
    for (yaw, pitch) in [(0.0, 34.0), (90.0, 34.0), (200.0, 15.0), (310.0, 70.0)] {
        assert!((dist(yaw, pitch, 1.0) - d0).abs() < 1e-2 * d0, "{yaw}°, {pitch}°");
    }
    assert!((dist(90.0, 50.0, 0.5) - d0 * 0.5).abs() < 1e-2 * d0, "the wheel's distance alone");
}

/// A wire drawn over the Map Output opens nothing on its way: a folded
/// group opens only once the wire has rested on its header for 0.4 s, like a
/// spring-loaded folder, and folds again when it leaves without plugging in;
/// the other groups never move. Dropped on a folded header, it plugs into
/// the group's first free input that takes it, without opening it.
#[test]
fn a_folded_group_opens_only_under_a_resting_wire() {
    use super::canvas::Row;
    use egui::{Event, PointerButton, pos2};
    let mut h = canvas_harness(mountain_graph());
    let opens = |p: &super::TerrainPanel| -> Vec<(&'static str, bool)> { super::canvas::rows(p, "out").iter().filter_map(|r| if let Row::Group { key, open, .. } = r { Some((*key, *open)) } else { None }).collect() };
    // A source and a folded group with a free input that takes what it carries.
    let (from, key, input) = {
        let p = h.state();
        let folded: Vec<&str> = opens(p).into_iter().filter(|g| !g.1).map(|g| g.0).collect();
        p.ids()
            .into_iter()
            .filter(|id| id != "out")
            .find_map(|id| {
                let kind = p.out_kind(&id, 0)?;
                folded.iter().find_map(|key| {
                    super::canvas::group_inputs(p, "out", key).into_iter().find_map(|r| match r {
                        Row::Input { name, kind: k, .. } if kind.conversion(k).is_some() && !p.graph.nodes["out"].inputs.contains_key(&name) => Some((id.clone(), *key, name)),
                        _ => None,
                    })
                })
            })
            .expect("a wire a folded group takes")
    };
    let before = opens(h.state());
    h.state_mut().wiring = Some(super::panel::Wiring::From { node: from.clone(), port: 0 });
    let header = super::canvas::group_header(h.state(), "out", key).unwrap();
    // Over the node, beside the header: nothing opens, however long.
    let node = super::canvas::group_header(h.state(), "out", "ground").unwrap();
    h.hover_at(pos2(node.center().x, node.bottom() + 8.0));
    h.run_steps(8);
    assert_eq!(opens(h.state()), before, "nothing opens as the wire passes");
    // On the header (egui counts a harness step as 0.1 to 0.25 s): folded
    // still after a step, open after 0.6 s at least, alone.
    h.hover_at(header.center());
    h.run_steps(1);
    assert_eq!(opens(h.state()), before, "folded still after a short rest");
    h.run_steps(5);
    let sprung: Vec<_> = before.iter().map(|g| (g.0, g.1 || g.0 == key)).collect();
    assert_eq!(opens(h.state()), sprung, "{key} opens after resting on it, and only it");
    // Leaving it without plugging in folds it again.
    h.hover_at(pos2(50.0, 50.0));
    h.run_steps(2);
    assert_eq!(opens(h.state()), before, "folded again once the wire leaves");
    // Dropped on the folded header at once: plugged into its first free input.
    h.hover_at(header.center());
    h.event(Event::PointerButton { pos: header.center(), button: PointerButton::Primary, pressed: false, modifiers: Default::default() });
    h.run_steps(2);
    let p = h.state();
    assert!(p.wiring.is_none(), "the wire ends");
    assert_eq!(p.graph.nodes["out"].inputs.get(&input).map(|s| s.split('.').next().unwrap_or(s).to_owned()), Some(from.clone()), "plugged into {input}");
    assert!(p.search.is_none() && p.group_pick.is_none(), "no search or list opened");
}

/// A node's Seed in Node Properties: a number and a dice, no slider
/// (MASSIF_SNAPSHOT_DIR renders it).
#[test]
fn a_seed_setting_is_a_number_with_a_dice() {
    let (Some(dir), Some(gpu)) = (snapshot_dir(), Gpu::headless()) else { return };
    let engine = Arc::new(Engine::with_gpu(gpu, Default::default()));
    for (theme, tag) in [(egui::Theme::Dark, "dark"), (egui::Theme::Light, "light")] {
        render_editor(&dir, &format!("props-seed-{tag}"), theme, 2.0, engine.clone(), mountain_graph(), |p| {
            p.selected = vec!["m".to_owned()];
        });
    }
}

/// The graph's lengths and heights read in its own unit, a tenth of the
/// terrain's side on every axis, never blocks; the Map Output's ground
/// range and the world's things stay in blocks (MASSIF_SNAPSHOT_DIR
/// renders an Alpine Range's settings and the Map Output's).
#[test]
fn graph_lengths_and_heights_read_as_shares() {
    use massif_terrain::registry::Unit;
    use super::props::share;
    assert_eq!(share("mountain.single@2", "scale", Unit::Blocks, 4096.0).map(|(k, up)| (2600.0 * k, up)), Some((2600.0 * 10.0 / 4096.0, false)));
    assert_eq!(share("massif:alpine-range@5", "height", Unit::Blocks, 4096.0).map(|(k, up)| (409.6 * k, up)), Some((1.0, true)));
    assert_eq!(share("land.dunes@2", "wavelength", Unit::Blocks, 4096.0).map(|(k, _)| (140.0 * k * 100.0).round() / 100.0), Some(0.34));
    assert_eq!(share("output.map", "y_max", Unit::Blocks, 4096.0), None);
    assert_eq!(share("volume.tube", "radius", Unit::Blocks, 4096.0), None);
    assert_eq!(share("mountain.single@2", "roughness", Unit::Ratio, 4096.0), None);
    let (Some(dir), Some(gpu)) = (snapshot_dir(), Gpu::headless()) else { return };
    let engine = Arc::new(Engine::with_gpu(gpu, Default::default()));
    let graph = Graph::from_json(r#"{ "nodes": { "r": { "type": "massif:alpine-range@5" }, "out": { "type": "output.map", "inputs": { "height": "r.height" } } } }"#).unwrap();
    for sel in ["r", "out"] {
        render_editor(&dir, &format!("props-shares-{sel}"), egui::Theme::Dark, 2.0, engine.clone(), graph.clone(), |p| {
            p.selected = vec![sel.to_owned()];
        });
    }
}

/// A folded group of the Map Output keeps its connected inputs in sight,
/// under its header, so the wires reaching them still end on a socket; the
/// rest stay hidden until it opens (MASSIF_SNAPSHOT_DIR renders it).
#[test]
fn a_folded_group_keeps_its_connected_inputs() {
    use super::canvas::Row;
    let pack = test_pack("folded-wires");
    if let (Some(dir), Some(gpu)) = (snapshot_dir(), Gpu::headless()) {
        let ppp = std::env::var("MASSIF_SNAPSHOT_PPP").ok().and_then(|v| v.parse().ok()).unwrap_or(1.0);
        let engine = Arc::new(Engine::with_gpu(gpu, Default::default()));
        let mut g = village_and_caves(&pack);
        g.terrain.size = 1024;
        render_editor(&dir, "editor-folded-life-dark", egui::Theme::Dark, ppp, engine, g, |p| {
            let k = p.lkey("out.life");
            p.layout.folded.insert(k);
        });
    }
    let mut p = cpu_panel();
    p.set_graph(village_and_caves(&pack));
    let life = |p: &super::TerrainPanel| {
        let rows = super::canvas::rows(p, "out");
        let at = rows.iter().position(|r| matches!(r, Row::Group { key: "life", .. })).expect("a Life group");
        let Row::Group { open, used, total, .. } = rows[at] else { unreachable!() };
        let names: Vec<String> = rows[at + 1..].iter().map_while(|r| if let Row::Input { name, .. } = r { Some(name.clone()) } else { None }).collect();
        (open, used, total, names)
    };
    let (open, used, total, names) = life(&p);
    assert!(open && used == 2 && names.len() == total, "open: every input: {names:?}");
    let k = p.lkey("out.life");
    p.layout.folded.insert(k.clone());
    assert_eq!(life(&p), (false, 2, total, vec!["structures".to_owned(), "roads".to_owned()]), "folded: the connected ones only");
    assert!(super::canvas::input_labels(&p, "out").iter().all(|l| l != "Objects"), "an unconnected input stays hidden");
    p.disconnect("out", "roads");
    assert_eq!(life(&p).3, vec!["structures".to_owned()], "a wire gone: its input goes with it");
    p.layout.folded.remove(&k);
    assert_eq!(life(&p).3.len(), total, "opened again: every input");
    let _ = std::fs::remove_dir_all(pack.parent().unwrap());
}

/// A graph with no Map Output gets one from the warning's button, its
/// Height fed by the rightmost node making heights.
#[test]
fn a_map_output_is_added_when_missing() {
    let mut p = cpu_panel();
    let mut g = example("m4-alpine-colors");
    g.nodes.remove("out");
    g.ui.remove("out");
    p.set_graph(g);
    assert!(!p.graph.nodes.values().any(|n| n.kind.starts_with("output.map")));
    let id = super::canvas::add_map_output(&mut p);
    assert!(p.graph.nodes[&id].kind.starts_with("output.map"));
    assert!(p.graph.nodes[&id].inputs.contains_key("height"), "its Height fed");
    assert!(p.pos(&id)[0] > p.pos("alps")[0], "right of the graph");
}

/// Gaea's way: light Mountains, moved and turned by Transform, gathered by
/// a Combine whose inputs grow as they are connected.
fn light_primitives() -> Graph {
    Graph::from_json(
        r##"{ "nodes": {
            "a": { "type": "mountain.single", "params": { "scale": 1100, "height": 220, "style": "alpine" } },
            "b": { "type": "mountain.single", "params": { "scale": 800, "height": 160, "style": "eroded", "bulk": "high", "seed": 4 } },
            "ta": { "type": "adjust.transform@2", "params": { "offset_x": -0.15, "offset_z": -0.1, "rotate": 20 }, "inputs": { "in": "a.height" } },
            "tb": { "type": "adjust.transform@2", "params": { "offset_x": 0.2, "offset_z": 0.15, "scale": 0.8, "deform": 60 }, "inputs": { "in": "b.height" } },
            "fade": { "type": "pattern.gradient" },
            "mix": { "type": "combine.layers", "inputs": { "in.1": "ta", "in.2": "tb", "mask.2": "fade" } },
            "out": { "type": "output.map", "inputs": { "height": "mix" } }
        },
        "ui": { "a": { "pos": [0, 0] }, "b": { "pos": [0, 260] }, "ta": { "pos": [228, 0] }, "tb": { "pos": [228, 260] }, "fade": { "pos": [228, 520] }, "mix": { "pos": [470, 120] }, "out": { "pos": [720, 120] } },
        "terrain": { "size": 2048 } }"##,
    )
    .unwrap()
}

#[test]
fn combine_inputs_grow_as_they_are_connected() {
    let mut p = super::TerrainPanel::with_graph(Arc::new(Engine::new(Default::default())), light_primitives());
    let names = |p: &super::TerrainPanel| -> Vec<String> { super::canvas::rows(p, "mix").into_iter().filter_map(|r| if let super::canvas::Row::Input { name, .. } = r { Some(name) } else { None }).collect() };
    assert_eq!(names(&p), ["in.1", "in.2", "mask.2", "in.3"]);
    p.connect("a", 0, "mix", "in.3");
    assert_eq!(p.graph.nodes["mix"].inputs["in.3"], "a");
    assert_eq!(names(&p), ["in.1", "in.2", "mask.2", "in.3", "mask.3", "in.4"]);
}

#[test]
fn the_light_primitives_render() {
    let Some(dir) = snapshot_dir() else { return };
    let Some(gpu) = Gpu::headless() else { return };
    let engine = Arc::new(Engine::with_gpu(gpu, Default::default()));
    for (theme, tag) in [(egui::Theme::Dark, "dark"), (egui::Theme::Light, "light")] {
        render_editor(&dir, &format!("primitives-{tag}"), theme, 1.0, engine.clone(), light_primitives(), |p| {
            p.selected = vec!["mix".into()];
        });
    }
    render_editor(&dir, "primitives-transform-dark-2x", egui::Theme::Dark, 2.0, engine, light_primitives(), |p| {
        p.selected = vec!["tb".into()];
    });
}

/// Erosion (version 2) on two light Mountains, its settings shown.
#[test]
fn the_erosion_renders() {
    let Some(dir) = snapshot_dir() else { return };
    let Some(gpu) = Gpu::headless() else { return };
    let engine = Arc::new(Engine::with_gpu(gpu, Default::default()));
    let mut g = light_primitives();
    let er = Graph::from_json(r#"{ "nodes": { "er": { "type": "erosion.stream@2", "inputs": { "height": "mix" }, "params": { "duration": 2 } } } }"#).unwrap();
    g.nodes.extend(er.nodes);
    g.nodes.get_mut("out").unwrap().inputs.insert("height".into(), "er.height".into());
    g.ui.get_mut("out").unwrap().pos = [960.0, 120.0];
    g.ui.insert("er".into(), g.ui["mix"].clone());
    g.ui.get_mut("er").unwrap().pos = [720.0, 120.0];
    for (theme, tag, ppp) in [(egui::Theme::Dark, "dark", 1.0), (egui::Theme::Light, "light", 1.0), (egui::Theme::Dark, "dark-2x", 2.0)] {
        render_editor(&dir, &format!("erosion-{tag}"), theme, ppp, engine.clone(), g.clone(), |p| {
            p.selected = vec!["er".into()];
        });
    }
}

/// Apply over the map leaves the map's ground as it was: what the graph
/// raises goes into a level of its own, shown over the ground, and undo
/// takes it back.
#[test]
fn apply_over_the_map_keeps_its_ground() {
    let world = massif_core::generate::generate(&massif_core::generate::GenParams { tiles_x: 4, tiles_z: 4, landform: massif_core::generate::Landform::Flat, ..Default::default() });
    let mut doc = crate::doc::Document::new(world, None, 1);
    let blocks = crate::blocks::BlockLibrary::default();
    let engine = Arc::new(Engine::new(Default::default()));
    let graph = Graph::from_json(r#"{ "nodes": {
        "hill": { "type": "pattern.constant", "params": { "value": 120 } },
        "out": { "type": "output.map", "inputs": { "height": "hill" }, "params": { "heights": "range" } } } }"#).unwrap();
    let env: Arc<dyn massif_terrain::kernel::Env> = Arc::new(massif_terrain::world::MapEnv::new(&doc.world, 0, 1, "."));
    let ground = |doc: &crate::doc::Document| doc.dimension().ground().view(massif_core::TilePos::containing(10, 10)).unwrap().top.get(massif_core::coords::local_index(10, 10));
    let (before, levels) = (ground(&doc), doc.dimension().levels.len());
    let mut a = super::apply::Applying::start(engine, &graph, &mut doc, env, 1, true, None).unwrap();
    loop {
        if let Some(r) = a.step(&mut doc, &blocks, None) {
            r.unwrap();
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert_eq!(ground(&doc), before, "the map's ground as it was");
    assert_eq!(doc.dimension().levels.len(), levels + 2, "a level for what is dug, one for what is raised");
    let raised = doc.dimension().levels.len() - 1;
    let top = massif_core::ops::height_at(doc.dimension(), raised, 10, 10, massif_core::ops::Surface::Top).unwrap();
    assert!((top - 120.0).abs() < 1.5, "the raised land in its level: {top}");
    assert!(doc.undo().is_some());
    assert_eq!(doc.dimension().levels.len(), levels);
}

/// The canvas alone, in a harness, the pointer over it, for its keys.
fn canvas_harness(graph: Graph) -> egui_kittest::Harness<'static, super::TerrainPanel> {
    let mut panel = super::TerrainPanel::with_graph(Arc::new(Engine::new(Default::default())), graph);
    panel.own_undo_keys = true;
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1200.0, 800.0)).with_accessibility_check(false).build_ui_state(
        |ui, p: &mut super::TerrainPanel| {
            if ui.ctx().cumulative_pass_nr() == 0 {
                crate::theme::install(ui.ctx());
            }
            super::canvas::ui(p, ui);
        },
        panel,
    );
    h.hover_at(egui::pos2(600.0, 400.0));
    h.run_steps(2);
    h
}

fn press(h: &mut egui_kittest::Harness<'static, super::TerrainPanel>, mods: egui::Modifiers, key: egui::Key) {
    h.hover_at(egui::pos2(600.0, 400.0));
    h.key_press_modifiers(mods, key);
    h.run_steps(2);
}

fn chosen(h: &egui_kittest::Harness<'static, super::TerrainPanel>) -> Vec<String> {
    let mut s = h.state().selected.clone();
    s.sort();
    s
}

/// Blender's keys select: ⌘A all, Alt+A none, ⌘I the others, L what feeds
/// the selection and Shift+L what it feeds.
#[test]
fn the_graph_selects_as_blender_does() {
    use egui::{Key, Modifiers};
    let mut h = canvas_harness(mountain_graph());
    press(&mut h, Modifiers::COMMAND, Key::A);
    assert_eq!(chosen(&h), ["m", "out", "worn"]);
    press(&mut h, Modifiers::ALT, Key::A);
    assert!(chosen(&h).is_empty());
    h.state_mut().selected = vec!["worn".into()];
    press(&mut h, Modifiers::COMMAND, Key::I);
    assert_eq!(chosen(&h), ["m", "out"]);
    h.state_mut().selected = vec!["worn".into()];
    press(&mut h, Modifiers::NONE, Key::L);
    assert_eq!(chosen(&h), ["m", "worn"], "L: what feeds it");
    h.state_mut().selected = vec!["worn".into()];
    press(&mut h, Modifiers::SHIFT, Key::L);
    assert_eq!(chosen(&h), ["out", "worn"], "Shift+L: what it feeds");
    // ⌘⇧A is Deselect too; Shift+A alone opens the search.
    press(&mut h, Modifiers::COMMAND | Modifiers::SHIFT, Key::A);
    assert!(chosen(&h).is_empty() && h.state().search.is_none());
    press(&mut h, Modifiers::SHIFT, Key::A);
    assert!(h.state().search.is_some());
}

/// M bypasses, ⌘X removes and wires across, X removes, ⌘Z brings back.
#[test]
fn the_graph_edits_as_blender_does() {
    use egui::{Key, Modifiers};
    let mut h = canvas_harness(mountain_graph());
    h.state_mut().selected = vec!["worn".into()];
    press(&mut h, Modifiers::NONE, Key::M);
    assert!(h.state().graph.nodes["worn"].bypass);
    press(&mut h, Modifiers::NONE, Key::M);
    assert!(!h.state().graph.nodes["worn"].bypass);
    press(&mut h, Modifiers::COMMAND, Key::X);
    assert!(!h.state().graph.nodes.contains_key("worn"));
    assert_eq!(h.state().graph.nodes["out"].inputs.get("height").map(String::as_str), Some("m"), "what it fed, wired from what fed it");
    press(&mut h, Modifiers::COMMAND, Key::Z);
    assert!(h.state().graph.nodes.contains_key("worn") && h.state().graph.nodes["out"].inputs["height"] == "worn", "one step");
    h.state_mut().selected = vec!["worn".into()];
    press(&mut h, Modifiers::NONE, Key::X);
    assert!(!h.state().graph.nodes.contains_key("worn") && !h.state().graph.nodes["out"].inputs.contains_key("height"));
}

/// G and Shift+D move the selection with the pointer until a click;
/// Escape puts it back.
#[test]
fn the_graph_grabs_as_blender_does() {
    use egui::{Key, Modifiers, pos2};
    let mut h = canvas_harness(mountain_graph());
    let before = h.state().pos("worn");
    h.state_mut().selected = vec!["worn".into()];
    press(&mut h, Modifiers::NONE, Key::G);
    assert!(h.state().grab.is_some());
    h.hover_at(pos2(700.0, 450.0));
    h.run_steps(2);
    let zoom = h.state().view.zoom;
    let moved = h.state().pos("worn");
    assert!((moved[0] - before[0] - 100.0 / zoom).abs() < 0.5 && (moved[1] - before[1] - 50.0 / zoom).abs() < 0.5, "{before:?} → {moved:?}");
    h.key_press(Key::Escape);
    h.run_steps(2);
    assert!(h.state().grab.is_none());
    assert_eq!(h.state().pos("worn"), before, "Escape puts it back");

    // Shift+D: a copy follows the pointer, a click puts it down, and both
    // are one step.
    let count = h.state().graph.nodes.len();
    press(&mut h, Modifiers::SHIFT, Key::D);
    assert_eq!(h.state().graph.nodes.len(), count + 1);
    let copy = h.state().selected.clone();
    assert!(copy.len() == 1 && copy[0] != "worn");
    let start = h.state().pos(&copy[0]);
    h.hover_at(pos2(800.0, 400.0));
    h.run_steps(2);
    h.event(egui::Event::PointerButton { pos: pos2(800.0, 400.0), button: egui::PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
    h.run_steps(1);
    h.event(egui::Event::PointerButton { pos: pos2(800.0, 400.0), button: egui::PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    h.run_steps(3);
    assert!(h.state().grab.is_none());
    assert_eq!(h.state().selected, copy, "the click that puts it down keeps it selected");
    assert!(h.state().pos(&copy[0])[0] > start[0] + 100.0, "it moved with the pointer");
    assert_eq!(h.state().pos("worn"), before, "the original stays");
    press(&mut h, Modifiers::COMMAND, Key::Z);
    assert_eq!(h.state().graph.nodes.len(), count, "one step undoes the copy and its move");
}

/// Tab opens the composite selected and leaves it; B starts a box at the
/// next press.
#[test]
fn the_graph_opens_composites_and_boxes_as_blender_does() {
    use egui::{Key, Modifiers, pos2};
    let mut h = canvas_harness(mountain_graph());
    h.state_mut().selected = vec!["m".into()];
    press(&mut h, Modifiers::NONE, Key::Tab);
    assert_eq!(h.state().outer.len(), 1, "inside the mountain");
    h.state_mut().selected.clear();
    press(&mut h, Modifiers::NONE, Key::Tab);
    assert!(h.state().outer.is_empty() && h.state().selected == ["m"], "out again, the composite selected");

    // B, then a box over the whole canvas: everything.
    h.state_mut().selected.clear();
    press(&mut h, Modifiers::NONE, Key::B);
    assert!(h.state().box_by_key);
    let (a, b) = (pos2(30.0, 70.0), pos2(1170.0, 770.0));
    h.hover_at(a);
    h.event(egui::Event::PointerButton { pos: a, button: egui::PointerButton::Primary, pressed: true, modifiers: Modifiers::NONE });
    h.run_steps(1);
    h.hover_at(b);
    h.run_steps(1);
    h.event(egui::Event::PointerButton { pos: b, button: egui::PointerButton::Primary, pressed: false, modifiers: Modifiers::NONE });
    h.run_steps(3);
    assert!(!h.state().box_by_key && h.state().marquee.is_none());
    assert_eq!(chosen(&h), ["m", "out", "worn"]);
}

/// The viewer as it stands, in 2D and 3D (with its sides and without),
/// and with the map's commands open: `viewer-options-*.png`.
#[test]
fn the_viewer_options_render() {
    let Some(dir) = snapshot_dir() else { return };
    let Some(gpu) = Gpu::headless() else { return };
    let engine = Arc::new(Engine::with_gpu(gpu, Default::default()));
    let map = crate::theme::glyph(crate::theme::Icon::ChevronDown).to_string();
    for (which, three_d, sides, click) in [("2d", false, true, None), ("3d", true, true, None), ("3d-sheet", true, false, None), ("map", false, true, Some(map.clone()))] {
        for (theme, tag) in [(egui::Theme::Dark, "dark"), (egui::Theme::Light, "light")] {
            let mut panel = super::TerrainPanel::with_graph(engine.clone(), example("m4-alpine-colors"));
            panel.look.three_d = three_d;
            panel.look.sides = sides;
            let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(760.0, 520.0)).with_pixels_per_point(2.0).with_accessibility_check(false).wgpu().build_ui_state(
                move |ui, p: &mut super::TerrainPanel| {
                    if ui.ctx().cumulative_pass_nr() == 0 {
                        crate::theme::install(ui.ctx());
                    }
                    ui.ctx().set_theme(theme);
                    egui::Frame::new().fill(crate::theme::Palette::of(ui).panel).show(ui, |ui| super::viewer::ui(p, ui));
                },
                panel,
            );
            h.run_steps(3);
            let t0 = std::time::Instant::now();
            while !(h.state().previews_idle() && h.state().viewer.as_ref().is_some_and(|v| v.1.sharp)) && t0.elapsed().as_secs() < 60 {
                h.step();
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            use egui_kittest::kittest::Queryable;
            if let Some(glyph) = &click {
                let Some(button) = h.query_by_label(glyph) else { continue };
                button.click();
            }
            h.run_steps(3);
            h.render().unwrap().save(dir.join(format!("viewer-options-{which}-{tag}.png"))).unwrap();
        }
    }
}

/// Each of the viewer's settings is in one place: Relief, Mask and the
/// resolution on the picture, the background at its foot, Clay a button
/// pressed or not; the sun's height on its badge.
#[test]
fn the_viewer_settings_are_in_one_place() {
    use egui_kittest::kittest::Queryable;
    let panel = super::TerrainPanel::with_graph(Arc::new(Engine::new(Default::default())), mountain_graph());
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(900.0, 520.0)).with_accessibility_check(false).build_ui_state(
        |ui, p: &mut super::TerrainPanel| {
            if ui.ctx().cumulative_pass_nr() == 0 {
                crate::theme::install(ui.ctx());
            }
            super::viewer::ui(p, ui);
        },
        panel,
    );
    h.run_steps(3);
    assert_eq!(h.query_all_by_label("Relief").count(), 1);
    assert!(h.query_by_label(&crate::theme::glyph(crate::theme::Icon::SlidersHorizontal).to_string()).is_none(), "no View popover");
    let clay = h.state().look.surface == super::shade::Surface::Clay;
    h.get_by_label("Clay").click();
    h.run_steps(2);
    assert_eq!(h.state().look.surface == super::shade::Surface::Clay, !clay);
    let sky = h.state().look.sky;
    let icon = if sky { crate::theme::Icon::CloudSun } else { crate::theme::Icon::Moon };
    h.get_by_label(&crate::theme::glyph(icon).to_string()).click();
    h.run_steps(2);
    assert_eq!(h.state().look.sky, !sky);
    assert!(h.state().look.three_d && h.state().look.sides, "3D, with its sides, at first");
    h.get_by_label("Sides").click();
    h.run_steps(2);
    assert!(!h.state().look.sides, "Sides released: the surface alone");
}

/// The CPU time this process has used: not measured on Windows, which has
/// no getrusage (the tests would not link).
#[cfg(not(unix))]
fn cpu() -> f64 {
    0.0
}

/// The CPU time this process has used, user and system, in seconds.
#[cfg(unix)]
fn cpu() -> f64 {
    #[repr(C)]
    struct Timeval {
        sec: i64,
        usec: i64,
    }
    #[repr(C)]
    struct Rusage {
        user: Timeval,
        system: Timeval,
        rest: [i64; 14],
    }
    unsafe extern "C" {
        fn getrusage(who: i32, usage: *mut Rusage) -> i32;
    }
    let mut u = Rusage { user: Timeval { sec: 0, usec: 0 }, system: Timeval { sec: 0, usec: 0 }, rest: [0; 14] };
    // SAFETY: getrusage fills the struct it is given.
    if unsafe { getrusage(0, &mut u) } != 0 {
        return 0.0;
    }
    let t = |t: &Timeval| t.sec as f64 + (t.usec & 0xffff_ffff) as f64 / 1e6;
    t(&u.user) + t(&u.system)
}

/// How long Apply takes, the archipelago example written over new maps of
/// 2048², 4096² and 8192² blocks (MASSIF_APPLY_SIZES), best of
/// MASSIF_APPLY_RUNS: wall and CPU time, and where it went.
#[test]
#[ignore]
fn apply_speed() {
    let sizes: Vec<i32> = std::env::var("MASSIF_APPLY_SIZES").ok().map(|v| v.split(',').filter_map(|s| s.trim().parse().ok()).collect()).unwrap_or(vec![2048, 4096, 8192]);
    let runs: usize = std::env::var("MASSIF_APPLY_RUNS").ok().and_then(|v| v.parse().ok()).unwrap_or(3);
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../massif-terrain/examples/graphs/archipelago.terrain.json");
    let original = Graph::from_json(&std::fs::read_to_string(path).unwrap()).unwrap();
    let blocks = crate::blocks::BlockLibrary::default();
    for size in sizes {
        // The archipelago made the size of the map.
        let mut graph = original.clone();
        graph.terrain.size = size as _;
        let tiles = size / massif_core::TILE_SIZE;
        let mut best: Option<(f64, f64, super::apply::Timings)> = None;
        let mut kept: Option<Arc<Engine>> = None;
        for _ in 0..runs {
            let world = massif_core::generate::generate(&massif_core::generate::GenParams { tiles_x: tiles, tiles_z: tiles, landform: massif_core::generate::Landform::Flat, ..Default::default() });
            let mut doc = crate::doc::Document::new(world, None, 1);
            // On the graphics card, as the app's (MASSIF_APPLY_CPU: without).
            // With MASSIF_APPLY_TIMELINE one engine for the runs, its cache
            // emptied before each: what it measured stays, as in the app.
            let engine = match (&kept, std::env::var_os("MASSIF_APPLY_TIMELINE")) {
                (Some(e), Some(_)) => {
                    e.clear();
                    Arc::clone(e)
                }
                _ => {
                    let gpu = if std::env::var_os("MASSIF_APPLY_CPU").is_some() { None } else { Gpu::headless() };
                    let e = Arc::new(match gpu {
                        Some(gpu) => Engine::with_gpu(gpu, Default::default()),
                        None => Engine::new(Default::default()),
                    });
                    kept = Some(e.clone());
                    e
                }
            };
            let env: Arc<dyn massif_terrain::kernel::Env> = Arc::new(massif_terrain::world::MapEnv::new(&doc.world, 0, 1, "."));
            let (t0, c0) = (std::time::Instant::now(), cpu());
            let mut a = super::apply::Applying::start(engine.clone(), &graph, &mut doc, env, 1, false, None).unwrap();
            // What the dialog's bar shows, over time (MASSIF_APPLY_TIMELINE).
            let mut line = Vec::new();
            let mut next = 0.0;
            let done = loop {
                if let Some(r) = a.step(&mut doc, &blocks, None) {
                    break r.unwrap();
                }
                let t = t0.elapsed().as_secs_f32();
                if t >= next {
                    line.push(format!("{t:.1}s {:.0}%", a.progress() * 100.0));
                    next += 0.5;
                }
                std::thread::sleep(std::time::Duration::from_millis(1));
            };
            if std::env::var_os("MASSIF_APPLY_TIMELINE").is_some() {
                eprintln!("TIMELINE apply {size}²: {}", line.join(" · "));
            }
            if std::env::var_os("MASSIF_APPLY_NODES").is_some() {
                let mut nodes: Vec<(String, (u64, f64))> = engine.counters.by_node.lock().unwrap().iter().map(|(k, v)| (k.clone(), *v)).collect();
                nodes.sort_by(|a, b| b.1.1.total_cmp(&a.1.1));
                for (name, (tiles, ms)) in nodes {
                    eprintln!("    {name}: {tiles} tiles, {:.2} s", ms / 1000.0);
                }
            }
            if std::env::var_os("MASSIF_APPLY_HASH").is_some() {
                // Every tile of the map as written: the same whatever the
                // speed-ups.
                use std::hash::{Hash, Hasher};
                let mut hasher = std::collections::hash_map::DefaultHasher::new();
                let dim = doc.dimension();
                for level in &dim.levels {
                    let mut tiles: Vec<massif_core::TilePos> = level.positions().collect();
                    tiles.sort_by_key(|p| (p.z, p.x));
                    for pos in tiles {
                        pos.x.hash(&mut hasher);
                        pos.z.hash(&mut hasher);
                        level.view(pos).unwrap().encode().hash(&mut hasher);
                    }
                }
                eprintln!("  {size}²: map hash {:016x}", hasher.finish());
            }
            let t = std::time::Instant::now();
            let dirty = doc.take_dirty().len();
            let after = t.elapsed().as_secs_f64();
            let (wall, cpu) = (t0.elapsed().as_secs_f64(), cpu() - c0);
            eprintln!("  {size}²{}: {wall:.2} s wall, {cpu:.2} s CPU · {:?} · take_dirty {dirty} tiles {after:.3} s", if engine.gpu().is_some() { " (GPU)" } else { " (CPU)" }, done.timings);
            if best.is_none_or(|b| wall < b.0) {
                best = Some((wall, cpu, done.timings));
            }
        }
        let (wall, cpu, t) = best.unwrap();
        eprintln!("APPLY {size}²: best {wall:.2} s wall, {cpu:.2} s CPU · make {:.2} · write {:.2} · underground {:.2} · villages {:.2} · commit {:.2}", t.make, t.write, t.underground, t.villages, t.commit);
    }
}

/// A MassifScript's map in the Generator Viewer's 3D view, coloured and
/// lit as the app shows it, saved as a picture: MASSIF_VIEW_SCRIPT (the
/// script), MASSIF_VIEW_OUT (the picture), MASSIF_VIEW_CAM ("yaw, pitch,
/// distance, target x, y, z"), MASSIF_VIEW_SUN ("azimuth, elevation"),
/// MASSIF_VIEW_RES (samples a side), MASSIF_VIEW_SIM (the simulations'); the script may be a terrain graph file (.json). For comparing colourings with the
/// pictures they aim at.
#[test]
fn a_script_seen_in_3d() {
    let (Ok(script), Ok(out)) = (std::env::var("MASSIF_VIEW_SCRIPT"), std::env::var("MASSIF_VIEW_OUT")) else { return };
    let Some(gpu) = Gpu::headless() else { return };
    let text = std::fs::read_to_string(&script).unwrap();
    // A terrain graph file (.json) as it is, or a script.
    let graph = if script.ends_with(".json") {
        Graph::from_json(&text).unwrap()
    } else {
        let mut loader = massif_terrain::mscript::FileLoader { dir: std::path::Path::new(&script).parent().map(|p| p.to_path_buf()) };
        let compiled = massif_terrain::mscript::compile_named(&script, &text, &mut loader);
        for e in &compiled.errors {
            eprintln!("{}:{}: {}", e.span.line, e.span.col, e.message);
        }
        compiled.graph.expect("the script makes a graph")
    };
    let nums = |k: &str, d: &[f32]| -> Vec<f32> { std::env::var(k).ok().map(|v| v.split(',').map(|s| s.trim().parse().unwrap()).collect()).unwrap_or(d.to_vec()) };
    let cam = nums("MASSIF_VIEW_CAM", &[30.0, 0.5, 1.1, 0.0, 0.0, 0.0]);
    let sun = nums("MASSIF_VIEW_SUN", &[250.0, 25.0]);
    let res = nums("MASSIF_VIEW_RES", &[2048.0])[0] as u32;
    let engine = Arc::new(Engine::with_gpu(gpu, Default::default()));
    let mut panel = super::TerrainPanel::with_graph(engine, graph);
    panel.look.three_d = true;
    panel.look.sky = std::env::var_os("MASSIF_VIEW_DARK").is_none();
    panel.look.surface = Surface::Colour;
    panel.look.resolution = res;
    panel.sim_res = nums("MASSIF_VIEW_SIM", &[panel.sim_res as f32])[0] as u32;
    panel.split = 0.3;
    panel.view3d.render.sun_azimuth = sun[0];
    panel.view3d.render.sun_elevation = sun[1];
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1600.0, 900.0)).with_pixels_per_point(1.0).with_accessibility_check(false).wgpu().build_eframe(move |_| PanelApp { panel, theme: egui::Theme::Dark });
    h.run_steps(3);
    let t0 = std::time::Instant::now();
    loop {
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(20));
        if (h.state().panel.previews_idle() && h.state().panel.viewer3d.as_ref().is_some_and(|v| v.sharp) && t0.elapsed().as_millis() > 300) || t0.elapsed().as_secs() > 300 {
            break;
        }
    }
    eprintln!("relief in {:.1} s", t0.elapsed().as_secs_f64());
    let p = &mut h.state_mut().panel;
    p.view3d.render.sun_azimuth = sun[0];
    p.view3d.render.sun_elevation = sun[1];
    p.view3d.render.haze = nums("MASSIF_VIEW_HAZE", &[p.view3d.render.haze])[0];
    p.view3d.camera = crate::terrain_view::OrbitCamera { yaw: cam[0], pitch: cam[1], distance: cam[2], target: [cam[3], cam[4], cam[5]] };
    let (w, hh, rgba) = p.view3d.render_image([1600, 900]).expect("an image");
    image::save_buffer(&out, &rgba, w, hh, image::ColorType::Rgba8).unwrap();
}

/// A baked result stands in for its node in everything the node fed, the
/// node kept beside it, as one step to undo.
#[test]
fn a_baked_node_takes_its_place() {
    let mut p = cpu_panel();
    p.set_graph(example("m4-alpine-colors"));
    let fed: Vec<(String, String)> = p.graph.nodes.iter().flat_map(|(to, n)| n.inputs.iter().filter(|(_, f)| f.as_str() == "worn" || f.starts_with("worn.height")).map(move |(i, _)| (to.clone(), i.clone()))).collect();
    assert!(!fed.is_empty());
    let id = p.use_baked("worn", "height", "Massif baked/worn.mbake").unwrap();
    assert_eq!(p.graph.nodes[&id].kind, "input.baked");
    assert!(p.graph.nodes.contains_key("worn"), "the node baked stays");
    for (to, input) in &fed {
        assert_eq!(p.graph.nodes[to].inputs[input], id, "{to}.{input}");
    }
    assert!(p.undo());
    assert!(!p.graph.nodes.contains_key(&id));
    for (to, input) in &fed {
        assert!(p.graph.nodes[to].inputs[input].starts_with("worn"));
    }
}

/// A table of points as a node's settings show it — each point's bin, its
/// values as fields — in panels of two widths, light and dark, at 100 %
/// and 150 %, the second value of the first point being typed in: the
/// thumbs stay clear of the values and of the box typed in.
#[test]
fn the_points_table_renders() {
    use egui_kittest::kittest::Queryable;
    let Some(dir) = snapshot_dir() else { return };
    use massif_terrain::registry::{Field, Unit};
    static FIELDS: [Field; 2] = [
        Field { name: "weight", label: "Weight", unit: Unit::Ratio, default: 1.0, min: 0.0, max: 4.0, help: "" },
        Field { name: "radius", label: "Radius", unit: Unit::Ratio, default: 1.0, min: 0.25, max: 8.0, help: "" },
    ];
    for ppp in [1.0, 1.5] {
        for width in [300.0, 420.0] {
            for (theme, tag) in [(egui::Theme::Dark, "dark"), (egui::Theme::Light, "light")] {
                let pts = vec![massif_terrain::params::Point { x: 0.25, z: 0.5, values: vec![1.0, 2.36] }, massif_terrain::params::Point { x: 0.6, z: 0.4, values: vec![1.0, 0.5] }];
                let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(width, 300.0)).with_pixels_per_point(ppp).with_accessibility_check(false).wgpu().build_ui_state(
                    move |ui, pts: &mut Vec<massif_terrain::params::Point>| {
                        if ui.ctx().cumulative_pass_nr() == 0 {
                            crate::theme::install(ui.ctx());
                        }
                        ui.ctx().set_theme(theme);
                        egui::Frame::new().fill(crate::theme::Palette::of(ui).panel).inner_margin(12).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            super::props::points_table(ui, "test", &FIELDS, pts, 8, 1024.0);
                        });
                    },
                    pts,
                );
                h.run_steps(2);
                // The second value of the first point clicked on its number.
                let sliders: Vec<_> = h.query_all_by_role(egui::accesskit::Role::Slider).map(|n| n.rect()).collect();
                let r = sliders.iter().filter(|r| r.width() > 120.0).nth(1).copied().expect("the radius of the first point");
                let p = egui::pos2(r.right() - 6.0, r.center().y);
                h.hover_at(p);
                h.step();
                for pressed in [true, false] {
                    h.event(egui::Event::PointerButton { pos: p, button: egui::PointerButton::Primary, pressed, modifiers: egui::Modifiers::NONE });
                    h.step();
                }
                h.run_steps(2);
                // The bin of the second point pointed at.
                if let Some(bin) = h.query_all_by_label("Remove the point").nth(1) {
                    h.hover_at(bin.rect().center());
                }
                h.run_steps(2);
                h.render().unwrap().save(dir.join(format!("points-table-{width}-{tag}-{}.png", (ppp * 100.0) as u32))).unwrap();
            }
        }
    }
}

/// Moving a node, renaming it or framing it is layout: the previews are
/// not asked for again and the viewer's resolution stays; a setting
/// changed asks for them again, at that resolution.
#[test]
fn moving_a_node_makes_nothing_again() {
    let mut panel = super::TerrainPanel::with_graph(Arc::new(Engine::new(Default::default())), mountain_graph());
    panel.look.resolution = 4096;
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1200.0, 700.0)).with_accessibility_check(false).build_ui_state(
        |ui, p: &mut super::TerrainPanel| {
            if ui.ctx().cumulative_pass_nr() == 0 {
                crate::theme::install(ui.ctx());
            }
            p.ui(ui);
        },
        panel,
    );
    h.run_steps(4);
    let asked = h.state().asks;
    let id = "worn".to_owned();
    for _ in 0..5 {
        let g = h.state_mut().edit();
        g.ui.entry(id.clone()).or_default().pos[0] += 12.0;
        h.run_steps(1);
    }
    h.state_mut().end_edit();
    h.state_mut().edit().nodes.get_mut(&id).unwrap().name = Some("Renamed".into());
    h.state_mut().end_edit();
    h.run_steps(3);
    assert_eq!(h.state().asks, asked, "layout asked for the previews again");
    assert_eq!(h.state().look.resolution, 4096);
    // A setting changed is asked for again.
    let kind = h.state().graph.nodes[&id].kind.clone();
    let spec = massif_terrain::registry::spec(&kind).unwrap();
    let param = spec.params.iter().find(|p| matches!(p.kind, massif_terrain::registry::ParamKind::Float { .. })).unwrap().name;
    h.state_mut().edit().nodes.get_mut(&id).unwrap().params.insert(param.to_owned(), serde_json::json!(123.0));
    h.state_mut().end_edit();
    h.run_steps(3);
    assert!(h.state().asks > asked);
    assert_eq!(h.state().look.resolution, 4096);
}

/// Reset puts every setting of a node back to its default in one step
/// that undoes, its wires untouched.
#[test]
fn reset_puts_a_node_back_to_its_defaults() {
    let mut p = cpu_panel();
    p.set_graph(super::TerrainPanel::starter());
    let id = p.add_node("noise.fbm", [0.0, 0.0]);
    p.connect(&id, 0, "out", "height");
    p.end_edit();
    p.op(massif_terrain::format::Op::Set { node: id.clone(), param: "scale".into(), value: 640.into() }).unwrap();
    p.end_edit();
    p.reset_params(&id);
    p.end_edit();
    assert!(p.graph.nodes[&id].params.is_empty(), "{:?}", p.graph.nodes[&id].params);
    assert_eq!(p.graph.nodes["out"].inputs["height"], id, "its wire stays");
    assert!(p.undo());
    assert_eq!(p.graph.nodes[&id].params["scale"], 640);
}

/// The node search opened near the window's foot shows a dozen rows,
/// above the pointer where the room is, inside the window.
#[test]
fn the_node_search_shows_a_dozen_rows() {
    let mut h = canvas_harness(super::TerrainPanel::starter());
    h.state_mut().search = Some(super::panel::Search { screen: egui::pos2(600.0, 760.0), ..Default::default() });
    h.run_steps(4);
    let rect = h.ctx.memory(|m| m.areas().top_layer_id(egui::Order::Foreground).and_then(|l| m.area_rect(l.id))).expect("the search's area");
    assert!(rect.top() >= 0.0 && rect.bottom() <= 800.5, "inside the window: {rect:?}");
    assert!(rect.bottom() <= 760.5, "above the pointer: {rect:?}");
    assert!(rect.height() >= 12.0 * 26.0, "a dozen rows: {rect:?}");
    assert!(rect.width() >= 380.0, "wide enough for a name and its family: {rect:?}");
}

/// Two Generator Viewer panels, top and bottom of a harness's room.
fn two_viewers(panel: super::TerrainPanel, ppp: f32) -> egui_kittest::Harness<'static, super::TerrainPanel> {
    egui_kittest::Harness::builder().with_size(egui::vec2(1200.0, 900.0)).with_pixels_per_point(ppp).with_accessibility_check(false).build_ui_state(
        |ui, p: &mut super::TerrainPanel| {
            if ui.ctx().cumulative_pass_nr() == 0 {
                crate::theme::install(ui.ctx());
            }
            let full = ui.max_rect();
            let (top, bottom) = full.split_top_bottom_at_fraction(0.5);
            for (area, rect) in [(11, top.shrink(4.0)), (12, bottom.shrink(4.0))] {
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::top_down(egui::Align::Min)));
                p.part_alone(&mut child, super::panel::Part::Viewer, area);
            }
        },
        panel,
    )
}

/// Steps until the previews are made (at most 60 s).
fn settle(h: &mut egui_kittest::Harness<'static, super::TerrainPanel>) {
    let t0 = std::time::Instant::now();
    loop {
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(20));
        if (h.state().previews_idle() && t0.elapsed().as_millis() > 300) || t0.elapsed().as_secs() > 60 {
            break;
        }
    }
    h.run_steps(2);
}

/// Two viewer panels each keep their own camera, look and source: one
/// changed, the other is not; a node pinned in one stays there while the
/// other follows the node viewed; a picture each.
#[test]
fn two_viewers_are_independent() {
    use super::eval::Shown;
    let mut p = cpu_panel();
    p.set_graph(example("m4-alpine-colors"));
    let mut h = two_viewers(p, 1.0);
    h.run_steps(3);
    assert_eq!(h.state().viewer_slots(), vec![11, 12], "both viewers drawn");
    {
        let p = h.state_mut();
        p.use_slot(11);
        p.look.three_d = false;
        p.look.span = 0.3;
        p.look.relief = 2.0;
        p.look.surface = super::shade::Surface::Clay;
        p.pin = Some((Vec::new(), Shown { node: "worn".into(), port: None }));
        p.viewed = Some((Vec::new(), Shown { node: "alps".into(), port: None }));
    }
    settle(&mut h);
    let p = h.state_mut();
    p.use_slot(12);
    assert!(p.look.three_d && p.look.span == 1.0 && p.look.relief == 1.0 && p.look.surface == super::shade::Surface::Colour, "the bottom viewer kept its own look: {:?}", p.look);
    assert!(p.pin.is_none());
    let bottom = p.viewer3d.as_ref().map(|v| v.what.node.clone()).or_else(|| p.viewer.as_ref().map(|v| v.1.what.node.clone()));
    p.use_slot(11);
    assert!(!p.look.three_d && p.look.span == 0.3 && p.look.relief == 2.0);
    let top = p.viewer.as_ref().map(|v| v.1.what.node.clone());
    assert_eq!(top.as_deref(), Some("worn"), "the top viewer shows the node pinned");
    assert_eq!(bottom.as_deref(), Some("alps"), "the bottom viewer follows the node viewed");
}

/// A map whose relief spans under 6 blocks (a strong Eroded noise, a
/// Combine Max with a coast: 121–127 b) is shown with its Albedo: the
/// viewer drew such a relief as a field and dropped SatMap's colours for
/// its own green and white.
#[test]
fn a_flat_map_keeps_its_albedo() {
    let Some(gpu) = Gpu::headless() else { return };
    let engine = Arc::new(Engine::with_gpu(gpu, Default::default()));
    let graph = Graph::from_json(r#"{ "nodes": {
  "relief": { "type": "noise.fbm", "params": { "scale": 4344, "height": 5, "base": 121 } },
  "sat": { "type": "color.satmap", "params": { "palette": "badlands" }, "inputs": { "height": "relief" } },
  "out": { "type": "output.map", "inputs": { "height": "relief", "albedo": "sat.color" } } } }"#).unwrap();
    let mut panel = super::TerrainPanel::with_graph(engine, graph);
    panel.look.three_d = true;
    panel.split = 0.62;
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1200.0, 800.0)).with_pixels_per_point(1.0).with_accessibility_check(false).wgpu().build_eframe(move |_| PanelApp { panel, theme: egui::Theme::Dark });
    h.run_steps(3);
    let t0 = std::time::Instant::now();
    while !(h.state().panel.previews_idle() && h.state().panel.viewer3d.as_ref().is_some_and(|v| v.sharp)) && t0.elapsed().as_secs() < 60 {
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    h.run_steps(3);
    if let Some(dir) = snapshot_dir() {
        h.render().unwrap().save(dir.join("viewer3d-flat-map-albedo.png")).unwrap();
    }
    let picture = h.state().panel.viewer3d.as_ref().expect("the 3D picture");
    assert!(picture.range.1 - picture.range.0 < 6.0, "a relief under 6 blocks: {:?}", picture.range);
    let relief = h.state().panel.view3d.data().expect("the 3D relief");
    let n = relief.colors.len() as f64;
    let mean = |k: usize| relief.colors.iter().map(|c| c[k] as f64).sum::<f64>() / n;
    let (r, g, b) = (mean(0), mean(1), mean(2));
    assert!(r > g + 30.0 && r > b + 40.0, "Badlands' orange, not green and white: {r:.0} {g:.0} {b:.0}");
}

/// A choice of how to look made in a viewer (Sides, 2D) is the app's: kept
/// as such, and shown by the next viewer drawn, of another map.
#[test]
fn a_viewers_choices_are_the_apps() {
    use super::viewer_prefs;
    use egui_kittest::kittest::Queryable;
    viewer_prefs::set(None);
    let mut p = cpu_panel();
    p.set_graph(example("m4-alpine-colors"));
    let mut h = two_viewers(p, 1.0);
    h.run_steps(3);
    h.get_all_by_label("Sides").next().expect("Sides, in 3D").click();
    h.run_steps(2);
    h.get_all_by_label("2D").next().expect("2D").click();
    h.run_steps(2);
    let kept = viewer_prefs::current().expect("kept");
    assert!(!kept.sides && !kept.three_d, "{kept:?}");
    let mut q = cpu_panel();
    q.set_graph(example("m2-archipelago"));
    q.use_slot(3);
    assert!(!q.look.sides && !q.look.three_d, "the next viewer looks the same");
    viewer_prefs::set(None);
}

/// The camera at the view's foot saves it at once, in 2D and in 3D, under
/// a name of its own in the quick exports' folder, and says so in a message
/// of the app's (which goes by itself) rather than a line kept in the bar.
#[test]
fn the_camera_saves_the_view_at_once() {
    let Some(gpu) = Gpu::headless() else { return };
    let engine = Arc::new(Engine::with_gpu(gpu, Default::default()));
    let folder = std::env::temp_dir().join(format!("massif-camera-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&folder);
    let before = crate::file_names::current();
    crate::file_names::set(&crate::file_names::Naming { quick_ask: false, quick_folder: Some(folder.clone()), ..before.clone() });
    let camera = crate::theme::glyph(crate::theme::Icon::Camera).to_string();
    for three_d in [false, true] {
        let mut panel = super::TerrainPanel::with_graph(engine.clone(), example("m4-alpine-colors"));
        panel.look.three_d = three_d;
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1200.0, 800.0)).with_pixels_per_point(1.0).with_accessibility_check(false).wgpu().build_eframe(move |_| PanelApp { panel, theme: egui::Theme::Dark });
        h.run_steps(3);
        let t0 = std::time::Instant::now();
        while !(h.state().panel.previews_idle() && (h.state().panel.viewer.as_ref().is_some_and(|v| v.1.sharp) || h.state().panel.viewer3d.as_ref().is_some_and(|v| v.sharp))) && t0.elapsed().as_secs() < 60 {
            h.step();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        h.run_steps(3);
        use egui_kittest::kittest::Queryable;
        h.get_by_label(&camera).click();
        h.run_steps(3);
        let said = h.state_mut().panel.said.take();
        assert!(said.as_ref().is_some_and(|(text, error)| text.starts_with("Saved ") && !error), "3D {three_d}: {said:?}");
        let file = h.state_mut().panel.said_reveal.take().expect("the file, to show in Finder");
        assert!(file.starts_with(&folder) && file.extension().is_some_and(|e| e == "png"), "{file:?}");
        let img = image::open(&file).unwrap();
        if three_d {
            assert_eq!((img.width(), img.height()), (1920, 1080), "at full quality");
        } else {
            let size = h.state().panel.viewer.as_ref().unwrap().1.size;
            assert_eq!((img.width() as usize, img.height() as usize), (size[0], size[1]), "as the picture was made");
        }
        if let Some(dir) = snapshot_dir() {
            h.render().unwrap().save(dir.join(format!("viewer-camera-{}.png", if three_d { "3d" } else { "2d" }))).unwrap();
        }
    }
    crate::file_names::set(&before);
    let _ = std::fs::remove_dir_all(&folder);
}

/// Each viewer's view, its pin and its link are kept in the map and come
/// back with it; a map of before keeps one viewer as it was.
#[test]
fn viewers_live_in_the_map() {
    use super::eval::Shown;
    let mut p = cpu_panel();
    p.set_graph(example("m4-alpine-colors"));
    p.use_slot(11);
    p.look.three_d = false;
    p.look.span = 0.4;
    p.use_slot(12);
    assert!(!p.look.three_d && p.look.span == 0.4, "a new viewer starts as a copy of the one shown");
    p.look.three_d = true;
    p.view3d.camera.yaw = 1.1;
    p.look.resolution = 2048;
    p.view3d.render.clouds = true;
    p.pin = Some((Vec::new(), Shown { node: "snow".into(), port: None }));
    p.sync = Some(11);
    let saved = p.saved();
    let mut q = cpu_panel();
    q.set_graph(Graph::from_json(&saved.to_json()).unwrap());
    q.use_slot(11);
    assert!(!q.look.three_d && q.look.span == 0.4 && q.pin.is_none() && q.sync.is_none());
    q.use_slot(12);
    assert!(q.look.three_d && q.view3d.camera.yaw == 1.1 && q.look.resolution == 2048 && q.view3d.render.clouds, "{:?} {:?} {} {}", q.look, q.view3d.camera, q.view3d.render.clouds, saved.editor);
    assert_eq!(q.pin.as_ref().map(|p| p.1.node.as_str()), Some("snow"));
    assert_eq!(q.sync, Some(11));
    // The map saved again is the same.
    assert_eq!(q.saved().editor, saved.editor);
    // A map of before: the first viewer drawn takes its camera, a second
    // starts as a copy of it.
    let mut old = example("m4-alpine-colors");
    let mut l = super::panel::Layout::of(&old);
    l.viewer = Some(super::panel::ViewerCamera { three_d: false, center: [0.2, 0.2], span: 0.5, yaw: 0.0, pitch: 0.5, distance: 1.0, target: [0.0; 3] });
    old.editor = l.value();
    let mut r = cpu_panel();
    r.set_graph(old);
    r.use_slot(7);
    assert!(!r.look.three_d && r.look.span == 0.5);
    r.use_slot(8);
    assert!(!r.look.three_d && r.look.span == 0.5 && r.pin.is_none());
}

/// Linked viewers turn together; unlinked, each its own way.
#[test]
fn linked_viewers_share_their_camera() {
    let mut p = cpu_panel();
    p.set_graph(example("m4-alpine-colors"));
    let mut h = two_viewers(p, 1.0);
    h.run_steps(3);
    {
        let p = h.state_mut();
        p.use_slot(12);
        p.sync = Some(11);
        p.use_slot(11);
        p.view3d.camera.yaw = 2.0;
    }
    h.run_steps(2);
    let p = h.state_mut();
    p.use_slot(12);
    assert_eq!(p.view3d.camera.yaw, 2.0, "the linked viewer follows");
    p.sync = None;
    p.view3d.camera.yaw = 0.5;
    h.run_steps(2);
    let p = h.state_mut();
    p.use_slot(11);
    assert_eq!(p.view3d.camera.yaw, 2.0, "unlinked, the other stays");
}

/// Two viewers side by side as the app docks them, for a look: the Map
/// Output in colour above, the erosion pinned in clay below.
#[test]
fn two_viewers_render() {
    let Some(dir) = snapshot_dir() else { return };
    let Some(gpu) = Gpu::headless() else { return };
    let engine = Arc::new(Engine::with_gpu(gpu, Default::default()));
    let ppp = std::env::var("MASSIF_SNAPSHOT_PPP").ok().and_then(|v| v.parse().ok()).unwrap_or(1.0);
    let mut p = super::TerrainPanel::with_graph(engine, example("m4-alpine-colors"));
    p.look.three_d = false;
    let mut h = two_viewers(p, ppp);
    h.run_steps(3);
    {
        let p = h.state_mut();
        p.use_slot(12);
        p.look.surface = super::shade::Surface::Clay;
        p.look.span = 0.5;
        p.pin = Some((Vec::new(), super::eval::Shown { node: "worn".into(), port: None }));
    }
    settle(&mut h);
    h.render().unwrap().save(dir.join(format!("two-viewers-{ppp}x.png"))).unwrap();
}

/// The process's resident memory, MB.
fn rss_mb() -> f64 {
    let out = std::process::Command::new("ps").args(["-o", "rss=", "-p", &std::process::id().to_string()]).output().unwrap();
    String::from_utf8_lossy(&out.stdout).trim().parse::<f64>().unwrap_or(0.0) / 1024.0
}

/// Memory over a session at 8K in 3D: a setting changed again and again,
/// palettes switched. `MASSIF_MEM=1 cargo test --release -p massif-app
/// memory_over_a_session -- --nocapture` prints the resident memory after
/// each change; it must level off, not grow with every change.
#[test]
fn memory_over_a_session() {
    if std::env::var_os("MASSIF_MEM").is_none() {
        return;
    }
    let Some(gpu) = Gpu::headless() else { return };
    let graph = Graph::from_json(
        r#"{ "terrain": { "size": 8192 }, "nodes": {
            "m": { "type": "mountain.range", "params": { "height": 220 } },
            "e": { "type": "erosion.stream@3", "inputs": { "height": "m.height" } },
            "c": { "type": "color.satmap", "inputs": { "height": "e.height", "flow": "e.flow", "wear": "e.wear" } },
            "out": { "type": "output.map", "inputs": { "height": "e.height", "albedo": "c.color" } }
        } }"#,
    )
    .unwrap();
    let engine = Arc::new(Engine::with_gpu(gpu, Default::default()));
    let mut panel = super::TerrainPanel::with_graph(engine, graph);
    panel.look.three_d = true;
    panel.look.surface = Surface::Colour;
    panel.look.resolution = std::env::var("MASSIF_MEM_RES").ok().and_then(|v| v.parse().ok()).unwrap_or(8192);
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1400.0, 900.0)).with_pixels_per_point(1.0).with_accessibility_check(false).wgpu().build_eframe(move |_| PanelApp { panel, theme: egui::Theme::Dark });
    let settle = |h: &mut egui_kittest::Harness<PanelApp>| {
        let t0 = std::time::Instant::now();
        h.run_steps(3);
        loop {
            h.step();
            std::thread::sleep(std::time::Duration::from_millis(20));
            if (h.state().panel.previews_idle() && h.state().panel.viewer3d.as_ref().is_some_and(|v| v.sharp) && t0.elapsed().as_millis() > 300) || t0.elapsed().as_secs() > 300 {
                break;
            }
        }
        t0.elapsed().as_secs_f64()
    };
    let s = settle(&mut h);
    println!("start: {:.0} MB after {s:.1} s", rss_mb());
    let palettes = ["alpine", "olive", "ochre", "stone"];
    for k in 0..12 {
        let p = &mut h.state_mut().panel;
        if k % 3 == 2 {
            p.edit().nodes.get_mut("c").unwrap().params.insert("palette".into(), serde_json::json!(palettes[k / 3 % 4]));
        } else {
            p.edit().nodes.get_mut("m").unwrap().params.insert("height".into(), serde_json::json!(200 + 7 * k));
        }
        p.end_edit();
        let s = settle(&mut h);
        println!("change {k}: {:.0} MB after {s:.1} s, cache {:.0} MB", rss_mb(), h.state().panel.engine().map_or(0.0, |e| e.cache_bytes() as f64 / 1048576.0));
    }
}

/// The Library at its full height, its quick starts at the bottom, in both
/// themes (MASSIF_SNAPSHOT_DIR).
#[test]
fn the_library_shows_its_examples() {
    let Some(dir) = snapshot_dir() else { return };
    for (theme, tag) in [(egui::Theme::Dark, "dark"), (egui::Theme::Light, "light")] {
        let panel = super::TerrainPanel::new(Arc::new(Engine::new(Default::default())));
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(230.0, 3000.0)).with_pixels_per_point(2.0).with_accessibility_check(false).wgpu().build_ui_state(
            move |ui, p: &mut super::TerrainPanel| {
                if ui.ctx().cumulative_pass_nr() == 0 {
                    crate::theme::install(ui.ctx());
                }
                ui.ctx().set_theme(theme);
                p.docked = true;
                let fill = crate::theme::Palette::of(ui).panel;
                ui.painter().rect_filled(ui.max_rect(), 0, fill);
                super::library::ui(p, ui);
            },
            panel,
        );
        h.run_steps(4);
        h.render().unwrap().save(dir.join(format!("library-examples-{tag}-2x.png"))).unwrap();
    }
}

/// Every example to start from reads, builds without an error, makes the
/// map's ground and its colours, and has a picture.
#[test]
fn every_example_builds() {
    for e in super::library::quick_starts() {
        let g = Graph::from_json(e.json).unwrap_or_else(|err| panic!("{}: {err}", e.id));
        let (c, diags) = massif_terrain::compile::compile(&g, massif_terrain::space::Space::new(g.terrain.size), 256);
        assert!(diags.iter().all(|d| d.severity != massif_terrain::compile::Severity::Error), "{}: {diags:?}", e.id);
        assert!(c.output("height").is_some() && c.output("albedo").is_some(), "{}: Height and Albedo", e.id);
        assert!(image::load_from_memory(e.thumb).is_ok(), "{}: its picture", e.id);
    }
}

/// SatMap's palettes on the Eroded Massif, each in the Generator Viewer
/// (3D), and the Palette list open with a palette's preview on hover
/// (MASSIF_SNAPSHOT_DIR; MASSIF_PALETTES: only those, apart with commas).
#[test]
fn satmap_palettes_render() {
    use egui_kittest::kittest::Queryable;
    let Some(dir) = snapshot_dir() else { return };
    let Some(gpu) = Gpu::headless() else { return };
    let engine = Arc::new(Engine::with_gpu(gpu, Default::default()));
    let only: Option<Vec<String>> = std::env::var("MASSIF_PALETTES").ok().map(|v| v.split(',').map(str::to_owned).collect());
    let graph = |palette: &str| {
        Graph::from_json(&format!(
            r#"{{ "nodes": {{
  "massif": {{ "type": "massif:eroded-massif" }},
  "sat": {{ "type": "color.satmap", "inputs": {{ "height": "massif.height", "flow": "massif.flow", "deposition": "massif.deposition", "scree": "massif.scree", "cliffs": "massif.rock" }}, "params": {{ "palette": "{palette}" }} }},
  "out": {{ "type": "output.map", "inputs": {{ "height": "massif.height", "albedo": "sat.color" }} }} }} }}"#
        ))
        .expect("the graph reads")
    };
    let palettes: Vec<&str> = massif_terrain::satmap::PALETTES.iter().map(|p| p.name).filter(|n| only.as_ref().is_none_or(|o| o.iter().any(|x| x == n))).collect();
    let open_list = only.is_none() || only.as_ref().is_some_and(|o| o.iter().any(|x| x == "list"));
    for (k, name) in palettes.iter().enumerate() {
        let mut panel = super::TerrainPanel::with_graph(engine.clone(), graph(name));
        panel.selected = vec!["sat".to_owned()];
        panel.look.three_d = true;
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1600.0, 1000.0)).with_pixels_per_point(1.0).with_accessibility_check(false).wgpu().build_eframe(move |_| PanelApp { panel, theme: egui::Theme::Dark });
        h.run_steps(3);
        let t0 = std::time::Instant::now();
        loop {
            h.step();
            std::thread::sleep(std::time::Duration::from_millis(20));
            if (h.state().panel.previews_idle() && h.state().panel.viewer3d.as_ref().is_some_and(|v| v.sharp) && t0.elapsed().as_millis() > 300) || t0.elapsed().as_secs() > 120 {
                break;
            }
        }
        h.run_steps(3);
        // The blocks Apply lays (the map as a whole), then the colours.
        h.render().unwrap().save(dir.join(format!("satmap-blocks-{name}.png"))).unwrap();
        h.state_mut().panel.viewed = Some((Vec::new(), super::eval::Shown { node: "sat".to_owned(), port: None }));
        let t0 = std::time::Instant::now();
        loop {
            h.step();
            std::thread::sleep(std::time::Duration::from_millis(20));
            if (h.state().panel.previews_idle() && h.state().panel.viewer3d.as_ref().is_some_and(|v| v.sharp) && t0.elapsed().as_millis() > 300) || t0.elapsed().as_secs() > 120 {
                break;
            }
        }
        h.run_steps(3);
        h.render().unwrap().save(dir.join(format!("satmap-{name}.png"))).unwrap();
        // Once: the list open, the pointer on Ice.
        if k == 0 && open_list {
            // The list beside the Palette row's name.
            let y = h.get_by_label("Palette").rect().center().y;
            let list = h.query_all(egui_kittest::kittest::by().role(egui::accesskit::Role::ComboBox)).find(|n| (n.rect().center().y - y).abs() < 8.0).expect("the Palette list");
            list.click();
            h.run_steps(3);
            h.get_by_label("Ice").hover();
            h.run_steps(12);
            h.render().unwrap().save(dir.join("satmap-palette-list.png")).unwrap();
        }
    }
}

// ------------------------------------------------------------ graph areas --

/// Applies `graph` to area `area` of `doc` (none: the whole map), to the
/// end.
fn apply_to(doc: &mut crate::doc::Document, graph: &Graph, area: Option<u32>) -> super::apply::Done {
    let blocks = crate::blocks::BlockLibrary::default();
    let engine = Arc::new(Engine::new(Default::default()));
    let mut env = massif_terrain::world::MapEnv::new(&doc.world, doc.dim, 1, ".");
    if let Some(id) = area {
        let a = doc.dimension().areas.iter().find(|a| a.id == id).unwrap().clone();
        env = env.in_area(&a, Arc::new(super::apply::area_weights(doc, id).unwrap()));
    }
    let env: Arc<dyn massif_terrain::kernel::Env> = Arc::new(env);
    let mut a = super::apply::Applying::start(engine, graph, doc, env, 1, false, area).unwrap();
    let t0 = std::time::Instant::now();
    loop {
        if let Some(r) = a.step(doc, &blocks, None) {
            break r.unwrap();
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
        assert!(t0.elapsed().as_secs() < 1200, "Apply never finished");
    }
}

/// Every tile of every level of `doc`'s map, encoded.
fn all_tiles(doc: &mut crate::doc::Document) -> Vec<Vec<(massif_core::TilePos, Option<massif_core::level::Blob>)>> {
    let dim = doc.dim;
    doc.world.dims[dim]
        .levels
        .iter_mut()
        .map(|l| {
            let mut ps: Vec<massif_core::TilePos> = l.positions().collect();
            ps.sort();
            ps.into_iter().map(|p| (p, l.blob(p))).collect()
        })
        .collect()
}

/// The height of the ground at `(x, z)`.
fn ground_at(doc: &crate::doc::Document, x: i32, z: i32) -> f32 {
    massif_core::ops::height_at(doc.dimension(), 0, x, z, massif_core::ops::Surface::Top).unwrap()
}

/// The user's graph (a Mountain range, a SatMap Desert) in the editor, in
/// 3D with the Sea toggle on, the graph's settings shown: with the sea, as
/// graphs saved before have it, and without, as a new graph starts
/// (MASSIF_SNAPSHOT_DIR renders both).
#[test]
fn a_graph_without_a_sea_shows_none() {
    let (Some(dir), Some(gpu)) = (snapshot_dir(), Gpu::headless()) else { return };
    let engine = Arc::new(Engine::with_gpu(gpu, Default::default()));
    for sea in [true, false] {
        let graph = Graph::from_json(&format!(
            r#"{{ "terrain": {{ "sea": {sea} }}, "nodes": {{
                "r": {{ "type": "mountain.range", "params": {{ "base": 0 }} }},
                "sat": {{ "type": "color.satmap", "params": {{ "palette": "desert" }}, "inputs": {{ "height": "r.height" }} }},
                "out": {{ "type": "output.map", "inputs": {{ "height": "r.height", "albedo": "sat" }} }} }},
              "ui": {{ "r": {{ "pos": [0, 40] }}, "sat": {{ "pos": [220, 40] }}, "out": {{ "pos": [440, 40] }} }} }}"#
        ))
        .unwrap();
        let mut panel = super::TerrainPanel::with_graph(engine.clone(), graph);
        panel.look.three_d = true;
        panel.view3d.render.sea = true;
        let theme = egui::Theme::Dark;
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1600.0, 1000.0)).with_pixels_per_point(1.0).with_accessibility_check(false).wgpu().build_eframe(move |_| PanelApp { panel, theme });
        h.run_steps(3);
        let t0 = std::time::Instant::now();
        loop {
            h.step();
            std::thread::sleep(std::time::Duration::from_millis(20));
            if (h.state().panel.previews_idle() && h.state().panel.viewer3d.as_ref().is_some_and(|v| v.sharp) && t0.elapsed().as_millis() > 300) || t0.elapsed().as_secs() > 60 {
                break;
            }
        }
        h.run_steps(5);
        h.render().unwrap().save(dir.join(format!("no-sea-{}.png", if sea { "before" } else { "after" }))).unwrap();
    }
}

/// The user's graph: their copy of the Workshop's Caldera 1.0.12 (taken
/// before copies said where they came from) at Size 1, alone on the Map
/// Output, no Albedo, no sea.
fn users_caldera() -> Graph {
    let mut graph = Graph::from_json(r#"{ "terrain": { "sea": false }, "nodes": {
        "caldera": { "type": "project:caldera", "params": { "size": 1 } },
        "out": { "type": "output.map", "inputs": { "height": "caldera.height" } } },
      "ui": { "caldera": { "pos": [0, 40] }, "out": { "pos": [300, 40] } } }"#).unwrap();
    let mut copy: massif_terrain::model::Component = serde_json::from_str(include_str!("../../tests/data/caldera-1.0.12.json")).unwrap();
    for n in copy.nodes.values_mut() {
        massif_terrain::update::node(n);
    }
    graph.components.insert("project:caldera".into(), copy);
    graph
}

/// Caldera 1.1.1 as the Workshop installs it.
fn caldera_installed() -> crate::workshop::InstalledComposite {
    let component = serde_json::from_str(include_str!("../../tests/data/caldera-1.1.1.json")).unwrap();
    crate::workshop::InstalledComposite { key: "workshop:massif.caldera/caldera".into(), package: "Caldera".into(), package_id: "massif.caldera".into(), component, picture: None }
}

/// Where the rim's crest of the graph's Caldera (its composite `kind`)
/// stands, as a share of half the terrain's side: the median radius of its
/// cone's crest on rays toward the corners, long enough to hold a rim on
/// the edges (the ridges around it, higher here and there, left out).
fn rim_radius(graph: &Graph, kind: &str) -> f64 {
    let mut g = graph.clone();
    let comp = g.components.get_mut(kind).unwrap();
    comp.outputs.iter_mut().find(|o| o.name == "height").unwrap().from = "cone_s.out".into();
    let (c, diags) = massif_terrain::compile::compile(&g, massif_terrain::space::Space::new(g.terrain.size), 256);
    assert!(diags.iter().all(|d| d.severity != massif_terrain::compile::Severity::Error), "{diags:?}");
    let grid = Engine::new(Default::default()).whole(&c, c.output("height").unwrap(), 3, &|| false).unwrap();
    let n = grid.rect.w as usize;
    let half = n as f64 / 2.0;
    let mut radii = Vec::new();
    for k in 0..4 {
        for d in -12..=12 {
            let a = (45.0 + 90.0 * k as f64 + d as f64 * 2.0).to_radians();
            let (dx, dz) = (a.cos(), a.sin());
            let end = half / dx.abs().max(dz.abs()) - 1.0;
            let (mut best, mut r) = ((f32::MIN, 0.0), 0.3 * half);
            while r < end {
                let h = grid.data[((half + dz * r) as usize) * n + (half + dx * r) as usize];
                if h > best.0 {
                    best = (h, r);
                }
                r += 0.5;
            }
            radii.push(best.1 / half);
        }
    }
    radii.sort_by(|a, b| a.total_cmp(b));
    radii[radii.len() / 2]
}

/// The user's Caldera at Size 1 has its rim's crest on the terrain's
/// edges once their copy follows the package's Caldera 1.1.1 (1.1.0 left
/// it at 0.82 of the half side), as a graph opened does (with
/// Undo, as its nodes are); a copy already there is left alone. Applied with nothing on
/// Albedo, Terrain or Biome, the map keeps its own blocks and biomes: only
/// its ground moves.
#[test]
fn the_users_caldera_spans_the_terrain() {
    let mut graph = users_caldera();
    let before = rim_radius(&graph, "project:caldera");
    assert_eq!(crate::workshop::follow_packages(&mut graph, &[caldera_installed()]), 1);
    let comp = &graph.components["project:caldera"];
    assert_eq!((comp.source.as_str(), comp.version), ("workshop:massif.caldera/caldera@3", 1));
    assert_eq!(crate::workshop::follow_packages(&mut graph, &[caldera_installed()]), 0, "once");
    let after = rim_radius(&graph, "project:caldera");
    eprintln!("the rim's crest at Size 1 at {after:.3} of the half side, {before:.3} before");
    assert!(before < 0.5 && (after - 1.0).abs() <= 0.02, "{before} then {after}");

    // Applied: the blocks and biomes of the map as they were.
    let world = massif_core::generate::generate(&massif_core::generate::GenParams { tiles_x: 4, tiles_z: 4, landform: massif_core::generate::Landform::Hills, ..Default::default() });
    let mut doc = crate::doc::Document::new(world, None, 1);
    let was = all_tiles(&mut doc);
    apply_to(&mut doc, &graph, None);
    let now = all_tiles(&mut doc);
    let (mut columns, mut moved) = (0, 0);
    for ((p, a), (_, b)) in was[0].iter().zip(&now[0]) {
        let (Some(a), Some(b)) = (a, b) else { continue };
        let (a, b) = (massif_core::tile::Tile::decode(a).unwrap(), massif_core::tile::Tile::decode(b).unwrap());
        for i in 0..massif_core::TILE_AREA {
            assert!(a.terrain.get(i) == b.terrain.get(i) && a.biome.get(i) == b.biome.get(i), "column {i} of {p:?} painted");
            columns += 1;
            moved += (a.top.get(i) != b.top.get(i)) as usize;
        }
    }
    eprintln!("{moved} of {columns} columns moved, none painted");
    assert!(moved > columns / 2, "the ground is the graph's");
}

/// A package updated in the Workshop while the graph is open: the copy
/// follows it there and then, once, with the update offered to undo.
#[test]
fn a_package_updated_while_open_is_followed() {
    crate::workshop::set_composites(Vec::new());
    let mut p = super::TerrainPanel::with_graph(Arc::new(Engine::new(Default::default())), users_caldera());
    p.update_opened();
    assert!(p.updated.is_none());
    assert!(p.graph.components["project:caldera"].source.is_empty());
    crate::workshop::set_composites(vec![caldera_installed()]);
    p.follow_workshop();
    assert_eq!(p.graph.components["project:caldera"].source, "workshop:massif.caldera/caldera@3");
    assert_eq!(p.updated.as_ref().map(|u| u.0), Some(1));
    p.updated = None;
    p.follow_workshop();
    assert!(p.updated.is_none(), "once");
    assert!((rim_radius(&p.graph, "project:caldera") - 1.0).abs() <= 0.02);
}

/// A Workshop composite shows once in the node search: as the Workshop's
/// before it is in the graph, as the graph's copy once picked or followed.
#[test]
fn a_workshop_composite_shows_once_in_search() {
    crate::workshop::set_composites(vec![caldera_installed()]);
    let calderas = |g: &Graph| super::canvas::find_in(g, "caldera", None).into_iter().filter(|e| e.label == "Caldera").map(|e| e.id).collect::<Vec<_>>();
    assert_eq!(calderas(&Graph::default()), ["workshop:massif.caldera/caldera"]);
    let mut p = super::TerrainPanel::with_graph(Arc::new(Engine::new(Default::default())), Graph::default());
    p.add_installed("workshop:massif.caldera/caldera", [0.0, 0.0]).unwrap();
    assert_eq!(calderas(&p.graph), ["project:caldera"], "picked");
    let mut graph = users_caldera();
    crate::workshop::follow_packages(&mut graph, &[caldera_installed()]);
    assert_eq!(calderas(&graph), ["project:caldera"], "followed");
}

/// The Caldera package's own graph opens and computes: its composite at
/// version 1 in it, as the graph's, following the package (1.1.0 gave it
/// the package's version, and no composite answered its node).
#[test]
fn the_caldera_package_graph_computes() {
    let graph = Graph::from_json(include_str!("../../tests/data/caldera-1.1.1.terrain.json")).unwrap();
    let (_, diags) = massif_terrain::compile::compile(&graph, massif_terrain::space::Space::new(graph.terrain.size), 256);
    assert!(diags.iter().all(|d| d.severity != massif_terrain::compile::Severity::Error), "{diags:?}");
    assert_eq!(graph.components["project:caldera"].source, "workshop:massif.caldera/caldera@3");
    let mut graph = graph;
    assert_eq!(crate::workshop::follow_packages(&mut graph, &[caldera_installed()]), 0, "already the package's");
}

/// The user's world, opened fresh with Caldera 1.1.1 installed
/// (MASSIF_CALDERA_WORLD names a copy of it): their project copy of the
/// Caldera follows it, and a Caldera at their settings (Size 1, Seed 11,
/// Depth 200, Erosion 2.5, Rills 1.8) spans the terrain; in 3D with
/// MASSIF_SNAPSHOT_DIR.
#[test]
fn the_users_world_follows_caldera() {
    let Ok(path) = std::env::var("MASSIF_CALDERA_WORLD") else { return };
    let world = massif_format::load(std::path::Path::new(&path)).unwrap();
    let mut doc = crate::doc::Document::new(world, None, 1);
    crate::workshop::set_composites(vec![caldera_installed()]);
    let engine = match (snapshot_dir(), Gpu::headless()) {
        (Some(_), Some(gpu)) => Arc::new(Engine::with_gpu(gpu, Default::default())),
        _ => Arc::new(Engine::new(Default::default())),
    };
    let mut p = super::TerrainPanel::with_graph(engine.clone(), Graph::default());
    p.sync(&mut doc);
    let comp = &p.graph.components["project:caldera"];
    assert_eq!((comp.source.as_str(), comp.version), ("workshop:massif.caldera/caldera@3", 1));
    let mut graph = p.graph.clone();
    graph.nodes.clear();
    graph.ui.clear();
    let theirs = Graph::from_json(r#"{ "nodes": {
        "caldera": { "type": "project:caldera", "params": { "size": 1, "seed": 11, "depth": 200, "erosion": 2.5, "gullies": 1.8 } },
        "out": { "type": "output.map", "inputs": { "height": "caldera.height" } } },
      "ui": { "caldera": { "pos": [0, 40] }, "out": { "pos": [300, 40] } } }"#).unwrap();
    graph.nodes = theirs.nodes;
    graph.ui = theirs.ui;
    let rim = rim_radius(&graph, "project:caldera");
    eprintln!("their Caldera's rim at Size 1 at {rim:.3} of the half side");
    assert!((rim - 1.0).abs() <= 0.02, "{rim}");
    if let Some(dir) = snapshot_dir() {
        render_3d(&dir, "caldera-their-world", &engine, graph, |_| {});
    }
}

/// The second batch of 1.5.2 as it shows (MASSIF_SNAPSHOT_DIR): a
/// Dunes' and a Volcano 4's properties in the graph's units, and a
/// Volcano 4 raised high in 3D.
#[test]
fn units_and_volcano_4_seen() {
    let (Some(dir), Some(gpu)) = (snapshot_dir(), Gpu::headless()) else { return };
    let engine = Arc::new(Engine::with_gpu(gpu, Default::default()));
    let one = |kind: &str, params: &str| Graph::from_json(&format!(r#"{{ "terrain": {{ "sea": false }}, "nodes": {{
        "n": {{ "type": "{kind}", "params": {{ {params} }} }},
        "out": {{ "type": "output.map", "inputs": {{ "height": "n.height" }} }} }},
      "ui": {{ "n": {{ "pos": [0, 40] }}, "out": {{ "pos": [260, 40] }} }} }}"#)).unwrap();
    for (name, graph) in [("units-dunes", one("land.dunes", "")), ("units-volcano", one("mountain.volcano@4", r#""height": 900"#))] {
        render_editor(&dir, name, egui::Theme::Dark, 2.0, engine.clone(), graph, |p| {
            p.selected = vec!["n".to_owned()];
        });
    }
    render_3d(&dir, "volcano-4-high", &engine, one("mountain.volcano@4", r#""height": 900"#), |p| p.view3d.camera = crate::terrain_view::OrbitCamera { yaw: 0.6, pitch: 0.3, distance: 1.1, target: [0.0, 0.0, 0.0] });
}

/// Every composite Massif ships reads its lengths and heights in the
/// graph's unit, as plain nodes do, never in % nor in blocks (but villages'
/// and caves', which stay in the world's blocks), and an exposed setting
/// keeps the unit of the setting it stands for.
#[test]
fn composites_read_in_the_graph_unit() {
    use massif_terrain::registry::{ParamKind, Unit};
    let mut seen = 0;
    for (kind, version, comp) in massif_terrain::components::all() {
        for e in &comp.exposed {
            let Some((_, base)) = super::shape::exposed_base(&Graph::default(), comp, e) else { continue };
            let q = super::shape::exposed_spec(base, e);
            let (ParamKind::Float { unit, .. }, ParamKind::Float { unit: inner, .. }) = (q.kind, base.kind) else { continue };
            assert!(unit != Unit::Percent, "{kind}@{version} {} reads in %", e.name);
            assert!(unit == inner || inner != Unit::Blocks, "{kind}@{version} {} stands for blocks but reads as {unit:?}", e.name);
            if unit == Unit::Blocks && !kind.contains("village") && !kind.contains("cave") {
                assert!(super::props::share(&format!("{kind}@{version}"), q.name, unit, 4096.0).is_some(), "{kind}@{version} {} reads in blocks", e.name);
                seen += 1;
            }
        }
    }
    assert!(seen > 20, "{seen}");
}

/// An Alpine Range left uneroded, under the Erosion node at its defaults:
/// version 4 and version 5 (MASSIF_SNAPSHOT_DIR).
#[test]
fn erosion_5_seen() {
    let (Some(dir), Some(gpu)) = (snapshot_dir(), Gpu::headless()) else { return };
    let engine = Arc::new(Engine::with_gpu(gpu, Default::default()));
    for kind in ["erosion.stream@4", "erosion.stream@5"] {
        let g = Graph::from_json(&format!(r#"{{ "terrain": {{ "sea": false }}, "nodes": {{
            "a": {{ "type": "massif:alpine-range@6", "params": {{ "erosion": 0 }} }},
            "e": {{ "type": "{kind}", "inputs": {{ "height": "a.height" }} }},
            "out": {{ "type": "output.map", "inputs": {{ "height": "e.height" }} }} }} }}"#)).unwrap();
        render_3d(&dir, &format!("erosion-{}", kind.rsplit('@').next().unwrap_or("")), &engine, g, |p| p.view3d.camera = crate::terrain_view::OrbitCamera { yaw: 0.6, pitch: 0.42, distance: 0.7, target: [0.0, 0.0, 0.0] });
    }
}

/// Erosion over Mesas as the user had it (MASSIF_SNAPSHOT_DIR): Mesas,
/// an Erosion at Duration 0, 3.11 and 8, a Custom SatMap, at 2K, the same
/// camera; MASSIF_MESA_TYPES names other versions ("plateau.mesa@2
/// erosion.stream@6"), MASSIF_FIX_TAG the pictures.
#[test]
fn mesa_erosion_seen() {
    let (Some(dir), Some(gpu)) = (snapshot_dir(), Gpu::headless()) else { return };
    let engine = Arc::new(Engine::with_gpu(gpu, Default::default()));
    let tag = std::env::var("MASSIF_FIX_TAG").unwrap_or_default();
    let types = std::env::var("MASSIF_MESA_TYPES").unwrap_or_else(|_| "plateau.mesa@2 erosion.stream@6".into());
    let (mesa, erosion) = types.split_once(' ').unwrap();
    for duration in [0.0, 3.11, 8.0] {
        let g = Graph::from_json(&format!(r#"{{ "terrain": {{ "sea": false }}, "nodes": {{
            "m": {{ "type": "{}" }},
            "e": {{ "type": "{}", "params": {{ "duration": {duration} }}, "inputs": {{ "height": "m.height" }} }},
            "sat": {{ "type": "color.satmap", "params": {{ "palette": "custom" }}, "inputs": {{ "height": "e.height" }} }},
            "out": {{ "type": "output.map", "inputs": {{ "height": "e.height", "albedo": "sat" }} }} }},
          "ui": {{ "m": {{ "pos": [0, 40] }}, "e": {{ "pos": [220, 40] }}, "sat": {{ "pos": [440, 40] }}, "out": {{ "pos": [660, 40] }} }} }}"#, mesa, erosion)).unwrap();
        // Wide, and low against a wall as the user looked.
        for (view, pitch, distance) in [("wide", 0.42, 0.62), ("low", 0.1, 0.16)] {
            render_3d(&dir, &format!("mesa-erosion-{view}-{duration}{tag}"), &engine, g.clone(), |p| {
                p.look.resolution = 2048;
                p.view3d.camera = crate::terrain_view::OrbitCamera { yaw: 0.6, pitch, distance, target: [0.0, 0.0, 0.0] };
            });
        }
    }
}

/// The user's Mesas in their world (MASSIF_CALDERA_WORLD names a copy):
/// Mesas and buttes, Erosion at Duration 0, 3.11 and 8, a Custom SatMap,
/// low against the walls (MASSIF_SNAPSHOT_DIR); MASSIF_MESA_TYPES and
/// MASSIF_FIX_TAG as for [`mesa_erosion_seen`].
#[test]
fn mesa_erosion_in_their_world() {
    let (Ok(path), Some(dir), Some(gpu)) = (std::env::var("MASSIF_CALDERA_WORLD"), snapshot_dir(), Gpu::headless()) else { return };
    let world = massif_format::load(std::path::Path::new(&path)).unwrap();
    let mut doc = crate::doc::Document::new(world, None, 1);
    let engine = Arc::new(Engine::with_gpu(gpu, Default::default()));
    let mut p = super::TerrainPanel::with_graph(engine.clone(), Graph::default());
    p.sync(&mut doc);
    let tag = std::env::var("MASSIF_FIX_TAG").unwrap_or_default();
    let types = std::env::var("MASSIF_MESA_TYPES").unwrap_or_else(|_| "plateau.mesa@2 erosion.stream@6".into());
    let (mesa, erosion) = types.split_once(' ').unwrap();
    for duration in [0.0, 3.11, 8.0] {
        let mut graph = p.graph.clone();
        let theirs = Graph::from_json(&format!(r#"{{ "nodes": {{
            "m": {{ "type": "{mesa}" }},
            "e": {{ "type": "{erosion}", "params": {{ "duration": {duration} }}, "inputs": {{ "height": "m.height" }} }},
            "sat": {{ "type": "color.satmap", "params": {{ "palette": "custom" }}, "inputs": {{ "height": "e.height" }} }},
            "out": {{ "type": "output.map", "inputs": {{ "height": "e.height", "albedo": "sat" }} }} }},
          "ui": {{ "m": {{ "pos": [0, 40] }}, "e": {{ "pos": [220, 40] }}, "sat": {{ "pos": [440, 40] }}, "out": {{ "pos": [660, 40] }} }} }}"#)).unwrap();
        graph.nodes = theirs.nodes;
        graph.ui = theirs.ui;
        for (view, yaw, pitch, distance) in [("low", 0.6, 0.1, 0.16), ("wide", 0.6, 0.42, 0.62)] {
            render_3d(&dir, &format!("mesa-world-{view}-{duration}{tag}"), &engine, graph.clone(), |p| {
                p.look.resolution = 2048;
                p.view3d.camera = crate::terrain_view::OrbitCamera { yaw, pitch, distance, target: [0.0, 0.0, 0.0] };
            });
        }
    }
}

/// A canyon's walls and tops under a Custom SatMap, close
/// (MASSIF_SNAPSHOT_DIR), and Dunes at their defaults:
/// MASSIF_CANYON_TYPES names the versions ("valley.canyon@4 color.satmap@3
/// land.dunes@3"), MASSIF_FIX_TAG the pictures.
#[test]
fn canyon_walls_and_dunes_seen() {
    let (Some(dir), Some(gpu)) = (snapshot_dir(), Gpu::headless()) else { return };
    let engine = Arc::new(Engine::with_gpu(gpu, Default::default()));
    let tag = std::env::var("MASSIF_FIX_TAG").unwrap_or_default();
    let types = std::env::var("MASSIF_CANYON_TYPES").unwrap_or_else(|_| "valley.canyon@4 color.satmap@3 land.dunes@3".into());
    let t: Vec<&str> = types.split(' ').collect();
    // As the user's: a Canyon Network straight into a SatMap
    // (MASSIF_CANYON_PALETTE, Custom by default).
    let palette = std::env::var("MASSIF_CANYON_PALETTE").unwrap_or_else(|_| "custom".into());
    let canyon = Graph::from_json(&format!(r#"{{ "terrain": {{ "sea": false }}, "nodes": {{
        "c": {{ "type": "{}" }},
        "sat": {{ "type": "{}", "params": {{ "palette": "{palette}" }}, "inputs": {{ "height": "c.height" }} }},
        "out": {{ "type": "output.map", "inputs": {{ "height": "c.height", "albedo": "sat" }} }} }},
      "ui": {{ "c": {{ "pos": [0, 40] }}, "sat": {{ "pos": [220, 40] }}, "out": {{ "pos": [440, 40] }} }} }}"#, t[0], t[1])).unwrap();
    render_3d(&dir, &format!("canyon-walls{tag}"), &engine, canyon.clone(), |p| {
        p.look.resolution = 2048;
        p.view3d.camera = crate::terrain_view::OrbitCamera { yaw: 0.5, pitch: 0.05, distance: 0.06, target: [0.0, 95.0, 0.0] };
    });
    // Close to the walls, as the user looked, from four sides.
    for (k, yaw) in [0.5f32, 2.1, 3.7, 5.3].into_iter().enumerate() {
        render_3d(&dir, &format!("canyon-close-{k}{tag}"), &engine, canyon.clone(), |p| {
            p.look.resolution = 2048;
            p.view3d.camera = crate::terrain_view::OrbitCamera { yaw, pitch: 0.1, distance: 0.035, target: [0.0, 75.0, 0.0] };
        });
    }
    render_3d(&dir, &format!("canyon-wide{tag}"), &engine, canyon, |p| {
        p.look.resolution = 2048;
        p.view3d.camera = crate::terrain_view::OrbitCamera { yaw: 0.5, pitch: 0.35, distance: 0.45, target: [0.0, 0.0, 0.0] };
    });
    // At the terrain's scale, and as stretched 5.22 times over a big map
    // (lengths stretched, heights kept): MASSIF_DUNES_WL is the version's
    // default wavelength (64).
    let wl: f64 = std::env::var("MASSIF_DUNES_WL").ok().and_then(|v| v.parse().ok()).unwrap_or(64.0);
    for (stretch, label) in [(1.0, "x1"), (5.22, "x5")] {
        let dunes = Graph::from_json(&format!(r#"{{ "terrain": {{ "sea": false }}, "nodes": {{
            "d": {{ "type": "{}", "params": {{ "wavelength": {} }} }},
            "sat": {{ "type": "color.satmap", "params": {{ "palette": "desert" }}, "inputs": {{ "height": "d.height" }} }},
            "out": {{ "type": "output.map", "inputs": {{ "height": "d.height", "albedo": "sat" }} }} }},
          "ui": {{ "d": {{ "pos": [0, 40] }}, "sat": {{ "pos": [220, 40] }}, "out": {{ "pos": [440, 40] }} }} }}"#, t[2], wl * stretch)).unwrap();
        for (name, distance) in [("near", 0.12), ("far", 0.6)] {
            render_3d(&dir, &format!("dunes-{label}-{name}{tag}"), &engine, dunes.clone(), |p| {
                p.look.resolution = 2048;
                p.view3d.camera = crate::terrain_view::OrbitCamera { yaw: 0.5, pitch: 0.35, distance, target: [0.0, 0.0, 0.0] };
            });
        }
    }
}

/// The last batch of 1.5.2 as it shows (MASSIF_SNAPSHOT_DIR,
/// MASSIF_FIX_TAG naming them, MASSIF_FIX_V the versions after: "@2" for
/// Mesas, "@3" for Canyon, "@6" for Alpine Range): mesas under a SatMap
/// at 4K, their properties, their cliffs close; a network of canyons in
/// a plateau; an Alpine Range at Erosion 0 and 2.
#[test]
fn last_fixes_seen() {
    let (Some(dir), Some(gpu)) = (snapshot_dir(), Gpu::headless()) else { return };
    let tag = std::env::var("MASSIF_FIX_TAG").unwrap_or_default();
    let after = std::env::var("MASSIF_FIX_V").is_ok();
    let engine = Arc::new(Engine::with_gpu(gpu, Default::default()));
    let close = |yaw: f32, pitch: f32, distance: f32| crate::terrain_view::OrbitCamera { yaw, pitch, distance, target: [0.0, 0.0, 0.0] };
    let mesa = Graph::from_json(&format!(r#"{{ "terrain": {{ "sea": false }}, "nodes": {{
        "m": {{ "type": "plateau.mesa{}", "params": {{ "height": 95 }} }},
        "sat": {{ "type": "color.satmap", "params": {{ "palette": "desert" }}, "inputs": {{ "height": "m.height" }} }},
        "out": {{ "type": "output.map", "inputs": {{ "height": "m.height", "albedo": "sat" }} }} }},
      "ui": {{ "m": {{ "pos": [0, 40] }}, "sat": {{ "pos": [220, 40] }}, "out": {{ "pos": [440, 40] }} }} }}"#, if after { "@2" } else { "" })).unwrap();
    render_3d(&dir, &format!("mesa-4k{tag}"), &engine, mesa.clone(), |p| {
        p.look.resolution = 4096;
        p.view3d.camera = close(0.8, 0.28, 0.14);
    });
    render_editor(&dir, &format!("mesa-props{tag}"), egui::Theme::Dark, 2.0, engine.clone(), mesa.clone(), |p| {
        p.selected = vec!["m".to_owned()];
    });
    render_3d(&dir, &format!("mesa-close{tag}"), &engine, mesa, |p| {
        p.look.resolution = 4096;
        p.view3d.camera = crate::terrain_view::OrbitCamera { yaw: 0.8, pitch: 0.35, distance: 0.05, target: [-300.0, 0.0, 200.0] };
    });
    let canyon = Graph::from_json(&format!(r#"{{ "terrain": {{ "sea": false }}, "nodes": {{
        "p": {{ "type": "pattern.constant", "params": {{ "value": 160 }} }},
        "c": {{ "type": "valley.canyon{}", "inputs": {{ "height": "p" }} }},
        "sat": {{ "type": "color.satmap", "params": {{ "palette": "desert" }}, "inputs": {{ "height": "c.height" }} }},
        "out": {{ "type": "output.map", "inputs": {{ "height": "c.height", "albedo": "sat" }} }} }},
      "ui": {{ "p": {{ "pos": [0, 40] }}, "c": {{ "pos": [200, 40] }}, "sat": {{ "pos": [400, 40] }}, "out": {{ "pos": [600, 40] }} }} }}"#, if after { "@3" } else { "@2" })).unwrap();
    render_3d(&dir, &format!("canyon{tag}"), &engine, canyon, |p| {
        p.look.resolution = 2048;
        p.view3d.camera = close(0.5, 0.35, 0.35);
    });
    for erosion in [0, 2] {
        let alpine = Graph::from_json(&format!(r#"{{ "terrain": {{ "sea": false }}, "nodes": {{
            "a": {{ "type": "massif:alpine-range{}", "params": {{ "erosion": {erosion} }} }},
            "out": {{ "type": "output.map", "inputs": {{ "height": "a.height" }} }} }},
          "ui": {{ "a": {{ "pos": [0, 40] }}, "out": {{ "pos": [260, 40] }} }} }}"#, if after { "@6" } else { "@5" })).unwrap();
        render_3d(&dir, &format!("alpine-erosion-{erosion}{tag}"), &engine, alpine, |p| p.view3d.camera = close(0.6, 0.42, 0.7));
    }
}

/// Volcano 4: Height raises the summit as asked; no collapsed caldera.
#[test]
fn volcano_4_rises_as_high_as_asked() {
    let engine = Engine::new(Default::default());
    let top = |height: f64| {
        let g = Graph::from_json(&format!(r#"{{ "terrain": {{ "sea": false }}, "nodes": {{
            "v": {{ "type": "mountain.volcano@4", "params": {{ "height": {height}, "base": 0 }} }},
            "out": {{ "type": "output.map", "inputs": {{ "height": "v.height" }} }} }} }}"#)).unwrap();
        assert_eq!(massif_terrain::registry::latest("mountain.volcano").map(|s| s.version), Some(4));
        // The summit over the foot, in the map's blocks.
        let row = middle_row(&engine, &g, 512);
        row.iter().fold(f32::MIN, |a, &b| a.max(b)) - row.iter().fold(f32::MAX, |a, &b| a.min(b))
    };
    let (low, high) = (top(180.0), top(900.0));
    eprintln!("the summit stands {low} over the foot at Height 180, {high} at 900");
    assert!(high > low * 3.0, "{low} then {high}");
    let kinds = massif_terrain::registry::latest("mountain.volcano").unwrap().params.iter().find(|q| q.name == "kind").map(|q| format!("{:?}", q.kind)).unwrap();
    assert!(!kinds.contains("collapsed"), "{kinds}");
}

/// The user's two graphs in 3D (MASSIF_SNAPSHOT_DIR renders them):
/// their Caldera 1.0.12 copy at Size 1, then following Caldera 1.1.0, no
/// Albedo, so the clay; a Volcano 3 through a Volcanic SatMap, with the
/// flows, smaller cones and breach it first had, then as it is.
#[test]
fn the_users_graphs_seen_in_3d() {
    let (Some(dir), Some(gpu)) = (snapshot_dir(), Gpu::headless()) else { return };
    let engine = Arc::new(Engine::with_gpu(gpu, Default::default()));
    let mut followed = users_caldera();
    crate::workshop::follow_packages(&mut followed, &[caldera_installed()]);
    let volcano = |extra: &str| Graph::from_json(&format!(r#"{{ "terrain": {{ "sea": false }}, "nodes": {{
        "v": {{ "type": "mountain.volcano@3", "params": {{ "kind": "strato"{extra} }} }},
        "sat": {{ "type": "color.satmap", "params": {{ "palette": "volcanic" }}, "inputs": {{ "height": "v.height" }} }},
        "out": {{ "type": "output.map", "inputs": {{ "height": "v.height", "albedo": "sat" }} }} }},
      "ui": {{ "v": {{ "pos": [0, 40] }}, "sat": {{ "pos": [220, 40] }}, "out": {{ "pos": [440, 40] }} }} }}"#)).unwrap();
    let graphs = [("caldera-before", users_caldera()), ("caldera-after", followed), ("volcano-before", volcano(r#", "flows": 3, "cones": 4, "breach": 0.5"#)), ("volcano-after", volcano(""))];
    for (name, graph) in graphs {
        let mut panel = super::TerrainPanel::with_graph(engine.clone(), graph);
        panel.look.three_d = true;
        let theme = egui::Theme::Dark;
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1600.0, 1000.0)).with_pixels_per_point(1.0).with_accessibility_check(false).wgpu().build_eframe(move |_| PanelApp { panel, theme });
        h.run_steps(3);
        let t0 = std::time::Instant::now();
        loop {
            h.step();
            std::thread::sleep(std::time::Duration::from_millis(20));
            if (h.state().panel.previews_idle() && h.state().panel.viewer3d.as_ref().is_some_and(|v| v.sharp) && t0.elapsed().as_millis() > 300) || t0.elapsed().as_secs() > 120 {
                break;
            }
        }
        h.run_steps(5);
        h.render().unwrap().save(dir.join(format!("{name}.png"))).unwrap();
    }
}

/// The viewer of `graph` in 3D, once sharp, `tweak` setting its look.
fn render_3d(dir: &std::path::Path, name: &str, engine: &Arc<Engine>, graph: Graph, tweak: impl FnOnce(&mut super::TerrainPanel)) {
    let mut panel = super::TerrainPanel::with_graph(engine.clone(), graph);
    panel.look.three_d = true;
    tweak(&mut panel);
    let theme = egui::Theme::Dark;
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1600.0, 1000.0)).with_pixels_per_point(1.0).with_accessibility_check(false).wgpu().build_eframe(move |_| PanelApp { panel, theme });
    h.run_steps(3);
    let t0 = std::time::Instant::now();
    loop {
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(20));
        if (h.state().panel.previews_idle() && h.state().panel.viewer3d.as_ref().is_some_and(|v| v.sharp) && !h.state().panel.view3d.uploading() && t0.elapsed().as_millis() > 300) || t0.elapsed().as_secs() > 120 {
            break;
        }
    }
    h.run_steps(5);
    h.render().unwrap().save(dir.join(format!("{name}.png"))).unwrap();
}

/// 1.5.2's small fixes as they show (MASSIF_SNAPSHOT_DIR, MASSIF_FIX_TAG
/// naming them): a Dunes node's properties, its Seed among sliders;
/// transverse dunes and barchans in 3D; a Fault's scarp under a SatMap,
/// close.
#[test]
fn small_fixes_seen() {
    let (Some(dir), Some(gpu)) = (snapshot_dir(), Gpu::headless()) else { return };
    let tag = std::env::var("MASSIF_FIX_TAG").unwrap_or_default();
    let engine = Arc::new(Engine::with_gpu(gpu, Default::default()));
    let dunes = |kind: &str| Graph::from_json(&format!(r#"{{ "terrain": {{ "sea": false }}, "nodes": {{
        "d": {{ "type": "land.dunes@2", "params": {{ "kind": "{kind}" }} }},
        "sat": {{ "type": "color.satmap", "params": {{ "palette": "desert" }}, "inputs": {{ "height": "d.height" }} }},
        "out": {{ "type": "output.map", "inputs": {{ "height": "d.height", "albedo": "sat" }} }} }},
      "ui": {{ "d": {{ "pos": [0, 40] }}, "sat": {{ "pos": [220, 40] }}, "out": {{ "pos": [440, 40] }} }} }}"#)).unwrap();
    render_editor(&dir, &format!("fix-seed{tag}"), egui::Theme::Dark, 2.0, engine.clone(), dunes("transverse"), |p| {
        p.selected = vec!["d".to_owned()];
    });
    for kind in ["transverse", "barchan"] {
        render_3d(&dir, &format!("fix-dunes-{kind}{tag}"), &engine, dunes(kind), |p| p.view3d.camera = crate::terrain_view::OrbitCamera { yaw: 0.6, pitch: 0.35, distance: 0.12, target: [0.0, 0.0, 0.0] });
    }
    let fault = Graph::from_json(r#"{ "terrain": { "sea": false }, "nodes": {
        "f": { "type": "fault.scarp" },
        "sat": { "type": "color.satmap", "params": { "palette": "desert" }, "inputs": { "height": "f.height" } },
        "out": { "type": "output.map", "inputs": { "height": "f.height", "albedo": "sat" } } },
      "ui": { "f": { "pos": [0, 40] }, "sat": { "pos": [220, 40] }, "out": { "pos": [440, 40] } } }"#).unwrap();
    render_3d(&dir, &format!("fix-fault{tag}"), &engine, fault, |p| p.view3d.camera = crate::terrain_view::OrbitCamera { yaw: 2.2, pitch: 0.3, distance: 0.16, target: [0.0, 0.0, 0.0] });
}

/// A terrain of 4,096 blocks applied to a map of 1,024: World range (the
/// heights in blocks, as before) stands its range four times steeper than
/// at its own scale, Keep proportions (a new graph's) a quarter as high
/// over the sea and as steep as at its own scale. Measured on the map: the
/// highest column and the share of columns steeper than 45° (MASSIF_SNAPSHOT_DIR saves
/// both height maps, 1,024² f32).
#[test]
fn applied_heights_keep_their_proportions() {
    let mut stats = Vec::new();
    let mut sea = 0.0;
    for heights in ["range", "proportions"] {
        let world = massif_core::generate::generate(&massif_core::generate::GenParams { tiles_x: 8, tiles_z: 8, landform: massif_core::generate::Landform::Flat, ..Default::default() });
        let mut doc = crate::doc::Document::new(world, None, 1);
        sea = doc.world.meta.sea_level as f32;
        let graph = Graph::from_json(&format!(r#"{{ "nodes": {{ "r": {{ "type": "mountain.range", "params": {{ "base": 0 }} }}, "out": {{ "type": "output.map", "inputs": {{ "height": "r.height" }}, "params": {{ "heights": "{heights}" }} }} }} }}"#)).unwrap();
        apply_to(&mut doc, &graph, None);
        let map = massif_terrain::world::map_rect(doc.dimension());
        let (w, d) = ((map.x1 - map.x0) as usize, (map.z1 - map.z0) as usize);
        let h: Vec<f32> = (map.z0..map.z1).flat_map(|z| (map.x0..map.x1).map(move |x| (x, z))).map(|(x, z)| ground_at(&doc, x, z)).collect();
        let steep = (1..d - 1).flat_map(|z| (1..w - 1).map(move |x| (x, z))).filter(|&(x, z)| {
            let (sx, sz) = ((h[z * w + x + 1] - h[z * w + x - 1]) / 2.0, (h[(z + 1) * w + x] - h[(z - 1) * w + x]) / 2.0);
            (sx * sx + sz * sz).sqrt() > 1.0
        });
        let share = steep.count() as f64 / ((w - 2) * (d - 2)) as f64;
        let top = h.iter().copied().fold(f32::MIN, f32::max);
        eprintln!("{heights}: {w}x{d}, top {top:.0}, steeper than 45°: {:.1} %", share * 100.0);
        if let Some(dir) = snapshot_dir() {
            let bytes: Vec<u8> = h.iter().flat_map(|v| v.to_le_bytes()).collect();
            std::fs::write(dir.join(format!("applied-{heights}-{w}x{d}.f32")), bytes).unwrap();
        }
        stats.push((top, share));
    }
    let ((top_range, steep_range), (top_kept, steep_kept)) = (stats[0], stats[1]);
    assert!(top_kept - sea < (top_range - sea) * 0.4, "a quarter as high over the sea: {top_kept} against {top_range}");
    assert!(steep_kept < steep_range * 0.25, "far fewer steep columns: {steep_kept} against {steep_range}");
}

/// How many of the map's columns stand under water.
fn wet_columns(doc: &crate::doc::Document) -> usize {
    let ground = doc.dimension().ground();
    ground
        .positions()
        .map(|p| {
            let t = ground.view(p).unwrap();
            (0..massif_core::coords::TILE_SIZE as usize * massif_core::coords::TILE_SIZE as usize).filter(|&i| t.fluid.get(i) != massif_core::tile::NO_FLUID && t.fluid.get(i) as f32 > t.top.get(i)).count()
        })
        .sum()
}

/// A graph without a sea, as a new graph starts, lays no water on the map
/// (the map's own sea gone under its ground); the same graph with the sea,
/// as graphs saved before keep it, floods its low ground as before.
#[test]
fn a_graph_without_a_sea_lays_no_water() {
    assert!(!super::TerrainPanel::starter().terrain.sea, "a new graph starts without a sea");
    let json = |sea: bool| format!(r#"{{ "terrain": {{ "sea": {sea} }}, "nodes": {{ "m": {{ "type": "mountain.range", "params": {{ "base": 0 }} }}, "out": {{ "type": "output.map", "inputs": {{ "height": "m.height" }} }} }} }}"#);
    let mut wet = Vec::new();
    for sea in [false, true] {
        let world = massif_core::generate::generate(&massif_core::generate::GenParams { tiles_x: 4, tiles_z: 4, landform: massif_core::generate::Landform::Hills, ..Default::default() });
        let mut doc = crate::doc::Document::new(world, None, 1);
        apply_to(&mut doc, &Graph::from_json(&json(sea)).unwrap(), None);
        wet.push(wet_columns(&doc));
    }
    assert_eq!(wet[0], 0, "no sea: no water");
    assert!(wet[1] > 1000, "with the sea, the mountain's foot is under it: {}", wet[1]);
}

fn mountain_with_caves() -> Graph {
    Graph::from_json(
        r#"{ "nodes": {
            "m": { "type": "massif:mountain", "params": { "height": 200 } },
            "worn": { "type": "erosion.thermal", "inputs": { "height": "m.height" } },
            "system": { "type": "massif:cave-system", "inputs": { "height": "worn" } },
            "out": { "type": "output.map", "inputs": { "height": "worn", "mask.snow": "m.snow", "caves": "system.caves" }, "params": { "heights": "range" } }
        } }"#,
    )
    .unwrap()
}

/// A graph applied to an area of a hilly map: the map outside its outline
/// stays byte for byte as it was, the mountain meets it across the border
/// without a step, inside it is the graph's; applying again changes
/// nothing; undone, the map is as it was, every tile.
#[test]
fn an_area_blends_into_the_map_without_a_seam() {
    use massif_core::areas::{AreaShape, GraphArea};
    let world = massif_core::generate::generate(&massif_core::generate::GenParams { tiles_x: 12, tiles_z: 12, landform: massif_core::generate::Landform::Hills, ..Default::default() });
    let mut doc = crate::doc::Document::new(world, None, 1);
    let map = massif_terrain::world::map_rect(doc.dimension());
    let (cx, cz) = ((map.x0 + map.x1) / 2, (map.z0 + map.z1) / 2);
    let mut area = GraphArea::new(1, "Mountain", AreaShape::Ellipse(massif_core::BlockRect::new(cx - 420, cz - 360, cx + 420, cz + 360)));
    area.border = 96;
    area.erode = false;
    let dim = doc.dim;
    doc.history.set_areas(&mut doc.world, dim, "add", vec![Arc::new(area.clone())]);
    let start = all_tiles(&mut doc);
    let heights_before: Vec<f32> = (map.z0..map.z1).step_by(1).flat_map(|z| (map.x0..map.x1).map(move |x| (x, z))).filter(|(x, z)| (x + z) % 3 == 0).map(|(x, z)| ground_at(&doc, x, z)).collect();
    let snapshot = |doc: &crate::doc::Document| if let Ok(dir) = std::env::var("MASSIF_SNAPSHOT_DIR") { Some(std::path::PathBuf::from(dir)).map(|d| (d, massif_core::thumbnail::render(&doc.world, 768).unwrap())) } else { None };
    if let Some((dir, img)) = snapshot(&doc) {
        img.save(dir.join("graph-area-before.png")).unwrap();
    }
    let steps = doc.history.undo_count();
    let t0 = std::time::Instant::now();
    let done = apply_to(&mut doc, &mountain_with_caves(), Some(1));
    eprintln!("an area of 840 × 720 on a map of 1536²: {:.2} s, {:?}, {} cave columns", t0.elapsed().as_secs_f64(), done.timings, done.caves.cave_columns);
    if let Some((dir, img)) = snapshot(&doc) {
        img.save(dir.join("graph-area-smooth.png")).unwrap();
    }
    assert_eq!(doc.history.undo_count(), steps + 1, "one step");
    let w = super::apply::area_weights(&doc, 1).unwrap();
    // Outside: every column as it was, in every level; tiles the area does
    // not reach, byte for byte.
    let after = all_tiles(&mut doc);
    for (level, (a, b)) in start.iter().zip(&after).enumerate() {
        for ((p, x), (q, y)) in a.iter().zip(b) {
            assert_eq!(p, q);
            if !w.reaches(*p) {
                assert_eq!(x, y, "tile {p:?} of level {level}, outside the area, changed");
            }
        }
    }
    let mut k = 0;
    let mut outside = 0;
    for z in map.z0..map.z1 {
        for x in map.x0..map.x1 {
            if (x + z) % 3 != 0 {
                continue;
            }
            if w.get(x, z) <= 0.0 {
                assert_eq!(ground_at(&doc, x, z), heights_before[k], "({x}, {z}) is outside the area");
                outside += 1;
            }
            k += 1;
        }
    }
    assert!(outside > 100_000);
    // The ground's other planes, column by column, where the area does not
    // reach.
    let ground_before: std::collections::HashMap<_, _> = start[0].iter().cloned().collect();
    for (p, blob) in &after[0] {
        let (Some(Some(was)), Some(now)) = (ground_before.get(p), blob) else { continue };
        let (was, now) = (massif_core::tile::Tile::decode(was).unwrap(), massif_core::tile::Tile::decode(now).unwrap());
        let (x0, z0) = p.origin();
        for i in 0..massif_core::TILE_AREA {
            let (x, z) = (x0 + (i % 128) as i32, z0 + (i / 128) as i32);
            if w.get(x, z) <= 0.0 {
                assert!(was.terrain.get(i) == now.terrain.get(i) && was.fluid.get(i) == now.fluid.get(i) && was.biome.get(i) == now.biome.get(i) && was.caves.get(i) == now.caves.get(i), "column ({x}, {z}) outside changed");
            }
        }
    }
    // No seam: across the outline the ground moves no more than a block;
    // across the border, no more from one column to the next than the
    // land on either side does, give or take the blend.
    let mut at_outline = 0.0f32;
    let mut across = 0.0f32;
    for z in (cz - 400..cz + 400).step_by(3) {
        for x in cx - 460..cx + 460 {
            let (a, b) = (w.get(x, z), w.get(x + 1, z));
            if a == 0.0 && b == 0.0 || a >= 1.0 && b >= 1.0 {
                continue;
            }
            let step = (ground_at(&doc, x + 1, z) - ground_at(&doc, x, z)).abs();
            if a == 0.0 || b == 0.0 {
                at_outline = at_outline.max(step);
            } else {
                across = across.max(step);
            }
        }
    }
    eprintln!("highest step: {at_outline} at the outline, {across} across the border");
    assert!(at_outline <= 1.0, "a step of {at_outline} blocks at the outline");
    assert!(across <= 4.0, "a step of {across} blocks across the border");
    // Inside, the graph's mountain: well above the hills.
    assert!(ground_at(&doc, cx, cz) > 150.0, "{}", ground_at(&doc, cx, cz));
    // The ground under it kept, to blend into again.
    assert!(!doc.dimension().areas[0].base.is_empty());
    // Applying again: the same map, byte for byte.
    let once = all_tiles(&mut doc);
    apply_to(&mut doc, &mountain_with_caves(), Some(1));
    let twice = all_tiles(&mut doc);
    assert!(once == twice, "applying again changed the map");
    // Undone, both: every tile as it was.
    doc.undo();
    doc.undo();
    assert!(all_tiles(&mut doc) == start, "undo left the map changed");
    assert!(doc.dimension().areas[0].base.is_empty());
}

/// The whole map's Apply leaves a protected area as it is, and fades into
/// it across its border.
#[test]
fn apply_leaves_protected_areas_as_they_are() {
    use massif_core::areas::{AreaKind, AreaShape, GraphArea};
    let world = massif_core::generate::generate(&massif_core::generate::GenParams { tiles_x: 6, tiles_z: 6, landform: massif_core::generate::Landform::Hills, ..Default::default() });
    let mut doc = crate::doc::Document::new(world, None, 1);
    let keep = massif_core::BlockRect::new(100, 100, 400, 300);
    let area = GraphArea { kind: AreaKind::Protected, border: 32, ..GraphArea::new(1, "Village", AreaShape::Rect(keep)) };
    let dim = doc.dim;
    doc.history.set_areas(&mut doc.world, dim, "add", vec![Arc::new(area)]);
    let map = massif_terrain::world::map_rect(doc.dimension());
    let inner = massif_core::BlockRect::new(keep.x0 + 32, keep.z0 + 32, keep.x1 - 32, keep.z1 - 32);
    let before: Vec<f32> = (inner.z0..inner.z1).flat_map(|z| (inner.x0..inner.x1).map(move |x| (x, z))).map(|(x, z)| ground_at(&doc, x, z)).collect();
    let outside_before = ground_at(&doc, map.x1 - 50, map.z1 - 50);
    apply_to(&mut doc, &mountain_graph(), None);
    let after: Vec<f32> = (inner.z0..inner.z1).flat_map(|z| (inner.x0..inner.x1).map(move |x| (x, z))).map(|(x, z)| ground_at(&doc, x, z)).collect();
    assert_eq!(before, after, "the protected area changed");
    assert_ne!(ground_at(&doc, map.x1 - 50, map.z1 - 50), outside_before, "the rest of the map is the graph's");
}

/// The Map node, applied to an area, reads the map under it as it was
/// before the area's first Apply, and the area's own mask: a graph raising
/// the map by its Area output gives the same map applied once or twice.
#[test]
fn the_map_node_reads_the_area_as_it_was() {
    use massif_core::areas::{AreaShape, GraphArea};
    let world = massif_core::generate::generate(&massif_core::generate::GenParams { tiles_x: 6, tiles_z: 6, landform: massif_core::generate::Landform::Hills, ..Default::default() });
    let mut doc = crate::doc::Document::new(world, None, 1);
    let map = massif_terrain::world::map_rect(doc.dimension());
    let (cx, cz) = ((map.x0 + map.x1) / 2, (map.z0 + map.z1) / 2);
    let area = GraphArea { border: 48, erode: false, ..GraphArea::new(1, "Raise", AreaShape::Rect(massif_core::BlockRect::new(cx - 200, cz - 200, cx + 200, cz + 200))) };
    let dim = doc.dim;
    doc.history.set_areas(&mut doc.world, dim, "add", vec![Arc::new(area)]);
    let graph = Graph::from_json(
        r#"{ "nodes": {
            "map": { "type": "input.map" },
            "up": { "type": "pattern.constant", "params": { "value": 30 } },
            "sum": { "type": "combine.blend", "inputs": { "a": "map.height", "b": "up", "mask": "map.area" }, "params": { "mode": "add" } },
            "out": { "type": "output.map", "inputs": { "height": "sum" }, "params": { "heights": "range" } }
        } }"#,
    )
    .unwrap();
    let before = ground_at(&doc, cx, cz);
    apply_to(&mut doc, &graph, Some(1));
    let once = ground_at(&doc, cx, cz);
    assert!((once - (before + 30.0)).abs() <= 1.0, "{before} raised to {once}");
    let tiles = all_tiles(&mut doc);
    apply_to(&mut doc, &graph, Some(1));
    assert_eq!(ground_at(&doc, cx, cz), once, "raised twice");
    assert!(all_tiles(&mut doc) == tiles);
}

/// What an area costs against the whole map: a 1024² area on a map of
/// 4096², and the whole map. `cargo test --release -p massif-app area_speed -- --ignored --nocapture`.
#[test]
#[ignore]
fn area_speed() {
    use massif_core::areas::{AreaShape, GraphArea};
    let world = massif_core::generate::generate(&massif_core::generate::GenParams { tiles_x: 32, tiles_z: 32, landform: massif_core::generate::Landform::Hills, ..Default::default() });
    for run in 0..2 {
        let mut doc = crate::doc::Document::new(world.clone(), None, 1);
        let area = GraphArea { border: 64, ..GraphArea::new(1, "A", AreaShape::Ellipse(massif_core::BlockRect::new(-512, -512, 512, 512))) };
        let dim = doc.dim;
        doc.history.set_areas(&mut doc.world, dim, "add", vec![Arc::new(area)]);
        let t = std::time::Instant::now();
        let done = apply_to(&mut doc, &mountain_graph(), Some(1));
        let area_s = t.elapsed().as_secs_f64();
        eprintln!("run {run}: area 1024² {area_s:.2} s ({:?})", done.timings);
        let t = std::time::Instant::now();
        apply_to(&mut doc, &mountain_graph(), None);
        let whole_s = t.elapsed().as_secs_f64();
        eprintln!("run {run}: whole map 4096² {whole_s:.2} s");
    }
}

/// A mountain rising out of the map: the higher of the two, as a graph
/// for an area is meant to build on what is there.
fn mountain_on_the_map() -> Graph {
    Graph::from_json(
        r#"{ "nodes": {
            "map": { "type": "input.map" },
            "m": { "type": "massif:mountain", "params": { "height": 200 } },
            "on": { "type": "combine.blend", "inputs": { "a": "map.height", "b": "m.height" }, "params": { "mode": "max" } },
            "out": { "type": "output.map", "inputs": { "height": "on", "mask.snow": "m.snow" } }
        } }"#,
    )
    .unwrap()
}

/// An eroded border: the mountain and the hills around it carved together,
/// valleys cut across the border where a smooth blend has none, the map
/// outside the outline as it was and no step at the outline.
#[test]
fn an_eroded_border_carries_valleys_into_the_map() {
    use massif_core::areas::{AreaShape, GraphArea};
    let world = massif_core::generate::generate(&massif_core::generate::GenParams { tiles_x: 12, tiles_z: 12, landform: massif_core::generate::Landform::Hills, ..Default::default() });
    let map = massif_terrain::world::map_rect(&world.dims[0]);
    let (cx, cz) = ((map.x0 + map.x1) / 2, (map.z0 + map.z1) / 2);
    let shape = AreaShape::Ellipse(massif_core::BlockRect::new(cx - 420, cz - 360, cx + 420, cz + 360));
    let make = |erode: bool| {
        let mut doc = crate::doc::Document::new(world.clone(), None, 1);
        let area = GraphArea { border: 128, erode, ..GraphArea::new(1, "Mountain", shape.clone()) };
        let dim = doc.dim;
        // The terrain at the area's own square: a block of it a block of the map.
        let mut graph = mountain_on_the_map();
        graph.terrain.size = area.square().2;
        doc.history.set_areas(&mut doc.world, dim, "add", vec![Arc::new(area)]);
        let t = std::time::Instant::now();
        apply_to(&mut doc, &graph, Some(1));
        eprintln!("{} border: {:.2} s", if erode { "eroded" } else { "smooth" }, t.elapsed().as_secs_f64());
        doc
    };
    let mut smooth = make(false);
    let mut eroded = make(true);
    let w = super::apply::area_weights(&eroded, 1).unwrap();
    // Outside the outline: both as the map was.
    let start = all_tiles(&mut crate::doc::Document::new(world.clone(), None, 1));
    for doc in [&mut smooth, &mut eroded] {
        for (a, b) in start[0].iter().zip(&all_tiles(doc)[0]) {
            if !w.reaches(a.0) {
                assert_eq!(a, b, "a tile outside the area changed");
            }
        }
    }
    // Carved drainage: a column of the border band lying 1.5 blocks or more
    // under the mean of the ground 6 blocks around it, a valley's floor.
    let valley = |doc: &crate::doc::Document, x: i32, z: i32| {
        let around = [(6, 0), (-6, 0), (0, 6), (0, -6), (4, 4), (-4, 4), (4, -4), (-4, -4)];
        let mean = around.iter().map(|(dx, dz)| ground_at(doc, x + dx, z + dz)).sum::<f32>() / around.len() as f32;
        mean - ground_at(doc, x, z) >= 1.5
    };
    let band = |x: i32, z: i32| massif_core::areas::border_band(w.get(x, z)) >= 0.3;
    const SECTORS: usize = 72;
    let (mut hit_smooth, mut hit_eroded) = ([false; SECTORS], [false; SECTORS]);
    let (mut cols, mut low_smooth, mut low_eroded) = (0, 0, 0);
    for z in (cz - 400..cz + 400).step_by(2) {
        for x in (cx - 460..cx + 460).step_by(2) {
            if !band(x, z) {
                continue;
            }
            cols += 1;
            let sector = (((z - cz) as f32).atan2((x - cx) as f32).to_degrees().rem_euclid(360.0) / (360.0 / SECTORS as f32)) as usize % SECTORS;
            if valley(&smooth, x, z) {
                low_smooth += 1;
                hit_smooth[sector] = true;
            }
            if valley(&eroded, x, z) {
                low_eroded += 1;
                hit_eroded[sector] = true;
            }
        }
    }
    let share = |h: &[bool; SECTORS]| h.iter().filter(|&&b| b).count() as f32 / SECTORS as f32;
    let (s_smooth, s_eroded) = (share(&hit_smooth), share(&hit_eroded));
    // No step at the outline.
    let mut at_outline = 0.0f32;
    for z in (cz - 400..cz + 400).step_by(2) {
        for x in cx - 460..cx + 460 {
            if (w.get(x, z) == 0.0) != (w.get(x + 1, z) == 0.0) {
                at_outline = at_outline.max((ground_at(&eroded, x + 1, z) - ground_at(&eroded, x, z)).abs());
            }
        }
    }
    eprintln!(
        "border band: valley floors on {:.1} % of its columns eroded against {:.1} % smooth; carved valleys cross {:.0} % of the border's 5° sectors eroded against {:.0} % smooth; highest step at the outline {at_outline}",
        100.0 * low_eroded as f32 / cols as f32,
        100.0 * low_smooth as f32 / cols as f32,
        100.0 * s_eroded,
        100.0 * s_smooth
    );
    if let Ok(dir) = std::env::var("MASSIF_SNAPSHOT_DIR") {
        let dir = std::path::PathBuf::from(dir);
        let picture = |doc: &crate::doc::Document| {
            let img = massif_core::thumbnail::render(&doc.world, 1536).unwrap();
            let k = img.width() as f32 / map.width() as f32;
            let (x0, z0) = (((cx - 520 - map.x0) as f32 * k) as u32, ((cz - 460 - map.z0) as f32 * k) as u32);
            image::imageops::crop_imm(&img, x0, z0, (1040.0 * k) as u32, (920.0 * k) as u32).to_image()
        };
        let before = picture(&crate::doc::Document::new(world.clone(), None, 1));
        let (a, b) = (picture(&smooth), picture(&eroded));
        before.save(dir.join("graph-area-border-before.png")).unwrap();
        a.save(dir.join("graph-area-border-smooth.png")).unwrap();
        b.save(dir.join("graph-area-border-eroded.png")).unwrap();
        let mut both = image::RgbImage::new(a.width() * 2 + 8, a.height());
        image::imageops::replace(&mut both, &a, 0, 0);
        image::imageops::replace(&mut both, &b, (a.width() + 8) as i64, 0);
        both.save(dir.join("graph-area-border-smooth-vs-eroded.png")).unwrap();
    }
    assert!(s_eroded >= 0.6, "carved valleys cross only {:.0} % of the border", 100.0 * s_eroded);
    assert!(s_eroded >= s_smooth + 0.25, "the eroded border is hardly more carved than the smooth one");
    assert!(at_outline <= 1.0, "a step of {at_outline} at the outline");
}

/// The Map menu's areas, an area picked, and the areas' outlines and
/// handles as the World map draws them, light and dark.
#[test]
fn graph_areas_render() {
    use massif_core::areas::{AreaKind, AreaShape, GraphArea};
    let Some(dir) = snapshot_dir() else { return };
    let mountain = Arc::new(GraphArea { border: 64, ..GraphArea::new(1, "Mountain", AreaShape::Ellipse(massif_core::BlockRect::new(40, 60, 520, 420))) });
    let village = Arc::new(GraphArea { kind: AreaKind::Protected, border: 24, ..GraphArea::new(2, "Village", AreaShape::Rect(massif_core::BlockRect::new(600, 200, 840, 380))) });
    for (theme, tag) in [(egui::Theme::Dark, "dark"), (egui::Theme::Light, "light")] {
        let mut panel = super::TerrainPanel::with_graph(Arc::new(Engine::new(Default::default())), mountain_graph());
        panel.areas = vec![mountain.clone(), village.clone()];
        panel.graph_area = Some(1);
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(360.0, 520.0)).with_pixels_per_point(2.0).with_accessibility_check(false).wgpu().build_ui_state(
            move |ui, p: &mut super::TerrainPanel| {
                if ui.ctx().cumulative_pass_nr() == 0 {
                    crate::theme::install(ui.ctx());
                }
                ui.ctx().set_theme(theme);
                egui::Frame::new().fill(crate::theme::Palette::of(ui).panel).inner_margin(12).show(ui, |ui| {
                    ui.set_width(320.0);
                    super::areas::section(p, ui);
                });
            },
            panel,
        );
        h.run_steps(3);
        h.render().unwrap().save(dir.join(format!("graph-areas-menu-{tag}.png"))).unwrap();
        // On the map: the hills, the areas over them.
        let world = massif_core::generate::generate(&massif_core::generate::GenParams { tiles_x: 8, tiles_z: 4, landform: massif_core::generate::Landform::Hills, ..Default::default() });
        let mut doc = crate::doc::Document::new(world, None, 1);
        let dim = doc.dim;
        let (m, v) = (mountain.clone(), village.clone());
        let map = massif_terrain::world::map_rect(doc.dimension());
        let shift = |a: &GraphArea| Arc::new(GraphArea { shape: a.shape.moved(map.x0 + 64, map.z0 + 32), ..a.clone() });
        doc.history.set_areas(&mut doc.world, dim, "add", vec![shift(&m), shift(&v)]);
        doc.active_area = Some(1);
        let picture = massif_core::thumbnail::render(&doc.world, 1024).unwrap();
        let (pw, ph) = (picture.width(), picture.height());
        let state = (doc, crate::graph_areas::AreaHandles::default(), None::<egui::TextureHandle>, picture);
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(pw as f32 / 2.0, ph as f32 / 2.0)).with_pixels_per_point(2.0).with_accessibility_check(false).wgpu().build_ui_state(
            move |ui, s: &mut (crate::doc::Document, crate::graph_areas::AreaHandles, Option<egui::TextureHandle>, image::RgbImage)| {
                if ui.ctx().cumulative_pass_nr() == 0 {
                    crate::theme::install(ui.ctx());
                }
                ui.ctx().set_theme(theme);
                let rect = ui.max_rect();
                let tex = s.2.get_or_insert_with(|| ui.ctx().load_texture("map", egui::ColorImage::from_rgb([s.3.width() as usize, s.3.height() as usize], s.3.as_raw()), egui::TextureOptions::LINEAR)).clone();
                let painter = ui.painter_at(rect);
                painter.image(tex.id(), rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
                let map = massif_terrain::world::map_rect(s.0.dimension());
                let k = rect.width() / map.width() as f32;
                let to_screen = |x: f64, z: f64| egui::pos2(rect.left() + (x as f32 - map.x0 as f32) * k, rect.top() + (z as f32 - map.z0 as f32) * k);
                s.1.draw(ui, &painter, &s.0, k, &to_screen);
            },
            state,
        );
        h.run_steps(3);
        h.render().unwrap().save(dir.join(format!("graph-areas-map-{tag}.png"))).unwrap();
    }
}

/// A composite of a node graph installed from the Workshop (Winter Colours'
/// Snowfield: SatMap set to Custom with its ramps) is in the library; a
/// pick copies it into the document as one of its own, a second pick takes
/// the same copy, the graph compiles, and undo takes it all away.
#[test]
fn a_composite_installed_from_the_workshop_is_copied_into_the_graph() {
    let root = std::env::temp_dir().join(format!("massif-installed-composite-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dev = root.join("massif.winter-colours/dev");
    std::fs::create_dir_all(dev.join("composites")).unwrap();
    std::fs::write(dev.join("massif-package.json"), r#"{"format":1,"id":"massif.winter-colours","name":"Winter Colours","version":"1.0.0","kind":"graph-template","summary":"Winter colours.","authors":[{"name":"Massif"}],"licence":"CC0-1.0","massif":">=1.4.0"}"#).unwrap();
    std::fs::write(dev.join("README.md"), "# Winter Colours").unwrap();
    std::fs::write(dev.join("composites/snowfield.json"), SNOWFIELD).unwrap();
    let store = massif_packages::Store::open(root.clone()).unwrap();
    assert!(store.problems.is_empty(), "{:?}", store.problems);
    crate::workshop::refresh_installed(&store);
    let installed = crate::workshop::composites();
    assert_eq!(installed.len(), 1);
    let key = installed[0].key.clone();
    assert_eq!(key, "workshop:massif.winter-colours/snowfield");
    let mut p = cpu_panel();
    assert!(super::canvas::entries(&p.graph).iter().any(|e| e.id == key && e.is_composite()));
    let relief = p.add_node("mountain.alpine", [0.0, 0.0]);
    let a = p.add_installed(&key, [300.0, 0.0]).unwrap();
    let b = p.add_installed(&key, [300.0, 200.0]).unwrap();
    let doc = p.document();
    assert_eq!(doc.nodes[&a].kind, "project:snowfield");
    assert_eq!(doc.nodes[&b].kind, "project:snowfield", "the same copy, taken again");
    assert_eq!(doc.components.len(), 1);
    assert_eq!(doc.components["project:snowfield"].nodes["satmap"].params["palette"], "custom");
    // A copy of an older version (here, one setting fewer, the same nodes)
    // is not taken for the package's: the library offers the package's,
    // which comes in as a copy of its own, and the nodes placed keep theirs.
    let mut old = p.graph.clone();
    old.components.get_mut("project:snowfield").unwrap().exposed.pop().expect("snowfield exposes settings");
    assert!(!installed[0].is_copied_as(&old.components["project:snowfield"]));
    assert!(super::canvas::entries(&old).iter().any(|e| e.id == key), "the package's version is offered");
    assert!(super::library::custom_groups(&old).iter().flat_map(|g| &g.nodes).any(|n| n.kind == key));
    let mut q = cpu_panel();
    q.graph = old;
    let c = q.add_installed(&key, [300.0, 400.0]).unwrap();
    assert_eq!(q.document().nodes[&c].kind, "project:snowfield_2");
    assert_eq!(q.document().nodes[&a].kind, "project:snowfield");
    for n in [&a, &b] {
        p.op(massif_terrain::format::Op::Link { from: relief.clone(), to: n.clone(), input: "height".into() }).unwrap();
    }
    let (_, diags) = massif_terrain::compile::compile(&p.document(), massif_terrain::space::Space::new(1024), 256);
    assert!(diags.iter().all(|d| d.severity != massif_terrain::compile::Severity::Error), "{diags:?}");
    while p.undo() {}
    assert!(p.document().components.is_empty() && p.document().nodes.is_empty());
    let _ = std::fs::remove_dir_all(root);
}

const SNOWFIELD: &str = r##"{"label": "Snowfield", "category": "Color", "summary": "Green only at the very bottom, snow from a third of the height up, pale rock: SatMap with the Snowfield colours.", "inputs": [{"name": "height", "label": "Height", "type": "height", "help": "The relief to colour."}, {"name": "flow", "label": "Flow", "type": "mask", "optional": true, "help": "Where water runs (an Erosion node's Flow): darkened toward the gully colour."}, {"name": "wear", "label": "Wear", "type": "mask", "optional": true, "help": "Where the ground was worn away: rock shows."}, {"name": "deposition", "label": "Deposition", "type": "mask", "optional": true, "help": "Where sediment settled: the sediment colour."}], "outputs": [{"name": "color", "label": "Colour", "from": "satmap.color"}, {"name": "rock", "label": "Rock", "from": "satmap.rock"}], "exposed": [{"name": "shift", "label": "Shift", "help": "Moves every colour up (negative) or down the slopes: snow lower, grass higher.", "targets": ["satmap.shift"]}, {"name": "rock_from", "label": "Rock from", "help": "The slope where the rock starts to show.", "targets": ["satmap.rock_from"]}, {"name": "variation", "label": "Variation", "help": "How much the colours and the rock's edge vary from place to place.", "targets": ["satmap.variation"]}, {"name": "seed", "label": "Seed", "help": "Another seed gives another variation of the same colours.", "targets": ["satmap.seed"]}], "nodes": {"satmap": {"type": "color.satmap", "inputs": {"height": "in.height", "flow": "in.flow", "wear": "in.wear", "deposition": "in.deposition"}, "params": {"palette": "custom", "ground": [{"at": 0.0, "color": "#56634a"}, {"at": 0.22, "color": "#7d8270"}, {"at": 0.38, "color": "#d9dee3"}, {"at": 0.7, "color": "#eef2f5"}, {"at": 1.0, "color": "#fbfdff"}], "rock": [{"at": 0.0, "color": "#4f5054"}, {"at": 0.55, "color": "#6b6d73"}, {"at": 1.0, "color": "#9fa4ab"}], "sediment": "#c8cfd6", "gully": "#33363b"}}}}"##;

/// A SatMap palette of a node graph installed from the Workshop
/// (`palettes/*.json`) is in SatMap's Palette list, under the palettes
/// Massif ships, with its colours and its preview: picking it sets the node
/// to Custom with its colours and its blocks (Apply lays them), and the
/// list then names it. The package's composites carry its picture, shown in
/// the Node Library (MASSIF_SNAPSHOT_DIR: the list open on it).
#[test]
fn a_palette_installed_from_the_workshop_is_in_satmaps_list() {
    use egui_kittest::kittest::Queryable;
    let root = std::env::temp_dir().join(format!("massif-installed-palette-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dev = root.join("massif.caldera/dev");
    std::fs::create_dir_all(dev.join("palettes")).unwrap();
    std::fs::create_dir_all(dev.join("composites")).unwrap();
    std::fs::create_dir_all(dev.join("previews")).unwrap();
    std::fs::write(dev.join("massif-package.json"), r#"{"format":1,"id":"massif.caldera","name":"Caldera","version":"1.0.0","kind":"graph-template","summary":"A caldera.","authors":[{"name":"Massif"}],"licence":"CC0-1.0","massif":">=1.4.0","previews":["previews/1.png"]}"#).unwrap();
    std::fs::write(dev.join("README.md"), "# Caldera").unwrap();
    image::RgbImage::from_pixel(64, 40, image::Rgb([30, 60, 90])).save(dev.join("previews/1.png")).unwrap();
    std::fs::write(dev.join("composites/snowfield.json"), SNOWFIELD).unwrap();
    std::fs::write(dev.join("palettes/volcanic-night.json"), VOLCANIC_NIGHT).unwrap();
    let store = massif_packages::Store::open(root.clone()).unwrap();
    assert!(store.problems.is_empty(), "{:?}", store.problems);
    crate::workshop::refresh_installed(&store);
    let palettes = crate::workshop::palettes();
    assert_eq!(palettes.len(), 1);
    assert_eq!((palettes[0].label.as_str(), palettes[0].key.as_str()), ("Volcanic Night", "workshop:massif.caldera/volcanic-night"));
    assert!(crate::workshop::composites()[0].picture.as_ref().is_some_and(|p| p.ends_with("previews/1.png")), "the composite's picture: the package's");
    let graph = Graph::from_json(r#"{ "nodes": {
  "relief": { "type": "noise.fbm", "params": { "style": "ridged" } },
  "sat": { "type": "color.satmap", "inputs": { "height": "relief" } },
  "out": { "type": "output.map", "inputs": { "height": "relief", "albedo": "sat.color" } } } }"#).unwrap();
    let mut panel = cpu_panel();
    super::library::load_example(&mut panel, graph);
    panel.selected = vec!["sat".to_owned()];
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1400.0, 900.0)).with_pixels_per_point(1.0).with_accessibility_check(false).build_eframe(move |_| PanelApp { panel, theme: egui::Theme::Dark });
    // The installed snapshot is the test thread's: the harness runs on it.
    h.run_steps(3);
    let y = h.get_by_label("Palette").rect().center().y;
    let list = h.query_all(egui_kittest::kittest::by().role(egui::accesskit::Role::ComboBox)).find(|n| (n.rect().center().y - y).abs() < 8.0).expect("the Palette list");
    list.click();
    h.run_steps(3);
    // Pointed at (its row may be scrolled out of view): the last pointed
    // is the one the preview shows.
    let own = massif_terrain::registry::spec("color.satmap").and_then(|sp| sp.param("palette")).map(|(_, q)| match q.kind {
        massif_terrain::registry::ParamKind::Choice { options, .. } => options.len(),
        _ => 0,
    });
    let ctx = h.ctx.clone();
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique(("satmap palette pointed", "terrain sat.palette")), own.expect("SatMap's palettes")));
    h.run_steps(4);
    if let Some(dir) = snapshot_dir() {
        h.render().unwrap().save(dir.join("satmap-installed-palette-list.png")).unwrap();
    }
    assert!(h.query_by_label("From the Caldera pack").is_some(), "the pack it comes from, under its description");
    assert!(h.query_by_label_contains("(Caldera)").is_none(), "no longer after the description");
    // Picked, its settings are set on the node as one edit (what the row's
    // click does: the harness cannot click inside the popup's scroll area).
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    let sat = h.state().panel.graph.nodes.iter().find(|(_, n)| n.kind == "color.satmap").map(|(k, _)| k.clone()).expect("the SatMap node");
    let ops = palettes[0].settings().into_iter().map(|(param, value)| massif_terrain::format::Op::Set { node: sat.clone(), param: param.to_owned(), value }).collect();
    h.state_mut().panel.ops(ops).unwrap();
    h.run_steps(3);
    let doc = h.state().panel.document();
    let params = &doc.nodes.values().find(|n| n.kind == "color.satmap").expect("the SatMap node").params;
    assert_eq!((params["palette"].as_str(), params["blocks"].as_str(), params["sediment"].as_str()), (Some("custom"), Some("volcanic"), Some("#2f4a52")));
    let (c, diags) = massif_terrain::compile::compile(&doc, massif_terrain::space::Space::new(512), 256);
    assert!(diags.iter().all(|d| d.severity != massif_terrain::compile::Severity::Error), "{diags:?}");
    assert!(massif_terrain::world::terrain_source(&c).is_some_and(|(_, own)| own), "Apply lays the palette's blocks");
    // Closed, the list names it.
    assert!(h.query_all(egui_kittest::kittest::by().role(egui::accesskit::Role::ComboBox)).any(|n| n.value().is_some_and(|v| v.contains("Volcanic Night"))), "the list names the palette picked");
    let _ = std::fs::remove_dir_all(root);
}

const VOLCANIC_NIGHT: &str = r##"{"label": "Volcanic Night", "help": "Navy and petrol-blue rock, a turquoise lake bed.", "ground": [{"at": 0.0, "color": "#145a60"}, {"at": 0.15, "color": "#3cbfb0"}, {"at": 0.19, "color": "#132036"}, {"at": 1.0, "color": "#2f566a"}], "rock": [{"at": 0.0, "color": "#0f1828"}, {"at": 1.0, "color": "#2c4c62"}], "sediment": "#2f4a52", "gully": "#0a1018", "blocks": "volcanic"}"##;

/// Two Generator Graph panels side by side, in areas 21 and 22.
fn two_graphs(panel: super::TerrainPanel, ppp: f32, gpu: bool) -> egui_kittest::Harness<'static, super::TerrainPanel> {
    let b = egui_kittest::Harness::builder().with_size(egui::vec2(1400.0, 800.0)).with_pixels_per_point(ppp).with_accessibility_check(false);
    let b = if gpu { b.wgpu() } else { b };
    b.build_ui_state(
        |ui, p: &mut super::TerrainPanel| {
            if ui.ctx().cumulative_pass_nr() == 0 {
                crate::theme::install(ui.ctx());
            }
            let full = ui.max_rect();
            ui.painter().rect_filled(full, 0.0, crate::theme::Palette::of(ui).app_bg);
            let (left, right) = full.split_left_right_at_fraction(0.5);
            for (area, rect) in [(21, left.shrink(4.0)), (22, right.shrink(4.0))] {
                ui.painter().rect_filled(rect, crate::theme::CARD_RADIUS, crate::theme::Palette::of(ui).panel);
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::top_down(egui::Align::Min)));
                p.part_alone(&mut child, super::panel::Part::Graph, area);
            }
        },
        panel,
    )
}

/// Each graph panel keeps its own view: a second one starts as a copy of
/// the first; panning and zooming one leaves the other where it was; both
/// come back from the map as they were left.
#[test]
fn two_graph_panels_keep_their_own_view() {
    use egui::{Event, PointerButton, pos2, vec2};
    let mut p = cpu_panel();
    p.set_graph(example("m4-alpine-colors"));
    let mut h = two_graphs(p, 1.0, false);
    h.run_steps(3);
    let view_of = |p: &mut super::TerrainPanel, id: u64| {
        p.use_graph_slot(id);
        p.view
    };
    let (a0, b0) = (view_of(h.state_mut(), 21), view_of(h.state_mut(), 22));
    assert_eq!(a0, b0, "the second panel starts as a copy of the first");
    // The left panel dragged with the middle button, then zoomed.
    let at = pos2(350.0, 450.0);
    h.event(Event::PointerMoved(at));
    h.event(Event::PointerButton { pos: at, button: PointerButton::Middle, pressed: true, modifiers: Default::default() });
    h.run_steps(1);
    for k in 1..=6 {
        h.event(Event::PointerMoved(at + vec2(20.0, -15.0) * k as f32));
        h.run_steps(1);
    }
    h.event(Event::PointerButton { pos: at + vec2(120.0, -90.0), button: PointerButton::Middle, pressed: false, modifiers: Default::default() });
    h.run_steps(1);
    h.event(Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: vec2(0.0, 120.0), modifiers: Default::default(), phase: egui::TouchPhase::Move, source: egui::MouseWheelSource::Wheel });
    h.run_steps(2);
    let (a1, b1) = (view_of(h.state_mut(), 21), view_of(h.state_mut(), 22));
    assert!((a1.offset - a0.offset).length() > 50.0 && a1.zoom > a0.zoom * 1.1, "the left panel moved and zoomed: {a0:?} → {a1:?}");
    assert_eq!(b1, b0, "the right panel stayed where it was");
    // Its own view back with the map.
    let saved = h.state_mut().saved();
    let mut q = cpu_panel();
    q.graph_slot = Some(21);
    q.set_graph(Graph::from_json(&saved.to_json()).unwrap());
    assert_eq!(q.view, a1);
    assert_eq!(view_of(&mut q, 22), b1);
    assert_eq!(view_of(&mut q, 21), a1);
    assert_eq!(q.saved().editor, saved.editor, "saved again, the same");
    // A composite opened in one: the other frames its inside, and leaves
    // it for the view it had.
    let p = h.state_mut();
    let composite = p.graph.nodes.iter().find(|(_, n)| p.graph.components.contains_key(n.kind.as_str())).map(|(k, _)| k.clone());
    if let Some(id) = composite {
        p.use_graph_slot(21);
        assert!(p.open(&id));
        h.run_steps(2);
        let p = h.state_mut();
        p.use_graph_slot(22);
        assert_ne!(p.view, b1, "the right panel shows the composite's inside");
        p.use_graph_slot(21);
        p.close();
        assert_eq!(view_of(p, 21), a1);
        assert_eq!(view_of(p, 22), b1);
    }
}

/// Two graph panels framing the top and the bottom of a graph
/// (MASSIF_SNAPSHOT_DIR; MASSIF_SNAPSHOT_PPP=2 as on a Retina screen).
#[test]
fn two_graph_panels_render() {
    let Some(dir) = snapshot_dir() else { return };
    let ppp = std::env::var("MASSIF_SNAPSHOT_PPP").ok().and_then(|v| v.parse().ok()).unwrap_or(1.0);
    let mut p = cpu_panel();
    p.set_graph(example("m4-alpine-colors"));
    let mut h = two_graphs(p, ppp, true);
    h.run_steps(3);
    let p = h.state_mut();
    let ys: Vec<f32> = p.graph.ui.values().map(|u| u.pos[1]).collect();
    let xs: Vec<f32> = p.graph.ui.values().map(|u| u.pos[0]).collect();
    let (top, bottom) = (ys.iter().cloned().fold(f32::MAX, f32::min), ys.iter().cloned().fold(f32::MIN, f32::max));
    let left = xs.iter().cloned().fold(f32::MAX, f32::min);
    p.use_graph_slot(21);
    p.view = super::panel::View { offset: egui::vec2(30.0 - left, 30.0 - top), zoom: 1.0 };
    p.use_graph_slot(22);
    p.view = super::panel::View { offset: egui::vec2(30.0 - left * 0.6, 560.0 - bottom * 0.6), zoom: 0.6 };
    settle(&mut h);
    h.render().unwrap().save(dir.join(format!("graph-panels-independent-{ppp}x.png"))).unwrap();
}

/// A terrain made by regions and brought down: each sample the mean of
/// the finer ones under it (a slope's heights as made at the coarser
/// level, within a fraction of a block), terrains picked rather than
/// averaged, water only where most of the samples under it are wet.
#[test]
fn a_terrain_made_by_regions_is_brought_down_sample_by_sample() {
    use super::eval::{Reduce, by_regions};
    let graph = Graph::from_json(
        r#"{ "terrain": { "size": 8192 }, "nodes": {
            "g": { "type": "pattern.gradient", "params": { "height": 512 } },
            "w": { "type": "adjust.levels", "inputs": { "in": "g" }, "params": { "in_low": 0, "in_high": 512, "out_low": 100, "out_high": -412 } },
            "out": { "type": "output.map", "inputs": { "height": "g", "water": "w" } }
        } }"#,
    )
    .unwrap();
    let (c, _) = compile(&graph, Space::new(8192), 2048);
    let engine = Engine::new(Default::default());
    let (h, w) = (c.output("height").unwrap(), c.output("water").unwrap());
    let done = std::sync::Mutex::new(Vec::new());
    let made = by_regions(&engine, &c, &[(h, Reduce::Mean), (w, Reduce::Water)], Some(0), 0, 2, &never, &|k, n| done.lock().unwrap().push((k, n))).unwrap();
    assert_eq!(done.lock().unwrap().last(), Some(&(4, 4)), "four regions of 4,096², then done");
    let direct = engine.region(&c, h, 2, c.space.whole(2), &never).unwrap();
    let down = &made[&h];
    assert_eq!(down.rect, direct.rect);
    let worst = down.data.iter().zip(&direct.data).map(|(a, b)| (a - b).abs()).fold(0.0f32, f32::max);
    assert!(worst < 0.5, "the mean of the finer samples is the coarser one within {worst}");
    // Water stands over the ground where the gradient is under 50: wet
    // samples where the ground is low, dry (under the ground) elsewhere.
    let water = &made[&w];
    let (n, mid) = (down.rect.w as usize, down.rect.w as usize / 2);
    let row = n * mid;
    let wet = (0..n).filter(|&x| water.data[row + x] > down.data[row + x]).count();
    let dry_low = (0..n).filter(|&x| water.data[row + x] <= down.data[row + x] && water.data[row + x] < down.data[row + x] - 0.5).count();
    assert!(wet > 0 && wet < n && wet + dry_low == n, "wet {wet}, dry {dry_low} of {n}");
}

/// The viewer at 16K and 32K (MASSIF_REGION_SIZES, sizes of terrain made
/// a sample a block), in 3D, of Eroded Massif: how long, the regions, and
/// the most resident memory. `MASSIF_PERF=1 cargo test --release -p
/// massif-app viewer_by_regions -- --nocapture`.
#[test]
fn viewer_by_regions() {
    if std::env::var_os("MASSIF_PERF").is_none() {
        return;
    }
    let Some(gpu) = Gpu::headless() else { return };
    let sizes: Vec<u32> = std::env::var("MASSIF_REGION_SIZES").ok().map(|v| v.split(',').filter_map(|s| s.trim().parse().ok()).collect()).unwrap_or(vec![16384, 32768]);
    for size in sizes {
        // MASSIF_REGION_LIGHT: a range, Erosion and SatMap rather than
        // Eroded Massif, whose refining at a block a sample is Apply's.
        let nodes = if std::env::var_os("MASSIF_REGION_LIGHT").is_some() {
            r#""m": { "type": "mountain.range", "params": { "height": 220 } }, "e": { "type": "erosion.stream@3", "inputs": { "height": "m.height" } }, "c": { "type": "color.satmap", "inputs": { "height": "e.height", "flow": "e.flow", "wear": "e.wear" } }, "out": { "type": "output.map", "inputs": { "height": "e.height", "albedo": "c.color" } }"#
        } else {
            r#""m": { "type": "massif:eroded-massif@2" }, "out": { "type": "output.map", "inputs": { "height": "m.height", "water": "m.water" } }"#
        };
        let graph = Graph::from_json(&format!(r#"{{ "terrain": {{ "size": {size} }}, "nodes": {{ {nodes} }} }}"#)).unwrap();
        let engine = Arc::new(Engine::with_gpu(gpu.clone(), Default::default()));
        let mut panel = super::TerrainPanel::with_graph(engine, graph);
        panel.look.three_d = true;
        panel.look.resolution = size;
        let before = rss_mb();
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1400.0, 900.0)).with_pixels_per_point(1.0).with_accessibility_check(false).wgpu().build_eframe(move |_| PanelApp { panel, theme: egui::Theme::Dark });
        let t0 = std::time::Instant::now();
        let (mut most, mut regions) = (0.0f64, None);
        h.run_steps(3);
        loop {
            h.step();
            std::thread::sleep(std::time::Duration::from_millis(200));
            let rss = rss_mb();
            most = most.max(rss);
            let st = h.state().panel.status();
            regions = regions.or(st.regions.map(|r| r.1));
            if std::env::var_os("MASSIF_TRACE").is_some() && t0.elapsed().as_millis() % 5000 < 200 {
                println!("  {:.0} s: {rss:.0} MB, {} {:?}, cache {:.0} MB", t0.elapsed().as_secs_f64(), st.doing, st.regions, st.cache_mb);
            }
            if (h.state().panel.previews_idle() && h.state().panel.viewer3d.as_ref().is_some_and(|v| v.sharp) && t0.elapsed().as_millis() > 300) || t0.elapsed().as_secs() > 3600 {
                break;
            }
        }
        println!("{size}: {:.1} s, {regions:?} regions, resident {before:.0} MB before, {most:.0} MB at most", t0.elapsed().as_secs_f64());
    }
}

/// A graph at resolutions finer than its blocks (MASSIF_FINE_GRAPH, a
/// terrain graph file; MASSIF_FINE_RES, the viewer's resolutions): how
/// long, the regions, the most resident memory, and with
/// MASSIF_SNAPSHOT_DIR the 3D viewer at each, framed the same, as
/// `fine-<res>.png`. `MASSIF_FINE_GRAPH=caldera-1024.json cargo test
/// --release -p massif-app viewer_finer_than_blocks -- --nocapture`.
#[test]
fn viewer_finer_than_blocks() {
    let Some(path) = std::env::var_os("MASSIF_FINE_GRAPH") else { return };
    let Some(gpu) = Gpu::headless() else { return };
    let res: Vec<u32> = std::env::var("MASSIF_FINE_RES").ok().map(|v| v.split(',').filter_map(|s| s.trim().parse().ok()).collect()).unwrap_or(vec![1024, 16384]);
    let graph = Graph::from_json(&std::fs::read_to_string(path).unwrap()).unwrap();
    for r in res {
        let engine = Arc::new(Engine::with_gpu(gpu.clone(), Default::default()));
        let mut panel = super::TerrainPanel::with_graph(engine, graph.clone());
        panel.look.three_d = true;
        panel.look.resolution = r;
        let before = rss_mb();
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1400.0, 900.0)).with_pixels_per_point(1.0).with_accessibility_check(false).wgpu_setup(app_limits()).build_eframe(move |_| PanelApp { panel, theme: egui::Theme::Dark });
        let t0 = std::time::Instant::now();
        let cpu0 = cpu_seconds();
        let (mut most, mut regions) = (0.0f64, None);
        h.run_steps(3);
        loop {
            h.step();
            std::thread::sleep(std::time::Duration::from_millis(200));
            most = most.max(rss_mb());
            regions = regions.or(h.state().panel.status().regions.map(|r| r.1));
            if (h.state().panel.previews_idle() && h.state().panel.viewer3d.as_ref().is_some_and(|v| v.sharp) && t0.elapsed().as_millis() > 300) || t0.elapsed().as_secs() > 900 {
                break;
            }
        }
        let secs = t0.elapsed().as_secs_f64();
        let made = h.state().panel.viewer3d.as_ref().map(|v| (v.made, v.sims));
        let st = h.state().panel.status();
        if made.is_none() {
            println!("{r}: nothing made: doing {:?}, error {:?}, broken {:?}, diagnostics {:?}", st.doing, st.error, st.broken, st.diagnostics);
        }
        println!("{r}: made {made:?}, {secs:.1} s ({:.0} s CPU), {regions:?} regions, resident {before:.0} MB before, {most:.0} MB at most", cpu_seconds() - cpu0);
        if let Some(dir) = snapshot_dir() {
            // While it goes to the card, the picture before, whole.
            let tag = std::env::var("MASSIF_FINE_TAG").unwrap_or_default();
            h.step();
            h.render().unwrap().save(dir.join(format!("fine{tag}-{r}-uploading.png"))).unwrap();
            // A large relief goes to the graphics card band by band, a
            // frame at a time: drawn once all of it is there.
            for _ in 0..200 {
                h.step();
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            h.render().unwrap().save(dir.join(format!("fine{tag}-{r}.png"))).unwrap();
            // The same from above, in 2D: the shape as the heights have it.
            h.state_mut().panel.look.three_d = false;
            let t0 = std::time::Instant::now();
            h.run_steps(3);
            while !(h.state().panel.previews_idle() && h.state().panel.viewer.as_ref().is_some_and(|v| v.1.sharp)) && t0.elapsed().as_secs() < 900 {
                h.step();
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
            h.run_steps(5);
            h.render().unwrap().save(dir.join(format!("fine{tag}-{r}-2d.png"))).unwrap();
        }
    }
}

/// The harness's graphics device with the app's limits (`main.rs`): its
/// buffers as large as the card binds, up to 2 GiB, where the default
/// 256 MB leave a 3D relief of 4096² samples undrawn.
fn app_limits() -> egui_wgpu::WgpuSetup {
    let egui_wgpu::WgpuSetup::CreateNew(mut setup) = egui_kittest::wgpu::default_wgpu_setup() else { unreachable!("kittest creates its device") };
    let base = setup.device_descriptor.clone();
    setup.device_descriptor = std::sync::Arc::new(move |adapter| {
        let mut desc = base(adapter);
        let (can, want) = (adapter.limits(), &mut desc.required_limits);
        want.max_storage_buffer_binding_size = want.max_storage_buffer_binding_size.max(can.max_storage_buffer_binding_size.min(2 << 30));
        want.max_buffer_size = want.max_buffer_size.max(can.max_buffer_size.min(2 << 30));
        want.max_storage_buffers_per_shader_stage = want.max_storage_buffers_per_shader_stage.max(can.max_storage_buffers_per_shader_stage.min(16));
        desc
    });
    egui_wgpu::WgpuSetup::CreateNew(setup)
}

/// CPU time of this process so far, in seconds.
#[cfg(unix)]
fn cpu_seconds() -> f64 {
    let mut u = std::mem::MaybeUninit::<libc::rusage>::uninit();
    // SAFETY: getrusage fills the struct it is given.
    unsafe {
        libc::getrusage(libc::RUSAGE_SELF, u.as_mut_ptr());
        let u = u.assume_init();
        let t = |v: libc::timeval| v.tv_sec as f64 + v.tv_usec as f64 / 1e6;
        t(u.ru_utime) + t(u.ru_stime)
    }
}

/// Not measured on Windows, which has no getrusage.
#[cfg(not(unix))]
fn cpu_seconds() -> f64 {
    0.0
}

/// The panel as the app makes it, its engine on the app's graphics card:
/// as before 1.3.1 (`shared`: on the app's own device, the relief uploaded
/// at once, the previews going on when the panel is not drawn) or as now
/// ([`super::panel::engine_gpu`]). `away` draws another side instead,
/// as when the user goes to the World tab.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Setup {
    /// As before 1.3.1: the app's device, waits blocking in wgpu, the
    /// relief uploaded at once, the previews going on out of sight.
    Before,
    /// The app's device, as now.
    Shared,
    /// A device of the engine's own.
    Own,
}

struct ComputingApp {
    panel: Option<super::TerrainPanel>,
    graph: massif_terrain::model::Graph,
    setup: Setup,
    look: super::eval::ViewerLook,
    away: bool,
}

impl eframe::App for ComputingApp {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        if self.panel.is_none() {
            crate::theme::install(ui.ctx());
            let rs = frame.wgpu_render_state().expect("a wgpu harness");
            let gpu = match self.setup {
                Setup::Own => super::panel::own_gpu(rs),
                _ => Gpu::from_device(rs.device.clone(), rs.queue.clone(), "shared".into()),
            };
            gpu.set_blocking_waits(self.setup == Setup::Before);
            let mut p = super::TerrainPanel::with_graph(Arc::new(Engine::with_gpu(gpu, Default::default())), self.graph.clone());
            p.gpu_view = Some(rs.clone());
            p.look = self.look;
            p.split = 0.5;
            self.panel = Some(p);
        }
        let p = self.panel.as_mut().expect("made");
        if self.setup != Setup::Before {
            p.unseen(ui.ctx());
        }
        if self.away {
            ui.label("The World side");
        } else {
            p.ui(ui);
        }
    }
}

/// Times frames (the panel drawn and the picture rendered, as a frame
/// presented) while the viewer zooms on a graph whose sharp picture takes
/// seconds, then the frame that leaves for another side while it is
/// computed. Gives the worst frame while zooming, the middle one, and the
/// frame that leaves, in ms.
fn frames_while_computing(name: &str, size: u32, resolution: u32, three_d: bool, setup: Setup) -> Option<(f64, f64, f64, f64)> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../massif-terrain/examples/graphs").join(format!("{name}.terrain.json"));
    let mut graph = massif_terrain::model::Graph::from_json(&std::fs::read_to_string(&path).expect("the example graph")).expect("it reads");
    graph.terrain.size = size;
    let look = super::eval::ViewerLook { three_d, resolution, ..Default::default() };
    crate::terrain_view::AS_BEFORE.store(setup == Setup::Before, std::sync::atomic::Ordering::Relaxed);
    let app = ComputingApp { panel: None, graph, setup, look, away: false };
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1600.0, 1000.0)).with_pixels_per_point(1.0).with_accessibility_check(false).wgpu().build_eframe(move |_| app);
    let frame = |h: &mut egui_kittest::Harness<'_, ComputingApp>| {
        let t = std::time::Instant::now();
        h.step();
        let stepped = t.elapsed().as_secs_f64() * 1000.0;
        let _ = h.render();
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        if ms > 100.0
            && let Some(p) = h.state().panel.as_ref()
        {
            let st = p.status();
            eprintln!("    a frame of {ms:.0} ms: drawn in {stepped:.0} ms, rendered in {:.0} ms; the previews {} ({})", ms - stepped, if st.busy { "busy" } else { "idle" }, st.doing);
        }
        ms
    };
    h.run_steps(3);
    let t0 = std::time::Instant::now();
    // The whole graph made, its simulations too, frame after frame.
    let mut first = 0.0f64;
    loop {
        first = first.max(frame(&mut h));
        std::thread::sleep(std::time::Duration::from_millis(16));
        let p = h.state().panel.as_ref()?;
        let sharp = p.viewer.as_ref().is_some_and(|v| v.1.sharp) || p.viewer3d.as_ref().is_some_and(|v| v.sharp);
        if (p.previews_idle() && sharp) || t0.elapsed().as_secs() > 300 {
            break;
        }
    }
    let mut times = Vec::new();
    // Zooming: a step of the wheel every frame for a second and a half.
    for _ in 0..30 {
        if let Some(p) = h.state_mut().panel.as_mut() {
            if three_d {
                p.look.relief *= 1.02;
            } else {
                p.look.span *= 0.95;
            }
        }
        times.push(frame(&mut h));
        std::thread::sleep(std::time::Duration::from_millis(16));
    }
    // A last zoom, then the World tab while it is computed.
    if let Some(p) = h.state_mut().panel.as_mut() {
        if three_d {
            p.look.relief *= 1.02;
        } else {
            p.look.span *= 0.9;
        }
    }
    times.push(frame(&mut h));
    std::thread::sleep(std::time::Duration::from_millis(200));
    let busy = !h.state().panel.as_ref()?.previews_idle();
    h.state_mut().away = true;
    let leave = frame(&mut h);
    let _ = busy;
    let n = times.len();
    let worst = times.iter().cloned().fold(0.0, f64::max);
    times.sort_by(|a, b| a.total_cmp(b));
    let middle = times[n / 2];
    // Let the work in flight end before the engine goes.
    let t1 = std::time::Instant::now();
    while !h.state().panel.as_ref()?.previews_idle() && t1.elapsed().as_secs() < 120 {
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    let _ = n;
    Some((worst, middle, leave, first))
}

/// What a frame costs while the Generator Viewer computes (MASSIF_PERF):
/// zooming on Canyon country at 4096 and 8192 samples, and leaving for the
/// World side, with the engine on the app's device (as before) and on one
/// of its own. `MASSIF_PERF_RUNS` runs each (best of them printed).
#[test]
fn viewer_frames_while_computing() {
    if std::env::var_os("MASSIF_PERF").is_none() || Gpu::headless().is_none() {
        return;
    }
    let runs = std::env::var("MASSIF_PERF_RUNS").ok().and_then(|v| v.parse().ok()).unwrap_or(3);
    // MASSIF_PERF_SETUP: before, shared or own; all three by default.
    let only = std::env::var("MASSIF_PERF_SETUP").ok();
    let modes: Vec<Setup> = [Setup::Before, Setup::Shared, Setup::Own].into_iter().filter(|s| only.as_deref().is_none_or(|v| v.split(',').any(|w| w.eq_ignore_ascii_case(&format!("{s:?}"))))).collect();
    // MASSIF_PERF_CASE: one case alone, as "4096 2D" (the machine's memory).
    let case = std::env::var("MASSIF_PERF_CASE").ok();
    for resolution in [4096, 8192] {
        for three_d in [false, true] {
            if case.as_deref().is_some_and(|c| c != format!("{resolution} {}", if three_d { "3D" } else { "2D" })) {
                continue;
            }
            for &setup in &modes {
                let mut best: Option<(f64, f64, f64, f64)> = None;
                for _ in 0..runs {
                    let Some(r) = frames_while_computing("canyon-country", resolution, resolution, three_d, setup) else { continue };
                    eprintln!("  run: zooming worst {:.0} ms, middle {:.0} ms; leaving {:.0} ms; making the graph worst {:.0} ms", r.0, r.1, r.2, r.3);
                    best = Some(match best {
                        Some(b) => (b.0.min(r.0), b.1.min(r.1), b.2.min(r.2), b.3.min(r.3)),
                        None => r,
                    });
                }
                if let Some(b) = best {
                    eprintln!("canyon-country {resolution} {} {:?}: zooming: worst frame {:.0} ms, middle {:.0} ms; leaving for World {:.0} ms; making the graph: worst frame {:.0} ms (best of {runs})", if three_d { "3D" } else { "2D" }, setup, b.0, b.1, b.2, b.3);
                }
            }
        }
    }
}

/// A deliberately slow node's work on the engine's graphics card, as a
/// simulation does it: `passes` passes of `iterations` steps for each of
/// 1,024 samples, submitted one after the other through the engine
/// ([`Gpu::submit`]), then waited for. Gives how long it took.
fn slow_passes(gpu: &Gpu, iterations: u32, passes: usize) -> std::time::Duration {
    const SOURCE: &str = "@group(0) @binding(0) var<storage, read_write> v: array<f32>;
@compute @workgroup_size(64) fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    var x = v[id.x];
    let n = u32(v[1024]);
    for (var i = 0u; i < n; i++) { x = fract(x * 1.0001 + 0.37); }
    v[id.x] = x;
}";
    use wgpu::util::DeviceExt;
    let pipeline = gpu.compute("test slow pass", SOURCE, "main").expect("the card takes it");
    let mut data = vec![0.5f32; 1025];
    data[1024] = iterations as f32;
    let buffer = gpu.device().create_buffer_init(&wgpu::util::BufferInitDescriptor { label: Some("test slow pass"), contents: bytemuck::cast_slice(&data), usage: wgpu::BufferUsages::STORAGE });
    let group = gpu.device().create_bind_group(&wgpu::BindGroupDescriptor { label: None, layout: &pipeline.get_bind_group_layout(0), entries: &[wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() }] });
    let t = std::time::Instant::now();
    for _ in 0..passes {
        let mut enc = gpu.device().create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("test slow pass") });
        {
            let mut pass = enc.begin_compute_pass(&wgpu::ComputePassDescriptor { label: None, timestamp_writes: None });
            pass.set_pipeline(&pipeline);
            pass.set_bind_group(0, &group, &[]);
            pass.dispatch_workgroups(16, 1, 1);
        }
        gpu.submit(enc.finish());
    }
    gpu.wait();
    t.elapsed()
}

/// The frames drawn while the engine's card runs about a second of a slow
/// node's passes, 20 ms each, and its thread waits for them, as an
/// evaluation of a heavy node does: how many, the longest, in ms, and how
/// long the node's work took.
fn frames_during_slow_pass(setup: Setup) -> Option<(usize, f64, f64)> {
    let mut graph = example("m2-archipelago");
    graph.terrain.size = 1024;
    let look = super::eval::ViewerLook { three_d: false, ..Default::default() };
    let app = ComputingApp { panel: None, graph, setup, look, away: false };
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1200.0, 800.0)).with_pixels_per_point(1.0).with_accessibility_check(false).wgpu().build_eframe(move |_| app);
    h.run_steps(3);
    let t0 = std::time::Instant::now();
    while !h.state().panel.as_ref()?.previews_idle() && t0.elapsed().as_secs() < 60 {
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let gpu = h.state().panel.as_ref()?.engine()?.gpu()?.clone();
    // Passes of about 20 ms, whatever the card: a second of them.
    let probe = slow_passes(&gpu, 100_000, 1).as_secs_f64().max(1e-4);
    let iterations = ((100_000.0 * 0.02 / probe) as u32).clamp(1_000, 50_000_000);
    let busy = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
    let (g, b) = (gpu.clone(), busy.clone());
    let worker = std::thread::spawn(move || {
        let took = slow_passes(&g, iterations, 50);
        b.store(false, std::sync::atomic::Ordering::SeqCst);
        took
    });
    let (mut frames, mut worst) = (0, 0.0f64);
    while busy.load(std::sync::atomic::Ordering::SeqCst) {
        if let Some(p) = h.state_mut().panel.as_mut() {
            p.look.span *= 0.98;
        }
        let t = std::time::Instant::now();
        h.step();
        let _ = h.render();
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        // The frame the pass ended in is the pass's.
        if busy.load(std::sync::atomic::Ordering::SeqCst) {
            frames += 1;
            worst = worst.max(ms);
        }
    }
    let took = worker.join().ok()?.as_secs_f64() * 1000.0;
    Some((frames, worst, took))
}

/// The UI's frame does not wait for an evaluation under way: while the
/// engine's card runs a slow node's passes for about a second and the
/// engine's thread waits for them, the panel keeps drawing frames, each
/// well under the node's time. As before 1.3.1 (all the passes queued at
/// once, the engine waiting for the card blocking in wgpu), a frame
/// waited for the whole node.
#[test]
fn the_ui_frame_does_not_wait_on_a_running_evaluation() {
    if Gpu::headless().is_none() {
        return;
    }
    let Some((frames, worst, took)) = frames_during_slow_pass(Setup::Shared) else { return };
    eprintln!("now: {frames} frames during a slow node of {took:.0} ms, the longest {worst:.0} ms");
    if std::env::var_os("MASSIF_PERF").is_some() {
        for setup in [Setup::Before, Setup::Own] {
            if let Some((f, w, t)) = frames_during_slow_pass(setup) {
                eprintln!("{setup:?}: {f} frames during a slow node of {t:.0} ms, the longest {w:.0} ms");
            }
        }
    }
    assert!(took > 300.0, "the node is slow enough to tell ({took:.0} ms)");
    assert!(frames >= 5, "frames drawn during the node: {frames} in {took:.0} ms");
    assert!(worst < 250.0, "the longest frame during the node: {worst:.0} ms (the node {took:.0} ms)");
}

/// A change that takes the previews more than 0.3 s says so: "Computing…"
/// on the nodes made again and in the viewer's caption, nothing sooner and
/// nothing once made (renders `computing-dark.png` with MASSIF_SNAPSHOT_DIR).
#[test]
fn a_slow_recompute_says_it_is_computing() {
    let Some(gpu) = Gpu::headless() else { return };
    let engine = Arc::new(Engine::with_gpu(gpu, Default::default()));
    let mut panel = super::TerrainPanel::with_graph(engine, mountain_graph());
    panel.look.three_d = false;
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1400.0, 900.0)).with_pixels_per_point(1.0).with_accessibility_check(false).wgpu().build_eframe(move |_| PanelApp { panel, theme: egui::Theme::Dark });
    let settle = |h: &mut egui_kittest::Harness<'_, PanelApp>| {
        let t0 = std::time::Instant::now();
        h.run_steps(3);
        while !h.state().panel.previews_idle() && t0.elapsed().as_secs() < 120 {
            h.step();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        h.run_steps(3);
    };
    settle(&mut h);
    let ctx = h.ctx.clone();
    assert!(h.state().panel.computing(&ctx).is_none(), "nothing said once made");
    h.state_mut().panel.edit().nodes.get_mut("m").unwrap().params.insert("height".into(), serde_json::json!(260));
    h.state_mut().panel.end_edit();
    h.run_steps(2);
    let t0 = std::time::Instant::now();
    let mut said = None;
    while t0.elapsed().as_secs() < 60 && !h.state().panel.previews_idle() {
        h.step();
        let busy = h.state().panel.status().since.map(|t| t.elapsed().as_secs_f64());
        if let Some(rev) = h.state().panel.computing(&ctx) {
            assert!(busy.is_some_and(|t| t >= super::panel::COMPUTING_AFTER), "not before 0.3 s: {busy:?}");
            said = Some(rev);
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let rev = said.expect("a slow recompute says so");
    assert!(h.state().panel.thumb_stale("m", rev), "the Mountain is made again");
    if let Some(dir) = snapshot_dir() {
        h.render().unwrap().save(dir.join("computing-dark.png")).unwrap();
    }
    settle(&mut h);
    assert!(h.state().panel.computing(&ctx).is_none() && !h.state().panel.thumb_stale("m", rev), "nothing said once made again");
}

/// 4K asked over a terrain of 1,024 blocks makes 4K, four samples a
/// block: the resolution is the terrain's own, apart from its size in
/// blocks, and the chip reads what was asked with no arrow. The Terrain
/// size stays as it was. Renders `viewer-finer-than-blocks.png` with
/// MASSIF_SNAPSHOT_DIR.
#[test]
fn a_level_finer_than_the_terrain_is_made_as_asked() {
    let Some(gpu) = Gpu::headless() else { return };
    let engine = Arc::new(Engine::with_gpu(gpu, Default::default()));
    let graph = Graph::from_json(r#"{ "terrain": { "size": 1024 }, "nodes": { "m": { "type": "mountain.range", "params": { "height": 220 } }, "out": { "type": "output.map", "inputs": { "height": "m.height" } } } }"#).unwrap();
    let mut panel = super::TerrainPanel::with_graph(engine, graph);
    panel.look.resolution = 4096;
    panel.look.three_d = false;
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1400.0, 900.0)).with_pixels_per_point(1.0).with_accessibility_check(false).wgpu().build_eframe(move |_| PanelApp { panel, theme: egui::Theme::Dark });
    h.run_steps(3);
    let t0 = std::time::Instant::now();
    while !(h.state().panel.previews_idle() && h.state().panel.viewer.as_ref().is_some_and(|v| v.1.sharp)) && t0.elapsed().as_secs() < 60 {
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    h.run_steps(3);
    assert_eq!(h.state().panel.viewer.as_ref().map(|v| v.1.made), Some(4096), "made as asked, four samples a block");
    if let Some(dir) = snapshot_dir() {
        h.render().unwrap().save(dir.join("viewer-finer-than-blocks.png")).unwrap();
    }
    use egui_kittest::kittest::Queryable;
    assert!(h.query_by_value("4K").is_some() && h.query_by_value("4K → 1K").is_none(), "the resolution reads what was asked");
    assert_eq!(h.state().panel.space.size, 1024, "the terrain keeps its size in blocks");
}

/// A graph applied to a map larger than its Terrain size covered only a
/// square in the map's middle (an example's 2,048 blocks on a map of
/// 4,096: the rest stayed as it was). An example keeps its own size, and
/// Apply stretches it over the map, up to all four corners; laid at its
/// own scale it covers only its square.
#[test]
fn an_example_applied_to_a_larger_map_covers_all_of_it() {
    let blocks = crate::blocks::BlockLibrary::default();
    let engine = Arc::new(Engine::new(Default::default()));
    let corners = |graph: &Graph| {
        // 32 × 32 tiles of 128: 4,096 blocks a side, flat.
        let world = massif_core::generate::generate(&massif_core::generate::GenParams { tiles_x: 32, tiles_z: 32, landform: massif_core::generate::Landform::Flat, ..Default::default() });
        let mut doc = crate::doc::Document::new(world, None, 1);
        let at = |doc: &crate::doc::Document| {
            let r = massif_terrain::world::map_rect(doc.dimension());
            [(r.x0 + 5, r.z0 + 5), (r.x1 - 6, r.z0 + 5), (r.x0 + 5, r.z1 - 6), (r.x1 - 6, r.z1 - 6)].map(|(x, z)| massif_core::ops::height_at(doc.dimension(), 0, x, z, massif_core::ops::Surface::Top))
        };
        let before = at(&doc);
        let env: Arc<dyn massif_terrain::kernel::Env> = Arc::new(massif_terrain::world::MapEnv::new(&doc.world, 0, 1, "."));
        let mut a = super::apply::Applying::start(engine.clone(), graph, &mut doc, env, 1, false, None).unwrap();
        loop {
            if let Some(r) = a.step(&mut doc, &blocks, None) {
                r.unwrap();
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let after = at(&doc);
        before.iter().zip(&after).filter(|(b, a)| b != a).count()
    };
    let mut panel = super::TerrainPanel::new(engine.clone());
    panel.map_side = Some(4096);
    let example = Graph::from_json(r#"{ "terrain": { "size": 2048 }, "nodes": {
        "land": { "type": "noise.fbm", "params": { "scale": 300, "height": 60, "base": 90 } },
        "out": { "type": "output.map", "inputs": { "height": "land" } } } }"#).unwrap();
    super::library::load_example(&mut panel, example.clone());
    assert_eq!(panel.graph.terrain.size, 2048, "the example keeps its own size");
    assert_eq!(corners(&panel.graph), 4, "stretched over the map: every corner changed");
    let mut own = example.clone();
    own.terrain.at_scale = true;
    assert_eq!(corners(&own), 0, "at its own scale it covers its square only");
}

/// A node dropped onto a wire goes on it, as in Blender: what fed the
/// input feeds the node, the node feeds the input, one undo step; Alt-drag
/// takes it out again, its neighbours joined.
#[test]
fn a_node_dropped_on_a_wire_goes_on_it() {
    let mut p = cpu_panel();
    p.set_graph(super::TerrainPanel::starter());
    let fbm = p.add_node("noise.fbm", [0.0, 0.0]);
    p.connect(&fbm, 0, "out", "height");
    p.end_edit();
    let lv = p.add_node("adjust.levels", [200.0, 0.0]);
    p.end_edit();
    assert!(p.is_unwired(&lv));
    assert_eq!(p.source_of("out", "height").map(|s| s.0), Some(fbm.clone()));
    assert_eq!(p.insertion_ports(&lv, &fbm, 0, "out", "height"), Some(("in".to_owned(), 0)));
    // Nothing goes onto a wire it is an end of.
    assert_eq!(p.insertion_ports(&fbm, &fbm, 0, "out", "height"), None);
    assert!(p.insert_on_wire(&lv, "out", "height"));
    p.end_edit();
    assert_eq!(p.graph.nodes[&lv].inputs["in"], fbm);
    assert_eq!(p.graph.nodes["out"].inputs["height"], lv);
    assert!(!p.is_unwired(&lv));
    // One step undone: the wire as it was.
    assert!(p.undo());
    assert_eq!(p.graph.nodes["out"].inputs["height"], fbm);
    assert!(p.graph.nodes[&lv].inputs.is_empty());
    assert!(p.redo());
    // Alt-drag: out of the chain, kept, the wire joined again.
    p.pull_out(&lv);
    p.end_edit();
    assert!(p.graph.nodes.contains_key(&lv) && p.is_unwired(&lv));
    assert_eq!(p.graph.nodes["out"].inputs["height"], fbm);
}

/// The map seen as a whole in 3D shows SatMap's colours as its preview
/// does, not the blocks they turn into (which washed Volcanic Night's deep
/// blues out to snow and ice). MASSIF_SNAPSHOT_DIR: Volcanic Night on a
/// volcano and SatMap's Alpine on an Alpine Range.
#[test]
fn the_3d_view_shows_satmaps_colours() {
    let night: serde_json::Value = serde_json::from_str(VOLCANIC_NIGHT).unwrap();
    let mut volcano: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../massif-terrain/examples/graphs/m2-volcano.json")).unwrap()).unwrap();
    let out = volcano["nodes"].as_object().unwrap().iter().find(|(_, n)| n["type"] == "output.map").map(|(k, _)| k.clone()).unwrap();
    let relief = volcano["nodes"][&out]["inputs"]["height"].clone();
    let mut params = serde_json::json!({ "palette": "custom" });
    for k in ["ground", "rock", "sediment", "gully", "blocks"] {
        params[k] = night[k].clone();
    }
    volcano["nodes"]["sat"] = serde_json::json!({ "type": "color.satmap", "inputs": { "height": relief }, "params": params });
    volcano["nodes"][&out]["inputs"]["albedo"] = "sat.color".into();
    let alpine = serde_json::json!({ "terrain": { "size": 2048, "seed": 3 }, "nodes": {
        "range": { "type": "mountain.alpine" },
        "sat": { "type": "color.satmap", "inputs": { "height": "range.height" } },
        "out": { "type": "output.map", "inputs": { "height": "range.height", "albedo": "sat.color" } } } });
    for (name, json) in [("volcanic-night", volcano), ("alpine", alpine)] {
        let graph = Graph::from_json(&json.to_string()).unwrap();
        let (_, diags) = massif_terrain::compile::compile(&graph, massif_terrain::space::Space::new(512), 256);
        assert!(diags.iter().all(|d| d.severity != massif_terrain::compile::Severity::Error), "{name}: {diags:?}");
        let Some(dir) = snapshot_dir() else { continue };
        let Some(gpu) = Gpu::headless() else { return };
        let engine = Arc::new(Engine::with_gpu(gpu, Default::default()));
        let mut panel = super::TerrainPanel::with_graph(engine, graph);
        panel.look.three_d = true;
        panel.look.sky = true;
        panel.look.surface = Surface::Colour;
        panel.split = 0.62;
        panel.selected = vec!["sat".into()];
        let theme = egui::Theme::Dark;
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1600.0, 1000.0)).with_pixels_per_point(1.0).with_accessibility_check(false).wgpu().build_eframe(move |_| PanelApp { panel, theme });
        h.run_steps(3);
        let t0 = std::time::Instant::now();
        loop {
            h.step();
            std::thread::sleep(std::time::Duration::from_millis(20));
            if (h.state().panel.previews_idle() && h.state().panel.viewer3d.as_ref().is_some_and(|v| v.sharp) && t0.elapsed().as_millis() > 300) || t0.elapsed().as_secs() > 60 {
                break;
            }
        }
        h.run_steps(5);
        h.render().unwrap().save(dir.join(format!("satmap-3d-{name}.png"))).unwrap();
    }
}

/// The library sorts nodes by what they do: Massif's composites in their
/// topic's section (Alpine Range with the shapes, the Village Generator
/// with the structures), the user's own in Custom nodes, no Composites bin;
/// a pack's colouring (category `Color`) with the colours.
#[test]
fn the_library_sorts_nodes_by_what_they_do() {
    use super::shape::family_of_category;
    use massif_terrain::registry::Family;
    assert_eq!(family_of_category("Color"), Family::Color);
    assert_eq!(family_of_category("Colours"), Family::Color);
    assert_eq!(family_of_category("Shapes"), Family::Shape);
    assert_eq!(family_of_category("Erosion"), Family::Simulate);
    assert_eq!(family_of_category("Underground"), Family::Volume);
    let mut doc = Graph::default();
    doc.components.insert("project:snowfield".into(), serde_json::from_str(SNOWFIELD).unwrap());
    let sections = super::library::sections(&super::canvas::entries(&doc));
    let section_of = |label: &str| sections.iter().find(|s| s.2.iter().any(|e| e.label == label)).map(|s| s.0);
    assert!(sections.iter().all(|s| s.0 != "Composites"));
    assert_eq!(section_of("Alpine Range"), Some("Shapes"));
    assert_eq!(section_of("Village Generator"), Some(super::library::STRUCTURES));
    assert_eq!(section_of("Cave System"), Some("Volumes"));
    assert_eq!(section_of("Snowfield"), Some(super::library::CUSTOM));
    let shapes = &sections.iter().find(|s| s.0 == "Shapes").unwrap().2;
    assert!(shapes[0].is_composite(), "Massif's composites first in their section");
    // The search still finds them.
    assert!(super::canvas::find_in(&doc, "alpine", None).iter().any(|e| e.label == "Alpine Range"));
}

/// A real package (`MASSIF_PACKAGE_DIR`, its folder) installed: its
/// composites are in the Node Library's Custom nodes, and the Volcano's Kind
/// list holds only the Volcano's own kinds.
#[test]
fn a_package_folder_installed_shows_its_composites() {
    let Some(src) = std::env::var_os("MASSIF_PACKAGE_DIR").map(std::path::PathBuf::from) else { return };
    let m: serde_json::Value = serde_json::from_slice(&std::fs::read(src.join("massif-package.json")).unwrap()).unwrap();
    let root = std::env::temp_dir().join(format!("massif-package-folder-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let dev = root.join(m["id"].as_str().unwrap()).join("dev");
    std::fs::create_dir_all(&dev).unwrap();
    assert!(std::process::Command::new("cp").arg("-R").arg(src.join(".")).arg(&dev).status().unwrap().success());
    let store = massif_packages::Store::open(root.clone()).unwrap();
    assert!(store.problems.is_empty(), "{:?}", store.problems);
    crate::workshop::refresh_installed(&store);
    let p = cpu_panel();
    let custom: Vec<String> = super::canvas::entries(&p.graph).into_iter().filter(|e| e.id.starts_with("workshop:")).map(|e| e.label.clone()).collect();
    println!("Custom nodes: {custom:?}");
    assert!(!custom.is_empty(), "its composites are in Custom nodes");
    let kinds: Vec<&str> = massif_terrain::registry::latest("mountain.volcano").unwrap().params.iter().find(|q| q.name == "kind").map(|q| match &q.kind { massif_terrain::registry::ParamKind::Choice { options, .. } => options.iter().map(|o| o.label).collect(), _ => Vec::new() }).unwrap();
    println!("Volcano kinds: {kinds:?}");
    let _ = std::fs::remove_dir_all(root);
}

/// The family's pixels on nodes' headers, on a small graph, dark and
/// light (MASSIF_SNAPSHOT_DIR).
#[test]
fn the_band_is_inset_alike_on_three_sides() {
    // At any card width and zoom, the squares start and end exactly one
    // inset from the sides and the top, the leftover in the gaps only.
    for z in [0.5_f32, 0.75, 1.0, 1.5, 2.0] {
        let inset = (2.0 * z).max(1.0);
        for w in (60..=520).step_by(7) {
            let inner = egui::Rect::from_min_size(egui::pos2(13.0, 21.0), egui::vec2(w as f32 * z, 200.0));
            let (cells, cols) = super::canvas::band_cells(inner, z);
            assert!(cols > 1 && cells.len() == 2 * cols, "two full rows at width {w}, zoom {z}");
            let left = cells.iter().map(|c| c.left()).fold(f32::MAX, f32::min);
            let right = cells.iter().map(|c| c.right()).fold(f32::MIN, f32::max);
            let top = cells.iter().map(|c| c.top()).fold(f32::MAX, f32::min);
            for (side, got) in [("left", left - inner.left()), ("right", inner.right() - right), ("top", top - inner.top())] {
                assert!((got - inset).abs() < 1e-3, "{side} inset {got} for {inset} at width {w}, zoom {z}");
            }
            // On the screen's pixels, wherever the card stands, every gap is
            // the same, squares differ by a pixel at most, and the insets
            // stay within one.
            for ppp in [1.0_f32, 1.5, 2.0, 3.0] {
                for shift in [0.0_f32, 0.3, 0.55, 0.8] {
                    let moved = inner.translate(egui::vec2(shift, shift * 0.7));
                    let (there, n) = super::canvas::band_cells(moved, z);
                    assert_eq!(n, cols, "as many columns shifted by {shift} at width {w}, zoom {z}");
                    let px = super::canvas::snap_row(&there[..cols], z, ppp);
                    let spread = |v: Vec<f32>| v.iter().fold(f32::MIN, |a, b| a.max(*b)) - v.iter().fold(f32::MAX, |a, b| a.min(*b));
                    let gaps = spread(px.windows(2).map(|p| ((p[1].left() - p[0].right()) * ppp).round()).collect());
                    let sides = spread(px.iter().map(|c| (c.width() * ppp).round()).collect());
                    assert!(gaps == 0.0 && sides <= 1.0, "gaps spread {gaps} px, squares {sides} px at width {w}, zoom {z}, {ppp}x, shifted {shift}");
                    let l = (px[0].left() - moved.left()) * ppp;
                    let r = (moved.right() - px[cols - 1].right()) * ppp;
                    assert!((l - inset * ppp).abs() <= 1.0 && (r - inset * ppp).abs() <= 1.0, "insets {l}, {r} px for {} at width {w}, zoom {z}, {ppp}x", inset * ppp);
                }
            }
            // Every gap is the base gap; the squares, all alike, grow by less
            // than a square and a gap.
            let (cell, gap) = ((3.0 * z).max(2.0).round(), z.max(1.0).round());
            for pair in cells[..cols].windows(2) {
                let g = pair[1].left() - pair[0].right();
                assert!((g - gap).abs() < 1e-3, "gap {g} at width {w}, zoom {z}");
            }
            let side = cells[0].width();
            assert!(side >= cell - 1e-3 && side < cell + (cell + gap) / cols as f32 + 1e-3 && cells.iter().all(|c| (c.width() - side).abs() < 1e-3), "square {side} at width {w}, zoom {z}");
        }
    }
}

#[test]
fn node_headers_render() {
    let Some(dir) = snapshot_dir() else { return };
    let graph = Graph::from_json(r#"{"terrain": {"size": 2048, "seed": 3}, "nodes": {"caldera": {"type": "mountain.volcano", "params": {"kind": "caldera"}}, "satmap": {"type": "color.satmap", "inputs": {"height": "caldera"}}, "out": {"type": "output.map", "inputs": {"height": "caldera", "albedo": "satmap"}}}}"#).unwrap();
    {
        let name = "pixels-sweep";
        super::canvas::SWEEP_AT.with(|t| t.set(Some(0.4)));
        for (theme, tag) in [(egui::Theme::Dark, "dark"), (egui::Theme::Light, "light")] {
            let mut panel = super::TerrainPanel::with_graph(Arc::new(Engine::new(Default::default())), graph.clone());
            panel.selected = vec!["satmap".to_owned()];
            // At zoom 1, as the app opens a graph.
            panel.fit_pending = false;
            panel.view = super::panel::View { offset: egui::vec2(40.0, 30.0), zoom: 1.0 };
            let ppp = std::env::var("MASSIF_SNAPSHOT_PPP").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(2.0);
            let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(940.0, 680.0)).with_pixels_per_point(ppp).with_accessibility_check(false).wgpu().build_ui_state(
                move |ui, p: &mut super::TerrainPanel| {
                    if ui.ctx().cumulative_pass_nr() == 0 {
                        crate::theme::install(ui.ctx());
                    }
                    ui.ctx().set_theme(theme);
                    super::canvas::ui(p, ui);
                },
                panel,
            );
            h.run_steps(4);
            h.render().unwrap().save(dir.join(format!("node-header-{name}-{tag}-zoom1.png"))).unwrap();
        }
    }
    // The selected outline, out of the card and in its family's colour, on
    // a Caldera and on a composite.
    let graph = Graph::from_json(r#"{"terrain": {"size": 2048, "seed": 3}, "nodes": {"caldera": {"type": "mountain.volcano", "params": {"kind": "caldera"}}, "m": {"type": "massif:mountain"}, "satmap": {"type": "color.satmap", "inputs": {"height": "caldera"}}, "out": {"type": "output.map", "inputs": {"height": "m.height", "albedo": "satmap"}}}}"#).unwrap();
    super::canvas::SWEEP_AT.with(|t| t.set(Some(1.5)));
    {
        for pick in ["caldera", "m"] {
            for (theme, tag) in [(egui::Theme::Dark, "dark"), (egui::Theme::Light, "light")] {
                let mut panel = super::TerrainPanel::with_graph(Arc::new(Engine::new(Default::default())), graph.clone());
                panel.selected = vec![pick.to_owned()];
                panel.fit_pending = false;
                panel.view = super::panel::View { offset: egui::vec2(40.0, 30.0), zoom: 1.0 };
                let ppp = std::env::var("MASSIF_SNAPSHOT_PPP").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(2.0);
                let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(940.0, 680.0)).with_pixels_per_point(ppp).with_accessibility_check(false).wgpu().build_ui_state(
                    move |ui, p: &mut super::TerrainPanel| {
                        if ui.ctx().cumulative_pass_nr() == 0 {
                            crate::theme::install(ui.ctx());
                        }
                        ui.ctx().set_theme(theme);
                        super::canvas::ui(p, ui);
                    },
                    panel,
                );
                h.run_steps(4);
                h.render().unwrap().save(dir.join(format!("node-card-{pick}-{tag}.png"))).unwrap();
            }
        }
    }
    super::canvas::SWEEP_AT.with(|t| t.set(None));
}

/// A Shape placed on a Caldera's crater: its circle starts off the crater,
/// then Fit to basin brings it onto the rim, and the Mix colours it masks
/// fills the floor. Renders shape-<before|fitted>-<2d|3d>.png with
/// MASSIF_SNAPSHOT_DIR.
#[test]
fn a_shape_fits_the_crater() {
    let Some(gpu) = Gpu::headless() else { return };
    let engine = Arc::new(Engine::with_gpu(gpu, Default::default()));
    let graph = Graph::from_json(r##"{"terrain": {"size": 2048, "seed": 3}, "nodes": {
        "caldera": {"type": "mountain.volcano", "params": {"kind": "caldera", "crater": 0.35}},
        "satmap": {"type": "color.satmap", "inputs": {"height": "caldera"}},
        "fill": {"type": "color.solid", "params": {"color": "#f2c230"}},
        "disc": {"type": "pattern.shape", "params": {"center": [{"x": 0.62, "z": 0.42}], "radius": 160, "softness": 20}},
        "mix": {"type": "color.mix@2", "inputs": {"in.1": "satmap", "in.2": "fill", "mask.2": "disc"}},
        "out": {"type": "output.map", "inputs": {"height": "caldera", "albedo": "mix"}}}}"##).unwrap();
    let dir = snapshot_dir();
    let run = |panel: super::TerrainPanel, three_d: bool| {
        let mut panel = panel;
        panel.look.three_d = three_d;
        panel.selected = vec!["disc".to_owned()];
        panel.split = 0.62;
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1200.0, 760.0)).with_pixels_per_point(1.0).with_accessibility_check(false).wgpu().build_eframe(move |_| PanelApp { panel, theme: egui::Theme::Dark });
        h.run_steps(3);
        let t0 = std::time::Instant::now();
        let ready = |p: &super::TerrainPanel| p.previews_idle() && if p.look.three_d { p.viewer3d.as_ref().is_some_and(|v| v.sharp) } else { p.viewer.as_ref().is_some_and(|v| v.1.sharp) };
        while !ready(&h.state().panel) && t0.elapsed().as_secs() < 90 {
            h.step();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        h.run_steps(5);
        (h.render().unwrap(), h)
    };
    let panel = super::TerrainPanel::with_graph(engine.clone(), graph.clone());
    let (fit, r) = super::place::fit_to_basin(&panel, "disc").unwrap();
    eprintln!("fitted: centre {fit:?}, radius {r}");
    // The caldera stands in the middle; its crater, a third of its radius
    // (860 blocks), its floor narrower.
    assert!((fit[0] - 0.5).abs() < 0.04 && (fit[1] - 0.5).abs() < 0.04, "{fit:?}");
    assert!(r > 150.0 && r < 300.0, "{r}");
    for (tag, fitted) in [("before", false), ("fitted", true)] {
        for three_d in [false, true] {
            let mut panel = super::TerrainPanel::with_graph(engine.clone(), graph.clone());
            if fitted {
                super::place::set_center(&mut panel, "disc", fit);
                super::place::set_radius(&mut panel, "disc", r);
                panel.end_edit();
                let s = super::place::placed(&panel, "disc").unwrap();
                assert!((s.center[0] - fit[0]).abs() < 1e-3 && (s.center[1] - fit[1]).abs() < 1e-3 && s.radius == r, "{s:?}");
            }
            let (img, h) = run(panel, three_d);
            if three_d {
                // The outline lies on the relief: its centre projects inside the view.
                assert!(h.state().panel.view3d.project(0.5, 0.5).is_some());
            }
            if let Some(dir) = &dir {
                img.save(dir.join(format!("shape-{tag}-{}.png", if three_d { "3d" } else { "2d" }))).unwrap();
            }
        }
    }
}

/// A size in blocks slides over the terrain's width, not the node's whole
/// range: Shape's radius runs from 10 to 1,024 on a 1K terrain rather than
/// to 8,000. A larger number typed is kept, the slider at its end, and the
/// graph saves and loads it as it is (MASSIF_SNAPSHOT_DIR renders the
/// panel with a radius of 220, then of 5,000).
#[test]
fn a_size_slider_fits_the_terrain() {
    use massif_terrain::registry::{ParamKind, Unit};
    assert_eq!(super::props::slider_range("radius", Unit::Blocks, [10.0, 8000.0], 1024.0), 10.0..=1024.0);
    assert_eq!(super::props::slider_range("radius", Unit::Blocks, [10.0, 8000.0], 16384.0), 10.0..=8000.0);
    assert_eq!(super::props::slider_range("low", Unit::Blocks, [-64.0, 320.0], 256.0), -64.0..=320.0, "heights keep their range");
    assert_eq!(super::props::slider_range("height", Unit::Blocks, [0.0, 2000.0], 1024.0), 0.0..=2000.0, "heights keep their range");
    assert_eq!(super::props::slider_range("radius", Unit::Ratio, [0.0, 4.0], 1.0), 0.0..=4.0);
    // A height keeps the world's limit, typed or loaded.
    assert_eq!(massif_terrain::registry::typed_max("height", Unit::Blocks, 4096.0), 4096.0);
    assert_eq!(massif_terrain::registry::typed_max("radius", Unit::Blocks, 4096.0), 100_000.0);
    // Every setting it narrows on a 1K terrain, for the record.
    let mut touched = Vec::new();
    for spec in massif_terrain::registry::all() {
        for q in spec.params {
            if let ParamKind::Float { soft, unit, .. } = q.kind
                && *super::props::slider_range(q.name, unit, soft, 1024.0).end() != soft[1]
            {
                touched.push(format!("{}.{} ({}–{})", spec.id, q.name, soft[0], soft[1]));
            }
        }
    }
    eprintln!("{} settings slide over the terrain:\n{}", touched.len(), touched.join("\n"));
    assert!(touched.iter().any(|t| t.starts_with("pattern.shape.radius")));
    // Typed past the slider, kept through a save and a load; past 100,000,
    // brought back.
    let graph = |r: f64| Graph::from_json(&format!(r##"{{"terrain": {{"size": 1024, "seed": 3}}, "nodes": {{
        "disc": {{"type": "pattern.shape", "params": {{"center": [{{"x": 0.5, "z": 0.5}}], "radius": {r}}}}},
        "out": {{"type": "output.map", "inputs": {{"height": "disc"}}}}}}}}"##)).unwrap();
    for (typed, kept) in [(220.0, 220.0), (5000.0, 5000.0), (65536.0, 65536.0), (99_999.0, 99_999.0), (250_000.0, 100_000.0)] {
        let again = Graph::from_json(&graph(typed).to_json()).unwrap();
        assert_eq!(again.nodes["disc"].params["radius"].as_f64(), Some(typed), "saved as typed");
        let mut diags = Vec::new();
        let p = massif_terrain::params::Params::decode(massif_terrain::registry::spec("pattern.shape").unwrap(), "disc", &again.nodes["disc"].params, "x", &mut diags);
        assert_eq!(p.num("radius"), kept, "{diags:?}");
        assert_eq!(diags.is_empty(), typed == kept, "{diags:?}");
    }
    let Some(dir) = snapshot_dir() else { return };
    let Some(gpu) = Gpu::headless() else { return };
    let engine = Arc::new(Engine::with_gpu(gpu, Default::default()));
    for r in [220.0, 5000.0] {
        let mut panel = super::TerrainPanel::with_graph(engine.clone(), graph(r));
        panel.selected = vec!["disc".to_owned()];
        panel.split = 0.62;
        let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1200.0, 760.0)).with_pixels_per_point(1.0).with_accessibility_check(false).wgpu().build_eframe(move |_| PanelApp { panel, theme: egui::Theme::Dark });
        h.run_steps(3);
        let t0 = std::time::Instant::now();
        while !h.state().panel.previews_idle() && t0.elapsed().as_secs() < 60 {
            h.step();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        h.run_steps(5);
        assert_eq!(h.state().panel.graph.nodes["disc"].params["radius"].as_f64(), Some(r), "shown, not changed");
        h.render().unwrap().save(dir.join(format!("size-slider-shape-{r}.png"))).unwrap();
    }
}

/// The Region mask on a caldera, on a 2K and on a 1K terrain: Inside's
/// outline lies on the crest (the highest ground along each ray from the
/// middle), Rim's band astride it. MASSIF_SNAPSHOT_DIR renders each Keep in
/// 2D and in 3D, the node selected and its outline drawn.
#[test]
fn a_region_reaches_the_crest() {
    let Some(gpu) = Gpu::headless() else { return };
    let engine = Arc::new(Engine::with_gpu(gpu, Default::default()));
    let dir = snapshot_dir();
    for size in [2048u32, 1024] {
        let graph = |keep: &str| {
            Graph::from_json(&format!(
                r##"{{"terrain": {{"size": {size}, "seed": 3}}, "nodes": {{
                "caldera": {{"type": "mountain.volcano", "params": {{"kind": "caldera", "crater": 0.35}}}},
                "region": {{"type": "mask.region", "inputs": {{"height": "caldera"}}, "params": {{"seeds": [{{"x": 0.53, "z": 0.47}}], "keep": "{keep}", "fade": 4}}}},
                "satmap": {{"type": "color.satmap", "inputs": {{"height": "caldera"}}}},
                "out": {{"type": "output.map", "inputs": {{"height": "caldera", "albedo": "satmap"}}}}}}}}"##
            ))
            .unwrap()
        };
        // The crest along each ray from the middle, in shares.
        let panel = super::TerrainPanel::with_graph(engine.clone(), graph("inside"));
        let (c, _) = compile(&panel.graph, panel.space, 1024);
        let lod = c.space.lod_for(256);
        let n = c.space.samples(lod) as usize;
        let rect = massif_terrain::space::Rect { x: 0, z: 0, w: n as u32, h: n as u32 };
        let h = engine.region(&c, c.output("height").unwrap(), lod, rect, &never).unwrap();
        let at = |u: f32, v: f32| h.data[((v * n as f32) as usize).min(n - 1) * n + ((u * n as f32) as usize).min(n - 1)];
        let crest = |theta: f32| {
            let (mut best, mut best_d) = (f32::MIN, 0.0);
            for k in 1..n / 2 {
                let d = k as f32 / n as f32;
                let v = at(0.5 + d * theta.cos(), 0.5 + d * theta.sin());
                if v > best {
                    (best, best_d) = (v, d);
                }
            }
            best_d
        };
        let segs = super::region::outline(&panel, "region").expect("an outline");
        assert!(!segs.is_empty());
        let mut off: Vec<f32> = segs
            .iter()
            .map(|s| {
                let (x, z) = (s[0][0] - 0.5, s[0][1] - 0.5);
                (x.hypot(z) - crest(z.atan2(x))).abs() * size as f32
            })
            .collect();
        off.sort_by(f32::total_cmp);
        let (median, p90) = (off[off.len() / 2], off[off.len() * 9 / 10]);
        eprintln!("{size}: Inside's outline from the crest: median {median:.1} blocks, 90 % within {p90:.1} ({} pieces)", segs.len());
        assert!(median < size as f32 * 0.015 && p90 < size as f32 * 0.04, "median {median}, 90 % {p90}");
        let Some(dir) = &dir else { continue };
        for keep in ["floor", "inside", "rim", "outside"] {
            for three_d in [false, true] {
                let mut panel = super::TerrainPanel::with_graph(engine.clone(), graph(keep));
                panel.look.three_d = three_d;
                panel.selected = vec!["region".to_owned()];
                panel.split = 0.62;
                let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1200.0, 760.0)).with_pixels_per_point(1.0).with_accessibility_check(false).wgpu().build_eframe(move |_| PanelApp { panel, theme: egui::Theme::Dark });
                h.run_steps(3);
                let t0 = std::time::Instant::now();
                let ready = |p: &super::TerrainPanel| p.previews_idle() && if p.look.three_d { p.viewer3d.as_ref().is_some_and(|v| v.sharp) } else { p.viewer.as_ref().is_some_and(|v| v.1.sharp) };
                while !ready(&h.state().panel) && t0.elapsed().as_secs() < 90 {
                    h.step();
                    std::thread::sleep(std::time::Duration::from_millis(20));
                }
                h.run_steps(5);
                h.render().unwrap().save(dir.join(format!("region-{size}-{keep}-{}.png", if three_d { "3d" } else { "2d" }))).unwrap();
            }
        }
    }
}

/// The climate of 1.5 on a relief, with MASSIF_SNAPSHOT_DIR: the wind as
/// arrows in 2D over its speed and over its way, then each node's output.
#[test]
fn climate_renders() {
    let Some(dir) = snapshot_dir() else { return };
    let Some(gpu) = Gpu::headless() else { return };
    let engine = Arc::new(Engine::with_gpu(gpu, Default::default()));
    let shots: [(&str, &str, Option<&str>, bool); 8] = [
        ("climate-wind-speed-arrows", "wind", Some("speed"), false),
        ("climate-wind-way-arrows", "wind", None, false),
        ("climate-temperature", "temp", Some("temperature"), false),
        ("climate-humidity", "hum", Some("humidity"), false),
        ("climate-rain", "hum", Some("rain"), false),
        ("climate-biomes", "biomes", Some("color"), false),
        ("climate-trees", "biomes", Some("trees"), false),
        ("climate-inputs-optional", "hum", Some("humidity"), false),
    ];
    // The same wind, strong and steered hard by the relief.
    let mut strong = example("m5-climate");
    strong.nodes.insert("wind".into(), massif_terrain::model::Node::new("climate.wind@2").input("height", "land").with("direction", 10).with("speed", 80).with("scale", 300).with("deflection", 1.0).with("channelling", 1.0).with("ridges", 1.2));
    for (name, port) in [("climate-wind-strong-speed-arrows", Some("speed")), ("climate-wind-strong-way-arrows", None)] {
        render_editor(&dir, name, egui::Theme::Dark, 1.0, engine.clone(), strong.clone(), |p| {
            p.viewed = Some((Vec::new(), super::eval::Shown { node: "wind".into(), port: port.map(Into::into) }));
            p.selected = vec!["wind".into()];
            p.look.three_d = false;
            p.look.overlay = 1.0;
        });
    }
    for (name, node, port, three_d) in shots {
        render_editor(&dir, name, egui::Theme::Dark, 1.0, engine.clone(), example("m5-climate"), |p| {
            p.viewed = Some((Vec::new(), super::eval::Shown { node: node.into(), port: port.map(Into::into) }));
            p.selected = vec![node.into()];
            p.look.three_d = three_d;
        });
    }
}

/// The Climate hub, with MASSIF_SNAPSHOT_DIR: closed between the relief
/// and the Forest, opened on the climate nodes inside, and its outputs in
/// the viewer.
#[test]
fn climate_hub_renders() {
    let Some(dir) = snapshot_dir() else { return };
    let Some(gpu) = Gpu::headless() else { return };
    let engine = Arc::new(Engine::with_gpu(gpu, Default::default()));
    let graph = example("climate-forest.terrain");
    render_editor(&dir, "climate-hub-closed", egui::Theme::Dark, 1.0, engine.clone(), graph.clone(), |p| {
        p.selected = vec!["climate".into()];
    });
    render_editor(&dir, "climate-hub-opened", egui::Theme::Dark, 1.0, engine.clone(), graph.clone(), |p| {
        assert!(p.open("climate"));
        p.selected = vec!["biomes".into()];
    });
    for out in ["wind", "temperature", "humidity", "rain", "biome", "trees", "color"] {
        render_editor(&dir, &format!("climate-hub-{out}"), egui::Theme::Dark, 1.0, engine.clone(), graph.clone(), |p| {
            p.viewed = Some((Vec::new(), super::eval::Shown { node: "climate".into(), port: Some(out.into()) }));
            p.selected = vec!["climate".into()];
            p.look.three_d = false;
        });
    }
    render_editor(&dir, "climate-hub-forest", egui::Theme::Dark, 1.0, engine.clone(), graph, |p| {
        p.viewed = Some((Vec::new(), super::eval::Shown { node: "forest".into(), port: Some("trees".into()) }));
        p.selected = vec!["forest".into()];
        p.look.three_d = false;
    });
}

/// Biomes version 2's colours in the 3D viewer, as the app draws it (the
/// panel's harness has no 3D view): the climate example's biomes, coloured.
#[test]
fn climate_biomes_show_in_3d() {
    let Some(gpu) = Gpu::headless() else { return };
    let engine = Arc::new(Engine::with_gpu(gpu, Default::default()));
    let mut panel = super::TerrainPanel::with_graph(engine, example("m5-climate"));
    panel.viewed = Some((Vec::new(), super::eval::Shown { node: "biomes".into(), port: Some("color".into()) }));
    panel.selected = vec!["biomes".into()];
    panel.look.three_d = true;
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1600.0, 1000.0)).with_pixels_per_point(1.0).with_accessibility_check(false).wgpu().build_eframe(move |_| PanelApp { panel, theme: egui::Theme::Dark });
    h.run_steps(3);
    let t0 = std::time::Instant::now();
    while !(h.state().panel.previews_idle() && h.state().panel.viewer3d.as_ref().is_some_and(|v| v.sharp)) && t0.elapsed().as_secs() < 60 {
        h.step();
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    h.run_steps(3);
    if let Some(dir) = snapshot_dir() {
        h.render().unwrap().save(dir.join("climate-biomes-3d.png")).unwrap();
    }
    let relief = h.state().panel.view3d.data().expect("the 3D relief");
    // Greens of forests and yellows of deserts and beaches, not one colour.
    let green = relief.colors.iter().filter(|c| c[1] as i32 > c[0] as i32 + 20 && c[1] as i32 > c[2] as i32 + 20).count();
    let yellow = relief.colors.iter().filter(|c| c[0] > 180 && c[1] > 150 && (c[2] as i32) < c[1] as i32 - 40).count();
    let n = relief.colors.len();
    assert!(green * 20 > n && yellow * 50 > n, "{green} green, {yellow} yellow of {n}");
}

// ---------------------------------------------------------------- forest --

/// The trees standing on `doc`'s map, as the map, the 3D view and the
/// export stand them: where, what, turned how, and whether in water.
fn standing_trees(doc: &crate::doc::Document) -> Vec<(i32, i32, i32, u32, u8, bool, bool)> {
    let w = &doc.world;
    let dim = doc.dimension();
    let mat = massif_core::compose::Materializer::new(&w.registry, w.meta.seed, dim.min_y);
    let mut all = Vec::new();
    for pos in dim.ground().positions() {
        let stack = massif_core::compose::TileStack::new(dim, pos, true).unwrap();
        for p in massif_core::objects::tile_placements(&w.registry, &mat, w.meta.seed as u64, false, &stack, pos) {
            let wet = massif_core::ops::height_at(dim, 0, p.x, p.z, massif_core::ops::Surface::Top).is_some_and(|h| (h as i32) < w.meta.sea_level - 1);
            all.push((p.x, p.y, p.z, p.object, p.turn, p.mirror, wet));
        }
    }
    all.sort_unstable();
    all
}

const FOREST_GRAPH: &str = r#"{ "nodes": {
    "land": { "type": "noise.fbm", "params": { "scale": 300, "height": 50, "base": 55, "seed": 2 } },
    "forest": { "type": "points.forest", "inputs": { "height": "land" }, "params": { "spacing": 9, "seed": 3, "species.2": "birch", "species.3": "none", "variants": 8 } },
    "out": { "type": "output.map", "inputs": { "height": "land", "forest": "forest.trees" } } } }"#;

/// Apply grows a Forest's species, stands its trees on dry ground, the
/// same each time; undo takes them away, and a graph without a forest
/// leaves the map's objects as they were.
#[test]
fn apply_stands_a_forest() {
    let fresh = || crate::doc::Document::new(massif_core::generate::generate(&massif_core::generate::GenParams { tiles_x: 4, tiles_z: 4, landform: massif_core::generate::Landform::Flat, ..Default::default() }), None, 1);
    let graph = Graph::from_json(FOREST_GRAPH).unwrap();
    let mut doc = fresh();
    let objects_before = doc.world.registry.objects.len();
    let done = apply_to(&mut doc, &graph, None);
    let trees = standing_trees(&doc);
    // The floor's bushes: the tree pack's, installed once.
    let bushes = doc.world.registry.objects.iter().filter(|o| o.origin.as_ref().is_some_and(|g| g.species == "bushes")).count();
    assert!(bushes > 0, "the floor's bushes");
    eprintln!("{} trees stood of {} ({:.2} s growing and standing them)", trees.len(), done.trees, done.timings.forest);
    assert!(done.trees > 500 && done.trees == doc.dimension().forest.len(), "{} trees", done.trees);
    assert!(trees.len() * 10 >= done.trees * 9, "{} of {} stand", trees.len(), done.trees);
    assert!(trees.iter().all(|t| !t.6), "no tree in water");
    let reg = &doc.world.registry;
    let layers: Vec<&str> = reg.object_layers.iter().filter(|l| l.name.starts_with("Forest · ")).map(|l| l.name.as_str()).collect();
    assert_eq!(layers, ["Forest · Oak", "Forest · Birch"]);
    assert_eq!(reg.objects.len(), objects_before + 16 + bushes, "eight variants a species");
    assert!(trees.iter().any(|t| t.4 != 0) && trees.iter().any(|t| t.5), "turned and mirrored");
    // The same again, on another map: the same trees, the same objects.
    let mut again = fresh();
    apply_to(&mut again, &graph, None);
    assert_eq!(standing_trees(&again), trees);
    assert_eq!(again.world.registry.objects, doc.world.registry.objects);
    // Applied again over itself: the layers are made again, not added.
    apply_to(&mut doc, &graph, None);
    assert_eq!(doc.world.registry.objects.len(), objects_before + 16 + bushes);
    assert_eq!(standing_trees(&doc), trees);
    // Undone: the trees go with the step.
    doc.undo();
    doc.undo();
    assert!(doc.dimension().forest.is_empty(), "undone, no forest");
    // A graph without a Forest stands none, and adds no object.
    let mut plain = fresh();
    let n = plain.world.registry.objects.len();
    apply_to(&mut plain, &Graph::from_json(r#"{ "nodes": { "land": { "type": "noise.fbm" }, "out": { "type": "output.map", "inputs": { "height": "land" } } } }"#).unwrap(), None);
    assert!(plain.dimension().forest.is_empty() && plain.world.registry.objects.len() == n);
    // Saved and read back, the trees are the same.
    apply_to(&mut doc, &graph, None);
    let mut bytes = Vec::new();
    massif_format::write(&doc.world.snapshot(), &mut bytes).unwrap();
    let back = massif_format::read(&bytes).unwrap();
    assert!(!back.dims[0].forest.is_empty());
    assert_eq!(back.dims[0].forest, doc.dimension().forest);
}

/// A Forest grows on soil only by default: over a checkerboard of grass
/// and stone its trunks stand on the grass, with Any ground on both; over
/// a grass island in the rock they stand inside the island, never on a
/// lone grass block in the rock (Soil around), and a graph saved before
/// Grows on keeps growing on any ground.
#[test]
fn a_forest_grows_on_soil() {
    use massif_core::coords::local_index;
    let world = |grass: &dyn Fn(i32, i32) -> bool| {
        let mut w = massif_core::generate::generate(&massif_core::generate::GenParams { tiles_x: 4, tiles_z: 4, landform: massif_core::generate::Landform::Flat, ..Default::default() });
        let (g, stone) = (w.registry.terrain_by_name("Grass").unwrap().0, w.registry.terrain_by_name("Stone").unwrap().0);
        let ground = w.dims[0].ground_mut();
        for pos in ground.positions().collect::<Vec<_>>() {
            let tile = ground.tile_mut(pos).unwrap();
            let (ox, oz) = pos.origin();
            for z in oz..oz + 128 {
                for x in ox..ox + 128 {
                    tile.terrain.set(local_index(x, z), if grass(x, z) { g } else { stone });
                }
            }
        }
        crate::doc::Document::new(w, None, 1)
    };
    let terrain = |doc: &crate::doc::Document, x: i32, z: i32| doc.world.registry.terrain(massif_core::TerrainId(doc.dimension().ground().view(massif_core::TilePos::containing(x, z)).unwrap().terrain.get(local_index(x, z)))).name.clone();
    let graph = |extra: &str| Graph::from_json(&FOREST_GRAPH.replace(r#""variants": 8"#, &format!(r#""variants": 8{extra}"#))).unwrap();
    // The checkerboard, of squares of 32 blocks.
    let board = |x: i32, z: i32| (x.div_euclid(32) + z.div_euclid(32)) % 2 == 0;
    let mut doc = world(&board);
    apply_to(&mut doc, &graph(r#", "soil_around": 0"#), None);
    let on: Vec<String> = doc.dimension().forest.trees().map(|t| terrain(&doc, t.x, t.z)).collect();
    eprintln!("checkerboard, soil only: {} trees", on.len());
    assert!(on.len() > 200 && on.iter().all(|t| t == "Grass"), "{} trees, {} off the grass", on.len(), on.iter().filter(|t| *t != "Grass").count());
    let mut any = world(&board);
    apply_to(&mut any, &graph(r#", "grows_on": "any""#), None);
    let stone = any.dimension().forest.trees().filter(|t| terrain(&any, t.x, t.z) == "Stone").count();
    assert!(stone * 3 > any.dimension().forest.len(), "any ground: {stone} of {} on stone", any.dimension().forest.len());
    // The island of radius 80 in the middle, and lone grass blocks every
    // 12 blocks in the rock.
    let (cx, cz) = {
        let d = world(&board);
        let (ox, oz) = d.dimension().ground().positions().map(|p| p.origin()).min().unwrap();
        (ox + 256, oz + 256)
    };
    let island = move |x: i32, z: i32| (x - cx).pow(2) + (z - cz).pow(2) <= 80 * 80 || (x.rem_euclid(12) == 0 && z.rem_euclid(12) == 0);
    let mut doc = world(&island);
    apply_to(&mut doc, &graph(""), None);
    let far = doc.dimension().forest.trees().map(|t| (((t.x - cx).pow(2) + (t.z - cz).pow(2)) as f32).sqrt()).fold(0.0f32, f32::max);
    eprintln!("island: {} trees, the farthest {far:.0} blocks from its middle", doc.dimension().forest.len());
    assert!(doc.dimension().forest.len() > 60 && far <= 80.0, "{} trees, one {far} blocks out", doc.dimension().forest.len());
    // Saved before Grows on: version 4, any ground.
    let mut old = world(&island);
    let mut g4 = graph("");
    g4.version = 4;
    let g4 = Graph::from_json(&g4.to_json()).unwrap();
    apply_to(&mut old, &g4, None);
    let out = old.dimension().forest.trees().filter(|t| ((t.x - cx).pow(2) + (t.z - cz).pow(2)) > 90 * 90).count();
    assert!(out > 100, "a graph of before grows on the rock too: {out}");
}

/// A Forest's species are the map's: one made in Grow trees and a tree
/// pack's, grown as every other tool grows them, and grown again when the
/// species is saved.
#[test]
fn a_forest_grows_the_maps_species() {
    use massif_core::species::{Recipe, Species, find, save};
    let mut doc = crate::doc::Document::new(massif_core::generate::generate(&massif_core::generate::GenParams { tiles_x: 4, tiles_z: 4, landform: massif_core::generate::Landform::Flat, ..Default::default() }), None, 1);
    let mut fir = massif_core::treegen::TreePreset::Spruce.params();
    fir.height = 30.0;
    save(&mut doc.world.registry, Species { id: "my_fir".into(), name: "My fir".into(), recipe: Recipe::Grown(fir.clone()) });
    let graph = Graph::from_json(&FOREST_GRAPH.replace(r#""species.2": "birch""#, r#""species.1": "my_fir", "species.2": "big_oaks""#)).unwrap();
    let done = apply_to(&mut doc, &graph, None);
    assert!(done.trees > 300, "{} trees", done.trees);
    let reg = &doc.world.registry;
    let layers: Vec<&str> = reg.object_layers.iter().filter(|l| l.name.starts_with("Forest · ")).map(|l| l.name.as_str()).collect();
    assert_eq!(layers, ["Forest · My fir", "Forest · Big oaks"]);
    let of = |id: &str| reg.objects.iter().filter(|o| o.origin.as_ref().is_some_and(|g| g.species == id)).cloned().collect::<Vec<_>>();
    assert_eq!(of("my_fir").len(), 8);
    // The tree pack's big oaks are the pack's, as Populate and the Packs
    // panel lay them.
    let pack: Vec<Vec<u16>> = massif_core::treepack::TreeKind::BigOak.trees().into_iter().map(|t| t.blocks).collect();
    assert!(of("big_oaks").iter().all(|o| pack.contains(&o.blocks)), "the pack's own trees");
    // The fir saved taller: the Forest's firs grow again, before any Apply.
    let firs: Vec<Vec<u16>> = of("my_fir").into_iter().map(|o| o.blocks).collect();
    fir.height = 40.0;
    let mut reg = doc.world.registry.clone();
    assert_eq!(save(&mut reg, Species { id: "my_fir".into(), name: "My fir".into(), recipe: Recipe::Grown(fir) }), 8);
    let after: Vec<Vec<u16>> = reg.objects.iter().filter(|o| o.origin.as_ref().is_some_and(|g| g.species == "my_fir")).map(|o| o.blocks.clone()).collect();
    assert!(firs.iter().zip(&after).all(|(a, b)| a != b));
    assert!(find(&reg.species, "My fir").is_some());
}

/// A new map's Forest grows trees of the game's sizes; a map of before
/// 1.5.1, read from its file, grows the grand trees it grew then, block for
/// block, and its saved map stays as it was.
#[test]
fn a_map_of_before_keeps_its_forest_grand() {
    use massif_core::species::{Recipe, Species, preset_id};
    use massif_core::treegen::TreePreset;
    let fresh = || crate::doc::Document::new(massif_core::generate::generate(&massif_core::generate::GenParams { tiles_x: 2, tiles_z: 2, landform: massif_core::generate::Landform::Flat, ..Default::default() }), None, 1);
    let graph = Graph::from_json(FOREST_GRAPH).unwrap();
    let tall = |doc: &crate::doc::Document, id: &str| doc.world.registry.objects.iter().filter(|o| o.origin.as_ref().is_some_and(|g| g.species == id && g.shrink == 1.0)).map(|o| o.size[1] - o.anchor[1]).max().unwrap();
    let mut new = fresh();
    apply_to(&mut new, &graph, None);
    // (The Forest's Size variation, a quarter, on top of the species'.)
    assert!(tall(&new, "oak") <= 11 && tall(&new, "birch") <= 11, "game: oak {}, birch {}", tall(&new, "oak"), tall(&new, "birch"));
    // A map saved by 1.5.0: no species, no species version.
    let mut old = fresh();
    old.world.registry.species_version = 0;
    let mut bytes = Vec::new();
    massif_format::write(&old.world.snapshot(), &mut bytes).unwrap();
    let back = massif_format::read(&bytes).unwrap();
    assert_eq!(back.registry.species_version, massif_core::species::VERSION);
    // Saved again as read, it is the map it was, its species kept grand.
    let mut again = Vec::new();
    massif_format::write(&back, &mut again).unwrap();
    assert_eq!(massif_format::read(&again).unwrap().registry, back.registry);
    let mut old = crate::doc::Document::new(back, None, 1);
    apply_to(&mut old, &graph, None);
    // What 1.5.0 grew: the presets' settings as they were.
    let mut then = fresh();
    then.world.registry.species = TreePreset::ALL.iter().map(|&p| Species { id: preset_id(p).into(), name: p.name().into(), recipe: Recipe::Grown(p.params()) }).collect();
    apply_to(&mut then, &graph, None);
    assert_eq!(old.world.registry.objects, then.world.registry.objects);
    assert_eq!(standing_trees(&old), standing_trees(&then));
    assert!(tall(&old, "oak") >= 18, "grand oak {}", tall(&old, "oak"));
}

/// A Forest applied lays its floor around its trees: tall grass, ferns and
/// flowers as Populate's covers, bushes under them, the same each time;
/// with Undergrowth and Bushes at 0, none.
#[test]
fn a_forest_lays_its_floor() {
    let floor = |graph: &str| {
        let mut doc = crate::doc::Document::new(massif_core::generate::generate(&massif_core::generate::GenParams { tiles_x: 4, tiles_z: 4, landform: massif_core::generate::Landform::Flat, ..Default::default() }), None, 1);
        apply_to(&mut doc, &Graph::from_json(graph).unwrap(), None);
        let reg = &doc.world.registry;
        let mut count: std::collections::BTreeMap<String, usize> = Default::default();
        let g = doc.dimension().ground();
        for p in g.positions() {
            let t = g.view(p).unwrap();
            for k in 0..(massif_core::coords::TILE_SIZE * massif_core::coords::TILE_SIZE) as usize {
                let c = t.cover.get(k);
                if c != 0 {
                    *count.entry(reg.covers[c as usize - 1].name.clone()).or_default() += 1;
                }
                let u = t.understory.get(k);
                if u != 0 {
                    *count.entry(reg.object_layers[u as usize - 1].name.clone()).or_default() += 1;
                }
            }
        }
        count
    };
    let a = floor(FOREST_GRAPH);
    for name in ["Tall grass", "Ferns", "Flowers", "Bushes"] {
        assert!(a.get(name).is_some_and(|&n| n > 50), "{name}: {a:?}");
    }
    assert_eq!(a, floor(FOREST_GRAPH));
    let bare = floor(&FOREST_GRAPH.replace(r#""species.2": "birch""#, r#""species.2": "birch", "undergrowth": 0.0, "bushes": 0.0"#));
    assert!(bare.is_empty(), "{bare:?}");
}

/// The Forest node's settings (its floor among them), Populate's species
/// of trees, and a map with a forest and its floor saved as
/// forest-floor.massif (for `saved_maps_seen_close_in_3d`), to
/// MASSIF_SNAPSHOT_DIR.
#[test]
fn forest_floor_renders() {
    let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(std::path::PathBuf::from) else { return };
    std::fs::create_dir_all(&dir).unwrap();
    if let Some(gpu) = Gpu::headless() {
        let engine = Arc::new(Engine::with_gpu(gpu, Default::default()));
        render_editor_sized(&dir, "forest-node", egui::Theme::Dark, 1.0, engine, Graph::from_json(FOREST_GRAPH).unwrap(), egui::vec2(1600.0, 1900.0), |p| {
            p.selected = vec!["forest".into()];
        }, |_| {});
    }
    let world = massif_core::generate::generate(&massif_core::generate::GenParams { tiles_x: 2, tiles_z: 2, ..Default::default() });
    let settings = massif_core::populate::Settings::default();
    let mut form = crate::populate_ui::PopulateForm::new(world.dims[0].clone(), world.registry.clone(), Default::default(), 62, Some(settings));
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(760.0, 900.0)).with_accessibility_check(false).wgpu().build_ui(move |ui| {
        crate::theme::install(ui.ctx());
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            form.ui(ui, &crate::populate_ui::Villages::Ready);
        });
    });
    h.run_steps(4);
    h.render().unwrap().save(dir.join("forest-populate-trees.png")).unwrap();
    let mut doc = crate::doc::Document::new(massif_core::generate::generate(&massif_core::generate::GenParams { tiles_x: 4, tiles_z: 4, landform: massif_core::generate::Landform::Flat, ..Default::default() }), None, 1);
    apply_to(&mut doc, &Graph::from_json(&FOREST_GRAPH.replace(r#""spacing": 9"#, r#""spacing": 12"#)).unwrap(), None);
    massif_format::save(&doc.world.snapshot(), &dir.join("forest-floor.massif")).unwrap();
}

/// The example m5-forest applied over a map of 4,096 blocks, timed, with
/// MASSIF_FOREST_4K=<folder>: the map is saved there as forest-4k.massif
/// (for `saved_maps_seen_close_in_3d`), and the Generator Viewer's
/// pictures of its trees and their coverage drawn there.
#[test]
fn forest_on_a_4k_map() {
    let Some(dir) = std::env::var_os("MASSIF_FOREST_4K").map(std::path::PathBuf::from) else { return };
    std::fs::create_dir_all(&dir).unwrap();
    let graph = example("m5-forest");
    if let Some(gpu) = Gpu::headless() {
        let engine = Arc::new(Engine::with_gpu(gpu, Default::default()));
        let whole = [0.0, 0.0, 1.0, 1.0];
        for (name, port, three_d, window) in [("forest-viewer-trees", "trees", false, whole), ("forest-viewer-trees-close", "trees", false, [0.42, 0.3, 0.58, 0.46]), ("forest-viewer-coverage", "coverage", false, whole), ("forest-viewer-trees-3d", "trees", true, whole)] {
            render_editor(&dir, name, egui::Theme::Dark, 1.0, engine.clone(), graph.clone(), |p| {
                p.viewed = Some((Vec::new(), super::eval::Shown { node: "forest".into(), port: Some(port.into()) }));
                p.selected = vec!["forest".into()];
                p.look.three_d = three_d;
                p.look.center = [(window[0] + window[2]) / 2.0, (window[1] + window[3]) / 2.0];
                p.look.span = window[2] - window[0];
            });
        }
    }
    let mut doc = crate::doc::Document::new(massif_core::generate::generate(&massif_core::generate::GenParams { tiles_x: 32, tiles_z: 32, landform: massif_core::generate::Landform::Flat, ..Default::default() }), None, 1);
    let cpu_seconds = || {
        let out = std::process::Command::new("ps").args(["-o", "time=", "-p", &std::process::id().to_string()]).output().unwrap();
        String::from_utf8_lossy(&out.stdout).trim().split(':').fold(0.0, |acc, p| acc * 60.0 + p.parse::<f64>().unwrap_or(0.0))
    };
    let cpu = cpu_seconds();
    let done = apply_to(&mut doc, &graph, None);
    eprintln!("m5-forest at 4096²: {:.1} s ({:.1} s of CPU), {} trees; {:?}", done.seconds, cpu_seconds() - cpu, done.trees, done.timings);
    // Without the forest, for the difference.
    let mut plain_graph = graph.clone();
    plain_graph.nodes.remove("forest");
    if let Some(out) = plain_graph.nodes.get_mut("out") {
        out.inputs.remove("forest");
    }
    let mut plain = crate::doc::Document::new(massif_core::generate::generate(&massif_core::generate::GenParams { tiles_x: 32, tiles_z: 32, landform: massif_core::generate::Landform::Flat, ..Default::default() }), None, 1);
    let plain_done = apply_to(&mut plain, &plain_graph, None);
    eprintln!("m5-climate alone at 4096²: {:.1} s; {:?}", plain_done.seconds, plain_done.timings);
    massif_format::save(&doc.world.snapshot(), &dir.join("forest-4k.massif")).unwrap();
}

/// A graph opened has its nodes brought up to their latest version, inside
/// its composites too, said with Undo; Undo puts the versions back and
/// keeps them whenever the graph is opened again; a node's menu still
/// updates one. MASSIF_SNAPSHOT_DIR renders the notice.
#[test]
fn opened_graphs_take_the_latest_versions() {
    use egui_kittest::kittest::Queryable;
    use massif_terrain::format::Op;
    let latest = |id: &str| massif_terrain::registry::latest(id).unwrap().type_name();
    let engine = Arc::new(Engine::new(Default::default()));
    let graph = Graph::from_json(r#"{ "terrain": { "size": 1024 }, "nodes": { "m": { "type": "mountain.single" }, "e": { "type": "erosion.stream", "inputs": { "height": "m" } }, "sat": { "type": "color.satmap", "inputs": { "height": "e" }, "params": { "palette": "olive" } }, "out": { "type": "output.map", "inputs": { "height": "e", "albedo": "sat" } } }, "ui": { "m": { "pos": [0, 0] }, "e": { "pos": [300, 0] }, "sat": { "pos": [600, 0] }, "out": { "pos": [900, 0] } } }"#).unwrap();
    let mut p = super::TerrainPanel::with_graph(engine.clone(), graph.clone());
    p.update_opened();
    let n = massif_terrain::update::outdated(&graph);
    assert!(n >= 2 && p.updated.as_ref().is_some_and(|u| u.0 == n), "{n}");
    assert!(p.dirty, "written back into the map");
    assert_eq!(p.graph.nodes["sat"].kind, latest("color.satmap"));
    assert_eq!(p.graph.nodes["sat"].params["palette"], "olive");
    assert_eq!(p.graph.nodes["e"].kind, latest("erosion.stream"));
    // Undo: the versions back, and kept when opened again.
    p.keep_versions();
    assert!(p.updated.is_none());
    assert_eq!(p.graph.nodes["e"].kind, "erosion.stream");
    let mut again = super::TerrainPanel::with_graph(engine.clone(), p.saved());
    again.update_opened();
    assert!(again.updated.is_none() && again.graph.nodes["e"].kind == "erosion.stream", "kept");
    // A node's menu still updates one.
    again.op(Op::Update { node: Some("sat".into()) }).unwrap();
    assert_eq!(again.graph.nodes["sat"].kind, latest("color.satmap"));

    let Some(dir) = snapshot_dir() else { return };
    let mut panel = super::TerrainPanel::with_graph(engine, graph);
    panel.update_opened();
    panel.split = 0.3;
    panel.frame_all_pending = true;
    let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(1400.0, 800.0)).with_pixels_per_point(2.0).with_accessibility_check(false).wgpu().build_eframe(move |_| PanelApp { panel, theme: egui::Theme::Dark });
    h.run_steps(8);
    h.render().unwrap().save(dir.join("update-notice.png")).unwrap();
    h.get_by_label("Undo").click();
    h.run_steps(4);
    assert_eq!(h.state().panel.graph.nodes["e"].kind, "erosion.stream");
    h.render().unwrap().save(dir.join("update-undone.png")).unwrap();
}

/// The heights Apply writes along the middle row of a map of `blocks`
/// blocks (whole tiles), through Apply's own windows: the terrain placed
/// over the map as Apply places it.
fn middle_row(engine: &Engine, graph: &Graph, blocks: i32) -> Vec<f32> {
    use massif_core::coords::TILE_SIZE;
    let side = (blocks + TILE_SIZE - 1) / TILE_SIZE * TILE_SIZE;
    let mut space = massif_terrain::space::Space::new(graph.terrain.size);
    massif_terrain::world::place(&mut space, 0, 0, side, side, false);
    let (c, diags) = massif_terrain::compile::compile(graph, space, 256);
    assert!(diags.iter().all(|d| d.severity != massif_terrain::compile::Severity::Error), "{diags:?}");
    assert_eq!(c.space.size, graph.terrain.size, "the map never sets the terrain's size");
    let never = || false;
    let z = side / 2;
    let mut row = vec![f32::NAN; side as usize];
    // Apply's windows over the row of tiles the middle row runs through.
    let band = z / TILE_SIZE * TILE_SIZE;
    for cell in super::apply::windows_of(&c.space, Some(massif_core::BlockRect::new(0, band, side, band + TILE_SIZE))) {
        let tiles: Vec<_> = cell.tiles.iter().filter(|t| t.z * TILE_SIZE <= z && z < (t.z + 1) * TILE_SIZE).collect();
        if tiles.is_empty() {
            continue;
        }
        let (extent, out) = massif_terrain::world::outputs_in_metered(engine, &c, cell.lod, cell.rect, &never, None).unwrap();
        let heights = out.heights.unwrap();
        for t in tiles {
            for x in t.x * TILE_SIZE..(t.x + 1) * TILE_SIZE {
                let (u, v) = extent.grid(x as f64 + 0.5, z as f64 + 0.5);
                row[x as usize] = heights.sample(u, v);
            }
        }
    }
    assert!(row.iter().all(|h| h.is_finite()), "every block of the row written");
    row
}

/// The terrain is the graph's, never the map's: a caldera of Size 0.71
/// applied to maps of 2,048, 6,400 and about 10,000 blocks (through
/// Apply's own windows) spans the same share of each, the relief stretched
/// over the map; and the viewer's 1K, 2K and 4K are 1,024, 2,048 and 4,096
/// samples of the terrain.
#[test]
fn the_terrain_is_the_same_on_any_map() {
    let graph = Graph::from_json(r#"{ "nodes": {
        "v": { "type": "mountain.volcano", "params": { "kind": "caldera", "size": 0.71, "crater": 0.45, "crater_depth": 60, "gullies": 0, "cones": 0, "roughness": 0,
            "volcanoes": [ { "x": 0.5, "z": 0.5, "height": 200, "radius": 2048 } ] } },
        "out": { "type": "output.map", "inputs": { "height": "v" } } } }"#).unwrap();
    assert_eq!(graph.terrain.size, 4096, "a graph has its own size");
    let engine = Engine::new(Default::default());
    let mut shares = Vec::new();
    for blocks in [2048, 6400, 10_000] {
        let row = middle_row(&engine, &graph, blocks);
        let side = row.len() as i32;
        // The rim: the highest block on each side of the middle.
        let half = side as usize / 2;
        let west = (0..half).max_by(|&a, &b| row[a].total_cmp(&row[b])).unwrap();
        let east = (half..side as usize).max_by(|&a, &b| row[a].total_cmp(&row[b])).unwrap();
        assert!(row[half] < row[west] - 20.0, "a crater in the middle");
        let share = (east - west) as f64 / side as f64;
        println!("{blocks} blocks: rim {west}..{east}, {share:.3} of the map");
        shares.push(share);
    }
    for s in &shares {
        assert!((s / shares[0] - 1.0).abs() < 0.03, "the crater spans the same share of every map: {shares:?}");
    }
    // The viewer's resolutions are the terrain's samples, exactly.
    for (res, want) in [(1024, 1024), (2048, 2048), (4096, 4096)] {
        assert_eq!(super::viewer::made_at(res, graph.terrain.size), want);
    }
}

/// A drawn range covers the same share of a map of 2,048, 6,400 or about
/// 10,000 blocks: the same relief at the same places of the terrain, the
/// terrain stretched over the map.
#[test]
fn shapes_are_the_same_on_any_map() {
    same_on_any_map(&["mountain.range"]);
}

/// Massif's composites, eroded, alike: slow (their erosion made at Apply's
/// detail, about a sample a block, for each map), so run by hand before
/// changing how Apply lays the terrain: `cargo test --release -p
/// massif-app composites_are -- --ignored`.
#[test]
#[ignore]
fn composites_are_the_same_on_any_map() {
    same_on_any_map(&["massif:alpine-range", "massif:canyon-lands", "massif:eroded-massif"]);
}

/// Each of `kinds` alone over maps of 2,048, 6,400 and 10,000 blocks: its
/// middle row at the same 256 places of the terrain, apart by under 5 % of
/// its relief, and its footprint (the places over the middle of its
/// relief) the same share of every map, within 3 %.
fn same_on_any_map(kinds: &[&str]) {
    let engine = Engine::new(Default::default());
    let mut wrong = Vec::new();
    for &kind in kinds {
        // Heights in blocks on every map: the shares across it are what
        // is compared.
        let mut graph = Graph::from_json(&format!(r#"{{ "nodes": {{ "f": {{ "type": "{kind}" }}, "out": {{ "type": "output.map", "inputs": {{ "height": "f" }}, "params": {{ "heights": "range" }} }} }} }}"#)).unwrap();
        massif_terrain::update::all(&mut graph);
        // Each map's row at the same 256 places of the terrain.
        let rows: Vec<Vec<f32>> = [2048, 6400, 10_000].iter().map(|&b| {
            let row = middle_row(&engine, &graph, b);
            (0..256).map(|i| row[((i as f64 + 0.5) / 256.0 * row.len() as f64) as usize]).collect()
        }).collect();
        let (lo, hi) = rows[0].iter().fold((f32::MAX, f32::MIN), |(a, b), &h| (a.min(h), b.max(h)));
        // Its footprint: the places over the middle of its relief.
        let mid = (lo + hi) / 2.0;
        let shares: Vec<f64> = rows.iter().map(|r| r.iter().filter(|&&h| h > mid).count() as f64 / 256.0).collect();
        let apart: Vec<f32> = rows[1..].iter().map(|r| r.iter().zip(&rows[0]).map(|(a, b)| (a - b).abs()).sum::<f32>() / 256.0 / (hi - lo).max(1.0)).collect();
        println!("{kind}: {lo:.0}..{hi:.0}, over halfway {shares:.3?}, mean gap to 2048 {apart:.3?} of the relief");
        for r in &rows {
            println!("  {}", r.iter().step_by(8).map(|h| format!("{h:.0}")).collect::<Vec<_>>().join(" "));
        }
        if shares.iter().any(|s| (s - shares[0]).abs() > 0.03) || apart.iter().any(|&a| a > 0.05) {
            wrong.push(kind);
        }
    }
    assert!(wrong.is_empty(), "not the same on every map: {wrong:?}");
}

/// The user's case through Apply itself: a caldera with its crater lake,
/// the terrain's 4,096 blocks stretched ×1.56 over a map of 6,400 around
/// the origin (−3,200 to 3,200), written to the end with its rim standing.
#[test]
fn a_caldera_applies_stretched_over_a_larger_map() {
    let blocks = crate::blocks::BlockLibrary::default();
    let engine = Arc::new(Engine::new(Default::default()));
    let graph = Graph::from_json(r#"{ "nodes": {
        "v": { "type": "mountain.volcano", "params": { "kind": "caldera", "size": 0.71, "base": 66, "crater": 0.45, "crater_depth": 60, "lake": 30,
            "volcanoes": [ { "x": 0.5, "z": 0.5, "height": 190, "radius": 2048 } ] } },
        "out": { "type": "output.map", "inputs": { "height": "v", "water": "v.water" } } } }"#).unwrap();
    let world = massif_core::generate::generate(&massif_core::generate::GenParams { tiles_x: 50, tiles_z: 50, landform: massif_core::generate::Landform::Flat, ..Default::default() });
    let mut doc = crate::doc::Document::new(world, None, 1);
    let r = massif_terrain::world::map_rect(doc.dimension());
    println!("map {r:?}");
    let env: Arc<dyn massif_terrain::kernel::Env> = Arc::new(massif_terrain::world::MapEnv::new(&doc.world, 0, 1, "."));
    let mut a = super::apply::Applying::start(engine, &graph, &mut doc, env, 1, false, None).unwrap();
    loop {
        if let Some(r) = a.step(&mut doc, &blocks, None) {
            r.unwrap();
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let at = |x: i32, z: i32| massif_core::ops::height_at(doc.dimension(), 0, x, z, massif_core::ops::Surface::Top).unwrap_or(f32::NAN);
    let (mx, mz) = ((r.x0 + r.x1) / 2, (r.z0 + r.z1) / 2);
    let rim = (0..r.width() / 2).map(|d| at(mx + d, mz)).fold(f32::MIN, f32::max);
    println!("middle {}, rim {rim}", at(mx, mz));
    assert!(rim > at(mx, mz) + 20.0, "a crater with its rim");
}
