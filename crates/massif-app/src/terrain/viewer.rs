//! The viewer: the node viewed (or the active Map Output) lit as a render,
//! from above or in 3D, in clay or in its colours, a mask laid over the
//! relief it comes from; points and lines of the selected node edited on
//! it. Coarse first, then sharp.

use super::eval::Shown;
use super::panel::{Event, TerrainPanel};
use super::shade::Surface;
use super::sockets;
use crate::theme::{self, Icon, Palette};
use crate::widgets;
use egui::{Align2, Color32, CursorIcon, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Ui, pos2, vec2};
use massif_terrain::params::Value;
use massif_terrain::registry::{ParamKind, PortKind};

/// The bar of commands over the picture: [`INSET`] from the card's top,
/// as tall as a control, [`INSET`] over the picture, which is [`INSET`]
/// from the card's other edges.
const BAR_H: f32 = 2.0 * INSET + theme::CONTROL_H;
const INSET: f32 = 8.0;
/// The width the viewer's bar keeps on its right for Apply, Live and the
/// options.
const RIGHT_W: f32 = 276.0;

/// Where the picture goes in the viewer's card.
pub fn picture_rect(card: Rect) -> Rect {
    Rect::from_min_max(pos2(card.left() + INSET, card.top() + BAR_H), pos2(card.right() - INSET, card.bottom() - INSET))
}

pub fn ui(p: &mut TerrainPanel, ui: &mut Ui) {
    let pal = Palette::of(ui);
    // A height map saved: said once.
    if let Some(rx) = &p.heightmap {
        match rx.try_recv() {
            Ok(said) => {
                p.heightmap = None;
                let now = ui.input(|i| i.time);
                p.say(said.unwrap_or_else(|e| e), now);
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => ui.ctx().request_repaint_after(std::time::Duration::from_millis(100)),
            Err(std::sync::mpsc::TryRecvError::Disconnected) => p.heightmap = None,
        }
    }
    let card = ui.max_rect();
    // Docked, the area's header names it: the commands from the left.
    // The commands from the card's padding, or after its title: the same
    // gap between every two of them.
    let left = if p.docked {
        theme::PAD
    } else {
        let title = ui.painter().layout_no_wrap(t!("Viewer").to_owned(), egui::FontId::proportional(13.0), pal.text);
        ui.painter().galley(pos2(card.left() + theme::PAD, card.top() + BAR_H / 2.0 - title.size().y / 2.0), title.clone(), pal.text);
        theme::PAD + title.size().x + 2.0 * theme::PAD
    };
    let bar = Rect::from_min_max(pos2(card.left() + left, card.top() + INSET), pos2(card.right() - theme::PAD, card.top() + INSET + theme::CONTROL_H));
    let mut bar_ui = ui.new_child(egui::UiBuilder::new().max_rect(bar).layout(egui::Layout::left_to_right(egui::Align::Center)));
    bar_ui.spacing_mut().item_spacing.x = 8.0;
    controls(p, &mut bar_ui);
    let pic = picture_rect(card);
    p.look.back = { let c = pal.well(); [c.r(), c.g(), c.b()] };
    let painter = ui.painter_at(pic);
    // Its corners follow the card's, INSET inside them.
    painter.rect_filled(pic, theme::nested(theme::card_radius(ui.ctx()), INSET), pal.well());
    if p.look.three_d {
        three_d(p, ui, pic, &pal);
        return;
    }

    // 2D: the window over the terrain keeps the picture's shape.
    let aspect = pic.width() / pic.height().max(1.0);
    let (ax, az) = if aspect >= 1.0 { (aspect, 1.0) } else { (1.0, 1.0 / aspect) };
    let span = p.look.span;
    p.look.window = [p.look.center[0] - span * ax / 2.0, p.look.center[1] - span * az / 2.0, p.look.center[0] + span * ax / 2.0, p.look.center[1] + span * az / 2.0];

    let resp = ui.interact(pic, ui.scope_id().with("terrain viewer"), Sense::click_and_drag());
    let shift = ui.input(|i| i.modifiers.shift);
    let editing_points = !p.look.three_d && editable(p).is_some();
    if resp.dragged() && (shift || !editing_points || !ui.ctx().is_being_dragged(ui.scope_id().with("viewer point"))) {
        let d = resp.drag_delta();
        if shift {
            // The sun turned, as in the Render workspace.
            p.look.sun[0] = (p.look.sun[0] + d.x * 0.5).rem_euclid(360.0);
            p.look.sun[1] = (p.look.sun[1] - d.y * 0.25).clamp(4.0, 85.0);
        } else if p.look.three_d {
            p.look.yaw = (p.look.yaw - d.x * 0.4).rem_euclid(360.0);
            p.look.pitch = (p.look.pitch + d.y * 0.3).clamp(8.0, 85.0);
        } else if !ui.ctx().dragged_id().is_some_and(|i| i != resp.id) {
            let per = span / pic.height().min(pic.width()).max(1.0);
            p.look.center[0] -= d.x * per;
            p.look.center[1] -= d.y * per;
        }
    }
    if resp.hovered() {
        let scroll = ui.input(|i| i.smooth_scroll_delta.y + (i.zoom_delta() - 1.0) * 200.0);
        if scroll != 0.0 {
            let f = (-scroll * 0.002).exp();
            if p.look.three_d {
                p.look.distance = (p.look.distance * f).clamp(0.05, 4.0);
            } else {
                // Zoom around the pointer.
                if let Some(q) = resp.hover_pos() {
                    let w = p.look.window;
                    let at = [w[0] + (w[2] - w[0]) * (q.x - pic.left()) / pic.width(), w[1] + (w[3] - w[1]) * (q.y - pic.top()) / pic.height()];
                    let new = (span * f).clamp(0.02, 2.5);
                    let k = new / span;
                    p.look.center = [at[0] + (p.look.center[0] - at[0]) * k, at[1] + (p.look.center[1] - at[1]) * k];
                    p.look.span = new;
                }
            }
        }
        if shift {
            ui.ctx().set_cursor_icon(CursorIcon::Crosshair);
        } else if resp.dragged() {
            ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
        }
    }
    if resp.double_clicked() && !editing_points {
        p.look.center = [0.5, 0.5];
        p.look.span = 1.0;
    }

    match &p.viewer {
        Some((tex, picture)) => {
            // The picture as made (the viewer may have changed size since).
            let size = vec2(picture.size[0] as f32, picture.size[1] as f32);
            let scale = (pic.width() / size.x).min(pic.height() / size.y);
            let r = Rect::from_center_size(pic.center(), size * scale);
            // Made for another window (a zoom or a move since): drawn where
            // that part of the terrain now lies, until the new one comes.
            let (made, now) = (picture.window, p.look.window);
            let at = |m: f32, n0: f32, n1: f32, lo: f32, len: f32| lo + (m - n0) / (n1 - n0).max(1e-6) * len;
            let placed = Rect::from_min_max(pos2(at(made[0], now[0], now[2], r.left(), r.width()), at(made[1], now[1], now[3], r.top(), r.height())), pos2(at(made[2], now[0], now[2], r.left(), r.width()), at(made[3], now[1], now[3], r.top(), r.height())));
            let shown = placed.intersect(r);
            if shown.is_positive() {
                let uv = Rect::from_min_max(pos2((shown.left() - placed.left()) / placed.width(), (shown.top() - placed.top()) / placed.height()), pos2((shown.right() - placed.left()) / placed.width(), (shown.bottom() - placed.top()) / placed.height()));
                egui::Image::new((tex.id(), shown.size())).uv(uv).corner_radius(theme::nested(theme::card_radius(ui.ctx()), INSET)).paint_at(ui, shown);
            }
            // Over the bar at the picture's foot, as in 3D.
            let r = legend(ui, &painter, Rect::from_min_max(pic.min, pos2(pic.max.x, pic.max.y - 44.0)), picture, p.space.size);
            if let (Some(r), Some(_)) = (r, p.computing(ui.ctx())) {
                computing_chip(ui, &painter, r.right_center() + vec2(6.0, 0.0), Align2::LEFT_CENTER, 1.0);
            }
            if !picture.sharp {
                chip(&painter, pic.right_top() + vec2(-10.0, 46.0), Align2::RIGHT_TOP, t!("refining…"));
            }
        }
        None => {
            let text = if p.graph.nodes.is_empty() {
                t!("Add nodes to see the terrain they make.")
            } else if p.previews_idle() {
                t!("Connect a node to the Map Output's Height to see the terrain.")
            } else {
                t!("Computing…")
            };
            painter.text(pic.center(), Align2::CENTER_CENTER, text, FontId::proportional(13.0), pal.weak);
        }
    }
    points_overlay(p, ui, pic, &pal);
    sun_badge(p, ui, &painter, pic);
    quick_bar(p, ui, pic, &pal);
    foot_bar(p, ui, pic, &pal, false);
}

/// The view's settings, at hand on the picture's top right: relief, mask
/// opacity, resolution, and in 2D the contour lines. The sun's height is
/// on its badge, the background in the bar at the picture's foot.
fn quick_bar(p: &mut TerrainPanel, ui: &mut Ui, pic: Rect, pal: &Palette) {
    if pic.width() < 300.0 || pic.height() < 120.0 {
        return;
    }
    let wide = pic.width() >= 520.0;
    let bar = Rect::from_min_max(pos2(pic.left() + 48.0, pic.top() + 8.0), pos2(pic.right() - 8.0, pic.top() + 40.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(bar).layout(egui::Layout::right_to_left(egui::Align::Min)));
    egui::Frame::new().fill(pal.panel.gamma_multiply(0.94)).stroke(Stroke::new(1.0, pal.border)).corner_radius(theme::PILL).inner_margin(egui::Margin::symmetric(6, 3)).show(&mut child, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().interact_size.y = 22.0;
            ui.spacing_mut().item_spacing.x = 6.0;
            let w = if wide { 112.0 } else { 86.0 };
            // Laid from the right: read left to right, Relief first.
            if !p.look.three_d {
                let on = p.look.contours;
                let ink = if on { pal.accent } else { pal.weak };
                if ui.add(egui::Button::new(egui::RichText::new(theme::glyph(Icon::Ruler).to_string()).size(13.0).color(ink)).frame(false).min_size(vec2(22.0, 22.0))).on_hover_text(t!("Contour lines")).clicked() {
                    p.look.contours = !on;
                }
                // Arrows over a wind, when the node shown has one.
                let windy = p.viewer.as_ref().and_then(|v| p.graph.nodes.get(&v.1.what.node)).and_then(|n| massif_terrain::registry::spec(&n.kind)).is_some_and(|s| !s.is_output() && s.outputs.iter().any(|o| o.kind == massif_terrain::registry::PortKind::Vector));
                if windy {
                    let on = p.look.wind;
                    let ink = if on { pal.accent } else { pal.weak };
                    if ui.add(egui::Button::new(egui::RichText::new(theme::glyph(Icon::Wind).to_string()).size(13.0).color(ink)).frame(false).min_size(vec2(22.0, 22.0))).on_hover_text(t!("Wind arrows")).clicked() {
                        p.look.wind = !on;
                    }
                }
            }
            // Every level, those past this computer's memory greyed; one
            // finer than the terrain's size says what it makes instead.
            let size = p.space.size;
            let last = p.viewer.as_ref().filter(|v| v.1.sharp && v.1.made > 0).map(|v| (v.1.made, v.1.ms));
            let planes = p.viewer.as_ref().map_or(0, |v| v.1.sim_planes);
            let offered = offered(size, planes);
            let mut res = p.look.resolution;
            if res != 0 && !offered.iter().any(|(r, c)| *r == res && c.fits) {
                // Asked by a map made on a larger computer: the finest that
                // fits and does not make more.
                res = offered.iter().filter(|(r, c)| *r != 0 && c.fits && c.made <= made_at(res, size)).map(|(r, _)| *r).max().unwrap_or(0);
            }
            let label = |r: u32| if r == 0 { t!("Auto").to_owned() } else { samples_label(r) };
            // The resolution is made whatever the terrain's size in blocks.
            // Less is made only past 32 samples a block, or when this
            // computer's memory could not give it for this graph: then it
            // says what it makes, "32K → 16K", and its tooltip why.
            let picture = p.viewer.as_ref().map(|v| &v.1).filter(|v| v.sharp && v.made > 0 && v.asked == res);
            let made = picture.map_or(made_at(res, size), |v| v.made.min(made_at(res, size)));
            let (text, cw) = if res != 0 && made < res { (format!("{} → {}", label(res), samples_label(made)), if wide { 92.0 } else { 80.0 }) } else { (label(res), if wide { 64.0 } else { 52.0 }) };
            widgets::combo("terrain viewer quick resolution").width(cw).selected_text(text).show_ui(ui, |ui| {
                for (r, _) in &offered {
                    let c = cost(*r, size, planes, last);
                    ui.add_enabled_ui(c.fits, |ui| ui.selectable_value(&mut res, *r, label(*r))).response.on_hover_text(resolution_help(*r, size, &c)).on_disabled_hover_text(resolution_help(*r, size, &c));
                }
            })
            .response
            .on_hover_text({
                let mut help = resolution_help(res, size, &cost(res, size, planes, last));
                if res != 0 && made < made_at(res, size) {
                    help.push_str(&t!(". This graph's simulations need more memory than this computer can give at {asked}: made at {made}", asked = samples_label(res), made = samples_label(made)));
                }
                help
            });
            p.look.resolution = res;
            let mut mask = p.look.overlay as f64 * 100.0;
            if ui.add(widgets::Field::new(&mut mask, 0.0..=100.0).text(t!("Mask")).suffix(" %").max_decimals(0).width(w)).on_hover_text(t!("How strongly a mask viewed is laid over its relief")).changed() {
                p.look.overlay = (mask / 100.0) as f32;
            }
            let mut relief = p.look.relief as f64;
            if ui.add(widgets::Field::new(&mut relief, 0.25..=4.0).text(t!("Relief")).suffix("×").max_decimals(2).width(w)).on_hover_text(t!("How much steeper the relief is drawn")).changed() {
                p.look.relief = relief as f32;
            }
        });
    });
}

/// The sun's bearing, at the top left, and how to turn it.
fn sun_badge(p: &mut TerrainPanel, ui: &mut Ui, painter: &egui::Painter, pic: Rect) {
    let sun_at = pic.left_top() + vec2(22.0, 22.0);
    painter.circle(sun_at, 12.0, Color32::from_black_alpha(90), Stroke::NONE);
    let a = p.look.sun[0].to_radians();
    let reach = 9.0 * (1.0 - p.look.sun[1] / 100.0);
    let s = sun_at + vec2(a.sin(), -a.cos()) * reach;
    painter.circle_filled(s, 3.2, if p.view3d.render.studio { Color32::WHITE } else { Color32::from_rgb(255, 214, 120) });
    let sun_hit = ui.interact(Rect::from_center_size(sun_at, vec2(26.0, 26.0)), ui.scope_id().with("sun"), Sense::click());
    let sun_hit = sun_hit.on_hover_text(t!("Sun: {bearing}° bearing, {height}° high. Shift + drag on the picture turns it; click for its height.", bearing = format!("{:.0}", p.look.sun[0]), height = format!("{:.0}", p.look.sun[1])));
    egui::Popup::menu(&sun_hit).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| {
        widgets::well(ui, |ui| {
            // Sun: the light of a day at its height, its glow and its disc
            // in the sky and on the water. Studio: an even white light, no
            // sun to be seen.
            widgets::row(ui, t!("Light"), |ui| {
                let studio = p.view3d.render.studio;
                if let Some(k) = widgets::button_group(ui, "viewer light", &[t!("Sun"), t!("Studio")], &[!studio, studio]) {
                    p.view3d.render.studio = k == 1;
                }
            });
            if p.view3d.render.studio {
                widgets::row(ui, t!("Shadows"), |ui| {
                    widgets::switch(ui, &mut p.view3d.render.studio_shadows);
                });
                return;
            }
            widgets::row(ui, t!("Sun height"), |ui| {
                let mut v = p.look.sun[1] as f64;
                if ui.add(widgets::Field::new(&mut v, 4.0..=85.0).suffix("°").max_decimals(0).width(110.0)).changed() {
                    p.look.sun[1] = v as f32;
                    p.view3d.render.sun_elevation = v as f32;
                }
            });
        });
    });
}

/// The bar at the picture's foot: icons, their names on hover. In 3D the
/// render settings, clouds, sea, background, framing and saving; in 2D
/// the background alone.
fn foot_bar(p: &mut TerrainPanel, ui: &mut Ui, pic: Rect, pal: &Palette, three_d: bool) {
    let bar = Rect::from_min_max(pos2(pic.left() + 10.0, pic.bottom() - 40.0), pos2(pic.right() - 10.0, pic.bottom() - 8.0));
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(bar).layout(egui::Layout::left_to_right(egui::Align::Center)));
    egui::Frame::new().fill(pal.panel.gamma_multiply(0.94)).stroke(Stroke::new(1.0, pal.border)).corner_radius(theme::PILL).inner_margin(egui::Margin::symmetric(5, 4)).show(&mut child, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().interact_size.y = 22.0;
            ui.spacing_mut().item_spacing.x = 2.0;
            {
                let w = &mut ui.visuals_mut().widgets;
                w.inactive.weak_bg_fill = Color32::TRANSPARENT;
                for state in [&mut w.inactive, &mut w.hovered, &mut w.active] {
                    state.bg_stroke = Stroke::NONE;
                }
            }
            let icon = |i: Icon| egui::RichText::new(theme::glyph(i).to_string()).size(14.0);
            if three_d {
                ui.toggle_value(&mut p.render_open, icon(Icon::Sun)).on_hover_text(t!("Render: sun, clouds, haze, sea and exposure of the view"));
                ui.toggle_value(&mut p.view3d.render.clouds, icon(Icon::Cloud)).on_hover_text(t!("Clouds"));
                if p.space.has_sea() {
                    ui.toggle_value(&mut p.view3d.render.sea, icon(Icon::Waves)).on_hover_text(t!("Sea: water at the world's sea level ({sea_level})", sea_level = format!("{:.0}", p.space.sea_level)));
                }
            }
            let sky = p.look.sky;
            if ui.add(egui::Button::new(icon(if sky { Icon::CloudSun } else { Icon::Moon }))).on_hover_text(if sky { t!("Background: sky. Click for a plain dark background") } else { t!("Background: plain dark. Click for the sky") }).clicked() {
                p.look.sky = !sky;
            }
            if three_d && ui.button(icon(Icon::Focus)).on_hover_text(t!("Frame the relief")).clicked() {
                p.view3d.camera = Default::default();
            }
            // Saved at once, under a name of its own (Settings ▸ Export ▸
            // Quick exports), said by a message that goes by itself.
            let [w, h] = IMAGE_SIZE;
            let tip = if three_d { t!("Save the view as an image, at full quality ({w} × {h})", w = w, h = h) } else { t!("Save the picture as an image, at the resolution it was made").to_owned() };
            if ui.button(icon(Icon::Camera)).on_hover_text(tip).clicked() {
                quick_export(p);
            }
        });
    });
}

/// The viewer in 3D: the relief as the graph's viewport draws it (sky,
/// soft light, clouds, sea, sides), turned and lit with the pointer; its
/// render settings, clouds, sea, framing and saving at its foot.
fn three_d(p: &mut TerrainPanel, ui: &mut Ui, pic: Rect, pal: &Palette) {
    let painter = ui.painter_at(pic);
    // The viewer's look drives the view: its sun, its relief, its backdrop.
    let v = &mut p.view3d;
    v.render.sun_azimuth = p.look.sun[0];
    v.render.sun_elevation = p.look.sun[1];
    let auto = p.viewer3d.as_ref().map_or(1.0, |v| v.auto);
    v.render.exaggeration = auto * p.look.relief;
    v.sea_level = p.space.sea_level;
    v.backdrop = if p.look.sky { None } else { Some(BACKDROP) };
    v.sides = p.look.sides;
    if p.viewer3d.is_some() && v.has_data() {
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(pic).layout(egui::Layout::top_down(egui::Align::Min)));
        child.set_clip_rect(pic.intersect(ui.clip_rect()));
        v.ui_with(&mut child, p.gpu_view.as_ref());
        super::region::overlay_3d(p, ui, pic);
        super::place::overlay_3d(p, ui, pic);
    } else {
        let text = if p.graph.nodes.is_empty() {
            t!("Add nodes to see the terrain they make.")
        } else if p.previews_idle() {
            t!("Connect a node to the Map Output's Height to see the terrain.")
        } else {
            t!("Computing…")
        };
        painter.text(pic.center(), Align2::CENTER_CENTER, text, FontId::proportional(13.0), pal.weak);
    }
    // What the view turned is the viewer's.
    p.look.sun = [p.view3d.render.sun_azimuth, p.view3d.render.sun_elevation.clamp(4.0, 85.0)];
    if let Some(picture) = &p.viewer3d {
        let r = legend(ui, &painter, Rect::from_min_max(pic.min, pos2(pic.max.x, pic.max.y - 44.0)), picture, p.space.size);
        if let (Some(r), Some(_)) = (r, p.computing(ui.ctx())) {
            computing_chip(ui, &painter, r.right_center() + vec2(6.0, 0.0), Align2::LEFT_CENTER, 1.0);
        }
        if !picture.sharp {
            chip(&painter, pic.right_top() + vec2(-10.0, 46.0), Align2::RIGHT_TOP, t!("refining…"));
        }
    }
    sun_badge(p, ui, &painter, pic);
    quick_bar(p, ui, pic, pal);
    // The view's commands, at its foot, as in the graph's viewport.
    foot_bar(p, ui, pic, pal, true);
    if p.render_open {
        egui::Area::new(ui.scope_id().with("generator render settings")).order(egui::Order::Foreground).fixed_pos(pos2(pic.left() + 10.0, pic.top() + 44.0)).show(ui.ctx(), |ui| {
            egui::Frame::popup(ui.style()).inner_margin(egui::Margin::same(14)).show(ui, |ui| {
                ui.set_width(330.0);
                egui::ScrollArea::vertical().max_height((pic.height() - 100.0).max(160.0)).show(ui, |ui| {
                    p.view3d.settings_ui(ui);
                });
            });
        });
        p.look.sun = [p.view3d.render.sun_azimuth, p.view3d.render.sun_elevation.clamp(4.0, 85.0)];
        p.look.relief = (p.view3d.render.exaggeration / auto).clamp(0.25, 4.0);
    }
}

/// The 3D view's backdrop under Dark.
const BACKDROP: [u8; 3] = [20, 20, 21];
/// Pixels of an image of the 3D view saved.
const IMAGE_SIZE: [u32; 2] = [1920, 1080];

/// The view as shown saved as a PNG, with no dialog unless the settings
/// ask every time: in 2D the picture at the resolution it was made, in 3D
/// the view rendered at full quality ([`IMAGE_SIZE`]). Named after the map,
/// the node viewed and the moment; the message after it, which goes by
/// itself, shows the file in Finder. The camera button at the view's foot.
fn quick_export(p: &mut TerrainPanel) {
    let image = if p.look.three_d {
        if p.viewer3d.is_some() && p.view3d.has_data() { p.view3d.render_image(IMAGE_SIZE) } else { None }
    } else {
        p.viewer.as_ref().map(|(_, pic)| pic).filter(|pic| pic.relief.is_none() && pic.rgba.len() == pic.size[0] * pic.size[1] * 4).map(|pic| (pic.size[0] as u32, pic.size[1] as u32, pic.rgba.clone()))
    };
    let Some((w, h, rgba)) = image else {
        p.said = Some((t!("Nothing to export yet: the view is still being made").to_owned(), true));
        return;
    };
    let map = if p.script.title.is_empty() { t!("Terrain").to_owned() } else { p.script.title.clone() };
    let viewed = p.shown().map_or_else(
        || t!("Map").to_owned(),
        |s| {
            let id = s.node.rsplit(massif_terrain::lower::SEP).next().unwrap_or(&s.node).to_owned();
            p.shape(&id).map_or_else(|| id.clone(), |shape| super::canvas::node_title(p, &id, &shape))
        },
    );
    let m = crate::file_names::Moment::now();
    let stem = format!("{map} · {viewed} · {:04}-{:02}-{:02} {:02}-{:02}-{:02}", m.year, m.month, m.day, m.hour, m.minute, m.second);
    let path = match crate::file_names::quick_path(&stem, "png") {
        Ok(Some(path)) => path,
        Ok(None) => return,
        Err(e) => {
            p.said = Some((t!("The image could not be saved: {e}", e = e), true));
            return;
        }
    };
    let mut png = Vec::new();
    let encoded = image::write_buffer_with_format(&mut std::io::Cursor::new(&mut png), &rgba, w, h, image::ColorType::Rgba8, image::ImageFormat::Png);
    match encoded.map_err(|e| e.to_string()).and_then(|()| massif_core::atomic::write(&path, &png, true).map_err(|e| massif_core::atomic::describe(&e, &path))) {
        Ok(()) => {
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            p.said = Some((t!("Saved {name}", name = name), false));
            p.said_reveal = Some(path);
        }
        Err(e) => p.said = Some((t!("The image could not be saved: {e}", e = e), true)),
    }
}

fn chip(painter: &egui::Painter, at: Pos2, align: Align2, text: &str) {
    let g = painter.layout_no_wrap(text.to_owned(), FontId::proportional(11.0), Color32::WHITE);
    let r = align.anchor_size(at, g.size() + vec2(14.0, 6.0));
    painter.rect_filled(r, theme::PILL, Color32::from_black_alpha(150));
    painter.galley(r.min + vec2(7.0, 3.0), g, Color32::WHITE);
}

/// What the picture shows, its kind and range, at its bottom left.
/// "Computing…" in a pill at `at` (`z` the zoom), after a turning arc unless
/// reduced motion is on, which keeps it still.
pub fn computing_chip(ui: &Ui, painter: &egui::Painter, at: Pos2, align: Align2, z: f32) -> Rect {
    let still = theme::reduce_motion(ui.ctx());
    let g = painter.layout_no_wrap(t!("Computing…").to_owned(), FontId::proportional(11.0 * z), Color32::WHITE);
    let spin = if still { 0.0 } else { 14.0 * z };
    let r = align.anchor_size(at, g.size() + vec2(14.0 * z + spin, 6.0 * z));
    painter.rect_filled(r, theme::PILL, Color32::from_black_alpha(150));
    if !still {
        let c = r.left_center() + vec2(7.0 * z + 4.5 * z, 0.0);
        let start = ui.input(|i| i.time) as f32 * std::f32::consts::TAU;
        let points: Vec<Pos2> = (0..=16).map(|k| c + egui::Vec2::angled(start + k as f32 / 16.0 * 4.4) * 4.5 * z).collect();
        painter.add(egui::Shape::line(points, Stroke::new(1.5 * z, Color32::WHITE)));
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
    }
    painter.galley(r.min + vec2(7.0 * z + spin, 3.0 * z), g, Color32::WHITE);
    r
}

fn legend(_ui: &Ui, painter: &egui::Painter, pic: Rect, picture: &super::eval::Picture, side: u32) -> Option<Rect> {
    let kind = picture.kind?;
    let range = match kind {
        PortKind::Height => format!("{} · {}", sockets::kind_label(kind), super::props::height_range(picture.range, side)),
        PortKind::Mask => format!("{} · {:.2} – {:.2}", sockets::kind_label(kind), picture.range.0, picture.range.1),
        _ => sockets::kind_label(kind).to_owned(),
    };
    // The samples it was made at and those it shows, the simulations'
    // own when coarser: never more detail than was computed.
    let shown = super::eval::SHOWN_MAX;
    let made = if picture.made > shown {
        let at = if picture.relief.is_some() { t!("{made}, shown at {shown}", made = samples_label(picture.made), shown = samples_label(shown)) } else { t!("{made}, shown at {shown} unless zoomed in", made = samples_label(picture.made), shown = samples_label(shown)) };
        format!(" · {at} · {}", t!("simulations {sims}, refined", sims = samples_label(picture.sims)))
    } else if picture.made > 0 && picture.sims < picture.made {
        format!(" · {} · {}", samples_label(picture.made), t!("simulations {sims}", sims = samples_label(picture.sims)))
    } else if picture.made > 0 {
        format!(" · {}", samples_label(picture.made))
    } else {
        String::new()
    };
    let time = if picture.ms >= 10_000.0 { duration(picture.ms / 1000.0) } else { format!("{:.0} ms", picture.ms) };
    let text = format!("{range}{made} · {time}");
    let at = pic.left_bottom() + vec2(10.0, -10.0);
    let g = painter.layout_no_wrap(text, FontId::proportional(11.0), Color32::WHITE);
    let r = Align2::LEFT_BOTTOM.anchor_size(at, g.size() + vec2(26.0, 6.0));
    painter.rect_filled(r, theme::PILL, Color32::from_black_alpha(150));
    painter.circle_filled(r.left_center() + vec2(10.0, 0.0), 4.0, sockets::color(kind));
    painter.galley(r.min + vec2(19.0, 3.0), g, Color32::WHITE);
    let _ = StrokeKind::Inside;
    Some(r)
}

/// The viewer's resolutions: as its pixels need, or as many samples a
/// side; past 8K made by regions and shown at 8K.
pub const RESOLUTIONS: [u32; 7] = [0, 1024, 2048, 4096, 8192, 16384, 32768];

/// Terrain graphs may be larger in this window (Settings ▸ Experimental ▸
/// Larger terrain graphs, set by the app every frame): terrains up to
/// 131,072 blocks a side, which Apply makes window by window. The viewer
/// stays at 32K at most.
pub fn set_large_graphs(ctx: &egui::Context, on: bool) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique("large terrain graphs"), on));
}

pub fn large_graphs(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(egui::Id::unique("large terrain graphs"))).unwrap_or(false)
}

/// Samples a side resolution `r` makes over a terrain `size` blocks a
/// side: as asked, whatever the terrain's size in blocks (8K over 1,024
/// blocks is eight samples a block), down to 32 samples a block at most.
pub fn made_at(r: u32, size: u32) -> u32 {
    let space = massif_terrain::space::Space::new(size);
    space.samples(space.lod_for_fine(r.max(1)))
}

/// What a resolution costs on this computer.
pub struct Cost {
    /// Samples a side it makes.
    pub made: u32,
    /// Resident memory at most while it is made, in GB.
    pub gb: f64,
    /// Seconds, at the pace of the last sharp picture.
    pub seconds: Option<f64>,
    /// Its memory fits this computer's.
    pub fits: bool,
}

/// Resident memory at most, in GB, making `made` samples a side with
/// simulations holding `planes` planes in all (their outputs, a plane a
/// value). Measured with `viewer_by_regions` (MASSIF_PERF) at 1K, 2K and
/// 4K: Eroded Massif (six simulations, 24 planes) took 0.44, 1.43 and
/// 5.02 GB, a range, Erosion and SatMap (5 planes) 0.77 GB at 2K and 2.26
/// GB at 4K, about 75 bytes a sample and 9 a plane. Past 8K the
/// simulations still run whole at 8K, so it is that of 8K and a region.
pub fn memory_gb(made: u32, planes: usize) -> f64 {
    memory_gb_with(made, made, planes)
}

/// As [`memory_gb`], the simulations running whole at `sims` samples a
/// side, coarser than the picture when its memory asks for it.
pub fn memory_gb_with(made: u32, sims: u32, planes: usize) -> f64 {
    let n = made.min(super::eval::SHOWN_MAX) as f64;
    let s = sims.min(made).min(super::eval::SHOWN_MAX) as f64;
    let regions = if made > super::eval::SHOWN_MAX { REGIONS_GB } else { 0.0 };
    BASE_GB + (n * n * BYTES_A_SAMPLE + s * s * BYTES_A_PLANE * planes as f64) / 1e9 + regions
}

/// The samples a side the simulations run at under a picture of `made`:
/// as fine, halved down to 1,024 until this computer's memory holds both.
/// The picture keeps its samples, and so the detail of what is not
/// simulated (shapes, noise, the ground's colours).
pub fn sims_fitting(made: u32, planes: usize) -> u32 {
    let mut s = made.min(super::eval::SHOWN_MAX);
    while s > 1024 && memory_allowed().is_some_and(|most| memory_gb_with(made, s, planes) > most) {
        s /= 2;
    }
    s
}
const BASE_GB: f64 = 0.6;
const BYTES_A_SAMPLE: f64 = 80.0;
const BYTES_A_PLANE: f64 = 9.0;
/// One region's samples of five planes, twice, and the picture's sums.
const REGIONS_GB: f64 = 0.7;
/// How many times longer a sample takes past 8K, where each simulation
/// refines its result window by window, than at 8K, where it runs whole.
const REFINED_PACE: f64 = 4.0;

/// The memory the viewer may take: three quarters of this computer's,
/// the rest for the system and the other apps. Past it the system
/// swaps, freezes, and may stop.
pub fn memory_allowed() -> Option<f64> {
    crate::report::ram_bytes().map(|b| b as f64 / 1e9 * 0.75)
}

/// What resolution `r` costs over a terrain `size` blocks a side, with
/// simulations of `planes` planes, the last sharp picture having taken
/// `last` (samples a side, milliseconds).
pub fn cost(r: u32, size: u32, planes: usize, last: Option<(u32, f64)>) -> Cost {
    let made = made_at(r, size);
    let gb = memory_gb_with(made, sims_fitting(made, planes), planes);
    let shown = super::eval::SHOWN_MAX;
    let seconds = last.filter(|l| l.0 >= 256 && l.1 > 0.0).map(|(m0, ms)| {
        let pace = |m: u32| if m > shown { REFINED_PACE } else { 1.0 };
        ms / 1000.0 * (made as f64 / m0 as f64).powi(2) * pace(made) / pace(m0)
    });
    Cost { made, gb, seconds, fits: memory_allowed().is_none_or(|most| gb <= most) }
}

/// The resolutions offered over a terrain `size` blocks a side, each with
/// what it costs; those whose memory does not fit this computer are shown
/// greyed. Every level is made whatever the terrain's size.
pub fn offered(size: u32, planes: usize) -> Vec<(u32, Cost)> {
    RESOLUTIONS.into_iter().map(|r| (r, cost(r, size, planes, None))).collect()
}

/// Samples a block: "8", "2.5".
fn format_per(v: f64) -> String {
    if (v - v.round()).abs() < 0.05 { format!("{:.0}", v) } else { format!("{:.1}", v) }
}

/// "12 s", "4 min", "1.5 h".
fn duration(s: f64) -> String {
    if s < 90.0 {
        format!("{:.0} s", s.max(1.0))
    } else if s < 5400.0 {
        format!("{:.0} min", s / 60.0)
    } else {
        format!("{:.1} h", s / 3600.0)
    }
}

/// "8K", "16K", or the samples when not a whole number of K.
pub fn samples_label(n: u32) -> String {
    if n >= 1024 && n.is_multiple_of(1024) { format!("{}K", n / 1024) } else { n.to_string() }
}

/// What a resolution costs, said on the viewer's resolution: its samples,
/// memory and time, and past 8K how it is made and shown.
fn resolution_help(r: u32, size: u32, c: &Cost) -> String {
    if r == 0 {
        return t!("Samples a side the viewer's terrain is made with").to_owned();
    }
    let mut text = String::new();
    if c.made < r {
        text.push_str(&t!("{asked} asked · {made} made: the terrain is {size} blocks a side, and is made at 32 samples a block at most. ", asked = samples_label(r), made = samples_label(c.made), size = crate::home::thousands(size as i32)));
    } else if r > size {
        text.push_str(&t!("{per} samples a block over this terrain of {size} blocks: the same terrain, finer. ", per = format_per(r as f64 / size as f64), size = crate::home::thousands(size as i32)));
    }
    text.push_str(&t!("{n} samples a side: about {gb} GB of memory", n = c.made, gb = format!("{:.1}", c.gb)));
    if let Some(s) = c.seconds {
        text.push_str(&t!(", about {time} at the pace of the last picture", time = duration(s)));
    }
    if c.made > super::eval::SHOWN_MAX {
        let shown = super::eval::SHOWN_MAX;
        text.push_str(&t!(". Made in {k} regions of {region}²; the simulations run whole at {shown} and refine their result region by region. Shown at {shown}: the 3D view at {shown}, the 2D view finer only zoomed in", k = (c.made as u64).div_ceil(super::eval::REGION as u64).pow(2), region = super::eval::REGION, shown = samples_label(shown)));
    }
    if !c.fits {
        text.push_str(t!(". More memory than this computer can give: not offered"));
    }
    text
}

fn controls(p: &mut TerrainPanel, ui: &mut Ui) {
    let pal = Palette::of(ui);
    if let Some(k) = widgets::button_group(ui, "terrain viewer mode", &[t!("2D"), t!("3D")], &[!p.look.three_d, p.look.three_d]) {
        p.look.three_d = k == 1;
    }
    // Clay pressed shows the relief alone, in one colour; released, its
    // colours.
    let clay = p.look.surface == Surface::Clay;
    if widgets::toggle_button(ui, t!("Clay"), clay).on_hover_text(t!("The relief alone, in one colour, rather than its colours")).clicked() {
        p.look.surface = if clay { Surface::Colour } else { Surface::Clay };
    }
    // Sides pressed walls the relief down to its base, as a block; released,
    // its surface alone.
    if p.look.three_d && widgets::toggle_button(ui, t!("Sides"), p.look.sides).on_hover_text(t!("The relief's sides down to its base, or its surface alone")).clicked() {
        p.look.sides = !p.look.sides;
    }
    // What is viewed, in the room the commands on the right leave (none
    // when the viewer is too narrow: the node stays selected in the graph).
    let room = ui.available_width() - RIGHT_W;
    if room > 90.0 {
        ui.allocate_ui_with_layout(egui::vec2(room, ui.available_height()), egui::Layout::left_to_right(egui::Align::Center), |ui| {
            ui.set_max_width(room);
            // What is viewed: a node, and which of its outputs; the node
            // pinned in this viewer, whatever is selected.
            let crumbs = p.crumbs();
            let pinned = p.pin.is_some();
            let chosen = if pinned { p.pin.clone() } else { p.viewed.clone() };
            let viewed_here = chosen.clone().filter(|v| v.0 == crumbs).map(|v| v.1);
            let shown = viewed_here.clone().or_else(|| if chosen.is_none() && crumbs.is_empty() { p.active_output().map(|node| Shown { node, port: None }) } else { None });
            pin_button(p, ui, &crumbs, shown.clone(), &pal);
            if let Some(shown) = shown.filter(|s| p.graph.nodes.contains_key(&s.node)) {
                let shape = p.shape(&shown.node);
                let mut options: Vec<(Option<String>, String)> = Vec::new();
                if let Some(shape) = &shape {
                    if shape.is_output() {
                        options.push((None, t!("Map").to_owned()));
                        for name in p.graph.nodes[&shown.node].inputs.keys() {
                            let label = shape.inputs.iter().find(|i| i.name == *name).map_or_else(|| name.trim_start_matches("mask.").to_owned(), |i| i.label.clone());
                            options.push((Some(name.clone()), label));
                        }
                    } else {
                        for (k, o) in shape.outputs.iter().enumerate() {
                            options.push((if k == 0 { None } else { Some(o.name.clone()) }, o.label.clone()));
                        }
                    }
                }
                let current = options.iter().find(|o| o.0 == shown.port).map_or(String::new(), |o| o.1.clone());
                let title = shape.map_or(shown.node.clone(), |s| super::canvas::node_title(p, &shown.node, &s));
                ui.label(egui::RichText::new(t!("Viewing")).size(12.0).color(pal.weak));
                // The title gives way to the output's list and the X after it.
                let combo_w = if options.len() > 1 { ui.painter().layout_no_wrap(current.clone(), egui::FontId::proportional(13.0), pal.text).size().x + 40.0 } else { 0.0 };
                let after = combo_w + if chosen.is_some() { 28.0 } else { 0.0 };
                let title_w = (ui.available_width() - after - ui.spacing().item_spacing.x * 2.0).max(0.0);
                ui.scope(|ui| {
                    ui.set_max_width(title_w);
                    ui.add(egui::Label::new(egui::RichText::new(&title).size(12.0)).truncate());
                });
                if options.len() > 1 {
                    let mut port = shown.port.clone();
                    widgets::combo("terrain viewer output").width(combo_w - 16.0).selected_text(current).show_ui(ui, |ui| {
                        for (k, label) in &options {
                            ui.selectable_value(&mut port, k.clone(), label);
                        }
                    });
                    if port != shown.port {
                        let v = Some((crumbs.clone(), Shown { node: shown.node.clone(), port }));
                        if pinned {
                            p.pin = v;
                        } else {
                            p.viewed = v;
                        }
                    }
                }
            } else if let Some((_, v)) = &chosen {
                ui.label(egui::RichText::new(t!("Viewing")).size(12.0).color(pal.weak));
                ui.add(egui::Label::new(egui::RichText::new(&v.node).size(12.0)).truncate());
            }
            if pinned {
                if ui.add(egui::Button::new(theme::glyph(Icon::X).to_string()).frame(false)).on_hover_text(t!("Unpin: follow the selected node again")).clicked() {
                    p.pin = None;
                }
            } else if p.viewed.is_some() && ui.add(egui::Button::new(theme::glyph(Icon::X).to_string()).frame(false)).on_hover_text(t!("Back to the map output")).clicked() {
                p.viewed = None;
            }
        });
    }
    // What is done to the map, apart on the right after a line: the
    // viewer's own settings never touch it.
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let r = ui.add(egui::Button::new(egui::RichText::new(theme::glyph(Icon::ChevronDown).to_string()).size(13.0).color(pal.text)).frame(false).min_size(vec2(20.0, 24.0))).on_hover_text(t!("More ways to write the terrain"));
        egui::Popup::menu(&r).close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside).show(|ui| map_options(p, ui));
        let (label, tip) = if p.graph_area.is_some() {
            (t!("Apply to area"), t!("Write the graph's result into its area, blended into the map around it, in one step you can undo"))
        } else {
            (t!("Apply to map"), t!("Write the graph's result into the map, in one step you can undo"))
        };
        if ui.add(theme::primary_button(ui, label)).on_hover_text(tip).clicked() {
            p.events.push(Event::Apply);
            p.apply_asked = true;
        }
        ui.add_space(8.0);
        let mut live = p.live_on;
        if widgets::switch(ui, &mut live).on_hover_text(t!("Show the graph's result on the World map as it is edited, without writing it")).changed() {
            p.live_on = live;
            if let Some(l) = &p.live {
                if live {
                    l.set_graph(&p.evaluated(), p.space, p.env.clone(), p.revision);
                } else {
                    l.clear();
                }
            }
        }
        ui.label(egui::RichText::new(t!("Live")).size(12.0));
        ui.add_space(6.0);
        let (line, _) = ui.allocate_exact_size(vec2(1.0, 18.0), Sense::hover());
        ui.painter().vline(line.center().x, line.y_range(), Stroke::new(1.0, pal.border));
        sync_button(p, ui, &pal);
    });
}

/// Pins what the viewer shows, so that it stays on that node whatever is
/// selected (another viewer beside it following the selection).
fn pin_button(p: &mut TerrainPanel, ui: &mut Ui, crumbs: &[super::shape::Crumb], shown: Option<Shown>, pal: &Palette) {
    let pinned = p.pin.is_some();
    let ink = if pinned { pal.accent } else { pal.weak };
    let tip = if pinned { t!("Pinned: this viewer keeps showing this node whatever is selected. Click to follow the selection again") } else { t!("Pin: keep this viewer on this node whatever is selected") };
    let r = ui.add_enabled(pinned || shown.is_some(), egui::Button::new(egui::RichText::new(theme::glyph(Icon::Pin).to_string()).size(13.0).color(ink)).frame(false).min_size(vec2(20.0, 22.0)));
    if r.on_hover_text(tip).clicked() {
        p.pin = if pinned { None } else { shown.map(|s| (crumbs.to_vec(), s)) };
    }
}

/// Links this viewer's camera with another viewer's, so that both turn and
/// zoom together (for side-by-side comparisons). Shown when there is
/// another viewer.
fn sync_button(p: &mut TerrainPanel, ui: &mut Ui, pal: &Palette) {
    let me = p.slot.unwrap_or(0);
    let others: Vec<u64> = p.viewer_slots().into_iter().filter(|k| *k != me).collect();
    if others.is_empty() {
        return;
    }
    let all = p.viewer_slots();
    let name = |k: u64| t!("Viewer {n}", n = all.iter().position(|o| *o == k).map_or(0, |n| n + 1)).to_owned();
    let linked = p.sync.filter(|o| others.contains(o));
    let ink = if linked.is_some() { pal.accent } else { pal.weak };
    let tip = match linked {
        Some(o) => t!("Camera linked with {viewer}: they turn and zoom together. Click to unlink", viewer = name(o)).to_owned(),
        None => t!("Link this viewer's camera with another viewer's").to_owned(),
    };
    let r = ui.add(egui::Button::new(egui::RichText::new(theme::glyph(if linked.is_some() { Icon::Link } else { Icon::Unlink }).to_string()).size(13.0).color(ink)).frame(false).min_size(vec2(20.0, 22.0))).on_hover_text(tip);
    if r.clicked() {
        if linked.is_some() {
            p.sync = None;
        } else if others.len() == 1 {
            p.sync = Some(others[0]);
        }
    }
    if linked.is_none() && others.len() > 1 {
        egui::Popup::menu(&r).close_behavior(egui::PopupCloseBehavior::CloseOnClick).show(|ui| {
            for o in &others {
                if ui.button(t!("Link with {viewer}", viewer = name(*o))).clicked() {
                    p.sync = Some(*o);
                }
            }
        });
    }
}

/// The other ways to write the terrain: what Apply does to the map's
/// ground, and a height map saved instead.
fn map_options(p: &mut TerrainPanel, ui: &mut Ui) {
    ui.set_min_width(300.0);
    ui.set_max_width(320.0);
    let pal = Palette::of(ui);
    ui.label(egui::RichText::new(t!("Map")).size(12.5).strong());
    ui.label(egui::RichText::new(t!("What Apply to map writes, and where.")).size(11.0).color(pal.weak));
    ui.add_space(6.0);
    super::areas::section(p, ui);
    ui.add_space(8.0);
    widgets::well(ui, |ui| {
        let at_scale = p.graph.terrain.at_scale;
        widgets::row(ui, t!("Terrain"), |ui| {
            if let Some(k) = widgets::button_group(ui, "terrain apply placement", &[t!("Stretched"), t!("At its scale")], &[!at_scale, at_scale]) {
                p.edit().terrain.at_scale = k == 1;
                p.end_edit();
            }
        });
        let size = crate::home::thousands(p.graph.terrain.size as i32);
        let said = if p.graph.terrain.at_scale {
            t!("At its own scale: a block of the terrain a block of the map, its {size} blocks around the middle of the map (or the area).", size = size)
        } else if (p.space.scale - 1.0).abs() < 1e-9 {
            t!("Stretched over the map (or the area), which is the terrain's own {size} blocks: a block of the terrain a block of the map.", size = size)
        } else {
            t!("Stretched ×{by} over the map (or the area): the terrain's {size} blocks cover its {side}, heights kept. The relief is the same on any map; only the detail a block changes.", by = format!("{:.2}", p.space.scale), size = size, side = crate::home::thousands(p.space.world_side().round() as i32))
        };
        ui.add(egui::Label::new(egui::RichText::new(said).size(11.0).color(pal.weak)).wrap());
        ui.add_space(4.0);
    });
    ui.add_space(8.0);
    widgets::well(ui, |ui| {
        widgets::row(ui, t!("Keep the map's ground"), |ui| {
            widgets::switch(ui, &mut p.apply_over);
        });
        let said = if p.apply_over {
            t!("On: what the graph digs and raises goes into levels of their own, which you can hide or delete; the map's ground stays as it was.")
        } else {
            t!("Off: the graph replaces the map's ground.")
        };
        ui.add(egui::Label::new(egui::RichText::new(said).size(11.0).color(pal.weak)).wrap());
        ui.add_space(4.0);
    });
    ui.add_space(8.0);
    widgets::well(ui, |ui| {
        widgets::row(ui, t!("Height map"), |ui| {
            let busy = p.heightmap.is_some();
            let label = if busy { t!("Saving…") } else { t!("Save…") };
            if ui.add_enabled(!busy, egui::Button::new(label)).clicked()
                && let Some(path) = crate::file_names::dialog(crate::file_names::Export { name: if p.script.title.is_empty() { t!("Terrain") } else { &p.script.title }, kind: t!("Height map"), size: Some([p.space.size.min(4096); 2]) }, "png").add_filter(t!("16-bit PNG"), &["png"]).add_filter(t!("OpenEXR, heights in blocks"), &["exr"]).save_file().map(crate::file_names::saved)
            {
                p.save_heightmap(path);
                ui.close();
            }
        });
        ui.add(egui::Label::new(egui::RichText::new(t!("A 16-bit PNG of the terrain, or an OpenEXR of its heights in blocks, a block a sample. The map is left as it is.")).size(11.0).color(pal.weak)).wrap());
        ui.add_space(4.0);
    });
}

/// The first Points or Curve setting of the selected node.
fn editable(p: &TerrainPanel) -> Option<(String, &'static massif_terrain::registry::ParamSpec, usize)> {
    let id = p.selected.last()?;
    let spec = p.spec(id)?;
    spec.params.iter().enumerate().find(|(_, q)| matches!(q.kind, ParamKind::Points { .. } | ParamKind::Curve { .. })).map(|(k, q)| (id.clone(), q, k))
}

/// The selected node's points (or its line) over the 2D picture: dragged
/// to move them, double-click to add one, right-click to remove one.
fn points_overlay(p: &mut TerrainPanel, ui: &mut Ui, pic: Rect, pal: &Palette) {
    let Some((id, q, k)) = editable(p) else { return };
    let Some(params) = super::props::decoded(p, &id) else { return };
    let Value::Points(mut pts) = params.values()[k].clone() else { return };
    let w = p.look.window;
    // The picture is drawn to fit the card; the window maps onto it.
    let picture = p.viewer.as_ref().map(|v| vec2(v.1.size[0] as f32, v.1.size[1] as f32)).unwrap_or(pic.size());
    let scale = (pic.width() / picture.x).min(pic.height() / picture.y);
    let shown = Rect::from_center_size(pic.center(), picture * scale);
    let to_screen = |x: f64, z: f64| pos2(shown.left() + ((x as f32 - w[0]) / (w[2] - w[0])) * shown.width(), shown.top() + ((z as f32 - w[1]) / (w[3] - w[1])) * shown.height());
    let to_terrain = |s: Pos2| (((s.x - shown.left()) / shown.width() * (w[2] - w[0]) + w[0]) as f64, ((s.y - shown.top()) / shown.height() * (w[3] - w[1]) + w[1]) as f64);
    // A Shape is placed by its own handles: its centre, its radius.
    if super::place::selected_shape(p).is_some() {
        super::place::overlay_2d(p, ui, pic, &to_screen, &|s| to_terrain(s));
        return;
    }
    if super::region::selected_region(p).is_some() {
        super::region::overlay_2d(p, ui, pic, &to_screen, &|s| to_terrain(s));
        return;
    }
    let painter = ui.painter_at(pic);
    let curve = matches!(q.kind, ParamKind::Curve { .. });
    let accent = Color32::from_rgb(255, 160, 40);
    if curve && pts.len() >= 2 {
        let line: Vec<Pos2> = pts.iter().map(|pt| to_screen(pt.x, pt.z)).collect();
        let closed = matches!(q.kind, ParamKind::Curve { closed: true, .. });
        let mut all = line.clone();
        if closed {
            all.push(line[0]);
        }
        painter.extend(egui::Shape::dashed_line(&all, Stroke::new(2.0, accent), 8.0, 5.0));
    }
    let mut changed = false;
    let mut remove = None;
    for (j, pt) in pts.iter_mut().enumerate() {
        let c = to_screen(pt.x, pt.z);
        let r = ui.interact(Rect::from_center_size(c, vec2(18.0, 18.0)), ui.scope_id().with(("viewer point", j)), Sense::click_and_drag());
        painter.circle(c, if r.hovered() || r.dragged() { 7.0 } else { 5.5 }, accent, Stroke::new(1.5, Color32::WHITE));
        if r.dragged()
            && let Some(q) = r.interact_pointer_pos()
        {
            let (x, z) = to_terrain(q);
            pt.x = x.clamp(0.0, 1.0);
            pt.z = z.clamp(0.0, 1.0);
            changed = true;
        }
        if r.secondary_clicked() {
            remove = Some(j);
        }
        if r.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::Grab);
        }
    }
    if let Some(j) = remove {
        pts.remove(j);
        changed = true;
    }
    let max = match q.kind {
        ParamKind::Points { max, .. } => max,
        _ => 64,
    };
    let bg = ui.interact(pic, ui.scope_id().with("terrain viewer"), Sense::click_and_drag());
    if bg.double_clicked()
        && pts.len() < max
        && let Some(s) = bg.interact_pointer_pos()
    {
        let (x, z) = to_terrain(s);
        let fields = match q.kind {
            ParamKind::Points { fields, .. } | ParamKind::Curve { fields, .. } => fields,
            _ => &[],
        };
        let values = pts.last().map(|l| l.values.clone()).unwrap_or_else(|| fields.iter().map(|f| f.default).collect());
        pts.push(massif_terrain::params::Point { x: x.clamp(0.0, 1.0), z: z.clamp(0.0, 1.0), values });
        changed = true;
    }
    chip(&painter, pic.center_top() + vec2(0.0, 10.0), Align2::CENTER_TOP, &t!("{name}: drag the points, double-click to add one, right-click to remove one", name = super::text::name(q.label)));
    if changed {
        let j = super::props::encode(q, &Value::Points(pts));
        p.edit().set(&id, q.name, j);
    }
    let _ = pal;
}

#[cfg(test)]
mod resolution_tests {
    use super::*;

    /// Every level is offered and made whatever the terrain's size: 8K over
    /// 2,048 blocks is four samples a block; past 32 a block it says what
    /// it makes instead.
    #[test]
    fn the_viewer_offers_every_level_and_says_what_it_makes() {
        let levels = |size: u32| offered(size, 5).into_iter().map(|(r, _)| r).collect::<Vec<_>>();
        assert_eq!(levels(2048), RESOLUTIONS);
        assert_eq!(levels(131_072), RESOLUTIONS);
        // 8K over a terrain of 2,048 blocks makes 8K, four samples a block.
        assert_eq!(made_at(8192, 2048), 8192);
        assert_eq!(made_at(32768, 1024), 32768);
        let help = resolution_help(8192, 2048, &cost(8192, 2048, 5, None));
        assert!(help.starts_with("4 samples a block") && help.contains("2,048"), "{help}");
        // 32K over 512 blocks would be 64 a block: 16K made, and said.
        assert_eq!(made_at(32768, 512), 16384);
        let help = resolution_help(32768, 512, &cost(32768, 512, 5, None));
        assert!(help.starts_with("32K asked · 16K made"), "{help}");
        assert!(!resolution_help(4096, 4096, &cost(4096, 4096, 5, None)).contains("4,096"));
        assert!(RESOLUTIONS.iter().all(|r| *r <= super::super::eval::MAX_RESOLUTION));
        // Past 8K the memory stays that of 8K and a region; the time grows
        // with the samples, and faster where the simulations refine.
        let (a, b) = (cost(8192, 32768, 5, Some((8192, 60_000.0))), cost(16384, 32768, 5, Some((8192, 60_000.0))));
        assert!(b.gb > a.gb && b.gb < a.gb + 1.0, "{} {}", a.gb, b.gb);
        // As measured at 4K, within a tenth: Eroded Massif 5.02 GB, the
        // light chain 2.26 GB (the harness's own 0.25 GB set apart).
        let near = |gb: f64, measured: f64| ((gb - BASE_GB) - (measured - 0.25)).abs() < 0.1 * measured;
        assert!(near(memory_gb(4096, 24), 5.02) && near(memory_gb(4096, 5), 2.26), "{} {}", memory_gb(4096, 24), memory_gb(4096, 5));
        // Eroded Massif at 8K takes about 20 GB: more than a 16 GB
        // computer can give, so not offered there.
        assert!(memory_gb(8192, 24) > 0.75 * 16.0 && memory_gb(8192, 5) < 0.75 * 16.0);
        // Simulations at 4K under a picture of 8K: the picture's samples
        // fit a computer of 16 GB where simulations as fine would not.
        assert!(memory_gb_with(8192, 4096, 24) < 0.75 * 16.0 && memory_gb_with(8192, 8192, 24) == memory_gb(8192, 24));
        assert!(b.seconds.unwrap() > 4.0 * a.seconds.unwrap());
    }
}
