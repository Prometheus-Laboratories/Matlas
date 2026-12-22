//! The Asset Library: everything the user has to paint and place with,
//! by kind (brushes, structures, trees), each kind in categories —
//! Massif's built-ins, each package installed from the Workshop, each
//! folder of the user's, the map's own. It is where the categories are
//! arranged: their order, those hidden from the tools, the user's own
//! renamed. The Brushes panel and the Structure tool's list show them as
//! arranged here.
//!
//! The model is the one 1.5's design describes (docs/villages-design.md
//! §6): a card per item with its picture, name, size and [`Source`]; a
//! category is keyed by something that does not change with its title, so
//! that village packs and per-item settings (spread, size) hang on the
//! same keys later.

use crate::asset_sections::{Action, Header, SectionPrefs, header};
use crate::brushes::BrushLibrary;
use crate::panels::hint;
use crate::theme::{self, Icon, Palette};
use crate::tools::ToolState;
use egui::{RichText, Ui, vec2};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// The kinds of assets, a tab each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Tab {
    #[default]
    Brushes,
    Structures,
    Trees,
    /// The composite nodes installed from the Workshop and the map's own.
    Nodes,
    /// Village Packs, Architecture Packs and Structures (1.6, a preview).
    Villages,
}

/// Where a category comes from.
#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    /// Massif's own (or, for structures, the game's).
    BuiltIn,
    /// A package installed from the Workshop.
    Workshop { id: String, name: String },
    /// A folder on this computer (the user's, or WorldPainter's).
    Folder(PathBuf),
    /// The map open.
    Map,
}

impl Source {
    pub fn label(&self) -> String {
        match self {
            Source::BuiltIn => tr!("Built-in").to_owned(),
            Source::Workshop { name, .. } => crate::i18n::fill(tr!("Workshop · {name}"), &[("name", name)]),
            Source::Folder(dir) => crate::i18n::fill(tr!("Folder · {name}"), &[("name", &dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default())]),
            Source::Map => tr!("This map").to_owned(),
        }
    }
}

/// One item's card.
struct Card {
    picture: Option<egui::TextureId>,
    icon: Icon,
    name: String,
    size: String,
    /// A node type its Open button opens for editing.
    open: Option<String>,
}

/// A category as the library shows it.
struct Category {
    key: String,
    icon: Icon,
    title: String,
    source: Source,
    cards: Vec<Card>,
    /// The user's own folder: renamed and deleted from here.
    own: Option<PathBuf>,
}

/// The Asset Library panel. Returns what to tell the user.
pub fn panel(ui: &mut Ui, tools: &mut ToolState, brushes: &mut BrushLibrary, reg: &massif_core::registry::Registry, packs: &mut crate::pack_share::PackLibrary, terrain: &mut crate::terrain::TerrainPanel, catalogue: Option<std::sync::Arc<massif_assets::Catalogue>>) -> Option<String> {
    let tabs = [Tab::Brushes, Tab::Structures, Tab::Trees, Tab::Nodes, Tab::Villages];
    let labels = [tr!("Brushes"), tr!("Structures"), tr!("Trees"), tr!("Nodes"), tr!("Villages")];
    let on: Vec<bool> = tabs.iter().map(|t| *t == tools.library_tab).collect();
    if let Some(i) = crate::widgets::button_group(ui, "asset library tabs", &labels, &on) {
        tools.library_tab = tabs[i];
    }
    if tools.library_tab == Tab::Villages {
        villages_tab(ui);
        return None;
    }
    hint(ui, tr!("Drag a category's title, or use the menu beside it, to order, hide or rename it: the Brushes panel, the Structure tool and the Node Library show them so."));
    ui.add_space(4.0);
    let tab = tools.library_tab;
    let cats = match tab {
        Tab::Brushes => brush_cards(ui, brushes),
        Tab::Structures => structure_cards(ui.ctx(), tools.structure.rt.library(), catalogue),
        Tab::Trees => tree_cards(reg, packs),
        Tab::Nodes | Tab::Villages => node_cards(ui.ctx(), terrain),
    };
    let prefs: &mut SectionPrefs = match tab {
        Tab::Brushes => &mut tools.brush_sections,
        Tab::Structures => &mut tools.structure_sections,
        Tab::Trees => &mut tools.tree_sections,
        Tab::Nodes | Tab::Villages => &mut tools.node_sections,
    };
    let keys: Vec<String> = cats.iter().map(|c| c.key.clone()).collect();
    let shown = prefs.arrange(&keys);
    let list = match tab {
        Tab::Brushes => "library brushes",
        Tab::Structures => "library structures",
        Tab::Trees => "library trees",
        Tab::Nodes | Tab::Villages => "library nodes",
    };
    let (mut moved, mut note, mut open) = (None, None, None);
    for (at, key) in shown.iter().enumerate() {
        let Some(cat) = cats.iter().find(|c| c.key == *key) else { continue };
        // A pack of nodes is renamed here only: its package keeps its name.
        let aliased = tab == Tab::Nodes;
        let title = prefs.title_of(key, &cat.title);
        let h = Header { key, icon: cat.icon, title: &title, count: cat.cards.len(), renamable: cat.own.is_some() || aliased, deletable: cat.own.is_some(), arrange: true };
        match header(ui, list, &h, at, shown.len(), prefs) {
            Action::Move { from, to } => moved = Some((from, to)),
            Action::Renamed(name) if aliased => {
                prefs.names.insert(key.clone(), name);
            }
            Action::Renamed(name) => note = cat.own.as_ref().map(|dir| rename(tab, brushes, prefs, key, dir, &name)),
            Action::Delete => note = cat.own.as_ref().map(|dir| delete(tab, brushes, dir)),
            Action::None => {}
        }
        if !prefs.is_open(key) {
            continue;
        }
        let pal = Palette::of(ui);
        ui.label(RichText::new(cat.source.label()).size(11.0).color(pal.weak));
        if let Some(kind) = cards(ui, &cat.cards) {
            open = Some(kind);
        }
    }

    if let Some((from, to)) = moved {
        prefs.move_to(&shown, from, to);
    }
    if let Some(kind) = open {
        note = Some(match open_node(terrain, &kind) {
            Ok(said) => {
                tools.show_terrain = true;
                said
            }
            Err(e) => e,
        });
    }
    if note.is_some() {
        brushes.load_in_background(ui.ctx());
        crate::structure_tool::refresh_list();
    }
    note
}

/// The cards of a category, in rows.
fn cards(ui: &mut Ui, cards: &[Card]) -> Option<String> {
    let pal = Palette::of(ui);
    // As many cards to a row as the panel's width holds.
    const CARD: f32 = 96.0 + 2.0 * 6.0;
    let per_row = (((ui.available_width() + 6.0) / (CARD + 6.0)).floor() as usize).max(1);
    let mut open = None;
    for row in cards.chunks(per_row) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
            if let Some(k) = row_of(ui, row, &pal) {
                open = Some(k);
            }
        });
        ui.add_space(6.0);
    }
    open
}

fn row_of(ui: &mut Ui, cards: &[Card], pal: &Palette) -> Option<String> {
    let mut open = None;
    for c in cards {
        egui::Frame::new().fill(pal.header).corner_radius(theme::TILE_RADIUS).inner_margin(6.0).show(ui, |ui| {
            ui.set_width(96.0);
            ui.vertical_centered(|ui| {
                let (rect, _) = ui.allocate_exact_size(vec2(56.0, 56.0), egui::Sense::hover());
                match c.picture {
                    Some(tex) => {
                        ui.painter().image(tex, rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
                    }
                    None => {
                        ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, theme::glyph(c.icon), egui::FontId::proportional(26.0), pal.weak);
                    }
                }
                ui.add(egui::Label::new(RichText::new(&c.name).size(11.5).color(pal.text)).truncate());
                ui.add(egui::Label::new(RichText::new(&c.size).size(10.5).color(pal.weak)).truncate());
                if let Some(kind) = &c.open
                    && crate::widgets::button(ui, tr!("Open")).clicked()
                {
                    open = Some(kind.clone());
                }
            });
        });
    }
    open
}

fn brush_cards(ui: &Ui, library: &mut BrushLibrary) -> Vec<Category> {
    let dark = ui.visuals().dark_mode;
    let ctx = ui.ctx().clone();
    let own_dirs: Vec<PathBuf> = crate::panels::brush_categories(library).iter().filter(|c| c.own_group(library)).filter_map(|c| c.dir.as_ref().map(|d| d.0.clone())).collect();
    crate::panels::brush_categories(library)
        .into_iter()
        .map(|c| {
            let cards = c
                .brushes
                .iter()
                .map(|(source, name)| {
                    let size = match library.mask(source) {
                        Some(m) => format!("{} × {} px", m.width, m.height),
                        None => tr!("Drawn").to_owned(),
                    };
                    Card { picture: library.thumbnail(&ctx, source, dark), icon: Icon::Brush, name: name.clone(), size, open: None }
                })
                .collect();
            let own = c.dir.as_ref().map(|d| d.0.clone()).filter(|d| own_dirs.contains(d));
            Category { key: c.key, icon: c.icon, title: c.title, source: c.source, cards, own }
        })
        .collect()
}

/// The structures' cards, each with its picture once made: the game's
/// assembled from its files (`library`, when read), the schematics from
/// their own blocks, drawn with the game's textures (`catalogue`).
fn structure_cards(ctx: &egui::Context, library: Option<std::sync::Arc<massif_structures::Library>>, catalogue: Option<std::sync::Arc<massif_assets::Catalogue>>) -> Vec<Category> {
    use crate::structure_pictures::{Subject, picture};
    let version = library.as_ref().map(|l| l.version.clone()).unwrap_or_default();
    crate::structure_tool::list_sections()
        .iter()
        .map(|s| {
            let mut cards: Vec<Card> = s
                .game
                .iter()
                .map(|k| {
                    // Assembled once the game's files are read.
                    let ours = library.as_ref().filter(|lib| massif_structures::vanilla::in_game(lib, k));
                    let picture = ours.and_then(|lib| picture(ctx, &format!("game:{version}:{}", k.id), || Some(Subject::Game { kind: k, library: lib.clone() }), catalogue.clone())).or_else(|| ours.is_none().then(|| crate::structure_pictures::bundled(ctx, k.id)).flatten());
                    (k, picture)
                })
                .map(|(k, picture)| Card { picture, icon: Icon::Castle, name: crate::i18n::tr_name(k.name).to_owned(), size: tr!("Assembled by the game").to_owned(), open: None }).collect();
            for f in &s.files {
                let size = match crate::structure_tool::schematic_def(f) {
                    Ok(d) => format!("{} × {} × {}", d.size[0], d.size[2], d.size[1]),
                    Err(_) => tr!("Unreadable").to_owned(),
                };
                let stamp = std::fs::metadata(f).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
                let picture = picture(ctx, &format!("file:{}:{stamp}", f.display()), || Some(Subject::File(f.clone())), catalogue.clone());
                cards.push(Card { picture, icon: Icon::Box, name: crate::structure_tool::schematic_name(f), size, open: None });
            }
            let source = if s.key.starts_with("game:") {
                Source::BuiltIn
            } else if let Some(id) = s.key.strip_prefix("pkg:") {
                Source::Workshop { id: id.to_owned(), name: s.title.clone() }
            } else {
                Source::Folder(s.own.clone().or_else(crate::structure_tool::own_dir).unwrap_or_default())
            };
            Category { key: s.key.clone(), icon: s.icon, title: s.title.clone(), source, cards, own: s.own.clone() }
        })
        .collect()
}

fn tree_cards(reg: &massif_core::registry::Registry, packs: &mut crate::pack_share::PackLibrary) -> Vec<Category> {
    let mut out = Vec::new();
    let layers: Vec<Card> = reg.object_layers.iter().map(|l| Card { picture: None, icon: Icon::TreePine, name: l.name.clone(), size: crate::i18n::fill(tr!("{n} objects"), &[("n", &l.objects.len())]), open: None }).collect();
    out.push(Category { key: "map".into(), icon: Icon::Map, title: tr!("This map").to_owned(), source: Source::Map, cards: layers, own: None });
    packs.ensure_loaded();
    for p in &packs.packs {
        if p.pack.content.object_layers.is_empty() {
            continue;
        }
        let cards = p.pack.content.object_layers.iter().map(|l| Card { picture: None, icon: Icon::TreePine, name: l.name.clone(), size: crate::i18n::fill(tr!("{n} objects"), &[("n", &l.objects.len())]), open: None }).collect();
        let source = if crate::workshop::is_installed_file(&p.file) { Source::Workshop { id: String::new(), name: p.pack.name.clone() } } else { Source::Folder(p.file.clone()) };
        out.push(Category { key: format!("pack:{}", p.file.display()), icon: Icon::Package, title: p.pack.name.clone(), source, cards, own: None });
    }
    out
}

fn node_cards(ctx: &egui::Context, terrain: &crate::terrain::TerrainPanel) -> Vec<Category> {
    // The document's composites are beside the nodes of whatever scope is
    // open.
    crate::terrain::library::custom_groups(&terrain.graph)
        .into_iter()
        .map(|g| {
            let cards = g
                .nodes
                .iter()
                .map(|n| {
                    // A palette shows itself: a patch of relief it colours.
                    let picture = match n.kind.starts_with(crate::workshop::PALETTE_ENTRY) {
                        true => palette_picture(ctx, &n.kind),
                        false => n.picture.as_deref().and_then(|p| crate::terrain::library::custom_picture(ctx, p)),
                    }
                    .map(|t| t.id());
                    Card { picture, icon: Icon::Boxes, name: n.label.clone(), size: n.summary.clone(), open: Some(n.kind.clone()) }
                })
                .collect();
            let source = match &g.package {
                Some(id) => Source::Workshop { id: id.clone(), name: g.title.clone() },
                None => Source::Map,
            };
            Category { key: g.key, icon: if g.package.is_some() { Icon::Package } else { Icon::Boxes }, title: g.title, source, cards, own: None }
        })
        .collect()
}

/// The picture of the installed palette a Node Library entry `kind` adds:
/// a patch of mountains coloured by it as SatMap colours them, made once.
fn palette_picture(ctx: &egui::Context, kind: &str) -> Option<egui::TextureHandle> {
    let id = egui::Id::unique(("palette picture", kind));
    if let Some(t) = ctx.data(|d| d.get_temp::<Option<egui::TextureHandle>>(id)) {
        return t;
    }
    const N: usize = 160;
    let t = crate::workshop::palettes().into_iter().find(|q| q.library_id() == kind).map(|q| {
        let rgba: Vec<u8> = q.colours().preview(N).into_iter().flat_map(|[r, g, b]| [r, g, b, 255]).collect();
        ctx.load_texture(format!("palette {kind}"), egui::ColorImage::from_rgba_unmultiplied([N, N], &rgba), egui::TextureOptions::LINEAR)
    });
    ctx.data_mut(|d| d.insert_temp(id, t.clone()));
    t
}

/// Open node type `kind` for editing on the Terrain side: a node of it is
/// added to the graph (one step to undo) and opened.
fn open_node(p: &mut crate::terrain::TerrainPanel, kind: &str) -> Result<String, String> {
    p.close_to(0);
    let at = [40.0 - p.view.offset.x / p.view.zoom, 40.0 - p.view.offset.y / p.view.zoom];
    let id = p.add_kind(kind, at)?;
    if kind.starts_with(crate::workshop::PALETTE_ENTRY) {
        // A palette is a plain SatMap: nothing inside to open.
        return Ok(tr!("Added a SatMap with the palette: Terrain ▸ the graph.").to_owned());
    }
    p.open(&id);
    Ok(tr!("Opened the composite: Terrain ▸ the graph shows what it holds.").to_owned())
}

/// Rename the user's folder `dir` of category `key`: its place follows.
fn rename(tab: Tab, brushes: &BrushLibrary, prefs: &mut SectionPrefs, key: &str, dir: &std::path::Path, name: &str) -> String {
    let done = match tab {
        Tab::Brushes => brushes.rename_group(dir, name).map(|new| format!("dir:{}", new.display())),
        _ => crate::structure_tool::rename_folder(dir, name).map(|_| format!("dir:{name}")),
    };
    match done {
        Ok(new_key) => {
            prefs.rekey(key, &new_key);
            tr!("Renamed the folder “{name}”", name)
        }
        Err(e) => tr!("Could not rename the folder: {e}", e),
    }
}

/// Delete the user's folder `dir`: what it holds goes up a folder.
fn delete(tab: Tab, brushes: &BrushLibrary, dir: &std::path::Path) -> String {
    match tab {
        Tab::Brushes => match brushes.delete_group(dir) {
            Ok(n) => trn!("Deleted the group; {n} brush moved to Your brushes", "Deleted the group; {n} brushes moved to Your brushes", n = n),
            Err(e) => tr!("Could not delete the group: {e}", e),
        },
        _ => match crate::structure_tool::delete_folder(dir) {
            Ok(n) => trn!("Deleted the folder; {n} structure moved to Your structures", "Deleted the folder; {n} structures moved to Your structures", n = n),
            Err(e) => tr!("Could not delete the folder: {e}", e),
        },
    }
}

/// The Villages tab: the Village Packs, Architecture Packs and Structures
/// the Village and Building tools use, with where each comes from.
fn villages_tab(ui: &mut Ui) {
    let pal = Palette::of(ui);
    ui.horizontal(|ui| {
        hint(ui, tr!("What the Village and Building tools place. Install more from the Workshop."));
        crate::settlements_ui::preview_chip(ui);
    });
    ui.add_space(4.0);
    for (title, source, entries) in crate::settlements_ui::assets() {
        crate::panels::section(ui, Icon::Package, &format!("{title} · {}", entries.len()));
        ui.label(RichText::new(source.label()).size(11.0).color(pal.weak));
        if entries.is_empty() {
            hint(ui, tr!("None installed yet."));
        }
        let list: Vec<Card> = entries.into_iter().map(|e| Card { picture: None, icon: e.icon, name: e.name, size: e.detail, open: None }).collect();
        let _ = cards(ui, &list);
        ui.add_space(6.0);
    }
}
