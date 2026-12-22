//! What is under the cursor, as WorldPainter's Info panel has it: one
//! column of the map — where, how high, under how much water, its terrain
//! and biome, whether it is selected — and every layer painted on it. The
//! Info panel shows it as the cursor moves; the filters' eyedropper offers
//! it to pick from.

use crate::map_render::{ColumnSampler, FLAG_SLABS};
use crate::theme::{self, Icon, Palette};
use egui::{RichText, Ui, vec2};
use massif_core::compose::TileStack;
use massif_core::coords::local_index;
use massif_core::filter::{Match, Painted};
use massif_core::registry::{BiomeId, TerrainId};
use massif_core::tile::NO_FLUID;
use massif_core::TilePos;

/// A layer painted on the column.
#[derive(Debug, Clone, PartialEq)]
pub struct LayerHere {
    /// What a filter matches it with; `None` for what no filter tests (a
    /// tree size, smoothed steps, a combined layer).
    pub matches: Option<Match>,
    /// What kind of layer it is, said before its name.
    pub kind: &'static str,
    pub name: String,
    pub color: [u8; 3],
    /// Its intensity, 0 to 1, where the layer has one: the share of the
    /// columns a cover grows on, of the squares a tree stands in, of the
    /// rock the pockets take.
    pub intensity: Option<f32>,
    /// What the Eyedropper tool paints with when it is picked.
    pub paint: Option<Paint>,
}

/// What the Eyedropper tool can pick to paint with: the tool it takes and
/// what that tool paints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Paint {
    Terrain(TerrainId),
    Biome(BiomeId),
    Cover(u16),
    Objects(u16),
    Size(u16),
    Pockets(u16),
    Annotation(u16),
    Combined(u16),
}

/// One column of the map, with all it holds.
#[derive(Debug, Clone, PartialEq)]
pub struct ColumnInfo {
    pub x: i32,
    pub z: i32,
    /// The block one stands on, `None` where the column is empty.
    pub height: Option<i32>,
    /// The height as stored, with its fraction (a WorldPainter map's
    /// 18.875): shown with Settings ▸ Appearance ▸ Heights with decimals.
    pub exact_height: Option<f32>,
    pub terrain: Option<TerrainId>,
    /// The water's surface (the block over its top one) and its depth.
    pub water: Option<(i32, i32)>,
    /// The biome painted, `None` when it is left on automatic.
    pub biome: Option<BiomeId>,
    /// On automatic, the biome the land calls for.
    pub auto_biome: Option<BiomeId>,
    /// The levels that have the column, by name.
    pub levels: Vec<String>,
    /// The layers painted on it, in the order of the Layers panel.
    pub layers: Vec<LayerHere>,
    /// How much the selection takes the column (0 to 1); `None` with no
    /// selection.
    pub selected: Option<f32>,
}

impl ColumnInfo {
    /// The column at `(x, z)` of the dimension shown, `None` off the map.
    /// `auto`: the reader of the automatic biomes, to say which one the
    /// land calls for where none is painted.
    pub fn read(doc: &crate::doc::Document, x: i32, z: i32) -> Option<Self> {
        let dim = doc.dimension();
        let reg = &doc.world.registry;
        let stack = TileStack::new(dim, TilePos::containing(x, z), false)?;
        let cell = local_index(x, z);
        let s = ColumnSampler::default().sample(&stack, cell);
        let empty = s.is_empty();
        let height = (!empty).then(|| massif_core::compose::block_top(s.height));
        let exact_height = (!empty).then_some(s.height);
        // Water as the map, the filters and the export have it: on a map
        // smoothed with layers, over the layers under its waterline too
        // (Flood's rule), as deep as down to the block they lie on.
        let layered = doc.world.meta.smooth.on;
        let floor = if layered { massif_core::ops::wet_top(s.height) } else { massif_core::compose::block_top(s.height) };
        // The water level as stored: the map's sampler hides the water
        // over the layers as the 2D map is set to draw it.
        let fluid = dim.ground().view(TilePos::containing(x, z)).map_or(NO_FLUID, |t| t.fluid.get(cell));
        let water = (!empty && massif_core::ops::under_water(s.height, fluid, layered)).then(|| (fluid as i32, fluid as i32 - floor));
        let biome = (s.biome != 0).then_some(BiomeId(s.biome));
        // As the map's Biome view and its footer have it.
        let auto_biome = (biome.is_none() && !empty).then(|| BiomeId(crate::map_render::AutoBiome::new(reg).resolve(reg, &s, doc.world.meta.sea_level as f32)));
        let levels = stack.layers().filter(|(_, _, t)| t.present(cell)).map(|(i, _, _)| dim.levels[i].name.clone()).collect();
        let mut layers = Vec::new();
        if let Some(c) = reg.cover(s.cover) {
            layers.push(LayerHere { matches: Some(Match::Layer(Painted::Cover, s.cover)), kind: tr!("Cover"), name: c.name.clone(), color: c.color, intensity: Some(c.density), paint: Some(Paint::Cover(s.cover)) });
        }
        // The covers stacked under it (a WorldPainter map's), top first.
        let top = (!empty).then(|| stack.spans_top(cell)).flatten();
        if let Some(top) = &top {
            for n in stack.surface_under(cell, top).into_iter().rev() {
                if let Some(c) = reg.cover(n) {
                    layers.push(LayerHere { matches: Some(Match::Layer(Painted::Cover, n)), kind: tr!("Cover under it"), name: c.name.clone(), color: c.color, intensity: Some(c.density), paint: Some(Paint::Cover(n)) });
                }
            }
        }
        for (plane, under, n, kind) in [(Painted::Objects, false, s.objects, tr!("Trees")), (Painted::Understory, true, s.understory, tr!("Under the trees"))] {
            // Every tree layer of the slot here, with its strength where it
            // is stacked at one (a WorldPainter map's intensity).
            let here = match &top {
                Some(top) => stack.surface_tree_layers(cell, top, under),
                None => Vec::new(),
            };
            let here = if here.is_empty() && n != 0 { vec![(n, 255)] } else { here };
            for (n, strength) in here {
                if let Some(l) = reg.object_layer(n) {
                    let intensity = if strength < 255 { strength as f32 / 255.0 } else { l.density };
                    layers.push(LayerHere { matches: Some(Match::Layer(plane, n)), kind, name: l.name.clone(), color: l.color, intensity: Some(intensity), paint: Some(Paint::Objects(n)) });
                }
            }
        }
        if let Some(size) = reg.tree_size(s.size as u16).filter(|t| !t.removed) {
            layers.push(LayerHere { matches: None, kind: tr!("Tree size"), name: crate::i18n::tr_name(&size.name).to_owned(), color: size.color, intensity: None, paint: Some(Paint::Size(s.size as u16)) });
        }
        if let Some(p) = reg.pocket(s.pockets) {
            layers.push(LayerHere { matches: Some(Match::Layer(Painted::Pockets, s.pockets)), kind: tr!("Pockets"), name: p.name.clone(), color: p.color, intensity: Some(p.share), paint: Some(Paint::Pockets(s.pockets)) });
        }
        if s.flags & FLAG_SLABS != 0 {
            layers.push(LayerHere { matches: None, kind: tr!("Smoothing"), name: tr!("Steps smoothed").to_owned(), color: [170, 170, 170], intensity: None, paint: None });
        }
        // Combined layers paint their parts into the others' planes: one
        // all of whose parts are here may have painted it.
        for (i, c) in reg.combined.iter().enumerate() {
            if c.removed || c.parts.is_empty() {
                continue;
            }
            let has = |p: &massif_core::combined::Component| {
                use massif_core::combined::Part;
                match p.part {
                    Part::Terrain => s.terrain == p.layer,
                    Part::Biome => s.biome == p.layer,
                    Part::Cover => s.cover == p.layer,
                    Part::Trees => s.objects == p.layer,
                    Part::Under => s.understory == p.layer,
                    Part::Size => s.size as u16 == p.layer,
                    Part::Pockets => s.pockets == p.layer,
                }
            };
            // A part painted over only a share of the columns may be
            // missing here: the parts painted everywhere must be here, and
            // one at least.
            if c.parts.iter().filter(|p| p.share >= 1.0).all(has) && c.parts.iter().any(has) {
                layers.push(LayerHere { matches: None, kind: tr!("Combined"), name: c.name.clone(), color: c.color, intensity: None, paint: Some(Paint::Combined(i as u16 + 1)) });
            }
        }
        let notes: Vec<u16> = stack.ground().notes(cell).filter(|&n| !reg.annotations.is_removed(n)).collect();
        for n in notes {
            let color = reg.annotations.color(n).unwrap_or([128; 3]);
            let kind = if reg.annotations.is_layer(n) { tr!("Annotation layer") } else { tr!("Annotation") };
            layers.push(LayerHere { matches: Some(Match::Layer(Painted::Annotation, n)), kind, name: crate::panels::annotation_label(n, &reg.annotations), color, intensity: None, paint: Some(Paint::Annotation(n)) });
        }
        let selected = doc.selection().map(|sel| sel.weight(x, z));
        Some(Self { x, z, height, exact_height, terrain: (!empty).then_some(TerrainId(s.terrain)), water, biome, auto_biome, levels, layers, selected })
    }

    /// What a filter can be set to from here: the terrain, the biome,
    /// water or dry land, and each layer that a filter tests, with what to
    /// call them.
    pub fn choices(&self, reg: &massif_core::registry::Registry) -> Vec<(Match, String, [u8; 3])> {
        let mut out = Vec::new();
        if let Some(t) = self.terrain {
            out.push((Match::Terrain(t.0), format!("{}: {}", tr!("Terrain"), reg.terrain(t).name), reg.terrain(t).color));
        }
        if let Some(b) = self.biome {
            out.push((Match::Biome(b.0), format!("{}: {}", tr!("Biome"), reg.biome(b).name), reg.biome(b).color));
        }
        if self.height.is_some() {
            out.push(if self.water.is_some() { (Match::Water, tr!("Water").to_owned(), [60, 110, 200]) } else { (Match::Land, tr!("Dry land").to_owned(), [150, 130, 90]) });
        }
        for l in &self.layers {
            if let Some(m) = &l.matches {
                out.push((m.clone(), format!("{}: {}", l.kind, l.name), l.color));
            }
        }
        out
    }
}

impl ColumnInfo {
    /// What the Eyedropper tool can paint with from here: the terrain, the
    /// biome (painted, or the one the land calls for), and each layer
    /// painted on it, with what to call them.
    pub fn paints(&self, reg: &massif_core::registry::Registry) -> Vec<(Paint, String, [u8; 3])> {
        let mut out = Vec::new();
        if let Some(t) = self.terrain {
            out.push((Paint::Terrain(t), format!("{}: {}", tr!("Terrain"), reg.terrain(t).name), reg.terrain(t).color));
        }
        if let Some(b) = self.biome {
            out.push((Paint::Biome(b), format!("{}: {}", tr!("Biome"), reg.biome(b).name), reg.biome(b).color));
        } else if let Some(b) = self.auto_biome {
            out.push((Paint::Biome(b), format!("{}: {}{}", tr!("Biome"), reg.biome(b).name, tr!(" (automatic)")), reg.biome(b).color));
        }
        for l in &self.layers {
            if let Some(p) = l.paint {
                out.push((p, format!("{}: {}", l.kind, l.name), l.color));
            }
        }
        out
    }
}

/// The Eyedropper tool's choices at a spot: its coordinates, then each
/// thing there to paint with. Returns `Some(Some(what))` once one is
/// picked, `Some(None)` on Cancel.
pub fn paint_popup(ui: &mut Ui, info: &ColumnInfo, choices: &[(Paint, String, [u8; 3])]) -> Option<Option<Paint>> {
    let pal = Palette::of(ui);
    let mut out = None;
    ui.set_min_width(200.0);
    ui.label(RichText::new(tr!("Paint with…")).strong());
    ui.label(RichText::new(tr!("At {x}, {z}", x = info.x, z = info.z)).size(11.0).color(pal.weak));
    ui.label(RichText::new(tr!("The tool that paints the one chosen is taken, ready.")).size(11.0).color(pal.weak));
    ui.add_space(4.0);
    for (what, name, color) in choices {
        let clicked = ui
            .horizontal(|ui| {
                swatch(ui, *color);
                ui.add(egui::Button::new(name.as_str()).frame(false)).clicked()
            })
            .inner;
        if clicked {
            out = Some(Some(*what));
        }
    }
    ui.add_space(4.0);
    if ui.button(tr!("Cancel")).clicked() {
        out = Some(None);
    }
    out
}

/// A coloured square before a name.
pub fn swatch(ui: &mut Ui, color: [u8; 3]) {
    let size = 10.0;
    let (rect, _) = ui.allocate_exact_size(vec2(size, size), egui::Sense::hover());
    ui.painter().rect_filled(rect, theme::TILE_RADIUS / 4, theme::rgb(color));
}

/// The Info panel: the column under the cursor, all it holds, in four
/// parts: where it is, its ground, the layers painted on it, and the
/// measure when there is one (see `measure`); `legend` draws the map's
/// Legend before the measure.
/// `note`: why the column would not show the paint of the tool in hand.
fn decimals_key() -> egui::Id {
    egui::Id::unique("info panel heights with decimals")
}

/// Whether the Info panel shows heights with their decimals (Settings ▸
/// Appearance ▸ Heights with decimals), for the panels drawn after.
pub fn set_decimals(ctx: &egui::Context, on: bool) {
    ctx.data_mut(|d| d.insert_temp(decimals_key(), on));
}

pub fn decimals(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp(decimals_key())).unwrap_or(false)
}

pub fn panel(ui: &mut Ui, info: Option<&ColumnInfo>, reg: &massif_core::registry::Registry, note: Option<&str>, measure: Option<(&crate::measure::Report, bool)>, legend: &mut dyn FnMut(&mut Ui)) {
    use crate::panels::{hint, section};
    use crate::widgets::{row, well};
    let pal = Palette::of(ui);
    let mono = |ui: &mut Ui, text: String| {
        ui.label(RichText::new(text).monospace());
    };
    match info {
        None => {
            section(ui, Icon::Crosshair, tr!("Position"));
            hint(ui, tr!("Hover the map or the 3D view: what is there shows here."));
            hint(ui, tr!("The world's name, seed, size and memory are in File ▸ World Information…"));
        }
        Some(c) => {
            section(ui, Icon::Crosshair, tr!("Position"));
            well(ui, |ui| {
                row(ui, tr!("Coordinates"), |ui| mono(ui, format!("{}, {}", c.x, c.z)));
                row(ui, tr!("Chunk"), |ui| mono(ui, format!("{}, {}", c.x.div_euclid(16), c.z.div_euclid(16))));
                row(ui, tr!("Region"), |ui| mono(ui, format!("{}, {}", c.x.div_euclid(512), c.z.div_euclid(512))));
                if c.levels.len() > 1 {
                    row(ui, tr!("Levels"), |ui| {
                        ui.add(egui::Label::new(c.levels.join(", ")).truncate());
                    });
                }
                if let Some(w) = c.selected {
                    row(ui, tr!("Selection"), |ui| {
                        let text = match w {
                            w if w >= 1.0 => tr!("Selected").to_owned(),
                            w if w > 0.0 => tr!("{value:.0} % selected", value = w * 100.0),
                            _ => tr!("Not selected").to_owned(),
                        };
                        ui.label(text);
                    });
                }
            });
            ui.add_space(6.0);
            section(ui, Icon::Mountain, tr!("Ground"));
            well(ui, |ui| {
                let exact = decimals(ui.ctx()).then_some(c.exact_height).flatten();
                row(ui, tr!("Height"), |ui| {
                    mono(ui, match (exact, c.height) {
                        (Some(h), _) => format!("{h:.3}"),
                        (None, Some(h)) => h.to_string(),
                        (None, None) => "—".to_owned(),
                    })
                });
                if let Some((top, depth)) = c.water {
                    // With decimals, from the water's surface down to the
                    // ground's height as stored.
                    let depth = match exact {
                        Some(h) => format!("{:.3}", top as f32 - h),
                        None => depth.to_string(),
                    };
                    row(ui, tr!("Water"), |ui| {
                        ui.label(tr!("{top}, {depth} deep", top, depth));
                    });
                }
                row(ui, tr!("Terrain"), |ui| match c.terrain {
                    Some(t) => {
                        ui.add(egui::Label::new(crate::i18n::tr_name(&reg.terrain(t).name)).truncate());
                        swatch(ui, reg.terrain(t).color);
                    }
                    None => {
                        ui.label("—");
                    }
                });
                row(ui, tr!("Biome"), |ui| match (c.biome, c.auto_biome) {
                    (Some(b), _) => {
                        ui.add(egui::Label::new(&reg.biome(b).name).truncate());
                    }
                    (None, Some(b)) => {
                        ui.add(egui::Label::new(RichText::new(tr!("{name} (automatic)", name = reg.biome(b).name))).truncate());
                    }
                    (None, None) => {
                        ui.label(tr!("Automatic"));
                    }
                });
            });
            ui.add_space(6.0);
            section(ui, Icon::Layers, tr!("Layers here"));
            if c.layers.is_empty() {
                hint(ui, tr!("No layer is painted here."));
            } else {
                well(ui, |ui| {
                    for l in &c.layers {
                        row(ui, l.kind, |ui| {
                            if let Some(v) = l.intensity {
                                ui.label(RichText::new(format!("{:.0} %", v * 100.0)).color(pal.weak).monospace());
                            }
                            ui.add(egui::Label::new(&l.name).truncate());
                            swatch(ui, l.color);
                        });
                    }
                });
            }
            if let Some(note) = note {
                hint(ui, note);
            }
        }
    }
    legend(ui);
    ui.add_space(6.0);
    section(ui, Icon::RulerDimensionLine, tr!("Measure"));
    match measure {
        Some((r, drawing)) => crate::measure::results(ui, r, drawing),
        None => hint(ui, tr!("Pick the Measure tool (Navigate) to measure a line or an area: its results show here.")),
    }
}

/// What the filters' eyedropper offers at a spot: its coordinates, then
/// each thing there a filter can be on. Returns `Some(Some(what))` once one
/// is picked, `Some(None)` on Cancel.
pub fn pick_popup(ui: &mut Ui, info: &ColumnInfo, choices: &[(Match, String, [u8; 3])], only: bool) -> Option<Option<Match>> {
    let pal = Palette::of(ui);
    let mut out = None;
    ui.set_min_width(200.0);
    ui.label(RichText::new(if only { tr!("Act only on…") } else { tr!("Act everywhere but on…") }).strong());
    ui.label(RichText::new(tr!("At {x}, {z}", x = info.x, z = info.z)).size(11.0).color(pal.weak));
    ui.add_space(4.0);
    if choices.is_empty() {
        ui.label(RichText::new(tr!("Nothing a filter can be on here")).color(pal.weak));
    }
    for (what, name, color) in choices {
        let clicked = ui
            .horizontal(|ui| {
                swatch(ui, *color);
                ui.add(egui::Button::new(name.as_str()).frame(false)).clicked()
            })
            .inner;
        if clicked {
            out = Some(Some(what.clone()));
        }
    }
    ui.add_space(4.0);
    if ui.button(tr!("Cancel")).clicked() {
        out = Some(None);
    }
    out
}

/// What a row of the map's legend stands for. Hovered, its colour stands
/// out on the map (see `MapStyle::solo` and `MapStyle::solo_biome`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LegendKey {
    Terrain(u16),
    Biome(u16),
}

/// A colour of the map's view and what it means.
#[derive(Debug, Clone)]
pub struct LegendRow {
    pub key: LegendKey,
    pub name: String,
    pub color: [u8; 3],
    /// Its part of what the view shows, 0 to 1.
    pub share: f32,
}

/// How many rows the legend lists before "+N more".
pub const LEGEND_ROWS: usize = 12;

/// The most tiles a side the legend reads (see [`legend`]).
const LEGEND_TILES: i32 = 16;

/// The colours the map's `mode` shows in `area` (west, north, east, south,
/// in blocks), each with what it means, the most seen first: the terrains
/// of the Terrain view, the biomes of the Biome view (the automatic ones
/// as the view draws them). Read on a grid of at most about 160 × 160
/// columns, in at most 16 × 16 tiles. `None` for a view whose colours are a scale or the game's own
/// (Height, Slope, Relief, True Colour).
pub fn legend(doc: &crate::doc::Document, mode: crate::map_render::MapMode, area: [f64; 4]) -> Option<Vec<LegendRow>> {
    use crate::map_render::{AutoBiome, MapMode};
    use massif_core::TILE_SIZE;
    if !matches!(mode, MapMode::Terrain | MapMode::Biome) {
        return None;
    }
    let dim = doc.dimension();
    let reg = &doc.world.registry;
    let Some((lo, hi)) = dim.bounds() else {
        return Some(Vec::new());
    };
    let (mx0, mz0) = lo.origin();
    let (mx1, mz1) = (hi.origin().0 + TILE_SIZE - 1, hi.origin().1 + TILE_SIZE - 1);
    let x0 = (area[0].floor() as i32).max(mx0);
    let z0 = (area[1].floor() as i32).max(mz0);
    let x1 = (area[2].ceil() as i32).min(mx1);
    let z1 = (area[3].ceil() as i32).min(mz1);
    if x1 < x0 || z1 < z0 {
        return Some(Vec::new());
    }
    let (t0, t1) = (TilePos::containing(x0, z0), TilePos::containing(x1, z1));
    // Every tile read that is not in memory is decoded (some 30 µs): over
    // a large map, zoomed out, a grid of at most LEGEND_TILES tiles a side
    // spread over the view stands for the rest, each read on a grid of
    // columns of its own. Reading all of them froze the interface for
    // seconds at each zoom on a map of 53,888 × 43,008 blocks.
    let stride = ((t1.x - t0.x + 1).max(t1.z - t0.z + 1) + LEGEND_TILES - 1) / LEGEND_TILES;
    let (step, offset) = if stride > 1 { (TILE_SIZE / 10, stride / 2) } else { (((x1 - x0).max(z1 - z0) / 160 + 1).max(1), 0) };
    // The first column of the grid at or past `from`: one grid across the
    // view, or one in each tile read.
    let first = |start: i32, from: i32| if stride > 1 { from + step / 2 } else { start + (from - start + step - 1).div_euclid(step) * step };
    let auto = AutoBiome::new(reg);
    let sea = doc.world.meta.sea_level as f32;
    let mut counts: std::collections::HashMap<LegendKey, u32> = std::collections::HashMap::new();
    let mut sampler = ColumnSampler::default();
    for tz in (t0.z + offset..=t1.z).step_by(stride as usize) {
        for tx in (t0.x + offset..=t1.x).step_by(stride as usize) {
            let pos = TilePos::new(tx, tz);
            let (ox, oz) = pos.origin();
            let (zs, xs) = (first(z0, oz.max(z0)), first(x0, ox.max(x0)));
            let (ze, xe) = (z1.min(oz + TILE_SIZE - 1), x1.min(ox + TILE_SIZE - 1));
            // No column of the grid in it: not read.
            if zs > ze || xs > xe {
                continue;
            }
            let Some(stack) = TileStack::new(dim, pos, false) else {
                continue;
            };
            let mut z = zs;
            while z <= ze {
                let mut x = xs;
                while x <= xe {
                    let s = sampler.sample(&stack, local_index(x, z));
                    if !s.is_empty() {
                        let key = match mode {
                            MapMode::Biome => LegendKey::Biome(auto.resolve(reg, &s, sea)),
                            _ => LegendKey::Terrain(s.terrain),
                        };
                        *counts.entry(key).or_default() += 1;
                    }
                    x += step;
                }
                z += step;
            }
        }
    }
    let total = counts.values().sum::<u32>().max(1) as f32;
    let mut rows: Vec<LegendRow> = counts
        .into_iter()
        .map(|(key, n)| {
            let (name, color) = match key {
                LegendKey::Terrain(t) => (crate::i18n::tr_name(&reg.terrain(TerrainId(t)).name).to_owned(), reg.terrain(TerrainId(t)).color),
                LegendKey::Biome(b) => (reg.biome(BiomeId(b)).name.clone(), reg.biome(BiomeId(b)).color),
            };
            LegendRow { key, name, color, share: n as f32 / total }
        })
        .collect();
    rows.sort_by(|a, b| b.share.total_cmp(&a.share).then_with(|| a.name.cmp(&b.name)));
    Some(rows)
}

/// The Info panel's Legend: what each colour of the map's view means, of
/// what shows on screen, the most seen first; the one under the cursor
/// marked. Returns the row hovered, to bring out on the map.
pub fn legend_ui(ui: &mut Ui, mode: crate::map_render::MapMode, rows: Option<&[LegendRow]>, here: Option<LegendKey>) -> Option<LegendKey> {
    use crate::panels::{hint, section};
    use crate::widgets::{ROW_H, well};
    let pal = Palette::of(ui);
    section(ui, Icon::Palette, tr!("Legend"));
    let Some(rows) = rows else {
        hint(ui, match mode {
            crate::map_render::MapMode::Height => tr!("Height view: under the sea in blues, low land in greens, then yellow, brown and grey as it rises, white at the top."),
            crate::map_render::MapMode::Slope => tr!("Slope view: flat ground in green, then yellow, orange and red as it steepens, purple for the sheerest cliffs."),
            crate::map_render::MapMode::TrueColour => tr!("True Colour view: the blocks in the colours the game gives them."),
            _ => tr!("The Terrain and Biome views list their colours here."),
        });
        return None;
    };
    if rows.is_empty() {
        hint(ui, tr!("Nothing of the map shows in the view."));
        return None;
    }
    hint(ui, match mode {
        crate::map_render::MapMode::Biome => tr!("The biomes on screen, the most seen first. Hover one to bring it out on the map."),
        _ => tr!("The terrains on screen, the most seen first. Hover one to bring it out on the map."),
    });
    let mut hovered = None;
    well(ui, |ui| {
        let r = theme::frame_radius(ui, theme::GROUP_RADIUS);
        let inset = crate::widgets::ROW_INSET;
        for (i, row) in rows.iter().take(LEGEND_ROWS).enumerate() {
            let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), egui::Sense::hover());
            if i > 0 {
                ui.painter().hline(rect.x_range().expand(12.0), rect.top(), egui::Stroke::new(1.0, pal.border));
            }
            let mark = here == Some(row.key);
            if resp.hovered() {
                hovered = Some(row.key);
            }
            if mark || resp.hovered() {
                let back = rect.expand2(vec2(12.0 - inset, -inset));
                ui.painter().rect_filled(back, theme::nested(r, inset), pal.accent_soft);
            }
            let sw = egui::Rect::from_center_size(egui::pos2(rect.left() + 7.0, rect.center().y), vec2(14.0, 14.0));
            ui.painter().rect_filled(sw, theme::MIN_RADIUS, theme::rgb(row.color));
            ui.painter().rect_stroke(sw, theme::MIN_RADIUS, egui::Stroke::new(1.0, pal.border), egui::StrokeKind::Inside);
            let pct = if row.share >= 0.01 { format!("{:.0} %", row.share * 100.0) } else { "< 1 %".to_owned() };
            let galley = ui.painter().layout_no_wrap(pct, egui::FontId::monospace(11.5), pal.weak);
            let pct_at = egui::pos2(rect.right() - galley.size().x, rect.center().y - galley.size().y / 2.0);
            let name_room = egui::Rect::from_min_max(egui::pos2(sw.right() + 8.0, rect.top()), egui::pos2(pct_at.x - 8.0, rect.bottom()));
            ui.painter().galley(pct_at, galley, pal.weak);
            let mut name = ui.new_child(egui::UiBuilder::new().max_rect(name_room).layout(egui::Layout::left_to_right(egui::Align::Center)));
            let text = RichText::new(&row.name).size(12.5);
            name.add(egui::Label::new(if mark { text.strong() } else { text }).truncate().selectable(false));
        }
        if rows.len() > LEGEND_ROWS {
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW_H), egui::Sense::hover());
            ui.painter().hline(rect.x_range().expand(12.0), rect.top(), egui::Stroke::new(1.0, pal.border));
            let rest: f32 = rows[LEGEND_ROWS..].iter().map(|r| r.share).sum();
            let text = trn!("+{n} more ({value:.0} %)", "+{n} more ({value:.0} %)", n = rows.len() - LEGEND_ROWS, value = rest * 100.0);
            ui.painter().text(egui::pos2(rect.left(), rect.center().y), egui::Align2::LEFT_CENTER, text, egui::FontId::proportional(12.0), pal.weak);
        }
    });
    hovered
}
