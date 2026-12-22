//! Cards: the rich tooltips of the tools and the brushes, as in the user's
//! WorldPainter fork. A card shows a little looping animation of what a tool
//! does — or the land a brush raises, slowly turning — then its name and
//! shortcut, what it does, what the mouse and the keys do with it, and a
//! remark.
//!
//! The animations are worked out from scratch for each frame from the time
//! in their loop, on a little patch of land drawn like the map; the relief of
//! a brush is a shaded mesh rasterised in software. Both only run while their
//! card shows.

use crate::theme::{Palette, RichTextExt};
use crate::tools::Tool;
use egui::{Color32, ColorImage, Pos2, Rect, RichText, Sense, Shape, Stroke, StrokeKind, TextureHandle, TextureOptions, Ui, pos2, vec2};
use massif_core::Brush;

/// The width of a card's contents and the size of its picture, in points.
const WIDTH: f32 = 276.0;
const PREVIEW: egui::Vec2 = egui::Vec2::new(276.0, 140.0);
/// The length of an animation's loop, in seconds.
const LOOP: f64 = 4.2;

/// What a card shows above its text.
pub enum Preview<'a> {
    Demo(Demo),
    /// The land a brush raises, turning from side to side.
    Relief { key: String, brush: &'a Brush },
}

pub struct Card<'a> {
    pub title: String,
    pub shortcut: Option<String>,
    pub body: &'a str,
    /// A gesture (`Drag`, `Right-click`…) and what it does.
    pub actions: Vec<(&'a str, &'a str)>,
    pub tip: Option<&'a str>,
    pub preview: Option<Preview<'a>>,
    /// A word beside the title, in the accent ("New").
    pub badge: Option<&'a str>,
    /// What WorldPainter calls it, under the title.
    pub worldpainter: Option<&'a str>,
}

/// Show `card` as the tooltip of `response`, while it is hovered.
pub fn attach<'a>(response: egui::Response, card: impl FnOnce() -> Card<'a>) -> egui::Response {
    response.on_hover_ui(|ui| show(ui, &card()))
}

/// The card of a tool.
pub fn tool(response: egui::Response, tool: Tool) -> egui::Response {
    attach(response, || tool_card(tool))
}

/// The card of a brush: its land, turning.
pub fn brush(response: egui::Response, name: &str, key: &str, brush: Option<&Brush>) -> egui::Response {
    match brush {
        Some(brush) => attach(response, || Card {
            title: name.to_owned(),
            shortcut: None,
            body: tr!("The picture shows the land this brush raises. When painting, it paints most where the land is highest."),
            actions: vec![
                (tr!("Scroll"), tr!("On the map: change its size")),
                (tr!("Alt+scroll"), tr!("On the map: turn it")),
                ("[  ]", tr!("Turn it by steps")),
            ],
            tip: None,
            preview: Some(Preview::Relief { key: key.to_owned(), brush }),
            badge: None,
            worldpainter: None,
        }),
        None => response.on_hover_text(name),
    }
}

/// The time in the loop of the card showing now, from 0 to 1: from the
/// start each time a card appears.
fn loop_time(ui: &Ui) -> f64 {
    let id = egui::Id::unique("card loop");
    let now = ui.input(|i| i.time);
    let frame = ui.ctx().cumulative_frame_nr();
    let (start, last) = ui.ctx().data(|d| d.get_temp::<(f64, u64)>(id)).unwrap_or((now, 0));
    let start = if frame > last + 2 { now } else { start };
    ui.ctx().data_mut(|d| d.insert_temp(id, (start, frame)));
    ((now - start) % LOOP) / LOOP
}

/// A texture kept from frame to frame, its image replaced each time.
fn texture(ui: &Ui, name: &str, image: ColorImage, filter: TextureOptions) -> TextureHandle {
    let id = egui::Id::unique(("card texture", name));
    match ui.ctx().data(|d| d.get_temp::<TextureHandle>(id)) {
        Some(mut t) => {
            t.set(image, filter);
            t
        }
        None => {
            let t = ui.ctx().load_texture(format!("card {name}"), image, filter);
            ui.ctx().data_mut(|d| d.insert_temp(id, t.clone()));
            t
        }
    }
}

/// A gesture or a key, in a little box.
fn chip(ui: &mut Ui, text: &str, pal: &Palette) {
    let subtle = crate::theme::mix(pal.panel, pal.text, 0.1);
    egui::Frame::new()
        .fill(subtle)
        .stroke(Stroke::new(1.0, pal.border))
        .corner_radius(crate::theme::MIN_RADIUS)
        .inner_margin(egui::Margin::symmetric(5, 1))
        .show(ui, |ui| ui.label(RichText::new(text).size(11.5).color(pal.text)));
}

pub(crate) fn show(ui: &mut Ui, card: &Card) {
    let pal = Palette::of(ui);
    ui.set_width(WIDTH);
    ui.spacing_mut().item_spacing.y = 4.0;
    if let Some(preview) = &card.preview {
        let (rect, _) = ui.allocate_exact_size(PREVIEW, Sense::hover());
        // Reduce motion (Settings ▸ Accessibility): one still frame, the
        // tool's work done.
        let still = crate::theme::reduce_motion(ui.ctx());
        let t = if still { STILL } else { loop_time(ui) };
        match preview {
            Preview::Demo(demo) => demo.paint(ui, rect, t),
            Preview::Relief { key, brush } => relief::paint(ui, rect, key, brush, t),
        }
        ui.painter().rect_stroke(rect, 3, Stroke::new(1.0, pal.border), StrokeKind::Inside);
        if !still {
            ui.ctx().request_repaint();
        }
        ui.add_space(6.0);
    }
    ui.horizontal(|ui| {
        ui.label(RichText::new(&card.title).bold().size(14.0).color(pal.text));
        if let Some(badge) = card.badge {
            ui.label(RichText::new(badge).size(11.0).strong().color(pal.accent));
        }
        if let Some(key) = &card.shortcut {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| chip(ui, key, &pal));
        }
    });
    if let Some(wp) = card.worldpainter {
        ui.label(RichText::new(tr!("In WorldPainter: {wp}", wp)).size(11.5).color(pal.weak));
    }
    ui.label(RichText::new(card.body).size(12.5).color(pal.text));
    if !card.actions.is_empty() {
        ui.add_space(4.0);
        egui::Grid::new(egui::Id::unique(("card actions", &card.title))).num_columns(2).spacing([8.0, 5.0]).show(ui, |ui| {
            for (gesture, what) in &card.actions {
                chip(ui, gesture, &pal);
                ui.label(RichText::new(*what).size(12.5).color(pal.text));
                ui.end_row();
            }
        });
    }
    if let Some(tip) = card.tip {
        ui.add_space(4.0);
        ui.label(RichText::new(tip).size(11.5).color(pal.weak));
    }
}

/// What each tool's card says, and its animation.
pub fn tool_card(tool: Tool) -> Card<'static> {
    let title = crate::i18n::tr_name(tool.label()).to_owned();
    let shortcut = tool.shortcut_text();
    let card = |body: &'static str, actions: Vec<(&'static str, &'static str)>, tip: Option<&'static str>, demo: Option<Demo>| Card {
        title: title.clone(),
        shortcut: shortcut.clone(),
        body,
        actions,
        tip,
        preview: demo.map(Preview::Demo),
        badge: Tool::NEW.contains(&tool).then_some(tr!("New")),
        worldpainter: tool.worldpainter(),
    };
    match tool {
        Tool::Raise => card(
            tr!("Raises or lowers the land under the brush."),
            vec![(tr!("Drag"), tr!("Raise the land")), (tr!("Right-drag"), tr!("Lower the land"))],
            Some(tr!("The brush sets the shape, its intensity the speed.")),
            Some(Demo::Raise),
        ),
        Tool::Smooth => card(tr!("Softens rough or jagged land without changing its overall shape."), vec![(tr!("Drag"), tr!("Smooth the land"))], None, Some(Demo::Smooth)),
        Tool::Flatten => card(
            tr!("Levels the land to a single height."),
            vec![(tr!("Drag"), tr!("Level to the height where you started"))],
            Some(tr!("For building sites, fields and roads.")),
            Some(Demo::Flatten),
        ),
        Tool::SetHeight => card(
            tr!("Raises or digs the land to the height you set."),
            vec![(tr!("Drag"), tr!("Bring the land to the height")), (tr!("Alt+click"), tr!("Pick the height on the map"))],
            None,
            Some(Demo::SetHeight),
        ),
        Tool::Roughen => card(
            tr!("Roughens the land: rocks, ruts and bumps."),
            vec![(tr!("Drag"), tr!("Roughen the land")), (tr!("Right-drag"), tr!("Make it smoother"))],
            None,
            Some(Demo::Roughen),
        ),
        Tool::Road => card(
            tr!("Lays out a road: graded into the land, its sides eased, its surface painted, bridged over water."),
            vec![
                (tr!("Click"), tr!("Add a point")),
                (tr!("Drag"), tr!("Move a point, or the road to add one")),
                (tr!("Right-click"), tr!("Take a point off")),
                (tr!("Enter"), tr!("Build it")),
            ],
            Some(tr!("Its width, banks, steepest slope and surface are in its settings.")),
            Some(Demo::Road),
        ),
        Tool::PaintTerrain => card(
            tr!("Paints a terrain: the blocks on top of the ground."),
            vec![(tr!("Drag"), tr!("Paint")), (tr!("Right-drag"), tr!("Back to the map's terrain"))],
            Some(tr!("Pick it in Terrain or Blocks, or Alt-click it on the map. Noise mixes several.")),
            Some(Demo::Paint),
        ),
        Tool::Gradient => card(
            tr!("Blends two terrains over their edge: rock, then a rim, then grass, instead of a hard line."),
            vec![(tr!("Drag over an edge"), tr!("Lay the gradient across it")), (tr!("Right-drag"), tr!("The gradient the other way round"))],
            Some(tr!("Build gradients in its editor: terrains in bands, a hard cut, noise or blobs between them.")),
            Some(Demo::Paint),
        ),
        Tool::PaintBiome => card(
            tr!("Paints a biome: the colours of grass and water, the weather, what lives there."),
            vec![(tr!("Drag"), tr!("Paint")), (tr!("Right-drag"), tr!("Back to automatic"))],
            None,
            Some(Demo::Biome),
        ),
        Tool::Cover => card(
            tr!("Grows grass, flowers, snow — or any blocks — over the ground."),
            vec![(tr!("Drag"), tr!("Grow it")), (tr!("Right-drag"), tr!("Take it off"))],
            Some(tr!("Each plant grows where the world's seed puts it, on soil if the cover asks.")),
            Some(Demo::Cover),
        ),
        Tool::Objects => card(
            tr!("Stands objects — trees, rocks, ruins — where you paint."),
            vec![(tr!("Drag"), tr!("Paint where they stand")), (tr!("Right-drag"), tr!("Take them off"))],
            Some(tr!("Import .schem, .schematic, .bp, .litematic or .nbt files in its settings.")),
            Some(Demo::Objects),
        ),
        Tool::Stream => card(
            tr!("Paints streams, brooks and ponds: their bed cut into the land, deeper the wider they are, their water never higher than their banks."),
            vec![(tr!("Drag"), tr!("Paint a stream")), (tr!("Right-drag"), tr!("Rub it out, the land as it was"))],
            Some(tr!("Each stream's profile is a brush of its own: its depth, its water's height, partial blocks on its bed and banks.")),
            Some(Demo::River),
        ),
        Tool::Pockets => card(
            tr!("Lays pockets of other blocks in the rock under the ground, as WorldPainter's underground pockets: gravel, clay, a mod's stone."),
            vec![(tr!("Drag"), tr!("Lay pockets")), (tr!("Right-drag"), tr!("Rub them out"))],
            Some(tr!("They take their share of the rock between their heights, never the strata of the ground.")),
            Some(Demo::Pockets),
        ),
        Tool::Slabs => card(
            tr!("Paints where Smooth terrain builds the top of the land in partial blocks (layers, slabs, stairs) or where it leaves whole blocks, whatever the map's setting; or a slab of your choice."),
            vec![(tr!("Drag"), tr!("Paint it")), (tr!("Right-drag"), tr!("Back to the map's setting"))],
            Some(tr!("Edit ▸ Smooth terrain… turns it on for the whole map and sets each terrain's pieces.")),
            Some(Demo::Slabs),
        ),
        Tool::Caves => card(
            tr!("Paints where a cave layer carves its caves, as the game's since 1.18: chambers with pillars, winding tunnels, noodles, ravines, and lakes of water and lava at their own levels."),
            vec![(tr!("Drag"), tr!("Paint caves")), (tr!("Right-drag"), tr!("No caves there"))],
            Some(tr!("Each layer's settings change its caves wherever it is painted. Edit ▸ Whole map ▸ Caves paints one over the map or the selection.")),
            Some(Demo::Caves),
        ),
        Tool::CaveBiome => card(
            tr!("Paints a biome at some heights only: between two heights (lush caves, dripstone caves, the deep dark, their caves decorated as the game does), or above the ground, following it (a forest in the tree tops over a desert). Any biome of the Biomes panel."),
            vec![(tr!("Drag"), tr!("Paint the biome")), (tr!("Right-drag"), tr!("Rub it out"))],
            Some(tr!("The game keeps a biome every 4 blocks in each direction: so does the painting.")),
            Some(Demo::CaveBiome),
        ),
        Tool::Layer => card(
            tr!("Shows the map cut at a height, block by block, and edits that layer: dig, fill with a block, pour water or lava, paint a cave biome, on the layer alone or on the layers around it."),
            vec![(tr!("Drag"), tr!("Edit the layer")), (tr!("Right-drag"), tr!("Fill back with rock")), (tr!("PageUp, PageDown"), tr!("A layer up or down"))],
            Some(tr!("Caves made by a terrain graph show on the layer too: what you change here stays when the graph is applied again.")),
            Some(Demo::CaveBiome),
        ),
        Tool::Village => card(
            tr!("Fills the selection with a village: a square in each district, roads that follow the land, buildings along them with their doors to the road, walls if you want them."),
            vec![(tr!("Click"), tr!("Fill the selection"))],
            Some(tr!("Its themes: the game's villages, or a builder's pack of schematics.")),
            Some(Demo::Village),
        ),
        Tool::Structure => card(
            tr!("Places one of the game's structures where you click: a village, an Ancient City with its warden, Trial Chambers, a shipwreck — read from your own game, assembled as the game assembles them."),
            vec![(tr!("Click"), tr!("Place it")), (tr!("Right-click"), tr!("Take it away"))],
            Some(tr!("Its chests keep their loot tables, its spawners their mobs, its villages their villagers.")),
            Some(Demo::Structure),
        ),
        Tool::VillagePlan => card(
            tr!("Draws a village on the map — a rectangle or a free outline — then its districts inside it. Tool Settings lists the village's districts and buildings, and fills it with buildings."),
            vec![(tr!("Drag"), tr!("Draw a village or a district")), (tr!("Click"), tr!("Select a village")), (tr!("Delete"), tr!("Delete it"))],
            Some(tr!("A preview of 1.6: the buildings' blocks are placeholders until Architecture Packs come.")),
            Some(Demo::Village),
        ),
        Tool::BuildingPlace => card(
            tr!("Places a building with a click, its footprint shown under the pointer: one type, or a random type of a list. Or draws a wall along a line."),
            vec![(tr!("Click"), tr!("Place it")), (tr!("R"), tr!("Turn it")), (tr!("Enter"), tr!("End a wall"))],
            Some(tr!("A building placed inside a village joins it, and its district.")),
            Some(Demo::Building),
        ),
        Tool::Selection => card(
            tr!("Selects buildings, walls, districts and villages. The transform box moves them, its corners spread them, its round handle turns them."),
            vec![(tr!("Click"), tr!("Select")), (tr!("Shift-click"), tr!("Add to the selection")), (tr!("Drag"), tr!("A box, or move")), (tr!("R"), tr!("Turn")), (tr!("Delete"), tr!("Delete"))],
            Some(tr!("Copy and paste work over the map; each change is one step to undo.")),
            Some(Demo::Select),
        ),
        Tool::Building => card(
            tr!("Changes one building of a village placed from a pack: moves it, turns it, takes it away, swaps it for another of the pack or draws it again. The village keeps each change when it is built again."),
            vec![(tr!("Click"), tr!("Select a building")), (tr!("Drag"), tr!("Move it")), (tr!("R"), tr!("Turn it")), (tr!("Delete"), tr!("Take it away"))],
            Some(tr!("A building moved off its road gets a path to its door.")),
            Some(Demo::Building),
        ),
        Tool::Combined => card(
            tr!("Paints several layers at once, as WorldPainter's combined layers: a forest's terrain, biome, ground cover and trees in one stroke."),
            vec![(tr!("Drag"), tr!("Paint them all")), (tr!("Right-drag"), tr!("Rub them out"))],
            Some(tr!("Each goes to its slot of the blocks, over its share, as its own tool paints it.")),
            Some(Demo::Combined),
        ),
        Tool::TreeSize => card(
            tr!("Marks where bushes, small, medium or large trees grow. Paint a species over it: each spot takes that species' objects of the size marked."),
            vec![(tr!("Drag"), tr!("Mark a size")), (tr!("Right-drag"), tr!("Any size"))],
            Some(tr!("A layer's objects are split by height into four sizes, a quarter each.")),
            Some(Demo::TreeSize),
        ),
        Tool::Annotate => card(
            tr!("Marks the map in colour, as WorldPainter's annotations: where a town goes, a road, a river to dig."),
            vec![(tr!("Drag"), tr!("Mark")), (tr!("Right-drag"), tr!("Rub out"))],
            Some(tr!("Annotations show on the map only: the export leaves them out.")),
            Some(Demo::Annotate),
        ),
        Tool::AutoPaint => card(
            tr!("Paints what the land calls for: rock on cliffs, sand on shores, grass elsewhere."),
            vec![(tr!("Hover"), tr!("See what would change")), (tr!("Drag"), tr!("Paint it"))],
            Some(tr!("Rules… sets the terrains of each biome.")),
            Some(Demo::AutoPaint),
        ),
        Tool::AutoBiome => card(
            tr!("Sets the biome the land calls for: beaches, forests, peaks…"),
            vec![(tr!("Hover"), tr!("See what would change")), (tr!("Drag"), tr!("Set it"))],
            Some(tr!("Rules… sets the biome of each kind of land.")),
            Some(Demo::AutoBiome),
        ),
        Tool::Eyedropper => card(
            tr!("Picks what is under the cursor to paint with it: its terrain, its biome or a layer, as WorldPainter's. The tool that paints the one chosen is taken."),
            vec![(tr!("Click"), tr!("Choose what to paint with")), (tr!("Shift+Click"), tr!("Terrain, biome, layers, height and water at once"))],
            None,
            Some(Demo::Eyedropper),
        ),
        Tool::Flood => card(
            tr!("Fills low ground with water as far as it is enclosed: lakes and seas."),
            vec![
                (tr!("Click"), tr!("Fill the hollow clicked")),
                (tr!("Click on water"), tr!("Raise it a block")),
                (tr!("Right-click"), tr!("Lower it a block")),
                (tr!("Shift+right-click"), tr!("Drain it")),
                (tr!("Hold"), tr!("Repeat, a block at a time")),
            ],
            None,
            Some(Demo::Flood),
        ),
        Tool::Water => card(
            tr!("Lays water under the brush, up to the water height chosen in Tool Settings."),
            vec![(tr!("Drag"), tr!("Lay water")), (tr!("Right-drag"), tr!("Take it off"))],
            Some(tr!("Where I start: as high as where each stroke starts. Sea level or Fixed: up to that level, ground at or above it staying dry.")),
            Some(Demo::Water),
        ),
        Tool::River => card(
            tr!("Lays out a river from its source: the water finds its way down the valleys."),
            vec![
                (tr!("Click"), tr!("Its source, then where it ends")),
                (tr!("Drag"), tr!("Guide it through a point")),
                (tr!("Right-click"), tr!("Take a point off")),
                (tr!("Enter"), tr!("Dig it")),
            ],
            Some(tr!("Its width, depth and banks are in its settings.")),
            Some(Demo::River),
        ),
        Tool::StampSlab => card(
            tr!("Adds rock to the level you edit: floating islands, arches, overhangs."),
            vec![(tr!("Drag"), tr!("Add rock")), (tr!("Right-drag"), tr!("Erase it"))],
            Some(tr!("Choose its thickness and how high it floats in the settings.")),
            Some(Demo::Slab),
        ),
        Tool::EraseSlab => card(tr!("Erases rock of the level you edit."), vec![(tr!("Drag"), tr!("Erase")), (tr!("Right-drag"), tr!("Add rock"))], None, Some(Demo::EraseSlab)),
        Tool::Build | Tool::Dig => card(
            tr!("Adds matter in 3D where you point, laid along the slope."),
            vec![(tr!("Drag"), tr!("Add matter")), (tr!("Right-drag"), tr!("Dig")), (tr!("Shift+drag"), tr!("Move the view")), (tr!("Alt+scroll"), tr!("Brush size"))],
            None,
            Some(Demo::Raise),
        ),
        Tool::Smooth3d => card(tr!("Rounds off in 3D: edges, hollows, overhangs."), vec![(tr!("Drag"), tr!("Smooth"))], None, Some(Demo::Smooth)),
        Tool::SelectRect | Tool::SelectEllipse | Tool::SelectLasso => card(
            tr!("Marks the part of the map the other tools change: brushes, fills and the whole-map filters act only inside it, fading along a feathered edge."),
            vec![
                (tr!("Drag"), tr!("A new selection")),
                (if cfg!(target_os = "macos") { tr!("Shift or ⌘+drag") } else { tr!("Shift or Ctrl+drag") }, tr!("Add to it")),
                (tr!("Alt+drag"), tr!("Take out of it")),
                (tr!("Shift+Alt+drag"), tr!("Keep what both hold")),
                (tr!("Right-click · Esc"), tr!("Clear the selection")),
            ],
            Some(tr!("⌘D deselects, ⌘A selects the whole map, ⇧⌘I inverts.")),
            Some(Demo::Select),
        ),
        Tool::SelectBrush => card(
            tr!("Paints the part of the map the other tools change, with the brush: its soft edge feathers the selection."),
            vec![(tr!("Drag"), tr!("Add to the selection")), (tr!("Right-drag"), tr!("Take out of it")), (tr!("Alt+drag"), tr!("Take out of it")), (tr!("Esc"), tr!("Clear the selection"))],
            Some(tr!("⌘D deselects, ⌘A selects the whole map, ⇧⌘I inverts.")),
            Some(Demo::Select),
        ),
        Tool::Measure => card(
            tr!("Measures the map: a line's length, heights and slopes, with the land's profile; an area's size, volume and what covers it. A block is a metre."),
            vec![(tr!("Drag"), tr!("Measure a line, or an area in Area")), (tr!("Click"), tr!("Add a point")), (tr!("Double-click"), tr!("End it (Enter)")), (tr!("Right-click"), tr!("Clear it (Esc)"))],
            Some(tr!("The results are in the Info panel. Keep on screen leaves the measure with the other tools.")),
            Some(Demo::Measure),
        ),
        Tool::TravelRange => card(
            tr!("Shows how far players get in a time: rings around the pointer, each a time and a way of going (walking, a horse, a boat, an elytra…), in a straight line over flat ground."),
            vec![(tr!("Click"), tr!("Pin the rings here")), (tr!("Right-click"), tr!("Unpin them (Esc)"))],
            Some(tr!("Tool Settings sets the rings: a time in minutes or Minecraft days (20 minutes each) and a way of going.")),
            Some(Demo::TravelRange),
        ),
        Tool::Spawn => card(
            tr!("Sets where players appear in the world, as WorldPainter's Spawn tool: on the ground of the column clicked, over the water if there is some."),
            vec![(tr!("Click"), tr!("Set the spawn point here")), (tr!("Drag the marker"), tr!("Move it")), (tr!("Right-click"), tr!("Set spawn here, from the menu"))],
            Some(tr!("In the Overworld. Undo takes it back. File ▸ World Information shows and sets its numbers.")),
            Some(Demo::Spawn),
        ),
        Tool::Pan => card(tr!("Moves the map."), vec![(tr!("Drag"), tr!("Move the map")), (tr!("Middle-drag"), tr!("Move it with any tool")), (tr!("Space+drag"), tr!("The same"))], None, Some(Demo::Pan)),
    }
}

// ------------------------------------------------------------ animations --

/// The size of the patch of land of an animation, in cells.
const W: usize = 128;
const H: usize = 64;
/// Dabs along a stroke.
const SAMPLES: usize = 48;
/// The moment of the loop shown still (Reduce motion): the action done, the
/// cursor gone, before the fade.
const STILL: f64 = ACTION + 0.08;
/// The action takes this share of the loop; then its result is held.
const ACTION: f64 = 0.78;

/// A little looping animation of what a tool does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Demo {
    Raise,
    Smooth,
    Flatten,
    SetHeight,
    Roughen,
    Paint,
    Biome,
    Cover,
    Objects,
    Annotate,
    TreeSize,
    Slabs,
    Pockets,
    Caves,
    CaveBiome,
    Combined,
    AutoPaint,
    AutoBiome,
    Eyedropper,
    Flood,
    Water,
    River,
    Road,
    Slab,
    EraseSlab,
    Select,
    Pan,
    Measure,
    TravelRange,
    Spawn,
    Structure,
    Building,
    Village,
}

fn smooth_step(edge0: f64, edge1: f64, x: f64) -> f64 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The path of a brush stroke: a gentle wave across the patch.
fn sweep(s: f64) -> (f64, f64) {
    (16.0 + (W as f64 - 32.0) * s, H as f64 / 2.0 + (s * std::f64::consts::PI * 2.2).sin() * 11.0)
}

fn hash(i: usize) -> f64 {
    let mut h = (i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    h ^= h >> 27;
    (h >> 40) as f64 / (1u64 << 24) as f64
}

const GRASS: u8 = 0;
const SAND: u8 = 1;
const STONE: u8 = 2;
const COLOURS: [[u8; 3]; 3] = [[0x5f, 0x9e, 0x3a], [0xe2, 0xd3, 0x9a], [0x8a, 0x8a, 0x8a]];
const ACCENT: Color32 = Color32::from_rgb(0xf9, 0x73, 0x16);

/// The land of an animation: a height and a terrain per cell, water, and
/// what lies over it.
struct Scene {
    heights: Vec<f32>,
    terrain: Vec<u8>,
    water: f32,
    lava: bool,
    /// Cells where the water was taken off, or laid.
    dry: Option<Vec<bool>>,
    wet: Option<Vec<bool>>,
    /// A colour laid over cells (biomes), and spots of colour (plants).
    tint: Vec<Option<[u8; 3]>>,
    spots: Vec<Option<[u8; 3]>>,
    /// Rock of a level over the land: how much of it a cell has (0 to 1).
    slab: Option<Vec<f32>>,
    /// Points clicked, trees standing (x, y, how grown), the swatch of a
    /// picked terrain, the river laid out.
    markers: Vec<(f64, f64)>,
    trees: Vec<(f64, f64, f64)>,
    swatch: Option<u8>,
}

impl Scene {
    fn new() -> Self {
        let mut heights = vec![0.0f32; W * H];
        for y in 0..H {
            for x in 0..W {
                let (fx, fy) = (x as f64, y as f64);
                heights[y * W + x] = (64.0 + 1.5 * (fx * 0.11 + 1.0).sin() * (fy * 0.15).cos() + (fx * 0.05 + fy * 0.07).sin() * 1.5) as f32;
            }
        }
        Self {
            heights,
            terrain: vec![GRASS; W * H],
            water: f32::NEG_INFINITY,
            lava: false,
            dry: None,
            wet: None,
            tint: vec![None; W * H],
            spots: vec![None; W * H],
            slab: None,
            markers: Vec::new(),
            trees: Vec::new(),
            swatch: None,
        }
    }

    fn near(cx: f64, cy: f64, radius: f64, mut f: impl FnMut(usize, f64)) {
        let (x1, x2) = ((cx - radius).floor().max(0.0) as usize, ((cx + radius).ceil() as usize).min(W - 1));
        let (y1, y2) = ((cy - radius).floor().max(0.0) as usize, ((cy + radius).ceil() as usize).min(H - 1));
        for y in y1..=y2 {
            for x in x1..=x2 {
                let d = ((x as f64 - cx).powi(2) + (y as f64 - cy).powi(2)).sqrt();
                if d <= radius {
                    f(y * W + x, d);
                }
            }
        }
    }

    fn bump(&mut self, cx: f64, cy: f64, radius: f64, amount: f64) {
        let h = &mut self.heights;
        Self::near(cx, cy, radius * 1.6, |i, d| h[i] += (amount * (-d * d / (radius * radius * 0.5)).exp()) as f32);
    }

    fn plateau(weight: &mut [f32], cx: f64, cy: f64, radius: f64) {
        Self::near(cx, cy, radius, |i, d| weight[i] = weight[i].max(smooth_step(radius, radius * 0.6, d) as f32));
    }

    fn add_hills(&mut self, amplitude: f64) {
        for y in 0..H {
            for x in 0..W {
                let (fx, fy) = (x as f64, y as f64);
                self.heights[y * W + x] += (amplitude * (0.5 + 0.5 * (fx * 0.13 + 0.7).sin() * (fy * 0.19 + 0.3).sin()) + amplitude * 0.4 * (fx * 0.31 + fy * 0.23).sin()) as f32;
            }
        }
    }

    fn add_basin(&mut self) {
        for y in 0..H {
            for x in 0..W {
                let d = (((x as f64 - W as f64 / 2.0) / 46.0).powi(2) + ((y as f64 - H as f64 / 2.0) / 22.0).powi(2)).sqrt();
                self.heights[y * W + x] = (54.0 + 16.0 * smooth_step(0.2, 1.1, d) + (x as f64 * 0.3 + y as f64 * 0.2).sin()) as f32;
            }
        }
    }

    fn blurred(&self, radius: isize) -> Vec<f32> {
        let mut out = vec![0.0; W * H];
        for y in 0..H as isize {
            for x in 0..W as isize {
                let (mut sum, mut count) = (0.0, 0.0);
                for dy in -radius..=radius {
                    for dx in -radius..=radius {
                        let (nx, ny) = (x + dx, y + dy);
                        if nx >= 0 && ny >= 0 && nx < W as isize && ny < H as isize {
                            sum += self.heights[ny as usize * W + nx as usize];
                            count += 1.0;
                        }
                    }
                }
                out[y as usize * W + x as usize] = sum / count;
            }
        }
        out
    }

    /// The land as the map draws it: lit, its contours, water.
    fn render(&self) -> ColorImage {
        let mut pixels = Vec::with_capacity(W * H);
        let mix = |a: [f32; 3], b: [u8; 3], t: f32| [0, 1, 2].map(|k| a[k] + (b[k] as f32 - a[k]) * t);
        for y in 0..H {
            for x in 0..W {
                let i = y * W + x;
                let h = self.heights[i];
                let at = |x: usize, y: usize| self.heights[y * W + x];
                let (west, east) = (at(x.saturating_sub(1), y), at((x + 1).min(W - 1), y));
                let (north, south) = (at(x, y.saturating_sub(1)), at(x, (y + 1).min(H - 1)));
                let mut shade = (1.0 + (east - west + south - north) * 0.09).clamp(0.45, 1.5);
                let mut c = COLOURS[self.terrain[i] as usize].map(|v| v as f32);
                if let Some(t) = self.tint[i] {
                    c = mix(c, t, 0.45);
                }
                if let Some(s) = self.spots[i] {
                    c = s.map(|v| v as f32);
                }
                // A level's rock over the land, with its shadow beside it.
                if let Some(slab) = &self.slab {
                    let k = slab[i];
                    let shadow = slab[y.saturating_sub(2) * W + x.saturating_sub(2)];
                    if k > 0.0 {
                        c = mix(c, [176, 172, 164], k);
                        shade = 1.0 + 0.25 * k;
                    } else if shadow > 0.0 {
                        shade *= 1.0 - 0.45 * shadow;
                    }
                }
                let flooded = self.water > h && self.dry.as_ref().is_none_or(|d| !d[i]) && self.wet.as_ref().is_none_or(|w| w[i]);
                if flooded {
                    let depth = ((self.water - h) / 10.0).min(1.0);
                    c = if self.lava { mix(c, [0xe8, 0x60, 0x1c], 0.95) } else { mix(c, [0x2f, 0x6f, 0xd8], 0.55 + 0.4 * depth) };
                    shade = 1.0;
                }
                let mut rgb = c.map(|v| (v * shade).min(255.0));
                // Contour lines, as on the map.
                let low = west.min(east).min(north.min(south));
                if !flooded && (h / 4.0).floor() > (low / 4.0).floor() {
                    rgb = rgb.map(|v| v * 0.75);
                }
                pixels.push(Color32::from_rgb(rgb[0] as u8, rgb[1] as u8, rgb[2] as u8));
            }
        }
        ColorImage::new([W, H], pixels)
    }
}

impl Demo {
    /// Apply the tool up to a point of its action. Returns the cursor —
    /// where, its radius in cells, whether it clicks — if one shows.
    fn act(self, s: &mut Scene, progress: f64) -> Option<(f64, f64, f64, bool)> {
        let steps = (progress * SAMPLES as f64).round() as usize;
        let stroke = |radius: f64| {
            let (x, y) = sweep(progress);
            Some((x, y, radius, false))
        };
        match self {
            Demo::Raise => {
                for k in 0..steps {
                    let (x, y) = sweep(k as f64 / SAMPLES as f64);
                    s.bump(x, y, 9.0, 2.4);
                }
                stroke(9.0)
            }
            Demo::Flatten | Demo::SetHeight => {
                s.add_hills(9.0);
                let mut weight = vec![0.0; W * H];
                for k in 0..steps {
                    let (x, y) = sweep(k as f64 / SAMPLES as f64);
                    Scene::plateau(&mut weight, x, y, 10.0);
                }
                let target = if self == Demo::Flatten { 66.0 } else { 74.0 };
                for (h, w) in s.heights.iter_mut().zip(&weight) {
                    *h += (target - *h) * w;
                }
                stroke(10.0)
            }
            Demo::Smooth | Demo::Roughen => {
                if self == Demo::Smooth {
                    for (i, h) in s.heights.iter_mut().enumerate() {
                        *h += ((hash(i) - 0.5) * 4.0 + (hash(i / 3 + 7919) - 0.5) * 4.0) as f32;
                    }
                }
                let mut weight = vec![0.0; W * H];
                for k in 0..steps {
                    let (x, y) = sweep(k as f64 / SAMPLES as f64);
                    Scene::plateau(&mut weight, x, y, 11.0);
                }
                let blurred = s.blurred(3);
                for (i, h) in s.heights.iter_mut().enumerate() {
                    let target = if self == Demo::Smooth { blurred[i] } else { *h + ((hash(i) - 0.5) * 6.0 + (hash(i / 2 + 31) - 0.5) * 5.0) as f32 };
                    *h += (target - *h) * weight[i];
                }
                stroke(11.0)
            }
            Demo::Paint => {
                for k in 0..steps {
                    let (x, y) = sweep(k as f64 / SAMPLES as f64);
                    let t = &mut s.terrain;
                    Scene::near(x, y, 7.0, |i, _| t[i] = SAND);
                }
                stroke(7.0)
            }
            Demo::Biome => {
                for k in 0..steps {
                    let (x, y) = sweep(k as f64 / SAMPLES as f64);
                    let t = &mut s.tint;
                    Scene::near(x, y, 9.0, |i, _| t[i] = Some([214, 190, 96]));
                }
                stroke(9.0)
            }
            Demo::Pockets => {
                // Blobs of gravel come up where the brush goes, as a cut
                // through the rock would show them.
                for k in 0..steps {
                    let (x, y) = sweep(k as f64 / SAMPLES as f64);
                    let t = &mut s.tint;
                    Scene::near(x, y, 9.0, |i, _| {
                        if hash(i * 5 + 1) < 0.45 {
                            t[i] = Some([136, 128, 120]);
                        }
                    });
                }
                stroke(9.0)
            }
            Demo::Caves => {
                // Dark winding hollows open in the rock where the brush
                // goes, as a cut through it would show them.
                for k in 0..steps {
                    let (x, y) = sweep(k as f64 / SAMPLES as f64);
                    let t = &mut s.tint;
                    Scene::near(x, y, 9.0, |i, _| {
                        let (px, py) = ((i % W) as f64, (i / W) as f64);
                        if ((px * 0.35).sin() * 4.0 - (py - H as f64 / 2.0)).abs() < 2.6 || hash(i * 7 + 3) < 0.12 {
                            t[i] = Some([44, 40, 52]);
                        }
                    });
                }
                stroke(9.0)
            }
            Demo::CaveBiome => {
                // Moss and dripleaves over the rock of a cave where the
                // brush goes.
                for k in 0..steps {
                    let (x, y) = sweep(k as f64 / SAMPLES as f64);
                    let t = &mut s.tint;
                    Scene::near(x, y, 9.0, |i, _| {
                        t[i] = Some(if hash(i * 3 + 11) < 0.3 { [88, 150, 58] } else { [62, 112, 44] });
                    });
                }
                stroke(9.0)
            }
            Demo::Slabs => {
                // Terraced land; where the brush goes, a pale half step at
                // the foot of each terrace.
                s.add_hills(2.0);
                for k in 0..steps {
                    let (x, y) = sweep(k as f64 / SAMPLES as f64);
                    let t = &mut s.tint;
                    Scene::near(x, y, 9.0, |i, _| {
                        if (i % W).is_multiple_of(6) {
                            t[i] = Some([196, 196, 190]);
                        }
                    });
                }
                stroke(9.0)
            }
            Demo::TreeSize => {
                // Bands of sizes, then trees grown to them.
                s.add_hills(3.0);
                for k in 0..steps {
                    let (x, y) = sweep(k as f64 / SAMPLES as f64);
                    let t = &mut s.tint;
                    Scene::near(x, y, 8.0, |i, _| t[i] = Some(if (i % W) < W / 2 { [126, 190, 82] } else { [24, 84, 52] }));
                }
                for (n, x) in [16.0, 30.0, 44.0, 58.0, 72.0].into_iter().enumerate() {
                    let grown = smooth_step(0.0, 1.0, steps as f64 / SAMPLES as f64 * 1.4 - n as f64 * 0.12);
                    if grown > 0.0 {
                        s.trees.push((x, H as f64 / 2.0, grown * (0.45 + 0.13 * n as f64)));
                    }
                }
                stroke(8.0)
            }
            Demo::Annotate => {
                // A red line drawn over the land, as a pen would.
                for k in 0..steps {
                    let (x, y) = sweep(k as f64 / SAMPLES as f64);
                    let t = &mut s.tint;
                    Scene::near(x, y, 3.5, |i, _| t[i] = Some([214, 52, 44]));
                }
                stroke(3.5)
            }
            Demo::Cover => {
                const FLOWERS: [[u8; 3]; 5] = [[236, 206, 52], [200, 44, 38], [238, 238, 230], [72, 112, 222], [178, 112, 212]];
                for k in 0..steps {
                    let (x, y) = sweep(k as f64 / SAMPLES as f64);
                    let spots = &mut s.spots;
                    Scene::near(x, y, 9.0, |i, _| {
                        if hash(i * 7 + 3) < 0.3 {
                            spots[i] = Some(FLOWERS[(hash(i * 13) * 5.0) as usize % 5]);
                        }
                    });
                }
                stroke(9.0)
            }
            Demo::Combined => {
                // A forest at once: its floor tinted, plants, trees.
                let painted: Vec<(f64, f64)> = (0..steps).map(|k| sweep(k as f64 / SAMPLES as f64)).collect();
                for &(x, y) in &painted {
                    let (t, spots) = (&mut s.tint, &mut s.spots);
                    Scene::near(x, y, 9.0, |i, _| {
                        t[i] = Some([96, 132, 62]);
                        if hash(i * 7 + 3) < 0.2 {
                            spots[i] = Some([140, 176, 74]);
                        }
                    });
                }
                for gy in 0..H / 9 + 1 {
                    for gx in 0..W / 9 + 1 {
                        let cell = gy * 31 + gx;
                        let (x, y) = (gx as f64 * 9.0 + 2.0 + hash(cell) * 5.0, gy as f64 * 9.0 + 2.0 + hash(cell + 999) * 5.0);
                        if let Some(k) = painted.iter().position(|&(px, py)| (px - x).hypot(py - y) < 7.0) {
                            let age = (steps - k) as f64 / 8.0;
                            s.trees.push((x, y, smooth_step(0.0, 1.0, age)));
                        }
                    }
                }
                stroke(9.0)
            }
            Demo::Objects => {
                // Trees stand on a grid of squares, as they grow where painted.
                s.add_hills(3.0);
                let painted: Vec<(f64, f64)> = (0..steps).map(|k| sweep(k as f64 / SAMPLES as f64)).collect();
                for gy in 0..H / 9 + 1 {
                    for gx in 0..W / 9 + 1 {
                        let cell = gy * 31 + gx;
                        let (x, y) = (gx as f64 * 9.0 + 2.0 + hash(cell) * 5.0, gy as f64 * 9.0 + 2.0 + hash(cell + 999) * 5.0);
                        if let Some(k) = painted.iter().position(|&(px, py)| (px - x).hypot(py - y) < 10.0) {
                            let age = (steps - k) as f64 / 8.0;
                            s.trees.push((x, y, smooth_step(0.0, 1.0, age)));
                        }
                    }
                }
                stroke(10.0)
            }
            Demo::AutoPaint | Demo::AutoBiome => {
                s.add_basin();
                s.add_hills(4.0);
                s.water = 61.0;
                let mut done = vec![false; W * H];
                for k in 0..steps {
                    let (x, y) = sweep(k as f64 / SAMPLES as f64);
                    Scene::near(x, y, 10.0, |i, _| done[i] = true);
                }
                for (i, _) in done.iter().enumerate().filter(|d| *d.1) {
                    let (x, y) = (i % W, i / W);
                    let h = s.heights[i];
                    let slope = (s.heights[y * W + (x + 1).min(W - 1)] - s.heights[y * W + x.saturating_sub(1)]).abs()
                        + (s.heights[(y + 1).min(H - 1) * W + x] - s.heights[y.saturating_sub(1) * W + x]).abs();
                    if self == Demo::AutoPaint {
                        s.terrain[i] = if h < s.water + 2.0 { SAND } else if slope > 3.2 { STONE } else { GRASS };
                    } else {
                        s.tint[i] = Some(if h < s.water + 2.0 { [236, 214, 140] } else if h > 70.0 { [240, 244, 248] } else { [40, 120, 50] });
                    }
                }
                stroke(10.0)
            }
            Demo::Eyedropper => {
                for y in 18..42 {
                    for x in 70..104 {
                        if ((x as f64 - 87.0) / 17.0).hypot((y as f64 - 30.0) / 12.0) < 1.0 {
                            s.terrain[y * W + x] = SAND;
                        }
                    }
                }
                s.swatch = Some(if progress > 0.6 { SAND } else { GRASS });
                let m = smooth_step(0.0, 0.55, progress);
                Some((20.0 + (87.0 - 20.0) * m, 44.0 + (30.0 - 44.0) * m, 2.0, progress > 0.55 && progress < 0.7))
            }
            Demo::Flood => {
                s.add_basin();
                let rise = smooth_step(0.15, 1.0, progress);
                s.water = (54.0 + 12.0 * rise) as f32;
                (progress < 0.3).then_some((64.0, 30.0, 2.0, true))
            }
            Demo::Water => {
                s.add_basin();
                s.water = 66.0;
                let mut wet = vec![false; W * H];
                for k in 0..steps {
                    let (x, y) = sweep(k as f64 / SAMPLES as f64);
                    Scene::near(x, y, 9.0, |i, _| wet[i] = true);
                }
                s.wet = Some(wet);
                stroke(9.0)
            }
            Demo::River => {
                s.add_hills(7.0);
                let points = [(10.0, 14.0), (44.0, 36.0), (80.0, 24.0), (118.0, 46.0)];
                let clicked = ((progress / 0.12).floor() as usize + 1).min(points.len());
                s.markers = points[..clicked].to_vec();
                let dig = smooth_step(0.5, 0.95, progress);
                if dig > 0.0 {
                    let total: f64 = points.windows(2).map(|p| (p[1].0 - p[0].0).hypot(p[1].1 - p[0].1)).sum();
                    let mut left = total * dig;
                    for p in points.windows(2) {
                        let len = (p[1].0 - p[0].0).hypot(p[1].1 - p[0].1);
                        let part = (left / len).min(1.0);
                        let mut t = 0.0;
                        while t <= part && left > 0.0 {
                            let (x, y) = (p[0].0 + (p[1].0 - p[0].0) * t, p[0].1 + (p[1].1 - p[0].1) * t);
                            let width = 2.0 + 2.5 * (x / W as f64);
                            let (h, wet) = (&mut s.heights, s.wet.get_or_insert_with(|| vec![false; W * H]));
                            Scene::near(x, y, width + 3.0, |i, d| {
                                h[i] = h[i].min(60.0 + (d / (width + 3.0) * 8.0) as f32);
                                if d <= width {
                                    wet[i] = true;
                                }
                            });
                            t += 0.5 / len;
                        }
                        left -= len;
                    }
                    s.water = 63.0;
                }
                let last = points[clicked - 1];
                (progress < 0.5).then_some((last.0, last.1, 2.0, (progress / 0.12) % 1.0 < 0.3))
            }
            Demo::Structure => {
                // A click, then the land levelled and the building rising on
                // it: its walls, its roof.
                s.add_hills(5.0);
                let (cx, cy) = (64.0, 32.0);
                s.markers = vec![(cx, cy)];
                let rise = smooth_step(0.3, 0.9, progress) as f32;
                if rise > 0.0 {
                    let floor = s.heights[32 * W + 64];
                    let (heights, terrain) = (&mut s.heights, &mut s.terrain);
                    for y in 18..46 {
                        for x in 44..84 {
                            let i = y * W + x;
                            let wall = x == 44 || x == 83 || y == 18 || y == 45 || x == 64;
                            let target = floor + if wall { 6.0 } else { 3.0 };
                            heights[i] += (target - heights[i]) * rise;
                            terrain[i] = if wall { STONE } else { SAND };
                        }
                    }
                }
                (progress < 0.35).then_some((cx, cy, 2.0, progress % 0.35 < 0.12))
            }
            Demo::Building => {
                // A street of houses; one clicked, dragged back from the
                // road, then a path from its door to the road.
                s.add_hills(3.0);
                let terrain = &mut s.terrain;
                for x in 6..122 {
                    for y in 29..32 {
                        terrain[y * W + x] = SAND;
                    }
                }
                let moved = smooth_step(0.25, 0.7, progress);
                let (x0, y0) = (54.0 + 14.0 * moved, 34.0 + 14.0 * moved);
                let lots = [(14.0, 18.0), (34.0, 18.0), (78.0, 18.0), (98.0, 18.0), (14.0, 34.0), (34.0, 34.0), (98.0, 34.0), (x0, y0)];
                for &(lx, ly) in &lots {
                    let (lx, ly) = (lx as usize, ly as usize);
                    let floor = s.heights[(ly + 3) * W + lx + 4];
                    for y in ly..ly + 8 {
                        for x in lx..lx + 10 {
                            let i = y * W + x;
                            s.heights[i] = floor + 3.0;
                            s.terrain[i] = STONE;
                        }
                    }
                }
                // The path, once it stands in its new place.
                let path = smooth_step(0.75, 0.95, progress);
                if path > 0.0 {
                    let door = x0 as usize + 5;
                    let top = y0 as usize;
                    let reach = ((top - 32) as f64 * path) as usize;
                    for y in top - reach..top {
                        s.terrain[y * W + door] = SAND;
                    }
                }
                s.markers = vec![(x0 + 5.0, y0 + 4.0)];
                (progress < 0.72).then_some((x0 + 5.0, y0 + 4.0, 2.0, progress < 0.08 || (0.25..0.7).contains(&progress)))
            }
            Demo::Village => {
                // The selection, then its roads, then its houses along them.
                s.add_hills(4.0);
                s.markers = vec![(10.0, 6.0), (118.0, 6.0), (118.0, 58.0), (10.0, 58.0)];
                let roads = smooth_step(0.15, 0.5, progress);
                let houses = smooth_step(0.45, 0.95, progress);
                let terrain = &mut s.terrain;
                for x in 10..((10.0 + 108.0 * roads) as usize).min(118) {
                    for y in 30..33 {
                        terrain[y * W + x] = SAND;
                    }
                }
                for y in 6..((6.0 + 52.0 * roads) as usize).min(58) {
                    for x in 62..65 {
                        terrain[y * W + x] = SAND;
                    }
                }
                let lots = [(18, 20), (34, 20), (78, 20), (96, 20), (18, 36), (40, 36), (80, 36), (100, 36), (50, 8), (70, 48)];
                let shown = (houses * lots.len() as f64).round() as usize;
                for &(x0, y0) in &lots[..shown] {
                    let floor = s.heights[(y0 + 3) * W + x0 + 4];
                    for y in y0..y0 + 7 {
                        for x in x0..x0 + 9 {
                            let i = y * W + x;
                            s.heights[i] = floor + 3.0;
                            s.terrain[i] = STONE;
                        }
                    }
                }
                None
            }
            Demo::Road => {
                s.add_hills(9.0);
                let points = [(8.0, 40.0), (46.0, 18.0), (84.0, 44.0), (120.0, 22.0)];
                let clicked = ((progress / 0.12).floor() as usize + 1).min(points.len());
                s.markers = points[..clicked].to_vec();
                let build = smooth_step(0.5, 0.95, progress);
                if build > 0.0 {
                    // Graded: level across, climbing gently from one end to
                    // the other; paved; its banks eased into the land.
                    let total: f64 = points.windows(2).map(|p| (p[1].0 - p[0].0).hypot(p[1].1 - p[0].1)).sum();
                    let (start, end) = (s.heights[40 * W + 8] as f64, s.heights[22 * W + 120] as f64);
                    let (mut left, mut walked) = (total * build, 0.0);
                    let before = s.heights.clone();
                    for p in points.windows(2) {
                        let len = (p[1].0 - p[0].0).hypot(p[1].1 - p[0].1);
                        let part = (left / len).min(1.0);
                        let mut t = 0.0;
                        while t <= part && left > 0.0 {
                            let (x, y) = (p[0].0 + (p[1].0 - p[0].0) * t, p[0].1 + (p[1].1 - p[0].1) * t);
                            let road = (start + (end - start) * (walked + t * len) / total) as f32;
                            let (h, terrain) = (&mut s.heights, &mut s.terrain);
                            Scene::near(x, y, 7.0, |i, d| {
                                let u = smooth_step(3.0, 7.0, d) as f32;
                                h[i] = road + (before[i] - road) * u;
                                if d <= 3.0 {
                                    terrain[i] = SAND;
                                }
                            });
                            t += 0.5 / len;
                        }
                        walked += len;
                        left -= len;
                    }
                }
                let last = points[clicked - 1];
                (progress < 0.5).then_some((last.0, last.1, 2.0, (progress / 0.12) % 1.0 < 0.3))
            }
            Demo::Slab | Demo::EraseSlab => {
                s.add_hills(4.0);
                let mut slab = vec![0.0f32; W * H];
                if self == Demo::EraseSlab {
                    for y in 10..54 {
                        for x in 14..114 {
                            slab[y * W + x] = 1.0;
                        }
                    }
                }
                for k in 0..steps {
                    let (x, y) = sweep(k as f64 / SAMPLES as f64);
                    let value = if self == Demo::Slab { 1.0 } else { 0.0 };
                    Scene::near(x, y, 9.0, |i, _| slab[i] = value);
                }
                s.slab = Some(slab);
                stroke(9.0)
            }
            Demo::Select => {
                // A rectangle drawn, its dashed outline; a raise across its
                // edge lifts only what is inside.
                s.add_hills(6.0);
                let grow = smooth_step(0.0, 0.45, progress);
                let (x0, y0) = (26.0, 14.0);
                let (x1, y1) = (x0 + (92.0 - x0) * grow, y0 + (48.0 - y0) * grow);
                let inside = |x: f64, y: f64| x >= x0 && x < x1 && y >= y0 && y < y1;
                let lift = smooth_step(0.55, 1.0, progress);
                for y in 0..H {
                    for x in 0..W {
                        let (fx, fy) = (x as f64, y as f64);
                        let i = y * W + x;
                        if !inside(fx, fy) {
                            continue;
                        }
                        let d = (fx - 92.0).hypot(fy - 31.0);
                        s.heights[i] += (lift * 9.0 * (-d * d / 200.0).exp()) as f32;
                        let edge = !(inside(fx - 1.0, fy) && inside(fx + 1.0, fy) && inside(fx, fy - 1.0) && inside(fx, fy + 1.0));
                        if edge && (x + y) % 4 < 2 {
                            s.tint[i] = Some([250, 250, 250]);
                        }
                    }
                }
                if progress < 0.5 { Some((x1, y1, 2.0, true)) } else { Some((92.0, 31.0, 14.0, progress < 0.95)) }
            }
            Demo::Measure => {
                // A line dragged across the hills, a dot at each end.
                s.add_hills(8.0);
                let grow = smooth_step(0.05, 0.85, progress);
                let (x0, y0) = (18.0, 46.0);
                let (x1, y1) = (x0 + (104.0 - x0) * grow, y0 + (16.0 - y0) * grow);
                let n = ((x1 - x0).hypot(y1 - y0).ceil() as usize).max(1);
                for k in 0..=n {
                    let t = k as f64 / n as f64;
                    let (x, y) = (x0 + (x1 - x0) * t, y0 + (y1 - y0) * t);
                    Scene::near(x, y, 0.8, |i, _| s.tint[i] = Some([250, 120, 40]));
                }
                s.markers = vec![(x0, y0), (x1, y1)];
                Some((x1, y1, 2.0, progress < 0.9))
            }
            Demo::TravelRange => {
                // Two rings round the cursor going over the hills; a
                // click, and they stay.
                s.add_hills(8.0);
                let go = smooth_step(0.05, 0.6, progress);
                let c = (36.0 + 52.0 * go, 36.0 - 6.0 * go);
                for r in [11.0, 22.0] {
                    for k in 0..120 {
                        let a = k as f64 / 120.0 * std::f64::consts::TAU;
                        Scene::near(c.0 + r * a.cos(), c.1 + r * a.sin(), 0.7, |i, _| s.tint[i] = Some([250, 120, 40]));
                    }
                }
                s.markers = vec![c];
                Some((c.0, c.1, 2.0, (0.6..0.7).contains(&progress)))
            }
            Demo::Spawn => {
                // The pin where the spawn was, the cursor going to the
                // hill top; a click, and the pin is there.
                s.add_hills(8.0);
                let go = smooth_step(0.05, 0.55, progress);
                let (from, to) = ((30.0, 44.0), (88.0, 22.0));
                let at = if progress < 0.6 { from } else { to };
                Scene::near(at.0, at.1, 2.6, |i, _| s.tint[i] = Some([250, 120, 40]));
                s.markers = vec![at];
                let (x, y) = (from.0 + (to.0 - from.0) * go, from.1 + (to.1 - from.1) * go - 8.0 * (1.0 - go));
                Some((x, y, 2.0, (0.55..0.65).contains(&progress)))
            }
            Demo::Pan => {
                // The land slides under the hand.
                let shift = 30.0 * smooth_step(0.1, 0.9, progress);
                let mut moved = Scene::new();
                moved.add_hills(8.0);
                for y in 0..H {
                    for x in 0..W {
                        let from = (x as f64 + shift) as usize;
                        s.heights[y * W + x] = moved.heights[y * W + from.min(W - 1)];
                        if (from as f64 * 0.05 + y as f64 * 0.09).sin() > 0.85 {
                            s.terrain[y * W + x] = SAND;
                        }
                    }
                }
                Some((84.0 - shift, 32.0, 2.0, progress < 0.92))
            }
        }
    }

    /// Draw the frame at `t` (0 to 1 in the loop) into `rect`.
    pub fn paint(self, ui: &Ui, rect: Rect, t: f64) {
        let mut scene = Scene::new();
        let progress = (t / ACTION).min(1.0);
        let cursor = self.act(&mut scene, progress);
        let image = scene.render();
        let texture = texture(ui, "demo", image, TextureOptions::LINEAR);
        let painter = ui.painter_at(rect);
        painter.image(texture.id(), rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        let (sx, sy) = (rect.width() / W as f32, rect.height() / H as f32);
        let at = |x: f64, y: f64| pos2(rect.left() + x as f32 * sx, rect.top() + y as f32 * sy);
        // Trees from above: a shadow, a round crown.
        for &(x, y, grown) in &scene.trees {
            let r = (3.2 * grown) as f32 * sx;
            if r > 0.5 {
                painter.circle_filled(at(x, y) + vec2(1.5, 1.5), r, Color32::from_black_alpha(90));
                painter.circle_filled(at(x, y), r, Color32::from_rgb(52, 104, 40));
                painter.circle_filled(at(x, y) - vec2(r * 0.25, r * 0.25), r * 0.55, Color32::from_rgb(72, 132, 52));
            }
        }
        for &(x, y) in &scene.markers {
            painter.circle(at(x, y), 4.0, ACCENT, Stroke::new(1.5, Color32::WHITE));
        }
        if let Some(sw) = scene.swatch {
            let r = Rect::from_min_size(pos2(rect.right() - 34.0, rect.top() + 8.0), vec2(26.0, 26.0));
            painter.rect_filled(r, 8, Color32::from_black_alpha(120));
            let c = COLOURS[sw as usize];
            painter.rect_filled(r.shrink(3.0), 6, Color32::from_rgb(c[0], c[1], c[2]));
        }
        if let Some((x, y, radius, clicking)) = cursor
            && t < ACTION + 0.08
        {
            draw_cursor(&painter, at(x, y), radius as f32 * sx, clicking);
        }
        // Fade in at the start of the loop, out at its end.
        let fade = smooth_step(0.06, 0.0, t).max(smooth_step(0.94, 1.0, t));
        if fade > 0.0 {
            painter.rect_filled(rect, 0, Color32::from_rgba_unmultiplied(0x0f, 0x11, 0x15, (fade * 255.0).round() as u8));
        }
    }
}

/// The brush's circle and an arrow pointer, with a dot while it clicks.
fn draw_cursor(painter: &egui::Painter, p: Pos2, radius: f32, clicking: bool) {
    if radius > 3.0 {
        painter.circle_stroke(p, radius, Stroke::new(1.5, Color32::from_white_alpha(210)));
        painter.circle_stroke(p, radius + 1.5, Stroke::new(1.0, Color32::from_black_alpha(90)));
    }
    if clicking {
        painter.circle_filled(p, 7.0, Color32::from_rgba_unmultiplied(ACCENT.r(), ACCENT.g(), ACCENT.b(), 160));
    }
    let arrow: Vec<Pos2> = [(0.0, 0.0), (0.0, 15.0), (4.0, 11.0), (7.0, 17.0), (9.0, 16.0), (6.0, 10.0), (11.0, 10.0)].iter().map(|&(x, y)| p + vec2(x, y)).collect();
    painter.add(Shape::convex_polygon(vec![arrow[0], arrow[1], arrow[2], arrow[5], arrow[6]], Color32::WHITE, Stroke::NONE));
    painter.add(Shape::convex_polygon(vec![arrow[2], arrow[3], arrow[4], arrow[5]], Color32::WHITE, Stroke::NONE));
    painter.add(Shape::closed_line(arrow, Stroke::new(1.0, Color32::BLACK)));
}

// --------------------------------------------------------------- reliefs --

mod relief {
    use super::*;

    const GRID: usize = 128;
    const VERTICES: usize = GRID + 1;
    const BACKGROUND: [u8; 3] = [0x18, 0x18, 0x1b];
    const RELIEF: f32 = 0.42;
    const BASE: f32 = 0.16;
    const TILT: f32 = 0.5;
    const LIGHT: [f64; 3] = [-0.25, 0.55, 0.8];
    const DEPTH_PER_GROUND: f32 = 0.866;
    const DEPTH_PER_HEIGHT: f32 = 0.577;
    const CONTOURS: f32 = 9.0;
    const LINE_WIDTH: f32 = 0.9;
    const SURFACE: [f32; 3] = [240.0, 239.0, 234.0];
    const SIDE: [f32; 3] = [143.0, 138.0, 128.0];

    /// The land of a brush, worked out once: its heights (0 to 1), the
    /// light each point gets, and how far it reaches up and down on screen.
    #[derive(Clone)]
    pub struct Land {
        heights: Vec<f32>,
        lights: Vec<f32>,
        up: f32,
        down: f32,
    }

    fn blur(values: &[f32], passes: usize) -> Vec<f32> {
        let mut from = values.to_vec();
        let mut to = vec![0.0; from.len()];
        for _ in 0..passes {
            for y in 0..VERTICES {
                for x in 0..VERTICES {
                    let mut sum = 0.0;
                    for dy in -1i32..=1 {
                        let row = (y as i32 + dy).clamp(0, GRID as i32) as usize * VERTICES;
                        for dx in -1i32..=1 {
                            sum += from[row + (x as i32 + dx).clamp(0, GRID as i32) as usize];
                        }
                    }
                    to[y * VERTICES + x] = sum / 9.0;
                }
            }
            std::mem::swap(&mut from, &mut to);
        }
        from
    }

    pub fn land(brush: &Brush) -> Land {
        let mut b = brush.clone();
        b.radius = GRID as f32 / 2.0;
        let mut land = vec![0.0f32; VERTICES * VERTICES];
        let mut max = 0.0f32;
        for y in 0..VERTICES {
            for x in 0..VERTICES {
                let v = b.weight(x as f32 - GRID as f32 / 2.0, y as f32 - GRID as f32 / 2.0);
                land[y * VERTICES + x] = v;
                max = max.max(v);
            }
        }
        if max > 0.0 {
            land.iter_mut().for_each(|v| *v /= max);
        }
        // Images have 256 levels only, which would show as terraces.
        let smooth = blur(&land, 2);
        // Lower than its surroundings: darker; higher: brighter.
        let around = blur(&smooth, 10);
        let length = (LIGHT[0] * LIGHT[0] + LIGHT[1] * LIGHT[1] + LIGHT[2] * LIGHT[2]).sqrt();
        let cell = 2.0 / GRID as f64;
        let mut lights = vec![0.0f32; VERTICES * VERTICES];
        for y in 0..VERTICES {
            for x in 0..VERTICES {
                let i = y * VERTICES + x;
                let h = |x: usize, y: usize| smooth[y * VERTICES + x] as f64;
                let su = (h((x + 1).min(GRID), y) - h(x.saturating_sub(1), y)) * RELIEF as f64 / (2.0 * cell);
                let sv = (h(x, (y + 1).min(GRID)) - h(x, y.saturating_sub(1))) * RELIEF as f64 / (2.0 * cell);
                let n = (su * su + sv * sv + 1.0).sqrt();
                let diffuse = ((-su * LIGHT[0] - sv * LIGHT[1] + LIGHT[2]) / (n * length)).max(0.0);
                let hollow = ((smooth[i] - around[i]) as f64 * 2.5).clamp(-0.3, 0.15);
                lights[i] = ((0.3 + 0.7 * diffuse + 0.06 * smooth[i] as f64) * (1.0 + hollow)).clamp(0.0, 1.0) as f32;
            }
        }
        // How far it reaches above and below the middle of the view as it
        // turns: all of it stays in the frame.
        let (mut up, mut down) = (0.0f32, 0.0f32);
        for yaw in [15.0f32, 30.0, 45.0, 60.0, 75.0] {
            let (cos, sin) = (yaw.to_radians().cos(), yaw.to_radians().sin());
            for (i, &h) in smooth.iter().enumerate() {
                let (u, v) = ((i % VERTICES) as f32 * cell as f32 - 1.0, (i / VERTICES) as f32 * cell as f32 - 1.0);
                let depth = (u * sin + v * cos) * TILT;
                up = up.max(h * RELIEF - depth);
                down = down.max(depth + BASE);
            }
        }
        Land { heights: smooth, lights, up, down }
    }

    struct Raster {
        w: usize,
        h: usize,
        colours: Vec<[f32; 3]>,
        depths: Vec<f32>,
        sx: Vec<f32>,
        sy: Vec<f32>,
        sz: Vec<f32>,
    }

    impl Raster {
        /// A triangle of the surface: its light between its corners, and
        /// contour lines.
        fn triangle(&mut self, a: usize, b: usize, c: usize, land: &Land) {
            let (ax, ay, bx, by, cx, cy) = (self.sx[a], self.sy[a], self.sx[b], self.sy[b], self.sx[c], self.sy[c]);
            let area = (bx - ax) * (cy - ay) - (by - ay) * (cx - ax);
            if area <= 0.0 {
                return;
            }
            let inverse = 1.0 / area;
            let (min_x, max_x) = (ax.min(bx).min(cx).floor().max(0.0) as usize, (ax.max(bx).max(cx).ceil() as usize).min(self.w - 1));
            let (min_y, max_y) = (ay.min(by).min(cy).floor().max(0.0) as usize, (ay.max(by).max(cy).ceil() as usize).min(self.h - 1));
            let (az, bz, cz) = (self.sz[a], self.sz[b], self.sz[c]);
            let (al, bl, cl) = (land.lights[a], land.lights[b], land.lights[c]);
            let (ah, bh, ch) = (land.heights[a] * CONTOURS, land.heights[b] * CONTOURS, land.heights[c] * CONTOURS);
            let gx = ((ah - bh) * (cy - ay) - (ah - ch) * (by - ay)) * inverse;
            let gy = ((ah - ch) * (bx - ax) - (ah - bh) * (cx - ax)) * inverse;
            let line = (gx.abs() + gy.abs()) * LINE_WIDTH;
            for y in min_y..=max_y {
                let py = y as f32 + 0.5;
                for x in min_x..=max_x {
                    let px = x as f32 + 0.5;
                    let wa = ((bx - px) * (cy - py) - (by - py) * (cx - px)) * inverse;
                    let wb = ((cx - px) * (ay - py) - (cy - py) * (ax - px)) * inverse;
                    let wc = 1.0 - wa - wb;
                    if wa < 0.0 || wb < 0.0 || wc < 0.0 {
                        continue;
                    }
                    let o = y * self.w + x;
                    let z = wa * az + wb * bz + wc * cz;
                    if z > self.depths[o] {
                        self.depths[o] = z;
                        let mut light = wa * al + wb * bl + wc * cl;
                        let level = wa * ah + wb * bh + wc * ch;
                        let fraction = level - level.floor();
                        if level > 0.02 && level < CONTOURS - 0.1 && (fraction < line || fraction > 1.0 - line) {
                            light *= 7.0 / 8.0;
                        }
                        self.colours[o] = SURFACE.map(|v| v * light);
                    }
                }
            }
        }

        fn flat(&mut self, a: usize, b: usize, c: usize, light: f32) {
            let (ax, ay, bx, by, cx, cy) = (self.sx[a], self.sy[a], self.sx[b], self.sy[b], self.sx[c], self.sy[c]);
            let area = (bx - ax) * (cy - ay) - (by - ay) * (cx - ax);
            if area == 0.0 {
                return;
            }
            let inverse = 1.0 / area;
            let (min_x, max_x) = (ax.min(bx).min(cx).floor().max(0.0) as usize, (ax.max(bx).max(cx).ceil() as usize).min(self.w - 1));
            let (min_y, max_y) = (ay.min(by).min(cy).floor().max(0.0) as usize, (ay.max(by).max(cy).ceil() as usize).min(self.h - 1));
            let (az, bz, cz) = (self.sz[a], self.sz[b], self.sz[c]);
            let colour = SIDE.map(|v| v * light);
            for y in min_y..=max_y {
                let py = y as f32 + 0.5;
                for x in min_x..=max_x {
                    let px = x as f32 + 0.5;
                    let wa = ((bx - px) * (cy - py) - (by - py) * (cx - px)) * inverse;
                    let wb = ((cx - px) * (ay - py) - (cy - py) * (ax - px)) * inverse;
                    let wc = 1.0 - wa - wb;
                    if wa < 0.0 || wb < 0.0 || wc < 0.0 {
                        continue;
                    }
                    let o = y * self.w + x;
                    let z = wa * az + wb * bz + wc * cz;
                    if z > self.depths[o] {
                        self.depths[o] = z;
                        self.colours[o] = colour;
                    }
                }
            }
        }
    }

    /// The land seen from a three-quarter view turning gently from side to
    /// side, at `t` in the loop, `width` × `height` pixels.
    pub fn frame(land: &Land, t: f64, width: usize, height: usize) -> ColorImage {
        let samples = 2;
        let (w, h) = (width * samples, height * samples);
        let feet = VERTICES * VERTICES;
        let mut r = Raster {
            w,
            h,
            colours: vec![BACKGROUND.map(|v| v as f32); w * h],
            depths: vec![f32::NEG_INFINITY; w * h],
            sx: vec![0.0; feet + VERTICES],
            sy: vec![0.0; feet + VERTICES],
            sz: vec![0.0; feet + VERTICES],
        };
        let yaw = (45.0 + 30.0 * (t * std::f64::consts::TAU).sin()).to_radians();
        let (cos, sin) = (yaw.cos() as f32, yaw.sin() as f32);
        let reach = land.up + land.down;
        let scale = (w as f32 / 2.9).min(h as f32 * 0.92 / reach);
        let (cx, cy) = (w as f32 / 2.0, (h as f32 - reach * scale) / 2.0 + land.up * scale);
        let step = 2.0 / GRID as f32;
        for y in 0..VERTICES {
            let v = y as f32 * step - 1.0;
            for x in 0..VERTICES {
                let i = y * VERTICES + x;
                let u = x as f32 * step - 1.0;
                let depth = u * sin + v * cos;
                let height = land.heights[i] * RELIEF;
                r.sx[i] = cx + (u * cos - v * sin) * scale;
                r.sy[i] = cy + (depth * TILT - height) * scale;
                r.sz[i] = depth * DEPTH_PER_GROUND + height * DEPTH_PER_HEIGHT;
            }
        }
        for y in 0..GRID {
            for x in 0..GRID {
                let a = y * VERTICES + x;
                let (b, c, d) = (a + 1, a + VERTICES, a + VERTICES + 1);
                r.triangle(a, b, d, land);
                r.triangle(a, d, c, land);
            }
        }
        // The sides of the block of ground that face the viewer.
        let near_v = if cos > 0.0 { GRID } else { 0 };
        let near_u = if sin > 0.0 { GRID } else { 0 };
        for (along_u, position, light) in [(true, near_v, 0.55 + 0.3 * sin.abs()), (false, near_u, 0.55 + 0.3 * cos.abs())] {
            let mut tops = [0usize; VERTICES];
            for (n, top) in tops.iter_mut().enumerate() {
                let (x, y) = if along_u { (n, position) } else { (position, n) };
                let (i, foot) = (y * VERTICES + x, feet + n);
                let (u, v) = (x as f32 * step - 1.0, y as f32 * step - 1.0);
                let depth = u * sin + v * cos;
                r.sx[foot] = cx + (u * cos - v * sin) * scale;
                r.sy[foot] = cy + (depth * TILT + BASE) * scale;
                r.sz[foot] = depth * DEPTH_PER_GROUND - BASE * DEPTH_PER_HEIGHT;
                *top = i;
            }
            for n in 0..GRID {
                let (a, b, c, d) = (tops[n], tops[n + 1], feet + n, feet + n + 1);
                r.flat(a, b, d, light);
                r.flat(a, d, c, light);
            }
        }
        // Average the samples into the frame.
        let mut pixels = Vec::with_capacity(width * height);
        let count = (samples * samples) as f32;
        for y in 0..height {
            for x in 0..width {
                let mut sum = [0.0f32; 3];
                for sy in 0..samples {
                    for sx in 0..samples {
                        let c = r.colours[(y * samples + sy) * w + x * samples + sx];
                        sum = [sum[0] + c[0], sum[1] + c[1], sum[2] + c[2]];
                    }
                }
                pixels.push(Color32::from_rgb((sum[0] / count) as u8, (sum[1] / count) as u8, (sum[2] / count) as u8));
            }
        }
        ColorImage::new([width, height], pixels)
    }

    /// Draw the land of `brush` (known by `key`) at `t` in the loop.
    pub fn paint(ui: &Ui, rect: Rect, key: &str, brush: &Brush, t: f64) {
        let id = egui::Id::unique("card relief");
        let cached: Option<(String, std::sync::Arc<Land>)> = ui.ctx().data(|d| d.get_temp(id));
        let land = match cached {
            Some((k, land)) if k == key => land,
            _ => {
                let land = std::sync::Arc::new(land(brush));
                ui.ctx().data_mut(|d| d.insert_temp(id, (key.to_owned(), land.clone())));
                land
            }
        };
        let ppp = ui.ctx().pixels_per_point();
        let (w, h) = ((rect.width() * ppp).round() as usize, (rect.height() * ppp).round() as usize);
        let image = frame(&land, t, w.max(8), h.max(8));
        let texture = super::texture(ui, "relief", image, TextureOptions::LINEAR);
        ui.painter().image(texture.id(), rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
    }

    #[cfg(test)]
    pub fn frame_of(brush: &Brush, t: f64, w: usize, h: usize) -> ColorImage {
        frame(&land(brush), t, w, h)
    }
}

#[cfg(test)]
pub use relief::frame_of as relief_frame;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_tool_has_a_card_with_its_animation() {
        for (_, _, tools) in Tool::GROUPS {
            for &tool in tools {
                let card = tool_card(tool);
                assert!(!card.body.is_empty() && !card.actions.is_empty(), "{tool:?}");
                let Some(Preview::Demo(demo)) = card.preview else { panic!("{tool:?} has no animation") };
                // The land, or what lies on it, changes as the tool works.
                let (mut a, mut b) = (Scene::new(), Scene::new());
                demo.act(&mut a, 0.05);
                demo.act(&mut b, 1.0);
                let look = |s: &Scene| (s.render().pixels, s.swatch, s.markers.len(), s.trees.len());
                assert!(look(&a) != look(&b), "{tool:?}: nothing happens");
            }
        }
    }

    /// Cards drawn as they show: a tool's animation at a few moments of its
    /// loop, a brush's land. Needs a GPU: runs with MASSIF_SNAPSHOT_DIR.
    #[test]
    fn cards_render() {
        let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(std::path::PathBuf::from) else {
            return;
        };
        let brush = Brush::default();
        for (name, which) in [("card-cover", 0), ("card-river", 1), ("card-brush", 2), ("card-objects", 3), ("card-water", 4), ("card-flood", 5)] {
            let brush = brush.clone();
            let mut h = egui_kittest::Harness::builder().with_size(vec2(320.0, 420.0)).with_pixels_per_point(2.0).wgpu().build_ui(move |ui| {
                crate::theme::install(ui.ctx());
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    let card = match which {
                        0 => tool_card(Tool::Cover),
                        1 => tool_card(Tool::River),
                        3 => tool_card(Tool::Objects),
                        4 => tool_card(Tool::Water),
                        5 => tool_card(Tool::Flood),
                        _ => Card {
                            title: "Sine Circle".into(),
                            shortcut: None,
                            body: "The picture shows the land this brush raises.",
                            actions: vec![("Scroll", "On the map: change its size")],
                            tip: None,
                            preview: Some(Preview::Relief { key: "sine".into(), brush: &brush }),
                            badge: None,
                            worldpainter: None,
                        },
                    };
                    show(ui, &card);
                });
            });
            // Into the loop: the tool at work.
            for _ in 0..140 {
                h.step();
            }
            h.render().unwrap().save(dir.join(format!("{name}.png"))).unwrap();
        }
    }

    #[test]
    fn a_brush_turns_its_land() {
        let brush = Brush::default();
        let (a, b) = (relief_frame(&brush, 0.0, 120, 60), relief_frame(&brush, 0.25, 120, 60));
        assert_eq!(a.size, [120, 60]);
        // The land fills a good part of the frame, lit, and turns.
        let lit = a.pixels.iter().filter(|p| p.r() > 120).count();
        assert!(lit > 120 * 60 / 6, "{lit}");
        assert!(a.pixels != b.pixels);
    }
}
