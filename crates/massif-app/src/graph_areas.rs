//! Graph areas on the World map (see `massif_core::areas`): every area's
//! outline, the one the Terrain Generator works on with the inside edge of
//! its border, its name, and handles to move it (the knob in its middle)
//! and resize it (its corners), each move one step to undo.

use crate::doc::Document;
use crate::theme::{self, Palette};
use egui::{Color32, Pos2, Shape, Stroke, Ui, vec2};
use massif_core::BlockRect;
use massif_core::areas::{AreaKind, AreaShape, GraphArea};
use std::collections::HashMap;
use std::sync::Arc;

/// The edges of a mask's outline, in blocks.
type Edges = Vec<[(i32, i32); 2]>;

/// A handle held.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Handle {
    Move,
    /// A corner: which sides it moves (west or east, north or south).
    Corner(bool, bool),
}

#[derive(Debug, Clone, Copy)]
struct Grab {
    area: u32,
    handle: Handle,
    /// Where the press was, in blocks.
    from: (f64, f64),
    /// Where the pointer is.
    at: (f64, f64),
}

/// The areas' outlines and the handles of the active one.
#[derive(Default)]
pub struct AreaHandles {
    grab: Option<Grab>,
    /// Outlines of masks, by area (its place in memory), with the sampling
    /// step they were worked out at.
    edges: HashMap<usize, (i32, Edges)>,
}

impl AreaHandles {
    /// The area `doc` works on, if it is one of its graph areas.
    fn active(doc: &Document) -> Option<Arc<GraphArea>> {
        let id = doc.active_area?;
        doc.dimension().areas.iter().find(|a| a.id == id && a.kind == AreaKind::Graph).cloned()
    }

    /// The bounds an area is shown with while a handle of it is held.
    fn dragged(&self, a: &GraphArea) -> BlockRect {
        let b = a.shape.bounds();
        let Some(g) = self.grab.filter(|g| g.area == a.id) else { return b };
        let (dx, dz) = ((g.at.0 - g.from.0).round() as i32, (g.at.1 - g.from.1).round() as i32);
        match g.handle {
            Handle::Move => BlockRect::new(b.x0 + dx, b.z0 + dz, b.x1 + dx, b.z1 + dz),
            Handle::Corner(east, south) => {
                let (mut x0, mut z0, mut x1, mut z1) = (b.x0, b.z0, b.x1, b.z1);
                if east { x1 = (x1 + dx).max(x0 + 16) } else { x0 = (x0 + dx).min(x1 - 16) }
                if south { z1 = (z1 + dz).max(z0 + 16) } else { z0 = (z0 + dz).min(z1 - 16) }
                BlockRect::new(x0, z0, x1, z1)
            }
        }
    }

    fn handle_at(&self, a: &GraphArea, p: Pos2, to_screen: &dyn Fn(f64, f64) -> Pos2) -> Option<Handle> {
        let b = a.shape.bounds();
        let centre = to_screen((b.x0 + b.x1) as f64 / 2.0, (b.z0 + b.z1) as f64 / 2.0);
        if centre.distance(p) <= 9.0 {
            return Some(Handle::Move);
        }
        for (east, south) in [(false, false), (true, false), (true, true), (false, true)] {
            let c = to_screen(if east { b.x1 } else { b.x0 } as f64, if south { b.z1 } else { b.z0 } as f64);
            if c.distance(p) <= 8.0 {
                return Some(Handle::Corner(east, south));
            }
        }
        None
    }

    /// The pointer on the map: a press on a handle of the active area takes
    /// it, a drag moves or resizes the area, the release writes it as one
    /// step. True while the pointer is on a handle or holds one (the tools
    /// then leave the press alone).
    #[allow(clippy::too_many_arguments)]
    pub fn interact(&mut self, doc: &mut Document, pointer: Option<Pos2>, pressed: bool, down: bool, to_screen: &dyn Fn(f64, f64) -> Pos2, to_world: &dyn Fn(Pos2) -> (f64, f64)) -> bool {
        let Some(area) = Self::active(doc) else {
            self.grab = None;
            return false;
        };
        let Some(p) = pointer else {
            return self.grab.is_some();
        };
        if let Some(g) = &mut self.grab {
            g.at = to_world(p);
            if down {
                return true;
            }
            // Let go: written, unless it did not move.
            let r = self.dragged(&area);
            let g = self.grab.take().expect("held");
            if r != area.shape.bounds() {
                let shape = match g.handle {
                    Handle::Move => {
                        let b = area.shape.bounds();
                        area.shape.moved(r.x0 - b.x0, r.z0 - b.z0)
                    }
                    Handle::Corner(..) => area.shape.resized(r),
                };
                let mut areas = doc.dimension().areas.clone();
                if let Some(k) = areas.iter().position(|a| a.id == area.id) {
                    areas[k] = Arc::new(GraphArea { shape, ..(*area).clone() });
                    let dim = doc.dim;
                    let label = if g.handle == Handle::Move { tr!("Move a graph area") } else { tr!("Resize a graph area") };
                    if doc.history.set_areas(&mut doc.world, dim, label, areas) {
                        doc.mark_changed();
                    }
                }
            }
            return true;
        }
        let over = self.handle_at(&area, p, to_screen);
        if let (Some(handle), true) = (over, pressed) {
            let at = to_world(p);
            self.grab = Some(Grab { area: area.id, handle, from: at, at });
        }
        over.is_some()
    }

    /// Every area's outline (the protected ones dashed), the active one's
    /// in the accent with the inside edge of its border and its handles.
    pub fn draw(&mut self, ui: &Ui, painter: &egui::Painter, doc: &Document, zoom: f32, to_screen: &dyn Fn(f64, f64) -> Pos2) {
        let areas = &doc.dimension().areas;
        if areas.is_empty() {
            self.edges.clear();
            return;
        }
        let pal = Palette::of(ui);
        let accent = theme::accent();
        let shadow = Stroke::new(3.0, Color32::from_black_alpha(110));
        // Masks' outlines kept while their area is.
        let live: Vec<usize> = areas.iter().map(|a| Arc::as_ptr(a) as usize).collect();
        self.edges.retain(|k, _| live.contains(k));
        for a in areas.iter() {
            let active = doc.active_area == Some(a.id) && a.kind == AreaKind::Graph;
            let ink = if active { accent } else if a.kind == AreaKind::Protected { pal.text } else { theme::scale(pal.text, 0.8) };
            let line = Stroke::new(if active { 1.8 } else { 1.2 }, ink);
            let bounds = self.dragged(a);
            let shape = if bounds == a.shape.bounds() { a.shape.clone() } else { a.shape.resized(bounds) };
            let outline = self.outline(a, &shape, zoom, to_screen);
            for path in &outline {
                if a.kind == AreaKind::Protected {
                    painter.add(Shape::line(path.clone(), shadow));
                    painter.extend(Shape::dashed_line(path, line, 6.0, 4.0));
                } else {
                    painter.add(Shape::line(path.clone(), shadow));
                    painter.add(Shape::line(path.clone(), line));
                }
            }
            // The inside edge of the border: where the graph's result is
            // whole.
            if active && a.border > 0 {
                let inner = Stroke::new(1.0, accent.gamma_multiply(0.6));
                for path in inner_edge(&shape, a.border as f64, to_screen) {
                    painter.extend(Shape::dashed_line(&path, inner, 3.0, 3.0));
                }
            }
            // Its name, at its north-west corner.
            let corner = to_screen(bounds.x0 as f64, bounds.z0 as f64);
            let font = egui::FontId::proportional(11.5);
            let text = painter.layout_no_wrap(a.name.clone(), font, Color32::WHITE);
            let at = corner + vec2(4.0, -text.size().y - 3.0);
            let back = egui::Rect::from_min_size(at - vec2(4.0, 1.0), text.size() + vec2(8.0, 2.0));
            painter.rect_filled(back, theme::TILE_RADIUS / 2, if active { accent } else { Color32::from_black_alpha(170) });
            painter.galley(at, text, Color32::WHITE);
            if active {
                let stroke = Stroke::new(1.5, accent);
                for (x, z) in [(bounds.x0, bounds.z0), (bounds.x1, bounds.z0), (bounds.x1, bounds.z1), (bounds.x0, bounds.z1)] {
                    let rect = egui::Rect::from_center_size(to_screen(x as f64, z as f64), vec2(9.0, 9.0));
                    painter.rect_filled(rect, theme::TILE_RADIUS / 3, pal.panel);
                    painter.rect_stroke(rect, theme::TILE_RADIUS / 3, stroke, egui::StrokeKind::Middle);
                }
                let centre = to_screen((bounds.x0 + bounds.x1) as f64 / 2.0, (bounds.z0 + bounds.z1) as f64 / 2.0);
                painter.circle(centre, 6.0, pal.panel, stroke);
                for d in [vec2(3.0, 0.0), vec2(0.0, 3.0)] {
                    painter.line_segment([centre - d, centre + d], stroke);
                }
            }
        }
    }

    /// The outline of `shape` (area `a`'s, or as dragged), as lines on the
    /// screen.
    fn outline(&mut self, a: &Arc<GraphArea>, shape: &AreaShape, zoom: f32, to_screen: &dyn Fn(f64, f64) -> Pos2) -> Vec<Vec<Pos2>> {
        match shape {
            AreaShape::Rect(r) => vec![rect_path(*r, 0.0, to_screen)],
            AreaShape::Ellipse(r) => vec![ellipse_path(*r, 0.0, to_screen)],
            AreaShape::Polygon(points) => {
                let mut path: Vec<Pos2> = points.iter().map(|&(x, z)| to_screen(x as f64, z as f64)).collect();
                if let Some(&first) = path.first() {
                    path.push(first);
                }
                vec![path]
            }
            AreaShape::Mask(_) => {
                // A sample every `step` blocks: about one a point.
                let mut step = 1;
                while (step as f32) * zoom < 1.0 && step < 1 << 10 {
                    step *= 2;
                }
                let key = Arc::as_ptr(a) as usize;
                let dragged = !matches!(&a.shape, AreaShape::Mask(m) if matches!(shape, AreaShape::Mask(n) if Arc::ptr_eq(m, n)));
                let edges = if dragged {
                    shape.coverage().edges(shape.bounds().expand(step), step)
                } else {
                    let fresh = self.edges.get(&key).is_some_and(|e| e.0 == step);
                    if !fresh {
                        let e = shape.coverage().edges(shape.bounds().expand(step), step);
                        self.edges.insert(key, (step, e));
                    }
                    self.edges[&key].1.clone()
                };
                edges.iter().map(|&[p, q]| vec![to_screen(p.0 as f64, p.1 as f64), to_screen(q.0 as f64, q.1 as f64)]).collect()
            }
        }
    }
}

fn rect_path(r: BlockRect, inset: f64, to_screen: &dyn Fn(f64, f64) -> Pos2) -> Vec<Pos2> {
    let (x0, z0, x1, z1) = (r.x0 as f64 + inset, r.z0 as f64 + inset, r.x1 as f64 - inset, r.z1 as f64 - inset);
    if x1 <= x0 || z1 <= z0 {
        return Vec::new();
    }
    vec![to_screen(x0, z0), to_screen(x1, z0), to_screen(x1, z1), to_screen(x0, z1), to_screen(x0, z0)]
}

fn ellipse_path(r: BlockRect, inset: f64, to_screen: &dyn Fn(f64, f64) -> Pos2) -> Vec<Pos2> {
    let (rx, rz) = (r.width() as f64 / 2.0 - inset, r.depth() as f64 / 2.0 - inset);
    if rx <= 0.0 || rz <= 0.0 {
        return Vec::new();
    }
    let (cx, cz) = (r.x0 as f64 + r.width() as f64 / 2.0, r.z0 as f64 + r.depth() as f64 / 2.0);
    (0..=96)
        .map(|k| {
            let t = k as f64 / 96.0 * std::f64::consts::TAU;
            to_screen(cx + rx * t.cos(), cz + rz * t.sin())
        })
        .collect()
}

/// Where the border ends inside a rectangle or an ellipse (other shapes
/// show their outline only).
fn inner_edge(shape: &AreaShape, border: f64, to_screen: &dyn Fn(f64, f64) -> Pos2) -> Vec<Vec<Pos2>> {
    let path = match shape {
        AreaShape::Rect(r) => rect_path(*r, border, to_screen),
        AreaShape::Ellipse(r) => ellipse_path(*r, border, to_screen),
        _ => Vec::new(),
    };
    if path.len() > 1 { vec![path] } else { Vec::new() }
}

/// The world's terrain graph, over the map: its own size and how Apply
/// lays it ("Terrain 4,096 b · stretched ×1.56"), at the map's north-west
/// corner, and the square it covers when it lies at its own scale.
pub fn draw_terrain_scale(painter: &egui::Painter, doc: &Document, to_screen: &dyn Fn(f64, f64) -> Pos2) {
    let Some(g) = doc.world.meta.terrain_graph.as_ref() else { return };
    if g.get("nodes").and_then(|n| n.as_object()).is_none_or(|n| n.is_empty()) || doc.dimension().bounds().is_none() {
        return;
    }
    let terrain = g.get("terrain").cloned().unwrap_or_default();
    let mut graph = massif_terrain::model::Graph::default();
    graph.terrain.size = terrain.get("size").and_then(|v| v.as_u64()).map_or(massif_terrain::model::Terrain::DEFAULT_SIZE, |v| v as u32);
    graph.terrain.at_scale = terrain.get("at_scale").and_then(|v| v.as_bool()).unwrap_or(false);
    let space = massif_terrain::world::space_of(&doc.world, doc.dim, &graph);
    let rect = massif_terrain::world::map_rect(doc.dimension());
    if graph.terrain.at_scale {
        let (x1, z1) = space.world_end();
        let r = BlockRect::new(space.x0, space.z0, x1, z1);
        let line = Stroke::new(1.0, Color32::from_white_alpha(150));
        painter.extend(Shape::dashed_line(&rect_path(r, 0.0, to_screen), line, 6.0, 4.0));
    }
    let text = crate::terrain::panel::map_label(&space);
    let font = egui::FontId::proportional(11.5);
    let g = painter.layout_no_wrap(text, font, Color32::WHITE);
    // Inside the map's north-west corner, kept in sight when it is off the view.
    let at = to_screen(rect.x0 as f64, rect.z0 as f64).max(painter.clip_rect().min) + vec2(10.0, 8.0);
    let back = egui::Rect::from_min_size(at - vec2(4.0, 1.0), g.size() + vec2(8.0, 2.0));
    painter.rect_filled(back, theme::TILE_RADIUS / 2, Color32::from_black_alpha(170));
    painter.galley(at, g, Color32::WHITE);
}
