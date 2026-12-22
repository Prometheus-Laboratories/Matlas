//! The library: every type of node by family, found by its letters, added
//! by a click or dragged onto the graph; and quick starts, example graphs
//! to begin from.

use super::panel::TerrainPanel;
use super::sockets;
use crate::theme::{self, Icon, Palette};
use crate::widgets;
use egui::{Align2, FontId, Rect, Sense, Ui, vec2};
use massif_terrain::model::Graph;
use super::canvas::Entry;
use massif_terrain::registry::Family;

/// A composite of the user's: one installed from the Workshop, or one of
/// the document's own.
#[derive(Debug, Clone)]
pub struct CustomNode {
    /// What a pick adds: `workshop:<package>/<stem>` (copied in first) or
    /// the document's `project:<name>`.
    pub kind: String,
    pub label: String,
    pub summary: String,
    pub picture: Option<std::path::PathBuf>,
}

/// The user's composites by pack: each package installed from the
/// Workshop (`pkg:<id>`), then the document's own (`doc`).
#[derive(Debug, Clone)]
pub struct CustomGroup {
    pub key: String,
    pub title: String,
    /// The package's id; none for the document's.
    pub package: Option<String>,
    pub nodes: Vec<CustomNode>,
}

/// The custom nodes of `doc`'s Node Library, by pack. An installed
/// composite already copied into the document is listed once, as the
/// document's copy, under its package.
pub fn custom_groups(doc: &Graph) -> Vec<CustomGroup> {
    let mut groups: Vec<CustomGroup> = Vec::new();
    let mut claimed: Vec<&str> = Vec::new();
    for c in crate::workshop::composites() {
        let comp = &c.component;
        let copy = doc.components.iter().find(|(_, d)| c.is_copied_as(d)).map(|(k, _)| k.as_str());
        claimed.extend(copy);
        let node = CustomNode { kind: copy.map_or_else(|| c.key.clone(), str::to_owned), label: comp.label.clone(), summary: comp.summary.clone(), picture: c.picture.clone() };
        let key = format!("pkg:{}", c.package_id);
        match groups.iter_mut().find(|g| g.key == key) {
            Some(g) => g.nodes.push(node),
            None => groups.push(CustomGroup { key, title: c.package.clone(), package: Some(c.package_id.clone()), nodes: vec![node] }),
        }
    }
    // The SatMap palettes of each package, after its composites: a pick
    // adds a SatMap with the palette.
    for pal in crate::workshop::palettes() {
        let node = CustomNode { kind: pal.library_id(), label: palette_label(&pal.label), summary: pal.help.clone(), picture: None };
        let key = format!("pkg:{}", pal.package_id);
        match groups.iter_mut().find(|g| g.key == key) {
            Some(g) => g.nodes.push(node),
            None => groups.push(CustomGroup { key, title: pal.package.clone(), package: Some(pal.package_id.clone()), nodes: vec![node] }),
        }
    }
    let own: Vec<CustomNode> = doc
        .components
        .iter()
        .filter(|(k, d)| !claimed.contains(&k.as_str()) && !d.hidden)
        .map(|(k, d)| CustomNode { kind: k.clone(), label: d.label.clone(), summary: d.summary.clone(), picture: None })
        .collect();
    if !own.is_empty() {
        groups.push(CustomGroup { key: "doc".into(), title: t!("Your composites").to_owned(), package: None, nodes: own });
    }
    groups
}

/// How the Node Library names an installed SatMap palette.
pub fn palette_label(label: &str) -> String {
    format!("SatMap → {label}")
}

/// A custom node's picture, read once.
pub fn custom_picture(ctx: &egui::Context, path: &std::path::Path) -> Option<egui::TextureHandle> {
    let id = egui::Id::unique(("custom node picture", path));
    if let Some(t) = ctx.data(|d| d.get_temp::<Option<egui::TextureHandle>>(id)) {
        return t;
    }
    let t = std::fs::read(path).ok().and_then(|b| image::load_from_memory(&b).ok()).map(|img| {
        let img = img.thumbnail(128, 128).to_rgba8();
        let size = [img.width() as usize, img.height() as usize];
        ctx.load_texture(format!("custom node {}", path.display()), egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()), egui::TextureOptions::LINEAR)
    });
    ctx.data_mut(|d| d.insert_temp(id, t.clone()));
    t
}

/// An example graph to start from: what it is called, the kind of
/// landscape it makes, what it shows in a line, the graph and its picture.
pub struct Example {
    pub id: &'static str,
    pub name: &'static str,
    pub category: &'static str,
    pub summary: &'static str,
    pub json: &'static str,
    pub thumb: &'static [u8],
}

macro_rules! example {
    ($id:literal, $name:expr, $category:expr, $summary:expr) => {
        Example { id: $id, name: $name, category: $category, summary: $summary, json: include_str!(concat!("../../../massif-terrain/examples/graphs/", $id, ".terrain.json")), thumb: include_bytes!(concat!("../../assets/examples/", $id, ".jpg")) }
    };
}

/// The example graphs to start from, each showing a way of working, by
/// the kind of landscape they make.
pub fn quick_starts() -> Vec<Example> {
    vec![
        example!("alpine-massif", tn!("Alpine massif"), tn!("Mountains"), tn!("A range cut by Erosion, its valleys scoured by Glacial valleys, gullies and scree, coloured by SatMap.")),
        example!("canyon-country", tn!("Canyon country"), tn!("Deserts"), tn!("Canyon Lands: a plateau cut by one great canyon, walls stepped by hard beds, buttes left standing.")),
        example!("dunes-and-mesas", tn!("Dunes and mesas"), tn!("Deserts"), tn!("Two Dunes nodes for a sand sea, Mesas through their own mask, two SatMaps mixed.")),
        example!("coastal-continent", tn!("Coastal continent"), tn!("Coasts and seas"), tn!("Coastline, a range added where Levels and Blur soften the land mask, then Erosion and Rivers.")),
        example!("volcanic-island", tn!("Volcanic island"), tn!("Coasts and seas"), tn!("An Island with a Volcano on it, its gullies deepened, ash above and green below.")),
        example!("tropical-archipelago", tn!("Tropical archipelago"), tn!("Coasts and seas"), tn!("Archipelago along a drawn arc, islands placed by hand, a warm climate for jungles and beaches.")),
        example!("climate-forest", tn!("Climate and forest"), tn!("Climate"), tn!("A relief through one Climate node to a Forest: wind, temperature, humidity and biomes made inside, trees where they grow.")),
        example!("river-valley", tn!("River valley"), tn!("Rivers"), tn!("Hills tilted one way, worn by Erosion, then Rivers and lakes wired to the map's Water.")),
        example!("showcase-a-z", tn!("Showcase A–Z"), tn!("Journeys"), tn!("A map of 2048 × 12288 from sand to snow: every zone blended into the next through frayed seams.")),
    ]
}

/// The example's picture, made into a texture once.
fn thumbnail(ui: &Ui, e: &Example) -> Option<egui::TextureHandle> {
    let id = egui::Id::unique(("terrain example thumbnail", e.id));
    if let Some(t) = ui.ctx().data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        return Some(t);
    }
    let img = image::load_from_memory(e.thumb).ok()?.to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let t = ui.ctx().load_texture(format!("example {}", e.id), egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()), egui::TextureOptions::LINEAR);
    ui.ctx().data_mut(|d| d.insert_temp(id, t.clone()));
    Some(t)
}

/// The picture of an installed graph, read from its package once.
fn installed_thumbnail(ui: &Ui, g: &crate::workshop::InstalledGraph) -> Option<egui::TextureHandle> {
    let id = egui::Id::unique(("terrain installed thumbnail", &g.key));
    if let Some(t) = ui.ctx().data(|d| d.get_temp::<Option<egui::TextureHandle>>(id)) {
        return t;
    }
    let t = g.picture.as_ref().and_then(|p| std::fs::read(p).ok()).and_then(|b| image::load_from_memory(&b).ok()).map(|img| {
        let img = img.to_rgba8();
        let size = [img.width() as usize, img.height() as usize];
        ui.ctx().load_texture(format!("installed {}", g.key), egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()), egui::TextureOptions::LINEAR)
    });
    ui.ctx().data_mut(|d| d.insert_temp(id, t.clone()));
    t
}

/// A heading of the examples' list.
fn category(ui: &mut Ui, pal: &Palette, text: &str) {
    ui.add_space(6.0);
    ui.label(egui::RichText::new(text.to_uppercase()).size(10.0).color(pal.weak));
    ui.add_space(2.0);
}

/// One example's card: its picture, its name and what it shows. Returns
/// whether it was clicked.
fn card(ui: &mut Ui, pal: &Palette, name: &str, summary: &str, picture: Option<egui::TextureHandle>) -> bool {
    const PAD: f32 = 5.0;
    let w = ui.available_width();
    // The picture 16:7, cut from the middle of the picture.
    let pic_h = ((w - 2.0 * PAD) * 7.0 / 16.0).round();
    let mut job = egui::text::LayoutJob::simple(summary.to_owned(), FontId::proportional(11.0), pal.weak, w - 2.0 * PAD - 4.0);
    job.wrap.max_rows = 3;
    let summary = ui.painter().layout_job(job);
    let h = PAD + pic_h + 8.0 + 16.0 + summary.size().y + 8.0;
    let (r, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(r, theme::TILE_RADIUS, pal.accent_soft);
    }
    // Inside the card's padding, the picture's corners are the card's
    // less the padding.
    let pic = Rect::from_min_size(r.min + vec2(PAD, PAD), vec2(w - 2.0 * PAD, pic_h));
    let inner = (theme::TILE_RADIUS as f32 - PAD).max(2.0);
    match picture {
        Some(t) => {
            // The middle band of 16:7 of whatever the picture's shape.
            let s = t.size_vec2();
            let keep = ((s.x * 7.0 / 16.0) / s.y).min(1.0);
            let cut = (1.0 - keep) / 2.0;
            egui::Image::new(&t).uv(Rect::from_min_max(egui::pos2(0.0, cut), egui::pos2(1.0, 1.0 - cut))).corner_radius(inner).paint_at(ui, pic);
        }
        None => {
            ui.painter().rect_filled(pic, inner, pal.well());
        }
    }
    ui.painter().rect_stroke(pic, inner, egui::Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
    let x = r.min.x + PAD + 2.0;
    let clip = ui.painter().with_clip_rect(r);
    clip.text(egui::pos2(x, pic.max.y + 8.0), Align2::LEFT_TOP, name, FontId::proportional(12.5), pal.text);
    clip.galley(egui::pos2(x, pic.max.y + 8.0 + 18.0), summary, pal.weak);
    let clicked = resp.on_hover_text(t!("Start from this example: it replaces the graph (undo brings it back)")).clicked();
    ui.add_space(4.0);
    clicked
}

/// The examples, by kind: each a card with its picture, its name and what
/// it shows; a click starts from it. Then the graphs of the node-graph
/// packages installed from the Workshop.
fn quick_start_list(p: &mut TerrainPanel, ui: &mut Ui, pal: &Palette) {
    let starts = quick_starts();
    let mut last = "";
    for e in &starts {
        if e.category != last {
            last = e.category;
            category(ui, pal, super::text::name(e.category));
        }
        if card(ui, pal, super::text::name(e.name), super::text::name(e.summary), thumbnail(ui, e))
            && let Ok(g) = Graph::from_json(e.json)
        {
            load_example(p, g);
        }
    }
    let installed = crate::workshop::graphs();
    if !installed.is_empty() {
        category(ui, pal, t!("From the Workshop"));
    }
    for g in &installed {
        let summary = format!("{} · {}", g.package, g.summary);
        if card(ui, pal, &g.name, &summary, installed_thumbnail(ui, g))
            && let Ok(graph) = Graph::from_json(&g.json)
        {
            load_example(p, graph);
        }
    }
}

pub fn ui(p: &mut TerrainPanel, ui: &mut Ui) {
    let pal = Palette::of(ui);
    let card = ui.max_rect();
    // Docked, the area's header names it.
    let top = if p.docked {
        8.0
    } else {
        super::panel::title(ui, card, t!("Library"));
        34.0
    };
    let body = Rect::from_min_max(card.min + vec2(10.0, top), card.max - vec2(10.0, 8.0));
    // Where the graph's canvas was last drawn (a part of the screen when
    // it is not shown, so that a click still adds in the graph's view).
    let graph_rect = if p.canvas_rect.is_positive() { p.canvas_rect } else { Rect::from_min_size(egui::Pos2::ZERO, vec2(800.0, 500.0)) };
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(body).layout(egui::Layout::top_down(egui::Align::Min)));
    widgets::search(&mut ui, &mut p.library_query, t!("Search nodes…"), body.width());
    ui.add_space(6.0);
    egui::ScrollArea::vertical().id_salt("terrain library").auto_shrink([false, false]).show(&mut ui, |ui| {
        ui.set_width(body.width() - 2.0);
        let query = p.library_query.trim().to_owned();
        if !query.is_empty() {
            let hits = super::canvas::find_in(&p.graph, &query, None);
            let palettes = crate::workshop::palettes();
            let groups = custom_groups(&p.graph);
            for e in hits.iter().take(40) {
                // What it finds of a pack opens the pack's fold, for when
                // the search is cleared.
                if let Some(g) = groups.iter().find(|g| g.nodes.iter().any(|n| n.kind == e.id)) {
                    ui.ctx().data_mut(|d| d.insert_persisted(pack_fold(&g.key), true));
                }
                entry_with(p, ui, e, graph_rect, &pal, palettes.iter().find(|q| q.library_id() == e.id), None);
            }
            if hits.is_empty() {
                ui.label(egui::RichText::new(t!("No node matches.")).size(12.0).color(pal.weak));
            }
            return;
        }
        let mut sections = sections(&super::canvas::entries(&p.graph));
        // The custom nodes by pack, as the Asset Library arranges them:
        // those of a hidden pack left out.
        let groups = custom_groups(&p.graph);
        let prefs = p.node_sections.clone();
        let keys: Vec<String> = groups.iter().map(|g| g.key.clone()).collect();
        let packs: Vec<(String, String, Vec<Entry>)> = prefs
            .arrange(&keys)
            .iter()
            .filter(|k| !prefs.is_hidden(k))
            .filter_map(|k| groups.iter().find(|g| g.key == *k))
            .map(|g| (g.key.clone(), prefs.title_of(&g.key, &g.title), g.nodes.iter().filter_map(|n| sections[0].2.iter().find(|e| e.id == n.kind).cloned()).collect::<Vec<Entry>>()))
            .filter(|(_, _, v)| !v.is_empty())
            .collect();
        sections[0].2 = packs.iter().flat_map(|(_, _, v)| v.iter().cloned()).collect();
        for (label, family, specs) in sections {
            if specs.is_empty() {
                continue;
            }
            let open = p.library_open.contains(label);
            let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 28.0), Sense::click());
            if resp.hovered() {
                ui.painter().rect_filled(r, theme::TILE_RADIUS, pal.accent_soft);
            }
            let chevron = if open { Icon::ChevronDown } else { Icon::ChevronRight };
            ui.painter().text(r.left_center() + vec2(6.0, 0.0), Align2::LEFT_CENTER, theme::glyph(chevron).to_string(), FontId::proportional(10.5), pal.weak);
            let icon = match label {
                CUSTOM => Icon::Boxes,
                STRUCTURES => Icon::Castle,
                _ => sockets::family_icon(family),
            };
            ui.painter().text(r.left_center() + vec2(22.0, 0.0), Align2::LEFT_CENTER, theme::glyph(icon).to_string(), FontId::proportional(12.0), sockets::family(family));
            ui.painter().text(r.left_center() + vec2(40.0, 0.0), Align2::LEFT_CENTER, super::text::name(label), FontId::proportional(12.5), pal.text);
            // How many it holds, in a pill.
            let g = ui.painter().layout_no_wrap(specs.len().to_string(), FontId::proportional(10.5), pal.weak);
            let pill = Rect::from_center_size(r.right_center() - vec2(8.0 + (g.size().x + 12.0) / 2.0, 0.0), vec2(g.size().x + 12.0, 17.0));
            ui.painter().rect_filled(pill, theme::PILL, pal.well());
            ui.painter().galley(pill.center() - g.size() / 2.0, g, pal.weak);
            if resp.clicked() {
                if open {
                    p.library_open.remove(label);
                } else {
                    p.library_open.insert(label);
                }
            }
            if open && label == CUSTOM {
                let palettes = crate::workshop::palettes();
                for (key, title, nodes) in &packs {
                    pack(p, ui, &pal, graph_rect, key, title, nodes, &palettes);
                }
                ui.add_space(4.0);
            } else if open {
                for e in &specs {
                    entry(p, ui, e, graph_rect, &pal);
                }
                ui.add_space(4.0);
            }
        }
        ui.add_space(12.0);
        ui.label(egui::RichText::new(t!("Quick start").to_uppercase()).size(10.5).color(pal.weak));
        ui.add_space(4.0);
        quick_start_list(p, ui, &pal);
    });
}

/// The library's section of the user's own composites: the document's and
/// those installed from the Workshop.
pub const CUSTOM: &str = "Custom nodes";
/// The library's section of the structures (Village Generator).
pub const STRUCTURES: &str = "Structures";

/// The library's sections, by what their nodes do: the user's own
/// composites first, then a section a family (Massif's composites in their
/// topic's, before its nodes: Alpine Range with the shapes), the
/// structures before the outputs.
pub fn sections(all: &[Entry]) -> Vec<(&'static str, Family, Vec<Entry>)> {
    let structure = |e: &Entry| !e.custom && super::shape::is_structure_category(&e.category);
    let mut out: Vec<(&'static str, Family, Vec<Entry>)> = vec![(CUSTOM, Family::Shape, all.iter().filter(|e| e.custom).cloned().collect())];
    for f in Family::ALL {
        if f == Family::Output {
            out.push((STRUCTURES, Family::Volume, all.iter().filter(|e| structure(e)).cloned().collect()));
        }
        let mut v: Vec<Entry> = all.iter().filter(|e| !e.custom && !structure(e) && e.family == f).cloned().collect();
        v.sort_by_key(|e| !e.is_composite());
        out.push((f.label(), f, v));
    }
    out
}

/// Replaces the graph with an example, as one step that can be undone.
pub fn load_example(p: &mut TerrainPanel, g: Graph) {
    p.close_to(0);
    *p.edit() = g;
    p.end_edit();
    // At the size it was drawn at: Apply stretches it over the map.
    p.space.size = p.graph.terrain.size;
    p.space.seed = p.graph.terrain.seed;
    p.layout = Default::default();
    p.outer.clear();
    p.auto_place();
    p.selected.clear();
    p.viewed = None;
    p.view = Default::default();
    p.fit_pending = true;
    for g in p.graph_slots.values_mut() {
        (g.view, g.fit_pending) = (Default::default(), true);
        g.views.clear();
    }
}

/// An installed composite's picture, read from its package once, at most
/// 520 pixels wide.
fn composite_picture(ui: &Ui, file: &std::path::Path) -> Option<egui::TextureHandle> {
    let id = egui::Id::unique(("terrain composite picture", file));
    if let Some(t) = ui.ctx().data(|d| d.get_temp::<Option<egui::TextureHandle>>(id)) {
        return t;
    }
    let t = std::fs::read(file).ok().and_then(|b| image::load_from_memory(&b).ok()).map(|img| {
        let img = img.thumbnail(520, 520).to_rgba8();
        let size = [img.width() as usize, img.height() as usize];
        ui.ctx().load_texture(format!("composite {}", file.display()), egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw()), egui::TextureOptions::LINEAR)
    });
    ui.ctx().data_mut(|d| d.insert_temp(id, t.clone()));
    t
}

/// Where a pack's fold is kept open, in egui's memory.
fn pack_fold(pack: &str) -> egui::Id {
    egui::Id::unique(("library pack", pack))
}

/// A pack in Custom nodes: one fold, closed until opened, its title and
/// how many it holds; opened, its nodes and its SatMap palettes (each with
/// its colours), a row each.
#[allow(clippy::too_many_arguments)]
fn pack(p: &mut TerrainPanel, ui: &mut Ui, pal: &Palette, graph_rect: Rect, key: &str, title: &str, nodes: &[Entry], palettes: &[crate::workshop::InstalledPalette]) {
    let id = pack_fold(key);
    let mut open = ui.ctx().data_mut(|d| d.get_persisted::<bool>(id)).unwrap_or(false);
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, title));
    if resp.hovered() {
        ui.painter().rect_filled(r, theme::TILE_RADIUS, pal.accent_soft);
    }
    let chevron = if open { Icon::ChevronDown } else { Icon::ChevronRight };
    ui.painter().text(r.left_center() + vec2(22.0, 0.0), Align2::CENTER_CENTER, theme::glyph(chevron).to_string(), FontId::proportional(10.0), pal.weak);
    // How many it holds, in a pill, as a section says.
    let g = ui.painter().layout_no_wrap(nodes.len().to_string(), FontId::proportional(10.5), pal.weak);
    let pill = Rect::from_center_size(r.right_center() - vec2(8.0 + (g.size().x + 12.0) / 2.0, 0.0), vec2(g.size().x + 12.0, 17.0));
    ui.painter().rect_filled(pill, theme::PILL, pal.well());
    ui.painter().galley(pill.center() - g.size() / 2.0, g, pal.weak);
    let named = Rect::from_min_max(r.min, egui::pos2(pill.left() - 6.0, r.max.y));
    ui.painter().with_clip_rect(named).text(r.left_center() + vec2(34.0, 0.0), Align2::LEFT_CENTER, title, FontId::proportional(12.0), pal.text);
    if resp.clicked() {
        open = !open;
        ui.ctx().data_mut(|d| d.insert_persisted(id, open));
    }
    if open {
        for e in nodes {
            match palettes.iter().find(|q| q.library_id() == e.id) {
                Some(q) => entry_with(p, ui, e, graph_rect, pal, Some(q), Some((q.label.as_str(), 12.0))),
                None => entry_with(p, ui, e, graph_rect, pal, None, Some((e.label.as_str(), 12.0))),
            }
        }
    }
}

/// Side of a palette's swatches in the library, and the gap between them.
const SWATCH: f32 = 12.0;
const SWATCH_GAP: f32 = 2.0;

/// A palette's five main colours (as SatMap's palette list shows them) in
/// small squares from `at` (their left middle), a hairline round each so
/// that a dark one shows on the panel. Their right edge.
fn swatches(painter: &egui::Painter, pal: &Palette, at: egui::Pos2, q: &crate::workshop::InstalledPalette) -> f32 {
    let mut x = at.x;
    for c in q.colours().swatches() {
        let r = Rect::from_min_size(egui::pos2(x, at.y - SWATCH / 2.0), vec2(SWATCH, SWATCH));
        painter.rect(r, theme::nested(theme::MIN_RADIUS, 1.0), egui::Color32::from_rgb(c[0], c[1], c[2]), egui::Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
        x += SWATCH + SWATCH_GAP;
    }
    x - SWATCH_GAP
}

fn entry(p: &mut TerrainPanel, ui: &mut Ui, e: &Entry, graph_rect: Rect, pal: &Palette) {
    entry_with(p, ui, e, graph_rect, pal, None, None);
}

/// A row of the library: `palette` draws its colours at the row's right,
/// `named` its name and how far it stands in (inside a pack's fold).
fn entry_with(p: &mut TerrainPanel, ui: &mut Ui, e: &Entry, graph_rect: Rect, pal: &Palette, palette: Option<&crate::workshop::InstalledPalette>, named: Option<(&str, f32)>) {
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 26.0), Sense::click_and_drag());
    if resp.hovered() || resp.dragged() {
        ui.painter().rect_filled(r, theme::TILE_RADIUS, pal.accent_soft);
    }
    let (label, x) = named.unwrap_or((&e.label, 0.0));
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    let r = r.translate(vec2(x, 0.0));
    // A palette shows its colours where a node shows its dot, its name after.
    let text_x = match palette {
        Some(q) => swatches(ui.painter(), pal, r.left_center() + vec2(20.0, 0.0), q) + 8.0 - r.left(),
        None => {
            if e.is_composite() && !e.id.starts_with(crate::workshop::PALETTE_ENTRY) {
                ui.painter().text(r.left_center() + vec2(26.0, 0.0), Align2::CENTER_CENTER, theme::glyph(Icon::Boxes).to_string(), FontId::proportional(10.5), sockets::family(e.family));
            } else {
                ui.painter().circle_filled(r.left_center() + vec2(26.0, 0.0), 3.0, sockets::family(e.family));
            }
            38.0
        }
    };
    ui.painter().with_clip_rect(r).text(r.left_center() + vec2(text_x, 0.0), Align2::LEFT_CENTER, label, FontId::proportional(12.0), pal.text);
    // An installed composite shows its picture over what it makes.
    let picture = if e.id.starts_with("workshop:") && resp.hovered() { crate::workshop::composites().into_iter().find(|c| c.key == e.id).and_then(|c| c.picture) } else { None };
    let resp = match picture.and_then(|f| composite_picture(ui, &f)) {
        Some(tex) => resp.on_hover_ui(|ui| {
            ui.set_max_width(260.0);
            ui.add(egui::Image::new(&tex).fit_to_exact_size(vec2(260.0, 260.0 * tex.size()[1] as f32 / tex.size()[0].max(1) as f32)).corner_radius(theme::TILE_RADIUS));
            ui.add_space(4.0);
            ui.label(&e.summary);
        }),
        None if e.summary.is_empty() => resp,
        None => resp.on_hover_text(&e.summary),
    };
    // A click adds it in the middle of the graph's view; a drag, where it
    // is let go.
    if resp.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        if let Some(q) = ui.input(|i| i.pointer.hover_pos()) {
            ui.painter().text(q + vec2(12.0, 0.0), Align2::LEFT_CENTER, &e.label, FontId::proportional(12.0), pal.accent);
        }
    }
    // Dropped: in the graph panel it is let go over.
    let at_screen = if resp.drag_stopped() {
        ui.input(|i| i.pointer.interact_pos()).and_then(|q| if p.canvas_rect.is_positive() { p.graph_view_at(q).map(|(r, v)| (q, r, v)) } else { graph_rect.contains(q).then_some((q, graph_rect, p.view)) })
    } else if resp.clicked() {
        Some((graph_rect.center(), graph_rect, p.view))
    } else {
        None
    };
    if let Some((q, rect, view)) = at_screen
        && !p.read_only()
    {
        let g = (q - rect.min - view.offset) / view.zoom;
        if let Err(err) = p.add_kind(&e.id, [g.x - 80.0, g.y - 40.0]) {
            p.notice = Some((err, 0.0));
        }
    }
}
