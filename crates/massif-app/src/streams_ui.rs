//! Tool Settings of the Streams tool: the streams' profiles, kept with the
//! map as brushes sorted into palettes, and the settings of the one picked
//! (see `massif_core::streams`).

use egui::{Color32, Rect, RichText, Sense, Stroke, StrokeKind, Ui, vec2};
use massif_core::TilePos;
use massif_core::streams::StreamDef;
use std::collections::HashSet;
use std::sync::{Arc, RwLock};

use crate::doc::Document;
use crate::panels::hint;
use crate::theme::{self, Icon, Palette};
use crate::tools::ToolState;

/// The tiles of the map open where a stream is painted, so that the views
/// make the streams only on the tiles near them (finding them means reading
/// each tile): for its generation and dimension.
type Painted = (u64, usize, Arc<HashSet<TilePos>>);
static PAINTED: RwLock<Option<Painted>> = RwLock::new(None);

/// Keep the tiles where a stream is painted up to date: all of them read
/// for a map opened (when it has streams), then those changed.
pub fn track(doc: &Document, dirty: &[TilePos]) {
    let key = (doc.generation, doc.dim);
    let ground = doc.dimension().ground();
    let live = massif_core::streams::live(&doc.world.registry.streams);
    // A new map is read on rayon's threads with no lock held: views reading
    // `PAINTED` from those threads (`excerpt`) would wait on the write lock
    // while it waits on them.
    let known = PAINTED.read().ok().is_some_and(|p| p.as_ref().is_some_and(|(g, d, _)| (*g, *d) == key));
    if !known {
        use rayon::prelude::*;
        let set: HashSet<TilePos> = if live {
            let positions: Vec<TilePos> = ground.positions().collect();
            positions.into_par_iter().filter(|&p| ground.view(p).is_some_and(|t| massif_core::streams::painted(&t))).collect()
        } else {
            HashSet::new()
        };
        if let Ok(mut painted) = PAINTED.write() {
            *painted = Some((key.0, key.1, Arc::new(set)));
        }
        return;
    }
    let Ok(mut painted) = PAINTED.write() else { return };
    match painted.as_mut() {
        Some((g, d, set)) if (*g, *d) == key => {
            if dirty.is_empty() || (!live && set.is_empty()) {
                return;
            }
            let set = Arc::make_mut(set);
            for &pos in dirty {
                if ground.view(pos).is_some_and(|t| massif_core::streams::painted(&t)) {
                    set.insert(pos);
                } else {
                    set.remove(&pos);
                }
            }
        }
        // Another map took its place meanwhile: the next frame reads it.
        _ => {}
    }
}

/// [`massif_core::streams::baked_excerpt`] for a view: the tiles around
/// `pos` with their streams made, if one is painted near enough.
pub fn excerpt(dim: &massif_core::world::Dimension, pos: TilePos, defs: &[StreamDef]) -> Option<massif_core::world::Dimension> {
    if !massif_core::streams::live(defs) {
        return None;
    }
    let near = PAINTED.read().ok().and_then(|p| p.as_ref().map(|p| p.2.clone()));
    // Not tracked (an offscreen render): every tile around read.
    if near.is_some_and(|set| !(-1..=1).any(|dz| (-1..=1).any(|dx| set.contains(&pos.offset(dx, dz))))) {
        return None;
    }
    massif_core::streams::baked_excerpt(dim, pos, defs)
}

/// The streams' list, by palette, a button for a new one, and the settings
/// of the one picked.
pub fn stream_settings(ui: &mut Ui, tools: &mut ToolState, doc: &mut Document) {
    let before = doc.world.registry.streams.clone();
    if doc.world.registry.streams.iter().all(|s| s.removed) {
        // A map without streams gets one to paint with at once.
        doc.world.registry.streams.push(StreamDef::new("Stream"));
        tools.stream = doc.world.registry.streams.len() as u16;
    }
    let live = |s: &StreamDef| !s.removed;
    if !doc.world.registry.streams.get(tools.stream.wrapping_sub(1) as usize).is_some_and(live) {
        tools.stream = doc.world.registry.streams.iter().position(live).map_or(0, |k| k as u16 + 1);
    }
    list(ui, tools, doc);
    ui.horizontal(|ui| {
        if crate::widgets::button(ui, theme::with_icon(Icon::Plus, tr!("New stream"))).clicked() {
            let streams = &mut doc.world.registry.streams;
            let name = crate::layers::unique_name(&tr!("Stream {value}", value = streams.iter().filter(|s| !s.removed).count() + 1), streams.iter().filter(|s| !s.removed).map(|s| s.name.as_str()));
            let mut def = streams.get(tools.stream.wrapping_sub(1) as usize).cloned().unwrap_or_default();
            def.name = name;
            streams.push(def);
            tools.stream = streams.len() as u16;
        }
        let alive = doc.world.registry.streams.iter().filter(|s| !s.removed).count();
        if alive > 1 && crate::widgets::button(ui, theme::with_icon(Icon::Trash2, tr!("Delete"))).on_hover_text(tr!("The stream's profile goes, and what it made with it: where it was painted, the land is exported as it is")).clicked() {
            if let Some(def) = doc.world.registry.streams.get_mut(tools.stream.wrapping_sub(1) as usize) {
                def.removed = true;
            }
            tools.stream = 0;
        }
    });
    if let Some(def) = doc.world.registry.streams.get(tools.stream.wrapping_sub(1) as usize).cloned() {
        let mut def = def;
        editor(ui, &mut def, doc);
        if let Some(slot) = doc.world.registry.streams.get_mut(tools.stream as usize - 1) {
            *slot = def;
        }
    }
    hint(ui, tr!("Paint where the stream flows: a layer, like WorldPainter's. The map's land is left as it is; its bed, its water and its banks are made when the world is exported, and the views show them. The right button rubs it out, and nothing of it is left."));
    if doc.world.registry.streams != before {
        doc.mark_changed();
        redraw_painted(ui, doc);
    }
}

/// Have the views draw again the tiles where a stream is painted and those
/// beside them, its profile changed. The tiles painted are found once for
/// each revision of the map (a slider dragged changes the profile every
/// frame).
fn redraw_painted(ui: &Ui, doc: &mut Document) {
    let id = egui::Id::unique("stream tiles");
    let key = (doc.revision, doc.generation, doc.dim);
    type Cached = ((u64, u64, usize), Arc<Vec<TilePos>>);
    let cached: Option<Cached> = ui.data(|d| d.get_temp(id));
    let tiles = match cached {
        Some((k, tiles)) if k == key => tiles,
        _ => {
            let ground = doc.dimension().ground();
            let mut near = std::collections::BTreeSet::new();
            for pos in ground.positions() {
                if ground.view(pos).is_some_and(|t| massif_core::streams::painted(&t)) {
                    near.extend((-1..=1).flat_map(|dz| (-1..=1).map(move |dx| pos.offset(dx, dz))));
                }
            }
            let tiles = Arc::new(near.into_iter().collect::<Vec<_>>());
            ui.data_mut(|d| d.insert_temp(id, (key, tiles.clone())));
            tiles
        }
    };
    doc.dimension_mut().ground_mut().mark_dirty(tiles.iter().copied());
}

/// The streams, each palette under its title, the one picked marked.
fn list(ui: &mut Ui, tools: &mut ToolState, doc: &Document) {
    let pal = Palette::of(ui);
    let streams = &doc.world.registry.streams;
    let mut palettes: Vec<&str> = Vec::new();
    for s in streams.iter().filter(|s| !s.removed) {
        if !palettes.contains(&s.palette.as_str()) {
            palettes.push(&s.palette);
        }
    }
    palettes.sort_by_key(|p| (!p.is_empty(), p.to_lowercase()));
    let mut picked = None;
    ui.spacing_mut().item_spacing.y = 2.0;
    for palette in palettes {
        if !palette.is_empty() {
            ui.label(RichText::new(palette.to_uppercase()).size(10.5).strong().color(pal.weak));
        }
        for (k, s) in streams.iter().enumerate().filter(|(_, s)| !s.removed && s.palette == palette) {
            let n = k as u16 + 1;
            let selected = tools.stream == n;
            let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 24.0), Sense::click());
            let fill = if selected {
                pal.accent_soft
            } else if response.hovered() {
                pal.header
            } else {
                Color32::TRANSPARENT
            };
            let painter = ui.painter();
            painter.rect(rect, theme::TILE_RADIUS, fill, if selected { Stroke::new(1.0, pal.accent) } else { Stroke::NONE }, StrokeKind::Inside);
            let dot = Rect::from_center_size(rect.left_center() + vec2(13.0, 0.0), vec2(11.0, 11.0));
            painter.rect(dot, theme::MIN_RADIUS, theme::rgb(s.color), Stroke::new(1.0, Color32::from_black_alpha(60)), StrokeKind::Inside);
            painter.text(rect.left_center() + vec2(26.0, 0.0), egui::Align2::LEFT_CENTER, &s.name, egui::FontId::proportional(12.5), pal.text);
            painter.text(rect.right_center() - vec2(8.0, 0.0), egui::Align2::RIGHT_CENTER, summary(s), egui::FontId::proportional(11.0), pal.weak);
            response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, &s.name));
            if response.clicked() {
                picked = Some(n);
            }
        }
    }
    ui.spacing_mut().item_spacing.y = 4.0;
    if let Some(n) = picked {
        tools.stream = n;
    }
}

/// Its depth and water in a few characters: "≤ 3 · −1".
fn summary(s: &StreamDef) -> String {
    let drop = if s.water_drop > 0.0 { format!(" · −{}", blocks(s.water_drop)) } else { String::new() };
    format!("≤ {}{drop}", blocks(s.max_depth))
}

/// Blocks with eighths as a fraction: 1, 1⅜.
fn blocks(v: f32) -> String {
    let eighths = (v * 8.0).round() as i32;
    let (whole, part) = (eighths / 8, eighths % 8);
    const PARTS: [&str; 8] = ["", "⅛", "¼", "⅜", "½", "⅝", "¾", "⅞"];
    match (whole, part) {
        (0, 0) => "0".into(),
        (0, p) => PARTS[p as usize].into(),
        (w, p) => format!("{w}{}", PARTS[p as usize]),
    }
}

/// The settings of a stream's profile.
fn editor(ui: &mut Ui, def: &mut StreamDef, doc: &Document) {
    let reg = &doc.world.registry;
    ui.add_space(4.0);
    crate::widgets::well(ui, |ui| {
        crate::widgets::row(ui, tr!("Name"), |ui| {
            ui.add(egui::TextEdit::singleline(&mut def.name).desired_width((ui.available_width() - 90.0).max(80.0)));
        });
        crate::widgets::row(ui, tr!("Palette"), |ui| {
            ui.add(egui::TextEdit::singleline(&mut def.palette).hint_text(tr!("None")).desired_width((ui.available_width() - 90.0).max(80.0)));
        });
        crate::widgets::row(ui, tr!("Colour"), |ui| {
            ui.color_edit_button_srgb(&mut def.color);
        });
    });
    ui.add_space(4.0);
    section(ui, tr!("Bed"));
    crate::widgets::well(ui, |ui| {
        crate::widgets::row(ui, tr!("Cut"), |ui| {
            ui.add(crate::widgets::Field::new(&mut def.cut, 0.0..=4.0).suffix(tr!(" blocks")).max_decimals(3)).on_hover_text(tr!("How far its bed lies under the land a block in from its banks; twice as far two blocks in, and so on"));
        });
        crate::widgets::row(ui, tr!("Max depth"), |ui| {
            ui.add(crate::widgets::Field::new(&mut def.max_depth, 0.0..=16.0).suffix(tr!(" blocks")).max_decimals(3)).on_hover_text(tr!("The deepest its bed goes: a wide stream reaches it in its middle, a narrow one stays shallower"));
        });
        crate::widgets::row(ui, tr!("Terrain"), |ui| {
            let shown = def.bed.map_or_else(|| tr!("As painted").to_owned(), |t| reg.terrain(massif_core::TerrainId(t)).name.clone());
            crate::widgets::combo("stream bed").selected_text(shown).width((ui.available_width() - 90.0).max(80.0)).truncate().height(320.0).show_ui(ui, |ui| {
                if ui.selectable_label(def.bed.is_none(), tr!("As painted")).clicked() {
                    def.bed = None;
                }
                for (k, t) in reg.terrains.iter().enumerate() {
                    if ui.selectable_label(def.bed == Some(k as u16), &t.name).clicked() {
                        def.bed = Some(k as u16);
                    }
                }
            });
        });
    });
    ui.add_space(4.0);
    section(ui, tr!("Non-full blocks"));
    crate::widgets::well(ui, |ui| {
        crate::widgets::row(ui, tr!("On the streambed"), |ui| {
            crate::widgets::switch(ui, &mut def.bed_partial).on_hover_text(tr!("Layers for the mods that have them, else slabs and stairs, waterlogged under the water"));
        });
        crate::widgets::row(ui, tr!("On the banks"), |ui| {
            crate::widgets::switch(ui, &mut def.bank_partial).on_hover_text(tr!("Layers, slabs or stairs where a bank is a block deep or more, so that no side of a full block shows"));
        });
        if def.bank_partial {
            crate::widgets::row(ui, tr!("Bank width"), |ui| {
                ui.add(crate::widgets::Field::new(&mut def.bank_width, 1..=8).suffix(tr!(" blocks"))).on_hover_text(tr!("How far from the water the banks are smoothed"));
            });
        }
    });
    ui.add_space(4.0);
    section(ui, tr!("Water"));
    crate::widgets::well(ui, |ui| {
        crate::widgets::row(ui, tr!("Smooth water"), |ui| {
            if crate::widgets::switch(ui, &mut def.smooth_water).on_hover_text(tr!("Its height to an eighth of a block, written by an extension for a mod such as Water Levels")).changed() && !def.smooth_water {
                def.water_drop = def.water_drop.round();
            }
        });
        crate::widgets::row(ui, tr!("Height"), |ui| {
            let mut height = -def.water_drop;
            let field = crate::widgets::Field::new(&mut height, -8.0..=0.0).suffix(tr!(" blocks")).max_decimals(if def.smooth_water { 3 } else { 0 });
            if ui.add(field).on_hover_text(tr!("0: at the height of its lowest bank; lower for a stream run dry")).changed() {
                let step = if def.smooth_water { 8.0 } else { 1.0 };
                def.water_drop = ((-height).max(0.0) * step).round() / step;
            }
        });
    });
    let pal = Palette::of(ui);
    if def.drowns_partial_beds() && !water_levels() {
        ui.label(RichText::new(tr!("⚠ Smooth water without the Water Levels extension: where the water is a block deep or less, it takes the place of the streambed's non-full blocks.")).size(11.5).color(pal.danger));
    }
}

/// A section's title over its well.
fn section(ui: &mut Ui, title: &str) {
    ui.label(RichText::new(title.to_uppercase()).size(10.5).strong().color(Palette::of(ui).weak));
}

/// Whether the Water Levels extension is installed and runs on export: its
/// water of part of a block fills the streambed's non-full blocks.
fn water_levels() -> bool {
    crate::workshop::extensions().iter().any(|x| x.export_hooks && x.name.to_lowercase().contains("water levels"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::BlockLibrary;
    use crate::tools::Tool;
    use massif_core::coords::local_index;
    use massif_core::generate::{GenParams, generate};

    struct State {
        tools: ToolState,
        doc: Document,
        blocks: BlockLibrary,
    }

    /// Height, water and terrain of the ground at `(x, z)`, as the export
    /// makes them (the streams made on a copy).
    fn at(doc: &Document, x: i32, z: i32) -> (f32, i16, u16) {
        let mut dim = doc.dimension().clone();
        massif_core::streams::bake(&mut dim, &doc.world.registry.streams);
        let t = dim.ground().view(massif_core::TilePos::containing(x, z)).unwrap();
        let i = local_index(x, z);
        (t.top.get(i), t.fluid.get(i), t.terrain.get(i))
    }

    /// The map's own height at `(x, z)`.
    fn land(doc: &Document, x: i32, z: i32) -> f32 {
        doc.dimension().ground().view(massif_core::TilePos::containing(x, z)).unwrap().top.get(local_index(x, z))
    }

    fn flat_doc() -> Document {
        let mut world = generate(&GenParams { tiles_x: 2, tiles_z: 2, ..GenParams::default() });
        let positions: Vec<massif_core::TilePos> = world.dims[0].ground().positions().collect();
        for pos in positions {
            let t = world.dims[0].ground_mut().tile_mut(pos).unwrap();
            for i in 0..massif_core::TILE_AREA {
                t.top.set(i, 70.0);
                t.fluid.set(i, massif_core::NO_FLUID);
                t.objects.set(i, 0);
            }
        }
        Document::new(world, None, 1)
    }

    /// The tool as a user drives it: a stroke paints a stream (a profile
    /// made the first time Tool Settings shows), its bed cut and its water
    /// at the land's height; the right button rubs it out, the land as it
    /// was; undo brings it back.
    #[test]
    fn a_stroke_paints_a_stream_and_the_right_button_rubs_it_out() {
        let mut doc = flat_doc();
        let mut tools = ToolState::default();
        tools.select(Tool::Stream);
        tools.brush.radius = 3.0;
        // Tool Settings makes the map its first stream.
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(Default::default(), |ui| stream_settings(ui, &mut tools, &mut doc));
        out.textures_delta.clear();
        assert_eq!((doc.world.registry.streams.len(), tools.stream), (1, 1));
        let before = at(&doc, 0, 0);
        let stroke = |doc: &mut Document, tools: &ToolState, inverse: bool| {
            let (stroke, _) = crate::tools::begin_stroke(doc, tools, (-20.0, 0.5), inverse, false);
            let mut stroke = stroke.unwrap();
            for k in 0..=40 {
                crate::tools::continue_stroke(doc, tools, &mut stroke, (-20.0 + k as f32, 0.5), 0.02);
            }
            let _ = crate::tools::end_stroke(doc, stroke);
        };
        stroke(&mut doc, &tools, false);
        assert_eq!(land(&doc, 0, 0), 70.0, "the map's land left as it is");
        let (top, fluid, _) = at(&doc, 0, 0);
        assert!(top <= 68.0, "cut into the land on export: {top}");
        assert_eq!(fluid, 70, "its water at the land's height");
        assert_eq!(at(&doc, 0, 12), before, "the land beyond it as it was");
        stroke(&mut doc, &tools, true);
        assert_eq!(at(&doc, 0, 0), before, "rubbed out: the land as it was");
        doc.undo();
        assert!(at(&doc, 0, 0).0 <= 68.0, "undone: the stream back");
    }

    /// The River tool's Draw only paints a stream along the course, the land
    /// beside it as it was, and its range cuts a long course short.
    #[test]
    fn a_river_drawn_only_paints_a_stream_along_its_course() {
        let mut doc = flat_doc();
        let mut tools = ToolState::default();
        tools.select(Tool::Stream);
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(Default::default(), |ui| stream_settings(ui, &mut tools, &mut doc));
        out.textures_delta.clear();
        tools.select(Tool::River);
        tools.river.width = 6.0;
        tools.river.draw_only = true;
        let before = at(&doc, 0, 12);
        let draw = |doc: &mut Document, tools: &mut ToolState| {
            assert!(crate::tools::start_river(doc, tools, -30.5, 0.5).is_none());
            tools.river_draft.as_mut().unwrap().layout.end = Some((30.5, 0.5));
            crate::tools::dig_draft(doc, tools)
        };
        tools.river.range = 20.0;
        draw(&mut doc, &mut tools);
        assert!(at(&doc, -20, 0).0 <= 68.0 && at(&doc, 10, 0).0 == 70.0, "no further than its range: {:?} {:?}", at(&doc, -20, 0), at(&doc, 10, 0));
        doc.undo();
        tools.river.range = 1000.0;
        draw(&mut doc, &mut tools);
        let (top, fluid, _) = at(&doc, 0, 0);
        assert!(top <= 68.0 && fluid == 70, "a stream along its course: {top} {fluid}");
        assert_eq!(at(&doc, 0, 12), before, "the land beside it as it was");
        tools.river.draw = crate::tools::RiverDraw::Terrain("Gravel".into());
        doc.undo();
        draw(&mut doc, &mut tools);
        let gravel = doc.world.registry.terrain_by_name("Gravel").unwrap().0;
        assert_eq!(at(&doc, 0, 0), (70.0, massif_core::NO_FLUID, gravel), "a terrain painted, the land not dug");
        assert_eq!(land(&doc, 0, 0), 70.0);
    }

    /// The Streams settings, dark and light, at 1× and 2× (MASSIF_SNAPSHOT_DIR).
    #[test]
    fn stream_settings_render() {
        let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(std::path::PathBuf::from) else {
            return;
        };
        let mut doc = flat_doc();
        let gravel = doc.world.registry.terrain_by_name("Gravel").map(|t| t.0);
        doc.world.registry.streams = vec![
            StreamDef { name: "Brook".into(), palette: "Lowlands".into(), cut: 0.5, max_depth: 1.5, bed: gravel, ..Default::default() },
            StreamDef { name: "Mill stream".into(), palette: "Lowlands".into(), cut: 1.0, max_depth: 3.0, water_drop: 1.0, ..Default::default() },
            StreamDef { name: "Shallow pond".into(), palette: "Marsh".into(), cut: 0.25, max_depth: 0.75, smooth_water: true, water_drop: 0.125, color: [90, 170, 160], ..Default::default() },
        ];
        let mut tools = ToolState::default();
        tools.select(Tool::Stream);
        for (stream, tag) in [(1, "brook"), (3, "smooth-water")] {
            tools.stream = stream;
            for ppp in [1.0, 2.0] {
                for dark in [true, false] {
                    let mut h = egui_kittest::Harness::builder()
                        .with_size(vec2(340.0, 820.0))
                        .with_pixels_per_point(ppp)
                        .with_accessibility_check(false)
                        .wgpu()
                        .build_ui_state(
                            move |ui, s: &mut State| {
                                theme::install(ui.ctx());
                                ui.ctx().set_theme(if dark { egui::Theme::Dark } else { egui::Theme::Light });
                                let pal = Palette::of(ui);
                                egui::Frame::new().fill(pal.panel).inner_margin(12).show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    crate::panels::tool_settings(ui, &mut s.tools, &mut s.doc, &mut s.blocks);
                                });
                            },
                            State { tools: tools.clone(), doc: Document::new(doc.world.clone(), None, 1), blocks: BlockLibrary::default() },
                        );
                    h.run_steps(4);
                    let name = format!("streams-settings-{tag}-{}-{}x.png", if dark { "dark" } else { "light" }, ppp as u32);
                    h.render().unwrap().save(dir.join(name)).unwrap();
                }
            }
        }
    }
}
