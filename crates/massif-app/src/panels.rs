//! The side editors: tools, tool settings, brushes, terrain and biome
//! palettes, levels, world info, and the chooser shown by empty areas.

use crate::blocks::BlockLibrary;
use crate::brushes::{BrushLibrary, BrushSource};
use crate::doc::Document;
use crate::layout::EditorKind;
use crate::theme::{self, Icon, Palette, RichTextExt};
use crate::tools::{AnchorMode, SurfaceChoice, Tool, ToolState};
use egui::{Align, Color32, Rect, RichText, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use massif_core::level::LevelKind;
use massif_core::registry::{BiomeId, Registry, TerrainId};
use massif_core::stamps::{Family, Stamp};
use std::collections::HashSet;

pub(crate) fn section(ui: &mut Ui, icon: Icon, title: &str) {
    let pal = Palette::of(ui);
    ui.add_space(2.0);
    ui.label(
        RichText::new(format!("{}  {}", theme::glyph(icon), title.to_uppercase()))
            .size(10.5)
            .bold()
            .color(pal.weak),
    );
}

pub(crate) fn hint(ui: &mut Ui, text: &str) {
    let pal = Palette::of(ui);
    ui.label(RichText::new(text).size(11.5).color(pal.weak));
}

/// A square icon button.
fn icon_button(ui: &mut Ui, icon: Icon, selected: bool, size: f32) -> egui::Response {
    let pal = Palette::of(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    let visuals = ui.style().interact_selectable(&response, selected);
    let fill = if selected {
        pal.accent_soft
    } else if response.hovered() {
        visuals.bg_fill
    } else {
        Color32::TRANSPARENT
    };
    let painter = ui.painter();
    painter.rect(rect, theme::TILE_RADIUS, fill, if selected { Stroke::new(1.0, pal.accent) } else { Stroke::NONE }, StrokeKind::Inside);
    painter.text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        theme::glyph(icon),
        egui::FontId::proportional(size * 0.6),
        if selected { pal.accent } else { pal.text },
    );
    response
}

/// A tool's button: its own icon (see [`crate::icons`]) on a tile.
fn tool_button(ui: &mut Ui, tool: Tool, selected: bool, size: f32) -> egui::Response {
    let pal = Palette::of(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, crate::i18n::tr_name(tool.label())));
    let visuals = ui.style().interact_selectable(&response, selected);
    let fill = if selected {
        pal.accent_soft
    } else if response.hovered() {
        visuals.bg_fill
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect(rect, theme::TILE_RADIUS, fill, if selected { Stroke::new(1.0, pal.accent) } else { Stroke::NONE }, StrokeKind::Inside);
    let icon = Rect::from_center_size(rect.center(), vec2(size * 0.66, size * 0.66));
    crate::icons::paint(ui.painter(), icon, tool, if selected { pal.accent } else { pal.text });
    response
}

/// The tool in hand, as a chip that only shows it: its icon and name, in
/// the accent where it acts (else greyed).
fn tool_tag(ui: &mut Ui, tool: Tool, label: &str, acts: bool) -> egui::Response {
    let pal = Palette::of(ui);
    let font = egui::FontId::proportional(12.5);
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, if acts { pal.text } else { pal.weak });
    let (rect, response) = ui.allocate_exact_size(vec2(10.0 + 16.0 + 6.0 + galley.size().x + 12.0, 26.0), Sense::hover());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, label));
    ui.painter().rect_filled(rect, theme::PILL, if acts { pal.accent_soft } else { theme::mix(pal.panel, pal.text, 0.05) });
    let icon = Rect::from_center_size(pos2(rect.left() + 18.0, rect.center().y), vec2(16.0, 16.0));
    crate::icons::paint(ui.painter(), icon, tool, if acts { pal.accent } else { pal.weak });
    ui.painter().galley(pos2(rect.left() + 32.0, rect.center().y - galley.size().y / 2.0), galley, if acts { pal.text } else { pal.weak });
    response
}

/// A chip like [`tool_chip`] that switches something on and off, with one
/// of the font's icons.
fn toggle_chip(ui: &mut Ui, icon: Icon, label: &str, on: bool) -> egui::Response {
    let pal = Palette::of(ui);
    let font = egui::FontId::proportional(12.5);
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, pal.text);
    let (rect, response) = ui.allocate_exact_size(vec2(10.0 + 16.0 + 6.0 + galley.size().x + 12.0, 26.0), Sense::click());
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, label));
    let fill = if on {
        pal.accent_soft
    } else if response.hovered() {
        theme::mix(pal.panel, pal.text, 0.07)
    } else {
        Color32::TRANSPARENT
    };
    ui.painter().rect_filled(rect, theme::PILL, fill);
    ui.painter().text(
        pos2(rect.left() + 18.0, rect.center().y),
        egui::Align2::CENTER_CENTER,
        theme::glyph(icon),
        egui::FontId::proportional(14.0),
        if on { pal.accent } else { pal.weak },
    );
    ui.painter().galley(pos2(rect.left() + 32.0, rect.center().y - galley.size().y / 2.0), galley, pal.text);
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

// ------------------------------------------------------------------ tools --

pub fn tools_panel(ui: &mut Ui, tools: &mut ToolState) {
    let pal = Palette::of(ui);
    // A row a theme, set apart: its name, then its tools.
    ui.spacing_mut().item_spacing = vec2(0.0, 4.0);
    let fill = theme::mix(pal.panel, pal.text, if pal.dark { 0.035 } else { 0.028 });
    // In a narrow area the rows keep their tools on one line: their names
    // give way to their icons (the name shows under the pointer).
    let most = Tool::GROUPS.iter().map(|(_, _, list)| list.len()).max().unwrap_or(0) as f32;
    // One column for every row's name, as wide as the widest in this
    // language: the icons of every row then start at the same place.
    let font = egui::FontId::proportional(11.5);
    let widest = Tool::GROUPS
        .iter()
        .map(|(group, icon, _)| {
            let group = crate::i18n::tr_name(group);
            let short = group.split(' ').next().unwrap_or(group);
            ui.painter().layout_no_wrap(format!("{}  {short}", theme::glyph(*icon)), font.clone(), pal.weak).size().x
        })
        .fold(0.0f32, f32::max);
    let full_w = (widest + 8.0).max(58.0);
    let compact = ui.available_width() - 12.0 < full_w + 4.0 + most * 32.0;
    let label_w = if compact { 20.0 } else { full_w };
    for (group, icon, list) in Tool::GROUPS {
        let row = egui::Frame::new()
            .fill(fill)
            .corner_radius(theme::GROUP_RADIUS)
            .inner_margin(egui::Margin::symmetric(6, 3))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                    let short = crate::i18n::tr_name(group).split(' ').next().unwrap_or(group);
                    let (rect, name) = ui.allocate_exact_size(vec2(label_w, 28.0), Sense::hover());
                    let text = if compact { theme::glyph(icon).to_string() } else { format!("{}  {short}", theme::glyph(icon)) };
                    ui.painter().text(
                        rect.left_center() + vec2(2.0, 0.0),
                        egui::Align2::LEFT_CENTER,
                        text,
                        egui::FontId::proportional(11.5),
                        pal.weak,
                    );
                    name.on_hover_text(crate::i18n::tr_name(group));
                    for &tool in list {
                        let button = tool_button(ui, tool, tools.tool == tool, 28.0);
                        if tools.untried(tool) {
                            // A new tool: a dot of the accent until it is tried.
                            let at = button.rect.right_top() + vec2(-4.5, 4.5);
                            ui.painter().circle(at, 3.0, pal.accent, Stroke::new(1.5, fill));
                        }
                        if crate::cards::tool(button, tool).clicked() {
                            tools.select(tool);
                        }
                    }
                });
            });
        crate::tour::mark(ui.ctx(), crate::tour::Target::Tools(group), row.response.rect);
    }
}

// --------------------------------------------------------- tool settings --

/// Along the top of the 3D Sculpt editor: the tool in hand — the one chosen
/// in the Tools panel, as on the map —, the player, the brush — the one
/// chosen in the Brushes panel, as on the map —, how big, how hard; with
/// Paint, the terrain it paints; what the buttons do. Whether the brush was
/// clicked, to show the Brushes panel.
pub fn sculpt_toolbar(ui: &mut Ui, tools: &mut ToolState, library: &mut BrushLibrary, reg: &Registry) -> bool {
    use crate::tools::Use3d;
    let pal = Palette::of(ui);
    let use3d = tools.tool.in_3d();
    let mut show_brushes = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 0.0);
        ui.spacing_mut().interact_size.y = 22.0;
        let name = crate::i18n::tr_name(tools.tool.label());
        crate::cards::tool(tool_tag(ui, tools.tool, name, use3d != Use3d::MapOnly), tools.tool);
        ui.add_space(8.0);
        ui.separator();
        ui.add_space(4.0);
        // Walking in the view, as in Minecraft.
        let player = toggle_chip(ui, Icon::PersonStanding, tr!("Player"), tools.sculpt.player).on_hover_text(
            "See and walk the map as in Minecraft with Axiom: the game's blocks, light and sky. The cursor free, \
             the left button looks around, the right one uses the tool (Alt: its inverse), the middle one picks a block, \
             Ctrl turns about a point or moves the view, the wheel sets the flight speed. A click takes the mouse \
             as in the game (Esc gives it back): the right button builds, the left one breaks. W A S D walk, \
             Space jumps (twice: flies), Shift sneaks or goes down, Ctrl sprints, N or G turns Ghost (noclip) on and off: \
             flying through the ground, into caves",
        );
        if player.clicked() {
            tools.sculpt.player = !tools.sculpt.player;
            crate::sounds::play(crate::sounds::Cue::Toggle);
            // Space would press it again.
            player.surrender_focus();
        }
        ui.add_space(8.0);
        ui.separator();
        ui.add_space(4.0);
        // The brush: the one of the Brushes panel and Brush Settings, as on
        // the map, said in a word; a click shows the Brushes panel.
        let b = tools.brush_3d();
        let most = massif_core::voxel::MAX_SCULPT_RADIUS;
        let capped = matches!(use3d, Use3d::Sculpt | Use3d::Smooth) && tools.brush.radius > most;
        let texture = library.thumbnail(ui.ctx(), &tools.brush_source, ui.visuals().dark_mode);
        let brush_name = library.name(&tools.brush_source);
        let tag = brush_tag(ui, texture, &brush_name, &format!("{:.0}", b.radius), capped, &format!("{:.0}%", b.strength * 100.0));
        let tip = if capped {
            tr!("Pick the brush in the Brushes panel; its size, intensity and rotation in Brush Settings. 3D Sculpt shapes {most:.0} blocks around at most.", most)
        } else {
            tr!("Pick the brush in the Brushes panel; its size, intensity and rotation in Brush Settings.").into()
        };
        show_brushes = tag.on_hover_text(tip).clicked();
        // What Paint paints: the terrain chosen (in Terrain or Blocks).
        if tools.tool == Tool::PaintTerrain {
            ui.add_space(6.0);
            let def = reg.terrain(TerrainId(tools.terrain));
            swatch(ui, theme::rgb(def.color));
            let what = if tools.pattern.on { tr!("a noise of {n} blocks", n = tools.pattern.terrains.len()) } else { def.name.clone() };
            ui.label(RichText::new(what).size(12.0)).on_hover_text(tr!("Pick it in Terrain or Blocks"));
        }
        let hint = match use3d {
            Use3d::MapOnly => tr!("{name} works on the map: here the left button turns the view, the right one moves it", name).into(),
            _ if tools.sculpt.player => std::borrow::Cow::Borrowed(tr!("The keys and buttons: along the bottom of the view")),
            Use3d::Paint if tools.unpaint == crate::tools::Unpaint::MapTerrain => tr!("Left: paint · right: back to the map's terrain · Shift+drag: move · Alt+drag: turn · ⌘+wheel: size · Alt+wheel: fly to the point").into(),
            Use3d::Paint => tr!("Left: paint · right: what the height calls for · Shift+drag: move · Alt+drag: turn · ⌘+wheel: size · Alt+wheel: fly to the point").into(),
            Use3d::Smooth => tr!("Left: smooth · Shift+drag: move · Alt+drag: turn · ⌘+wheel: size · Alt+wheel: fly to the point").into(),
            Use3d::Brush if tools.tool == Tool::Smooth => tr!("Left: smooth · Shift+drag: move · Alt+drag: turn · ⌘+wheel: size · Alt+wheel: fly to the point").into(),
            Use3d::Sculpt if tools.tool == Tool::Dig => tr!("Left: dig · right: add · Shift+drag: move · Alt+drag: turn · ⌘+wheel: size · Alt+wheel: fly to the point").into(),
            Use3d::Sculpt => tr!("Left: add · right: dig · Shift+drag: move · Alt+drag: turn · ⌘+wheel: size · Alt+wheel: fly to the point").into(),
            Use3d::Click => tr!("Click: {name} where the cursor points · Shift+drag: move · Alt+drag: turn", name).into(),
            Use3d::Brush => tr!("Left: {name} · right: its inverse · Shift+drag: move · Alt+drag: turn · ⌘+wheel: size · Alt+wheel: fly to the point", name).into(),
        };
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add(egui::Label::new(RichText::new(hint.as_ref()).size(11.5).color(pal.weak)).truncate());
        });
    });
    show_brushes
}

/// The brush in hand, said in a word along 3D Sculpt's top: its picture,
/// its name, its size (in the accent when 3D shapes less of it) and
/// intensity. Frameless, as the header's commands: a click shows where to
/// change it.
fn brush_tag(ui: &mut Ui, texture: Option<egui::TextureId>, name: &str, size: &str, capped: bool, intensity: &str) -> egui::Response {
    let pal = Palette::of(ui);
    let font = egui::FontId::proportional(12.5);
    let name = ui.painter().layout_no_wrap(name.to_owned(), font.clone(), pal.text);
    let mut job = egui::text::LayoutJob::default();
    let format = |color| egui::TextFormat { font_id: font.clone(), color, ..Default::default() };
    job.append(" · ", 0.0, format(pal.weak));
    job.append(size, 0.0, format(if capped { pal.accent } else { pal.weak }));
    job.append(" · ", 0.0, format(pal.weak));
    job.append(intensity, 0.0, format(pal.weak));
    let rest = ui.painter().layout_job(job);
    let (rect, response) = ui.allocate_exact_size(vec2(8.0 + 18.0 + 6.0 + name.size().x + rest.size().x + 10.0, 26.0), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name.text()));
    if response.hovered() {
        ui.painter().rect_filled(rect, theme::PILL, theme::mix(pal.panel, pal.text, 0.07));
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let picture = Rect::from_center_size(pos2(rect.left() + 17.0, rect.center().y), vec2(18.0, 18.0));
    match texture {
        Some(tex) => {
            ui.painter().image(tex, picture, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        }
        None => {
            ui.painter().text(picture.center(), egui::Align2::CENTER_CENTER, theme::glyph(Icon::Brush), egui::FontId::proportional(14.0), pal.weak);
        }
    }
    let x = rect.left() + 32.0;
    let name_w = name.size().x;
    ui.painter().galley(pos2(x, rect.center().y - name.size().y / 2.0), name, pal.text);
    ui.painter().galley(pos2(x + name_w, rect.center().y - rest.size().y / 2.0), rest, pal.weak);
    response
}

/// A row like [`slider_row`] that says what the setting is for.
/// The width of the names of [`tip_row`]s and [`slider_row`]s: 72 points,
/// less in a narrow panel.
fn label_width(ui: &Ui) -> f32 {
    (ui.available_width() * 0.33).clamp(40.0, 72.0)
}

/// The name of a setting on the left of its control, [`label_width`]
/// wide: at the start of its column, as the names of a well's rows and the
/// headings over them, not centred in it; cut with an ellipsis when long.
fn side_label(ui: &mut Ui, text: impl Into<egui::WidgetText>) -> egui::Response {
    let size = vec2(label_width(ui), 18.0);
    crate::widgets::name_label(ui, text, size)
}

fn tip_row(ui: &mut Ui, label: &str, tip: &str, add: impl FnOnce(&mut Ui) -> egui::Response) -> bool {
    ui.horizontal(|ui| {
        ui.spacing_mut().interact_size.y = 18.0;
        let label = side_label(ui, label).on_hover_text(tip);
        add(ui).on_hover_text(tip).labelled_by(label.id).changed()
    })
    .inner
}

fn slider_row(ui: &mut Ui, label: &str, add: impl FnOnce(&mut Ui) -> egui::Response) -> bool {
    ui.horizontal(|ui| {
        // Slim sliders: the handle's size follows the row height.
        ui.spacing_mut().interact_size.y = 18.0;
        let label = side_label(ui, label);
        add(ui).labelled_by(label.id).changed()
    })
    .inner
}

/// The water tools' settings: where the water's height comes from (one
/// choice: where it is used, the sea's level, or a level of one's own),
/// said in plain words; Flood's warning and pace; the height limit, apart
/// and folded, saying whether it is on.
fn water_settings(ui: &mut Ui, tools: &mut ToolState, doc: &Document, tool: Tool) {
    use crate::tools::WaterHeight;
    let (lo, hi) = (doc.dimension().min_y as i16, doc.dimension().max_y as i16);
    let flood = tool == Tool::Flood;
    let sea = doc.world.meta.sea_level as i16;
    ui.label(tr!("Water height"));
    let height = tools.water_height(tool);
    let sea_label = tr!("Sea level ({sea_level})", sea_level = sea);
    let labels = [if flood { tr!("Where I click") } else { tr!("Where I start") }, sea_label.as_str(), tr!("Fixed")];
    if let Some(k) = crate::widgets::button_group(ui, if flood { "flood height" } else { "brush height" }, &labels, &WaterHeight::ALL.map(|h| h == height)) {
        if flood {
            tools.flood_height = WaterHeight::ALL[k];
            tools.flood_height_chosen = true;
        } else {
            tools.brush_height = WaterHeight::ALL[k];
        }
    }
    let height = tools.water_height(tool);
    ui.add_space(2.0);
    if height == WaterHeight::Fixed {
        slider_row(ui, tr!("Level"), |ui| crate::widgets::drag(ui, egui::DragValue::new(&mut tools.water_level).range(lo..=hi).prefix("y ")));
    }
    let level = height.level(doc, tools).unwrap_or(tools.water_level);
    hint(
        ui,
        &match (flood, height) {
            (true, WaterHeight::Start) => tr!("Dry land: the water runs down into the hollow under the click and fills it up to where it would spill. On water: raises it a block.").to_owned(),
            (true, _) => tr!("Dry land: fills the area clicked up to y {level}, wherever the land lies lower; above y {level}, the hollow the water runs into, as Where I click does. On water: raises it a block.", level),
            (false, WaterHeight::Start) => tr!("Each stroke fills to the height where it starts: the water's surface there, or a block over the ground.").to_owned(),
            (false, _) => tr!("Water is laid up to y {level}: ground at or above it stays dry.", level),
        },
    );
    if flood {
        ui.add_space(4.0);
        crate::widgets::checkbox(ui, &mut tools.flood_warn, tr!("Warn before flooding beyond a hollow"));
        hint(ui, tr!("Out of a hollow, or past its rim, the water spreads wherever the land lies lower: off, it floods at once."));
        ui.add_space(4.0);
        slider_row(ui, tr!("Hold speed"), |ui| ui.add(crate::widgets::Field::new(&mut tools.water_rate, 1.0..=30.0).logarithmic(true).suffix(" b/s")));
    }
    // The height limit: apart, folded, its state in its title.
    ui.add_space(8.0);
    let id = egui::Id::unique("water limit open");
    let mut open = ui.data_mut(|d| d.get_persisted::<bool>(id)).unwrap_or(false);
    let pal = Palette::of(ui);
    let state = if tools.water_limit_on { tr!("y {water_limit}", water_limit = tools.water_limit) } else { tr!("Off").to_owned() };
    let response = ui
        .horizontal(|ui| {
            let chevron = theme::glyph(if open { Icon::ChevronDown } else { Icon::ChevronRight });
            ui.label(RichText::new(format!("{chevron}  {}", tr!("Height limit"))).color(pal.weak));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(RichText::new(state).color(if tools.water_limit_on { pal.accent } else { pal.weak }));
            });
        })
        .response
        .interact(Sense::click());
    let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, open, tr!("Height limit")));
    if response.clicked() {
        open = !open;
        ui.data_mut(|d| d.insert_persisted(id, open));
    }
    if open {
        crate::widgets::checkbox(ui, &mut tools.water_limit_on, tr!("Limit the water's height"));
        ui.add_enabled_ui(tools.water_limit_on, |ui| {
            slider_row(ui, tr!("Highest"), |ui| crate::widgets::drag(ui, egui::DragValue::new(&mut tools.water_limit).range(lo..=hi).prefix("y ")));
        });
        hint(ui, tr!("Every water tool stops here, whatever the water height: no water is laid above it."));
    }
}

/// The ways to paint terrains: One terrain or Noise (Paint terrain), or
/// Gradient (the Gradient brush, which shows the same choice).
pub(crate) fn paint_modes(ui: &mut Ui, tools: &mut ToolState) {
    let gradient = tools.tool == Tool::Gradient;
    let (noise, zones) = (!gradient && tools.pattern.on, !gradient && !tools.pattern.on && tools.zones_left);
    let on = [!gradient && !noise && !zones, noise, zones, gradient];
    let labels = [tr!("One terrain"), tr!("Noise"), tr!("Zones"), tr!("Gradient")];
    if let Some(k) = crate::widgets::button_rows(ui, "paint what", &labels, &on) {
        if k == 3 {
            tools.select(Tool::Gradient);
        } else {
            tools.select(Tool::PaintTerrain);
            tools.pattern.on = k == 1;
            tools.zones_left = k == 2;
        }
    }
}

/// Paint terrain's right button: back to the map's own terrain (shown, and
/// chosen here), or to the one the height calls for.
fn unpaint_settings(ui: &mut Ui, tools: &mut ToolState, doc: &mut Document, blocks: &mut BlockLibrary) {
    use crate::tools::Unpaint;
    section(ui, Icon::MouseRight, tr!("Right button"));
    let modes = [Unpaint::MapTerrain, Unpaint::ByHeight];
    if let Some(k) = crate::widgets::button_group(ui, "unpaint", &[tr!("The map's terrain"), tr!("By height")], &modes.map(|m| tools.unpaint == m)) {
        tools.unpaint = modes[k];
    }
    ui.add_space(4.0);
    if tools.unpaint == Unpaint::ByHeight {
        hint(ui, tr!("Right button: back to the terrain the zones call for (below), by height, slope and water."));
        return;
    }
    let known = doc.map_terrain();
    let label = match known {
        Some(t) => crate::i18n::tr_name(&doc.world.registry.terrain(t).name).to_owned(),
        None => tr!("By height, for now").to_owned(),
    };
    let chip = terrain_chip(ui, &doc.world.registry, known.map(|t| t.0), &label, blocks, 280.0).on_hover_text(tr!("The terrain the map is made of, kept with it"));
    let current = known.map(|t| doc.world.registry.terrain(t).name.clone());
    let chosen = terrain_popup(&chip, egui::Id::unique("unpaint terrain pick"), tools, doc, blocks, current.as_deref());
    if let Some(t) = chosen {
        doc.world.meta.fill = Some(t);
        doc.mark_changed();
    }
    match known {
        Some(t) => hint(ui, &tr!("Right button: back to {name}, the map's own terrain.", name = crate::i18n::tr_name(&doc.world.registry.terrain(t).name))),
        None => hint(ui, tr!("This map's terrains come from its height: the right button puts back the one the height calls for, until you choose the map's terrain.")),
    }
}

pub fn tool_settings(ui: &mut Ui, tools: &mut ToolState, doc: &mut Document, blocks: &mut BlockLibrary) {
    let pal = Palette::of(ui);
    ui.spacing_mut().slider_width = (ui.available_width() - label_width(ui) - 4.0 - 84.0).clamp(30.0, 220.0);
    let tool = tools.tool;
    ui.horizontal(|ui| {
        crate::icons::show(ui, tool, 20.0, pal.accent);
        // Smaller where its longest word would not fit the panel, so as not
        // to be broken in the middle.
        let name = crate::i18n::tr_name(tool.label());
        let longest = name
            .split(' ')
            .map(|w| egui::WidgetText::from(RichText::new(w).bold().size(14.0)).into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::FontSelection::Default).size().x)
            .fold(0.0, f32::max);
        let room = ui.available_width() - 2.0;
        let size = if longest > room { (14.0 * room / longest).floor().clamp(10.0, 14.0) } else { 14.0 };
        ui.add(egui::Label::new(RichText::new(name).bold().size(size)).wrap());
    });
    hint(ui, tool.help());

    section(ui, Icon::SlidersHorizontal, tr!("Options"));
    match tool {
        Tool::Raise => {
            slider_row(ui, tr!("Speed"), |ui| {
                ui.add(crate::widgets::Field::new(&mut tools.raise_speed, 1.0..=crate::tools::max_raise_speed(ui.ctx())).logarithmic(true).suffix(" b/s"))
            });
        }
        Tool::Flatten | Tool::SetHeight => {
            slider_row(ui, tr!("Height"), |ui| {
                crate::widgets::drag(ui, egui::DragValue::new(&mut tools.target_height).speed(0.5).range(doc.dimension().min_y..=doc.dimension().max_y))
            });
            hint(ui, tr!("Alt-click on the map to pick a height."));
            if tool == Tool::Flatten {
                use massif_core::ops::FlattenMode;
                ui.add_space(4.0);
                let modes = [FlattenMode::Both, FlattenMode::RaiseOnly, FlattenMode::LowerOnly];
                let on = modes.map(|m| tools.flatten_mode == m);
                if let Some(k) = crate::widgets::button_group(ui, "flatten mode", &[tr!("Both ways"), tr!("Only raise"), tr!("Only lower")], &on) {
                    tools.flatten_mode = modes[k];
                }
                ui.add_space(4.0);
                crate::widgets::checkbox(ui, &mut tools.flatten_theme, tr!("Apply theme"));
                hint(ui, tr!("Repaints the land it flattens with the terrain its new height calls for."));
            }
        }
        Tool::Road => crate::road_draft::settings(ui, tools, doc),
        Tool::Roughen => {
            slider_row(ui, tr!("Amplitude"), |ui| ui.add(crate::widgets::Field::new(&mut tools.roughness, 0.5..=40.0).suffix(tr!(" blocks"))));
        }
        Tool::PaintTerrain => {
            paint_modes(ui, tools);
            ui.add_space(4.0);
            if tools.pattern.on {
                pattern_settings(ui, tools, doc, blocks);
            } else if tools.zones_left {
                hint(ui, tr!("The left button paints each column with the terrain its zone calls for (below): by its height, its slope and the water over it."));
            } else {
                let name = crate::i18n::tr_name(&doc.world.registry.terrain(TerrainId(tools.terrain)).name).to_owned();
                let chip = terrain_chip(ui, &doc.world.registry, Some(tools.terrain), &name, blocks, 280.0);
                let chip = chip.on_hover_text(tr!("Pick another terrain, or any block of the game"));
                if let Some(t) = terrain_popup(&chip, egui::Id::unique("paint terrain pick"), tools, doc, blocks, Some(&doc.world.registry.terrain(TerrainId(tools.terrain)).name.clone())) {
                    tools.terrain = t.0;
                }
                hint(ui, tr!("Click it to pick another, among the terrains and blocks; Alt-click picks one on the map."));
            }
            unpaint_settings(ui, tools, doc, blocks);
            if tools.zones_left || tools.unpaint == crate::tools::Unpaint::ByHeight {
                crate::zones_ui::settings(ui, tools, doc, blocks);
            }
        }
        Tool::Gradient => crate::gradient_ui::tool_settings(ui, tools, doc),
        Tool::Cover => cover_settings(ui, tools, doc, blocks),
        Tool::Objects => object_settings(ui, tools, doc, blocks),
        Tool::Annotate => annotation_settings(ui, tools, doc),
        Tool::TreeSize => tree_size_settings(ui, tools, doc),
        Tool::Pockets => pocket_settings(ui, tools, doc, blocks),
        Tool::Stream => crate::streams_ui::stream_settings(ui, tools, doc),
        Tool::Slabs => {
            slab_settings(ui, tools, blocks, "tool");
            hint(ui, tr!("Shown over the map while the tool is in hand. Edit ▸ Smooth terrain… sets it for the whole map, terrain by terrain."));
        }
        Tool::Caves => crate::caves::cave_settings(ui, tools, doc),
        Tool::CaveBiome => crate::caves::cave_biome_settings(ui, tools, doc),
        Tool::Layer => crate::caves::layer_settings(ui, tools, doc),
        Tool::Combined => combined_settings(ui, tools, doc),
        Tool::Structure => crate::structure_tool::settings(ui, tools, doc, blocks.catalogue.clone()),
        Tool::Building => crate::building_tool::settings(ui, tools, doc),
        Tool::VillagePlan | Tool::BuildingPlace | Tool::Selection => {
            if let Some(note) = crate::settlements_ui::settings(ui, tools, doc) {
                tools.structure.rt.say(note);
            }
        }
        Tool::Village => crate::structure_tool::settings(ui, tools, doc, blocks.catalogue.clone()),
        Tool::PaintBiome => {
            // The biome painted, picked here from the list the Biomes panel
            // shows (its own search).
            let id = ui.make_persistent_id("tool biome search");
            let mut search: String = ui.data_mut(|d| d.get_temp(id)).unwrap_or_default();
            biome_panel(ui, tools, &mut doc.world.registry, blocks.catalogue.as_deref(), &mut search);
            ui.data_mut(|d| d.insert_temp(id, search));
        }
        Tool::AutoBiome | Tool::AutoPaint => {
            let biomes = tool == Tool::AutoBiome;
            if !biomes {
                auto_paint_style(ui, tools, doc);
                ui.add_space(4.0);
            }
            hint(ui, tr!("Hover: what changes shows in its new colour, what already is as the land calls for is hatched · drag: paint it."));
            if biomes {
                hint(ui, tr!("Biomes show on the map in its Biome mode."));
            }
            ui.add_space(2.0);
            ui.horizontal_wrapped(|ui| {
                if ui
                    .button(theme::with_icon(Icon::Map, tr!("Whole map")))
                    .on_hover_text(if biomes {
                        tr!("Set the biomes of the whole map (undoable)")
                    } else {
                        tr!("Paint the whole map (undoable)")
                    })
                    .clicked()
                {
                    tools.run_auto = Some(biomes);
                }
                if ui
                    .button(theme::with_icon(Icon::Settings2, tr!("Rules…")))
                    .on_hover_text(tr!("The biome of each kind of land, the terrains of each biome"))
                    .clicked()
                {
                    tools.open_rules = true;
                }
            });
            if let Some((_, changed)) = tools.auto_done.filter(|(b, _)| *b == biomes) {
                hint(ui, &tr!("{changed} columns changed over the whole map.", changed));
            }
            if biomes {
                ui.add_space(4.0);
                auto_biome_legend(ui, &tools.auto, &doc.world.registry);
            }
        }
        Tool::River => {
            let r = &mut tools.river;
            fn percent(v: &mut f32) -> crate::widgets::Field<'_> {
                crate::widgets::Field::new(v, 0.0..=1.0)
                    .custom_formatter(|v, _| format!("{:.0}%", v * 100.0))
                    .custom_parser(crate::widgets::parse_percent)
            }
            let mut changed = false;
            changed |= tip_row(ui, tr!("Width"), tr!("Width of the water at the source"), |ui| ui.add(crate::widgets::Field::new(&mut r.width, 2.0..=200.0).suffix(tr!(" blocks")).max_decimals(0)));
            changed |= tip_row(ui, tr!("Flow"), tr!("How much wider and deeper it grows downstream"), |ui| ui.add(percent(&mut r.flow)));
            changed |= tip_row(ui, tr!("Depth"), tr!("Depth of the water at the source"), |ui| ui.add(crate::widgets::Field::new(&mut r.depth, 1.0..=30.0).suffix(tr!(" blocks")).max_decimals(0)));
            changed |= tip_row(ui, tr!("Erosion"), tr!("How much it wears the land beside its bed"), |ui| ui.add(percent(&mut r.erosion)));
            changed |= tip_row(ui, tr!("Banks"), tr!("How far its banks slope back up to the land"), |ui| ui.add(crate::widgets::Field::new(&mut r.banks, 0.0..=120.0).suffix(tr!(" blocks")).max_decimals(0)));
            changed |= tip_row(ui, tr!("Lakes"), tr!("Which hollows on its way fill up as lakes: none, the deep ones, all"), |ui| ui.add(percent(&mut r.lakes)));
            crate::widgets::checkbox(ui, &mut r.water, tr!("Fill it with water"));
            crate::widgets::checkbox(ui, &mut r.biome, tr!("River biome on its water"));
            ui.horizontal(|ui| {
                side_label(ui, tr!("Bed"));
                let shown = if r.bed.is_empty() { tr!("As it is").to_owned() } else { r.bed.clone() };
                let width = (ui.available_width() - ui.spacing().item_spacing.x).clamp(60.0, 150.0);
                crate::widgets::combo("river bed").selected_text(shown).width(width).truncate().show_ui(ui, |ui| {
                    if ui.selectable_label(r.bed.is_empty(), tr!("As it is")).clicked() {
                        r.bed.clear();
                    }
                    for t in &doc.world.registry.terrains {
                        if ui.selectable_label(t.name == r.bed, &t.name).clicked() {
                            r.bed = t.name.clone();
                        }
                    }
                });
            });
            changed |= tip_row(ui, tr!("Range"), tr!("The longest it runs from its source"), |ui| ui.add(crate::widgets::Field::new(&mut r.range, 16.0..=crate::tools::SPRING_REACH as f32).logarithmic(true).suffix(tr!(" blocks")).max_decimals(0)));
            crate::widgets::checkbox(ui, &mut r.draw_only, tr!("Draw only"));
            if r.draw_only {
                ui.horizontal(|ui| {
                    side_label(ui, tr!("With"));
                    let shown = match &r.draw {
                        crate::tools::RiverDraw::Terrain(name) => name.clone(),
                        crate::tools::RiverDraw::Stream(name) if name.is_empty() => tr!("Stream chosen").to_owned(),
                        crate::tools::RiverDraw::Stream(name) => name.clone(),
                    };
                    let width = (ui.available_width() - ui.spacing().item_spacing.x).clamp(60.0, 150.0);
                    crate::widgets::combo("river draw").selected_text(shown).width(width).truncate().height(320.0).show_ui(ui, |ui| {
                        if ui.selectable_label(r.draw == crate::tools::RiverDraw::Stream(String::new()), tr!("Stream chosen")).clicked() {
                            r.draw = crate::tools::RiverDraw::Stream(String::new());
                        }
                        for d in doc.world.registry.streams.iter().filter(|d| !d.removed) {
                            let this = crate::tools::RiverDraw::Stream(d.name.clone());
                            if ui.selectable_label(r.draw == this, &d.name).clicked() {
                                r.draw = this;
                            }
                        }
                        ui.separator();
                        for t in &doc.world.registry.terrains {
                            let this = crate::tools::RiverDraw::Terrain(t.name.clone());
                            if ui.selectable_label(r.draw == this, &t.name).clicked() {
                                r.draw = this;
                            }
                        }
                    });
                });
                hint(ui, tr!("Paints its course, as wide as it would be dug, and leaves the land as it is: a stream cuts its own bed."));
            }
            let spec = r.spring_spec(&doc.world.registry);
            hint(
                ui,
                &tr!("{width:.0} × {depth:.0} at the source, {width_end:.0} × {depth_end:.0} at the end (width × depth).", width = spec.width, depth = spec.depth, width_end = spec.width_end, depth_end = spec.depth_end),
            );
            ui.add_space(4.0);
            if changed && let Some(draft) = &mut tools.river_draft {
                draft.plan(doc, &tools.river, None);
            }
            match &tools.river_draft {
                None => hint(ui, tr!("Click on land: where it springs. The water finds its way down.")),
                Some(draft) => {
                    ui.label(RichText::new(draft.summary()).strong());
                    hint(ui, tr!("Drag the river to guide it · click elsewhere: where it ends · right-click a point: remove it."));
                    ui.horizontal(|ui| {
                        let label = if tools.river.draw_only { tr!("Draw river") } else { tr!("Dig river") };
                        if crate::widgets::button(ui, theme::with_icon(Icon::Route, label)).on_hover_text(tr!("Enter")).clicked() {
                            tools.river_note = crate::tools::dig_draft(doc, tools);
                        }
                        if crate::widgets::button(ui, tr!("Cancel")).on_hover_text(tr!("Esc")).clicked() {
                            tools.river_draft = None;
                        }
                    });
                }
            }
            if let Some(note) = &tools.river_note {
                hint(ui, note);
            }
        }
        Tool::Flood | Tool::Water => water_settings(ui, tools, doc, tool),
        Tool::StampSlab => {
            slider_row(ui, tr!("Thickness"), |ui| {
                ui.add(crate::widgets::Field::new(&mut tools.slab_thickness, 1.0..=128.0).logarithmic(true).suffix(tr!(" blocks")))
            });
            ui.horizontal_wrapped(|ui| {
                crate::widgets::name_label(ui, tr!("Centre"), vec2(72.0, 18.0));
                ui.selectable_value(&mut tools.anchor, AnchorMode::AboveGround, tr!("Above ground"));
                ui.selectable_value(&mut tools.anchor, AnchorMode::Absolute, tr!("At height"));
            });
            match tools.anchor {
                AnchorMode::AboveGround => {
                    slider_row(ui, tr!("Offset"), |ui| {
                        crate::widgets::drag(ui, egui::DragValue::new(&mut tools.slab_offset)
                                .speed(0.5)
                                .custom_formatter(|v, _| format!("{v:.1}").trim_end_matches(".0").to_owned())
                                .suffix(tr!(" blocks")),
                        )
                    });
                    hint(ui, tr!("Negative: underground."));
                }
                AnchorMode::Absolute => {
                    slider_row(ui, tr!("Height"), |ui| {
                        crate::widgets::drag(ui, egui::DragValue::new(&mut tools.slab_height).speed(0.5).range(doc.dimension().min_y..=doc.dimension().max_y))
                    });
                }
            }
        }
        Tool::Build | Tool::Dig | Tool::Smooth3d => {
            hint(ui, tr!("Best in the 3D view."));
            let sculpted = doc.dimension().voxels.len();
            if sculpted > 0 {
                hint(ui, &tr!("{sculpted} sculpted chunks of 16³ blocks in this dimension.", sculpted));
            }
        }
        Tool::SelectRect | Tool::SelectEllipse | Tool::SelectLasso | Tool::SelectBrush => crate::select::settings(ui, tools, doc, blocks),
        Tool::Measure => crate::measure::settings(ui, tools, doc),
        Tool::TravelRange => crate::travel::settings(ui, tools),
        Tool::Spawn => {
            let [x, y, z] = doc.world.meta.spawn;
            hint(ui, &tr!("Now at x {x}, y {y}, z {z}. File ▸ World Information sets the numbers.", x, y, z));
        }
        Tool::Eyedropper | Tool::Smooth | Tool::EraseSlab | Tool::Pan => {}
    }

    // Which level the tool edits.
    if !matches!(tool, Tool::Pan | Tool::Measure | Tool::TravelRange | Tool::Spawn | Tool::Flood | Tool::Eyedropper | Tool::Structure | Tool::Building | Tool::Village | Tool::VillagePlan | Tool::BuildingPlace | Tool::Selection) && !tool.is_sculpt() && !tool.is_select() {
        section(ui, Icon::Layers, tr!("Level"));
        let levels: Vec<(String, LevelKind)> = doc.dimension().levels.iter().map(|l| (crate::i18n::tr_name(&l.name).to_owned(), l.kind)).collect();
        let pick = |ui: &mut Ui, doc: &mut Document| {
            // Its chevron and padding come on top of the width.
            let width = (ui.available_width() - 2.0 * ui.spacing().button_padding.x - ui.spacing().icon_width).min(ui.spacing().combo_width);
            crate::widgets::combo("active level")
                .width(width)
                .truncate()
                .selected_text(level_label(&levels[doc.active_level.min(levels.len() - 1)]))
                .show_ui(ui, |ui| {
                    for (i, l) in levels.iter().enumerate() {
                        ui.selectable_value(&mut doc.active_level, i, level_label(l));
                    }
                });
        };
        // In a narrow sidebar, the level under its label.
        if ui.available_width() < 72.0 + 110.0 {
            ui.label(tr!("Edit"));
            pick(ui, doc);
        } else {
            ui.horizontal(|ui| {
                crate::widgets::name_label(ui, tr!("Edit"), vec2(72.0, 18.0));
                pick(ui, doc);
            });
        }
        if doc.active_kind() != LevelKind::Ground && !matches!(tool, Tool::StampSlab | Tool::EraseSlab) {
            ui.horizontal(|ui| {
                crate::widgets::name_label(ui, tr!("Surface"), vec2(72.0, 18.0));
                ui.selectable_value(&mut tools.surface, SurfaceChoice::Top, tr!("Top"));
                ui.selectable_value(&mut tools.surface, SurfaceChoice::Bottom, tr!("Bottom"));
            });
        }
        if tool.needs_slab_level() && doc.active_kind() == LevelKind::Ground {
            ui.label(RichText::new(tr!("This tool edits a Solid or Carve level.")).color(pal.danger).size(12.0));
            // In a narrow panel, the Levels panel's short names: cut, the
            // long ones would read the same.
            let short = ui.available_width() < 220.0;
            ui.horizontal_wrapped(|ui| {
                let solid = if short { tr!("{glyph} Solid", glyph = theme::glyph(Icon::Plus)) } else { tr!("{glyph} Add solid level", glyph = theme::glyph(Icon::Plus)) };
                if crate::widgets::button(ui, solid).clicked() {
                    doc.add_level(LevelKind::Solid);
                }
                let carve = if short { tr!("{glyph} Carve", glyph = theme::glyph(Icon::Plus)) } else { tr!("{glyph} Add carve level", glyph = theme::glyph(Icon::Plus)) };
                if crate::widgets::button(ui, carve).clicked() {
                    doc.add_level(LevelKind::Carve);
                }
            });
        }
    }
}

// --------------------------------------------------------------- brushes --

/// A brush thumbnail button.
fn brush_button(ui: &mut Ui, texture: Option<egui::TextureId>, name: &str, selected: bool, size: f32) -> egui::Response {
    let pal = Palette::of(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(size, size), Sense::click());
    // A picture to click, named for screen readers (not a button of words).
    response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Image, true, selected, name));
    let fill = if selected {
        pal.accent_soft
    } else if response.hovered() {
        ui.visuals().widgets.hovered.weak_bg_fill
    } else {
        pal.header
    };
    let painter = ui.painter();
    painter.rect(rect, theme::TILE_RADIUS, fill, if selected { Stroke::new(1.5, pal.accent) } else { Stroke::NONE }, StrokeKind::Inside);
    match texture {
        Some(tex) => {
            painter.image(tex, rect.shrink(4.0), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        }
        None => {
            painter.text(rect.center(), egui::Align2::CENTER_CENTER, "…", egui::FontId::proportional(14.0), pal.weak);
        }
    }
    response
}

/// Pick a brush. Returns false while a custom brush is not loaded.
pub fn select_brush(tools: &mut ToolState, library: &BrushLibrary, source: BrushSource) -> bool {
    match library.brush(&source, &tools.brush) {
        Some(brush) => {
            tools.brush = brush;
            tools.brush_source = source;
            true
        }
        None => false,
    }
}

fn brush_grid(ui: &mut Ui, tools: &mut ToolState, library: &mut BrushLibrary, brushes: &[(BrushSource, String)], add: Option<&mut bool>) {
    let dark = ui.visuals().dark_mode;
    let ctx = ui.ctx().clone();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        for (source, name) in brushes {
            let texture = library.thumbnail(&ctx, source, dark);
            let selected = tools.brush_source == *source;
            let response = brush_button(ui, texture, name, selected, 44.0);
            let response = if response.hovered() {
                let shape = library.brush(source, &tools.brush);
                crate::cards::brush(response, name, &format!("{source:?}"), shape.as_ref())
            } else {
                response
            };
            if response.clicked() {
                select_brush(tools, library, source.clone());
            }
        }
        if let Some(add) = add {
            let r = icon_button(ui, Icon::Plus, false, 44.0)
                .on_hover_text(tr!("Add greyscale images as brushes"));
            *add |= r.clicked();
        }
    });
}

/// Ask for images and copy them into a group (Massif's own folder when
/// `group` is `None`).
fn add_brushes(library: &mut BrushLibrary, group: Option<&std::path::Path>, ctx: &egui::Context) -> Option<String> {
    let files = rfd::FileDialog::new()
        .set_title(tr!("Add brushes"))
        .add_filter(tr!("Images"), &["png", "jpg", "jpeg"])
        .pick_files()?;
    Some(match library.add_images(group, &files) {
        Ok(n) => {
            library.load_in_background(ctx);
            trn!("Added {n} brush", "Added {n} brushes", n = n)
        }
        Err(e) => tr!("Could not add the brushes: {e}", e),
    })
}

/// A category of brushes: built-in, a brush pack installed from the
/// Workshop, a group of the user's or a WorldPainter folder.
pub struct BrushCategory {
    pub key: String,
    pub icon: Icon,
    pub title: String,
    pub source: crate::asset_library::Source,
    pub brushes: Vec<(BrushSource, String)>,
    /// The folder of a group of images; whether it is one of Massif's.
    pub dir: Option<(std::path::PathBuf, bool)>,
}

impl BrushCategory {
    /// A group of the user's below their brushes folder: it renames and
    /// deletes.
    pub fn own_group(&self, library: &BrushLibrary) -> bool {
        self.dir.as_ref().is_some_and(|(dir, w)| *w && library.own_dir.as_ref().is_some_and(|o| o != dir && dir.starts_with(o)))
    }
}

/// Every category of brushes, in their own order: the shapes, the terrain
/// stamps by family, then the library's groups (Workshop packs, the
/// user's, WorldPainter's).
pub fn brush_categories(library: &BrushLibrary) -> Vec<BrushCategory> {
    use crate::asset_library::Source;
    let named = |list: &[BrushSource]| -> Vec<(BrushSource, String)> { list.iter().map(|s| (s.clone(), library.name(s))).collect() };
    let mut out = vec![
        BrushCategory { key: "basic".into(), icon: Icon::Circle, title: tr!("Basic").to_owned(), source: Source::BuiltIn, brushes: named(&BrushSource::BASIC), dir: None },
        BrushCategory { key: "more".into(), icon: Icon::Shapes, title: tr!("More shapes").to_owned(), source: Source::BuiltIn, brushes: named(&BrushSource::MORE), dir: None },
    ];
    for family in Family::ALL {
        let brushes = Stamp::ALL.iter().filter(|s| s.family() == family).map(|s| (BrushSource::Stamp(*s), crate::i18n::tr_name(s.label()).to_owned())).collect();
        out.push(BrushCategory { key: format!("stamps:{}", family.label()), icon: Icon::MountainSnow, title: crate::i18n::tr_name(family.label()).to_owned(), source: Source::BuiltIn, brushes, dir: None });
    }
    let packs = crate::workshop::installed(massif_core::package::Kind::BrushPack);
    for g in &library.groups {
        let pack = packs.iter().find(|p| g.dir.starts_with(&p.dir));
        let (icon, source) = match pack {
            Some(p) => (Icon::Package, Source::Workshop { id: p.id.to_string(), name: p.name.clone() }),
            None if g.writable => (Icon::Folder, Source::Folder(g.dir.clone())),
            None => (Icon::FolderOpen, Source::Folder(g.dir.clone())),
        };
        let brushes = g.entries.iter().map(|e| (e.source.clone(), e.name.clone())).collect();
        // Massif's brushes folder itself.
        let title = if library.own_dir.as_ref() == Some(&g.dir) { tr!("Your brushes").to_owned() } else { g.name.clone() };
        out.push(BrushCategory { key: format!("dir:{}", g.dir.display()), icon, title, source, brushes, dir: Some((g.dir.clone(), g.writable)) });
    }
    out
}

/// Every brush, in the categories the Asset Library arranges (its order,
/// those hidden left out), each folding here; then the commands for your
/// own.
pub fn brushes_panel(ui: &mut Ui, tools: &mut ToolState, library: &mut BrushLibrary, new_group: &mut Option<String>) -> Option<String> {
    use crate::asset_sections::{Header, header};
    let secs = brush_categories(library);
    let keys: Vec<String> = secs.iter().map(|s| s.key.clone()).collect();
    let shown = tools.brush_sections.arrange(&keys);
    // Massif's own groups, to move a brush to.
    let own: Vec<(String, std::path::PathBuf)> = library.groups.iter().filter(|g| g.writable).map(|g| (g.name.clone(), g.dir.clone())).collect();
    let mut moves: Vec<(std::path::PathBuf, std::path::PathBuf)> = Vec::new();
    let (mut feedback, mut changed) = (None, None);
    for (at, key) in shown.iter().enumerate() {
        let Some(sec) = secs.iter().find(|s| s.key == *key) else { continue };
        if tools.brush_sections.is_hidden(key) {
            continue;
        }
        let h = Header { key, icon: sec.icon, title: &sec.title, count: sec.brushes.len(), renamable: false, deletable: false, arrange: false };
        let top = ui.cursor().top();
        header(ui, "brushes", &h, at, shown.len(), &mut tools.brush_sections);
        if !tools.brush_sections.is_open(key) {
            continue;
        }
        match &sec.dir {
            None => brush_grid(ui, tools, library, &sec.brushes, None),
            Some((dir, writable)) => {
                let mut add = false;
                custom_brush_grid(ui, tools, library, &sec.brushes, writable.then_some(&mut add), &own, &mut moves);
                if add {
                    feedback = add_brushes(library, Some(dir), ui.ctx());
                }
                // A brush let go over one of Massif's groups goes into it.
                if *writable {
                    let whole = Rect::from_min_max(pos2(ui.min_rect().left(), top), pos2(ui.min_rect().right(), ui.cursor().top()));
                    if let Some(held) = egui::DragAndDrop::payload::<DraggedBrush>(ui.ctx())
                        && ui.ctx().pointer_latest_pos().is_some_and(|p| whole.contains(p))
                    {
                        if ui.input(|i| i.pointer.any_released()) {
                            egui::DragAndDrop::clear_payload(ui.ctx());
                            moves.push((held.0.clone(), dir.clone()));
                        } else {
                            let pal = Palette::of(ui);
                            ui.painter().rect_stroke(whole.expand(2.0), theme::TILE_RADIUS, Stroke::new(1.5, pal.accent), StrokeKind::Inside);
                        }
                    }
                }
            }
        }
    }
    for (file, to) in moves {
        changed = Some(match library.move_brush(&file, &to) {
            Ok(new) => {
                if tools.brush_source == BrushSource::Image(file.clone()) {
                    tools.brush_source = BrushSource::Image(new);
                }
                tr!("Moved the brush").to_owned()
            }
            Err(e) => tr!("Could not move the brush: {e}", e),
        });
    }
    if let Some(said) = changed {
        library.load_in_background(ui.ctx());
        feedback = Some(said);
    }
    if !library.is_loaded() {
        ui.horizontal_wrapped(|ui| {
            crate::loader::loader(ui, 16.0);
            hint(ui, tr!("Loading the brushes…"));
        });
    }
    if !library.errors.is_empty() {
        let pal = Palette::of(ui);
        ui.label(RichText::new(tr!("{n} image(s) could not be read", n = library.errors.len())).color(pal.danger).size(11.5)).on_hover_text(library.errors.join("\n"));
    }
    if let Some(f) = own_brush_commands(ui, library, new_group) {
        feedback = Some(f);
    }
    if crate::widgets::button(ui, theme::with_icon(Icon::LayoutGrid, tr!("Asset Library…"))).on_hover_text(tr!("Order, hide and rename these sections")).clicked() {
        tools.open_library = Some(crate::asset_library::Tab::Brushes);
    }
    feedback
}

/// The commands for your own brushes: add, make a group, open the
/// folder, read them again.
fn own_brush_commands(ui: &mut Ui, library: &mut BrushLibrary, new_group: &mut Option<String>) -> Option<String> {
    let mut feedback = None;
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        if crate::widgets::button(ui, theme::with_icon(Icon::Plus, tr!("Add brushes…"))).clicked() {
            feedback = add_brushes(library, None, ui.ctx());
        }
        if crate::widgets::button(ui, theme::with_icon(Icon::FolderPlus, tr!("New group…"))).clicked() {
            *new_group = Some(String::new());
        }
        if crate::widgets::button(ui, theme::with_icon(Icon::FolderOpen, tr!("Open the folder"))).clicked()
            && let Err(e) = library.open_folder()
        {
            feedback = Some(tr!("Could not open the brushes folder: {e}", e));
        }
        if ui
            .add_enabled(!library.is_loading(), egui::Button::new(theme::with_icon(Icon::RefreshCw, tr!("Reload"))))
            .clicked()
        {
            library.load_in_background(ui.ctx());
        }
    });
    if let Some(name) = new_group {
        let mut done = None;
        ui.horizontal(|ui| {
            let edit = ui.add(egui::TextEdit::singleline(name).hint_text(tr!("Group name")).desired_width(140.0));
            if !edit.has_focus() && name.is_empty() {
                edit.request_focus();
            }
            let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if crate::widgets::button(ui, tr!("Create")).clicked() || enter {
                done = Some(true);
            }
            if crate::widgets::button(ui, tr!("Cancel")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                done = Some(false);
            }
        });
        match done {
            Some(true) => {
                feedback = Some(match library.new_group(name) {
                    Ok(_) => {
                        library.load_in_background(ui.ctx());
                        tr!("Made the group “{trim}”", trim = name.trim())
                    }
                    Err(e) => tr!("Could not make the group: {e}", e),
                });
                *new_group = None;
            }
            Some(false) => *new_group = None,
            None => {}
        }
    }
    hint(
        ui,
        tr!("Greyscale images: white paints, black doesn't."),
    );
    feedback
}

/// A custom brush being dragged to another group: its image.
#[derive(Debug, Clone)]
struct DraggedBrush(std::path::PathBuf);

/// A group's brushes, as [`brush_grid`]; Massif's own can be dragged to
/// another of its groups, or moved by their menu (the moves asked go to
/// `moves`).
fn custom_brush_grid(ui: &mut Ui, tools: &mut ToolState, library: &mut BrushLibrary, brushes: &[(BrushSource, String)], add: Option<&mut bool>, own: &[(String, std::path::PathBuf)], moves: &mut Vec<(std::path::PathBuf, std::path::PathBuf)>) {
    let dark = ui.visuals().dark_mode;
    let ctx = ui.ctx().clone();
    let movable = add.is_some();
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        for (source, name) in brushes {
            let texture = library.thumbnail(&ctx, source, dark);
            let selected = tools.brush_source == *source;
            let mut response = brush_button(ui, texture, name, selected, 44.0);
            if let (true, BrushSource::Image(file)) = (movable, source) {
                response = response.interact(Sense::click_and_drag());
                if response.drag_started() {
                    egui::DragAndDrop::set_payload(&ctx, DraggedBrush(file.clone()));
                }
                response.context_menu(|ui| {
                    ui.label(RichText::new(tr!("Move to group")).size(11.0).color(Palette::of(ui).weak));
                    for (group, dir) in own {
                        let here = file.parent() == Some(dir.as_path());
                        if crate::widgets::button(ui, theme::with_icon(if here { Icon::Check } else { Icon::Folder }, group)).clicked() && !here {
                            moves.push((file.clone(), dir.clone()));
                            ui.close();
                        }
                    }
                });
            }
            let response = if response.hovered() {
                let shape = library.brush(source, &tools.brush);
                crate::cards::brush(response, name, &format!("{source:?}"), shape.as_ref())
            } else {
                response
            };
            if response.clicked() {
                select_brush(tools, library, source.clone());
            }
        }
        if let Some(add) = add {
            let r = icon_button(ui, Icon::Plus, false, 44.0).on_hover_text(tr!("Add greyscale images as brushes"));
            *add |= r.clicked();
        }
    });
}

/// Size, intensity and rotation of the brush, with a preview, then the
/// options that limit where it acts (WorldPainter's brush options).
#[allow(clippy::too_many_arguments)]
pub fn brush_settings(ui: &mut Ui, tools: &mut ToolState, library: &mut BrushLibrary, reg: &Registry, min_y: i32, max_y: i32, light: f32, heights: Option<&crate::doc::Heights>, sea: i32, sculpt_3d: bool, structures: &[std::sync::Arc<massif_core::structures::Structure>]) {
    let pal = Palette::of(ui);
    let dark = ui.visuals().dark_mode;
    ui.spacing_mut().slider_width = (ui.available_width() - label_width(ui) - 4.0 - 84.0).clamp(30.0, 260.0);
    let ctx = ui.ctx().clone();
    ui.horizontal(|ui| {
        let texture = library.preview(&ctx, &tools.brush_source, &tools.brush, dark);
        // Smaller in a narrow panel, to leave its words room on one line.
        let side = (ui.available_width() * 0.38).clamp(44.0, 76.0);
        let (rect, _) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
        ui.painter().rect_filled(rect, 8, pal.header);
        ui.painter()
            .image(texture, rect.shrink(4.0), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        ui.vertical(|ui| {
            ui.add_space(6.0);
            ui.label(RichText::new(library.name(&tools.brush_source)).bold().size(14.0));
            let kind = match tools.brush_source {
                BrushSource::Symmetric(..) => tr!("Built-in brush"),
                BrushSource::Stamp(_) => tr!("Terrain stamp"),
                BrushSource::Image(_) => tr!("Custom brush"),
            };
            hint(ui, kind);
            let r = tools.brush.radius.round();
            hint(ui, &tr!("{value} blocks across", value = 2.0 * r + 1.0));
        });
    });
    ui.add_space(4.0);
    let b = &mut tools.brush;
    slider_row(ui, tr!("Size"), |ui| {
        ui.add(crate::widgets::Field::new(&mut b.radius, 1.0..=crate::tools::max_radius(ui.ctx())).logarithmic(true).suffix(tr!(" radius")).max_decimals(0))
    });
    // In 3D Sculpt, the tools that shape matter take no more than their
    // reach: said by the size, in the accent when it is passed. Paint takes
    // whole columns, as on the map, at any size.
    let most = massif_core::voxel::MAX_SCULPT_RADIUS;
    if sculpt_3d && matches!(tools.tool.in_3d(), crate::tools::Use3d::Sculpt | crate::tools::Use3d::Smooth) {
        let over = tools.brush.radius > most;
        ui.horizontal(|ui| {
            ui.add_space(label_width(ui) + ui.spacing().item_spacing.x);
            ui.label(RichText::new(tr!("3D Sculpt takes {most:.0} at most", most)).size(11.5).color(if over { pal.accent } else { pal.weak }));
        });
    }
    let b = &mut tools.brush;
    slider_row(ui, tr!("Intensity"), |ui| {
        ui.add(
            crate::widgets::Field::new(&mut b.strength, 0.01..=1.0)
                .custom_formatter(|v, _| format!("{:.0}%", v * 100.0))
                .custom_parser(crate::widgets::parse_percent),
        )
    });
    let mut degrees = if b.rotation > 180.0 { b.rotation - 360.0 } else { b.rotation };
    let turned = slider_row(ui, tr!("Rotation"), |ui| {
        // No steps: the wheel turns the brush 5° (or 1°) at a time.
        ui.add(crate::widgets::Field::new(&mut degrees, -180.0..=180.0).suffix("°").max_decimals(0))
    });
    if turned {
        b.rotation = degrees.rem_euclid(360.0);
    }
    ui.add_space(2.0);
    hint(ui, tr!("Scroll: size · 1…0: intensity · Alt+scroll: turn"));
    // The Pencil, as WorldPainter's: a hard line, block after block.
    ui.add_space(4.0);
    crate::widgets::checkbox(ui, &mut tools.pencil, tr!("Pencil"))
        .on_hover_text(tr!("Draw a hard line at full strength that follows the mouse block after block, without a gap however fast it moves. One block wide, its blocks join by their sides, never only by a corner."));
    if tools.pencil {
        let mut width = tools.pencil_width.max(1) as f32;
        let changed = slider_row(ui, tr!("Width"), |ui| ui.add(crate::widgets::Field::new(&mut width, 1.0..=31.0).suffix(tr!(" blocks")).max_decimals(0)));
        if changed {
            // Odd widths: the line is centred on its blocks.
            let (w, old) = ((width.round() as u16).max(1), tools.pencil_width);
            tools.pencil_width = (if w < old { w.saturating_sub(1).max(1) | 1 } else { w | 1 }).min(31);
        }
    }
    crate::widgets::checkbox(ui, &mut tools.show_strength, tr!("Strength on the map"))
        .on_hover_text(tr!("Under the pointer, lighter where the brush presses harder. Its lines at a quarter, a half and three quarters of its strength show either way."));

    // ---- options ---------------------------------------------------------
    let f = &mut tools.filter;
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(tr!("Options")).bold());
        if f.is_active() {
            ui.label(RichText::new(theme::glyph(Icon::Funnel).to_string()).color(pal.accent))
                .on_hover_text(tr!("A filter is on: the brushes only act where it lets them"));
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                if ui.small_button(tr!("Reset")).on_hover_text(tr!("Act everywhere again")).clicked() {
                    *f = massif_core::filter::Filter::default();
                }
            });
        }
    });

    section(ui, Icon::ArrowUpDown, tr!("Height limits"));
    height_limits(ui, f, heights, min_y, max_y, sea);

    section(ui, Icon::Layers, tr!("What is on the map"));
    tools.filter_list_open = false;
    let f = &mut tools.filter;
    let mut lists = FilterList { sort: &mut tools.filter_sort, recent: &mut tools.filter_recent, used: tools.filter_used.as_deref(), pick: &mut tools.filter_pick, open: &mut tools.filter_list_open };
    match_list(ui, tr!("only on"), &mut f.only_on, reg, "only on", &mut lists, true);
    match_list(ui, tr!("except on"), &mut f.except_on, reg, "except on", &mut lists, false);

    section(ui, Icon::TrendingUp, tr!("Slope"));
    ui.horizontal(|ui| {
        crate::widgets::checkbox(ui, &mut f.slope_above, tr!("above"));
        crate::widgets::checkbox(ui, &mut f.slope_below, tr!("below"));
        crate::widgets::drag_enabled(ui, f.slope_above || f.slope_below, egui::DragValue::new(&mut f.slope).range(0.0..=90.0).speed(0.5).suffix("°"),
        );
    });

    section(ui, Icon::Compass, tr!("Facing"));
    ui.horizontal(|ui| {
        facing_dial(ui, f);
        ui.vertical(|ui| {
            crate::widgets::checkbox(ui, &mut f.facing_on, tr!("only slopes facing"))
                .on_hover_text(tr!("Only slopes facing this way."));
            ui.horizontal(|ui| {
                crate::widgets::drag_enabled(ui, f.facing_on, egui::DragValue::new(&mut f.facing)
                        .range(0.0..=360.0)
                        .speed(1.0)
                        .max_decimals(0)
                        .suffix("°")
                        .custom_formatter(|v, _| format!("{} {:.0}", compass(v as f32), v)),
                );
                ui.label("±");
                crate::widgets::drag_enabled(ui, f.facing_on, egui::DragValue::new(&mut f.facing_spread).range(5.0..=180.0).speed(1.0).max_decimals(0).suffix("°"));
            });
            ui.horizontal(|ui| {
                if ui
                    .small_button(theme::with_icon(Icon::Sun, tr!("Sun")))
                    .on_hover_text(tr!("The slopes the light of the map falls on (R and L turn it)"))
                    .clicked()
                {
                    f.facing_on = true;
                    f.facing = light.rem_euclid(360.0);
                }
                if ui
                    .small_button(theme::with_icon(Icon::Moon, tr!("Shade")))
                    .on_hover_text(tr!("The slopes turned away from the light of the map"))
                    .clicked()
                {
                    f.facing_on = true;
                    f.facing = (light + 180.0).rem_euclid(360.0);
                }
            });
        });
    });
    f.facing = f.facing.rem_euclid(360.0);

    section(ui, Icon::Waves, tr!("Curvature"));
    ui.horizontal(|ui| {
        crate::widgets::checkbox(ui, &mut f.hollows, tr!("hollows")).on_hover_text(tr!("Columns lower than the ones around them"));
        crate::widgets::checkbox(ui, &mut f.bumps, tr!("bumps")).on_hover_text(tr!("Columns higher than the ones around them"));
    });
    let on = f.hollows || f.bumps;
    ui.horizontal(|ui| {
        crate::widgets::drag_enabled(ui, on, egui::DragValue::new(&mut f.depth).range(0.1..=64.0).speed(0.1).max_decimals(1));
        ui.label(tr!("blocks deep"));
        crate::widgets::drag_enabled(ui, on, egui::DragValue::new(&mut f.radius).range(1..=64));
        ui.label(tr!("blocks around"));
    });

    section(ui, Icon::Ruler, tr!("Distance"));
    crate::keep_away_ui::keep_away_editor(ui, &mut f.keep_away, reg, &|| crate::keep_away_ui::structure_blocks(structures), "brush keep away", true);
    crate::keep_away_ui::only_near_editor(ui, &mut f.only_near, reg, &|| crate::keep_away_ui::structure_blocks(structures), "brush only near");
}

/// The pattern of the Paint tool: its shape, its terrains and their
/// weights, and a picture of it.
/// Whether a file holds an object Massif reads (by its extension).
pub fn is_object_file(path: &std::path::Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| massif_objects::EXTENSIONS.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// Read objects from files into the world: into layer `into`, or a new
/// layer named after them, which becomes the one painted. The game's
/// colours are given to their blocks when its blocks are loaded. Returns
/// what was read, to say.
pub fn import_objects(doc: &mut Document, tools: &mut ToolState, files: &[std::path::PathBuf], into: Option<u16>, catalogue: Option<&massif_assets::Catalogue>) -> String {
    let reg = &mut doc.world.registry;
    let mut added = Vec::new();
    let mut failed = Vec::new();
    let mut formats: Vec<&str> = Vec::new();
    let mut left_out = 0;
    for path in files {
        match massif_objects::read(path) {
            Ok(mut imported) => {
                let o = &mut imported.object;
                o.colors = o
                    .palette
                    .iter()
                    .map(|state| match catalogue.and_then(|c| c.block(state)) {
                        // Trunks show their bark; the rest, its top.
                        Some(b) if state.contains("log") || state.contains("wood") || state.contains("stem") => b.side_color,
                        Some(b) => b.color,
                        None => massif_core::objects::guess_color(state),
                    })
                    .collect();
                if !formats.contains(&imported.format) {
                    formats.push(imported.format);
                }
                left_out += imported.left_out;
                reg.objects.push(imported.object);
                added.push((reg.objects.len() - 1) as u32);
            }
            Err(e) => failed.push(format!("{}: {e}", path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default())),
        }
    }
    if !added.is_empty() {
        match into.and_then(|n| n.checked_sub(1)).and_then(|k| reg.object_layers.get_mut(k as usize)).filter(|l| !l.removed) {
            Some(layer) => layer.objects.extend(added.iter().map(|&k| (k, 1))),
            None => {
                let name = if added.len() == 1 { reg.objects[added[0] as usize].name.clone() } else { tr!("{name} and {value} more", name = reg.objects[added[0] as usize].name, value = added.len() - 1) };
                let mut layer = massif_core::objects::ObjectLayerDef::new(&name, &added, reg);
                // Trees of one's own, spaced by their canopies.
                layer.spacing_mode = massif_core::objects::Spacing::Canopy;
                tools.object_layer = reg.add_object_layer(layer);
            }
        }
        doc.mark_changed();
        if tools.tool != Tool::Objects {
            tools.select(Tool::Objects);
        }
    }
    let mut note = match added.len() {
        0 => String::new(),
        1 => tr!("Read 1 object ({join})", join = formats.join(", ")),
        n => tr!("Read {n} objects ({join})", join = formats.join(", "), n),
    };
    if left_out > 0 {
        note.push_str(&tr!(" · {left_out} blocks of unknown numbers left out", left_out));
    }
    if !failed.is_empty() {
        if !note.is_empty() {
            note.push_str(" · ");
        }
        note.push_str(&tr!("Could not read {join}", join = failed.join("; ")));
    }
    tools.objects_note = Some(note.clone());
    note
}

/// A picture of an object: its blocks seen from a corner, the nearest
/// drawn last.
pub fn object_picture(def: &massif_core::objects::ObjectDef) -> egui::ColorImage {
    let [w, h, l] = def.size.map(|s| s as usize);
    // Very large objects: seen from above.
    if w * h * l > 1 << 21 {
        let tops = def.top_view();
        let pixels = tops.iter().map(|&(k, y)| if k == 0 { Color32::TRANSPARENT } else { theme::scale(theme::rgb(def.color(k)), 0.7 + 0.3 * y as f32 / h.max(1) as f32) }).collect();
        return egui::ColorImage::new([w, l], pixels);
    }
    let (iw, ih) = ((w + l) * 2 + 2, w + l + 2 * h + 2);
    let mut pixels = vec![Color32::TRANSPARENT; iw * ih];
    let mut put = |x: usize, y: usize, c: Color32| {
        if x < iw && y < ih {
            pixels[y * iw + x] = c;
        }
    };
    for d in 0..w + l {
        for y in 0..h {
            for x in d.saturating_sub(l - 1)..=d.min(w - 1) {
                let z = d - x;
                let k = def.at(x, y, z);
                if k == 0 {
                    continue;
                }
                let c = theme::rgb(def.color(k));
                let sx = (x + l - 1 - z) * 2;
                let sy = x + z + 2 * (h - 1 - y);
                // Top lit, the sides darker.
                for (dx, dy, f) in [(0, 0, 1.12), (1, 0, 1.12), (2, 0, 1.12), (3, 0, 1.12), (0, 1, 1.12), (1, 1, 1.12), (2, 1, 1.12), (3, 1, 1.12), (0, 2, 0.82), (1, 2, 0.82), (2, 2, 0.64), (3, 2, 0.64), (0, 3, 0.82), (1, 3, 0.82), (2, 3, 0.64), (3, 3, 0.64)] {
                    put(sx + dx, sy + dy, theme::scale(c, f));
                }
            }
        }
    }
    egui::ColorImage::new([iw, ih], pixels)
}

/// The picture of an object with its blocks' textures, as the inventory
/// shows a block: each block a cube of its top and side textures, `s`
/// pixels wide (a thin one, a fence, a wall, a mod's branch, half as wide),
/// laid from the back to the front. A block the catalogue does not know is
/// a cube of the object's colour for it.
pub fn object_picture_textured(def: &massif_core::objects::ObjectDef, cat: &massif_assets::Catalogue, s: usize) -> egui::ColorImage {
    let [w, h, l] = def.size.map(|s| s as usize);
    let s = s.max(4) & !3;
    // The cube of each block of the palette, and where in a cell it goes.
    let sprites: Vec<(Vec<u8>, usize, usize)> = (0..def.palette.len())
        .map(|k| {
            let state = &def.palette[k];
            let id = state.split('[').next().unwrap_or(state);
            let leafy = id.ends_with("leaves") || id.ends_with("needles") || id.contains("leaf");
            match cat.block(id) {
                Some(b) => {
                    let size = if b.full_cube || leafy { s } else { s / 2 };
                    (massif_assets::cube_icon(cat, b, size), size, (s - size) / 2)
                }
                None => {
                    let c = def.color(k as u16);
                    let size = if leafy || id.ends_with("_log") || id.ends_with("_wood") { s } else { s / 2 };
                    (massif_assets::cube_of(None, None, [c, c], size), size, (s - size) / 2)
                }
            }
        })
        .collect();
    // What lies under the foot is in the ground: only the top of its
    // highest layer shows.
    let foot = (def.anchor[1] as usize).min(h);
    let base = foot.saturating_sub(1);
    let (iw, ih) = ((w + l) * s / 2 + s / 2, (w + l) * s / 4 + (h - base) * s / 2 + s / 2);
    let mut rgba = vec![0u8; iw * ih * 4];
    for d in 0..w + l {
        for y in base..h {
            for x in d.saturating_sub(l - 1)..=d.min(w - 1) {
                let z = d - x;
                let k = def.at(x, y, z) as usize;
                if k == 0 {
                    continue;
                }
                // Hidden on its three sides seen.
                let solid = |x: usize, y: usize, z: usize| x < w && y < h && z < l && def.at(x, y, z) != 0;
                if solid(x + 1, y, z) && solid(x, y + 1, z) && solid(x, y, z + 1) {
                    continue;
                }
                let Some((sprite, size, at)) = sprites.get(k) else { continue };
                let under = y < foot;
                let (ox, oy) = ((x + l - 1 - z) * s / 2 + at, (x + z) * s / 4 + (h - 1 - y) * s / 2 + at);
                for sy in 0..*size {
                    for sx in 0..*size {
                        let i = (sy * size + sx) * 4;
                        if sprite[i + 3] < 128 {
                            continue;
                        }
                        // (Its top face only: above the sides' upper edges.)
                        if under && 4 * sy >= *size + 2 * sx.min(*size - sx) {
                            continue;
                        }
                        let (px, py) = (ox + sx, oy + sy);
                        if px < iw && py < ih {
                            let o = (py * iw + px) * 4;
                            rgba[o..o + 3].copy_from_slice(&sprite[i..i + 3]);
                            rgba[o + 3] = 255;
                        }
                    }
                }
            }
        }
    }
    egui::ColorImage::from_rgba_unmultiplied([iw, ih], &rgba)
}

/// The picture of object `k`, made once.
pub(crate) fn object_texture(ui: &Ui, k: usize, def: &massif_core::objects::ObjectDef) -> egui::TextureHandle {
    let id = egui::Id::unique(("object picture", k));
    let key = (def.name.clone(), def.size, def.blocks.len(), def.colors.len());
    if let Some((cached, t)) = ui.ctx().data(|d| d.get_temp::<((String, [u16; 3], usize, usize), egui::TextureHandle)>(id))
        && cached == key
    {
        return t;
    }
    let t = ui.ctx().load_texture(format!("object {k}"), object_picture(def), egui::TextureOptions::NEAREST);
    ui.ctx().data_mut(|d| d.insert_temp(id, (key, t.clone())));
    t
}

/// The object layers of the world, and the one painted: its objects and
/// how they stand.
fn object_settings(ui: &mut Ui, tools: &mut ToolState, doc: &mut Document, blocks: &mut BlockLibrary) {
    let pal = Palette::of(ui);
    let before = (doc.world.registry.object_layers.clone(), doc.world.registry.objects.len());
    let pick = |title: &str| {
        rfd::FileDialog::new()
            .set_title(title)
            .add_filter(tr!("Schematics"), &massif_objects::EXTENSIONS)
            .pick_files()
            .unwrap_or_default()
    };
    if crate::widgets::button(ui, theme::with_icon(Icon::FolderOpen, tr!("Import objects…")))
        .on_hover_text(tr!("Sponge .schem, MCEdit .schematic, Axiom .bp, Litematica .litematic, structure .nbt"))
        .clicked()
    {
        let files = pick(tr!("Import objects"));
        if !files.is_empty() {
            import_objects(doc, tools, &files, None, blocks.catalogue.as_deref());
        }
    }
    if crate::widgets::button(ui, theme::with_icon(Icon::TreeDeciduous, tr!("Grow trees…"))).on_hover_text(tr!("Trees grown from a few settings, in as many variants as you like")).clicked() {
        tools.grow_trees = true;
    }
    hint(ui, tr!("Trees, rocks, ruins from .schem, .schematic, .bp, .litematic or .nbt files — or drop them on the window. Every layer of the map: the Layers panel."));
    if let Some(note) = &tools.objects_note {
        ui.label(RichText::new(note).size(11.5).color(if note.contains("Could not") { pal.danger } else { pal.weak }));
    }

    // The layers to choose from.
    let mut picked = None;
    ui.spacing_mut().item_spacing.y = 2.0;
    for (k, layer) in doc.world.registry.object_layers.iter().enumerate() {
        if layer.removed {
            continue;
        }
        let n = k as u16 + 1;
        let selected = tools.object_layer == n;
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
        painter.rect(dot, 3, theme::rgb(layer.color), Stroke::new(1.0, Color32::from_black_alpha(60)), StrokeKind::Inside);
        painter.text(rect.left_center() + vec2(26.0, 0.0), egui::Align2::LEFT_CENTER, &layer.name, egui::FontId::proportional(12.5), pal.text);
        let count = layer.objects.len();
        painter.text(rect.right_center() - vec2(8.0, 0.0), egui::Align2::RIGHT_CENTER, trn!("{n} object", "{n} objects", n = count), egui::FontId::proportional(11.0), pal.weak);
        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, &layer.name));
        if response.clicked() {
            picked = Some(n);
        }
    }
    ui.spacing_mut().item_spacing.y = 4.0;
    if let Some(n) = picked {
        tools.object_layer = n;
    }

    object_layer_editor(ui, tools, doc, blocks);
    if (doc.world.registry.object_layers.clone(), doc.world.registry.objects.len()) != before {
        doc.mark_changed();
    }
}

/// The settings of the object layer picked (`tools.object_layer`), as Tool
/// Settings shows them, its objects listed under them.
pub fn object_layer_editor(ui: &mut Ui, tools: &mut ToolState, doc: &mut Document, blocks: &mut BlockLibrary) {
    object_layer_settings(ui, tools, doc, blocks, true);
}

/// [`object_layer_editor`]; without its objects (`list` false) where the
/// layer's window lists them beside.
pub fn object_layer_settings(ui: &mut Ui, tools: &mut ToolState, doc: &mut Document, blocks: &mut BlockLibrary, list: bool) {
    let pal = Palette::of(ui);
    let before = (doc.world.registry.object_layers.clone(), doc.world.registry.objects.len());
    let pick = |title: &str| {
        rfd::FileDialog::new()
            .set_title(title)
            .add_filter(tr!("Schematics"), &massif_objects::EXTENSIONS)
            .pick_files()
            .unwrap_or_default()
    };
    // The selected layer.
    let k = tools.object_layer.checked_sub(1).map(|k| k as usize);
    if k.and_then(|k| doc.world.registry.object_layers.get(k)).is_none_or(|l| l.removed) {
        if doc.world.registry.object_layers.iter().all(|l| l.removed) {
            hint(ui, tr!("No objects yet: import some to paint them."));
        }
        return;
    }
    let k = k.expect("checked above");
    let reg = &mut doc.world.registry;
    let sizes: Vec<(u16, String)> = crate::tree_sizes::live(reg).map(|(n, t)| (n, crate::tree_sizes::name_of(t))).collect();
    let objects = std::mem::take(&mut reg.objects);
    let layer = &mut reg.object_layers[k];
    ui.add_space(4.0);
    section(ui, Icon::TreePine, &layer.name.clone());
    ui.horizontal(|ui| {
        crate::widgets::name_label(ui, tr!("Name"), vec2(72.0, 18.0));
        ui.add(egui::TextEdit::singleline(&mut layer.name).desired_width((ui.available_width() - 40.0).max(60.0)));
        let mut c = Color32::from_rgb(layer.color[0], layer.color[1], layer.color[2]);
        if egui::color_picker::color_edit_button_srgba(ui, &mut c, egui::color_picker::Alpha::Opaque).on_hover_text(tr!("Its colour in the list")).changed() {
            layer.color = [c.r(), c.g(), c.b()];
        }
    });
    // Spaced by their canopies, or on a grid.
    use massif_core::objects::Spacing;
    ui.horizontal(|ui| {
        crate::widgets::name_label(ui, tr!("Spaced"), vec2(72.0, 18.0));
        if let Some(c) = crate::widgets::button_group_named(ui, "object spacing", &[tr!("By canopy"), tr!("On a grid")], &[tr!("Neighbours stand as far apart as their canopies' radii added: crowns touch at full density, narrow and wide ones mixed"), tr!("One object at most in each square of the spacing, whatever its size, as WorldPainter places them")], &[layer.spacing_mode == Spacing::Canopy, layer.spacing_mode == Spacing::Grid]) {
            layer.spacing_mode = if c == 0 { Spacing::Canopy } else { Spacing::Grid };
        }
    });
    if layer.spacing_mode == Spacing::Canopy {
        tip_row(ui, tr!("Least gap"), tr!("The least distance between two trunks, in blocks: very narrow trees never stand closer"), |ui| {
            ui.add(crate::widgets::Field::new(&mut layer.min_gap, 1..=32).suffix(tr!(" blocks")).max_decimals(0))
        });
    } else {
        tip_row(ui, tr!("Spacing"), tr!("One object at most in each square of this side"), |ui| {
            ui.add(crate::widgets::Field::new(&mut layer.spacing, 2..=256).suffix(tr!(" blocks")).max_decimals(0))
        });
    }
    tip_row(ui, tr!("Density"), tr!("Share of those squares where one stands"), |ui| {
        ui.add(
            crate::widgets::Field::new(&mut layer.density, 0.0..=1.0)
                .custom_formatter(|v, _| format!("{:.0}%", v * 100.0))
                .custom_parser(crate::widgets::parse_percent),
        )
    });
    tip_row(ui, tr!("Sink"), tr!("How many blocks into the ground they go (rocks bedded in)"), |ui| {
        ui.add(crate::widgets::Field::new(&mut layer.sink, -16..=32).suffix(tr!(" blocks")).max_decimals(0))
    });
    // The density of each tree size, a share of the layer's.
    section(ui, Icon::ChartNoAxesColumnIncreasing, tr!("Density of each size"));
    for (n, name) in &sizes {
        let k = *n as usize - 1;
        let mut share = layer.size_density.get(k).copied().unwrap_or(1.0);
        let changed = tip_row(ui, name, tr!("A share of the layer's density for its trees of this size: where it is painted, and among the others where no size is"), |ui| {
            ui.add(
                crate::widgets::Field::new(&mut share, 0.0..=1.0)
                    .custom_formatter(|v, _| format!("{:.0}%", v * 100.0))
                    .custom_parser(crate::widgets::parse_percent),
            )
        });
        if changed {
            if layer.size_density.len() <= k {
                layer.size_density.resize(k + 1, 1.0);
            }
            layer.size_density[k] = share;
            // All at 100%: as without them.
            while layer.size_density.last() == Some(&1.0) {
                layer.size_density.pop();
            }
        }
    }
    // Sizes of one's own, made where they are used.
    let new_size = crate::widgets::button(ui, theme::with_icon(Icon::Plus, tr!("New size"))).on_hover_text(tr!("A size of your own (Tiny, Forest…): rename it and paint it with Tree sizes")).clicked();
    ui.horizontal(|ui| {
        crate::widgets::checkbox(ui, &mut layer.rotate, tr!("Turn at random")).on_hover_text(tr!("A quarter turn picked for each"));
        crate::widgets::checkbox(ui, &mut layer.mirror, tr!("Mirror")).on_hover_text(tr!("Half of them mirrored"));
    });
    ui.horizontal(|ui| {
        crate::widgets::checkbox(ui, &mut layer.soil_only, tr!("Only on soil")).on_hover_text(tr!("Grass, dirt, podzol, moss, mud…"));
        crate::widgets::checkbox(ui, &mut layer.underwater, tr!("Under water")).on_hover_text(tr!("Coral, wrecks: in the water rather than the air"));
    });
    crate::widgets::checkbox(ui, &mut layer.replace, tr!("Replace the ground")).on_hover_text(tr!("Their blocks take the place of the ground they reach; otherwise only of air, water and plants"));
    // Base or sub-canopy.
    let mut role = None;
    ui.horizontal(|ui| {
        crate::widgets::name_label(ui, tr!("Canopy"), vec2(72.0, 18.0));
        if let Some(c) = crate::widgets::button_group(ui, "canopy", &[tr!("Base"), tr!("Sub-canopy")], &[!layer.understory, layer.understory])
            && (c == 1) != layer.understory
        {
            role = Some(c == 1);
        }
    });
    hint(
        ui,
        if layer.understory {
            tr!("Grows under the canopy of the base layer painted on the same blocks (hazel, holly, bushes), in the air its trees leave. A block has one sub-canopy layer: painting another takes its place.")
        } else {
            tr!("A block has one base tree layer: painting another over it takes its place. A sub-canopy layer shares its blocks.")
        },
    );

    let mut add = false;
    if list {
        section(ui, Icon::Boxes, &tr!("Objects · {n}", n = layer.objects.len()));
        reg.objects = objects;
        crate::object_list::object_list(ui, reg, k);
        let objects = std::mem::take(&mut reg.objects);
        let layer = &mut reg.object_layers[k];
        ui.horizontal(|ui| {
            add = crate::widgets::button(ui, theme::with_icon(Icon::Plus, tr!("Add objects…"))).on_hover_text(tr!("Read more files into this layer")).clicked();
            if crate::widgets::button(ui, theme::with_icon(Icon::TreeDeciduous, tr!("Grow trees…"))).on_hover_text(tr!("Trees grown from a few settings, added to this layer or a new one")).clicked() {
                tools.grow_trees = true;
            }
        });
        if layer.objects.is_empty() {
            hint(ui, tr!("Nothing stands yet: add objects."));
        }
        reg.objects = objects;
    } else {
        reg.objects = objects;
    }
    let objects = std::mem::take(&mut reg.objects);
    let layer = &mut reg.object_layers[k];
    ui.add_space(6.0);
    let removed = ui
        .button(RichText::new(theme::with_icon(Icon::Trash2, tr!("Remove this layer"))).color(pal.danger))
        .on_hover_text(tr!("Nothing stands where it was painted any more"))
        .clicked();
    if removed {
        layer.removed = true;
    }
    reg.objects = objects;
    if new_size {
        crate::tree_sizes::add(reg);
    }
    if removed {
        tools.object_layer = reg.object_layers.iter().position(|l| !l.removed).map_or(0, |k| k as u16 + 1);
    }
    // What is painted of it moves to the sub-canopy, or back to the base,
    // as one step to undo.
    if let Some(under) = role {
        reg.object_layers[k].understory = under;
        let (n, levels) = (k as u16 + 1, doc.dimension().levels.len());
        doc.history.begin(if under { tr!("Sub-canopy layer") } else { tr!("Base tree layer") }, doc.dim);
        for level in 0..levels {
            massif_core::ops::move_object_layer(&mut doc.history.edit(&mut doc.world, level), n, under);
        }
        doc.history.commit();
    }
    if add {
        let files = pick(tr!("Add objects"));
        if !files.is_empty() {
            import_objects(doc, tools, &files, Some(k as u16 + 1), blocks.catalogue.as_deref());
        }
    }
    if (doc.world.registry.object_layers.clone(), doc.world.registry.objects.len()) != before {
        doc.mark_changed();
    }
}

/// Plants offered when the game's blocks are not loaded.
const COMMON_PLANTS: [&str; 24] = [
    "minecraft:short_grass",
    "minecraft:tall_grass",
    "minecraft:fern",
    "minecraft:large_fern",
    "minecraft:dandelion",
    "minecraft:poppy",
    "minecraft:blue_orchid",
    "minecraft:allium",
    "minecraft:azure_bluet",
    "minecraft:red_tulip",
    "minecraft:oxeye_daisy",
    "minecraft:cornflower",
    "minecraft:lily_of_the_valley",
    "minecraft:sunflower",
    "minecraft:lilac",
    "minecraft:rose_bush",
    "minecraft:peony",
    "minecraft:dead_bush",
    "minecraft:brown_mushroom",
    "minecraft:red_mushroom",
    "minecraft:sweet_berry_bush",
    "minecraft:moss_carpet",
    "minecraft:snow[layers=1]",
    "minecraft:seagrass",
];

/// A row of a cover's blocks: its name, and its properties when it has
/// any (`Snow · layers=3`).
pub fn plant_label(state: &str) -> String {
    match state.split_once('[') {
        Some((_, props)) => format!("{} · {}", plant_name(state), props.trim_end_matches(']').replace(',', ", ")),
        None => plant_name(state),
    }
}

/// `minecraft:oxeye_daisy[x=y]` → `Oxeye daisy`.
pub fn plant_name(state: &str) -> String {
    let name = state.split('[').next().unwrap_or(state);
    let short = name.strip_prefix("minecraft:").unwrap_or(name).replace('_', " ");
    let mut c = short.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// The tree sizes to paint: a click picks one; under them, the map's
/// sizes to edit (their names, colours and spacings) and one's own to add.
fn tree_size_settings(ui: &mut Ui, tools: &mut ToolState, doc: &mut Document) {
    if let Some(n) = crate::tree_sizes::swatches(ui, &doc.world.registry, 26.0, Some(tools.tree_size), true) {
        tools.tree_size = n;
    }
    hint(ui, tr!("Paint the sizes first, then a species over them (one object layer, such as Oaks): where Small trees is marked, only its small oaks stand. Each object's size is set in its layer's settings (Auto: guessed from its height); where a layer has none of a size, the nearest one."));
    ui.add_space(4.0);
    crate::widgets::well(ui, |ui| {
        crate::widgets::row(ui, tr!("Show over the map with every tool"), |ui| {
            crate::widgets::switch(ui, &mut tools.show_sizes);
        });
    });
    ui.add_space(6.0);
    section(ui, Icon::ChartNoAxesColumnIncreasing, tr!("Sizes of this map"));
    if crate::tree_sizes::editor(ui, &mut doc.world.registry) {
        doc.mark_changed();
    }
    hint(ui, tr!("How far apart trees stand, by their canopies or on a grid, and the density of each size are set in each object layer's settings."));
}

/// The name of annotation colour `n`: one of the fifteen's, or for one of
/// the map's own, its colour in hexadecimal.
pub fn annotation_label(n: u16, palette: &massif_core::annotations::AnnotationPalette) -> String {
    if n <= massif_core::annotations::PRESETS {
        return annotation_name(n).to_owned();
    }
    if let Some((_, layer)) = palette.layers().find(|(k, _)| *k == n) {
        return layer.name.clone();
    }
    let c = palette.color(n).unwrap_or([0; 3]);
    format!("#{:02X}{:02X}{:02X}", c[0], c[1], c[2])
}

/// The name of annotation colour `n` (1 to 15).
pub fn annotation_name(n: u16) -> &'static str {
    match n {
        1 => tr!("White"),
        2 => tr!("Orange"),
        3 => tr!("Magenta"),
        4 => tr!("Light blue"),
        5 => tr!("Yellow"),
        6 => tr!("Lime"),
        7 => tr!("Pink"),
        8 => tr!("Light grey"),
        9 => tr!("Cyan"),
        10 => tr!("Purple"),
        11 => tr!("Blue"),
        12 => tr!("Brown"),
        13 => tr!("Green"),
        14 => tr!("Red"),
        _ => tr!("Black"),
    }
}

/// The colours of annotations as swatches `size` points wide, the fifteen
/// then the map's own, the one of `picked` ringed; returns the one clicked.
/// `sorted`: the annotation layers sorted into a palette are offered too
/// (the Layers panel lists them in their palettes instead).
pub fn annotation_swatches(ui: &mut Ui, size: f32, picked: Option<u16>, palette: &massif_core::annotations::AnnotationPalette, sorted: bool) -> Option<u16> {
    let pal = Palette::of(ui);
    let mut clicked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(size / 6.0, size / 6.0);
        for n in palette.numbers().filter(|&n| sorted || !palette.in_palette(n)) {
            let Some(color) = palette.color(n) else { continue };
            let color = &color;
            let name = annotation_label(n, palette);
            let name = name.as_str();
            let (rect, response) = ui.allocate_exact_size(vec2(size, size), Sense::click());
            response.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, picked == Some(n), name));
            let painter = ui.painter();
            let radius = theme::TILE_RADIUS / 2;
            // A hairline around each, so that black shows on a dark panel
            // and white on a light one.
            painter.rect(rect.shrink(size / 8.0), radius, theme::rgb(*color), Stroke::new(1.0, pal.border), StrokeKind::Inside);
            if picked == Some(n) {
                painter.rect_stroke(rect, radius, Stroke::new(2.0, pal.accent), StrokeKind::Inside);
            } else if response.hovered() {
                painter.rect_stroke(rect, radius, Stroke::new(1.0, pal.text), StrokeKind::Inside);
            }
            if response.on_hover_text(name).clicked() {
                clicked = Some(n);
            }
        }
    });
    clicked
}

/// The Annotations tool: brush or curve, the colours to annotate with (a
/// click picks one; the map's own made with the colour picker), the
/// opacity of the one picked, and how curves are drawn.
fn annotation_settings(ui: &mut Ui, tools: &mut ToolState, doc: &mut Document) {
    use massif_core::annotations::PRESETS;
    use massif_core::curve::Interp;
    ui.horizontal(|ui| {
        if let Some(k) = crate::widgets::button_group(ui, "annotation shape", &[tr!("Brush"), tr!("Curve")], &[!tools.annotation_curve, tools.annotation_curve]) {
            tools.annotation_curve = k == 1;
            if !tools.annotation_curve {
                tools.curve_draft = None;
            }
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| annotations_eye(ui, tools));
    });
    if tools.annotation_curve {
        ui.add_space(6.0);
        let c = &mut tools.curve;
        let kinds = [Interp::CatmullRom, Interp::Bezier, Interp::Polyline];
        if let Some(k) = crate::widgets::button_group(ui, "curve kind", &[tr!("Smooth"), tr!("Bézier"), tr!("Straight")], &kinds.map(|k| k == c.interp)) {
            c.interp = kinds[k];
        }
        ui.add_space(6.0);
        crate::widgets::well(ui, |ui| {
            crate::widgets::row(ui, tr!("Start width"), |ui| {
                ui.add(crate::widgets::Field::new(&mut c.width, 0.0..=200.0).suffix(tr!(" blocks")).width(110.0));
            });
            crate::widgets::row(ui, tr!("End width"), |ui| {
                ui.add(crate::widgets::Field::new(&mut c.end_width, 0.0..=200.0).suffix(tr!(" blocks")).width(110.0));
            });
        });
        hint(
            ui,
            match c.interp {
                Interp::CatmullRom => tr!("Smooth: the curve runs through every point."),
                Interp::Bezier => tr!("Bézier: the point picked shows its handles; drag them to bend the curve."),
                Interp::Polyline => tr!("Straight: lines from point to point."),
            },
        );
        hint(ui, tr!("Click to place points; drag a point to move it, the curve to add one; right-click or Delete takes one off. Enter paints it, Escape drops it."));
    }
    ui.add_space(8.0);
    let palette = &mut doc.world.registry.annotations;
    if palette.color(tools.annotation).is_none() {
        tools.annotation = 14;
    }
    if let Some(n) = annotation_swatches(ui, 24.0, Some(tools.annotation), palette, true) {
        tools.annotation = n;
    }
    ui.add_space(6.0);
    let mut changed = false;
    crate::widgets::well(ui, |ui| {
        let n = tools.annotation;
        crate::widgets::row(ui, tr!("Colour"), |ui| {
            // One of the map's own changes in place (its marks with it);
            // from one of the fifteen, a new colour of the map's.
            let mut rgb = palette.color(n).unwrap_or([255; 3]);
            let edited = egui::widgets::color_picker::color_edit_button_srgb(ui, &mut rgb).on_hover_text(tr!("Any colour: the map keeps it with its own colours")).changed();
            if edited {
                if n > PRESETS {
                    palette.set_color(n, rgb);
                } else if let Some(k) = palette.number_of(rgb) {
                    tools.annotation = k;
                }
                changed = true;
            }
            ui.label(RichText::new(annotation_label(tools.annotation, palette)).weak());
        });
        crate::widgets::row(ui, tr!("Opacity"), |ui| {
            let mut o = palette.opacity(tools.annotation);
            if ui.add(crate::widgets::Field::new(&mut o, 0..=100).suffix("%").width(96.0)).changed() {
                palette.set_opacity(tools.annotation, o);
                changed = true;
            }
        });
    });
    if changed {
        doc.mark_changed();
    }
    hint(ui, tr!("Shown on the map and in 3D, as in WorldPainter, and never exported. The eye, the pen button in the map's header and View ▸ Show Annotations show or hide them all."));
}

/// The eye that shows or hides every annotation, on the map and in 3D.
pub fn annotations_eye(ui: &mut Ui, tools: &mut ToolState) {
    let pal = Palette::of(ui);
    let (icon, color) = if tools.show_annotations { (Icon::Eye, pal.text) } else { (Icon::EyeOff, pal.weak) };
    let tip = if tools.show_annotations { tr!("Hide all the annotations, on the map and in 3D") } else { tr!("Show all the annotations, on the map and in 3D") };
    if ui.add(egui::Button::new(RichText::new(theme::glyph(icon).to_string()).size(13.0).color(color)).frame(false)).on_hover_text(tip).clicked() {
        tools.show_annotations = !tools.show_annotations;
    }
}


/// What a cover grows, in a line.
pub fn describe_cover(def: &massif_core::registry::CoverDef) -> String {
    if def.lava && def.plants.is_empty() {
        return tr!("The water where it is painted is lava").to_owned();
    }
    let total: u32 = def.plants.iter().map(|p| p.1 as u32).sum::<u32>().max(1);
    let plants: Vec<String> = def.plants.iter().map(|(b, w)| format!("{} {:.0}%", plant_name(b), *w as f32 * 100.0 / total as f32)).collect();
    let where_ = match (def.underwater, def.soil_only) {
        _ if def.on_water => tr!(" · on the water"),
        (true, _) if def.on_land => tr!(" · on land and in shallow water"),
        (true, _) => tr!(" · under water"),
        (false, true) => tr!(" · on soil"),
        _ => "",
    };
    tr!("{value:.0}% of the ground: {join}{where_}", value = def.density * 100.0, join = plants.join(", "), where_)
}

/// The cover of a block of the game: one that grows it alone, made if
/// there is none yet. Returns its number.
pub fn block_cover(reg: &mut Registry, block: &massif_assets::Block) -> u16 {
    // A block two high (a mod's tall plant) is kept as its lower half: the
    // export writes both.
    let state = if block.tall { format!("{}[half=lower]", block.id) } else { block.id.clone() };
    if let Some(k) = reg.covers.iter().position(|c| !c.removed && c.plants.len() == 1 && c.plants[0].0 == state) {
        return k as u16 + 1;
    }
    let plant = block.category == massif_assets::Category::Plants && !block.id.contains("carpet");
    // A plant shows its sides (a cross of them), tinted as the game tints
    // it, rather than what stands for its top.
    let color = if block.full_cube { block.color } else { block.side_color };
    let mut def = massif_core::registry::CoverDef::new(&block.name, color, &[(&state, 1)], if plant { 0.35 } else { 1.0 });
    def.soil_only = plant;
    def.underwater = ["seagrass", "kelp", "coral", "sea_pickle"].iter().any(|w| block.id.contains(w));
    def.on_water = ["lily_pad", "duckweed"].iter().any(|w| block.id.contains(w));
    // Reeds and cattails grow by the water and in its shallows.
    if !def.underwater && ["reed", "cattail"].iter().any(|w| block.id.contains(w)) && !block.id.starts_with("minecraft:") {
        (def.underwater, def.on_land) = (true, true);
    }
    if def.underwater || def.on_water {
        def.soil_only = false;
    }
    reg.add_cover(def)
}

/// A new cover of short grass, named after how many there are. Returns
/// its number.
pub fn new_cover(reg: &mut Registry) -> u16 {
    let count = reg.covers.iter().filter(|c| !c.removed).count();
    let name = crate::layers::unique_name(&tr!("Cover {value}", value = count + 1), reg.covers.iter().filter(|c| !c.removed).map(|c| c.name.as_str()));
    reg.add_cover(massif_core::registry::CoverDef::new(&name, [120, 170, 90], &[("minecraft:short_grass", 1)], 0.5))
}

/// A new layer of underground pockets, of gravel to start with, in the rock
/// of the dimension; returns its number.
pub fn new_pockets(reg: &mut Registry, dim: &massif_core::world::Dimension) -> u16 {
    let count = reg.pockets.iter().filter(|p| !p.removed).count();
    let name = crate::layers::unique_name(&tr!("Pockets {value}", value = count + 1), reg.pockets.iter().filter(|p| !p.removed).map(|p| p.name.as_str()));
    let gravel = reg.intern_block("minecraft:gravel", massif_core::objects::guess_color("minecraft:gravel"));
    reg.add_pocket(massif_core::pockets::PocketDef::new(&name, [140, 132, 124], &[(gravel, 1)], 0.15, 5.0, dim.min_y + 5, 50))
}

/// Blocks offered for pockets when the game's blocks are not loaded.
const COMMON_POCKETS: [&str; 12] = [
    "minecraft:gravel",
    "minecraft:dirt",
    "minecraft:coarse_dirt",
    "minecraft:clay",
    "minecraft:sand",
    "minecraft:andesite",
    "minecraft:granite",
    "minecraft:diorite",
    "minecraft:tuff",
    "minecraft:calcite",
    "minecraft:deepslate",
    "minecraft:magma_block",
];

/// The pocket layers of the world, and the one painted.
fn pocket_settings(ui: &mut Ui, tools: &mut ToolState, doc: &mut Document, blocks: &mut BlockLibrary) {
    let pal = Palette::of(ui);
    let before = doc.world.registry.pockets.clone();
    let mut picked = None;
    ui.spacing_mut().item_spacing.y = 2.0;
    for (k, p) in doc.world.registry.pockets.iter().enumerate() {
        if p.removed {
            continue;
        }
        let n = k as u16 + 1;
        let selected = tools.pocket_layer == n;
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
        painter.rect(dot, 3, theme::rgb(p.color), Stroke::new(1.0, Color32::from_black_alpha(60)), StrokeKind::Inside);
        painter.text(rect.left_center() + vec2(26.0, 0.0), egui::Align2::LEFT_CENTER, &p.name, egui::FontId::proportional(12.5), pal.text);
        painter.text(rect.right_center() - vec2(8.0, 0.0), egui::Align2::RIGHT_CENTER, format!("{:.0}%", p.share * 100.0), egui::FontId::proportional(11.0), pal.weak);
        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, &p.name));
        if response.clicked() {
            picked = Some(n);
        }
    }
    ui.spacing_mut().item_spacing.y = 4.0;
    if let Some(n) = picked {
        tools.pocket_layer = n;
    }
    if crate::widgets::button(ui, theme::with_icon(Icon::Plus, tr!("New pockets"))).on_hover_text(tr!("Pockets of your own: any blocks, in the rock under the ground")).clicked() {
        let dim = &doc.world.dims[doc.dim];
        tools.pocket_layer = new_pockets(&mut doc.world.registry, dim);
    }
    pocket_editor(ui, tools, doc, blocks);
    if doc.world.registry.pockets != before {
        doc.mark_changed();
    }
}

/// The settings of the pocket layer picked (`tools.pocket_layer`), as Tool
/// Settings and the layer's own dialog show them.
/// What the Smoothing brush paints: Smooth terrain on or off here,
/// whatever the map's setting, or a slab chosen by hand.
pub fn slab_settings(ui: &mut Ui, tools: &mut ToolState, blocks: &mut BlockLibrary, id: &str) {
    let ctx = ui.ctx().clone();
    let catalogue = blocks.catalogue.clone();
    let (off, chosen) = (tools.smooth_off, !tools.smooth_off && tools.slab_block.is_some());
    crate::widgets::well(ui, |ui| {
        crate::widgets::row(ui, tr!("Paint"), |ui| {
            if let Some(k) = crate::widgets::button_group(ui, &format!("{id} slab source"), &[tr!("On"), tr!("Off"), tr!("A slab")], &[!off && !chosen, off, chosen]) {
                tools.smooth_off = k == 1;
                tools.slab_block = match k {
                    2 => tools.slab_block.clone().or_else(|| Some("minecraft:stone_slab".to_owned())),
                    _ => None,
                };
            }
        });
        if let Some(state) = tools.slab_block.clone().filter(|_| !tools.smooth_off) {
            crate::widgets::row(ui, tr!("Block"), |ui| {
                let search_id = egui::Id::unique(id).with("slab block search");
                let mut picked = None;
                crate::widgets::form_menu_button(ui, plant_name(&state), |ui| {
                    ui.set_max_width(300.0);
                    let mut search: String = ui.ctx().data(|d| d.get_temp(search_id)).unwrap_or_default();
                    crate::widgets::search(ui, &mut search, tr!("Search, or type a block id"), 280.0).request_focus();
                    let needle = search.trim().to_lowercase();
                    egui::ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
                        let mut shown = 0;
                        if let Some(cat) = &catalogue {
                            for b in cat.blocks.iter().filter(|b| b.id.ends_with("_slab")) {
                                if !needle.is_empty() && !b.name.to_lowercase().contains(&needle) && !b.id.contains(&needle) {
                                    continue;
                                }
                                shown += 1;
                                if shown > 300 {
                                    break;
                                }
                                ui.horizontal(|ui| {
                                    let (r, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                                    if let Some(t) = blocks.icon(&ctx, b) {
                                        ui.painter().image(t, r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                                    }
                                    if ui.selectable_label(false, &b.name).on_hover_text(&b.id).clicked() {
                                        picked = Some(b.id.clone());
                                    }
                                });
                            }
                        }
                        if needle.contains(':') || (shown == 0 && !needle.is_empty()) {
                            let id = if needle.contains(':') { needle.clone() } else { format!("minecraft:{}", needle.replace(' ', "_")) };
                            if crate::widgets::button(ui, tr!("Use {id}", id)).clicked() {
                                picked = Some(id);
                            }
                        }
                    });
                    ui.ctx().data_mut(|d| d.insert_temp(search_id, search));
                    if picked.is_some() {
                        ui.close();
                    }
                })
                .response
                .on_hover_text(state.as_str());
                if picked.is_some() {
                    tools.slab_block = picked;
                }
            });
        }
    });
    hint(
        ui,
        match (tools.smooth_off, &tools.slab_block) {
            (true, _) => tr!("Whole blocks here, even with Smooth terrain on."),
            (false, None) => tr!("Smooth terrain here, even with it off for the map: each terrain with its own shapes."),
            (false, Some(_)) => tr!("This slab at the steps, and its stairs, whatever the block at the surface."),
        },
    );
}

pub fn pocket_editor(ui: &mut Ui, tools: &mut ToolState, doc: &mut Document, blocks: &mut BlockLibrary) {
    let pal = Palette::of(ui);
    let ctx = ui.ctx().clone();
    let before = doc.world.registry.pockets.clone();
    let catalogue = blocks.catalogue.clone();
    let (floor, ceiling) = (doc.dimension().min_y, doc.dimension().max_y - 1);
    let reg = &mut doc.world.registry;
    let Some(k) = tools.pocket_layer.checked_sub(1).map(usize::from).filter(|&k| reg.pockets.get(k).is_some_and(|d| !d.removed)) else {
        if reg.pockets.iter().all(|p| p.removed) {
            hint(ui, tr!("No pockets yet: make a layer of them to paint."));
        }
        return;
    };
    // Its blocks' states, read before the layer is taken to be edited.
    let states: Vec<String> = reg.pockets[k].blocks.iter().map(|(b, _)| reg.block(*b).state.clone()).collect();
    let def = &mut reg.pockets[k];
    ui.add_space(4.0);
    section(ui, Icon::Gem, &def.name.clone());
    ui.horizontal(|ui| {
        side_label(ui, tr!("Name"));
        ui.add(egui::TextEdit::singleline(&mut def.name).desired_width((ui.available_width() - 40.0).max(30.0)));
        let mut c = Color32::from_rgb(def.color[0], def.color[1], def.color[2]);
        if egui::color_picker::color_edit_button_srgba(ui, &mut c, egui::color_picker::Alpha::Opaque).on_hover_text(tr!("Its colour over the map while it is painted")).changed() {
            def.color = [c.r(), c.g(), c.b()];
        }
    });
    tip_row(ui, tr!("Share"), tr!("How much of the rock the pockets take where the layer is painted"), |ui| {
        ui.add(
            crate::widgets::Field::new(&mut def.share, 0.0..=1.0)
                .custom_formatter(|v, _| format!("{:.0}%", v * 100.0))
                .custom_parser(crate::widgets::parse_percent),
        )
    });
    tip_row(ui, tr!("Size"), tr!("About how many blocks across a pocket is"), |ui| ui.add(crate::widgets::Field::new(&mut def.size, 1.0..=64.0).suffix(tr!(" blocks"))));
    tip_row(ui, tr!("Highest"), tr!("The highest a pocket goes; never into the strata of the ground"), |ui| crate::widgets::drag(ui, egui::DragValue::new(&mut def.high).range(floor..=ceiling)));
    tip_row(ui, tr!("Lowest"), tr!("The lowest a pocket goes"), |ui| crate::widgets::drag(ui, egui::DragValue::new(&mut def.low).range(floor..=ceiling)));
    if def.low > def.high {
        std::mem::swap(&mut def.low, &mut def.high);
    }

    // What the pockets are made of, and how much of each.
    section(ui, Icon::Boxes, tr!("Made of"));
    let total: f32 = def.blocks.iter().map(|b| b.1 as f32).sum::<f32>().max(1.0);
    let mut remove = None;
    egui::Grid::new("pocket blocks").num_columns(4).spacing([6.0, 3.0]).show(ui, |ui| {
        for (k, ((_, weight), state)) in def.blocks.iter_mut().zip(&states).enumerate() {
            let (r, _) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
            match catalogue.as_ref().and_then(|cat| cat.block(state)).and_then(|b| blocks.icon(&ctx, b)) {
                Some(t) => {
                    ui.painter().image(t, r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                }
                None => {
                    ui.painter().rect_filled(r.shrink(3.0), 3, theme::rgb(massif_core::objects::guess_color(state)));
                }
            }
            ui.label(plant_name(state)).on_hover_text(state.as_str());
            ui.horizontal(|ui| {
                crate::widgets::drag(ui, egui::DragValue::new(weight).range(1..=1000).speed(0.2));
                ui.label(RichText::new(format!("{:.0}%", *weight as f32 * 100.0 / total)).size(11.0).color(pal.weak));
            });
            if crate::widgets::remove_button(ui, tr!("Take it out")).clicked() {
                remove = Some(k);
            }
            ui.end_row();
        }
    });
    if let Some(k) = remove
        && def.blocks.len() > 1
    {
        def.blocks.remove(k);
    }
    let search_id = egui::Id::unique("pocket block search");
    let mut added = None;
    crate::widgets::form_menu_button(ui, theme::with_icon(Icon::Plus, tr!("Add a block")), |ui| {
        ui.set_max_width(300.0);
        let mut search: String = ui.ctx().data(|d| d.get_temp(search_id)).unwrap_or_default();
        crate::widgets::search(ui, &mut search, tr!("Search, or type a block id"), 280.0).request_focus();
        let needle = search.trim().to_lowercase();
        egui::ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
            let mut shown = 0;
            match &catalogue {
                Some(cat) => {
                    for b in cat.blocks.iter().filter(|b| b.full_cube) {
                        if !needle.is_empty() && !b.name.to_lowercase().contains(&needle) && !b.id.contains(&needle) {
                            continue;
                        }
                        shown += 1;
                        if shown > 200 {
                            break;
                        }
                        ui.horizontal(|ui| {
                            let (r, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                            if let Some(t) = blocks.icon(&ctx, b) {
                                ui.painter().image(t, r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                            }
                            if ui.selectable_label(false, &b.name).on_hover_text(&b.id).clicked() {
                                added = Some(b.id.clone());
                            }
                        });
                    }
                }
                None => {
                    for id in COMMON_POCKETS {
                        if needle.is_empty() || id.contains(&needle) {
                            shown += 1;
                            if ui.selectable_label(false, plant_name(id)).on_hover_text(id).clicked() {
                                added = Some(id.to_owned());
                            }
                        }
                    }
                }
            }
            if needle.contains(':') || (shown == 0 && !needle.is_empty()) {
                let id = if needle.contains(':') { needle.clone() } else { format!("minecraft:{}", needle.replace(' ', "_")) };
                if crate::widgets::button(ui, tr!("Add {id}", id)).clicked() {
                    added = Some(id);
                }
            }
        });
        ui.ctx().data_mut(|d| d.insert_temp(search_id, search));
        if added.is_some() {
            ui.close();
        }
    });
    hint(ui, tr!("In the rock under the ground's strata, where the layer is painted: blobs of these blocks, as WorldPainter's underground pockets. Shown over the map while the tool is in hand."));
    ui.add_space(6.0);
    if crate::widgets::button(ui, RichText::new(theme::with_icon(Icon::Trash2, tr!("Remove this layer"))).color(pal.danger)).on_hover_text(tr!("No pocket where it was painted any more")).clicked() {
        def.removed = true;
        tools.pocket_layer = reg.pockets.iter().position(|p| !p.removed).map_or(0, |k| k as u16 + 1);
    }
    // A block added: one of the registry's, as a terrain's.
    if let Some(id) = added {
        let color = catalogue.as_ref().and_then(|cat| cat.block(&id)).map_or_else(|| massif_core::objects::guess_color(&id), |b| b.color);
        let b = reg.intern_block(&id, color);
        if !reg.pockets[k].blocks.iter().any(|x| x.0 == b) {
            reg.pockets[k].blocks.push((b, 1));
        }
    }
    if reg.pockets != before {
        doc.mark_changed();
    }
}

/// A new combined layer, painting nothing yet: its number.
pub fn new_combined(reg: &mut Registry) -> u16 {
    let count = reg.combined.iter().filter(|c| !c.removed).count();
    let name = crate::layers::unique_name(&tr!("Combined {value}", value = count + 1), reg.combined.iter().filter(|c| !c.removed).map(|c| c.name.as_str()));
    reg.add_combined(massif_core::combined::CombinedDef::new(&name, [96, 132, 62]))
}

/// The name of a slot a combined layer paints into, short, as
/// `docs/layers.md` names the slots.
pub fn part_name(part: massif_core::combined::Part) -> &'static str {
    use massif_core::combined::Part;
    match part {
        Part::Terrain => tr!("Terrain"),
        Part::Biome => tr!("Biome"),
        Part::Cover => tr!("Cover"),
        Part::Trees => tr!("Trees"),
        Part::Under => tr!("Sub-canopy"),
        Part::Size => tr!("Tree size"),
        Part::Pockets => tr!("Pockets"),
    }
}

/// The layers of slot `part` a combined layer may paint, by number, with
/// their names.
pub fn part_choices(reg: &Registry, part: massif_core::combined::Part) -> Vec<(u16, String)> {
    use massif_core::combined::Part;
    let live = |removed: bool| !removed;
    match part {
        Part::Terrain => reg.terrains.iter().enumerate().map(|(k, t)| (k as u16, t.name.clone())).collect(),
        Part::Biome => reg.biomes.iter().enumerate().skip(1).map(|(k, b)| (k as u16, b.name.clone())).collect(),
        Part::Cover => reg.covers.iter().enumerate().filter(|(_, c)| live(c.removed)).map(|(k, c)| (k as u16 + 1, c.name.clone())).collect(),
        Part::Trees | Part::Under => reg.object_layers.iter().enumerate().filter(|(_, l)| live(l.removed) && l.understory == (part == Part::Under)).map(|(k, l)| (k as u16 + 1, l.name.clone())).collect(),
        Part::Size => crate::tree_sizes::live(reg).map(|(n, t)| (n, crate::tree_sizes::name_of(t))).collect(),
        Part::Pockets => reg.pockets.iter().enumerate().filter(|(_, p)| live(p.removed)).map(|(k, p)| (k as u16 + 1, p.name.clone())).collect(),
    }
}

/// What combined layer `def` paints, in words: "Terrain: Grass · Ground
/// cover: Ferns 50%".
pub fn describe_combined(reg: &Registry, def: &massif_core::combined::CombinedDef) -> String {
    let parts: Vec<String> = def
        .parts
        .iter()
        .map(|c| {
            let name = part_choices(reg, c.part).into_iter().find(|(n, _)| *n == c.layer).map_or_else(|| tr!("(removed)").to_owned(), |(_, name)| name);
            if c.share < 1.0 { format!("{}: {name} {:.0}%", part_name(c.part), c.share * 100.0) } else { format!("{}: {name}", part_name(c.part)) }
        })
        .collect();
    if parts.is_empty() { tr!("Nothing yet: choose what it paints in its settings.").to_owned() } else { parts.join(" · ") }
}

/// The combined layers of the world, and the one painted.
fn combined_settings(ui: &mut Ui, tools: &mut ToolState, doc: &mut Document) {
    let pal = Palette::of(ui);
    let mut picked = None;
    ui.spacing_mut().item_spacing.y = 2.0;
    for (k, c) in doc.world.registry.combined.iter().enumerate() {
        if c.removed {
            continue;
        }
        let n = k as u16 + 1;
        let selected = tools.combined == n;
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
        painter.rect(dot, 3, theme::rgb(c.color), Stroke::new(1.0, Color32::from_black_alpha(60)), StrokeKind::Inside);
        painter.text(rect.left_center() + vec2(26.0, 0.0), egui::Align2::LEFT_CENTER, &c.name, egui::FontId::proportional(12.5), pal.text);
        painter.text(rect.right_center() - vec2(8.0, 0.0), egui::Align2::RIGHT_CENTER, trn!("{n} layer", "{n} layers", n = c.parts.len()), egui::FontId::proportional(11.0), pal.weak);
        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, &c.name));
        if response.clicked() {
            picked = Some(n);
        }
    }
    ui.spacing_mut().item_spacing.y = 4.0;
    if let Some(n) = picked {
        tools.combined = n;
    }
    if crate::widgets::button(ui, theme::with_icon(Icon::Plus, tr!("New combined layer"))).on_hover_text(tr!("Several layers painted at once: a terrain, a biome, a cover, trees, pockets")).clicked() {
        tools.combined = new_combined(&mut doc.world.registry);
    }
    combined_editor(ui, tools, doc);
}

/// The settings of the combined layer picked (`tools.combined`), as Tool
/// Settings and the layer's own dialog show them: its name and colour,
/// and the layer of each slot it paints, over its share.
pub fn combined_editor(ui: &mut Ui, tools: &mut ToolState, doc: &mut Document) {
    use massif_core::combined::Part;
    // The width of a row's share.
    const SHARE_W: f32 = 60.0;
    let pal = Palette::of(ui);
    let reg = &doc.world.registry;
    let Some(k) = tools.combined.checked_sub(1).map(usize::from).filter(|&k| reg.combined.get(k).is_some_and(|c| !c.removed)) else {
        if reg.combined.iter().all(|c| c.removed) {
            hint(ui, tr!("No combined layers yet: make one to paint several layers at once."));
        }
        return;
    };
    // The layers each slot offers, read before the layer is taken to be
    // edited.
    let choices: Vec<Vec<(u16, String)>> = Part::ALL.iter().map(|&p| part_choices(reg, p)).collect();
    let before = reg.combined[k].clone();
    let def = &mut doc.world.registry.combined[k];
    ui.add_space(4.0);
    section(ui, Icon::Combine, &def.name.clone());
    ui.horizontal(|ui| {
        side_label(ui, tr!("Name"));
        ui.add(egui::TextEdit::singleline(&mut def.name).desired_width((ui.available_width() - 40.0).max(30.0)));
        let mut c = Color32::from_rgb(def.color[0], def.color[1], def.color[2]);
        if egui::color_picker::color_edit_button_srgba(ui, &mut c, egui::color_picker::Alpha::Opaque).on_hover_text(tr!("Its colour in the lists")).changed() {
            def.color = [c.r(), c.g(), c.b()];
        }
    });
    ui.add_space(4.0);
    section(ui, Icon::Layers, tr!("It paints"));
    // A slot's layer and its share, from the right: the share (or the room
    // for it, so that the layers line up), then the layer, `width` wide.
    let mut controls = |ui: &mut Ui, part: Part, choices: &[(u16, String)], width: f32| {
        let mut current = def.get(part);
        match &mut current {
            Some((_, share)) => {
                let field = crate::widgets::Field::new(share, 0.0..=1.0)
                    .width(SHARE_W)
                    .custom_formatter(|v, _| format!("{:.0}%", v * 100.0))
                    .custom_parser(crate::widgets::parse_percent);
                if ui.add(field).on_hover_text(tr!("The share of the columns painted it takes")).changed() {
                    def.set(part, current);
                }
            }
            None => ui.add_space(SHARE_W + ui.spacing().item_spacing.x),
        }
        let shown = current.and_then(|(n, _)| choices.iter().find(|(c, _)| *c == n)).map_or(tr!("None"), |(_, name)| name.as_str());
        let mut chosen = None;
        crate::widgets::combo(("combined part", part as usize)).selected_text(shown).width(width).height(320.0).truncate().show_ui(ui, |ui| {
            if ui.selectable_label(current.is_none(), tr!("None")).clicked() {
                chosen = Some(None);
            }
            for (n, name) in choices {
                if ui.selectable_label(current.is_some_and(|c| c.0 == *n), name).clicked() {
                    chosen = Some(Some((*n, current.map_or(1.0, |c| c.1))));
                }
            }
        });
        if let Some(what) = chosen {
            def.set(part, what);
        }
    };
    // Each slot on a row, its name on the left; in a panel too narrow for
    // the longest name beside them, its name over them.
    let spacing = ui.spacing().item_spacing.x;
    let room = ui.available_width() - 24.0 - SHARE_W - 2.0 * spacing;
    let longest = Part::ALL.iter().map(|&p| ui.painter().layout_no_wrap(part_name(p).to_owned(), egui::FontId::proportional(12.5), pal.text).size().x).fold(0.0, f32::max);
    let beside = (room - longest - spacing).min(124.0);
    crate::widgets::well(ui, |ui| {
        for (part, choices) in Part::ALL.into_iter().zip(&choices) {
            if beside >= 96.0 {
                crate::widgets::row(ui, part_name(part), |ui| controls(ui, part, choices, beside));
            } else {
                ui.add_space(6.0);
                ui.label(RichText::new(part_name(part)).size(12.5));
                ui.add_space(2.0);
                ui.allocate_ui_with_layout(vec2(ui.available_width(), 28.0), egui::Layout::right_to_left(Align::Center), |ui| controls(ui, part, choices, room));
                ui.add_space(4.0);
            }
        }
    });
    hint(ui, tr!("Each layer goes to its slot of the blocks, over its share of the columns painted, as its own tool paints it: a block keeps one layer of each slot. Changing the combined layer changes what it paints next, not what it painted. Right button: rub out what it paints."));
    ui.add_space(6.0);
    if crate::widgets::button(ui, RichText::new(theme::with_icon(Icon::Trash2, tr!("Remove this layer"))).color(pal.danger)).on_hover_text(tr!("What it painted stays")).clicked() {
        def.removed = true;
        tools.combined = doc.world.registry.combined.iter().position(|c| !c.removed).map_or(0, |k| k as u16 + 1);
    }
    if doc.world.registry.combined.get(k) != Some(&before) {
        doc.mark_changed();
    }
}

/// The covers of the world, and the one painted: what it grows, how
/// thick, where.
fn cover_settings(ui: &mut Ui, tools: &mut ToolState, doc: &mut Document, blocks: &mut BlockLibrary) {
    let pal = Palette::of(ui);
    let before = doc.world.registry.covers.clone();

    // The covers to choose from.
    let mut picked = None;
    ui.spacing_mut().item_spacing.y = 2.0;
    for (k, c) in doc.world.registry.covers.iter().enumerate() {
        if c.removed {
            continue;
        }
        let n = k as u16 + 1;
        let selected = tools.cover == n;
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
        painter.rect(dot, 3, theme::rgb(c.color), Stroke::new(1.0, Color32::from_black_alpha(60)), StrokeKind::Inside);
        painter.text(rect.left_center() + vec2(26.0, 0.0), egui::Align2::LEFT_CENTER, &c.name, egui::FontId::proportional(12.5), pal.text);
        painter.text(rect.right_center() - vec2(8.0, 0.0), egui::Align2::RIGHT_CENTER, format!("{:.0}%", c.density * 100.0), egui::FontId::proportional(11.0), pal.weak);
        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, &c.name));
        if response.on_hover_text(describe_cover(c)).clicked() {
            picked = Some(n);
        }
    }
    ui.spacing_mut().item_spacing.y = 4.0;
    if let Some(n) = picked {
        tools.cover = n;
    }
    if crate::widgets::button(ui, theme::with_icon(Icon::Plus, tr!("New cover"))).on_hover_text(tr!("A cover of your own: any blocks, any mix")).clicked() {
        tools.cover = new_cover(&mut doc.world.registry);
    }
    hint(ui, tr!("Non-cube blocks clicked in Blocks become covers too. Every cover and object layer of the map: the Layers panel."));

    cover_editor(ui, tools, doc, blocks);
    if doc.world.registry.covers != before {
        doc.mark_changed();
    }
}

/// The settings of the cover picked (`tools.cover`), as Tool Settings and
/// the layer's own dialog show them.
pub fn cover_editor(ui: &mut Ui, tools: &mut ToolState, doc: &mut Document, blocks: &mut BlockLibrary) {
    let pal = Palette::of(ui);
    let ctx = ui.ctx().clone();
    let before = doc.world.registry.covers.clone();
    // The selected cover.
    let catalogue = blocks.catalogue.clone();
    let Some(def) = tools.cover.checked_sub(1).and_then(|k| doc.world.registry.covers.get_mut(k as usize)).filter(|d| !d.removed) else {
        return;
    };
    ui.add_space(4.0);
    section(ui, Icon::Sprout, &def.name.clone());
    ui.horizontal(|ui| {
        side_label(ui, tr!("Name"));
        ui.add(egui::TextEdit::singleline(&mut def.name).desired_width((ui.available_width() - 40.0).max(30.0)));
        let mut c = Color32::from_rgb(def.color[0], def.color[1], def.color[2]);
        if egui::color_picker::color_edit_button_srgba(ui, &mut c, egui::color_picker::Alpha::Opaque).on_hover_text(tr!("Its colour on the map")).changed() {
            def.color = [c.r(), c.g(), c.b()];
        }
    });
    tip_row(ui, tr!("Opacity"), tr!("How strongly its colour shows on the map"), |ui| {
        ui.add(
            crate::widgets::Field::new(&mut def.opacity, 0.0..=1.0)
                .custom_formatter(|v, _| format!("{:.0}%", v * 100.0))
                .custom_parser(crate::widgets::parse_percent),
        )
    });
    tip_row(ui, tr!("Density"), tr!("Share of the painted ground where something grows"), |ui| {
        ui.add(
            crate::widgets::Field::new(&mut def.density, 0.0..=1.0)
                .custom_formatter(|v, _| format!("{:.0}%", v * 100.0))
                .custom_parser(crate::widgets::parse_percent),
        )
    });
    ui.horizontal_wrapped(|ui| {
        let tip = tr!("How many blocks high it grows (cane, cactus: 1 to 3). Tall plants are always two.");
        side_label(ui, tr!("Height")).on_hover_text(tip);
        let (mut lo, mut hi) = (def.height[0] as i32, def.height[1] as i32);
        crate::widgets::drag(ui, egui::DragValue::new(&mut lo).range(1..=16)).on_hover_text(tip);
        ui.label(RichText::new(tr!("to")).color(pal.weak));
        crate::widgets::drag(ui, egui::DragValue::new(&mut hi).range(1..=16)).on_hover_text(tip);
        ui.label(RichText::new(tr!("blocks")).color(pal.weak));
        def.height = [lo as u8, hi.max(lo) as u8];
    });
    crate::widgets::checkbox(ui, &mut def.soil_only, tr!("Only on soil")).on_hover_text(tr!("Grass, dirt, podzol, moss, mud… as plants need in the game"));
    // Where it grows: on the ground, on the ground and in shallow water,
    // under water, or floating on it.
    let place = |ui: &mut Ui, def: &mut massif_core::registry::CoverDef| {
        let both = def.underwater && def.on_land && !def.on_water;
        let chosen = [!def.underwater && !def.on_water, both, def.underwater && !both && !def.on_water, def.on_water];
        if let Some(k) = crate::widgets::button_group(ui, "cover place", &[tr!("Ground"), tr!("Ground & water"), tr!("Under water"), tr!("On water")], &chosen) {
            (def.underwater, def.on_land, def.on_water) = (k == 1 || k == 2, k == 1, k == 3);
            if k > 1 {
                def.soil_only = false;
            }
        }
    };
    if ui.available_width() < 72.0 + 330.0 {
        ui.vertical(|ui| {
            ui.label(tr!("Where"));
            place(ui, def);
        })
    } else {
        ui.horizontal(|ui| {
            crate::widgets::name_label(ui, tr!("Where"), vec2(72.0, 18.0));
            place(ui, def);
        })
    }
    .response
    .on_hover_text(tr!("On the ground in the air; on the ground and in shallow water, rising out of it (reeds); in the water (seagrass, coral); or floating on still water (lily pads, duckweed)"));
    // In a narrow panel, the choices under their label.
    let water = |ui: &mut Ui, def: &mut massif_core::registry::CoverDef| {
        let chosen = [!def.frost && !def.lava, def.frost, def.lava];
        if let Some(k) = crate::widgets::button_group(ui, "cover water", &[tr!("As it is"), tr!("Frozen"), tr!("Lava")], &chosen) {
            (def.frost, def.lava) = (k == 1, k == 2);
        }
    };
    if ui.available_width() < 72.0 + 200.0 {
        ui.vertical(|ui| {
            ui.label(tr!("The water"));
            water(ui, def);
        })
    } else {
        ui.horizontal(|ui| {
            crate::widgets::name_label(ui, tr!("The water"), vec2(72.0, 18.0));
            water(ui, def);
        })
    }
    .response
    .on_hover_text(tr!("Where the cover is painted, the top of the water turns to ice (WorldPainter's Frost), or all of it to lava (its Lava layer)"));

    // What it grows, and how much of each.
    section(ui, Icon::Flower2, tr!("Grows"));
    let total: f32 = def.plants.iter().map(|p| p.1 as f32).sum::<f32>().max(1.0);
    let mut remove = None;
    let color = def.color;
    // The row whose state is edited under the list.
    let row_id = egui::Id::unique(("cover row picked", tools.cover));
    let mut row: Option<usize> = ui.data(|d| d.get_temp(row_id)).filter(|k| *k < def.plants.len());
    // The names take the room the icon, weight, share and × leave.
    // Too narrow for all: the shares go (each weight says it on hover).
    let shares = ui.available_width() >= 190.0;
    let name_w = (ui.available_width() - 20.0 - 44.0 - if shares { 32.0 + 6.0 } else { 0.0 } - 18.0 - 3.0 * 6.0).clamp(30.0, 118.0);
    egui::Grid::new("cover plants").num_columns(if shares { 5 } else { 4 }).spacing([6.0, 3.0]).show(ui, |ui| {
        for (k, (state, weight)) in def.plants.iter_mut().enumerate() {
            let (r, _) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::hover());
            let icon = catalogue.as_ref().and_then(|cat| cat.block(state)).and_then(|b| blocks.icon(&ctx, b));
            match icon {
                Some(t) => {
                    ui.painter().image(t, r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                }
                None => {
                    let c = massif_core::registry::plant_color(state).unwrap_or(color);
                    ui.painter().rect(r.shrink(5.0), 3, theme::rgb(c), Stroke::new(1.0, Color32::from_black_alpha(60)), StrokeKind::Inside);
                }
            }
            let known = catalogue.as_ref().is_none_or(|cat| cat.block(state).is_some());
            let tip = if known { state.clone() } else { tr!("{state}\nNot a block of Minecraft {map_or}", map_or = catalogue.as_ref().map_or("", |c| c.version.as_str()), state) };
            ui.allocate_ui_with_layout(vec2(name_w, 20.0), egui::Layout::left_to_right(Align::Center), |ui| {
                ui.set_width(name_w);
                // A click edits its state (its properties) under the list.
                let name = plant_label(state);
                let picked = row == Some(k);
                let r = ui.add(egui::Button::selectable(picked, RichText::new(&name).color(if known { pal.text } else { pal.danger })).truncate()).on_hover_text(tip);
                r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, picked, &name));
                if r.clicked() {
                    row = if picked { None } else { Some(k) };
                }
            });
            let share = format!("{:.0}%", *weight as f32 * 100.0 / total);
            let weight_tip = if shares { tr!("Weight: how often it grows against the others").to_owned() } else { format!("{} · {share}", tr!("Weight: how often it grows against the others")) };
            crate::widgets::drag(ui, egui::DragValue::new(weight).range(1..=1000).speed(0.2)).on_hover_text(weight_tip);
            if shares {
                ui.label(RichText::new(share).size(11.0).color(pal.weak));
            }
            if crate::widgets::remove_button(ui, tr!("Take it out")).clicked() {
                remove = Some(k);
            }
            ui.end_row();
        }
    });
    if let Some(k) = remove {
        def.plants.remove(k);
        row = None;
    }
    // Add a plant: one of the game's blocks, or typed.
    let search_id = egui::Id::unique("cover plant search");
    let mut added = None;
    crate::widgets::form_menu_button(ui, theme::with_icon(Icon::Plus, tr!("Add a block")), |ui| {
        ui.set_max_width(300.0);
        let mut search: String = ui.ctx().data(|d| d.get_temp(search_id)).unwrap_or_default();
        let edit = crate::widgets::search(ui, &mut search, tr!("Search, or type a block id"), 280.0);
        edit.request_focus();
        let needle = search.trim().to_lowercase();
        egui::ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
            let mut shown = 0;
            match &catalogue {
                Some(cat) => {
                    // Plants first, then every other block that is not a cube.
                    let mut list: Vec<&massif_assets::Block> = cat.blocks.iter().filter(|b| !b.full_cube || b.category == massif_assets::Category::Plants).collect();
                    list.sort_by_key(|b| (b.category != massif_assets::Category::Plants, b.name.clone()));
                    for b in list {
                        if !needle.is_empty() && !b.name.to_lowercase().contains(&needle) && !b.id.contains(&needle) {
                            continue;
                        }
                        shown += 1;
                        if shown > 200 {
                            break;
                        }
                        ui.horizontal(|ui| {
                            let (r, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                            if let Some(t) = blocks.icon(&ctx, b) {
                                ui.painter().image(t, r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                            }
                            if ui.selectable_label(false, &b.name).on_hover_text(&b.id).clicked() {
                                added = Some(b.id.clone());
                            }
                        });
                    }
                }
                None => {
                    for id in COMMON_PLANTS {
                        if needle.is_empty() || id.contains(&needle) {
                            shown += 1;
                            if ui.selectable_label(false, plant_name(id)).on_hover_text(id).clicked() {
                                added = Some(id.to_owned());
                            }
                        }
                    }
                }
            }
            // Any block by its id.
            if needle.contains(':') || (shown == 0 && !needle.is_empty()) {
                let id = if needle.contains(':') { needle.clone() } else { format!("minecraft:{}", needle.replace(' ', "_")) };
                if crate::widgets::button(ui, tr!("Add {id}", id)).clicked() {
                    added = Some(id);
                }
            }
        });
        ui.ctx().data_mut(|d| d.insert_temp(search_id, search));
        if added.is_some() {
            ui.close();
        }
    });
    if let Some(id) = added {
        match def.plants.iter().position(|p| p.0 == id) {
            Some(k) => {
                def.plants[k].1 = def.plants[k].1.saturating_add(1);
                row = Some(k);
            }
            None => {
                def.plants.push((id, 1));
                // Its state to set at once, as WorldPainter's picker.
                row = Some(def.plants.len() - 1);
            }
        }
        ui.ctx().data_mut(|d| d.remove::<String>(search_id));
    }
    // The state of the row picked: each property of its block.
    if let Some(k) = row {
        ui.add_space(4.0);
        let state = def.plants[k].0.clone();
        let id = state.split('[').next().unwrap_or(&state).to_owned();
        let properties = catalogue.as_ref().map(|c| c.properties_of(&id)).unwrap_or_default();
        ui.label(RichText::new(tr!("{name}: its state", name = plant_name(&state))).strong());
        match crate::block_state::editor(ui, ("cover state", tools.cover, k), &state, &properties) {
            Some(crate::block_state::Change::State(new)) => match def.plants.iter().position(|p| p.0 == new) {
                // The same as another row: one row, their weights added.
                Some(j) if j != k => {
                    def.plants[j].1 = def.plants[j].1.saturating_add(def.plants[k].1);
                    def.plants.remove(k);
                    row = Some(if j > k { j - 1 } else { j });
                }
                _ => def.plants[k].0 = new,
            },
            Some(crate::block_state::Change::Random(prop)) => {
                let values = properties.iter().find(|p| p.name == prop).map(|p| p.values.clone()).unwrap_or_default();
                let weight = def.plants[k].1;
                let each = (weight / values.len().max(1) as u16).max(1);
                let states = crate::block_state::spread(&state, &prop, &values);
                def.plants.remove(k);
                for (j, st) in states.into_iter().enumerate() {
                    match def.plants.iter_mut().find(|p| p.0 == st) {
                        Some(p) => p.1 = p.1.saturating_add(each),
                        None => def.plants.insert((k + j).min(def.plants.len()), (st, each)),
                    }
                }
                row = None;
            }
            None => {}
        }
    }
    ui.data_mut(|d| {
        if let Some(k) = row {
            d.insert_temp(row_id, k);
        } else {
            d.remove::<usize>(row_id);
        }
    });
    if def.plants.is_empty() {
        hint(ui, tr!("Nothing grows yet: add a block."));
    }
    ui.add_space(6.0);
    // Its frame inside the panel's edge, the words cut to fit.
    let remove = ui.scope(|ui| {
        ui.set_max_width(ui.available_width() - 2.0);
        ui.add(egui::Button::new(RichText::new(theme::with_icon(Icon::Trash2, tr!("Remove this cover"))).color(pal.danger)).truncate())
    });
    if remove
        .inner
        .on_hover_text(tr!("Nothing grows where it was painted any more"))
        .clicked()
    {
        def.removed = true;
        tools.cover = doc.world.registry.covers.iter().position(|c| !c.removed).map_or(0, |k| k as u16 + 1);
    }
    if doc.world.registry.covers != before {
        doc.mark_changed();
    }
}

/// A terrain of the map, or a whole block of the game to make one of.
pub(crate) enum Pick {
    Terrain(String),
    Block(massif_assets::Block),
}

/// The name of the terrain picked, made from its block the first time.
pub(crate) fn picked_terrain(pick: Pick, doc: &mut Document) -> String {
    match pick {
        Pick::Terrain(name) => name,
        Pick::Block(block) => {
            let id = massif_assets::block_terrain(&mut doc.world.registry, &block);
            doc.mark_changed();
            doc.world.registry.terrain(id).name.clone()
        }
    }
}

/// The terrain painted, as a button: its picture, its name, a chevron. A
/// click opens [`terrain_popup`] under it. `terrain` `None`: no picture.
pub(crate) fn terrain_chip(ui: &mut Ui, reg: &Registry, terrain: Option<u16>, name: &str, blocks: &mut BlockLibrary, max_width: f32) -> egui::Response {
    let pal = Palette::of(ui);
    let font = egui::FontId::proportional(13.0);
    let chevron = ui.painter().layout_no_wrap(theme::glyph(Icon::ChevronDown).to_string(), egui::FontId::proportional(12.0), pal.weak);
    let pic = if terrain.is_some() { 26.0 } else { 0.0 };
    let room = (max_width.min(ui.available_width()) - pic - chevron.size().x - 22.0).max(30.0);
    let mut job = egui::text::LayoutJob::simple_singleline(name.to_owned(), font, pal.text);
    job.wrap = egui::text::TextWrapping::truncate_at_width(room);
    let text = ui.painter().layout_job(job);
    let size = vec2(pic + text.size().x + chevron.size().x + 22.0, 30.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&response));
    let fill = if open || response.hovered() { theme::mix(pal.panel, pal.text, 0.08) } else { theme::mix(pal.panel, pal.text, 0.04) };
    ui.painter().rect(rect, theme::PILL, fill, Stroke::new(1.0, pal.border), StrokeKind::Inside);
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let mut x = rect.left() + 8.0;
    if let Some(t) = terrain {
        let r = Rect::from_center_size(pos2(x + 10.0, rect.center().y), vec2(20.0, 20.0));
        terrain_icon(ui, r, reg, t, blocks);
        x += pic;
    }
    let w = text.size().x;
    ui.painter().galley(pos2(x, rect.center().y - text.size().y / 2.0), text, pal.text);
    ui.painter().galley(pos2(x + w + 6.0, rect.center().y - chevron.size().y / 2.0), chevron, pal.weak);
    response
}

/// The picker of [`ground_picker`] in a popup under `chip`: the terrain
/// picked (made from its block the first time), noted among the recent
/// ones.
pub(crate) fn terrain_popup(chip: &egui::Response, id: egui::Id, tools: &mut ToolState, doc: &mut Document, blocks: &mut BlockLibrary, current: Option<&str>) -> Option<TerrainId> {
    let recent = tools.recent_terrains.clone();
    let pick = egui::Popup::from_toggle_button_response(chip)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| ground_picker_with(ui, id, &doc.world.registry, blocks, current, &recent))
        .and_then(|r| r.inner)?;
    let name = picked_terrain(pick, doc);
    tools.picked_terrain(&name);
    doc.world.registry.terrain_by_name(&name)
}

/// A list to pick from, with a search field: the terrains of the map, then
/// the game's whole blocks that are not terrains yet.
pub(crate) fn ground_picker(ui: &mut Ui, id: egui::Id, reg: &Registry, blocks: &mut BlockLibrary, current: Option<&str>) -> Option<Pick> {
    ground_picker_with(ui, id, reg, blocks, current, &[])
}

/// [`ground_picker`], the terrains picked lately (`recent`, by name) first.
pub(crate) fn ground_picker_with(ui: &mut Ui, id: egui::Id, reg: &Registry, blocks: &mut BlockLibrary, current: Option<&str>, recent: &[String]) -> Option<Pick> {
    let pal = Palette::of(ui);
    let ctx = ui.ctx().clone();
    ui.set_max_width(300.0);
    let mut search: String = ctx.data(|d| d.get_temp(id)).unwrap_or_default();
    let edit = crate::widgets::search(ui, &mut search, tr!("Search terrains and blocks"), 280.0);
    edit.request_focus();
    let needle = search.trim().to_lowercase();
    let matches = |name: &str, id: &str| needle.is_empty() || name.to_lowercase().contains(&needle) || id.contains(&needle);
    let mut picked = None;
    egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
        let entry = |ui: &mut Ui, selected: bool, name: &str, tip: &str, icon: &mut dyn FnMut(&mut Ui, Rect)| {
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::hover());
                icon(ui, r);
                ui.selectable_label(selected, name).on_hover_text(tip).clicked()
            })
            .inner
        };
        let lately: Vec<TerrainId> = if needle.is_empty() { recent.iter().filter_map(|n| reg.terrain_by_name(n)).collect() } else { Vec::new() };
        if !lately.is_empty() {
            ui.label(RichText::new(tr!("RECENT")).size(10.5).bold().color(pal.weak));
            for t in lately {
                let def = reg.terrain(t);
                if entry(ui, current == Some(def.name.as_str()), crate::i18n::tr_name(&def.name), &def.group, &mut |ui, r| terrain_icon(ui, r, reg, t.0, blocks)) {
                    picked = Some(Pick::Terrain(def.name.clone()));
                }
            }
            ui.add_space(4.0);
        }
        ui.label(RichText::new(tr!("IN THIS MAP")).size(10.5).bold().color(pal.weak));
        for (k, t) in reg.terrains.iter().enumerate() {
            if matches(&t.name, &t.group.to_lowercase()) && entry(ui, current == Some(t.name.as_str()), &t.name, &t.group, &mut |ui, r| terrain_icon(ui, r, reg, k as u16, blocks)) {
                picked = Some(Pick::Terrain(t.name.clone()));
            }
        }
        if let Some(cat) = blocks.catalogue.clone() {
            ui.add_space(4.0);
            ui.label(RichText::new(tr!("BLOCKS OF MINECRAFT {version}", version = cat.version)).size(10.5).bold().color(pal.weak));
            // Searching shows every match; otherwise the first ones.
            let limit = if needle.is_empty() { 120 } else { usize::MAX };
            let list = cat.blocks.iter().filter(|b| b.full_cube && matches(&b.name, &b.id) && reg.terrain_by_name(&b.name).is_none());
            for b in list.take(limit) {
                let texture = blocks.icon(&ctx, b);
                let icon = &mut |ui: &mut Ui, r: Rect| {
                    if let Some(t) = texture {
                        ui.painter().image(t, r, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
                    }
                };
                if entry(ui, false, &b.name, &b.id, icon) {
                    picked = Some(Pick::Block(b.clone()));
                }
            }
        } else {
            hint(ui, tr!("Every block of the game shows here once Blocks has read it."));
        }
    });
    ctx.data_mut(|d| d.insert_temp(id, search));
    if picked.is_some() {
        ctx.data_mut(|d| d.remove::<String>(id));
        ui.close();
    }
    picked
}

/// Patterns to start from, those saved, and saving this one.
pub fn pattern_presets(ui: &mut Ui, ps: &mut crate::tools::PatternSettings) {
    use crate::tools::PatternPreset;
    let current = ps.preset_name();
    let (mut load, mut forget) = (None, None);
    ui.horizontal(|ui| {
        crate::widgets::name_label(ui, tr!("Preset"), vec2(72.0, 18.0));
        let width = (ui.available_width() - 40.0).clamp(90.0, 190.0);
        crate::widgets::combo("noise preset").selected_text(current.clone().unwrap_or_else(|| tr!("Custom").to_owned())).width(width).show_ui(ui, |ui| {
            for p in PatternPreset::built_in() {
                if ui.selectable_label(current.as_deref() == Some(p.name.as_str()), &p.name).clicked() {
                    load = Some(p);
                }
            }
            // The grounds of the preset packages installed, a group each.
            for (package, presets) in crate::workshop::pattern_presets() {
                ui.separator();
                ui.label(egui::RichText::new(&package).size(11.0).color(Palette::of(ui).weak));
                for p in presets {
                    if ui.selectable_label(current.as_deref() == Some(p.name.as_str()), &p.name).clicked() {
                        load = Some(p);
                    }
                }
            }
            if !ps.saved.is_empty() {
                ui.separator();
                for (k, p) in ps.saved.iter().enumerate() {
                    ui.horizontal(|ui| {
                        if ui.selectable_label(current.as_deref() == Some(p.name.as_str()), &p.name).clicked() {
                            load = Some(p.clone());
                        }
                        if crate::widgets::remove_button(ui, tr!("Forget it")).clicked() {
                            forget = Some(k);
                        }
                    });
                }
            }
        });
        let save = crate::widgets::form_menu_button(ui, theme::glyph(Icon::Save).to_string(), |ui| {
            crate::widgets::name_prompt(ui, egui::Id::unique("noise preset name"), tr!("Save this pattern as"), current.as_deref().unwrap_or_default(), |n| ps.saved.iter().any(|p| p.name.eq_ignore_ascii_case(n)))
        });
        if let Some(name) = save.inner.flatten() {
            ps.save(&name);
        }
        save.response.on_hover_text(tr!("Save this pattern, to paint with it again"));
    });
    if let Some(p) = load {
        ps.load(&p);
    }
    if let Some(k) = forget {
        ps.saved.remove(k);
    }
}

/// Massif's noise painter: the noise, the blocks it lays out and their
/// shares, pictures of the result, and painting it over the whole map.
fn pattern_settings(ui: &mut Ui, tools: &mut ToolState, doc: &mut Document, blocks: &mut BlockLibrary) {
    let pal = Palette::of(ui);
    hint(ui, tr!("Blocks mixed by a noise, each over its share of the ground. Neighbours in the list meet on the ground."));
    ui.add_space(2.0);
    pattern_presets(ui, &mut tools.pattern);

    // ---- the noise -------------------------------------------------------
    section(ui, Icon::Waves, tr!("Noise"));
    pattern_noise_rows(ui, &mut tools.pattern.pattern);

    // ---- the blocks, in their order, with their shares -----------------
    section(ui, Icon::Blocks, tr!("Blocks"));
    let ps = &mut tools.pattern;
    let (mut moved, mut remove, mut replace) = (None, None, None);
    {
        let reg = &doc.world.registry;
        // Fixed columns, the same in every row: the icon, the name, the
        // share taking what is left, and the bin, always inside the panel.
        let gap = ui.spacing().item_spacing.x;
        let bin = ui.spacing().interact_size.y.clamp(22.0, 26.0);
        let row_w = ui.available_width();
        let name_w = (row_w * 0.36).clamp(48.0, 120.0);
        let share_w = (row_w - 22.0 - name_w - bin - 3.0 * gap - 1.0).max(44.0);
        for k in 0..ps.terrains.len() {
            let name = ps.terrains[k].0.clone();
            let terrain = reg.terrain_by_name(&name);
            let row = ui
                .horizontal(|ui| {
                    // The icon is the handle to move a block up or down.
                    let drag_id = egui::Id::unique(("noise block", k));
                    ui.dnd_drag_source(drag_id, k, |ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(22.0, 22.0), Sense::hover());
                        match terrain {
                            Some(t) => terrain_icon(ui, r, reg, t.0, blocks),
                            None => {
                                ui.painter().rect_stroke(r.shrink(3.0), 4, Stroke::new(1.2, pal.danger), StrokeKind::Inside);
                            }
                        }
                    })
                    .response
                    .on_hover_text(tr!("Drag it up or down the list: neighbours in the list meet on the ground"));
                    // Its name: click to put another block in its place.
                    let ink = if terrain.is_some() { pal.text } else { pal.danger };
                    let label = ui
                        .allocate_ui_with_layout(vec2(name_w, 22.0), egui::Layout::left_to_right(Align::Center), |ui| {
                            ui.set_width(name_w);
                            ui.add(egui::Label::new(RichText::new(&name).color(ink)).truncate().sense(Sense::click()))
                        })
                        .inner
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(if terrain.is_some() { tr!("Change it") } else { tr!("Not a terrain of this map: change it") });
                    egui::Popup::menu(&label).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
                        if let Some(pick) = ground_picker(ui, egui::Id::unique(("noise block search", k)), reg, blocks, Some(&name)) {
                            replace = Some((k, pick));
                        }
                    });
                    let mut share = ps.share(k);
                    let field = ui.add(
                        crate::widgets::Field::new(&mut share, 0.0..=1.0)
                            .width(share_w)
                            .custom_formatter(|v, _| format!("{:.0}%", v * 100.0))
                            .custom_parser(crate::widgets::parse_percent),
                    );
                    if field.on_hover_text(tr!("Its share of the ground: the others share the rest")).changed() {
                        ps.set_share(k, share);
                    }
                    if crate::widgets::remove_button(ui, tr!("Take it out")).clicked() {
                        remove = Some(k);
                    }
                })
                .response;
            // A block dragged over a row goes there: a line shows where.
            if let Some(from) = row.dnd_hover_payload::<usize>()
                && *from != k
            {
                let y = if *from > k { row.rect.top() - 1.0 } else { row.rect.bottom() + 1.0 };
                ui.painter().hline(row.rect.x_range(), y, Stroke::new(2.0, pal.accent));
            }
            if let Some(from) = row.dnd_release_payload::<usize>() {
                moved = Some((*from, k));
            }
        }
    }
    if let Some((from, to)) = moved {
        ps.reorder(from, to);
    }
    if let Some(k) = remove {
        ps.remove(k);
    }
    if let Some((k, pick)) = replace {
        let name = picked_terrain(pick, doc);
        let ps = &mut tools.pattern;
        match ps.terrains.iter().position(|t| t.0.eq_ignore_ascii_case(&name)) {
            // Already in the list elsewhere: the two swap places.
            Some(j) if j != k => ps.terrains.swap(j, k),
            Some(_) => {}
            None => ps.terrains[k].0 = name,
        }
    }
    let mut added = None;
    ui.horizontal(|ui| {
        crate::widgets::form_menu_button(ui, theme::with_icon(Icon::Plus, tr!("Add a block")), |ui| {
            if let Some(pick) = ground_picker(ui, egui::Id::unique("noise block add"), &doc.world.registry, blocks, None) {
                added = Some(pick);
            }
        });
        let selected = doc.world.registry.terrain(TerrainId(tools.terrain)).name.clone();
        if !tools.pattern.terrains.iter().any(|t| t.0 == selected)
            && crate::widgets::button(ui, theme::with_icon(Icon::Pipette, &selected)).on_hover_text(tr!("Add the terrain chosen in Terrain or Blocks")).clicked()
        {
            added = Some(Pick::Terrain(selected));
        }
    });
    if let Some(pick) = added {
        let name = picked_terrain(pick, doc);
        tools.pattern.add(&name);
    }
    if tools.pattern.terrains.is_empty() {
        hint(ui, tr!("No block yet: add one."));
    }

    // ---- what it looks like ----------------------------------------------
    pattern_pictures(ui, tools, doc);

    // ---- over the whole map ----------------------------------------------
    ui.add_space(6.0);
    let ready = tools.pattern.sampler(&doc.world.registry).is_some();
    if ui
        .add_enabled(ready, egui::Button::new(theme::with_icon(Icon::Map, tr!("Paint the whole map"))))
        .on_hover_text(tr!("This noise over every column of the active level, in the background; one step to undo"))
        .clicked()
    {
        tools.pattern.paint_map = true;
    }
    hint(
        ui,
        if tools.filter.is_active() {
            tr!("Only where the options of Brush Settings let the brush act.")
        } else {
            tr!("Every column of the active level: Brush Settings ▸ Options limit it (only on grass, a height band…).")
        },
    );
    if let Some(n) = tools.pattern.done {
        hint(ui, &tr!("{n} columns changed over the whole map.", n));
    }
}

/// The noise of a pattern: its shape, its basis, its size and detail, its
/// stretch, its edges, how its neighbours blend, its seed. Shared by the
/// Paint tool and the graph's Noise paint node. True when one changed.
pub fn pattern_noise_rows(ui: &mut Ui, p: &mut massif_core::pattern::Pattern) -> bool {
    use massif_core::noise::Basis;
    use massif_core::pattern::{MAX_OCTAVES, MAX_STRETCH, PatternKind};
    let mut changed = false;
    ui.horizontal(|ui| {
        crate::widgets::name_label(ui, tr!("Shape"), vec2(72.0, 18.0)).on_hover_text(tr!("Patches, thin veins, blobs with creases, cells, or wavering stripes"));
        crate::widgets::combo("pattern kind").selected_text(crate::i18n::tr_name(p.kind.label())).width(120.0).show_ui(ui, |ui| {
            for k in PatternKind::ALL {
                changed |= ui.selectable_value(&mut p.kind, k, crate::i18n::tr_name(k.label())).changed();
            }
        });
    });
    let fractal = p.kind.is_fractal();
    ui.add_enabled_ui(fractal, |ui| {
        ui.horizontal(|ui| {
            crate::widgets::name_label(ui, tr!("Noise"), vec2(72.0, 18.0)).on_hover_text(tr!("Simplex: round shapes · Perlin: a little squarer · Value: soft, blocky blobs"));
            crate::widgets::combo("pattern noise").selected_text(crate::i18n::tr_name(p.noise.label())).width(120.0).show_ui(ui, |ui| {
                for b in Basis::ALL {
                    changed |= ui.selectable_value(&mut p.noise, b, crate::i18n::tr_name(b.label())).changed();
                }
            });
        });
    });
    changed |= tip_row(ui, tr!("Size"), tr!("The size of the largest shapes"), |ui| {
        ui.add(crate::widgets::Field::new(&mut p.scale, 2.0..=600.0).logarithmic(true).suffix(tr!(" blocks")).max_decimals(0))
    });
    ui.add_enabled_ui(fractal, |ui| {
        changed |= tip_row(ui, tr!("Octaves"), tr!("Layers of finer and finer detail over the largest shapes"), |ui| {
            ui.add(crate::widgets::Field::new(&mut p.octaves, 1..=MAX_OCTAVES))
        });
        changed |= tip_row(ui, tr!("Lacunarity"), tr!("How much finer each layer of detail is than the one before"), |ui| {
            ui.add(crate::widgets::Field::new(&mut p.lacunarity, 1.0..=4.0).max_decimals(2))
        });
        changed |= tip_row(ui, tr!("Gain"), tr!("How much each layer of detail counts: low, smooth edges; high, ragged ones"), |ui| {
            ui.add(crate::widgets::Field::new(&mut p.gain, 0.0..=1.0).max_decimals(2))
        });
    });
    changed |= tip_row(ui, tr!("Stretch"), tr!("Draws the shapes out along the direction: streaks, bands"), |ui| {
        ui.add(crate::widgets::Field::new(&mut p.stretch, 1.0..=MAX_STRETCH).logarithmic(true).suffix("×").max_decimals(1))
    });
    ui.add_enabled_ui(p.stretch > 1.01 || p.kind == PatternKind::Stripes, |ui| {
        changed |= tip_row(ui, tr!("Direction"), tr!("The way the shapes run: 0° east–west, 90° north–south"), |ui| {
            ui.add(crate::widgets::Field::new(&mut p.angle, 0.0..=180.0).suffix("°").max_decimals(0))
        });
    });
    changed |= tip_row(ui, tr!("Soft edges"), tr!("Blocks of each side scattered into the other along the edges"), |ui| {
        ui.add(
            crate::widgets::Field::new(&mut p.softness, 0.0..=1.0)
                .custom_formatter(|v, _| format!("{:.0}%", v * 100.0))
                .custom_parser(crate::widgets::parse_percent),
        )
    });
    changed |= tip_row(ui, tr!("Blend"), tr!("Neighbours in the list dithered into each other: 0, sharp bands; 100%, a gradient from one to the next"), |ui| {
        ui.add(
            crate::widgets::Field::new(&mut p.blend, 0.0..=1.0)
                .custom_formatter(|v, _| format!("{:.0}%", v * 100.0))
                .custom_parser(crate::widgets::parse_percent),
        )
    });
    ui.horizontal(|ui| {
        crate::widgets::name_label(ui, tr!("Seed"), vec2(72.0, 18.0)).on_hover_text(tr!("Another layout of the same pattern"));
        changed |= crate::widgets::drag(ui, egui::DragValue::new(&mut p.seed)).changed();
        if ui.small_button(theme::glyph(Icon::Dices).to_string()).on_hover_text(tr!("Another layout")).clicked() {
            p.seed = p.seed.wrapping_mul(1_103_515_245).wrapping_add(12_345) % 1_000_000_000;
            changed = true;
        }
    });
    changed
}

/// Pictures of a pattern: the ground it paints and its noise, side by side,
/// eight of its shapes across, and how its values spread between its
/// blocks.
fn pattern_pictures(ui: &mut Ui, tools: &ToolState, doc: &Document) {
    let pal = Palette::of(ui);
    let reg = &doc.world.registry;
    let Some(sampler) = (|| {
        // Made again only when the pattern or the colours change.
        let key = {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            format!("{:?}{:?}", tools.pattern.pattern, tools.pattern.terrains).hash(&mut h);
            reg.terrains.iter().map(|t| t.color).collect::<Vec<_>>().hash(&mut h);
            h.finish()
        };
        let id = egui::Id::unique("pattern pictures");
        type Pictures = (u64, egui::TextureHandle, egui::TextureHandle, massif_core::pattern::Spread, Vec<Color32>);
        let cached: Option<Pictures> = ui.ctx().data(|d| d.get_temp(id));
        if let Some(c) = cached.filter(|c| c.0 == key) {
            return Some(c);
        }
        let sampler = tools.pattern.sampler(reg)?;
        let n = 128usize;
        let span = (tools.pattern.pattern.scale * 8.0).max(32.0) / n as f32;
        let at = |c: usize| (((c % n) as f32 * span) as i32, ((c / n) as f32 * span) as i32);
        let ground: Vec<u8> = (0..n * n)
            .flat_map(|c| {
                let (x, z) = at(c);
                sampler.terrain(x, z).map_or([60, 60, 60], |t| reg.terrain(t).color)
            })
            .collect();
        let noise: Vec<u8> = (0..n * n)
            .flat_map(|c| {
                let (x, z) = at(c);
                let v = (sampler.rank(x, z) * 255.0) as u8;
                [v, v, v]
            })
            .collect();
        let load = |name: &str, rgb: &[u8]| ui.ctx().load_texture(name, egui::ColorImage::from_rgb([n, n], rgb), egui::TextureOptions::NEAREST);
        let colours = sampler.cumulative().iter().map(|(t, _)| theme::rgb(reg.terrain(*t).color)).collect();
        let pictures: Pictures = (key, load("pattern ground", &ground), load("pattern noise", &noise), sampler.spread(64), colours);
        ui.ctx().data_mut(|d| d.insert_temp(id, pictures.clone()));
        Some(pictures)
    })() else {
        return;
    };
    let (_, ground, noise, spread, colours) = sampler;
    ui.add_space(6.0);
    let side = ((ui.available_width() - 8.0) / 2.0).clamp(60.0, 150.0);
    ui.horizontal(|ui| {
        for (texture, caption, tip) in [(&ground, tr!("Ground"), tr!("What it paints")), (&noise, tr!("Noise"), tr!("Its noise, dark to light: the blocks follow it in the order of the list"))] {
            ui.vertical(|ui| {
                ui.add(egui::Image::new(texture).fit_to_exact_size(vec2(side, side)).corner_radius(theme::TILE_RADIUS)).on_hover_text(tip);
                ui.label(RichText::new(caption).size(11.0).color(pal.weak));
            });
        }
    });
    // The spread of its values, each step in the colour of its block.
    let width = 2.0 * side + ui.spacing().item_spacing.x;
    let (rect, response) = ui.allocate_exact_size(vec2(width, 34.0), Sense::hover());
    let painter = ui.painter_at(rect);
    painter.rect_filled(rect, 4, pal.header);
    let bins = spread.density.len();
    for (k, d) in spread.density.iter().enumerate() {
        let (x0, x1) = (rect.left() + rect.width() * k as f32 / bins as f32, rect.left() + rect.width() * (k + 1) as f32 / bins as f32);
        let middle = (k as f32 + 0.5) / bins as f32;
        let band = spread.limits.iter().position(|l| middle < *l).unwrap_or(spread.limits.len().saturating_sub(1));
        let colour = colours.get(band).copied().unwrap_or(pal.weak);
        let top = rect.bottom() - (rect.height() - 3.0) * d;
        painter.rect_filled(Rect::from_min_max(pos2(x0, top), pos2(x1 + 0.5, rect.bottom())), 0, colour);
    }
    for l in &spread.limits[..spread.limits.len().saturating_sub(1)] {
        let x = rect.left() + rect.width() * l;
        painter.vline(x, rect.y_range(), Stroke::new(1.0, pal.text.gamma_multiply(0.55)));
    }
    response.on_hover_text(tr!("How often each value of the noise comes, low to high, in the colour of the block it gives"));
    hint(ui, &tr!("{value:.0} blocks across", value = tools.pattern.pattern.scale * 8.0));
}

/// The rules of the automatic biomes: how the land is read, and the biome
/// of each kind of it.
pub fn land_rules(ui: &mut Ui, rules: &mut massif_core::auto::BiomeRules, reg: &mut Registry, cat: Option<&massif_assets::Catalogue>) {
    use massif_core::auto::Land;
    let pal = Palette::of(ui);
    section(ui, Icon::Ruler, tr!("Reading the land"));
    egui::Grid::new("land thresholds").num_columns(4).spacing([10.0, 4.0]).show(ui, |ui| {
        let blocks = |ui: &mut Ui, label: &str, v: &mut f32, hover: &str| {
            ui.label(label).on_hover_text(hover);
            crate::widgets::drag(ui, egui::DragValue::new(v).range(0.0..=384.0).speed(0.5).max_decimals(0).suffix(tr!(" blocks")));
        };
        blocks(ui, tr!("Deep water from"), &mut rules.deep_water, tr!("Water at least this deep is deep water"));
        ui.label(tr!("Rivers up to")).on_hover_text(tr!("Water with a bank on both sides within this width is a river"));
        crate::widgets::drag(ui, egui::DragValue::new(&mut rules.river_width).range(4..=64).suffix(tr!(" blocks wide")));
        ui.end_row();
        blocks(ui, tr!("Shores up to"), &mut rules.shore_height, tr!("Ground at most this high over the water beside it is its shore"));
        ui.label(tr!("Cliffs from")).on_hover_text(tr!("Slopes at least this steep are rock, whatever grows on them"));
        crate::widgets::drag(ui, egui::DragValue::new(&mut rules.steep).range(10.0..=85.0).speed(0.5).max_decimals(0).suffix("°"));
        ui.end_row();
        blocks(ui, tr!("Hills from"), &mut rules.hills, tr!("Height over the sea where the hills begin"));
        blocks(ui, tr!("Mountains from"), &mut rules.mountains, tr!("Height over the sea where the mountains begin"));
        ui.end_row();
        blocks(ui, tr!("Peaks from"), &mut rules.peaks, tr!("Height over the sea where the peaks begin"));
        ui.end_row();
    });
    rules.mountains = rules.mountains.max(rules.hills);
    rules.peaks = rules.peaks.max(rules.mountains);
    section(ui, Icon::Trees, tr!("The biome of each kind of land"));
    let groups = biome_choices(reg, cat);
    let mut chosen: Option<(Land, BiomeChoice)> = None;
    egui::Grid::new("land biomes").num_columns(2).spacing([14.0, 4.0]).striped(true).show(ui, |ui| {
        for land in Land::ALL {
            ui.label(crate::i18n::tr_name(land.label())).on_hover_text(crate::i18n::tr_name(land.hint()));
            let current = rules.biome_of(land).to_owned();
            let name = reg.biome_by_id(&current).map_or(current.as_str(), |b| reg.biome(b).name.as_str()).to_owned();
            let mut picked = None;
            ui.horizontal(|ui| {
                if let Some(b) = reg.biome_by_id(&current) {
                    swatch(ui, theme::rgb(reg.biome(b).color));
                }
                crate::widgets::combo(("land biome", land)).selected_text(name).width(210.0).show_ui(ui, |ui| {
                    // The game's, then each mod's, under its name.
                    for (group, choices) in &groups {
                        if groups.len() > 1 {
                            biome_group_title(ui, group, choices.len());
                        }
                        for c in choices {
                            if ui.selectable_label(c.def.id == current, &c.def.name).on_hover_text(&c.def.id).clicked() {
                                picked = Some(c.clone());
                            }
                        }
                    }
                });
                ui.label(RichText::new(crate::i18n::tr_name(land.hint())).size(11.0).color(pal.weak));
            });
            if let Some(c) = picked {
                chosen = Some((land, c));
            }
            ui.end_row();
        }
    });
    if let Some((land, c)) = chosen {
        c.intern(reg);
        rules.set_biome(land, &c.def.id);
    }
}

/// The rules of the automatic paint: the terrains of each biome.
pub fn paint_rules(ui: &mut Ui, rules: &mut massif_core::auto::PaintRules, reg: &Registry) {
    let pal = Palette::of(ui);
    ui.horizontal(|ui| {
        ui.label(tr!("Cliffs from")).on_hover_text(tr!("Slopes at least this steep get the cliffs' terrain"));
        crate::widgets::drag(ui, egui::DragValue::new(&mut rules.steep).range(10.0..=85.0).speed(0.5).max_decimals(0).suffix("°"));
        ui.add_space(12.0);
        crate::widgets::checkbox(ui, &mut rules.read_the_land, tr!("where the biome is automatic, paint as the land is"))
            .on_hover_text(tr!("Unset biomes count as automatic"));
    });
    ui.add_space(4.0);
    egui::Grid::new("biome paint").num_columns(4).spacing([10.0, 4.0]).striped(true).show(ui, |ui| {
        for title in [tr!("Biome"), tr!("Ground"), tr!("Cliffs"), tr!("Under water")] {
            ui.label(RichText::new(title).size(11.5).color(pal.weak));
        }
        ui.end_row();
        for biome in reg.biomes.iter().skip(1) {
            ui.horizontal(|ui| {
                swatch(ui, theme::rgb(biome.color));
                ui.label(&biome.name);
            });
            let paint = rules.of(&biome.id).cloned();
            let mut changed: Option<(usize, String)> = None;
            for k in 0..3 {
                let current = paint.as_ref().map_or("", |p| [p.ground.as_str(), p.cliffs.as_str(), p.underwater.as_str()][k]).to_owned();
                let shown = if current.is_empty() { tr!("— as it is").to_owned() } else { current.clone() };
                crate::widgets::combo(("biome paint", &biome.id, k)).selected_text(shown).width(128.0).show_ui(ui, |ui| {
                    if ui.selectable_label(current.is_empty(), tr!("— as it is")).clicked() {
                        changed = Some((k, String::new()));
                    }
                    for terrain in &reg.terrains {
                        if ui.selectable_label(terrain.name == current, &terrain.name).clicked() {
                            changed = Some((k, terrain.name.clone()));
                        }
                    }
                });
            }
            if let Some((k, name)) = changed {
                let p = rules.of_mut(&biome.id);
                match k {
                    0 => p.ground = name,
                    1 => p.cliffs = name,
                    _ => p.underwater = name,
                }
            }
            ui.end_row();
        }
    });
}

/// The point of the compass nearest a direction in degrees.
fn compass(degrees: f32) -> &'static str {
    const POINTS: [&str; 8] = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];
    POINTS[((degrees.rem_euclid(360.0) + 22.5) / 45.0) as usize % 8]
}

/// A compass to point the facing test: north up, as on the map. Dragging
/// turns it; the wedge is the spread it accepts.
fn facing_dial(ui: &mut Ui, f: &mut massif_core::filter::Filter) {
    let pal = Palette::of(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(64.0, 64.0), Sense::click_and_drag());
    let (centre, radius) = (rect.center(), 26.0);
    if let Some(p) = response.interact_pointer_pos().filter(|_| response.dragged() || response.clicked()) {
        let d = p - centre;
        if d.length() > 3.0 {
            // Up is north, clockwise to the east.
            f.facing = d.x.atan2(-d.y).to_degrees().rem_euclid(360.0).round();
            f.facing_on = true;
        }
    }
    let painter = ui.painter_at(rect);
    let on = f.facing_on;
    let ink = if on { pal.accent } else { pal.weak };
    painter.circle(centre, radius, pal.header, Stroke::new(1.0, pal.border));
    let at = |degrees: f32, r: f32| {
        let a = degrees.to_radians();
        centre + vec2(a.sin(), -a.cos()) * r
    };
    if on {
        // The wedge of directions let through.
        let spread = f.facing_spread.clamp(1.0, 180.0);
        let steps = (spread / 6.0).ceil().max(2.0) as i32;
        let mut points = vec![centre];
        for k in -steps..=steps {
            points.push(at(f.facing + spread * k as f32 / steps as f32, radius - 1.0));
        }
        if spread >= 179.0 {
            painter.circle_filled(centre, radius - 1.0, ink.gamma_multiply(0.28));
        } else {
            // A fan of triangles: the wedge may be wider than half a turn.
            for pair in points[1..].windows(2) {
                painter.add(egui::Shape::convex_polygon(vec![centre, pair[0], pair[1]], ink.gamma_multiply(0.28), Stroke::NONE));
            }
        }
    }
    for (degrees, name) in [(0.0, "N"), (90.0, "E"), (180.0, "S"), (270.0, "W")] {
        painter.text(at(degrees, radius - 7.0), egui::Align2::CENTER_CENTER, name, egui::FontId::proportional(8.5), pal.weak);
    }
    painter.line_segment([centre, at(f.facing, radius - 2.0)], Stroke::new(if on { 2.0 } else { 1.0 }, ink));
    painter.circle_filled(at(f.facing, radius - 2.0), 3.0, ink);
    painter.circle_filled(centre, 2.0, ink);
    response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(tr!("Drag to turn (north up)"));
}

/// One of the two height limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Limit {
    Above,
    Below,
}

/// A height limit as written: a whole number as one, with its fraction
/// (19.375) otherwise, to the eighth of a block of layers and slabs.
fn limit_text(v: f64) -> String {
    let s = format!("{v:.3}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".to_owned() } else { s.to_owned() }
}

/// The field of a height limit: whole blocks, as filters always had, slid
/// or typed; a height typed with its fraction (19.375, the top of layered
/// ground) kept as typed. With Settings ▸ Appearance ▸ Heights with
/// decimals, slid in eighths of a block. Whether it changed.
fn limit_field(ui: &mut Ui, on: bool, v: &mut f32, range: std::ops::RangeInclusive<f32>) -> bool {
    let eighths = crate::inspect::decimals(ui.ctx());
    let typed = std::cell::Cell::new(false);
    let changed = ui
        .add_enabled(
            on,
            crate::widgets::Field::new(v, range)
                .width(64.0)
                .custom_formatter(|x, _| limit_text(x))
                .custom_parser(|s| {
                    typed.set(true);
                    s.trim().replace(',', ".").parse::<f64>().ok().filter(|x| x.is_finite())
                }),
        )
        .changed();
    if changed && !typed.get() {
        *v = if eighths { (*v * 8.0).round() / 8.0 } else { v.round() };
    }
    changed
}

/// The brush's height limits, in one well: the land of the map seen from the
/// side with the limits across it, then the limits turned on and set.
fn height_limits(ui: &mut Ui, f: &mut massif_core::filter::Filter, heights: Option<&crate::doc::Heights>, min_y: i32, max_y: i32, sea: i32) {
    let top = max_y - 1;
    crate::widgets::well(ui, |ui| {
        land_profile(ui, f, heights, min_y, max_y, sea);
        // The heights typed last, kept while a limit is off so that turning it
        // on again brings them back.
        let kept = egui::Id::unique("height limits kept");
        let (mut last_above, mut last_below): (Option<f32>, Option<f32>) = ui.ctx().data_mut(|d| d.get_persisted(kept)).unwrap_or_default();
        let (lowest, top, sea) = (min_y as f32, top as f32, sea as f32);
        if f.above.is_some() {
            last_above = f.above;
        }
        if f.below.is_some() {
            last_below = f.below;
        }
        crate::widgets::row(ui, tr!("At or above"), |ui| {
            let mut on = f.above.is_some();
            if crate::widgets::switch(ui, &mut on).changed() {
                // The height typed last, else from the sea up, or under the other limit.
                f.above = on.then(|| last_above.unwrap_or_else(|| f.below.map_or(sea, |b| b.min(sea))).clamp(lowest, top));
            }
            ui.add_space(6.0);
            let mut v = f.above.or(last_above).unwrap_or(sea);
            if limit_field(ui, on, &mut v, lowest..=top) {
                f.above = Some(f.below.map_or(v, |b| v.min(b)));
            }
        });
        crate::widgets::row(ui, tr!("At or below"), |ui| {
            let mut on = f.below.is_some();
            if crate::widgets::switch(ui, &mut on).changed() {
                // The height typed last, else a little over the sea, or over the other limit.
                f.below = on.then(|| last_below.unwrap_or_else(|| f.above.map_or(sea + 24.0, |a| a.max(sea + 24.0))).clamp(lowest, top));
            }
            ui.add_space(6.0);
            let mut v = f.below.or(last_below).unwrap_or(sea + 24.0);
            if limit_field(ui, on, &mut v, lowest..=top) {
                f.below = Some(f.above.map_or(v, |a| v.max(a)));
            }
        });
        let now = (f.above.or(last_above), f.below.or(last_below));
        ui.ctx().data_mut(|d| d.insert_persisted(kept, now));
        if f.above.is_some() && f.below.is_some() {
            crate::widgets::row(ui, tr!("Acts"), |ui| {
                if let Some(k) = crate::widgets::button_group(ui, "height band side", &[tr!("Between"), tr!("Outside")], &[!f.beyond, f.beyond]) {
                    f.beyond = k == 1;
                }
            });
        }
        crate::widgets::row(ui, &tr!("Soften the edges ({fade} blocks)", fade = massif_core::filter::FADE), |ui| {
            ui.add_enabled_ui(f.above.is_some() || f.below.is_some(), |ui| crate::widgets::switch(ui, &mut f.fade));
        });
    });
    let caption = match (f.above, f.below) {
        (None, None) => tr!("Acts at every height").to_owned(),
        (Some(a), None) => tr!("Acts at {a} and above", a),
        (None, Some(b)) => tr!("Acts at {b} and below", b),
        (Some(a), Some(b)) if f.beyond => tr!("Acts below {a} and above {b}", a, b),
        (Some(a), Some(b)) => tr!("Acts from {a} to {b}", a, b),
    };
    let share = heights.filter(|h| h.total > 0 && (f.above.is_some() || f.below.is_some())).map(|h| tr!(" · {value:.0} % of the map", value = h.share(f) * 100.0)).unwrap_or_default();
    ui.add_space(2.0);
    hint(ui, &tr!("{caption}{share}", caption, share));
}

/// A convex polygon added to `mesh` as a fan of triangles, each corner
/// coloured by `colour`.
fn fan(mesh: &mut egui::Mesh, corners: &[egui::Pos2], colour: impl Fn(egui::Pos2) -> Color32) {
    if corners.len() < 3 {
        return;
    }
    let i = mesh.vertices.len() as u32;
    for &p in corners {
        mesh.colored_vertex(p, colour(p));
    }
    for k in 1..corners.len() as u32 - 1 {
        mesh.add_triangle(i, i + k, i + k + 1);
    }
}

/// The part of a convex polygon between the heights `top` and `bottom` of
/// the screen (`top` above).
fn clip_between(corners: &[egui::Pos2], top: f32, bottom: f32) -> Vec<egui::Pos2> {
    // Keeping the side of a level where `keep` holds, one edge at a time.
    let clip = |points: Vec<egui::Pos2>, level: f32, keep: &dyn Fn(f32) -> bool| {
        let mut out = Vec::with_capacity(points.len() + 2);
        for (k, &p) in points.iter().enumerate() {
            let q = points[(k + 1) % points.len()];
            if keep(p.y) {
                out.push(p);
            }
            if keep(p.y) != keep(q.y) {
                let t = (level - p.y) / (q.y - p.y);
                out.push(pos2(p.x + (q.x - p.x) * t, level));
            }
        }
        out
    };
    if corners.len() < 3 || top >= bottom {
        return Vec::new();
    }
    let under = clip(corners.to_vec(), top, &|y| y >= top);
    if under.len() < 3 {
        return Vec::new();
    }
    clip(under, bottom, &|y| y <= bottom)
}

/// `values`, spread evenly from one end to the other (NaN where there is
/// none), at `n` points spread the same way: the mean of the values around
/// each point when there are more values than points, else read between
/// the two nearest.
fn resample(values: &[f32], n: usize) -> Vec<f32> {
    let m = values.len();
    if m == 0 {
        return vec![f32::NAN; n];
    }
    (0..n)
        .map(|i| {
            let at = if n > 1 { i as f32 / (n - 1) as f32 } else { 0.5 } * m as f32 - 0.5;
            if m > n {
                let reach = 0.5 * m as f32 / (n - 1).max(1) as f32;
                let first = ((at - reach).ceil().max(0.0) as usize).min(m - 1);
                let last = ((at + reach).floor().max(0.0) as usize).clamp(first, m - 1);
                let (sum, count) = values[first..=last].iter().filter(|v| !v.is_nan()).fold((0.0, 0), |(s, c), v| (s + v, c + 1));
                if count > 0 { sum / count as f32 } else { f32::NAN }
            } else {
                let k = (at.floor().max(0.0) as usize).min(m - 1);
                let (p, q) = (values[k], values[(k + 1).min(m - 1)]);
                let t = (at - k as f32).clamp(0.0, 1.0);
                match (p.is_nan(), q.is_nan()) {
                    (false, false) => p + (q - p) * t,
                    (false, true) => p,
                    (true, false) => q,
                    (true, true) => f32::NAN,
                }
            }
        })
        .collect()
}

/// The map seen from the side, cut from west to east through its highest
/// column: the land in grey, the sea in blue, and in the accent the land at
/// the heights the brush acts on, between the limits' lines. Each limit is a
/// line across, dragged up or down (Shift: finely), its height on the scale
/// at the right; pressed elsewhere, the nearest limit comes to the pointer.
fn land_profile(ui: &mut Ui, f: &mut massif_core::filter::Filter, heights: Option<&crate::doc::Heights>, min_y: i32, max_y: i32, sea: i32) {
    let pal = Palette::of(ui);
    let top = max_y - 1;
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 150.0), Sense::click_and_drag());
    let painter = ui.painter_at(rect);
    let heights = heights.filter(|h| h.total > 0);
    let water = Color32::from_rgb(86, 132, 204);
    let small = egui::FontId::proportional(10.0);

    // The heights shown: the land's and the sea's, with a margin. The limits
    // do not stretch them: one beyond them waits at the edge.
    let (lo, hi) = heights.map_or((sea - 24, sea + 72), |h| (h.lo.min(sea), h.hi().max(sea)));
    let pad = ((hi - lo) / 10).max(4);
    let v0 = (lo - pad).max(min_y) as f32;
    let v1 = ((hi + pad).min(max_y) as f32).max(v0 + 16.0);
    // The scale on the right: as wide as its longest label.
    let sea_label = tr!("sea {sea}", sea);
    let widest = [sea_label.clone(), (v0 as i32).to_string(), (v1 as i32).to_string(), limit_text(f.above.unwrap_or(0.0) as f64), limit_text(f.below.unwrap_or(0.0) as f64)]
        .into_iter()
        .map(|s| painter.layout_no_wrap(s, small.clone(), pal.text).size().x)
        .fold(0.0f32, f32::max);
    let plot = Rect::from_min_max(pos2(rect.left(), rect.top() + 14.0), pos2(rect.right() - widest - 18.0, rect.bottom() - 12.0));
    let label_x = plot.right() + 9.0;
    let y_of = |e: f32| plot.bottom() - (e - v0) / (v1 - v0) * plot.height();
    let e_at = |y: f32| v0 + (plot.bottom() - y) / plot.height() * (v1 - v0);
    // A limit's line: under the blocks at `above`, over those at `below`;
    // at a limit with a fraction itself (the filter compares the precise
    // height there).
    let level = |l: Limit, v: f32| match l {
        _ if v.fract() != 0.0 => v,
        Limit::Above => v - 0.5,
        Limit::Below => v + 0.5,
    };
    let line_y = |l: Limit, v: f32| y_of(level(l, v).clamp(v0, v1));
    // Where the heights are, for the tests.
    ui.data_mut(|d| d.insert_temp(egui::Id::unique("height profile"), (plot, v0, v1)));
    // The share of the map at or above each height, from the lowest.
    let from_top: Vec<f32> = heights.map_or_else(Vec::new, |h| {
        let mut shares = vec![0.0; h.counts.len() + 1];
        let mut sum = 0u64;
        for k in (0..h.counts.len()).rev() {
            sum += h.counts[k] as u64;
            shares[k] = (sum as f64 / h.total as f64) as f32;
        }
        shares
    });
    let lowest = heights.map_or(0, |h| h.lo);
    let share_from = |y: i32| from_top.get((y - lowest).max(0) as usize).copied().unwrap_or(0.0);

    // ---- dragging a limit ---------------------------------------------------
    let id = response.id.with("limit");
    let pointer = response.interact_pointer_pos().or(response.hover_pos());
    let nearest = |y: f32, f: &massif_core::filter::Filter| {
        [(Limit::Above, f.above), (Limit::Below, f.below)]
            .into_iter()
            .filter_map(|(l, v)| v.map(|v| (l, (line_y(l, v) - y).abs())))
            .min_by(|a, b| a.1.total_cmp(&b.1))
    };
    // The limit held, and the height its line is at, not yet rounded: the
    // one nearest to where the button went down.
    let mut held: Option<(Limit, f32)> = ui.data(|d| d.get_temp(id));
    if (response.drag_started() || response.clicked())
        && let Some(p) = ui.input(|i| i.pointer.press_origin()).or(pointer)
        && let Some((l, _)) = nearest(p.y, f)
    {
        let v = match l {
            Limit::Above => f.above,
            Limit::Below => f.below,
        };
        held = v.map(|v| (l, level(l, v)));
    }
    if (response.dragged() || response.clicked())
        && let (Some(p), Some((l, e))) = (pointer, held)
    {
        let fine = ui.input(|i| i.modifiers.shift) && !response.clicked();
        let e = if fine { e - response.drag_delta().y / plot.height() * (v1 - v0) * 0.1 } else { e_at(p.y) }.clamp(v0, v1);
        match l {
            Limit::Above => f.above = Some(f.below.map_or((e + 0.5).round(), |b| (e + 0.5).round().min(b)).clamp(min_y as f32, top as f32)),
            Limit::Below => f.below = Some(f.above.map_or((e - 0.5).round(), |a| (e - 0.5).round().max(a)).clamp(min_y as f32, top as f32)),
        }
        held = Some((l, e));
    }
    if response.drag_stopped() || response.clicked() || !(response.dragged() || response.is_pointer_button_down_on()) {
        held = None;
    }
    ui.data_mut(|d| match held {
        Some(h) => {
            d.insert_temp(id, h);
        }
        None => d.remove::<(Limit, f32)>(id),
    });
    let hot = held.map(|h| h.0).or_else(|| pointer.filter(|_| response.hovered()).and_then(|p| nearest(p.y, f)).filter(|(_, d)| *d < 7.0).map(|(l, _)| l));
    if hot.is_some() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
    }

    // ---- the scale ----------------------------------------------------------
    let grid = theme::mix(pal.well(), pal.border, 0.75);
    let span = v1 - v0;
    let step = [8, 16, 32, 64, 128].into_iter().find(|&s| span / s as f32 <= 6.0).unwrap_or(256);
    let ticks: Vec<(i32, f32)> = (((v0 / step as f32).ceil() as i32 * step)..=(v1 as i32))
        .step_by(step as usize)
        .map(|e| (e, y_of(e as f32)))
        .filter(|&(_, y)| y > plot.top() + 4.0 && y < plot.bottom() - 4.0)
        .collect();
    for &(_, y) in &ticks {
        painter.hline(plot.x_range(), y, Stroke::new(1.0, grid));
    }

    // ---- the land and the sea ---------------------------------------------
    // How much the brush acts at a height (0 to 1), as the filter has it but
    // over unrounded heights: from the limits' lines, softened over FADE
    // blocks across them when the edges are soft. Without limits, nothing is
    // shown in the accent.
    let half = if f.fade { massif_core::filter::FADE / 2.0 } else { 0.0 };
    let lines = [f.above.map(|a| level(Limit::Above, a)), f.below.map(|b| level(Limit::Below, b))];
    let weight = |e: f32| {
        let inside = |d: f32| if half > 0.0 { (d / (2.0 * half) + 0.5).clamp(0.0, 1.0) } else if d >= 0.0 { 1.0 } else { 0.0 };
        match (lines[0].map(|l| inside(e - l)), lines[1].map(|l| inside(l - e))) {
            (None, None) => 0.0,
            (Some(w), None) | (None, Some(w)) => w,
            (Some(a), Some(b)) if f.beyond => (1.0 - a).max(1.0 - b),
            (Some(a), Some(b)) => a.min(b),
        }
    };
    // The slabs of heights between the points where that bends, with the
    // weight at the bottom and at the top of each (taken just inside it, so
    // that a sharp limit is a step).
    let mut bends: Vec<f32> = lines.iter().flatten().flat_map(|&l| [l - half, l + half]).filter(|e| *e > v0 && *e < v1).chain([v0, v1]).collect();
    bends.sort_by(f32::total_cmp);
    bends.dedup();
    let slabs: Vec<(f32, f32, f32, f32)> = bends
        .windows(2)
        .map(|p| {
            let inner = (p[1] - p[0]) * 1e-3;
            (p[0], p[1], weight(p[0] + inner), weight(p[1] - inner))
        })
        .filter(|s| s.2 > 0.0 || s.3 > 0.0)
        .collect();
    let sea_level = sea as f32 - 0.5;
    let sea_y = y_of(sea_level);
    let rock = theme::mix(pal.well(), pal.text, if pal.dark { 0.17 } else { 0.12 });
    let ridge = theme::mix(pal.well(), pal.text, 0.42);
    let lit = theme::mix(pal.well(), pal.accent, 0.85);
    let sea_fill = theme::mix(pal.well(), water, if pal.dark { 0.32 } else { 0.25 });
    match heights {
        Some(h) => {
            // The cut, a point a column of the picture; where it holds no
            // land, the bottom of the picture, under the sea.
            let n = plot.width().round().max(2.0) as usize;
            let ground: Vec<egui::Pos2> = resample(&h.section, n)
                .into_iter()
                .enumerate()
                .map(|(i, e)| pos2(plot.left() + i as f32 / (n - 1) as f32 * plot.width(), y_of(if e.is_nan() { v0 } else { e.clamp(v0, v1) })))
                .collect();
            let mut mesh = egui::Mesh::default();
            let mut outlines: Vec<(Color32, Vec<egui::Pos2>)> = Vec::new();
            let mut surface: Vec<(f32, f32)> = Vec::new();
            for pair in ground.windows(2) {
                let (a, b) = (pair[0], pair[1]);
                let land = [a, b, pos2(b.x, plot.bottom()), pos2(a.x, plot.bottom())];
                fan(&mut mesh, &land, |_| rock);
                // The land at the heights the brush acts on.
                for &(e0, e1, w0, w1) in &slabs {
                    let piece = clip_between(&land, y_of(e1), y_of(e0));
                    fan(&mut mesh, &piece, |p| theme::mix(rock, lit, w0 + (w1 - w0) * ((e_at(p.y) - e0) / (e1 - e0)).clamp(0.0, 1.0)));
                }
                // The sea over the land under its level.
                if a.y > sea_y || b.y > sea_y {
                    let cross = || a.x + (b.x - a.x) * ((sea_y - a.y) / (b.y - a.y));
                    let (x0, x1) = match (a.y > sea_y, b.y > sea_y) {
                        (true, true) => (a.x, b.x),
                        (true, false) => (a.x, cross()),
                        _ => (cross(), b.x),
                    };
                    let shore = |x: f32| pos2(x, a.y + (b.y - a.y) * ((x - a.x) / (b.x - a.x)));
                    fan(&mut mesh, &[pos2(x0, sea_y), pos2(x1, sea_y), shore(x1), shore(x0)], |_| sea_fill);
                    match surface.last_mut() {
                        Some(run) if (run.1 - x0).abs() < 0.01 => run.1 = x1,
                        _ => surface.push((x0, x1)),
                    }
                }
                // Its outline, in the accent where its surface is at a height
                // the brush acts on.
                let line = theme::mix(ridge, pal.accent, weight(e_at((a.y + b.y) / 2.0)));
                match outlines.last_mut() {
                    Some((c, points)) if *c == line => points.push(b),
                    _ => outlines.push((line, vec![a, b])),
                }
            }
            painter.add(egui::Shape::mesh(mesh));
            for (c, points) in outlines {
                painter.add(egui::Shape::line(points, Stroke::new(1.5, c)));
            }
            for (x0, x1) in surface {
                painter.hline(x0..=x1, sea_y, Stroke::new(1.0, water));
            }
        }
        None => {
            painter.rect_filled(Rect::from_min_max(pos2(plot.left(), sea_y), plot.max), 0, sea_fill);
            painter.hline(plot.x_range(), sea_y, Stroke::new(1.0, water));
            painter.text(plot.center(), egui::Align2::CENTER_CENTER, tr!("Reading the heights of the map…"), egui::FontId::proportional(11.0), pal.weak);
        }
    }

    // ---- the limits ---------------------------------------------------------
    // Their lines across, their heights in pills on the scale, kept apart.
    let tag_h = 16.0;
    let mut tags: Vec<(Limit, f32, f32)> = [(Limit::Below, f.below), (Limit::Above, f.above)].into_iter().filter_map(|(l, v)| v.map(|v| (l, v, line_y(l, v)))).collect();
    for t in &mut tags {
        t.2 = t.2.clamp(rect.top() + tag_h / 2.0, rect.bottom() - tag_h / 2.0);
    }
    if let [upper, lower] = &mut tags[..] {
        let gap = tag_h + 2.0;
        if lower.2 - upper.2 < gap {
            let middle = ((upper.2 + lower.2) / 2.0).clamp(rect.top() + (tag_h + gap) / 2.0, rect.bottom() - (tag_h + gap) / 2.0);
            upper.2 = middle - gap / 2.0;
            lower.2 = middle + gap / 2.0;
        }
    }
    for &(l, v, tag_y) in &tags {
        let y = line_y(l, v);
        let lit = hot == Some(l);
        painter.hline(plot.left()..=plot.right() + 4.0, y, Stroke::new(if lit { 2.0 } else { 1.5 }, pal.accent));
        let galley = painter.layout_no_wrap(limit_text(v as f64), small.clone(), pal.on_accent());
        let tag = Rect::from_min_size(pos2(plot.right() + 4.0, tag_y - tag_h / 2.0), vec2(galley.size().x + 10.0, tag_h));
        if lit {
            painter.rect_filled(tag.expand(2.5), theme::PILL, pal.accent.gamma_multiply(0.25));
        }
        painter.rect_filled(tag, theme::PILL, pal.accent);
        painter.galley(pos2(tag.left() + 5.0, tag.center().y - galley.size().y / 2.0), galley, pal.on_accent());
    }
    // The heights of the scale and the sea's, where no limit is.
    let free = |y: f32, room: f32| tags.iter().all(|t| (t.2 - y).abs() >= room);
    let sea_shown = free(sea_y, 14.0);
    if sea_shown {
        painter.text(pos2(label_x, sea_y), egui::Align2::LEFT_CENTER, &sea_label, small.clone(), theme::legible(water, pal.well(), 4.5));
    }
    for &(e, y) in &ticks {
        if free(y, 13.0) && (!sea_shown || (y - sea_y).abs() >= 13.0) {
            painter.text(pos2(label_x, y), egui::Align2::LEFT_CENTER, e.to_string(), small.clone(), pal.weak);
        }
    }

    // ---- under the pointer --------------------------------------------------
    // Its height across the land, and how much of the map is at or above it.
    if held.is_none()
        && hot.is_none()
        && let Some(p) = response.hover_pos().filter(|p| plot.contains(*p))
    {
        painter.add(egui::Shape::dashed_line(&[pos2(plot.left(), p.y), pos2(plot.right(), p.y)], Stroke::new(1.0, theme::mix(pal.well(), pal.text, 0.4)), 3.0, 3.0));
        let y = e_at(p.y).round() as i32;
        let much = heights.map(|_| tr!(" · {value:.0} % of the map at or above it", value = share_from(y) * 100.0)).unwrap_or_default();
        response.on_hover_text_at_pointer(tr!("Height {y}{much}", y, much));
    }
}

/// A list of terrains, biomes, water or land the filter matches, as chips,
/// with a menu to add more.
/// What a filter's test is on, by name.
pub fn match_name(m: &massif_core::filter::Match, reg: &Registry) -> String {
    use massif_core::filter::{Match, Painted};
    match m.clone() {
        Match::Palette(p) => p.name,
        Match::Terrain(t) => reg.terrain(TerrainId(t)).name.clone(),
        Match::Biome(b) => reg.biome(BiomeId(b)).name.clone(),
        Match::Water => tr!("Water").to_owned(),
        Match::Land => tr!("Dry land").to_owned(),
        Match::Layer(Painted::Cover, n) => reg.cover(n).map_or_else(|| tr!("Removed layer").to_owned(), |c| c.name.clone()),
        Match::Layer(Painted::Objects | Painted::Understory, n) => reg.object_layer(n).map_or_else(|| tr!("Removed layer").to_owned(), |l| l.name.clone()),
        Match::Layer(Painted::Pockets, n) => reg.pocket(n).map_or_else(|| tr!("Removed layer").to_owned(), |p| p.name.clone()),
        Match::Layer(Painted::Annotation, n) => tr!("Annotation: {name}", name = annotation_label(n, &reg.annotations)),
    }
}

/// What the filters' lists share: how their menu is sorted, what was
/// picked lately, what the map holds, the eyedropper.
pub struct FilterList<'a> {
    pub sort: &'a mut crate::tools::FilterSort,
    pub recent: &'a mut Vec<massif_core::filter::Match>,
    pub used: Option<&'a HashSet<massif_core::filter::Match>>,
    pub pick: &'a mut Option<bool>,
    /// Set while a list's menu is open.
    pub open: &'a mut bool,
}

/// One thing a filter can be on, as its menu lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct FilterItem {
    pub what: massif_core::filter::Match,
    pub kind: &'static str,
    pub name: String,
    pub color: [u8; 3],
}

/// Everything a filter can be on in the map's registry: water, dry land,
/// the terrains, biomes and layers (annotations only where the map has
/// some, or `all`).
pub fn filter_items(reg: &Registry, used: Option<&HashSet<massif_core::filter::Match>>) -> Vec<FilterItem> {
    use massif_core::filter::{Match, Painted};
    let mut out = vec![
        FilterItem { what: Match::Water, kind: tr!("Water"), name: tr!("Water").to_owned(), color: [60, 110, 200] },
        FilterItem { what: Match::Land, kind: tr!("Water"), name: tr!("Dry land").to_owned(), color: [150, 130, 90] },
    ];
    for (i, t) in reg.terrains.iter().enumerate() {
        out.push(FilterItem { what: Match::Terrain(i as u16), kind: tr!("Terrain"), name: t.name.clone(), color: t.color });
    }
    for (i, b) in reg.biomes.iter().enumerate().skip(1) {
        out.push(FilterItem { what: Match::Biome(i as u16), kind: tr!("Biome"), name: b.name.clone(), color: b.color });
    }
    for (i, c) in reg.covers.iter().enumerate().filter(|(_, c)| !c.removed) {
        out.push(FilterItem { what: Match::Layer(Painted::Cover, i as u16 + 1), kind: tr!("Cover"), name: c.name.clone(), color: c.color });
    }
    for (i, l) in reg.object_layers.iter().enumerate().filter(|(_, l)| !l.removed) {
        let (p, kind) = if l.understory { (Painted::Understory, tr!("Under the trees")) } else { (Painted::Objects, tr!("Trees")) };
        out.push(FilterItem { what: Match::Layer(p, i as u16 + 1), kind, name: l.name.clone(), color: l.color });
    }
    for (i, p) in reg.pockets.iter().enumerate().filter(|(_, p)| !p.removed) {
        out.push(FilterItem { what: Match::Layer(Painted::Pockets, i as u16 + 1), kind: tr!("Pockets"), name: p.name.clone(), color: p.color });
    }
    // The palettes of the Layers panel: one item for every layer in it,
    // whatever it holds when the brush paints. Those named by a layer only
    // come after the others, as in the panel.
    let mut palettes = reg.palettes.clone();
    let named = reg.covers.iter().filter(|c| !c.removed).map(|c| &c.palette)
        .chain(reg.object_layers.iter().filter(|l| !l.removed).map(|l| &l.palette))
        .chain(reg.pockets.iter().filter(|p| !p.removed).map(|p| &p.palette))
        .chain(reg.annotations.custom.iter().filter(|a| !a.removed).map(|a| &a.palette));
    for name in named {
        if !name.is_empty() && !palettes.contains(name) {
            palettes.push(name.clone());
        }
    }
    for name in &palettes {
        let p = massif_core::filter::PaletteMatch { name: name.clone(), members: massif_core::filter::PaletteMatch::members_in(name, reg) };
        let color = p.members.first().and_then(|&(plane, n)| match plane {
            Painted::Cover => reg.cover(n).map(|c| c.color),
            Painted::Objects | Painted::Understory => reg.object_layer(n).map(|l| l.color),
            Painted::Pockets => reg.pocket(n).map(|p| p.color),
            Painted::Annotation => reg.annotations.color(n),
        });
        out.push(FilterItem { what: Match::Palette(p), kind: tr!("Palette"), name: name.clone(), color: color.unwrap_or([150, 150, 150]) });
    }
    // The annotations' colours the map has: the fifteen presets and its
    // own.
    for n in 1..=massif_core::annotations::MAX {
        let what = Match::Layer(Painted::Annotation, n);
        if used.is_some_and(|u| u.contains(&what))
            && let Some(color) = reg.annotations.color(n)
        {
            out.push(FilterItem { what, kind: tr!("Annotation"), name: annotation_label(n, &reg.annotations), color });
        }
    }
    out
}

/// A row of a filter's menu: a heading, or an item by its index.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FilterRow {
    Heading(&'static str),
    Item(usize),
}

/// The rows of a filter's menu: `items` searched for `query` (in their
/// name or kind, in any language), in the order `sort` asks. Water and
/// dry land, always on a map, count as on it.
pub fn filter_rows(items: &[FilterItem], query: &str, sort: crate::tools::FilterSort, recent: &[massif_core::filter::Match], used: Option<&HashSet<massif_core::filter::Match>>) -> Vec<FilterRow> {
    use crate::tools::FilterSort;
    use massif_core::filter::Match;
    let q = query.trim().to_lowercase();
    let mut found: Vec<usize> = (0..items.len()).filter(|&i| q.is_empty() || items[i].name.to_lowercase().contains(&q) || items[i].kind.to_lowercase().contains(&q) || crate::i18n::tr_name(&items[i].name).to_lowercase().contains(&q)).collect();
    found.sort_by_cached_key(|&i| crate::i18n::tr_name(&items[i].name).to_lowercase());
    let on_map = |m: &Match| match m {
        Match::Water | Match::Land => true,
        // A palette is on the map where one of its layers is.
        Match::Palette(p) => used.is_some_and(|u| p.members.iter().any(|&(plane, n)| u.contains(&Match::Layer(plane, n)))),
        _ => used.is_some_and(|u| u.contains(m)),
    };
    let mut rows = Vec::new();
    match sort {
        FilterSort::Name => rows.extend(found.into_iter().map(FilterRow::Item)),
        FilterSort::Used if used.is_some() => {
            let (here, rest): (Vec<usize>, Vec<usize>) = found.into_iter().partition(|&i| on_map(&items[i].what));
            if !here.is_empty() {
                rows.push(FilterRow::Heading(tr!("On this map")));
                rows.extend(here.into_iter().map(FilterRow::Item));
            }
            if !rest.is_empty() {
                rows.push(FilterRow::Heading(tr!("Not on this map")));
                rows.extend(rest.into_iter().map(FilterRow::Item));
            }
        }
        FilterSort::Used => rows.extend(found.into_iter().map(FilterRow::Item)),
        FilterSort::Recent => {
            let lately: Vec<usize> = recent.iter().filter_map(|m| found.iter().copied().find(|&i| items[i].what == *m)).collect();
            if !lately.is_empty() {
                rows.push(FilterRow::Heading(tr!("Lately")));
                rows.extend(lately.iter().copied().map(FilterRow::Item));
                rows.push(FilterRow::Heading(tr!("All")));
            }
            rows.extend(found.into_iter().filter(|i| !lately.contains(i)).map(FilterRow::Item));
        }
    }
    rows
}

/// A list of what the filter matches — terrains, biomes, layers, water or
/// land — as chips, with a menu to add more (searched, sorted, what the
/// map holds first) and an eyedropper to pick it on the map.
fn match_list(ui: &mut Ui, label: &str, list: &mut Option<Vec<massif_core::filter::Match>>, reg: &Registry, id: &str, lists: &mut FilterList, only: bool) {
    use crate::tools::FilterSort;
    let pal = Palette::of(ui);
    let mut on = list.is_some();
    let hint = if only {
        tr!("Where every kind listed is there at once: a terrain and a layer means that layer on that terrain. Two terrains, two biomes or two layers of one kind: either.")
    } else {
        tr!("Nowhere any of these is.")
    };
    if crate::widgets::checkbox(ui, &mut on, label).on_hover_text(hint).changed() {
        *list = on.then(Vec::new);
    }
    let Some(items) = list else { return };
    ui.horizontal_wrapped(|ui| {
        ui.add_space(20.0);
        let mut remove = None;
        for (i, m) in items.iter().enumerate() {
            // A palette's chip says it is one: every layer in it.
            let text = match m {
                massif_core::filter::Match::Palette(_) => format!("{} {}  {}", theme::glyph(Icon::Layers), match_name(m, reg), theme::glyph(Icon::X)),
                _ => format!("{}  {}", match_name(m, reg), theme::glyph(Icon::X)),
            };
            if ui.add(egui::Button::new(RichText::new(text).size(11.5)).corner_radius(theme::PILL)).on_hover_text(tr!("Remove")).clicked() {
                remove = Some(i);
            }
        }
        if let Some(i) = remove {
            items.remove(i);
        }
        let response = crate::widgets::form_menu_button(ui, theme::with_icon(Icon::Plus, tr!("Add")), |ui| {
            *lists.open = true;
            ui.set_width(250.0);
            let key = egui::Id::unique("filter search").with(id);
            let mut query: String = ui.data(|d| d.get_temp(key)).unwrap_or_default();
            crate::widgets::search(ui, &mut query, tr!("Search terrains, biomes, layers"), 250.0).request_focus();
            ui.data_mut(|d| d.insert_temp(key, query.clone()));
            ui.add_space(4.0);
            let sorts = [FilterSort::Used, FilterSort::Recent, FilterSort::Name];
            let on: Vec<bool> = sorts.iter().map(|s| *s == *lists.sort).collect();
            if let Some(k) = crate::widgets::button_group(ui, &format!("{id} sort"), &[tr!("On the map"), tr!("Recent"), tr!("A–Z")], &on) {
                *lists.sort = sorts[k];
            }
            ui.add_space(4.0);
            let all = filter_items(reg, lists.used);
            let rows = filter_rows(&all, &query, *lists.sort, lists.recent, lists.used);
            if rows.is_empty() {
                ui.label(RichText::new(tr!("Nothing by that name")).color(pal.weak));
            }
            let height = ui.spacing().interact_size.y + ui.spacing().item_spacing.y;
            egui::ScrollArea::vertical().id_salt((id, "filter items")).max_height(300.0).auto_shrink([false, true]).show_rows(ui, height, rows.len(), |ui, range| {
                for row in &rows[range] {
                    match *row {
                        FilterRow::Heading(text) => {
                            ui.add_sized(vec2(ui.available_width(), height - ui.spacing().item_spacing.y), egui::Label::new(RichText::new(text).size(11.0).color(pal.weak)));
                        }
                        FilterRow::Item(i) => {
                            let item = &all[i];
                            let taken = items.contains(&item.what);
                            let clicked = ui
                                .horizontal(|ui| {
                                    crate::inspect::swatch(ui, item.color);
                                    let r = ui.add_enabled(!taken, egui::Button::new(crate::i18n::tr_name(&item.name)).frame(false));
                                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| ui.label(RichText::new(item.kind).size(11.0).color(pal.weak)));
                                    r.clicked()
                                })
                                .inner;
                            if clicked {
                                items.push(item.what.clone());
                                lists.recent.retain(|r| *r != item.what);
                                lists.recent.insert(0, item.what.clone());
                                lists.recent.truncate(24);
                                ui.close();
                            }
                        }
                    }
                }
            });
        });
        let _ = response;
        let picking = *lists.pick == Some(only);
        let eyedropper = ui.add(egui::Button::new(theme::glyph(Icon::Pipette).to_string()).selected(picking)).on_hover_text(tr!("Select on the map: click a spot, then pick what is there"));
        if eyedropper.clicked() {
            *lists.pick = if picking { None } else { Some(only) };
        }
    });
    if items.is_empty() {
        ui.horizontal(|ui| {
            ui.add_space(20.0);
            ui.label(RichText::new(tr!("Add what the brush should act on, or pick it on the map")).size(11.0).color(pal.weak));
        });
    }
}

fn level_label((name, kind): &(String, LevelKind)) -> String {
    format!("{}  {name}", theme::glyph(level_icon(*kind)))
}

pub fn level_icon(kind: LevelKind) -> Icon {
    match kind {
        LevelKind::Ground => Icon::Mountain,
        LevelKind::Solid => Icon::Cuboid,
        LevelKind::Carve => Icon::Pickaxe,
    }
}

// ---------------------------------------------------------------- terrain --

/// Top and side colour of a terrain, from the blocks of its recipe.
pub fn terrain_colors(reg: &Registry, terrain: u16) -> (Color32, Color32) {
    let def = reg.terrain(TerrainId(terrain));
    let block = |i: usize| def.strata.get(i).map(|s| theme::rgb(reg.block(s.blocks[0].0).color));
    let top = block(0).unwrap_or_else(|| theme::rgb(def.color));
    (top, block(1).unwrap_or(top))
}

/// A small isometric block.
pub fn cube_icon(painter: &egui::Painter, rect: Rect, top: Color32, side: Color32) {
    let w = (rect.width() * 0.46).min(rect.height() / 2.1);
    let h = w * 0.5;
    let c = rect.center().x;
    let y0 = rect.center().y - (2.0 * h + w * 1.05) / 2.0;
    let height = w * 1.05;
    let t = pos2(c, y0);
    let r = pos2(c + w, y0 + h);
    let b = pos2(c, y0 + 2.0 * h);
    let l = pos2(c - w, y0 + h);
    let down = vec2(0.0, height);
    let poly = |pts: Vec<egui::Pos2>, color: Color32| {
        painter.add(egui::Shape::convex_polygon(pts, color, Stroke::NONE));
    };
    poly(vec![l, b, b + down, l + down], theme::scale(side, 0.84));
    poly(vec![b, r, r + down, b + down], theme::scale(side, 0.66));
    if side != top {
        // The top block's colour runs a little down the sides (grass, podzol…).
        let band = vec2(0.0, height * 0.22);
        poly(vec![l, b, b + band, l + band], theme::scale(top, 0.8));
        poly(vec![b, r, r + band, b + band], theme::scale(top, 0.62));
    }
    poly(vec![t, r, b, l], top);
    let edge = Stroke::new(0.6, Color32::from_black_alpha(70));
    painter.add(egui::Shape::closed_line(vec![t, r, r + down, b + down, l + down, l], edge));
}

/// The icon of a terrain: its main block with the game's own textures when
/// they are loaded, a drawn cube otherwise.
pub fn terrain_icon(ui: &mut Ui, rect: Rect, reg: &Registry, terrain: u16, blocks: &mut BlockLibrary) {
    let ctx = ui.ctx().clone();
    if let Some(cat) = blocks.catalogue.clone()
        && let Some(block) = massif_assets::terrain_block(reg, &cat, TerrainId(terrain))
        && let Some(texture) = blocks.icon(&ctx, block)
    {
        ui.painter().image(texture, rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        return;
    }
    let (top, side) = terrain_colors(reg, terrain);
    cube_icon(ui.painter(), rect, top, side);
}

/// The instances installed here with mods with blocks, in a well: a row
/// each (its name, loader, version of the game and number of mods with
/// blocks, and Use), its mods folded under it, one a line, by name; a
/// search over instances and mods once there are many. The instance whose
/// Use was clicked.
fn instance_list(ui: &mut Ui, blocks: &mut BlockLibrary) -> Option<massif_assets::instance::Instance> {
    const HEAD_H: f32 = 40.0;
    const MOD_H: f32 = 22.0;
    const MODS_SHOWN: usize = 12;
    let pal = Palette::of(ui);
    let mut chosen = None;
    let total: usize = blocks.instances.iter().map(|i| i.mod_list.len()).sum();
    let searchable = blocks.instances.len() > 3 || total > MODS_SHOWN;
    if !searchable {
        blocks.instance_search.clear();
    }
    let query = blocks.instance_search.trim().to_lowercase();
    crate::widgets::well(ui, |ui| {
        ui.add_space(8.0);
        ui.add(egui::Label::new(RichText::new(tr!("Mods with blocks in your Minecraft instances")).medium().size(12.5)).wrap());
        if searchable {
            ui.add_space(6.0);
            crate::widgets::search(ui, &mut blocks.instance_search, tr!("Search instances and mods"), f32::INFINITY);
        }
        ui.add_space(6.0);
        let mut shown_any = false;
        for found in &blocks.instances {
            let name_hit = query.is_empty() || found.name.to_lowercase().contains(&query);
            let hits: Vec<usize> = if query.is_empty() { Vec::new() } else { (0..found.mod_list.len()).filter(|&i| found.mod_list[i].matches(&query)).collect() };
            if !name_hit && hits.is_empty() {
                continue;
            }
            shown_any = true;
            let id = ui.make_persistent_id(("instance mods open", &found.dir));
            let mut open = ui.data_mut(|d| d.get_persisted::<bool>(id)).unwrap_or(false);
            // A search finding its mods shows them, those only.
            let searched = !hits.is_empty();
            let showing_open = open || searched;
            // Its row: chevron, name and what it plays, then Use.
            let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), HEAD_H), Sense::click());
            ui.painter().hline(rect.x_range().expand(12.0), rect.top(), Stroke::new(1.0, pal.border));
            let mut control = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::right_to_left(Align::Center)));
            if control
                .add(theme::primary_button(&control, tr!("Use")))
                .on_hover_text(tr!("Read its mods, lists of blocks and resource packs from this instance, over the version of the game it plays"))
                .clicked()
            {
                chosen = Some(found.clone());
            }
            let right = control.min_rect().left() - 8.0;
            let text_rect = Rect::from_min_max(rect.left_top(), pos2(right.max(rect.left() + 20.0), rect.bottom()));
            let chevron = theme::glyph(if showing_open { Icon::ChevronDown } else { Icon::ChevronRight });
            ui.painter().text(pos2(text_rect.left() + 6.0, rect.center().y), egui::Align2::CENTER_CENTER, chevron, egui::FontId::proportional(12.0), pal.weak);
            let mut text = ui.new_child(egui::UiBuilder::new().max_rect(text_rect.with_min_x(text_rect.left() + 18.0)).layout(egui::Layout::top_down(Align::Min)));
            text.add_space((HEAD_H - 33.0) * 0.5);
            text.spacing_mut().item_spacing.y = 1.0;
            text.add(egui::Label::new(RichText::new(&found.name).medium().size(12.5)).truncate().selectable(false));
            let mut detail: Vec<String> = Vec::new();
            if let Some(loader) = &found.loader {
                detail.push(loader.clone());
            }
            if let Some(v) = &found.minecraft {
                detail.push(v.clone());
            }
            detail.push(if searched { tr!("{n} of {total} mods", n = hits.len(), total = found.mod_list.len()).to_owned() } else { trn!("{n} mod", "{n} mods", n = found.mod_list.len()) });
            text.add(egui::Label::new(RichText::new(detail.join(" · ")).size(11.0).color(pal.weak)).truncate().selectable(false));
            let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
            response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, showing_open, &found.name));
            if response.clicked() && !searched {
                open = !open;
                ui.data_mut(|d| d.insert_persisted(id, open));
            }
            if !showing_open {
                continue;
            }
            // Its mods, one a line, by name: a scrolled list of rows drawn
            // only where seen, for modpacks of hundreds.
            let rows: Vec<usize> = if searched { hits } else { (0..found.mod_list.len()).collect() };
            let mod_row = |ui: &mut Ui, m: &massif_assets::instance::InstanceMod| {
                let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), MOD_H), Sense::hover());
                let count = trn!("{n} block", "{n} blocks", n = m.blocks);
                let galley = ui.painter().layout_no_wrap(count, egui::FontId::proportional(11.0), pal.weak);
                let count_x = rect.right() - galley.size().x;
                ui.painter().galley(pos2(count_x, rect.center().y - galley.size().y * 0.5), galley, pal.weak);
                let room = Rect::from_min_max(pos2(rect.left() + 18.0, rect.top()), pos2(count_x - 8.0, rect.bottom()));
                let mut line = ui.new_child(egui::UiBuilder::new().max_rect(room).layout(egui::Layout::left_to_right(Align::Center)));
                line.spacing_mut().item_spacing.x = 6.0;
                let mut job = egui::text::LayoutJob::default();
                job.append(&m.name, 0.0, egui::TextFormat::simple(egui::FontId::proportional(12.0), pal.text));
                let id = m.id.clone().or_else(|| m.namespaces.first().cloned()).filter(|i| !i.eq_ignore_ascii_case(&m.name));
                if let Some(id) = &id {
                    job.append(id, 6.0, egui::TextFormat::simple(egui::FontId::monospace(10.5), pal.weak));
                }
                line.add(egui::Label::new(job).truncate().selectable(false));
                let mut tip = m.file_name();
                if let Some(id) = &m.id {
                    tip.push_str(&format!("\n{}", tr!("Mod id: {id}", id)));
                }
                tip.push_str(&format!("\n{}", tr!("Blocks: {namespaces}", namespaces = m.namespaces.join(", "))));
                response.on_hover_text(tip);
            };
            ui.spacing_mut().item_spacing.y = 0.0;
            if rows.len() > MODS_SHOWN {
                egui::ScrollArea::vertical().id_salt(("instance mods", &found.dir)).max_height(MOD_H * MODS_SHOWN as f32).auto_shrink([false, true]).show_rows(ui, MOD_H, rows.len(), |ui, range| {
                    for &i in &rows[range] {
                        mod_row(ui, &found.mod_list[i]);
                    }
                });
            } else {
                for &i in &rows {
                    mod_row(ui, &found.mod_list[i]);
                }
            }
            ui.add_space(6.0);
        }
        if !shown_any {
            ui.add_space(4.0);
            ui.label(RichText::new(tr!("No instance or mod has that name.")).size(11.5).color(pal.weak));
        }
        ui.add_space(6.0);
    });
    chosen
}


/// Every block of the game, with its real textures: click one to paint it.
/// A block id typed by hand, for a block nothing in the panel finds (any
/// mod's, with its properties): painted as a terrain or grown as a cover.
/// A block the catalogue has keeps its textures and colour; another is
/// written as typed, in grey on the map. Returns what to say.
fn typed_block(ui: &mut Ui, tools: &mut ToolState, doc: &mut Document, blocks: &mut BlockLibrary, cat: &massif_assets::Catalogue) -> Option<String> {
    let pal = Palette::of(ui);
    let parsed = massif_assets::parse_state(&blocks.typed);
    let mut pick: Option<bool> = None;
    // The id over the whole width, its two buttons after it or under it.
    ui.add(egui::TextEdit::singleline(&mut blocks.typed).hint_text(tr!("Block id: mod:block[property=value]")).desired_width(ui.available_width()))
        .on_hover_text(tr!("Any block of the game or of a mod by its id, with its properties if it has any: for a block the list does not show"));
    ui.horizontal_wrapped(|ui| {
        let ok = parsed.is_ok();
        if ui.add_enabled(ok, egui::Button::new(tr!("As terrain")).small()).on_hover_text(tr!("Paint it as the ground")).clicked() {
            pick = Some(true);
        }
        if ui.add_enabled(ok, egui::Button::new(tr!("As cover")).small()).on_hover_text(tr!("Grow it over the ground")).clicked() {
            pick = Some(false);
        }
    });
    let state = match parsed {
        Ok(state) => state,
        Err(massif_assets::StateSyntax::Empty) => return None,
        Err(e) => {
            let text = match e {
                massif_assets::StateSyntax::BadId(id) => tr!("{id} is not a block id: letters, digits and _ - . / only, the mod's name before a colon.", id),
                massif_assets::StateSyntax::BadProperty(p) => tr!("{p} is not a property: write [name=value,name=value].", p),
                massif_assets::StateSyntax::Empty => String::new(),
            };
            ui.label(RichText::new(text).size(11.5).color(pal.danger));
            return None;
        }
    };
    let id = state.split('[').next().unwrap_or(&state).to_owned();
    let known = cat.block(&id);
    let problem = cat.check_state(&state).err();
    let note = match (&problem, known) {
        (Some(massif_assets::materials::StateProblem::UnknownBlock(b)), _) => (tr!("{b} is not a block of the game, by its mod's list.", b), pal.danger),
        (Some(massif_assets::materials::StateProblem::UnknownProperty { block, property }), _) => (tr!("{block} has no property {property}.", block, property), pal.danger),
        (Some(massif_assets::materials::StateProblem::BadValue { block, property, value }), _) => (tr!("{block}: {property} cannot be {value}.", block, property, value), pal.danger),
        (None, Some(b)) => (tr!("{name}, of the blocks read.", name = b.name), pal.weak),
        (None, None) => (tr!("Not among the blocks read: written as typed, in grey on the map. The game needs its mod to have it.").to_owned(), pal.weak),
    };
    ui.label(RichText::new(note.0).size(11.5).color(note.1));
    let terrain = pick?;
    doc.mark_changed();
    let reg = &mut doc.world.registry;
    let plain = !state.contains('[');
    let name = known.map_or_else(|| state.clone(), |b| b.name.clone());
    let color = known.map_or([128, 128, 128], |b| if terrain || b.full_cube { b.color } else { b.side_color });
    if terrain {
        let t = match known.filter(|b| plain && b.full_cube) {
            Some(b) => massif_assets::block_terrain(reg, b),
            None => massif_assets::state_terrain(reg, &state, &name, color),
        };
        tools.terrain = t.0;
        if tools.tool != Tool::PaintTerrain {
            tools.select(Tool::PaintTerrain);
        }
        Some(tr!("Painting {name}", name))
    } else {
        tools.cover = match known.filter(|_| plain) {
            Some(b) => block_cover(reg, b),
            None => {
                let existing = reg.covers.iter().position(|c| !c.removed && c.plants.len() == 1 && c.plants[0].0 == state);
                match existing {
                    Some(k) => k as u16 + 1,
                    None => reg.add_cover(massif_core::registry::CoverDef::new(&name, color, &[(&state, 1)], 0.5)),
                }
            }
        };
        if tools.tool != Tool::Cover {
            tools.select(Tool::Cover);
        }
        Some(tr!("Painting {name} as a ground cover", name))
    }
}

/// File ▸ Game & mods…: where the Blocks panel's blocks come from — the
/// version of the game installed here, the mods with blocks, the resource
/// packs and lists of blocks read with them, and the modpack instances
/// found here to read at once.
pub fn game_and_mods(ui: &mut Ui, blocks: &mut BlockLibrary, jar: &mut Option<std::path::PathBuf>, mods: &mut Vec<std::path::PathBuf>) {
    let pal = Palette::of(ui);
    let ctx = ui.ctx().clone();
    // Where the blocks come from: a version of the game installed here.
    ui.horizontal_wrapped(|ui| {
        let current = blocks.catalogue.as_ref().map(|c| (c.version.clone(), c.source.clone()));
        let label = match &current {
            Some((v, _)) => tr!("Minecraft {v}", v),
            None if blocks.is_loading() => tr!("Reading the game…").to_owned(),
            None => tr!("No game found").to_owned(),
        };
        crate::widgets::combo("minecraft version")
            .selected_text(label)
            .width((ui.available_width() - 8.0).clamp(60.0, 160.0))
            .truncate()
            .show_ui(ui, |ui| {
                for j in blocks.jars.clone() {
                    let selected = current.as_ref().is_some_and(|(_, p)| *p == j.path);
                    if ui.selectable_label(selected, tr!("Minecraft {version}", version = j.version)).on_hover_text(j.path.display().to_string()).clicked() {
                        *jar = Some(j.path.clone());
                        blocks.load(&ctx, jar.clone(), mods.clone());
                    }
                }
                if blocks.jars.is_empty() {
                    ui.label(RichText::new(tr!("No version found in the usual places")).color(pal.weak));
                }
            });
        if ui
            .button(theme::with_icon(Icon::FolderOpen, tr!("Choose…")))
            .on_hover_text(tr!("Another version's client jar"))
            .clicked()
            && let Some(path) = rfd::FileDialog::new().set_title(tr!("Choose the Minecraft jar")).add_filter(tr!("Minecraft"), &["jar"]).pick_file()
        {
            *jar = Some(path);
            blocks.load(&ctx, jar.clone(), mods.clone());
        }
        if blocks.is_loading() {
            crate::loader::loader(ui, 16.0);
        }
    });
    // The mods whose blocks are painted with too, each a chip that takes it
    // out: their jars, the resource packs and the lists of blocks read with
    // them, chosen one by one or as a modpack's instance.
    let mut reload = false;
    let mut instance: Option<massif_assets::instance::Instance> = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        ui.label(RichText::new(tr!("Mods")).color(pal.weak));
        let read = blocks.catalogue.as_ref().map(|c| c.mods.clone()).unwrap_or_default();
        for path in mods.clone() {
            let info = read.iter().find(|m| m.path == path);
            let name = info.map_or_else(|| path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(), |m| m.name.clone());
            let tip = match info {
                Some(m) if m.kind == massif_assets::SourceKind::List => trn!("A list of blocks made for WorldPainter: the states of {n} block · {path}", "A list of blocks made for WorldPainter: the states of {n} blocks · {path}", n = m.blocks, path = path.display()),
                Some(m) if m.kind == massif_assets::SourceKind::Pack => tr!("A resource pack: its textures over the mods' · {path}", path = path.display()),
                Some(m) => match &m.minecraft {
                    Some(v) => trn!("{n} block · made for Minecraft {v} · {path}", "{n} blocks · made for Minecraft {v} · {path}", n = m.blocks, v, path = path.display()),
                    None => trn!("{n} block · {path}", "{n} blocks · {path}", n = m.blocks, path = path.display()),
                },
                None => path.display().to_string(),
            };
            let chip = egui::Button::new(RichText::new(format!("{name}  {}", theme::glyph(Icon::X))).size(11.5)).corner_radius(theme::PILL);
            let response = ui.add(chip).on_hover_text(tip);
            if response.clicked() {
                mods.retain(|p| *p != path);
                reload = true;
            }
            // Their order is the game's: what is read later wins, as a
            // resource pack higher in the game's list does.
            let at = mods.iter().position(|p| *p == path);
            response.context_menu(|ui| {
                if let Some(i) = at {
                    if ui.add_enabled(i > 0, egui::Button::new(tr!("Read earlier"))).clicked() {
                        mods.swap(i, i - 1);
                        reload = true;
                        ui.close();
                    }
                    if ui.add_enabled(i + 1 < mods.len(), egui::Button::new(tr!("Read later (wins)"))).clicked() {
                        mods.swap(i, i + 1);
                        reload = true;
                        ui.close();
                    }
                }
            });
        }
        if ui
            .add(egui::Button::new(theme::with_icon(Icon::Plus, tr!("Add mods…"))).truncate())
            .on_hover_text(tr!("The jars of mods with blocks, from the mods folder of your instance, the resource packs (.zip) that give them their textures, and the lists of blocks made for WorldPainter (.csv) that give their states: their blocks are painted and exported like the game's"))
            .clicked()
            && let Some(files) = rfd::FileDialog::new().set_title(tr!("Choose mods and resource packs")).add_filter(tr!("Mods, resource packs and block lists"), &["jar", "zip", "csv"]).pick_files()
        {
            for f in files {
                if !mods.contains(&f) {
                    mods.push(f);
                    reload = true;
                }
            }
        }
        if ui
            .add(egui::Button::new(theme::with_icon(Icon::FolderOpen, tr!("Instance…"))).truncate())
            .on_hover_text(tr!("A modpack's instance (CurseForge, Prism, Modrinth…): its mods with blocks, its resource packs and its lists of blocks at once, over the version of the game it plays"))
            .clicked()
            && let Some(dir) = rfd::FileDialog::new().set_title(tr!("Choose a modpack's instance")).pick_folder()
        {
            match massif_assets::instance::Instance::read(&dir) {
                Some(found) => instance = Some(found),
                None => blocks.notice = Some(tr!("{folder} is not an instance: it has no mods folder.", folder = dir.display()).to_owned()),
            }
        }
    });
    // The instances installed here with mods with blocks not read yet,
    // whatever the mods: each one's blocks in one click.
    if !blocks.instances.is_empty() {
        ui.add_space(4.0);
        if let Some(found) = instance_list(ui, blocks) {
            instance = Some(found);
        }
    }
    if let Some(found) = instance {
        blocks.use_instance(&ctx, &found, jar, mods);
    } else if reload {
        blocks.notice = None;
        blocks.load(&ctx, jar.clone(), mods.clone());
    }
    if let Some(notice) = &blocks.notice {
        ui.label(RichText::new(notice).color(pal.weak).size(11.5));
    }
    if let Some(e) = &blocks.error {
        ui.label(RichText::new(e).color(pal.danger).size(11.5));
    }
    if let Some(cat) = blocks.catalogue.clone() {
        for (path, why) in &cat.skipped {
            let file = path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            ui.label(RichText::new(tr!("{file} could not be read: {why}", file, why)).color(pal.danger).size(11.5));
        }
    }
}

pub fn blocks_panel(ui: &mut Ui, tools: &mut ToolState, doc: &mut Document, blocks: &mut BlockLibrary) -> Option<String> {
    let pal = Palette::of(ui);
    let ctx = ui.ctx().clone();
    let mut feedback = None;

    hint(ui, tr!("Every block of your game and its mods: click one to paint with it, as a terrain (a whole block) or a ground cover (a plant)."));
    // Which game and mods: set up in File ▸ Game & mods….
    ui.horizontal_wrapped(|ui| {
        let read = blocks.catalogue.as_ref().map(|c| (c.version.clone(), c.mods.iter().filter(|m| m.kind == massif_assets::SourceKind::Mod).count()));
        let found = read.is_some();
        let text = match read {
            Some((v, 0)) => tr!("Minecraft {v}", v),
            Some((v, n)) => trn!("Minecraft {v} · {n} mod", "Minecraft {v} · {n} mods", n = n, v),
            None if blocks.is_loading() => tr!("Reading the game…").to_owned(),
            None => tr!("No game found").to_owned(),
        };
        ui.label(RichText::new(text).color(if !found && !blocks.is_loading() { pal.danger } else { pal.text }));
        if blocks.is_loading() {
            crate::loader::loader(ui, 16.0);
        }
        if ui.add(egui::Button::new(theme::with_icon(Icon::Puzzle, tr!("Game & mods…"))).small().truncate()).on_hover_text(tr!("The version of the game, the mods, the modpack instances and the resource packs whose blocks are read (also File ▸ Game & mods…)")).clicked() {
            blocks.open_setup = true;
        }
    });
    if blocks.catalogue.is_none() && !blocks.is_loading() {
        if let Some(e) = &blocks.error {
            ui.label(RichText::new(e).color(pal.danger).size(11.5));
        }
        if !blocks.instances.is_empty() {
            ui.label(RichText::new(trn!("{n} modpack instance found here: Game & mods… reads it.", "{n} modpack instances found here: Game & mods… reads one.", n = blocks.instances.len())).color(pal.weak).size(11.5));
        }
    }
    let Some(cat) = blocks.catalogue.clone() else { return feedback };

    ui.add_space(4.0);
    crate::widgets::search(ui, &mut blocks.search, &tr!("Search {n} blocks", n = cat.blocks.len()), f32::INFINITY);
    crate::widgets::checkbox(ui, &mut blocks.all, tr!("All shapes")).on_hover_text(tr!("Also non-cube blocks, and every shape of a mod's blocks (slabs, stairs, arches…)"));
    if let Some(said) = typed_block(ui, tools, doc, blocks, &cat) {
        feedback = Some(said);
    }
    let needle = blocks.search.to_lowercase();
    let reg = &doc.world.registry;
    let current = massif_assets::terrain_block(reg, &cat, TerrainId(tools.terrain)).map(|b| b.id.clone());
    let mut picked: Option<&massif_assets::Block> = None;
    let sections = blocks.sections(&needle);
    // A grid per section, only its cells in view drawn: a mod's tabs hold
    // thousands of blocks.
    const CELL: f32 = 36.0;
    const GAP: f32 = 4.0;
    let clip = ui.clip_rect();
    for (k, section) in sections.iter().enumerate() {
        ui.add_space(6.0);
        ui.label(RichText::new(&section.title).size(10.5).bold().color(pal.weak));
        let width = ui.available_width();
        let cols = (((width + GAP) / (CELL + GAP)).floor() as usize).max(1);
        let rows = section.blocks.len().div_ceil(cols);
        let (grid, _) = ui.allocate_exact_size(vec2(width, rows as f32 * (CELL + GAP) - GAP), Sense::hover());
        if !grid.intersects(clip) {
            continue;
        }
        let first_row = (((clip.top() - grid.top()) / (CELL + GAP)).floor().max(0.0)) as usize;
        let last_row = ((((clip.bottom() - grid.top()) / (CELL + GAP)).ceil()) as usize).min(rows);
        for row in first_row..last_row {
            for col in 0..cols {
                let Some(&i) = section.blocks.get(row * cols + col) else { break };
                let block = &cat.blocks[i as usize];
                let rect = Rect::from_min_size(grid.min + vec2(col as f32 * (CELL + GAP), row as f32 * (CELL + GAP)), vec2(CELL, CELL));
                let response = ui.interact(rect, ui.scope_id().with(("block", k, i)), Sense::click());
                let selected = current.as_deref() == Some(block.id.as_str());
                let fill = if selected {
                    pal.accent_soft
                } else if response.hovered() {
                    pal.header
                } else {
                    Color32::TRANSPARENT
                };
                let stroke = if selected { Stroke::new(1.5, pal.accent) } else { Stroke::NONE };
                ui.painter().rect(rect, theme::TILE_RADIUS, fill, stroke, StrokeKind::Inside);
                if let Some(texture) = blocks.icon(&ctx, block) {
                    let tint = if block.full_cube { Color32::WHITE } else { Color32::from_white_alpha(150) };
                    ui.painter()
                        .image(texture, rect.shrink(4.0), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), tint);
                }
                let tip = format!("{}\n{}{}", block.name, block.id, if block.full_cube { "" } else { tr!("\nNot a whole block: it grows over the ground, as a cover") });
                if response.on_hover_text(tip).clicked() {
                    picked = Some(block);
                }
            }
        }
    }
    if let Some(block) = picked {
        if block.full_cube {
            let terrain = massif_assets::block_terrain(&mut doc.world.registry, block);
            doc.mark_changed();
            tools.terrain = terrain.0;
            if tools.tool != Tool::PaintTerrain {
                tools.select(Tool::PaintTerrain);
            }
            feedback = Some(tr!("Painting {name}", name = block.name));
        } else {
            // Plants and the like grow over the ground: a cover of them.
            tools.cover = block_cover(&mut doc.world.registry, block);
            doc.mark_changed();
            if tools.tool != Tool::Cover {
                tools.select(Tool::Cover);
            }
            feedback = Some(tr!("Painting {name} as a ground cover", name = block.name));
        }
    }
    feedback
}

/// What the colours of Auto biome's preview stand for: each biome the
/// rules give, in its colour, with the kinds of land that get it; the
/// hatching; and the biomes a column keeps.
fn auto_biome_legend(ui: &mut Ui, rules: &massif_core::auto::AutoRules, reg: &Registry) {
    use massif_core::auto::Land;
    let pal = Palette::of(ui);
    // The biomes in the order of their first kind of land, each once.
    let mut given: Vec<(BiomeId, Vec<Land>)> = Vec::new();
    for land in Land::ALL {
        let Some(b) = reg.biome_by_id(rules.land.biome_of(land)) else { continue };
        match given.iter_mut().find(|(id, _)| *id == b) {
            Some((_, lands)) => lands.push(land),
            None => given.push((b, vec![land])),
        }
    }
    egui::CollapsingHeader::new(RichText::new(tr!("Colours")).strong()).id_salt("auto biome legend").default_open(true).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 3.0;
        for (b, lands) in &given {
            let def = reg.biome(*b);
            ui.horizontal(|ui| {
                swatch(ui, theme::rgb(def.color));
                ui.add(egui::Label::new(RichText::new(&def.name).size(12.0)).truncate());
            });
            // The kinds of land that get it, under its name, wrapped.
            let of: Vec<&str> = lands.iter().map(|l| massif_core_name(l.label())).collect();
            ui.horizontal(|ui| {
                ui.add_space(20.0);
                ui.add(egui::Label::new(RichText::new(of.join(", ")).size(11.5).color(pal.weak)).wrap());
            });
        }
        ui.horizontal(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
            ui.painter().rect_filled(r, 3, pal.weak.gamma_multiply(0.25));
            for k in 0..4 {
                let x = r.left() + 2.0 + k as f32 * 3.5;
                ui.painter().line_segment([pos2(x, r.bottom()), pos2(x + 3.0, r.top())], Stroke::new(1.0, pal.weak));
            }
            ui.add(egui::Label::new(RichText::new(tr!("Hatched: already as the land calls for")).size(12.0)).wrap());
        });
        hint(ui, tr!("A column keeps a biome its ground agrees with: a desert on sand, a savanna or a jungle on grass, snowy biomes on snow."));
    });
}

/// A name massif-core gives, in the language of the interface.
fn massif_core_name(name: &str) -> &str {
    crate::i18n::tr_name(name)
}

/// The width of `n` squares of [`crate::widgets::swatch_row`].
fn swatches_width(n: usize) -> f32 {
    n as f32 * 11.0 - 2.0
}

/// The map colours of the terrains Auto paint's style `key` lays (as
/// [`massif_core::auto::AutoRules::style`]), each once, in the order of its
/// parts; none for Follow biome, which paints as each biome asks.
pub(crate) fn auto_style_colours(rules: &massif_core::auto::AutoRules, reg: &Registry, key: &str) -> Vec<egui::Color32> {
    use massif_core::auto::{PaintStyle, Preset};
    let st = match key {
        "" => None,
        PaintStyle::CUSTOM => Some(rules.custom.clone()),
        s => rules.styles.iter().find(|st| st.name == s).cloned().or_else(|| Preset::by_name(s).map(|p| p.style())),
    };
    let Some(st) = &st else { return Vec::new() };
    let mut seen: Vec<&str> = Vec::new();
    for z in st.zones() {
        if !z.is_empty() && !seen.contains(&z) {
            seen.push(z);
        }
    }
    seen.iter().filter_map(|z| reg.terrain_by_name(z)).map(|t| theme::rgb(reg.terrain(t).color)).collect()
}

/// A menu row of an Auto paint style, the colours of its terrains at its
/// right.
pub(crate) fn auto_style_item(ui: &mut Ui, chosen: bool, label: impl Into<egui::WidgetText>, colours: &[egui::Color32]) -> egui::Response {
    let r = ui.selectable_label(chosen, label);
    if !colours.is_empty() {
        let at = egui::pos2(r.rect.right() - 8.0 - swatches_width(colours.len()), r.rect.center().y);
        crate::widgets::swatch_row(ui.painter(), &Palette::of(ui), colours, at);
    }
    r
}

/// Auto paint's style: following each column's biome, or one of Massif's
/// styles, the user's own or one made by hand, which paint the land by its
/// shape whatever the biomes.
fn auto_paint_style(ui: &mut Ui, tools: &mut ToolState, doc: &Document) {
    use massif_core::auto::{PaintStyle, Preset};
    let reg = &doc.world.registry;
    let rules = &mut tools.auto;
    let chosen_colours = auto_style_colours(rules, reg, &rules.style.clone());
    let shown = match rules.style.as_str() {
        "" => tr!("Follow biome").to_owned(),
        PaintStyle::CUSTOM => tr!("Custom").to_owned(),
        name => massif_core_name(name).to_owned(),
    };
    ui.horizontal(|ui| {
        side_label(ui, tr!("Style"));
        let width = (ui.available_width() - ui.spacing().item_spacing.x).clamp(80.0, 180.0);
        let width = (width - if chosen_colours.is_empty() { 0.0 } else { swatches_width(chosen_colours.len()) + 8.0 }).max(80.0);
        crate::widgets::combo("auto paint style").selected_text(shown).width(width).height(360.0).truncate().show_ui(ui, |ui| {
            // Each style with the terrains it lays, in their map colours.
            ui.set_min_width(width + 90.0);
            if ui.selectable_label(rules.style.is_empty(), tr!("Follow biome")).clicked() {
                rules.style.clear();
            }
            ui.separator();
            for p in Preset::ALL {
                let colours = auto_style_colours(rules, reg, p.name());
                if auto_style_item(ui, rules.style == p.name(), massif_core_name(p.name()), &colours).on_hover_text(massif_core_name(p.describe())).clicked() {
                    rules.style = p.name().to_owned();
                }
            }
            if !rules.styles.is_empty() {
                ui.separator();
                for name in rules.styles.iter().map(|s| s.name.clone()).collect::<Vec<_>>() {
                    let colours = auto_style_colours(rules, reg, &name);
                    if auto_style_item(ui, rules.style == name, &name, &colours).clicked() {
                        rules.style = name;
                    }
                }
            }
            ui.separator();
            let colours = auto_style_colours(rules, reg, PaintStyle::CUSTOM);
            if auto_style_item(ui, rules.style == PaintStyle::CUSTOM, tr!("Custom"), &colours).clicked() && rules.style != PaintStyle::CUSTOM {
                // Made from the style shown, to change.
                rules.custom = rules.style().unwrap_or_else(|| Preset::Temperate.style());
                rules.custom.name = PaintStyle::CUSTOM.to_owned();
                rules.style = PaintStyle::CUSTOM.to_owned();
            }
        });
        // The style chosen's terrains, beside it.
        if !chosen_colours.is_empty() {
            let (rect, _) = ui.allocate_exact_size(vec2(swatches_width(chosen_colours.len()), 12.0), egui::Sense::hover());
            crate::widgets::swatch_row(ui.painter(), &Palette::of(ui), &chosen_colours, egui::pos2(rect.left(), rect.center().y));
        }
    });
    let own = rules.styles.iter().position(|s| s.name == rules.style);
    match rules.style.as_str() {
        "" => hint(ui, tr!("Each column painted as its biome asks (Rules…), its biome read from the land where it has none.")),
        PaintStyle::CUSTOM => {
            hint(ui, tr!("Painted by the shape of the land, whatever the biomes. A part left on Below takes the terrain of the part below it."));
            crate::widgets::well(ui, |ui| {
                for (k, zone) in rules.custom.zones_mut().into_iter().enumerate() {
                    crate::widgets::row(ui, massif_core_name(PaintStyle::label(k)), |ui| {
                        let below = if k == 1 { tr!("As it is") } else { tr!("Below") };
                        let shown = if zone.is_empty() { below.to_owned() } else { zone.clone() };
                        crate::widgets::combo(("auto style zone", k)).selected_text(shown).width(130.0).height(320.0).truncate().show_ui(ui, |ui| {
                            if ui.selectable_label(zone.is_empty(), below).clicked() {
                                zone.clear();
                            }
                            for t in &doc.world.registry.terrains {
                                if ui.selectable_label(*zone == t.name, &t.name).clicked() {
                                    *zone = t.name.clone();
                                }
                            }
                        });
                    });
                }
            });
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                let name = tools.style_name.trim().to_owned();
                let taken = name.is_empty() || name == PaintStyle::CUSTOM || Preset::by_name(&name).is_some();
                ui.add(egui::TextEdit::singleline(&mut tools.style_name).hint_text(tr!("Name")).desired_width(110.0));
                if ui.add_enabled(!taken, egui::Button::new(tr!("Save as preset"))).clicked() {
                    let mut style = rules.custom.clone();
                    style.name = name.clone();
                    match rules.styles.iter_mut().find(|s| s.name == name) {
                        Some(s) => *s = style,
                        None => rules.styles.push(style),
                    }
                    rules.style = name;
                    tools.style_name.clear();
                }
            });
        }
        name => {
            if let Some(p) = Preset::by_name(name) {
                hint(ui, massif_core_name(p.describe()));
            }
            ui.horizontal_wrapped(|ui| {
                if ui.button(tr!("Change…")).on_hover_text(tr!("Make a custom style of it, to change")).clicked() {
                    rules.custom = rules.style().unwrap_or_default();
                    rules.custom.name = PaintStyle::CUSTOM.to_owned();
                    rules.style = PaintStyle::CUSTOM.to_owned();
                }
                if let Some(k) = own
                    && ui.button(theme::with_icon(Icon::Trash2, tr!("Delete"))).clicked()
                {
                    rules.styles.remove(k);
                    rules.style.clear();
                }
            });
        }
    }
}

pub(crate) fn swatch(ui: &mut Ui, color: Color32) {
    let (r, _) = ui.allocate_exact_size(vec2(14.0, 14.0), Sense::hover());
    ui.painter().rect(r, 3, color, Stroke::new(1.0, Color32::from_black_alpha(60)), StrokeKind::Inside);
}

/// A terrain being dragged in the Terrain panel: onto another terrain to
/// sort it there, or onto another category.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct TerrainDrag(u16);

/// The name of the Terrain panel's solo (see [`Registry::solo`]): the
/// ground alone.
pub const TERRAIN_SOLO: &str = tn!("Terrain only");

/// What the Terrain panel's categories were asked to do.
enum GroupAction {
    Move(u16, String),
    NewGroup(Option<u16>),
    Hide(u16, bool),
    Rename(String, String),
    Up(String, bool),
    HideGroup(String),
    Delete(String),
    /// Replace terrain… with this terrain to replace.
    Replace(u16),
    /// A terrain dropped on another: before it, or after (`true`).
    Place(u16, u16, bool),
    /// A terrain's map colour, or its own again (`None`).
    Colour(u16, Option<[u8; 3]>),
    /// Its settings to open.
    Edit(u16),
}

/// The Terrain panel: the map's terrains in categories the user orders,
/// renames, folds, creates and deletes; a terrain moves to another by
/// dragging it there or by its menu, and leaves the lists by Hide (listed
/// under Hidden, at the end). Returns whether the solo setting changed and
/// whether the map's categories did.
pub fn terrain_panel(ui: &mut Ui, tools: &mut ToolState, reg: &mut Registry, solo: &mut bool, search: &mut String, blocks: &mut BlockLibrary) -> (bool, bool) {
    let pal = Palette::of(ui);
    let mut sorted_imported = false;
    hint(ui, tr!("The map's terrains: what each part of the ground is made of. Click one to paint it; the blocks of your game and mods are below, each a terrain once you paint with it."));
    // Solo, as WorldPainter's: the ground alone, every layer hidden (and
    // shown again as before when it ends, see `Registry::solo`).
    let mut only = reg.solo.as_ref().is_some_and(|s| s.name == TERRAIN_SOLO);
    let mut soloed = false;
    {
        if crate::widgets::checkbox(ui, &mut only, tr!("Solo")).on_hover_text(tr!("Show only the ground: every ground cover, object and annotation layer hidden on the map and in 3D, as WorldPainter's solo")).changed() {
            if only {
                reg.solo(TERRAIN_SOLO, &[], &[], &[]);
            } else {
                reg.unsolo();
            }
            soloed = true;
        }
        if crate::widgets::checkbox(ui, solo, tr!("Isolate this terrain")).on_hover_text(tr!("Fade every terrain but the one in hand, to see where it is painted")).changed() {
            soloed = true;
        }
    }
    let solo_changed = soloed;
    // As wide as the panel, as the Biomes and Blocks panels' searches.
    crate::widgets::search(ui, search, tr!("Search terrain"), f32::INFINITY);
    let needle = search.to_lowercase();
    // A WorldPainter world's Imported terrains, sorted by the mod and the
    // kind of their block once those blocks are read.
    if let Some(cat) = blocks.catalogue.clone() {
        let sortable = imported_sorting(reg, &cat);
        if !sortable.is_empty()
            && ui
                .add(egui::Button::new(RichText::new(theme::with_icon(Icon::ArrowDownWideNarrow, &trn!("Sort {n} Imported terrain by mod and kind", "Sort {n} Imported terrains by mod and kind", n = sortable.len()))).size(11.5)).frame(false).truncate())
                .on_hover_text(tr!("Each into the category of its block: Conquest Reforged · Stone, Minecraft · Wood…; those whose block is not read stay in Imported"))
                .clicked()
        {
            for (t, group) in sortable {
                reg.move_terrain(t, &group);
            }
            // Imported emptied: gone from the list.
            if !reg.terrains.iter().any(|t| t.group == "Imported") {
                reg.terrain_groups.retain(|g| g != "Imported");
            }
            sorted_imported = true;
        }
    }
    let names = reg.terrain_group_names();
    let rename_id = egui::Id::unique("terrain category rename");
    let mut renaming: Option<(String, String)> = ui.ctx().data(|d| d.get_temp(rename_id));
    let mut actions: Vec<GroupAction> = Vec::new();
    let mut picked = None;
    let tile = |ui: &mut Ui, i: usize, reg: &Registry, blocks: &mut BlockLibrary, names: &[String], picked: &mut Option<u16>, actions: &mut Vec<GroupAction>, hidden: bool| {
        let selected = tools.terrain as usize == i;
        // Out of sight (scrolled away): its room only.
        if !ui.is_rect_visible(Rect::from_min_size(ui.cursor().min, vec2(36.0, 36.0))) {
            ui.allocate_space(vec2(36.0, 36.0));
            return;
        }
        let (rect, response) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::click_and_drag());
        if response.drag_started() {
            egui::DragAndDrop::set_payload(ui.ctx(), TerrainDrag(i as u16));
        }
        let fill = if selected {
            pal.accent_soft
        } else if response.hovered() {
            pal.header
        } else {
            Color32::TRANSPARENT
        };
        let stroke = if selected { Stroke::new(1.5, pal.accent) } else { Stroke::new(1.0, pal.border) };
        ui.painter().rect(rect, theme::TILE_RADIUS, fill, stroke, StrokeKind::Inside);
        terrain_icon(ui, rect.shrink(4.0), reg, i as u16, blocks);
        let name = reg.terrain(TerrainId(i as u16)).name.clone();
        response.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, &name));
        // Another terrain held over it: put before it or after, by the
        // half it is let go on, the accent line showing where.
        if let Some(held) = egui::DragAndDrop::payload::<TerrainDrag>(ui.ctx())
            && held.0 as usize != i
            && let Some(p) = ui.ctx().pointer_hover_pos().or_else(|| ui.ctx().pointer_latest_pos()).filter(|p| rect.expand(2.0).contains(*p))
        {
            let after = p.x > rect.center().x;
            if ui.input(|i| i.pointer.any_released()) {
                egui::DragAndDrop::clear_payload(ui.ctx());
                actions.push(GroupAction::Place(held.0, i as u16, after));
            } else {
                let x = if after { rect.right() + 2.0 } else { rect.left() - 2.0 };
                ui.painter().line_segment([egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())], Stroke::new(2.0, pal.accent));
            }
        }
        let response = response.on_hover_text(describe_terrain(reg, i as u16));
        if response.clicked() {
            *picked = Some(i as u16);
        }
        if response.double_clicked() {
            actions.push(GroupAction::Edit(i as u16));
        }
        response.context_menu(|ui| {
            if crate::widgets::button(ui, theme::with_icon(Icon::SlidersHorizontal, tr!("Settings…"))).on_hover_text(tr!("Its name, colour, blocks and how they mix, as WorldPainter's custom terrains")).clicked() {
                actions.push(GroupAction::Edit(i as u16));
                ui.close();
            }
            // Its colour on the map, the user's or its own.
            let set = reg.terrain_color_set(i as u16);
            ui.horizontal(|ui| {
                let mut rgb = reg.terrains[i].color;
                ui.label(tr!("Map colour"));
                if ui.color_edit_button_srgb(&mut rgb).changed() {
                    actions.push(GroupAction::Colour(i as u16, Some(rgb)));
                }
                if set && ui.button(tr!("Auto")).on_hover_text(tr!("Back to its own colour, from its blocks")).clicked() {
                    actions.push(GroupAction::Colour(i as u16, None));
                }
            });
            ui.separator();
            ui.menu_button(theme::with_icon(Icon::FolderInput, tr!("Move to")), |ui| {
                for g in names {
                    let here = reg.terrains[i].group == *g;
                    if crate::widgets::button(ui, theme::with_icon(if here { Icon::Check } else { Icon::Folder }, &category_name(g))).clicked() && !here {
                        actions.push(GroupAction::Move(i as u16, g.clone()));
                        ui.close();
                    }
                }
                ui.separator();
                if crate::widgets::button(ui, theme::with_icon(Icon::FolderPlus, tr!("New category…"))).clicked() {
                    actions.push(GroupAction::NewGroup(Some(i as u16)));
                    ui.close();
                }
            });
            if crate::widgets::button(ui, theme::with_icon(Icon::Replace, tr!("Replace it…"))).on_hover_text(tr!("Paint every column of it with another terrain")).clicked() {
                actions.push(GroupAction::Replace(i as u16));
                ui.close();
            }
            let (icon, label) = if hidden { (Icon::Eye, tr!("Show in the list")) } else { (Icon::EyeOff, tr!("Hide from the list")) };
            if crate::widgets::button(ui, theme::with_icon(icon, label)).on_hover_text(tr!("Only the lists: the map keeps it where it is painted")).clicked() {
                actions.push(GroupAction::Hide(i as u16, !hidden));
                ui.close();
            }
        });
    };
    // Each terrain's place in the lists, as the user sorted them.
    let mut rank = vec![0usize; reg.terrains.len()];
    for (k, t) in reg.terrains_in_order().into_iter().enumerate() {
        rank[t as usize] = k;
    }
    for (k, group) in names.iter().enumerate() {
        let mut members: Vec<usize> = reg
            .terrains
            .iter()
            .enumerate()
            .filter(|(i, t)| t.group == *group && !reg.hidden_terrains.contains(&(*i as u16)) && (needle.is_empty() || t.name.to_lowercase().contains(&needle) || group.to_lowercase().contains(&needle)))
            .map(|(i, _)| i)
            .collect();
        members.sort_by_key(|&i| rank[i]);
        // An empty category shows only while nothing is searched for.
        if members.is_empty() && !needle.is_empty() {
            continue;
        }
        ui.add_space(4.0);
        let fold_id = egui::Id::unique(("terrain category open", group.as_str()));
        // The blocks of a Minecraft world's buildings, one terrain each
        // (hundreds), folded until asked for or searched.
        let folded_at_first = group == massif_legacy::minecraft::BLOCKS_GROUP;
        let mut open = ui.ctx().data_mut(|d| *d.get_persisted_mut_or_insert_with(fold_id, || !folded_at_first)) || !needle.is_empty();
        let top = ui.cursor().min.y;
        let editing = renaming.as_ref().is_some_and(|r| r.0 == *group);
        let header = match editing {
            true => {
                let text = &mut renaming.as_mut().expect("being renamed").1;
                let r = ui.add(egui::TextEdit::singleline(text).desired_width(ui.available_width()));
                if r.lost_focus() {
                    let new = text.trim().to_owned();
                    if ui.input(|i| !i.key_pressed(egui::Key::Escape)) && !new.is_empty() && new != *group {
                        actions.push(GroupAction::Rename(group.clone(), new));
                    }
                    renaming = None;
                } else {
                    r.request_focus();
                }
                r
            }
            false if !ui.is_rect_visible(Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), 16.0))) => ui.allocate_response(vec2(ui.available_width(), 16.0), Sense::hover()),
            false => {
                let caret = if open { Icon::ChevronDown } else { Icon::ChevronRight };
                let text = format!("{}  {}  ·  {}", theme::glyph(caret), category_name(group).to_uppercase(), members.len());
                let r = ui.add(egui::Label::new(RichText::new(text).size(10.5).bold().color(pal.weak)).sense(Sense::click()).truncate());
                r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, open, category_name(group)));
                if r.clicked() {
                    open = !open;
                    ui.ctx().data_mut(|d| d.insert_persisted(fold_id, open));
                }
                if r.double_clicked() {
                    renaming = Some((group.clone(), category_name(group)));
                }
                r.context_menu(|ui| {
                    if crate::widgets::button(ui, theme::with_icon(Icon::Pencil, tr!("Rename"))).clicked() {
                        renaming = Some((group.clone(), category_name(group)));
                        ui.close();
                    }
                    if k > 0 && crate::widgets::button(ui, theme::with_icon(Icon::ArrowUp, tr!("Move up"))).clicked() {
                        actions.push(GroupAction::Up(group.clone(), true));
                        ui.close();
                    }
                    if k + 1 < names.len() && crate::widgets::button(ui, theme::with_icon(Icon::ArrowDown, tr!("Move down"))).clicked() {
                        actions.push(GroupAction::Up(group.clone(), false));
                        ui.close();
                    }
                    if !members.is_empty() && crate::widgets::button(ui, theme::with_icon(Icon::EyeOff, tr!("Hide its terrains"))).on_hover_text(tr!("Only the lists: the map keeps them where they are painted")).clicked() {
                        actions.push(GroupAction::HideGroup(group.clone()));
                        ui.close();
                    }
                    if crate::widgets::button(ui, theme::with_icon(Icon::FolderPlus, tr!("New category…"))).clicked() {
                        actions.push(GroupAction::NewGroup(None));
                        ui.close();
                    }
                    ui.separator();
                    let pal = Palette::of(ui);
                    if crate::widgets::button(ui, RichText::new(theme::with_icon(Icon::Trash2, tr!("Delete the category"))).color(pal.danger)).on_hover_text(tr!("Its terrains go to Other; none is removed")).clicked() {
                        actions.push(GroupAction::Delete(group.clone()));
                        ui.close();
                    }
                });
                r
            }
        };
        if open {
            if members.is_empty() {
                hint(ui, tr!("Empty: drag terrains here, or use Move to in a terrain's menu."));
            }
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                for &i in &members {
                    tile(ui, i, reg, blocks, &names, &mut picked, &mut actions, false);
                }
            });
        }
        // A terrain let go over the category joins it.
        let whole = Rect::from_min_max(egui::pos2(header.rect.left(), top), egui::pos2(ui.max_rect().right(), ui.min_rect().bottom().max(header.rect.bottom())));
        if let Some(held) = egui::DragAndDrop::payload::<TerrainDrag>(ui.ctx())
            && ui.ctx().pointer_hover_pos().or_else(|| ui.ctx().pointer_latest_pos()).is_some_and(|p| whole.contains(p))
        {
            if ui.input(|i| i.pointer.any_released()) {
                egui::DragAndDrop::clear_payload(ui.ctx());
                if reg.terrains.get(held.0 as usize).is_some_and(|t| t.group != *group) {
                    actions.push(GroupAction::Move(held.0, group.clone()));
                }
            } else {
                ui.painter().rect_stroke(whole.expand(2.0), theme::TILE_RADIUS, Stroke::new(1.5, pal.accent), StrokeKind::Inside);
            }
        }
    }
    // The terrains taken out of the lists, folded at the end.
    let hidden: Vec<usize> = reg.hidden_terrains.iter().map(|&t| t as usize).filter(|&i| i < reg.terrains.len() && (needle.is_empty() || reg.terrains[i].name.to_lowercase().contains(&needle))).collect();
    if !hidden.is_empty() {
        ui.add_space(6.0);
        let fold_id = egui::Id::unique("terrain hidden open");
        let mut open = ui.ctx().data_mut(|d| *d.get_persisted_mut_or_insert_with(fold_id, || false)) || !needle.is_empty();
        let caret = if open { Icon::ChevronDown } else { Icon::ChevronRight };
        let r = ui.add(egui::Label::new(RichText::new(format!("{}  {}  ·  {}", theme::glyph(caret), tr!("Hidden").to_uppercase(), hidden.len())).size(10.5).bold().color(pal.weak)).sense(Sense::click()));
        r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, open, tr!("Hidden")));
        if r.clicked() {
            open = !open;
            ui.ctx().data_mut(|d| d.insert_persisted(fold_id, open));
        }
        if open {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                for &i in &hidden {
                    tile(ui, i, reg, blocks, &names, &mut picked, &mut actions, true);
                }
            });
        }
    }
    ui.add_space(4.0);
    if !ui.is_rect_visible(Rect::from_min_size(ui.cursor().min, vec2(ui.available_width(), 20.0))) {
        ui.allocate_space(vec2(ui.available_width(), 20.0));
    } else if ui.add(egui::Button::new(RichText::new(theme::with_icon(Icon::FolderPlus, tr!("New category"))).size(11.5)).frame(false)).clicked() {
        actions.push(GroupAction::NewGroup(None));
    }
    let made = ground_blocks(ui, reg, blocks, &needle);
    let mut edited = sorted_imported || actions.iter().any(|a| !matches!(a, GroupAction::Replace(_) | GroupAction::Place(..) | GroupAction::Edit(_)));
    for action in actions {
        match action {
            GroupAction::Move(t, g) => reg.move_terrain(t, &g),
            GroupAction::NewGroup(t) => {
                let taken = reg.terrain_group_names();
                let name = crate::layers::unique_name(tr!("New category"), taken.iter().map(String::as_str));
                reg.terrain_groups = taken;
                reg.terrain_groups.push(name.clone());
                if let Some(t) = t {
                    reg.move_terrain(t, &name);
                }
                renaming = Some((name.clone(), name));
            }
            GroupAction::Hide(t, hide) => reg.hide_terrain(t, hide),
            GroupAction::Rename(old, new) => reg.rename_terrain_group(&old, &new),
            GroupAction::Up(g, up) => reg.move_terrain_group(&g, up),
            GroupAction::HideGroup(g) => {
                let of: Vec<u16> = reg.terrains.iter().enumerate().filter(|(_, t)| t.group == g).map(|(i, _)| i as u16).collect();
                for t in of {
                    reg.hide_terrain(t, true);
                }
            }
            GroupAction::Delete(g) => reg.delete_terrain_group(&g, if g == "Other" { "Imported" } else { "Other" }),
            GroupAction::Replace(t) => tools.replace_terrain = Some(t),
            GroupAction::Edit(t) => tools.edit_terrain = Some(t),
            GroupAction::Place(t, target, after) => tools.place_terrain = Some((t, target, after)),
            GroupAction::Colour(t, c) => {
                reg.set_terrain_color(t, c);
                tools.terrain_recoloured = true;
            }
        }
    }
    // A block of the game or a mod picked: a terrain of the map, in its
    // category, painted with; a plant, a ground cover.
    match made {
        Some(Made::Terrain(t)) => {
            picked = Some(t);
            edited = true;
        }
        Some(Made::Cover(c)) => {
            tools.cover = c;
            tools.select(Tool::Cover);
            edited = true;
        }
        None => {}
    }
    ui.ctx().data_mut(|d| match &renaming {
        Some(r) => {
            d.insert_temp(rename_id, r.clone());
        }
        None => d.remove::<(String, String)>(rename_id),
    });
    if let Some(t) = picked {
        tools.terrain = t;
        if tools.tool != Tool::PaintTerrain {
            tools.select(Tool::PaintTerrain);
        }
    }
    ui.add_space(6.0);
    ui.separator();
    ui.label(RichText::new(&reg.terrain(TerrainId(tools.terrain)).name).bold());
    hint(ui, &describe_terrain(reg, tools.terrain));
    (solo_changed || (*solo && picked.is_some()), edited)
}

/// The terrains of the Imported category (a WorldPainter world's) whose
/// top block is read, with the category of that block to sort them into.
pub fn imported_sorting(reg: &Registry, cat: &massif_assets::Catalogue) -> Vec<(u16, String)> {
    reg.terrains
        .iter()
        .enumerate()
        .filter(|(_, t)| t.group == "Imported")
        .filter_map(|(i, _)| {
            let block = massif_assets::terrain_block(reg, cat, TerrainId(i as u16))?;
            Some((i as u16, ground_group_name(&massif_assets::ground_group_of(cat, block))))
        })
        .collect()
}

/// What a block picked in the Terrain panel became.
enum Made {
    Terrain(u16),
    Cover(u16),
}

/// A group of blocks' name as shown and kept: its source, then its
/// category in the user's language (`Conquest Reforged · Pierre`).
fn ground_group_name(group: &str) -> String {
    match group.split_once(" · ") {
        Some((source, category)) => format!("{source} · {}", crate::i18n::tr_name(category)),
        None => group.to_owned(),
    }
}

/// Most block tiles drawn in one group: a search narrows the rest.
const GROUND_TILES: usize = 240;

/// Under the map's terrains, the game's and the mods' blocks that make
/// ground, by source and category, folded: a click paints with one, made a
/// terrain of the map in its category the first time (a block already a
/// terrain of the map is not listed again). **Every block** lists the
/// others too (glass, lamps, furniture, plants), and a search looks
/// through them all.
fn ground_blocks(ui: &mut Ui, reg: &mut Registry, blocks: &mut BlockLibrary, needle: &str) -> Option<Made> {
    let cat = blocks.catalogue.clone()?;
    let pal = Palette::of(ui);
    ui.add_space(10.0);
    ui.add(egui::Label::new(RichText::new(format!("{}  {}", theme::glyph(Icon::Boxes), tr!("From your game and mods").to_uppercase())).size(10.5).strong().color(pal.weak)).truncate());
    hint(ui, tr!("The blocks that make ground: click one to paint with it, and it becomes a terrain of the map in its category."));
    let every_id = egui::Id::unique("terrain panel every block");
    let mut every = ui.ctx().data_mut(|d| *d.get_persisted_mut_or_insert_with(every_id, || false));
    if crate::widgets::checkbox(ui, &mut every, tr!("Every block")).on_hover_text(tr!("Also glass, lamps, furniture, plants and the other blocks that make no ground")).changed() {
        ui.ctx().data_mut(|d| d.insert_persisted(every_id, every));
    }
    // A block already a terrain of the map, alone in its top layer: the
    // terrain is listed above, not the block again.
    let terrains: std::collections::HashSet<String> = reg.terrains.iter().filter_map(|t| t.strata.first().filter(|s| s.blocks.len() == 1).map(|s| reg.block(s.blocks[0].0).name().to_owned())).collect();
    let groups = blocks.ground_groups(every || !needle.is_empty());
    let mut chosen: Option<(u32, String)> = None;
    for (group, members) in groups.iter() {
        let name = ground_group_name(group);
        let shown: Vec<u32> = members
            .iter()
            .copied()
            .filter(|&i| {
                let b = &cat.blocks[i as usize];
                !terrains.contains(&b.id) && (needle.is_empty() || b.name.to_lowercase().contains(needle) || b.id.contains(needle) || name.to_lowercase().contains(needle))
            })
            .collect();
        if shown.is_empty() {
            continue;
        }
        let fold_id = egui::Id::unique(("terrain ground group open", group.as_str()));
        let mut open = ui.ctx().data_mut(|d| *d.get_persisted_mut_or_insert_with(fold_id, || false)) || !needle.is_empty();
        let caret = if open { Icon::ChevronDown } else { Icon::ChevronRight };
        ui.add_space(4.0);
        let r = ui.add(egui::Label::new(RichText::new(format!("{}  {}  ·  {}", theme::glyph(caret), name.to_uppercase(), shown.len())).size(10.5).bold().color(pal.weak)).sense(Sense::click()).truncate());
        r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, open, &name));
        if r.clicked() && needle.is_empty() {
            open = !open;
            ui.ctx().data_mut(|d| d.insert_persisted(fold_id, open));
        }
        if !open {
            continue;
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            for &i in shown.iter().take(GROUND_TILES) {
                let block = &cat.blocks[i as usize];
                let (rect, response) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::click());
                if !ui.is_rect_visible(rect) {
                    continue;
                }
                ui.painter().rect(rect, theme::TILE_RADIUS, if response.hovered() { pal.header } else { Color32::TRANSPARENT }, Stroke::new(1.0, pal.border), StrokeKind::Inside);
                if let Some(texture) = blocks.icon(ui.ctx(), block) {
                    let tint = if block.full_cube { Color32::WHITE } else { Color32::from_white_alpha(150) };
                    ui.painter().image(texture, rect.shrink(4.0), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), tint);
                }
                response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &block.name));
                if response.on_hover_text(format!("{}\n{}", block.name, block.id)).clicked() {
                    chosen = Some((i, name.clone()));
                }
            }
        });
        if shown.len() > GROUND_TILES {
            hint(ui, &trn!("{n} more: search to find them.", "{n} more: search to find them.", n = shown.len() - GROUND_TILES));
        }
    }
    let (i, group) = chosen?;
    let block = &cat.blocks[i as usize];
    if !block.full_cube {
        return Some(Made::Cover(block_cover(reg, block)));
    }
    let before = reg.terrains.len();
    let t = massif_assets::block_terrain(reg, block);
    if reg.terrains.len() > before {
        // Straight into its category: no empty Blocks category left behind.
        reg.terrains[t.0 as usize].group.clone_from(&group);
        if !reg.terrain_groups.is_empty() && !reg.terrain_groups.contains(&group) {
            reg.terrain_groups.push(group);
        }
    }
    Some(Made::Terrain(t.0))
}

/// A category's name as shown: the game's own categories in the user's
/// language, the user's as they wrote them.
fn category_name(group: &str) -> String {
    crate::i18n::tr_name(group).to_owned()
}

/// One of the map's terrains, picked from a list by category, with a
/// search over their names (a WorldPainter world may have hundreds).
pub fn terrain_combo(ui: &mut Ui, id: &str, reg: &Registry, terrain: &mut u16) -> bool {
    let pal = Palette::of(ui);
    let before = *terrain;
    let search_id = egui::Id::unique((id, "search"));
    let width = ui.available_width().clamp(120.0, 260.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        swatch(ui, theme::rgb(reg.terrain(TerrainId(*terrain)).color));
        crate::widgets::combo(id).selected_text(reg.terrain(TerrainId(*terrain)).name.clone()).width(width - 20.0).height(360.0).truncate().close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show_ui(ui, |ui| {
            let mut needle: String = ui.ctx().data(|d| d.get_temp(search_id)).unwrap_or_default();
            crate::widgets::search(ui, &mut needle, tr!("Search terrain"), f32::INFINITY);
            let lower = needle.to_lowercase();
            let mut groups: Vec<&str> = Vec::new();
            for t in &reg.terrains {
                if !groups.contains(&t.group.as_str()) {
                    groups.push(&t.group);
                }
            }
            for group in groups {
                let members: Vec<usize> = reg.terrains.iter().enumerate().filter(|(_, t)| t.group == group && (lower.is_empty() || t.name.to_lowercase().contains(&lower))).map(|(i, _)| i).collect();
                if members.is_empty() {
                    continue;
                }
                ui.label(RichText::new(crate::i18n::tr_name(group).to_uppercase()).size(10.5).bold().color(pal.weak));
                for i in members {
                    ui.horizontal(|ui| {
                        swatch(ui, theme::rgb(reg.terrains[i].color));
                        if ui.add(egui::Button::selectable(*terrain as usize == i, &reg.terrains[i].name).truncate()).clicked() {
                            *terrain = i as u16;
                            ui.close();
                        }
                    });
                }
            }
            ui.ctx().data_mut(|d| d.insert_temp(search_id, needle));
        });
    });
    *terrain != before
}

fn describe_terrain(reg: &Registry, terrain: u16) -> String {
    let def = reg.terrain(TerrainId(terrain));
    let mut parts: Vec<String> = def
        .strata
        .iter()
        .map(|s| {
            let names: Vec<&str> = s
                .blocks
                .iter()
                .map(|(b, _)| reg.block(*b).name().trim_start_matches("minecraft:"))
                .collect();
            let depth = if s.depth.0 == u16::MAX {
                tr!("all the way down").to_owned()
            } else if s.depth.0 == s.depth.1 {
                format!("{}", s.depth.0)
            } else {
                format!("{}–{}", s.depth.0, s.depth.1)
            };
            tr!("{join} ({depth})", join = names.join(" / "), depth)
        })
        .collect();
    if parts.is_empty() {
        parts.push(tr!("natural stone").into());
    }
    format!("{}: {}", def.name, parts.join(", then "))
}

// ----------------------------------------------------------------- biomes --

/// A biome offered in the Biomes panel and Auto biome: one of the map's
/// (`known`, its number), or one the game, a mod or a data pack read
/// defines, added to the map when it is picked.
#[derive(Debug, Clone, PartialEq)]
pub struct BiomeChoice {
    pub known: Option<u16>,
    pub def: massif_core::registry::BiomeDef,
}

impl BiomeChoice {
    /// Its number in the map's biomes, added the first time.
    pub fn intern(&self, reg: &mut Registry) -> u16 {
        self.known.unwrap_or_else(|| reg.intern_biome(self.def.clone()).0)
    }
}

/// The biomes to offer, by group: the game's (the map's, then those of the
/// game read the map does not have yet), then each mod's and data pack's,
/// in the order they were read, then those typed by hand. Automatic is not
/// among them.
pub fn biome_choices(reg: &Registry, cat: Option<&massif_assets::Catalogue>) -> Vec<(String, Vec<BiomeChoice>)> {
    let mut groups: Vec<(String, Vec<BiomeChoice>)> = vec![(massif_assets::MINECRAFT.to_owned(), Vec::new())];
    let mut add = |group: &str, choice: BiomeChoice| match groups.iter_mut().find(|g| g.0 == group) {
        Some(g) => g.1.push(choice),
        None => groups.push((group.to_owned(), vec![choice])),
    };
    let read = |id: &str| cat.and_then(|c| c.biome(id));
    let typed = tr!("Typed by hand");
    for (k, b) in reg.biomes.iter().enumerate().skip(1) {
        let group = if !b.group.is_empty() {
            b.group.as_str()
        } else if b.id.starts_with("minecraft:") || read(&b.id).is_some_and(|r| r.source == massif_assets::MINECRAFT) {
            massif_assets::MINECRAFT
        } else {
            read(&b.id).map_or(typed, |r| r.source.as_str())
        };
        add(group, BiomeChoice { known: Some(k as u16), def: b.clone() });
    }
    for b in cat.map(|c| c.biomes.as_slice()).unwrap_or_default() {
        if reg.biome_by_id(&b.id).is_none() {
            add(&b.source, BiomeChoice { known: None, def: b.def() });
        }
    }
    // Typed ids last.
    if let Some(i) = groups.iter().position(|g| g.0 == typed) {
        let g = groups.remove(i);
        groups.push(g);
    }
    groups.retain(|g| !g.1.is_empty());
    groups
}

/// What a search for a biome finds: its name, its id, or its group's name.
fn biome_matches(needle: &str, group: &str, def: &massif_core::registry::BiomeDef) -> bool {
    needle.is_empty() || def.name.to_lowercase().contains(needle) || def.id.contains(needle) || group.to_lowercase().contains(needle)
}

/// The settings of a biome of the map's own: its name, its colour on the
/// map, and the colours the game gives grass and leaves in it (the 3D view
/// and True Colour tint them so). Its id stays: it is what is exported.
fn biome_settings(ui: &mut Ui, def: &mut massif_core::registry::BiomeDef) {
    ui.set_min_width(260.0);
    ui.label(RichText::new(&def.id).size(11.5).color(Palette::of(ui).weak));
    crate::widgets::well(ui, |ui| {
        crate::widgets::row(ui, tr!("Name"), |ui| {
            ui.add(egui::TextEdit::singleline(&mut def.name).desired_width(150.0));
        });
        crate::widgets::row(ui, tr!("Map colour"), |ui| {
            ui.color_edit_button_srgb(&mut def.color);
        });
        for (label, colour) in [(tr!("Grass"), &mut def.grass), (tr!("Leaves"), &mut def.foliage)] {
            crate::widgets::row(ui, label, |ui| {
                let mut on = colour.is_some();
                crate::widgets::checkbox(ui, &mut on, "");
                if on != colour.is_some() {
                    *colour = on.then_some([120, 180, 80]);
                }
                if let Some(c) = colour {
                    ui.color_edit_button_srgb(c);
                }
            });
        }
    });
}

/// A group's title in a list of biomes, cut to the room.
fn biome_group_title(ui: &mut Ui, title: &str, count: usize) {
    let pal = Palette::of(ui);
    ui.add_space(4.0);
    ui.add(egui::Label::new(RichText::new(format!("{}  ·  {count}", title.to_uppercase())).size(10.5).bold().color(pal.weak)).truncate());
}

/// The field to use a biome by its id (`namespace:biome`), when the search
/// is one the list does not have: the biome of a mod or data pack that is
/// not read. Returns the id to use.
fn typed_biome(ui: &mut Ui, needle: &str, known: bool) -> Option<String> {
    if !needle.contains(':') || known {
        return None;
    }
    match massif_core::registry::check_biome_id(needle) {
        Ok(()) => ui.add(egui::Button::new(tr!("Use {id}", id = needle)).truncate()).on_hover_text(tr!("Exported as it is: the game shows it when the mod or data pack that defines it is installed")).clicked().then(|| needle.to_owned()),
        Err(_) => {
            hint(ui, tr!("A biome id is namespace:biome, in a-z, 0-9, _ - and ."));
            None
        }
    }
}

pub fn biome_panel(ui: &mut Ui, tools: &mut ToolState, reg: &mut Registry, cat: Option<&massif_assets::Catalogue>, search: &mut String) {
    hint(ui, tr!("Painted biomes override automatic."));
    crate::widgets::search(ui, search, tr!("Search, or type a biome id"), f32::INFINITY);
    let needle = search.trim().to_lowercase();
    let mut picked: Option<u16> = None;
    let auto = &reg.biomes[0];
    if biome_matches(&needle, "", auto) {
        ui.horizontal(|ui| {
            swatch(ui, theme::rgb(auto.color));
            if ui.add(egui::Button::selectable(tools.biome == 0, crate::i18n::tr_name(&auto.name)).truncate()).on_hover_text(tr!("Let the exporter decide")).clicked() {
                picked = Some(0);
            }
        });
    }
    let groups = biome_choices(reg, cat);
    let mut chosen: Option<BiomeChoice> = None;
    let mut edited: Option<(u16, massif_core::registry::BiomeDef)> = None;
    for (group, choices) in &groups {
        let shown: Vec<&BiomeChoice> = choices.iter().filter(|c| biome_matches(&needle, group, &c.def)).collect();
        if shown.is_empty() {
            continue;
        }
        biome_group_title(ui, group, shown.len());
        for c in shown {
            ui.horizontal(|ui| {
                swatch(ui, theme::rgb(c.def.color));
                let painted = if tools.tool == Tool::CaveBiome { tools.cave_biome } else { tools.biome };
                let selected = c.known.is_some_and(|k| k == painted);
                let response = ui.add(egui::Button::selectable(selected, &c.def.name).truncate()).on_hover_text(&c.def.id);
                if response.clicked() {
                    chosen = Some(c.clone());
                }
                // A biome of the map's own (a mod's, a data pack's, one
                // typed or brought from WorldPainter): its name and colours.
                if let Some(k) = c.known.filter(|_| group != massif_assets::MINECRAFT) {
                    response.context_menu(|ui| {
                        let mut def = c.def.clone();
                        biome_settings(ui, &mut def);
                        if def != c.def {
                            edited = Some((k, def));
                        }
                    });
                }
            });
        }
    }
    if let Some((k, def)) = edited
        && let Some(b) = reg.biomes.get_mut(k as usize)
    {
        *b = def;
    }
    let known = groups.iter().flat_map(|g| &g.1).any(|c| c.def.id == needle);
    if let Some(id) = typed_biome(ui, &needle, known) {
        chosen = Some(BiomeChoice { known: None, def: massif_core::registry::BiomeDef::of_id(&id) });
    }
    if let Some(c) = chosen {
        picked = Some(c.intern(reg));
    }
    if let Some(i) = picked {
        // Biome by height in hand: the biome it paints (any but automatic).
        if tools.tool == Tool::CaveBiome && i != 0 {
            tools.cave_biome = i;
        } else {
            tools.biome = i;
            tools.select(Tool::PaintBiome);
        }
    }
}

// ----------------------------------------------------------------- levels --

/// What the levels panel changed.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct LevelsChange {
    /// The composed terrain may look different: redraw everything.
    pub composition: bool,
}

pub fn levels_panel(ui: &mut Ui, doc: &mut Document, rename: &mut Option<(usize, String)>) -> LevelsChange {
    let pal = Palette::of(ui);
    let mut change = LevelsChange::default();
    hint(
        ui,
        tr!("Solid adds rock, Carve removes it. Higher wins."),
    );
    ui.horizontal_wrapped(|ui| {
        if crate::widgets::button(ui, tr!("{glyph} Solid", glyph = theme::glyph(Icon::Plus))).on_hover_text(tr!("Add a level that adds matter")).clicked() {
            doc.add_level(LevelKind::Solid);
        }
        if crate::widgets::button(ui, tr!("{glyph} Carve", glyph = theme::glyph(Icon::Plus))).on_hover_text(tr!("Add a level that removes matter")).clicked() {
            doc.add_level(LevelKind::Carve);
        }
    });
    ui.add_space(4.0);

    let n = doc.dimension().levels.len();
    let mut action: Option<(usize, &'static str)> = None;
    // Top of the stack first, like layers in an image editor.
    for index in (0..n).rev() {
        let (name, kind, visible, tiles) = {
            let l = &doc.dimension().levels[index];
            (l.name.clone(), l.kind, l.visible, l.len())
        };
        let active = doc.active_level == index;
        let frame = egui::Frame::new()
            .fill(if active { pal.accent_soft } else { Color32::TRANSPARENT })
            .stroke(Stroke::new(1.0, if active { pal.accent } else { pal.border }))
            .corner_radius(theme::TILE_RADIUS)
            .inner_margin(egui::Margin::symmetric(6, 3));
        frame.show(ui, |ui| {
            let mut show_kind = true;
            ui.horizontal(|ui| {
                let eye = if visible { Icon::Eye } else { Icon::EyeOff };
                if index > 0
                    && ui
                        .add(egui::Button::new(theme::glyph(eye).to_string()).frame(false))
                        .on_hover_text(if visible { tr!("Hide this level") } else { tr!("Show this level") })
                        .clicked()
                {
                    action = Some((index, "toggle"));
                }
                if index == 0 {
                    ui.add_space(18.0);
                }
                ui.label(RichText::new(theme::glyph(level_icon(kind)).to_string()).color(pal.accent));
                match rename {
                    Some((i, text)) if *i == index => {
                        let r = ui.add(egui::TextEdit::singleline(text).desired_width(110.0));
                        if r.lost_focus() {
                            if ui.input(|i| !i.key_pressed(egui::Key::Escape)) && !text.trim().is_empty() {
                                action = Some((index, "rename"));
                            } else {
                                *rename = None;
                            }
                        } else {
                            r.request_focus();
                        }
                    }
                    _ => {
                        let label = egui::Label::new(RichText::new(crate::i18n::tr_name(&name)).bold().color(if visible { pal.text } else { pal.weak }))
                            .sense(Sense::click())
                            .truncate();
                        // The room the kind and the buttons on the right leave it.
                        let kind_w = ui.painter().layout_no_wrap(crate::i18n::tr_name(kind.label()).to_owned(), egui::FontId::proportional(10.5), pal.weak).size().x;
                        let buttons = [index > 0, index > 1, index + 1 < n].iter().filter(|b| **b).count() as f32 * (ui.spacing().interact_size.y + ui.spacing().item_spacing.x + 4.0);
                        // Too narrow for both: the name, without its kind.
                        let gap = ui.spacing().item_spacing.x;
                        let with_kind = ui.available_width() - kind_w - buttons - 2.0 * gap >= 56.0;
                        show_kind = with_kind;
                        let room = (ui.available_width() - buttons - gap - if with_kind { kind_w + gap } else { 0.0 }).max(0.0);
                        let r = ui.allocate_ui(vec2(room, ui.spacing().interact_size.y), |ui| ui.add(label)).inner;
                        let r = r.on_hover_text(tr!("{label} level · {tiles} tiles · double-click to rename", label = crate::i18n::tr_name(kind.label()), tiles));
                        if r.clicked() {
                            doc.active_level = index;
                        }
                        if r.double_clicked() {
                            *rename = Some((index, name.clone()));
                        }
                    }
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if index > 0 {
                        if ui.small_button(theme::glyph(Icon::Trash2).to_string()).on_hover_text(tr!("Delete this level")).clicked() {
                            action = Some((index, "delete"));
                        }
                        if index > 1 && ui.small_button("▼").on_hover_text(tr!("Move down")).clicked() {
                            action = Some((index, "down"));
                        }
                        if index + 1 < n && ui.small_button("▲").on_hover_text(tr!("Move up")).clicked() {
                            action = Some((index, "up"));
                        }
                    }
                    if show_kind {
                        ui.label(RichText::new(crate::i18n::tr_name(kind.label())).size(10.5).color(pal.weak));
                    }
                });
            });
        });
        ui.add_space(2.0);
    }
    if let Some((index, what)) = action {
        match what {
            "toggle" => {
                let level = &mut doc.dimension_mut().levels[index];
                level.visible = !level.visible;
                doc.mark_changed();
                change.composition = true;
            }
            "rename" => {
                if let Some((_, text)) = rename.take() {
                    doc.rename_level(index, text.trim().to_owned());
                }
            }
            "delete" => {
                doc.remove_level(index);
                change.composition = true;
            }
            "up" => {
                doc.move_level(index, 1);
                change.composition = true;
            }
            "down" => {
                doc.move_level(index, -1);
                change.composition = true;
            }
            _ => {}
        }
    }
    change
}

// ------------------------------------------------------------------- info --

/// The room over a section of World Information, under its title, and
/// between a well and the note under it.
const INFO_SECTION_GAP: f32 = 12.0;
const INFO_TITLE_GAP: f32 = 4.0;
const INFO_NOTE_GAP: f32 = 4.0;

/// File ▸ World Information…: the world's name, seed, sea level, spawn and
/// blocks, the map's size, memory and file. Returns true when a world
/// setting that affects the map changed. `palettes`: the block palettes to make the map's terrains of; `edit` is
/// set when their window is asked for.
pub fn world_info(ui: &mut Ui, doc: &mut Document, cache: (usize, usize, usize), palettes: &[massif_core::materials::Palette], edit: &mut bool) -> bool {
    let pal = Palette::of(ui);
    let mut affects_map = false;
    let (bottom, top) = (doc.dimension().min_y, doc.dimension().max_y);
    section(ui, Icon::Globe, tr!("World"));
    ui.add_space(INFO_TITLE_GAP);
    let mut picked = None;
    crate::widgets::well(ui, |ui| {
        let meta = &mut doc.world.meta;
        let mut changed = false;
        crate::widgets::row(ui, tr!("Name"), |ui| {
            // Sized whole, margins included, so that it ends where the
            // other rows' controls end.
            let size = vec2((ui.available_width() * 0.62).min(170.0), ui.spacing().interact_size.y);
            changed |= ui.add_sized(size, egui::TextEdit::singleline(&mut meta.name)).changed();
        });
        crate::widgets::row(ui, tr!("Seed"), |ui| {
            changed |= crate::widgets::drag(ui, egui::DragValue::new(&mut meta.seed)).changed();
        });
        crate::widgets::row(ui, tr!("Sea level"), |ui| {
            if crate::widgets::drag(ui, egui::DragValue::new(&mut meta.sea_level).range(bottom..=top - 1)).changed() {
                changed = true;
                affects_map = true;
            }
        });
        // Right to left: z, then x before it; in a narrow panel, under
        // their name.
        let mut spawn = |ui: &mut Ui| {
            ui.spacing_mut().interact_size.x = 24.0;
            ui.spacing_mut().item_spacing.x = 3.0;
            ui.spacing_mut().button_padding.x = 3.0;
            for v in meta.spawn.iter_mut().rev() {
                changed |= crate::widgets::drag(ui, egui::DragValue::new(v)).changed();
            }
        };
        if ui.available_width() < 160.0 {
            crate::widgets::row(ui, tr!("Spawn"), |_| {});
            crate::widgets::row(ui, "", &mut spawn);
        } else {
            crate::widgets::row(ui, tr!("Spawn"), &mut spawn);
        }
        // WorldPainter's Cover steep terrain: the terrain painted down the
        // sides of cliffs rather than the rock under its top layers.
        crate::widgets::row(ui, tr!("Cover steep terrain"), |ui| {
            if crate::widgets::switch(ui, &mut meta.cover_steep)
                .on_hover_text(tr!("Cliffs and steep slopes show the terrain painted on them, down to the lowest column around, rather than the stone under its top layers (WorldPainter's option of the same name)."))
                .changed()
            {
                changed = true;
                affects_map = true;
            }
        });
        // What the built-in terrains are made of: changed, they are made
        // again of the other blocks, all over the map at once.
        crate::widgets::row(ui, tr!("Blocks"), |ui| {
            let now = meta.palette.clone();
            // As wide as the panel lets it, in a narrow one.
            let width = (ui.available_width() * 0.62).clamp(40.0, 170.0);
            match crate::palettes::choose(ui, "map palette", palettes, &now, width) {
                Some(crate::palettes::Picked::Use(p)) => picked = Some(p),
                Some(crate::palettes::Picked::Edit) => *edit = true,
                None => {}
            }
        });
        if changed {
            doc.mark_changed();
        }
    });
    if let Some(p) = picked {
        affects_map |= doc.set_palette(p);
    }
    ui.add_space(INFO_NOTE_GAP);
    hint(ui, tr!("What grass, soils, rock, sand, gravel and snow are made of. Another palette makes them again of its blocks across the whole map, in one step to undo."));

    // A row of a well: its name, its value at the right, cut with an
    // ellipsis (whole on hover) where the room ends.
    let value_row = |ui: &mut Ui, name: &str, value: &str, weak: bool| {
        crate::widgets::row(ui, name, |ui| {
            let text = RichText::new(value).size(12.5);
            let room = (ui.available_width() * 0.7).max(40.0);
            ui.set_max_width(room);
            ui.add(egui::Label::new(if weak { text.color(pal.weak) } else { text }).truncate());
        });
    };

    ui.add_space(INFO_SECTION_GAP);
    section(ui, Icon::Map, tr!("Map"));
    ui.add_space(INFO_TITLE_GAP);
    let dim = doc.dimension();
    crate::widgets::well(ui, |ui| {
        match dim.bounds() {
            Some((lo, hi)) => {
                let (w, d) = (hi.x - lo.x + 1, hi.z - lo.z + 1);
                value_row(ui, tr!("Size"), &tr!("{value} × {value2} blocks ({w} × {d} tiles)", value = w * 128, value2 = d * 128, w, d), false);
                value_row(ui, tr!("Area"), &format!("x {} … {}, z {} … {}", lo.x * 128, (hi.x + 1) * 128 - 1, lo.z * 128, (hi.z + 1) * 128 - 1), true);
            }
            None => value_row(ui, tr!("Size"), tr!("Empty"), true),
        }
        value_row(ui, tr!("Build height"), &format!("{} … {}", dim.min_y, dim.max_y - 1), false);
    });

    ui.add_space(INFO_SECTION_GAP);
    section(ui, Icon::Activity, tr!("Memory"));
    ui.add_space(INFO_TITLE_GAP);
    let (mut hot, mut cold) = (0, 0);
    crate::widgets::well(ui, |ui| {
        for level in &doc.dimension().levels {
            let s = level.stats();
            hot += s.hot_bytes;
            cold += s.cold_bytes;
            value_row(ui, &level.name, &tr!("{tiles} tiles, {hot_tiles} hot", tiles = s.tiles, hot_tiles = s.hot_tiles), true);
        }
        value_row(ui, tr!("Decoded"), &human(hot as u64), false);
        value_row(ui, tr!("Compressed"), &human(cold as u64), false);
        value_row(ui, tr!("Map cache"), &tr!("{value} textures, {value2} grids, {value3} summaries", value = cache.0, value2 = cache.1, value3 = cache.2), true);
    });

    ui.add_space(INFO_SECTION_GAP);
    section(ui, Icon::Save, tr!("File"));
    ui.add_space(INFO_TITLE_GAP);
    crate::widgets::well(ui, |ui| match &doc.path {
        Some(p) => {
            let path = p.display().to_string();
            crate::widgets::row(ui, tr!("Saved as"), |ui| {
                ui.set_max_width((ui.available_width() * 0.7).max(40.0));
                ui.add(egui::Label::new(RichText::new(&path).size(11.5).color(pal.weak)).truncate()).on_hover_text(&path);
            });
            if doc.is_modified() {
                value_row(ui, tr!("Changes"), tr!("Unsaved changes"), false);
            }
        }
        None => value_row(ui, tr!("Saved as"), tr!("Not saved yet"), true),
    });
    affects_map
}

pub fn human(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "KiB", "MiB", "GiB"];
    let mut v = bytes as f64;
    let mut unit = 0;
    while v >= 1024.0 && unit + 1 < UNITS.len() {
        v /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{v:.1} {}", UNITS[unit])
    }
}

// ------------------------------------------------------------ empty area --

/// The page of an empty area: what it can show, as the menu of an area's
/// header offers it, centred. `shown` are the editors on screen.
pub fn empty_area(ui: &mut Ui, shown: &HashSet<EditorKind>, developer: bool) -> Option<EditorKind> {
    let columns = crate::picker::columns_for(ui.available_width() - 24.0);
    let width = crate::picker::width(columns);
    ui.add_space((ui.available_height() * 0.16).max(12.0));
    ui.vertical_centered(|ui| {
        ui.label(RichText::new(tr!("What should this area show?")).bold().size(15.0));
    });
    ui.add_space(14.0);
    let margin = ((ui.available_width() - width) / 2.0).max(0.0);
    ui.horizontal_top(|ui| {
        ui.add_space(margin);
        ui.vertical(|ui| crate::picker::page(ui, None, shown, developer, columns)).inner
    })
    .inner
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The Noise blocks in a narrow panel: every row's share is as wide as
    /// the others', and each bin stays inside the panel, whatever the
    /// names. Rendered with MASSIF_SNAPSHOT_DIR.
    #[test]
    fn noise_block_rows_keep_their_columns() {
        use egui_kittest::kittest::Queryable;
        struct S {
            tools: ToolState,
            doc: Document,
            blocks: BlockLibrary,
        }
        let world = massif_core::generate::generate(&massif_core::generate::GenParams { tiles_x: 1, tiles_z: 1, ..Default::default() });
        let mut tools = ToolState::default();
        tools.pattern.terrains = vec![("Grass".into(), 2.0), ("Mossy cobblestone".into(), 1.0), ("A name far too long for the panel".into(), 1.0), ("Sand".into(), 0.5)];
        let state = S { tools, doc: Document::new(world, None, 1), blocks: BlockLibrary::default() };
        let mut h = egui_kittest::Harness::builder().with_size(vec2(230.0, 900.0)).with_accessibility_check(false).wgpu().build_ui_state(
            |ui, s: &mut S| {
                crate::theme::install(ui.ctx());
                egui::Frame::new().fill(crate::theme::Palette::of(ui).panel).inner_margin(8).show(ui, |ui| pattern_settings(ui, &mut s.tools, &mut s.doc, &mut s.blocks));
            },
            state,
        );
        h.run_steps(3);
        if let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(std::path::PathBuf::from) {
            h.render().unwrap().save(dir.join("noise-blocks-narrow.png")).unwrap();
        }
        let bins: Vec<egui::Rect> = h.query_all_by_label("Take it out").map(|n| n.rect()).collect();
        assert_eq!(bins.len(), 4);
        for b in &bins {
            assert!(b.right() <= 231.5, "a bin out of the window: {b:?}");
            assert!((b.left() - bins[0].left()).abs() < 0.5, "bins not in one column: {bins:?}");
        }
    }

    /// Saving a Noise preset: the name field takes typing as soon as the
    /// menu opens, Enter saves it, Escape leaves without saving. Rendered
    /// with MASSIF_SNAPSHOT_DIR.
    #[test]
    fn a_noise_preset_is_named_as_soon_as_asked() {
        use egui::Key;
        use egui_kittest::kittest::Queryable;
        let mut h = egui_kittest::Harness::builder().with_size(vec2(320.0, 260.0)).with_accessibility_check(false).build_ui_state(
            |ui, ps: &mut crate::tools::PatternSettings| {
                crate::theme::install(ui.ctx());
                pattern_presets(ui, ps);
            },
            crate::tools::PatternSettings::default(),
        );
        h.run_steps(2);
        let saved = h.state().saved.len();
        let save = theme::glyph(Icon::Save).to_string();
        h.get_by_label(&save).click();
        h.run_steps(2);
        // Typed at once, the pointer left where it clicked.
        h.get_by_role(egui::accesskit::Role::TextInput).type_text("Dunes");
        h.run_steps(1);
        h.key_press(Key::Enter);
        h.run_steps(2);
        assert_eq!(h.state().saved.len(), saved + 1);
        assert!(h.state().saved.iter().any(|p| p.name == "Dunes"));
        assert!(h.query_by_role(egui::accesskit::Role::TextInput).is_none(), "the menu closed");
        // Escape leaves it without saving.
        h.get_by_label(&save).click();
        h.run_steps(2);
        h.get_by_role(egui::accesskit::Role::TextInput).type_text("Ridges");
        h.run_steps(1);
        h.key_press(Key::Escape);
        h.run_steps(2);
        assert!(!h.state().saved.iter().any(|p| p.name.contains("Ridges")));
        assert!(h.query_by_role(egui::accesskit::Role::TextInput).is_none(), "the menu closed");
        if let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(std::path::PathBuf::from) {
            for dark in [true, false] {
                let mut h = egui_kittest::Harness::builder().with_size(vec2(320.0, 200.0)).with_pixels_per_point(2.0).with_accessibility_check(false).wgpu().build_ui_state(
                    move |ui, ps: &mut crate::tools::PatternSettings| {
                        ui.ctx().set_theme(if dark { egui::Theme::Dark } else { egui::Theme::Light });
                        crate::theme::install(ui.ctx());
                        let pal = crate::theme::Palette::of(ui);
                        egui::Frame::new().fill(pal.panel).inner_margin(12).show(ui, |ui| pattern_presets(ui, ps));
                    },
                    crate::tools::PatternSettings::default(),
                );
                h.run_steps(2);
                h.get_by_label(&theme::glyph(Icon::Save).to_string()).click();
                h.run_steps(2);
                h.get_by_role(egui::accesskit::Role::TextInput).type_text("Dunes");
                h.run_steps(2);
                h.render().unwrap().save(dir.join(format!("noise-preset-name-{}.png", if dark { "dark" } else { "light" }))).unwrap();
            }
        }
    }

    /// A terrain dragged onto another is put before or after it, by the
    /// half it is let go on, into that terrain's category; a terrain's menu
    /// sets its map colour and Auto gives it back its own. Rendered with
    /// MASSIF_SNAPSHOT_DIR.
    #[test]
    fn terrains_are_sorted_by_dragging_and_coloured() {
        use egui_kittest::kittest::Queryable;
        struct S {
            tools: ToolState,
            reg: Registry,
            blocks: BlockLibrary,
        }
        let draw = |ui: &mut Ui, s: &mut S| {
            crate::theme::install(ui.ctx());
            let (mut solo, mut search) = (false, String::new());
            terrain_panel(ui, &mut s.tools, &mut s.reg, &mut solo, &mut search, &mut s.blocks);
            // As the window does, one step to undo there.
            if let Some((t, target, after)) = s.tools.place_terrain.take() {
                s.reg.place_terrain(t, target, after);
            }
        };
        let reg = Registry::vanilla();
        let (sand, grass) = (reg.terrain_by_name("Sand").unwrap().0, reg.terrain_by_name("Grass").unwrap().0);
        // The terrain in hand, named under the lists: none of those dragged.
        let last = reg.terrains.iter().rposition(|t| !["Grass", "Sand"].contains(&t.name.as_str())).unwrap() as u16;
        let mut h = egui_kittest::Harness::builder().with_size(vec2(320.0, 1600.0)).build_ui_state(draw, S { tools: ToolState { terrain: last, ..ToolState::default() }, reg, blocks: BlockLibrary::default() });
        h.run_steps(2);
        let at = |reg: &Registry, t: u16| reg.terrains_in_order().iter().position(|&o| o == t).unwrap();
        let drag = |h: &mut egui_kittest::Harness<S>, from: &str, to: &str, dx: f32| {
            let from = h.get_by_label(from).rect().center();
            let to = h.get_by_label(to).rect().center() + vec2(dx, 0.0);
            h.drag_at(from);
            h.run_steps(1);
            h.hover_at(from + vec2(0.0, -6.0));
            h.run_steps(1);
            h.hover_at(to);
            h.run_steps(1);
            h.drop_at(to);
            h.run_steps(2);
        };
        // Onto Grass's left half: just before it, in its category.
        drag(&mut h, "Sand", "Grass", -8.0);
        let reg = &h.state().reg;
        assert_eq!(at(reg, sand) + 1, at(reg, grass));
        assert_eq!(reg.terrains[sand as usize].group, reg.terrains[grass as usize].group);
        // Onto its right half: just after it, and the tiles drawn so.
        drag(&mut h, "Sand", "Grass", 8.0);
        let reg = &h.state().reg;
        assert_eq!(at(reg, grass) + 1, at(reg, sand));
        assert!(h.get_by_label("Grass").rect().left() < h.get_by_label("Sand").rect().left());
        // The colour: none set, no Auto; set, Auto takes it back.
        let own = h.state().reg.terrains[grass as usize].color;
        h.get_by_label("Grass").click_secondary();
        h.run_steps(2);
        h.get_by_label("Map colour");
        assert!(h.query_by_label("Auto").is_none());
        h.key_press(egui::Key::Escape);
        h.run_steps(2);
        h.state_mut().reg.set_terrain_color(grass, Some([200, 30, 30]));
        h.get_by_label("Grass").click_secondary();
        h.run_steps(2);
        if let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(std::path::PathBuf::from) {
            let s = h.state_mut();
            let mut r = egui_kittest::Harness::builder().with_size(vec2(320.0, 700.0)).with_pixels_per_point(2.0).with_accessibility_check(false).wgpu().build_ui_state(draw, S { tools: ToolState { terrain: last, ..ToolState::default() }, reg: s.reg.clone(), blocks: BlockLibrary::default() });
            r.run_steps(2);
            r.get_by_label("Grass").click_secondary();
            r.run_steps(3);
            r.render().unwrap().save(dir.join("terrain-sort-colour.png")).unwrap();
        }
        h.get_by_label("Auto").click();
        h.run_steps(2);
        assert_eq!(h.state().reg.terrains[grass as usize].color, own);
        assert!(!h.state().reg.terrain_color_set(grass));
        assert!(h.state().tools.terrain_recoloured);
    }

    /// Info at a narrow panel's width: the Blocks menu, opened, and its
    /// help stay inside the panel, the mod's palette offered beside the
    /// game's (rendered with MASSIF_SNAPSHOT_DIR).
    /// The Terrain panel's categories are the user's: a terrain dragged
    /// onto another category joins it, its menu hides it (listed under
    /// Hidden, shown again from there) or moves it to a new category, named
    /// at once; a category folds, moves up, and is deleted into Other.
    /// Rendered with MASSIF_SNAPSHOT_DIR.
    #[test]
    fn terrain_categories_are_sorted_by_hand() {
        use egui_kittest::kittest::Queryable;
        struct S {
            tools: ToolState,
            reg: Registry,
            blocks: BlockLibrary,
            edited: bool,
        }
        let reg = Registry::vanilla();
        let groups = reg.terrain_group_names();
        let sand = reg.terrain_by_name("Sand").unwrap().0 as usize;
        let grass = reg.terrain_by_name("Grass").unwrap().0 as usize;
        // The terrain in hand, named under the lists: none of those clicked.
        let last = reg.terrains.iter().rposition(|t| !["Grass", "Sand"].contains(&t.name.as_str())).unwrap() as u16;
        let mut h = egui_kittest::Harness::builder().with_size(vec2(320.0, 1600.0)).build_ui_state(
            |ui, s: &mut S| {
                crate::theme::install(ui.ctx());
                let (mut solo, mut search) = (false, String::new());
                s.edited |= terrain_panel(ui, &mut s.tools, &mut s.reg, &mut solo, &mut search, &mut s.blocks).1;
                // As the window does: one step to undo, the map changed.
                if let Some((t, target, after)) = s.tools.place_terrain.take() {
                    s.reg.place_terrain(t, target, after);
                    s.edited = true;
                }
            },
            S { tools: ToolState { terrain: last, ..ToolState::default() }, reg, blocks: BlockLibrary::default(), edited: false },
        );
        h.run_steps(2);
        // Sand dragged onto Grass's category.
        let target = h.state().reg.terrains[grass].group.clone();
        assert_ne!(h.state().reg.terrains[sand].group, target);
        let from = h.get_by_label("Sand").rect().center();
        let to = h.get_by_label("Grass").rect().center();
        h.drag_at(from);
        h.run_steps(1);
        h.hover_at(from + vec2(0.0, -6.0));
        h.run_steps(1);
        h.hover_at(to);
        h.run_steps(1);
        h.drop_at(to);
        h.run_steps(3);
        assert_eq!(h.state().reg.terrains[sand].group, target);
        assert!(h.state().edited, "saved with the map");
        // Hidden from the list, then shown again.
        h.get_by_label("Sand").click_secondary();
        h.run_steps(2);
        h.get_by_label_contains("Hide from the list").click();
        h.run_steps(2);
        assert_eq!(h.state().reg.hidden_terrains, [sand as u16]);
        h.get_by_label("Hidden").click();
        h.run_steps(2);
        h.get_by_label("Sand").click_secondary();
        h.run_steps(2);
        h.get_by_label_contains("Show in the list").click();
        h.run_steps(2);
        assert!(h.state().reg.hidden_terrains.is_empty());
        // Into a new category, named at once.
        let s = h.state_mut();
        s.reg.move_terrain(sand as u16, "Beaches");
        assert_eq!(s.reg.terrain_group_names().last().map(String::as_str), Some("Beaches"));
        h.run_steps(2);
        h.get_by_label("Beaches").click();
        h.run_steps(2);
        assert!(h.query_by_label("Sand").is_none(), "folded");
        h.get_by_label("Beaches").click();
        h.run_steps(2);
        h.get_by_label("Sand");
        // Up the list, then deleted: Sand goes to Other.
        let s = h.state_mut();
        let n = s.reg.terrain_group_names().len();
        s.reg.move_terrain_group("Beaches", true);
        assert_eq!(s.reg.terrain_group_names()[n - 2], "Beaches");
        s.reg.delete_terrain_group("Beaches", "Other");
        assert_eq!(s.reg.terrains[sand].group, "Other");
        assert_eq!(groups.len() + 1, s.reg.terrain_group_names().len(), "Other added");
        if let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(std::path::PathBuf::from) {
            for dark in [true, false] {
                let mut reg = Registry::vanilla();
                reg.move_terrain(sand as u16, "Beaches");
                reg.hide_terrain(grass as u16, true);
                let mut h = egui_kittest::Harness::builder().with_size(vec2(320.0, 900.0)).with_pixels_per_point(2.0).with_accessibility_check(false).wgpu().build_ui_state(
                    move |ui, s: &mut S| {
                        ui.ctx().set_theme(if dark { egui::Theme::Dark } else { egui::Theme::Light });
                        crate::theme::install(ui.ctx());
                        let pal = crate::theme::Palette::of(ui);
                        egui::Frame::new().fill(pal.panel).inner_margin(12).show(ui, |ui| {
                            let (mut solo, mut search) = (false, String::new());
                            terrain_panel(ui, &mut s.tools, &mut s.reg, &mut solo, &mut search, &mut s.blocks);
                        });
                    },
                    S { tools: ToolState::default(), reg, blocks: BlockLibrary::default(), edited: false },
                );
                h.run_steps(2);
                h.get_by_label("Hidden").click();
                h.run_steps(2);
                h.render().unwrap().save(dir.join(format!("terrain-categories-{}.png", if dark { "dark" } else { "light" }))).unwrap();
            }
        }
    }

    /// The Terrain panel offers the mods' blocks that make ground under the
    /// map's terrains, by mod and category, folded; a click makes one a
    /// terrain of the map in its category and paints with it, and it is
    /// listed among the terrains from then on; Every block shows the rest
    /// (a table, glass), and a search finds any block. Rendered with
    /// MASSIF_SNAPSHOT_DIR.
    #[test]
    fn the_mods_ground_blocks_are_offered_in_terrain() {
        use egui_kittest::kittest::Queryable;
        use massif_assets::{Block, Category, Tint};
        struct S {
            tools: ToolState,
            reg: Registry,
            blocks: BlockLibrary,
            search: String,
        }
        let block = |id: &str, name: &str, full: bool, translucent: bool, category: Category, color: [u8; 3]| Block { id: id.into(), name: name.into(), top: Some("block/x".into()), side: None, bottom: None, overlay: None, top_tint: Tint::None, side_tint: Tint::None, full_cube: full, translucent, tall: false, color, side_color: color, category, properties: Vec::new() };
        let mut list = vec![
            block("conquest:limestone", "Limestone", true, false, Category::Stone, [200, 196, 180]),
            block("conquest:loamy_dirt", "Loamy Dirt", true, false, Category::Natural, [110, 80, 60]),
            block("conquest:oak_table", "Oak Table", true, false, Category::Wood, [150, 110, 70]),
            block("conquest:stained_glass", "Stained Glass", true, true, Category::Colored, [180, 200, 220]),
        ];
        list.sort_by(|a, b| a.id.cmp(&b.id));
        let mods = vec![massif_assets::ModInfo { name: "Conquest Reforged".to_owned(), namespaces: vec!["conquest".to_owned()], kind: massif_assets::SourceKind::Mod, blocks: 4, ..Default::default() }];
        let cat = massif_assets::Catalogue { version: "1.20.1".into(), source: std::path::PathBuf::new(), blocks: list, textures: Default::default(), mods, skipped: Vec::new(), definitions: Default::default(), registered: Default::default(), biomes: Vec::new(), colors: Default::default(), connected: Default::default(), stonecutting: Vec::new(), state_properties: Default::default() };
        let mut lib = BlockLibrary::default();
        lib.catalogue = Some(std::sync::Arc::new(cat));
        let draw = |ui: &mut Ui, s: &mut S| {
            crate::theme::install(ui.ctx());
            let mut solo = false;
            egui::ScrollArea::vertical().show(ui, |ui| {
                terrain_panel(ui, &mut s.tools, &mut s.reg, &mut solo, &mut s.search, &mut s.blocks);
            });
        };
        let mut h = egui_kittest::Harness::builder().with_size(vec2(320.0, 2400.0)).build_ui_state(draw, S { tools: ToolState { terrain: 1, ..ToolState::default() }, reg: Registry::vanilla(), blocks: lib, search: String::new() });
        h.run_steps(2);
        assert!(h.query_by_label("Limestone").is_none(), "folded at first");
        h.get_by_label("Conquest Reforged · Stone").click();
        h.run_steps(2);
        h.get_by_label("Limestone").click();
        h.run_steps(2);
        let s = h.state();
        let t = s.reg.terrains.iter().position(|t| t.name == "Limestone").expect("a terrain of the map") as u16;
        assert_eq!((s.tools.tool, s.tools.terrain), (Tool::PaintTerrain, t));
        assert_eq!(s.reg.terrains[t as usize].group, "Conquest Reforged · Stone");
        assert_eq!(h.query_all_by_label("Conquest Reforged · Stone").count(), 1, "its category among the terrains, no more a group of blocks to make terrains of");
        // The table and the glass are not ground: shown with Every block.
        assert!(h.query_by_label("Conquest Reforged · Wood").is_none() && h.query_by_label("Oak Table").is_none());
        h.get_by_label("Every block").click();
        h.run_steps(2);
        h.get_by_label("Conquest Reforged · Wood").click();
        h.run_steps(2);
        h.get_by_label("Oak Table");
        h.get_by_label("Every block").click();
        h.run_steps(2);
        // A search finds any block.
        h.state_mut().search = "glass".into();
        h.run_steps(2);
        h.get_by_label("Stained Glass");
        h.state_mut().search.clear();
        // A WorldPainter world's Imported terrain of a mod's block, sorted
        // into its block's category in one click.
        let s = h.state_mut();
        let dirt = s.reg.intern_block("conquest:loamy_dirt", [110, 80, 60]);
        s.reg.terrains.push(massif_core::registry::TerrainDef { name: "Custom 3".into(), group: "Imported".into(), color: [110, 80, 60], strata: vec![massif_core::registry::Stratum { blocks: vec![(dirt, 1)], depth: (3, 5), mix: Default::default() }], submerged_top: None, biome_hint: None });
        h.run_steps(2);
        h.get_by_label_contains("Sort 1 Imported terrain by mod and kind").click();
        h.run_steps(2);
        assert_eq!(h.state().reg.terrains.last().unwrap().group, "Conquest Reforged · Soil, sand and snow");
        let names = h.state().reg.terrain_group_names();
        assert!(!names.iter().any(|g| g == "Imported" || g == "Blocks"), "no empty category left: {names:?}");
        assert!(h.query_by_label_contains("Imported terrain").is_none(), "nothing left to sort");
        if let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(std::path::PathBuf::from) {
            h.state_mut().search.clear();
            let s = h.state_mut();
            let mut h = egui_kittest::Harness::builder().with_size(vec2(320.0, 1500.0)).with_pixels_per_point(2.0).with_accessibility_check(false).wgpu().build_ui_state(draw, S { tools: ToolState { terrain: 1, ..ToolState::default() }, reg: s.reg.clone(), blocks: std::mem::take(&mut s.blocks), search: String::new() });
            h.run_steps(2);
            h.get_by_label("Conquest Reforged · Soil, sand and snow").click();
            h.run_steps(3);
            h.render().unwrap().save(dir.join("terrain-mod-blocks.png")).unwrap();
        }
    }

    #[test]
    fn info_blocks_fit_a_narrow_panel() {
        use egui_kittest::kittest::Queryable;
        let world = massif_core::generate::generate(&massif_core::generate::GenParams { tiles_x: 2, tiles_z: 2, ..Default::default() });
        let palettes = massif_core::materials::Palette::offered(&["conquest"]);
        for width in [220.0, 300.0] {
            let doc = crate::doc::Document::new(world.clone(), None, 1);
            let palettes = palettes.clone();
            let mut h = egui_kittest::Harness::builder().with_size(egui::vec2(width, 520.0)).with_accessibility_check(false).build_ui_state(
                move |ui, doc: &mut crate::doc::Document| {
                    crate::theme::install(ui.ctx());
                    let pal = crate::theme::Palette::of(ui);
                    egui::Frame::new().fill(pal.panel).inner_margin(12).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        let mut edit = false;
                        world_info(ui, doc, (0, 0, 0), &palettes, &mut edit);
                    });
                },
                doc,
            );
            h.run_steps(2);
            h.get_by_value("Vanilla").click();
            h.run_steps(3);
            for node in [h.get_by_label("Conquest Reforged"), h.get_by_label("Edit palettes…"), h.get_by_label_contains("What grass, soils")] {
                let r = node.rect();
                assert!(r.right() <= width + 0.5, "{width}: {r:?}");
            }
            if let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(std::path::PathBuf::from) {
                h.render().unwrap().save(dir.join(format!("info-blocks-{width}.png"))).unwrap();
            }
        }
    }
    /// The instances' list with a modpack of 300 mods with blocks (1.12.2's
    /// file names), at a narrow panel's width: folded, opened, and searched;
    /// the frame time of the opened list measured (rendered with
    /// MASSIF_SNAPSHOT_DIR, at 1x and 2x).
    #[test]
    fn instance_list_of_a_big_modpack() {
        use egui_kittest::kittest::Queryable;
        use massif_assets::instance::{Instance, InstanceMod};
        let words = ["Actually", "Additions", "Applied", "Chance", "Cubes", "Chicken", "Chunks", "Colossal", "Chests", "Dark", "Utils", "Draconic", "Evolution", "Extra", "Flux", "Networks", "Growable", "Cells", "Forge", "Multipart"];
        let mut big = Instance { dir: "/instances/FTB Revelation".into(), name: "FTB Revelation".into(), minecraft: Some("1.12.2".into()), loader: Some("Forge".into()), ..Default::default() };
        for i in 0..300 {
            let name = format!("{}{}", words[i % words.len()], words[(i / words.len() + i + 1) % words.len()]);
            let jar = std::path::PathBuf::from(format!("/instances/FTB Revelation/mods/{name}-1.12.2-{}.{}.{}-universal.jar", i % 7, i % 13, i));
            let file = jar.file_name().unwrap().to_string_lossy().into_owned();
            big.mod_list.push(InstanceMod { name: massif_assets::jar_mod_name(&file), id: Some(name.to_lowercase()), jar: jar.clone(), namespaces: vec![name.to_lowercase()], blocks: 3 + i * 37 % 400 });
            big.mods.push(jar);
        }
        big.mod_list.push(InstanceMod { name: "Chisel".into(), id: Some("chisel".into()), jar: "/instances/FTB Revelation/mods/Chisel-MC1.12.2-1.0.2.45.jar".into(), namespaces: vec!["chisel".into()], blocks: 512 });
        big.mod_list.sort_by_cached_key(|m| m.name.to_lowercase());
        let conquest = Instance {
            dir: "/instances/Conquest Reforged".into(),
            name: "Conquest Reforged Modpack (Fabric)".into(),
            minecraft: Some("1.20.1".into()),
            loader: Some("Fabric".into()),
            mod_list: vec![InstanceMod { name: "Conquest Reforged".into(), id: Some("conquest".into()), jar: "/instances/Conquest Reforged/mods/ConquestReforged-fabric-1.20.1-1.4.1.4.jar".into(), namespaces: vec!["conquest".into()], blocks: 13_204 }],
            ..Default::default()
        };
        let litematica = Instance {
            dir: "/instances/Fabulously Optimized".into(),
            name: "Fabulously Optimized".into(),
            minecraft: Some("1.21.11".into()),
            loader: Some("Fabric".into()),
            mod_list: vec![InstanceMod { name: "Litematica".into(), id: Some("litematica".into()), jar: "/instances/Fabulously Optimized/mods/litematica-fabric-1.21.11-0.24.jar".into(), namespaces: vec!["litematica".into()], blocks: 1 }],
            ..Default::default()
        };
        let instances = vec![conquest, litematica, big];
        let dir = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(std::path::PathBuf::from);
        let ppps: &[f32] = if dir.is_some() { &[1.0, 2.0] } else { &[1.0] };
        for &ppp in ppps {
            let mut blocks = BlockLibrary::default();
            blocks.instances = instances.clone();
            let builder = egui_kittest::Harness::builder().with_size(egui::vec2(300.0, 620.0)).with_pixels_per_point(ppp).with_accessibility_check(false);
            let ui_fn = |ui: &mut Ui, blocks: &mut BlockLibrary| {
                crate::theme::install(ui.ctx());
                let pal = crate::theme::Palette::of(ui);
                egui::Frame::new().fill(pal.panel).inner_margin(12).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        let _ = instance_list(ui, blocks);
                    });
                });
            };
            let mut h = if dir.is_some() { builder.wgpu().build_ui_state(ui_fn, blocks) } else { builder.build_ui_state(ui_fn, blocks) };
            h.run_steps(3);
            let save = |h: &mut egui_kittest::Harness<'_, BlockLibrary>, name: &str| {
                if let Some(dir) = &dir {
                    h.render().unwrap().save(dir.join(format!("instances-{name}-{ppp}x.png"))).unwrap();
                }
            };
            // Folded: a row each, its Use within the panel.
            assert_eq!(h.query_all_by_label("Use").count(), 3);
            for b in h.query_all_by_label("Use") {
                assert!(b.rect().right() <= 300.0 + 0.5, "{:?}", b.rect());
            }
            assert!(h.query_by_label_contains("Chicken").is_none(), "folded");
            save(&mut h, "folded");
            // Opened: its mods one a line, by name, only those in view drawn.
            h.query_all_by_label("FTB Revelation").next().expect("its row").click();
            h.run_steps(3);
            assert!(h.query_all_by_label_contains("Actually ").next().is_some(), "opened, by name");
            assert!(h.query_all_by_label_contains("blocks").count() < 40, "only the rows in view");
            save(&mut h, "opened");
            if ppp == 1.0 {
                let mut best = std::time::Duration::MAX;
                for _ in 0..5 {
                    let started = std::time::Instant::now();
                    for _ in 0..20 {
                        h.step();
                    }
                    best = best.min(started.elapsed() / 20);
                }
                eprintln!("instances, a 300 mods modpack opened: {best:?} a frame");
                assert!(best < std::time::Duration::from_millis(16), "{best:?}");
            }
            // Searched: the instances whose mods match, opened on those.
            h.state_mut().instance_search = "chis".into();
            h.run_steps(3);
            assert_eq!(h.query_all_by_label("Use").count(), 1, "only the modpack with Chisel");
            assert!(h.query_all_by_label_contains("Chisel").next().is_some());
            save(&mut h, "search");
            h.state_mut().instance_search = "zzz".into();
            h.run_steps(3);
            assert!(h.query_by_label_contains("No instance or mod").is_some());
        }
    }

    use massif_core::generate::{GenParams, generate};

    /// What a noise settings panel holds while it is drawn.
    struct Noise {
        tools: ToolState,
        doc: Document,
        blocks: BlockLibrary,
    }

    /// The noise painter's settings, drawn offscreen in both themes, with
    /// the game's blocks when a game is installed. Needs a GPU: runs with
    /// MASSIF_SNAPSHOT_DIR.
    #[test]
    fn noise_settings_render() {
        let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(std::path::PathBuf::from) else {
            return;
        };
        let mut blocks = BlockLibrary::default();
        if let Some(jar) = massif_assets::find_jars().first() {
            blocks.catalogue = massif_assets::load(&jar.path, &jar.version).ok().map(std::sync::Arc::new);
        }
        let world = generate(&GenParams { tiles_x: 2, tiles_z: 2, ..GenParams::default() });
        let mut tools = ToolState::default();
        tools.select(Tool::PaintTerrain);
        tools.pattern.on = true;
        let state = Noise { tools, doc: Document::new(world, None, 1), blocks };
        for dark in [true, false] {
            let mut h = egui_kittest::Harness::builder()
                .with_size(vec2(340.0, 1180.0))
                .with_pixels_per_point(2.0)
                .with_accessibility_check(false)
                .wgpu()
                .build_ui_state(
                    move |ui, s: &mut Noise| {
                        theme::install(ui.ctx());
                        ui.ctx().set_theme(if dark { egui::Theme::Dark } else { egui::Theme::Light });
                        let pal = Palette::of(ui);
                        egui::Frame::new().fill(pal.panel).inner_margin(12).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            tool_settings(ui, &mut s.tools, &mut s.doc, &mut s.blocks);
                        });
                    },
                    Noise {
                        tools: state.tools.clone(),
                        doc: Document::new(state.doc.world.clone(), None, 1),
                        blocks: {
                            let mut b = BlockLibrary::default();
                            b.catalogue = state.blocks.catalogue.clone();
                            b
                        },
                    },
                );
            h.run_steps(4);
            let name = if dark { "noise-settings-dark.png" } else { "noise-settings-light.png" };
            h.render().unwrap().save(dir.join(name)).unwrap();
            if dark {
                // The list to add a block from, searched.
                use egui_kittest::kittest::Queryable;
                h.get_by_label_contains("Add a block").click();
                h.run_steps(3);
                h.get_by_role(egui::accesskit::Role::TextInput).type_text("dirt");
                h.run_steps(4);
                h.render().unwrap().save(dir.join("noise-picker.png")).unwrap();
            }
        }
    }

    /// The pockets' settings, drawn offscreen in both themes: two pocket
    /// layers, one picked, of gravel and andesite. Needs a GPU: runs with
    /// MASSIF_SNAPSHOT_DIR.
    #[test]
    fn pocket_settings_render() {
        let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(std::path::PathBuf::from) else {
            return;
        };
        let mut world = generate(&GenParams { tiles_x: 2, tiles_z: 2, ..GenParams::default() });
        let reg = &mut world.registry;
        let (gravel, andesite, clay) = (reg.intern_block("minecraft:gravel", [136, 126, 118]), reg.intern_block("minecraft:andesite", [136, 136, 136]), reg.intern_block("minecraft:clay", [160, 166, 179]));
        reg.add_pocket(massif_core::pockets::PocketDef::new("Clay lenses", [160, 166, 179], &[(clay, 1)], 0.08, 7.0, 30, 58));
        let gravel = reg.add_pocket(massif_core::pockets::PocketDef::new("Gravel and andesite", [136, 126, 118], &[(gravel, 3), (andesite, 1)], 0.2, 5.0, -40, 50));
        let mut tools = ToolState::default();
        tools.select(Tool::Pockets);
        tools.pocket_layer = gravel;
        for dark in [true, false] {
            let mut h = egui_kittest::Harness::builder()
                .with_size(vec2(340.0, 760.0))
                .with_pixels_per_point(2.0)
                .with_accessibility_check(false)
                .wgpu()
                .build_ui_state(
                    move |ui, s: &mut Noise| {
                        theme::install(ui.ctx());
                        ui.ctx().set_theme(if dark { egui::Theme::Dark } else { egui::Theme::Light });
                        let pal = Palette::of(ui);
                        egui::Frame::new().fill(pal.panel).inner_margin(12).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            tool_settings(ui, &mut s.tools, &mut s.doc, &mut s.blocks);
                        });
                    },
                    Noise { tools: tools.clone(), doc: Document::new(world.clone(), None, 1), blocks: BlockLibrary::default() },
                );
            h.run_steps(4);
            h.render().unwrap().save(dir.join(if dark { "pockets-settings-dark.png" } else { "pockets-settings-light.png" })).unwrap();
        }
    }

    /// New pockets makes a pocket layer of gravel, picks it to paint, and
    /// gives it a name of its own; its share is edited in the settings.
    #[test]
    fn new_pockets_are_made_and_picked() {
        use egui_kittest::kittest::Queryable;
        let world = generate(&GenParams { tiles_x: 1, tiles_z: 1, ..GenParams::default() });
        let mut tools = ToolState::default();
        tools.select(Tool::Pockets);
        let mut h = egui_kittest::Harness::builder().with_size(vec2(340.0, 900.0)).with_accessibility_check(false).build_ui_state(
            |ui, s: &mut Noise| {
                theme::install(ui.ctx());
                tool_settings(ui, &mut s.tools, &mut s.doc, &mut s.blocks);
            },
            Noise { tools, doc: Document::new(world, None, 1), blocks: BlockLibrary::default() },
        );
        h.run_steps(2);
        h.get_by_label_contains("New pockets").click();
        h.run_steps(3);
        h.get_by_label_contains("New pockets").click();
        h.run_steps(3);
        let s = h.state();
        let names: Vec<&str> = s.doc.world.registry.pockets.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, ["Pockets 1", "Pockets 2"]);
        assert_eq!(s.tools.pocket_layer, 2, "the new one is picked");
        let reg = &s.doc.world.registry;
        assert_eq!(reg.pockets[1].blocks.iter().map(|&(b, w)| (reg.block(b).state.as_str(), w)).collect::<Vec<_>>(), [("minecraft:gravel", 1)]);
    }

    /// A combined layer's settings, drawn offscreen in both themes: an oak
    /// forest's terrain, biome, cover, trees and size. Needs a GPU: runs
    /// with MASSIF_SNAPSHOT_DIR.
    #[test]
    fn combined_settings_render() {
        use massif_core::combined::{CombinedDef, Part};
        let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(std::path::PathBuf::from) else {
            return;
        };
        let mut world = generate(&GenParams { tiles_x: 2, tiles_z: 2, ..GenParams::default() });
        let reg = &mut world.registry;
        let oaks = reg.add_object_layer(massif_core::objects::ObjectLayerDef::new("Big oaks", &[], reg));
        let mut forest = CombinedDef::new("Oak forest", [74, 116, 52]);
        forest.set(Part::Terrain, Some((reg.terrain_by_name("Grass").unwrap().0, 1.0)));
        forest.set(Part::Biome, Some((reg.biome_by_id("minecraft:forest").unwrap().0, 1.0)));
        forest.set(Part::Cover, Some((reg.cover_by_name("Ferns").or(reg.cover_by_name("Grass")).unwrap(), 0.6)));
        forest.set(Part::Trees, Some((oaks, 1.0)));
        forest.set(Part::Size, Some((4, 0.5)));
        reg.add_combined(CombinedDef::new("Snowy sand", [230, 226, 200]));
        let n = reg.add_combined(forest);
        let mut tools = ToolState::default();
        tools.select(Tool::Combined);
        tools.combined = n;
        // Dark and light, then as narrow as Tool Settings in the window.
        for (dark, width) in [(true, 340.0), (false, 340.0), (true, 250.0)] {
            let mut h = egui_kittest::Harness::builder()
                .with_size(vec2(width, 640.0))
                .with_pixels_per_point(2.0)
                .with_accessibility_check(false)
                .wgpu()
                .build_ui_state(
                    move |ui, s: &mut Noise| {
                        theme::install(ui.ctx());
                        ui.ctx().set_theme(if dark { egui::Theme::Dark } else { egui::Theme::Light });
                        let pal = Palette::of(ui);
                        egui::Frame::new().fill(pal.panel).inner_margin(12).show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            tool_settings(ui, &mut s.tools, &mut s.doc, &mut s.blocks);
                        });
                    },
                    Noise { tools: tools.clone(), doc: Document::new(world.clone(), None, 1), blocks: BlockLibrary::default() },
                );
            h.run_steps(4);
            let name = match (dark, width < 300.0) {
                (_, true) => "combined-settings-narrow.png",
                (true, false) => "combined-settings-dark.png",
                (false, false) => "combined-settings-light.png",
            };
            h.render().unwrap().save(dir.join(name)).unwrap();
        }
    }

    /// New combined layer makes one that paints nothing yet, picks it, and
    /// names it apart from the others.
    #[test]
    fn new_combined_layers_are_made_and_picked() {
        use egui_kittest::kittest::Queryable;
        let world = generate(&GenParams { tiles_x: 1, tiles_z: 1, ..GenParams::default() });
        let mut tools = ToolState::default();
        tools.select(Tool::Combined);
        let mut h = egui_kittest::Harness::builder().with_size(vec2(340.0, 900.0)).with_accessibility_check(false).build_ui_state(
            |ui, s: &mut Noise| {
                theme::install(ui.ctx());
                tool_settings(ui, &mut s.tools, &mut s.doc, &mut s.blocks);
            },
            Noise { tools, doc: Document::new(world, None, 1), blocks: BlockLibrary::default() },
        );
        h.run_steps(2);
        for _ in 0..2 {
            h.get_by_label_contains("New combined layer").click();
            h.run_steps(3);
        }
        let s = h.state();
        let names: Vec<&str> = s.doc.world.registry.combined.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["Combined 1", "Combined 2"]);
        assert_eq!(s.tools.combined, 2, "the new one is picked");
        assert!(s.doc.world.registry.combined[1].parts.is_empty());
        h.get_by_label("Terrain");
        h.get_by_label("Pockets");
    }
}

