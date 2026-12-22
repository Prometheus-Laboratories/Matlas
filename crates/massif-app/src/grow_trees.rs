//! Objects ▸ Grow trees: the dialog of the tree generator. A kind of tree
//! to start from, a few settings, a picture of the tree they grow, then as
//! many variants as asked added to the object layer picked or to a new one.

use crate::theme::{self, Icon, Palette, RichTextExt};
use crate::tools::ToolState;
use crate::widgets::{Field, row, well};
use egui::{RichText, TextureHandle, TextureOptions, Ui, vec2};
use massif_core::objects::{ObjectDef, ObjectLayerDef};
use massif_core::species::{Origin, Recipe, Species};
use massif_core::blockset::BlockSet;
use massif_core::treegen::{Crown, Engine, Form, TreeParams, TreeScale, grow, variants};
use crate::doc::Document;

/// The woods offered, as the game names them.
const WOODS: [&str; 9] = ["oak", "spruce", "birch", "jungle", "acacia", "dark_oak", "mangrove", "cherry", "pale_oak"];
/// The leaves offered.
const LEAVES: [&str; 11] = ["oak", "spruce", "birch", "jungle", "acacia", "dark_oak", "mangrove", "cherry", "pale_oak", "azalea", "flowering_azalea"];

/// Conquest Reforged's blocks for trees: its logs, branches, bark, leaves
/// and needle plates by the part of the tree they make.
pub fn conquest_set() -> &'static BlockSet {
    static SET: std::sync::OnceLock<BlockSet> = std::sync::OnceLock::new();
    SET.get_or_init(|| serde_json::from_str(include_str!("../assets/workshop/conquest_trees.json")).expect("the Conquest Trees block set reads"))
}

/// The woods and the leaves offered with block set `set`: the game's, or
/// the mod's (its own leaves and needles by their ids).
fn offered(set: Option<&BlockSet>) -> (Vec<String>, Vec<String>) {
    match set {
        None => (WOODS.map(str::to_owned).to_vec(), LEAVES.map(str::to_owned).to_vec()),
        Some(s) => {
            let woods = s.woods.keys().filter(|w| !matches!(w.as_str(), "spruce" | "jungle")).cloned().collect();
            let mut leaves: Vec<String> = s.props.keys().filter(|b| b.starts_with("conquest:") && (b.ends_with("_leaves") || b.ends_with("_needles"))).cloned().collect();
            leaves.extend(s.leaves.keys().filter(|l| !l.contains(':')).cloned());
            (woods, leaves)
        }
    }
}

/// The width of a column of settings.
const COLUMN: f32 = 330.0;

/// A tree's picture, and its size in pixels.
type Picture = (TextureHandle, [usize; 2]);

/// What the picture shows: the tree as it grows, before it is laid in
/// blocks, or its blocks of the game or of Conquest Reforged, whatever the
/// species' block set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Shown {
    #[default]
    Procedural,
    Minecraft,
    Conquest,
}

/// The tree in 3D and the next seeds': as models, or (blocks) as pictures.
struct Previews {
    key: String,
    main: std::sync::Arc<crate::tree_view::Model>,
    next: Vec<Next>,
}

#[allow(clippy::large_enum_variant)]
enum Next {
    Model(crate::tree_view::Model),
    Picture(Picture),
}

/// The dialog of Grow trees.
pub struct GrowForm {
    /// The species edited, by its id (see `massif_core::species`).
    pub species: String,
    /// Its name, as shown.
    pub name: String,
    pub params: TreeParams,
    /// The species' settings when it was picked or saved: Reset goes back
    /// to them, and trees grown of them stay of the species.
    base: TreeParams,
    /// The name of a new species to save the settings as.
    pub new_name: String,
    /// What the last save did.
    pub said: Option<String>,
    /// How many variants to add.
    pub count: usize,
    more: bool,
    /// What the picture shows, and how it is turned.
    pub shown: Shown,
    view: crate::tree_view::View,
    /// The tree of this seed and the next ones', and what they were grown
    /// of.
    previews: Option<Previews>,
}

/// What the dialog wants done.
pub enum Choice {
    Keep,
    Close,
    /// Add the trees to the layer picked (`false`) or to a new one.
    Add(bool),
    /// Keep the settings as the species (`None`), or as a new one of this
    /// name: every tree of it in the map grows again.
    Save(Option<String>),
}

impl GrowForm {
    pub fn new() -> Self {
        let oak = massif_core::species::find(&[], "oak").expect("a built-in species");
        let mut form = Self { species: String::new(), name: String::new(), params: oak_params(), base: oak_params(), new_name: String::new(), said: None, count: 6, more: false, shown: Shown::Procedural, view: crate::tree_view::View::default(), previews: None };
        form.pick(&oak);
        form
    }

    /// Edit species `s` (one the generator grows), the seed kept.
    pub fn pick(&mut self, s: &Species) {
        let Recipe::Grown(p) = &s.recipe else { return };
        let seed = self.params.seed;
        self.species = s.id.clone();
        self.name = s.name.clone();
        self.base = p.clone();
        self.params = p.clone();
        if !self.species.is_empty() {
            self.params.seed = seed;
        }
    }

    /// Whether the settings are the species' own (the seed aside).
    pub fn unchanged(&self) -> bool {
        TreeParams { seed: self.base.seed, ..self.params.clone() } == self.base
    }

    /// The settings saved: they are the species' now.
    pub fn saved(&mut self, s: &Species, regrown: usize) {
        self.species = s.id.clone();
        self.name = s.name.clone();
        self.base = self.params.clone();
        self.new_name.clear();
        self.said = Some(trn!("Saved {name}: {n} tree of the map grown again", "Saved {name}: {n} trees of the map grown again", n = regrown, name = crate::i18n::tr_name(&s.name)));
    }

    /// The dialog; `catalogue`, the game's and the mods' blocks, draws the
    /// trees with their textures (without it, in their colours).
    pub fn ui(&mut self, ui: &mut Ui, layer: Option<&str>, catalogue: Option<&massif_assets::Catalogue>) -> Choice {
        let pal = Palette::of(ui);
        let mut choice = Choice::Keep;
        // Wide: two columns of settings, the picture as tall as they are.
        let width = (ui.ctx().content_rect().width() - 96.0).clamp(720.0, 1320.0);
        ui.set_width(width);
        ui.horizontal(|ui| {
            ui.label(RichText::new(theme::glyph(Icon::TreeDeciduous).to_string()).size(17.0).color(pal.accent));
            ui.label(RichText::new(tr!("Grow trees")).size(16.0).bold());
        });
        ui.add(
            egui::Label::new(
                RichText::new(tr!("Trees grown from a few settings: a trunk that flares at its foot, limbs that bend under their weight and turn to the sun, leaves where the twigs end. Each seed grows another tree."))
                    .size(12.0)
                    .color(pal.weak),
            )
            .wrap(),
        );
        ui.add_space(12.0);
        let room = (ui.ctx().content_rect().height() - 290.0).max(160.0);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(2.0 * COLUMN + 24.0);
                egui::ScrollArea::vertical().id_salt("grow trees settings").max_height(room).show(ui, |ui| {
                    ui.horizontal_top(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(COLUMN);
                            self.settings(ui, conquest_loaded(catalogue));
                        });
                        ui.add_space(12.0);
                        ui.vertical(|ui| {
                            ui.set_width(COLUMN);
                            self.more_settings(ui);
                        });
                    });
                });
            });
            ui.add_space(12.0);
            ui.vertical(|ui| self.preview(ui, room, catalogue));
        });
        ui.add_space(10.0);
        ui.label(RichText::new(tr!("Smaller trees for Tree sizes are grown with them. The trees are part of the map; nothing is written to disk.")).size(11.5).color(pal.weak));
        ui.add_space(10.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let n = self.count;
            if ui.add(theme::primary_button(ui, trn!("Add {n} tree to a new layer", "Add {n} trees to a new layer", n = n))).clicked() {
                choice = Choice::Add(true);
            }
            if let Some(name) = layer
                && ui.button(tr!("Add to {name}", name)).clicked()
            {
                choice = Choice::Add(false);
            }
            if ui.button(tr!("Cancel")).clicked() {
                choice = Choice::Close;
            }
            let new_name = self.new_name.trim();
            if !new_name.is_empty() {
                if ui.button(tr!("Save as {name}", name = new_name)).on_hover_text(tr!("Keep these settings as a new species of the map, for the Forest node, Populate and the Packs panel")).clicked() {
                    choice = Choice::Save(Some(new_name.to_owned()));
                }
            } else if ui.add_enabled(!self.unchanged(), egui::Button::new(tr!("Save species"))).on_hover_text(tr!("Keep these settings as this species in the map: every tree of it grows again")).clicked() {
                choice = Choice::Save(None);
            }
            if ui.button(theme::with_icon(Icon::FileBox, &trn!("Export {n} as .schem…", "Export {n} as .schem…", n = n))).on_hover_text(tr!("Each as a Sponge schematic of its own, its anchor the origin: to paste with WorldEdit or bring into another map")).clicked() {
                let (trees, _) = trees(&self.params, &self.name, n);
                let refs: Vec<&ObjectDef> = trees.iter().collect();
                if let Some(said) = crate::object_list::export_schematics(&refs) {
                    ui.ctx().data_mut(|d| d.insert_temp(egui::Id::unique("grow trees schematics said"), said));
                }
            }
        });
        if let Some(said) = &self.said {
            ui.label(RichText::new(said).size(11.5).color(pal.weak));
        }
        if let Some(said) = ui.ctx().data(|d| d.get_temp::<String>(egui::Id::unique("grow trees schematics said"))) {
            ui.label(RichText::new(said).size(11.5).color(pal.weak));
        }
        choice
    }

    fn settings(&mut self, ui: &mut Ui, conquest_loaded: bool) {
        let pal = Palette::of(ui);
        let head = |ui: &mut Ui, name: &str| {
            ui.add_space(4.0);
            ui.label(RichText::new(name).size(11.5).color(pal.weak).medium());
            ui.add_space(2.0);
        };
        head(ui, tr!("Species"));
        well(ui, |ui| {
            row(ui, tr!("Species"), |ui| {
                if let Some(id) = crate::species_ui::picker(ui, "grow trees", &self.species, 190.0, false, true)
                    && let Some(s) = massif_core::species::find(&crate::species_ui::own(ui.ctx()), &id)
                {
                    self.pick(&s);
                    self.said = None;
                }
            });
            row(ui, tr!("New species"), |ui| {
                ui.add(egui::TextEdit::singleline(&mut self.new_name).hint_text(tr!("Name, to save as a new species")).desired_width(190.0));
            });
            let p = &mut self.params;
            row(ui, tr!("Scale"), |ui| {
                let labels: Vec<&str> = TreeScale::ALL.iter().map(|s| tr(s.name())).collect();
                let on: Vec<bool> = TreeScale::ALL.iter().map(|&s| s == p.scale).collect();
                if let Some(k) = crate::widgets::button_group(ui, "grow scale", &labels, &on) {
                    *p = massif_core::species::rescale(p, TreeScale::ALL[k]);
                }
            });
            row(ui, tr!("Block set"), |ui| {
                let conquest = p.block_set.is_some();
                // (Conquest Reforged only with its blocks loaded; a species
                // of them can always go back to the game's.)
                let group = ui.add_enabled_ui(conquest_loaded || conquest, |ui| crate::widgets::button_group(ui, "grow set", &["Minecraft", "Conquest Reforged"], &[!conquest, conquest]));
                group.response.on_disabled_hover_text(tr!("Load Conquest Reforged in File ▸ Game & mods… to grow its trees."));
                if let Some(k) = group.inner {
                    p.block_set = (k == 1).then(|| Box::new(conquest_set().clone()));
                    // (The blocks shown follow.)
                    if self.shown != Shown::Procedural {
                        self.shown = if k == 1 { Shown::Conquest } else { Shown::Minecraft };
                    }
                    // (A wood or leaves the other set does not have: oak's.)
                    let (woods, leaves) = offered(p.block_set.as_deref());
                    if !woods.contains(&p.wood) {
                        p.wood = "oak".into();
                    }
                    if !leaves.contains(&p.leaves) {
                        p.leaves = "oak".into();
                    }
                }
            });
            if p.block_set.is_none() {
                row(ui, tr!("Blocks"), |ui| {
                    if let Some(k) = crate::widgets::button_group(ui, "grow blocks", &[tr!("Survival"), tr!("Detailed")], &[p.survival, !p.survival]) {
                        p.survival = k == 0;
                    }
                });
            }
            // (Growth grows in Conquest Reforged's blocks for now: the
            // game's blocks keep to Rules.)
            if p.block_set.is_none() {
                p.engine = Engine::Rules;
            }
            let engines: &[Engine] = if p.block_set.is_some() { &Engine::ALL } else { &[Engine::Rules] };
            row(ui, tr!("Engine"), |ui| {
                let names: Vec<&str> = engines.iter().map(|e| tr(e.name())).collect();
                let on: Vec<bool> = engines.iter().map(|&e| e == p.engine).collect();
                if let Some(k) = crate::widgets::button_group(ui, "grow engine", &names, &on) {
                    p.engine = engines[k];
                }
            });
            row(ui, tr!("Form"), |ui| {
                let names: Vec<&str> = Form::ALL.iter().map(|f| tr(f.name())).collect();
                let on: Vec<bool> = Form::ALL.iter().map(|&f| f == p.form).collect();
                if let Some(k) = crate::widgets::button_group(ui, "grow form", &names, &on) {
                    p.form = Form::ALL[k];
                }
            });
        });
        if !conquest_loaded {
            ui.label(RichText::new(tr!("Conquest Reforged's trees need the mod's blocks: load it in File ▸ Game & mods….")).size(11.0).color(pal.weak));
        }
        if self.params.block_set.is_none() {
            ui.label(RichText::new(tr!("Growth grows trees in Conquest Reforged's blocks for now; in the game's blocks, trees grow by Rules.")).size(11.0).color(pal.weak));
        }
        if self.params.block_set.is_some() || self.params.engine == Engine::Growth {
            ui.horizontal_wrapped(|ui| {
                crate::layers::experimental(ui);
                ui.label(RichText::new(tr!("Growth grows the limbs branch by branch towards the light; Conquest Reforged lays the mod's logs, branches, bark and needle plates, for maps played with the mod.")).size(11.0).color(pal.weak));
            });
        }
        ui.label(RichText::new(tr!("Game grows the game's sizes, an oak 5 to 8 blocks tall with its leaves within reach; Grand, trees two to four times as tall. Survival keeps to logs and leaves; Detailed adds thin branches of fences, walls and slabs.")).size(11.0).color(pal.weak));
        ui.label(RichText::new(tr!("A species is what the Forest node, Populate, vegetation groups and the Packs panel grow: saving it grows every tree of it in the map again.")).size(11.0).color(pal.weak));
        let p = &mut self.params;
        head(ui, tr!("Shape"));
        well(ui, |ui| {
            row(ui, tr!("Height"), |ui| {
                ui.add(Field::new(&mut p.height, 5.0..=128.0).max_decimals(0).suffix(tr!(" blocks")));
            });
            row(ui, tr!("Trunk width"), |ui| {
                ui.add(Field::new(&mut p.trunk, 1.0..=9.0).max_decimals(1).suffix(tr!(" blocks")));
            });
            row(ui, tr!("Limbs"), |ui| {
                ui.add(Field::new(&mut p.branches, 1..=48));
            });
            row(ui, tr!("Droop"), |ui| {
                ui.add(percent(&mut p.gravity)).on_hover_text(tr!("How much branches bend down under their weight"));
            });
            row(ui, tr!("Reach for the sun"), |ui| {
                ui.add(percent(&mut p.sun)).on_hover_text(tr!("How much branches turn up towards the light"));
            });
        });
        ui.add_space(4.0);
        let crowns: Vec<&str> = Crown::ALL.iter().map(|c| tr(c.name())).collect();
        let on: Vec<bool> = Crown::ALL.iter().map(|&c| c == p.crown).collect();
        if let Some(k) = crate::widgets::button_rows(ui, "grow crown", &crowns, &on) {
            p.crown = Crown::ALL[k];
        }
    }

    /// The leaves, the blocks, the seeds and More settings: the second
    /// column.
    fn more_settings(&mut self, ui: &mut Ui) {
        let pal = Palette::of(ui);
        let head = |ui: &mut Ui, name: &str| {
            ui.add_space(4.0);
            ui.label(RichText::new(name).size(11.5).color(pal.weak).medium());
            ui.add_space(2.0);
        };
        let p = &mut self.params;
        head(ui, tr!("Leaves"));
        well(ui, |ui| {
            row(ui, tr!("Clump size"), |ui| {
                ui.add(Field::new(&mut p.leaf_size, 0.0..=6.0).max_decimals(1).suffix(tr!(" blocks")));
            });
            row(ui, tr!("Fullness"), |ui| {
                ui.add(percent(&mut p.leaf_density)).on_hover_text(tr!("0% for a bare tree"));
            });
            row(ui, tr!("Leaf colour"), |ui| {
                let field = Field::new(&mut p.foliage, -1.0..=1.0).custom_parser(crate::widgets::parse_percent).custom_formatter(|v, _| {
                    let n = (v.abs() * 100.0).round() as i64;
                    if n == 0 {
                        tr!("Its own").to_string()
                    } else if v < 0.0 {
                        tr!("{n}% yellower", n).to_string()
                    } else {
                        tr!("{n}% greener", n).to_string()
                    }
                });
                ui.add(field).on_hover_text(tr!("Some of the leaves of a yellower or a darker kind, in patches: the game's birch or dark oak leaves, the mod's autumn or dark ones"));
            });
            row(ui, tr!("Snow"), |ui| {
                ui.add(percent(&mut p.snow)).on_hover_text(tr!("Layers of snow on the tops of the leaves and limbs"));
            });
        });
        head(ui, tr!("Blocks"));
        let (woods, leaves) = offered(p.block_set.as_deref());
        well(ui, |ui| {
            row(ui, tr!("Wood"), |ui| {
                crate::widgets::combo("grow wood").selected_text(pretty(&p.wood)).width(190.0).show_ui(ui, |ui| {
                    for w in &woods {
                        ui.selectable_value(&mut p.wood, w.clone(), pretty(w));
                    }
                });
            });
            row(ui, tr!("Leaves"), |ui| {
                crate::widgets::combo("grow leaves").selected_text(pretty(&p.leaves)).width(190.0).show_ui(ui, |ui| {
                    egui::ScrollArea::vertical().max_height(320.0).show(ui, |ui| {
                        for l in &leaves {
                            ui.selectable_value(&mut p.leaves, l.clone(), pretty(l));
                        }
                    });
                });
            });
        });
        head(ui, tr!("Variants"));
        well(ui, |ui| {
            row(ui, tr!("Seed"), |ui| {
                crate::widgets::seed(ui, &mut p.seed, 999_999, 120.0);
            });
            row(ui, tr!("Trees"), |ui| {
                ui.add(Field::new(&mut self.count, 1..=32)).on_hover_text(tr!("How many to add, each of its own seed after this one"));
            });
        });
        ui.add_space(4.0);
        crate::widgets::checkbox(ui, &mut self.more, tr!("More settings"));
        if self.more {
            let p = &mut self.params;
            well(ui, |ui| {
                row(ui, tr!("Flare"), |ui| {
                    ui.add(percent(&mut p.flare)).on_hover_text(tr!("How much the trunk widens at its foot"));
                });
                row(ui, tr!("Trunk up to"), |ui| {
                    ui.add(percent(&mut p.trunk_share)).on_hover_text(tr!("How far up the trunk goes before it ends in its limbs"));
                });
                row(ui, tr!("First limb at"), |ui| {
                    ui.add(percent(&mut p.start)).on_hover_text(tr!("Where on the trunk the limbs begin"));
                });
                row(ui, tr!("Branch levels"), |ui| {
                    ui.add(Field::new(&mut p.levels, 1..=4));
                });
                row(ui, tr!("Angle"), |ui| {
                    ui.add(Field::new(&mut p.angle, 5.0..=120.0).max_decimals(0).suffix("°")).on_hover_text(tr!("Between a branch and what it grows from"));
                });
                row(ui, tr!("Limb length"), |ui| {
                    ui.add(percent(&mut p.length)).on_hover_text(tr!("The longest limbs, as a share of the height"));
                });
                row(ui, tr!("Each level"), |ui| {
                    ui.add(percent(&mut p.falloff)).on_hover_text(tr!("Each level of branches as long as this share of the one it grows from"));
                });
                row(ui, tr!("Crooked"), |ui| {
                    ui.add(percent(&mut p.crook));
                });
            });
            if ui.small_button(theme::with_icon(Icon::RotateCcw, tr!("Reset"))).clicked() {
                let seed = p.seed;
                *p = self.base.clone();
                p.seed = seed;
            }
        }
    }

    /// The settings of the tree shown: the blocks of the set picked above
    /// the picture.
    fn shown_params(&self, seed: u64) -> TreeParams {
        let mut q = self.params.clone();
        q.seed = seed;
        match self.shown {
            Shown::Procedural => {}
            Shown::Minecraft => q.block_set = None,
            Shown::Conquest => q.block_set = Some(Box::new(conquest_set().clone())),
        }
        q
    }

    /// The tree of this seed in 3D (a drag turns it, the wheel zooms), and
    /// the next seeds' smaller under it: grown again when the settings
    /// change. Picking one takes its seed.
    fn preview(&mut self, ui: &mut Ui, height: f32, catalogue: Option<&massif_assets::Catalogue>) {
        let pal = Palette::of(ui);
        let width = ui.available_width().max(300.0);
        // (Conquest's blocks shown only when they are loaded: otherwise
        // they would be the game's.)
        let conquest = conquest_loaded(catalogue);
        if !conquest && self.shown == Shown::Conquest {
            self.shown = Shown::Minecraft;
        }
        ui.horizontal(|ui| {
            let names = [tr!("Procedural"), "Minecraft", "Conquest"];
            let all = [Shown::Procedural, Shown::Minecraft, Shown::Conquest];
            let n = if conquest { 3 } else { 2 };
            if let Some(k) = crate::widgets::button_group(ui, "grow shown", &names[..n], &all.map(|s| s == self.shown)[..n]) {
                self.shown = all[k];
            }
        });
        ui.add_space(6.0);
        let key = format!("{:?} {:?} {}", self.params, self.shown, catalogue.is_some());
        if self.previews.as_ref().is_none_or(|p| p.key != key) {
            let ctx = ui.ctx().clone();
            let model = |q: &TreeParams| match self.shown {
                Shown::Procedural => crate::tree_view::plant(&ctx, &massif_core::treegen::plant(q), q.foliage, q.snow),
                _ => crate::tree_view::blocks(&ctx, &grow(q, "preview"), catalogue),
            };
            let shown = self.shown_params(self.params.seed);
            let mut main = model(&shown);
            main.lay_floor(&ctx, catalogue, crate::tree_view::ground_for(&shown.leaves));
            let main = std::sync::Arc::new(main);
            let next = (1..1 + NEXT)
                .map(|k| {
                    let q = self.shown_params(self.params.seed.wrapping_add(k as u64));
                    match (self.shown, catalogue) {
                        // (The next seeds' blocks as pictures: one texture each.)
                        (Shown::Minecraft | Shown::Conquest, Some(cat)) => {
                            let tree = grow(&q, "preview");
                            let across = (tree.size[0] + tree.size[2]) as usize;
                            let image = crate::panels::object_picture_textured(&tree, cat, (800 / across.max(1)).clamp(4, 16));
                            let size = image.size;
                            Next::Picture((ctx.load_texture(format!("grown tree {k}"), image, TextureOptions::LINEAR), size))
                        }
                        _ => Next::Model(model(&q)),
                    }
                })
                .collect();
            self.previews = Some(Previews { key, main, next });
        }
        let Some(previews) = &self.previews else { return };
        let side = (width - 4.0 * (NEXT as f32 - 1.0)) / NEXT as f32;
        let note = 22.0;
        let (rect, response) = ui.allocate_exact_size(vec2(width, (height - side * 1.2 - 10.0 - note - 34.0 - 40.0).max(240.0)), egui::Sense::click_and_drag());
        // (On the backdrop of the 3D views, as the theme has it.)
        ui.painter().rect_filled(rect, theme::TILE_RADIUS, pal.canvas);
        // As the World 3D view: a drag turns it, a right or middle drag (or
        // a drag with Shift) moves it.
        let shift = ui.input(|i| i.modifiers.shift);
        if response.dragged_by(egui::PointerButton::Secondary) || response.dragged_by(egui::PointerButton::Middle) || (shift && response.dragged_by(egui::PointerButton::Primary)) {
            self.view = self.view.panned(response.drag_delta(), rect.height());
        } else if response.dragged_by(egui::PointerButton::Primary) {
            self.view = self.view.dragged(response.drag_delta());
        }
        if response.hovered() {
            let scroll = ui.input_mut(|i| std::mem::take(&mut i.smooth_scroll_delta.y));
            if scroll != 0.0 {
                self.view = self.view.scrolled(scroll);
            }
            ui.ctx().set_cursor_icon(if response.dragged() { egui::CursorIcon::Grabbing } else { egui::CursorIcon::Grab });
        }
        if response.double_clicked() {
            self.view = crate::tree_view::View::default();
        }
        previews.main.paint(&ui.painter().with_clip_rect(rect.shrink(1.0)), rect.shrink(10.0), self.view, true);
        ui.add_space(8.0);
        ui.label(RichText::new(tr!("Other seeds: click one to take it")).size(11.5).color(pal.weak).medium());
        ui.add_space(4.0);
        let mut picked = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            for (k, next) in previews.next.iter().enumerate() {
                let (rect, response) = ui.allocate_exact_size(vec2(side, side * 1.2), egui::Sense::click());
                let seed = self.params.seed.wrapping_add(k as u64 + 1);
                ui.painter().rect_filled(rect, theme::TILE_RADIUS, if response.hovered() { pal.accent_soft } else { pal.header });
                if response.hovered() {
                    ui.painter().rect_stroke(rect, theme::TILE_RADIUS, egui::Stroke::new(1.0, pal.accent), egui::StrokeKind::Inside);
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                ui.painter().text(rect.left_bottom() + vec2(8.0, -6.0), egui::Align2::LEFT_BOTTOM, tr!("Seed {seed}", seed), egui::FontId::proportional(11.0), if response.hovered() { pal.text } else { pal.weak });
                let rect = egui::Rect::from_min_max(rect.min, rect.max - vec2(0.0, 16.0));
                match next {
                    Next::Model(m) => m.paint(&ui.painter().with_clip_rect(rect), rect.shrink(6.0), crate::tree_view::View::default(), false),
                    Next::Picture((texture, [w, h])) => {
                        let fit = ((rect.width() - 12.0) / *w as f32).min((rect.height() - 12.0) / *h as f32);
                        let at = egui::Rect::from_center_size(rect.center(), vec2(*w as f32, *h as f32) * fit);
                        ui.painter().image(texture.id(), at, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
                    }
                }
                if response.clicked() {
                    picked = Some(seed);
                }
            }
        });
        if let Some(seed) = picked {
            self.params.seed = seed;
        }
        ui.add_space(4.0);
        let note = match self.shown {
            Shown::Procedural => tr!("The tree as it grows, before it is laid in blocks. Drag to turn it, right-drag to move it, scroll to zoom."),
            _ => tr!("Its blocks with their own models and textures. Drag to turn it, right-drag to move it, scroll to zoom."),
        };
        ui.label(RichText::new(note).size(11.0).color(pal.weak));
    }
}

/// Whether Conquest Reforged's blocks are loaded (File ▸ Game & mods…):
/// its trees are offered only then.
pub fn conquest_loaded(catalogue: Option<&massif_assets::Catalogue>) -> bool {
    catalogue.is_some_and(|c| c.mods.iter().any(|m| m.namespaces.iter().any(|n| n == "conquest")))
}

/// The built-in oak's settings.
fn oak_params() -> TreeParams {
    massif_core::treegen::TreePreset::Oak.params_at(TreeScale::Game)
}

/// Keep `form`'s settings as its species in the map (or as a new species
/// of name `new`), every tree of it grown again, as one step to undo.
pub fn save(form: &mut GrowForm, new: Option<String>, doc: &mut Document) {
    let mut reg = doc.world.registry.clone();
    let (id, name) = match new {
        Some(name) => (massif_core::species::new_id(&reg.species, &name), name),
        None => (form.species.clone(), form.name.clone()),
    };
    let s = Species { id, name, recipe: Recipe::Grown(TreeParams { seed: form.base.seed, ..form.params.clone() }) };
    let regrown = massif_core::species::save(&mut reg, s.clone());
    doc.history.begin(tr!("Save species"), 0);
    doc.history.set_settings(&mut doc.world, None, Some(reg));
    doc.history.commit();
    doc.mark_changed();
    form.saved(&s, regrown);
}

/// How many of the next seeds' trees are shown under the tree.
const NEXT: usize = 4;

fn tr(s: &'static str) -> &'static str {
    crate::i18n::tr(s)
}

fn percent(v: &mut f32) -> Field<'_> {
    Field::new(v, 0.0..=1.0).custom_formatter(|v, _| format!("{:.0}%", v * 100.0)).custom_parser(crate::widgets::parse_percent)
}

/// `dark_oak` as `Dark oak`.
fn pretty(id: &str) -> String {
    let id = id.rsplit(':').next().unwrap_or(id);
    let s = id.replace('_', " ");
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
}

/// The trees asked for, and their smaller ones for Tree sizes: as many
/// bushes (two fifths of the height) and small trees (two thirds), grown
/// rather than shrunk.
pub fn trees(p: &TreeParams, name: &str, count: usize) -> (Vec<ObjectDef>, Vec<ObjectDef>) {
    let full = variants(p, name, count);
    let half = count.div_ceil(2);
    let small = (0..count)
        .map(|k| {
            let mut q = p.clone();
            q.seed = p.seed.wrapping_add(k as u64);
            let (scale, what) = if k < half { (0.4, "bush") } else { (0.66, "small") };
            q.height = (p.height * scale).max(4.0);
            q.trunk = (p.trunk * scale.sqrt()).max(1.0);
            q.leaf_size = p.leaf_size * scale.sqrt();
            grow(&q, &format!("{name} {} ({what})", k + 1))
        })
        .collect();
    (full, small)
}

/// Add the trees of `form` to the object layer `into` (its number), or to a
/// new layer when `None`; the layer they went to is picked.
pub fn add(form: &GrowForm, into: Option<u16>, doc: &mut Document, tools: &mut ToolState) {
    let name = form.name.as_str();
    let (mut full, mut small) = trees(&form.params, name, form.count);
    // Of the species as it is saved: they grow again when it changes.
    let saved = massif_core::species::find(&doc.world.registry.species, &form.species).is_some_and(|s| s.recipe == Recipe::Grown(TreeParams { seed: form.base.seed, ..form.params.clone() }) || (form.unchanged() && s.recipe == Recipe::Grown(form.base.clone())));
    if saved {
        let half = form.count.div_ceil(2);
        for (k, d) in full.iter_mut().enumerate() {
            d.origin = Some(Box::new(Origin { species: form.species.clone(), variant: k as u16, scale: 1.0, shrink: 1.0, seed: form.params.seed.wrapping_add(k as u64) }));
        }
        for (k, d) in small.iter_mut().enumerate() {
            d.origin = Some(Box::new(Origin { species: form.species.clone(), variant: k as u16, scale: 1.0, shrink: if k < half { 0.4 } else { 0.66 }, seed: form.params.seed.wrapping_add(k as u64) }));
        }
    }
    let reg = &mut doc.world.registry;
    let first = reg.objects.len() as u32;
    let (n_full, n_small) = (full.len() as u32, small.len() as u32);
    reg.objects.extend(full);
    reg.objects.extend(small);
    // The smaller ones only where Tree sizes ask for them.
    let objects: Vec<(u32, u16)> = (first..first + n_full).map(|k| (k, 1)).chain((first + n_full..first + n_full + n_small).map(|k| (k, 0))).collect();
    let layer = into.and_then(|n| n.checked_sub(1)).map(|k| k as usize).filter(|&k| reg.object_layers.get(k).is_some_and(|l| !l.removed));
    let n = match layer {
        Some(k) => {
            reg.object_layers[k].objects.extend(objects);
            k as u16 + 1
        }
        None => {
            let indices: Vec<u32> = objects.iter().map(|o| o.0).collect();
            let mut layer = ObjectLayerDef::new(&format!("{name} (grown)"), &indices, reg);
            layer.objects = objects;
            let reach = (first..first + n_full).map(|k| reg.objects[k as usize].reach()).max().unwrap_or(2);
            layer.spacing = ((reach as f32 * 1.3) as u16 + 2).clamp(3, 256);
            layer.density = 0.75;
            let leaves = if form.params.leaf_density > 0.0 { format!("minecraft:{}_leaves", form.params.leaves) } else { format!("minecraft:{}_log", form.params.wood) };
            layer.color = massif_core::objects::guess_color(&leaves);
            reg.add_object_layer(layer)
        }
    };
    tools.object_layer = n;
    tools.objects_note = Some(trn!("Grew {n} tree", "Grew {n} trees", n = form.count));
    doc.mark_changed();
}
