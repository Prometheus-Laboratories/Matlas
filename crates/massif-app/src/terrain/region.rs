//! A Region node on the viewer: its seeds placed where the pointer clicks
//! (on the 2D picture, or on the 3D relief), dragged, taken away with a
//! right-click, and the outline of what it keeps drawn while it is
//! selected, worked out from its Height as the node works it out.

use super::panel::TerrainPanel;
use crate::theme;
use egui::{Align2, Color32, CursorIcon, FontId, Pos2, Rect, Sense, Stroke, Ui, vec2};
use massif_terrain::{Keep, basin, region_keep};
use massif_terrain::params::{Point, Value};
use std::sync::Arc;

/// The Region node's type.
pub const REGION: &str = "mask.region";

/// Samples a side the outline is worked out at.
const OUTLINE_SAMPLES: u32 = 256;

/// The selected node, when it is a Region.
pub fn selected_region(p: &TerrainPanel) -> Option<String> {
    let id = p.selected.last()?;
    (p.spec(id)?.id == REGION).then(|| id.clone())
}

fn seeds(p: &TerrainPanel, id: &str) -> Vec<[f64; 2]> {
    super::props::decoded(p, id).map(|params| params.points("seeds").iter().map(|s| [s.x, s.z]).collect()).unwrap_or_default()
}

pub fn set_seeds(p: &mut TerrainPanel, id: &str, seeds: &[[f64; 2]]) {
    let Some(spec) = p.spec(id) else { return };
    let Some(q) = spec.params.iter().find(|q| q.name == "seeds") else { return };
    let pts = seeds.iter().map(|s| Point { x: s[0].clamp(0.0, 1.0), z: s[1].clamp(0.0, 1.0), values: Vec::new() }).collect();
    let j = super::props::encode(q, &Value::Points(pts));
    p.edit().set(id, "seeds", j);
}

/// The outline's pieces, as shares of the terrain's side.
pub type Segments = Vec<[[f32; 2]; 2]>;

/// The edge of the mask the Region keeps (where it crosses ½), from its
/// Height at [`OUTLINE_SAMPLES`] a side; `None` when it has no Height or
/// the terrain is not computed here.
pub fn outline(p: &TerrainPanel, id: &str) -> Option<Segments> {
    let engine = p.engine()?;
    if !p.outer.is_empty() {
        return None;
    }
    let (c, _) = massif_terrain::compile::compile_in(&p.graph, p.space, p.sim_res.clamp(256, 1024), p.env.clone());
    let node = &c.nodes[c.node(id)?];
    let height = (*node.inputs.first()?)?;
    let params = &node.params;
    let lod = c.space.lod_for(OUTLINE_SAMPLES);
    let n = c.space.samples(lod) as usize;
    let rect = massif_terrain::space::Rect { x: 0, z: 0, w: n as u32, h: n as u32 };
    let grid = engine.region(&c, height, lod, rect, &|| false).ok()?;
    let h = &grid.data[..n * n];
    let cell = |s: &Point| ((s.z * n as f64).floor().clamp(0.0, n as f64 - 1.0) as usize) * n + (s.x * n as f64).floor().clamp(0.0, n as f64 - 1.0) as usize;
    let mut at: Vec<usize> = params.points("seeds").iter().map(cell).collect();
    if at.is_empty() {
        at.push(n / 2 * n + n / 2);
    }
    let spacing = massif_terrain::space::Space::spacing(lod) as f32;
    let inside = basin(h, n, n, &at, params.f("rim_width") / spacing);
    let mask = region_keep(h, n, n, &inside, Keep { keep: params.choice("keep"), floor: params.f("floor"), rim: params.f("rim_width"), fade: 0.0, spacing });
    Some(contour(&mask, n, 0.5))
}

/// Where a field `n` × `n` crosses `level`, as segments between the
/// samples (marching squares), in shares of the side.
pub fn contour(v: &[f32], n: usize, level: f32) -> Segments {
    let mut out = Vec::new();
    let s = 1.0 / n as f32;
    for j in 0..n.saturating_sub(1) {
        for i in 0..n - 1 {
            // Corners in order round the cell, and the edges between them.
            let c = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)];
            let val = c.map(|(x, z)| v[z * n + x] - level);
            let mut cross: Vec<[f32; 2]> = Vec::new();
            for e in 0..4 {
                let (a, b) = (val[e], val[(e + 1) % 4]);
                if (a >= 0.0) != (b >= 0.0) {
                    let t = a / (a - b);
                    let (pa, pb) = (c[e], c[(e + 1) % 4]);
                    let x = pa.0 as f32 + (pb.0 as f32 - pa.0 as f32) * t;
                    let z = pa.1 as f32 + (pb.1 as f32 - pa.1 as f32) * t;
                    cross.push([(x + 0.5) * s, (z + 0.5) * s]);
                }
            }
            for pair in cross.as_chunks::<2>().0 {
                out.push([pair[0], pair[1]]);
            }
        }
    }
    out
}

/// The outline, worked out again only when the graph changed.
fn cached(p: &TerrainPanel, ui: &Ui, id: &str) -> Arc<Segments> {
    let key = egui::Id::unique("terrain region outline");
    let stamp = (p.revision, id.to_owned(), p.space.size);
    if let Some((s, segs)) = ui.data(|d| d.get_temp::<Arc<((u64, String, u32), Arc<Segments>)>>(key)).map(|a| (a.0.clone(), a.1.clone()))
        && s == stamp
    {
        return segs;
    }
    let segs = Arc::new(outline(p, id).unwrap_or_default());
    ui.data_mut(|d| d.insert_temp(key, Arc::new((stamp, segs.clone()))));
    segs
}

const LINE: Color32 = Color32::from_rgb(255, 160, 40);

fn draw(painter: &egui::Painter, segs: &Segments, to_screen: &dyn Fn(f32, f32) -> Option<Pos2>) {
    let mut shadow = Vec::with_capacity(segs.len());
    let mut lines = Vec::with_capacity(segs.len());
    for s in segs.iter() {
        if let (Some(a), Some(b)) = (to_screen(s[0][0], s[0][1]), to_screen(s[1][0], s[1][1])) {
            shadow.push(egui::Shape::line_segment([a, b], Stroke::new(4.0, Color32::from_black_alpha(140))));
            lines.push(egui::Shape::line_segment([a, b], Stroke::new(2.0, LINE)));
        }
    }
    painter.extend(shadow);
    painter.extend(lines);
}

fn hint(painter: &egui::Painter, pic: Rect) {
    let text = t!("Region: click the terrain to add a seed, drag one to move it, right-click one to take it away");
    let g = painter.layout_no_wrap(text.to_owned(), FontId::proportional(11.0), Color32::WHITE);
    let r = Align2::CENTER_TOP.anchor_size(pic.center_top() + vec2(0.0, 46.0), g.size() + vec2(14.0, 6.0));
    painter.rect_filled(r, theme::PILL, Color32::from_black_alpha(150));
    painter.galley(r.min + vec2(7.0, 3.0), g, Color32::WHITE);
}

/// The seeds' handles at `at` (screen, `None` when out of sight): the seed
/// dragged to where (screen), and the one right-clicked.
fn knobs(ui: &Ui, painter: &egui::Painter, at: &[Option<Pos2>]) -> (Option<(usize, Pos2)>, Option<usize>) {
    let (mut moved, mut gone) = (None, None);
    for (k, c) in at.iter().enumerate() {
        let Some(c) = *c else { continue };
        let r = ui.interact(Rect::from_center_size(c, vec2(20.0, 20.0)), ui.scope_id().with(("region seed", k)), Sense::click_and_drag());
        let hot = r.hovered() || r.dragged();
        painter.circle(c, if hot { 7.5 } else { 6.0 }, LINE, Stroke::new(1.5, Color32::WHITE));
        if hot {
            ui.ctx().set_cursor_icon(if r.dragged() { CursorIcon::Grabbing } else { CursorIcon::Grab });
        }
        if r.dragged()
            && let Some(q) = r.interact_pointer_pos()
        {
            moved = Some((k, q));
        }
        if r.secondary_clicked() {
            gone = Some(k);
        }
    }
    (moved, gone)
}

/// A seed more at `at`, or, when the node has as many as it takes, its
/// last one moved there.
fn add(p: &mut TerrainPanel, id: &str, mut s: Vec<[f64; 2]>, at: [f64; 2]) {
    let most = p.spec(id).and_then(|spec| spec.params.iter().find_map(|q| if let massif_terrain::registry::ParamKind::Points { max, .. } = q.kind { Some(max) } else { None })).unwrap_or(8);
    if s.len() >= most {
        s.pop();
    }
    s.push(at);
    set_seeds(p, id, &s);
}

/// The selected Region over the 2D picture. `to_screen` and `to_terrain`
/// map shares of the terrain to the picture.
pub fn overlay_2d(p: &mut TerrainPanel, ui: &mut Ui, pic: Rect, to_screen: &dyn Fn(f64, f64) -> Pos2, to_terrain: &dyn Fn(Pos2) -> (f64, f64)) {
    let Some(id) = selected_region(p) else { return };
    let painter = ui.painter_at(pic);
    let segs = cached(p, ui, &id);
    draw(&painter, &segs, &|x, z| Some(to_screen(x as f64, z as f64)));
    let mut s = seeds(p, &id);
    let at: Vec<Option<Pos2>> = s.iter().map(|q| Some(to_screen(q[0], q[1]))).collect();
    let (moved, gone) = knobs(ui, &painter, &at);
    let bg = ui.interact(pic, ui.scope_id().with("terrain viewer"), Sense::click_and_drag());
    if let Some((k, q)) = moved {
        let (x, z) = to_terrain(q);
        s[k] = [x, z];
        set_seeds(p, &id, &s);
    } else if let Some(k) = gone {
        s.remove(k);
        set_seeds(p, &id, &s);
    } else if bg.clicked()
        && let Some(q) = bg.interact_pointer_pos()
    {
        let (x, z) = to_terrain(q);
        add(p, &id, s, [x, z]);
    }
    hint(&painter, pic);
}

/// The selected Region over the 3D relief: its outline laid on the
/// ground, its seeds; a click on the relief adds a seed there.
pub fn overlay_3d(p: &mut TerrainPanel, ui: &mut Ui, pic: Rect) {
    let clicked = p.view3d.clicked;
    let Some(id) = selected_region(p) else { return };
    if !p.view3d.has_data() {
        return;
    }
    let painter = ui.painter_at(pic);
    let segs = cached(p, ui, &id);
    let v = &p.view3d;
    draw(&painter, &segs, &|x, z| v.project(x, z));
    let mut s = seeds(p, &id);
    let at: Vec<Option<Pos2>> = s.iter().map(|q| v.project(q[0] as f32, q[1] as f32)).collect();
    let (moved, gone) = knobs(ui, &painter, &at);
    let pick = |q: Pos2| v.pick(q).map(|a| [a[0] as f64, a[1] as f64]);
    if let Some((k, q)) = moved {
        if let Some(a) = pick(q) {
            s[k] = a;
            set_seeds(p, &id, &s);
        }
    } else if let Some(k) = gone {
        s.remove(k);
        set_seeds(p, &id, &s);
    } else if let Some(a) = clicked.and_then(pick) {
        add(p, &id, s, a);
    }
    hint(&painter, pic);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A disc's edge is a ring of segments at its radius.
    #[test]
    fn the_contour_rings_a_disc() {
        let n = 64;
        let v: Vec<f32> = (0..n * n).map(|k| if (((k % n) as f32 - 31.5).hypot((k / n) as f32 - 31.5)) < 20.0 { 1.0 } else { 0.0 }).collect();
        let segs = contour(&v, n, 0.5);
        assert!(segs.len() > 100);
        for s in &segs {
            let r = ((s[0][0] - 0.5) * n as f32).hypot((s[0][1] - 0.5) * n as f32);
            assert!((r - 20.0).abs() < 1.5, "{r}");
        }
    }
}
