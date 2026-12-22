//! The Village, Building and Selection tools of World (1.6, a preview):
//! villages drawn on the map with their districts, buildings placed one by
//! one or a random type of a list, walls along a line, and a Selection
//! tool that picks them — one, a box of them, Shift for more — moves,
//! turns and spreads them with a transform box, copies, pastes and deletes
//! them. Every change is one step of World's history. Tool Settings shows
//! the active tool's settings or the selection's; the Building Designer
//! edits one building's cells.
//!
//! What the buildings are made of is a placeholder: Massif's Preview
//! Architecture Pack lays plain walls, floors, windows, a door and a roof
//! per cell (see `massif_core::settlements`), until the Luau Architecture
//! Packs come. The interface says so ("Preview").

use crate::doc::Document;
use crate::panels::{hint, section};
use crate::theme::{self, Icon, Palette};
use crate::tools::{Feedback, Tool, ToolState};
use crate::widgets::{self, Field, button};
use egui::{Color32, Pos2, Rect, RichText, Stroke, StrokeKind, Ui, pos2, vec2};
use massif_core::settlements::{Building, BuildingSource, Cell, CellKind, District, Footprint, Id, Item, Settlements, Village, Wall, bounds, inside};
use serde::{Deserialize, Serialize};

/// Massif's own Architecture Pack, until Luau packs come: its blocks are
/// a placeholder.
pub const PREVIEW_PACK: &str = "massif:preview";
/// The building types of the Preview pack.
pub const STYLES: [&str; 6] = ["House", "Farmhouse", "Tower", "Chapel", "Workshop", "Market stall"];
/// The game's own villages, Massif's built-in Village Packs.
pub const GAME_VILLAGES: [&str; 5] = ["Plains", "Desert", "Savanna", "Taiga", "Snowy"];

/// How a village's area is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum AreaMode {
    #[default]
    Rectangle,
    Lasso,
}

/// What the Village tool draws: a village, or a district of one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Draws {
    #[default]
    Village,
    District,
}

/// What the Building tool places.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Places {
    #[default]
    Building,
    Wall,
}

/// A gesture of the pointer under way.
#[derive(Debug, Clone, PartialEq)]
pub enum Gesture {
    /// A rectangle drawn, from one corner to the pointer.
    Area { from: [f64; 2], to: [f64; 2] },
    /// An outline drawn freehand.
    Lasso(Vec<[i32; 2]>),
    /// A box of selection, `add`: to the selection there was.
    Pick { from: [f64; 2], to: [f64; 2], add: bool },
    /// The selection moved.
    Move { from: [f64; 2], to: [f64; 2] },
    /// The selection spread from (or drawn to) its centre.
    Spread { centre: [f64; 2], from: f64, now: f64 },
    /// The selection turned about its centre.
    Rotate { centre: [f64; 2], from: f64, now: f64 },
}

/// The three tools' settings and state.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SettleState {
    pub area: AreaMode,
    pub draws: Draws,
    /// The Village Pack new villages are made with.
    pub village_pack: String,
    pub places: Places,
    /// The Architecture Pack and type of the next building.
    pub arch_pack: String,
    pub style: String,
    /// A random type of `styles` for each building placed.
    pub random: bool,
    pub styles: Vec<String>,
    /// Its size in cells: across, deep, floors.
    pub across: i32,
    pub deep: i32,
    pub floors: i32,
    pub wealth: f32,
    /// Quarter turns of the next building.
    pub turns: u8,
    pub wall_height: i32,
    pub wall_thickness: i32,
    /// What the Selection tool holds.
    #[serde(skip)]
    pub selected: Vec<Item>,
    #[serde(skip)]
    pub gesture: Option<Gesture>,
    /// A wall's points clicked so far.
    #[serde(skip)]
    pub points: Vec<[i32; 3]>,
    /// What was copied.
    #[serde(skip)]
    pub clipboard: (Vec<Building>, Vec<Wall>),
    /// A building to open in the Building Designer.
    #[serde(skip)]
    pub open_designer: Option<Id>,
    /// The draw of the next random type.
    #[serde(skip)]
    pub draw: u64,
}

impl Default for SettleState {
    fn default() -> Self {
        Self {
            area: AreaMode::Rectangle,
            draws: Draws::Village,
            village_pack: GAME_VILLAGES[0].into(),
            places: Places::Building,
            arch_pack: PREVIEW_PACK.into(),
            style: STYLES[0].into(),
            random: false,
            styles: vec!["House".into(), "Farmhouse".into(), "Workshop".into()],
            across: 2,
            deep: 1,
            floors: 1,
            wealth: 2.0,
            turns: 0,
            wall_height: 5,
            wall_thickness: 1,
            selected: Vec::new(),
            gesture: None,
            points: Vec::new(),
            clipboard: Default::default(),
            open_designer: None,
            draw: 0,
        }
    }
}

/// Whether `tool` is one of the three.
pub fn is_settle(tool: Tool) -> bool {
    matches!(tool, Tool::Selection | Tool::VillagePlan | Tool::BuildingPlace)
}

/// The cells of a building of type `style`, `across` × `deep` cells,
/// `floors` high.
pub fn style_cells(style: &str, across: i32, deep: i32, floors: i32) -> Vec<Cell> {
    let (across, deep, floors) = (across.clamp(1, 6), deep.clamp(1, 6), floors.clamp(1, 6));
    let mut out = Vec::new();
    let mut put = |at: [i32; 3], kind: CellKind| out.push(Cell { at, kind });
    match style {
        "Tower" => {
            for y in 0..floors + 2 {
                put([0, y, 0], CellKind::Room);
            }
        }
        "Market stall" => {
            for x in 0..across {
                put([x, 0, 0], CellKind::Canopy);
            }
        }
        "Chapel" => {
            for z in 0..deep.max(3) {
                put([0, 0, z], CellKind::Room);
            }
            put([0, 1, deep.max(3) - 1], CellKind::Room);
            put([0, 2, deep.max(3) - 1], CellKind::Room);
        }
        _ => {
            for y in 0..floors {
                for x in 0..across {
                    for z in 0..deep {
                        put([x, y, z + 1], CellKind::Room);
                    }
                }
            }
            match style {
                "Farmhouse" => {
                    for x in 0..across {
                        put([x, 0, 0], CellKind::Garden);
                    }
                }
                "Workshop" => put([0, 0, 0], CellKind::Canopy),
                _ => {}
            }
            // A house's front starts at its first row of rooms.
            if !matches!(style, "Farmhouse" | "Workshop") {
                for c in &mut out {
                    c.at[2] -= 1;
                }
            }
        }
    }
    out
}

/// A number drawn from three: the same three, the same number.
fn hash(a: i32, b: i32, c: i32) -> u32 {
    let mut h = (a as u32 as u64) ^ ((b as u32 as u64) << 21) ^ ((c as u32 as u64) << 42) ^ 0x9e37_79b9_7f4a_7c15;
    h = (h ^ (h >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    h = (h ^ (h >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    (h ^ (h >> 31)) as u32
}

/// The height of the land's top at column `(x, z)`: where a building's
/// floor goes.
fn ground(doc: &Document, x: i32, z: i32) -> i32 {
    massif_core::ops::height_at(doc.dimension(), 0, x, z, massif_core::ops::Surface::Top).map_or(64, |h| h.floor() as i32 - 1)
}

/// The settlements of the dimension shown.
fn current(doc: &Document) -> Settlements {
    (*doc.dimension().settlements).clone()
}

/// Make `s` the dimension's settlements, as one step to undo `label`.
pub fn commit(doc: &mut Document, label: &str, s: Settlements) -> bool {
    if *doc.dimension().settlements == s {
        return false;
    }
    let dim = doc.dim;
    doc.history.begin(label.to_owned(), dim);
    {
        let mut edit = doc.history.edit(&mut doc.world, 0);
        edit.set_settlements(s);
    }
    doc.commit();
    true
}

/// The building the Building tool would place at column `(x, z)` (its
/// footprint's middle there).
pub fn next_building(doc: &Document, tools: &ToolState, id: Id, x: i32, z: i32) -> Building {
    let st = &tools.settle;
    let style = if st.random && !st.styles.is_empty() {
        let k = (hash(st.draw as i32, id as i32, 77) % st.styles.len() as u32) as usize;
        st.styles[k].clone()
    } else {
        st.style.clone()
    };
    let source = if st.arch_pack.starts_with("structure:") {
        BuildingSource::Structure { asset: st.arch_pack.trim_start_matches("structure:").to_owned() }
    } else {
        BuildingSource::Architecture { pack: st.arch_pack.clone(), style: style.clone() }
    };
    let mut b = Building::new(id, [x, 0, z], source);
    b.cells = style_cells(&style, st.across, st.deep, st.floors);
    b.turns = st.turns % 4;
    b.seed = hash(x, z, id as i32) as u64;
    b.params.insert("wealth".into(), st.wealth);
    let f = b.footprint();
    b.origin[0] -= (f.max[0] - f.min[0] + 1) / 2;
    b.origin[2] -= (f.max[1] - f.min[1] + 1) / 2;
    let c = b.footprint().centre();
    b.origin[1] = ground(doc, c[0] as i32, c[1] as i32);
    b
}

/// The pointer pressed on the map at `at` (blocks; `pointer` on the
/// screen).
pub fn press(doc: &mut Document, tools: &mut ToolState, at: (f64, f64), pointer: Pos2, screen: &dyn Fn(f64, f64) -> Pos2, shift: bool, secondary: bool) -> Feedback {
    let p = [at.0, at.1];
    let s = current(doc);
    match tools.tool {
        Tool::VillagePlan => {
            if secondary {
                return None;
            }
            // A click on a village or district selects it, for its tree.
            if let Some(item) = s.hit(at.0, at.1).filter(|i| matches!(i, Item::Village(_) | Item::District(_)))
                && (tools.settle.draws == Draws::Village || matches!(item, Item::District(_)))
            {
                tools.settle.selected = vec![item];
            }
            tools.settle.gesture = Some(match tools.settle.area {
                AreaMode::Rectangle => Gesture::Area { from: p, to: p },
                AreaMode::Lasso => Gesture::Lasso(vec![[at.0.floor() as i32, at.1.floor() as i32]]),
            });
            None
        }
        Tool::BuildingPlace => match tools.settle.places {
            Places::Building if !secondary => {
                let mut s = s;
                let id = s.take_id();
                let b = next_building(doc, tools, id, at.0.floor() as i32, at.1.floor() as i32);
                let name = b.source.label().to_owned();
                if let Some(o) = s.buildings.iter().find(|o| o.footprint().overlaps(&b.footprint())) {
                    let other = if o.name.is_empty() { o.source.label().to_owned() } else { o.name.clone() };
                    return Some(tr!("Not placed: it would stand on {other}", other));
                }
                s.buildings.push(b);
                s.settle(id);
                tools.settle.draw = tools.settle.draw.wrapping_add(1);
                commit(doc, &tr!("Place {name}", name = name.clone()), s);
                tools.settle.selected = vec![Item::Building(id)];
                Some(tr!("{name} placed", name))
            }
            Places::Building => None,
            Places::Wall => {
                let (x, z) = (at.0.floor() as i32, at.1.floor() as i32);
                let near_last = tools.settle.points.last().is_some_and(|l| screen(l[0] as f64 + 0.5, l[2] as f64 + 0.5).distance(pointer) < 8.0);
                if secondary || near_last {
                    return finish_wall(doc, tools);
                }
                tools.settle.points.push([x, ground(doc, x, z) + 1, z]);
                None
            }
        },
        Tool::Selection => {
            if secondary {
                return None;
            }
            // The transform box's handles first.
            if let Some(f) = selection_bounds(&s, &tools.settle.selected) {
                let r = screen_rect(screen, f);
                let c = f.centre();
                // The handles stand on the box drawn 4 points out: inside
                // the footprints, a press takes what is there instead.
                let r = r.expand(4.0);
                let outside = !r.shrink(4.0).contains(pointer);
                let corner = outside && [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()].into_iter().any(|q| q.distance(pointer) < 7.0);
                if outside && rotate_handle(r).distance(pointer) < 9.0 {
                    let a = (at.1 - c[1]).atan2(at.0 - c[0]);
                    tools.settle.gesture = Some(Gesture::Rotate { centre: c, from: a, now: a });
                    return None;
                }
                if corner {
                    let d = ((at.0 - c[0]).powi(2) + (at.1 - c[1]).powi(2)).sqrt().max(1.0);
                    tools.settle.gesture = Some(Gesture::Spread { centre: c, from: d, now: d });
                    return None;
                }
            }
            match s.hit(at.0, at.1) {
                Some(item) => {
                    if shift {
                        if let Some(k) = tools.settle.selected.iter().position(|i| *i == item) {
                            tools.settle.selected.remove(k);
                        } else {
                            tools.settle.selected.push(item);
                        }
                    } else if !tools.settle.selected.contains(&item) {
                        tools.settle.selected = vec![item];
                    }
                    if tools.settle.selected.contains(&item) {
                        tools.settle.gesture = Some(Gesture::Move { from: p, to: p });
                    }
                }
                None => {
                    if !shift {
                        tools.settle.selected.clear();
                    }
                    tools.settle.gesture = Some(Gesture::Pick { from: p, to: p, add: shift });
                }
            }
            None
        }
        _ => None,
    }
}

/// How far above the box the turning handle stands, in points.
const ROTATE_OFF: f32 = 22.0;

fn rotate_handle(r: Rect) -> Pos2 {
    r.center_top() - vec2(0.0, ROTATE_OFF)
}

fn screen_rect(screen: &dyn Fn(f64, f64) -> Pos2, f: Footprint) -> Rect {
    Rect::from_two_pos(screen(f.min[0] as f64, f.min[1] as f64), screen(f.max[0] as f64 + 1.0, f.max[1] as f64 + 1.0))
}

/// The box of the items selected.
pub fn selection_bounds(s: &Settlements, items: &[Item]) -> Option<Footprint> {
    let corners: Vec<[i32; 2]> = items.iter().filter_map(|i| s.bounds_of(*i)).flat_map(|f| [f.min, f.max]).collect();
    bounds(&corners)
}

/// A gesture under way.
pub fn dragging(tools: &ToolState) -> bool {
    tools.settle.gesture.is_some()
}

/// The pointer, held, at `at`.
pub fn drag(tools: &mut ToolState, at: (f64, f64)) {
    let p = [at.0, at.1];
    match &mut tools.settle.gesture {
        Some(Gesture::Area { to, .. } | Gesture::Pick { to, .. } | Gesture::Move { to, .. }) => *to = p,
        Some(Gesture::Lasso(points)) => {
            let q = [at.0.floor() as i32, at.1.floor() as i32];
            if points.last().is_none_or(|l| (l[0] - q[0]).abs() + (l[1] - q[1]).abs() >= 3) {
                points.push(q);
            }
        }
        Some(Gesture::Spread { centre, now, .. }) => *now = ((at.0 - centre[0]).powi(2) + (at.1 - centre[1]).powi(2)).sqrt().max(1.0),
        Some(Gesture::Rotate { centre, now, .. }) => *now = (at.1 - centre[1]).atan2(at.0 - centre[0]),
        None => {}
    }
}

/// Quarter turns of a turn by `from` → `now` radians.
fn quarter_turns(from: f64, now: f64) -> u8 {
    let d = (now - from).to_degrees();
    ((d / 90.0).round() as i32).rem_euclid(4) as u8
}

/// The buildings of the items: those named, and those of the villages and
/// districts named.
fn buildings_of(s: &Settlements, items: &[Item]) -> Vec<Id> {
    let mut out: Vec<Id> = Vec::new();
    for i in items {
        match *i {
            Item::Building(id) => out.push(id),
            Item::Village(v) => out.extend(s.buildings.iter().filter(|b| b.village == Some(v)).map(|b| b.id)),
            Item::District(d) => out.extend(s.buildings.iter().filter(|b| b.district == Some(d)).map(|b| b.id)),
            Item::Wall(_) => {}
        }
    }
    out.sort_unstable();
    out.dedup();
    out
}

/// The settlements as the gesture under way would leave them.
pub fn transformed(doc: &Document, tools: &ToolState) -> Option<Settlements> {
    let mut s = current(doc);
    let sel = &tools.settle.selected;
    match tools.settle.gesture.as_ref()? {
        Gesture::Move { from, to } => {
            let (dx, dz) = ((to[0] - from[0]).round() as i32, (to[1] - from[1]).round() as i32);
            let movable: Vec<Item> = sel.iter().copied().filter(|i| !s.is_locked(*i)).collect();
            s.translate_with(&movable, dx, dz, |x, z| Some(ground(doc, x, z)));
        }
        Gesture::Spread { from, now, .. } => s.spread(&buildings_of(&s, sel), (now / from).clamp(0.25, 4.0)),
        Gesture::Rotate { from, now, .. } => s.rotate(&buildings_of(&s, sel), quarter_turns(*from, *now)),
        _ => return None,
    }
    // Moved buildings sit on the land where they land.
    let ids = buildings_of(&s, sel);
    for id in ids {
        let c = s.building(id).map(|b| b.footprint().centre());
        if let (Some(c), Some(b)) = (c, s.building_mut(id)) {
            b.origin[1] = ground(doc, c[0] as i32, c[1] as i32);
        }
    }
    Some(s)
}

/// The pointer let go.
pub fn release(doc: &mut Document, tools: &mut ToolState) -> Feedback {
    let gesture = tools.settle.gesture.clone()?;
    let after = transformed(doc, tools);
    tools.settle.gesture = None;
    let mut s = current(doc);
    match gesture {
        Gesture::Area { from, to } => {
            let (x0, z0) = (from[0].min(to[0]).floor() as i32, from[1].min(to[1]).floor() as i32);
            let (x1, z1) = (from[0].max(to[0]).floor() as i32, from[1].max(to[1]).floor() as i32);
            if x1 - x0 < 8 || z1 - z0 < 8 {
                return None;
            }
            new_area(doc, tools, &mut s, vec![[x0, z0], [x1 + 1, z0], [x1 + 1, z1 + 1], [x0, z1 + 1]])
        }
        Gesture::Lasso(points) => {
            if points.len() < 3 || bounds(&points).is_none_or(|f| f.max[0] - f.min[0] < 8 || f.max[1] - f.min[1] < 8) {
                return None;
            }
            new_area(doc, tools, &mut s, points)
        }
        Gesture::Pick { from, to, add } => {
            let a = Footprint { min: [from[0].min(to[0]).floor() as i32, from[1].min(to[1]).floor() as i32], max: [from[0].max(to[0]).floor() as i32, from[1].max(to[1]).floor() as i32] };
            if a.max[0] - a.min[0] < 2 && a.max[1] - a.min[1] < 2 {
                return None;
            }
            let found: Vec<Item> = s.buildings.iter().filter(|b| b.footprint().overlaps(&a)).map(|b| Item::Building(b.id)).chain(s.walls.iter().filter(|w| w.footprint().is_some_and(|f| f.overlaps(&a))).map(|w| Item::Wall(w.id))).collect();
            if !add {
                tools.settle.selected.clear();
            }
            for i in found {
                if !tools.settle.selected.contains(&i) {
                    tools.settle.selected.push(i);
                }
            }
            let n = tools.settle.selected.len();
            Some(tr!("{n} selected", n))
        }
        Gesture::Move { .. } | Gesture::Spread { .. } | Gesture::Rotate { .. } => {
            let after = after?;
            let label = match gesture {
                Gesture::Move { .. } => tr!("Move"),
                Gesture::Spread { .. } => tr!("Spread"),
                _ => tr!("Turn"),
            };
            commit(doc, label, after).then(|| label.to_owned())
        }
    }
}

/// A village, or a district of the village selected (or the one it lies
/// in), of outline `outline`.
fn new_area(doc: &mut Document, tools: &mut ToolState, s: &mut Settlements, outline: Vec<[i32; 2]>) -> Feedback {
    match tools.settle.draws {
        Draws::Village => {
            let id = s.take_id();
            let n = s.villages.len() + 1;
            let name = format!("{} {n}", tr!("Village"));
            s.villages.push(Village { id, name: name.clone(), outline, districts: Vec::new(), pack: Some(tools.settle.village_pack.clone()), seed: id as u64, locked: false });
            // Buildings already there join it.
            let ids: Vec<Id> = s.buildings.iter().map(|b| b.id).collect();
            for b in ids {
                s.settle(b);
            }
            commit(doc, &tr!("Add {name}", name = name.clone()), s.clone());
            tools.settle.selected = vec![Item::Village(id)];
            Some(tr!("{name} drawn: draw its districts, or fill it", name))
        }
        Draws::District => {
            let mid = bounds(&outline).map(|f| f.centre()).unwrap_or_default();
            let target = tools.settle.selected.iter().find_map(|i| match *i {
                Item::Village(v) => Some(v),
                Item::District(d) => s.district(d).map(|(v, _)| v.id),
                _ => None,
            });
            let Some(vid) = target.or_else(|| s.village_at(mid[0], mid[1]).map(|v| v.id)) else {
                return Some(tr!("Draw a district inside a village").into());
            };
            let id = s.take_id();
            let v = s.village_mut(vid)?;
            let name = format!("{} {}", tr!("District"), v.districts.len() + 1);
            v.districts.push(District { id, name: name.clone(), outline });
            let ids: Vec<Id> = s.buildings.iter().map(|b| b.id).collect();
            for b in ids {
                s.settle(b);
            }
            commit(doc, &tr!("Add {name}", name = name.clone()), s.clone());
            tools.settle.selected = vec![Item::District(id)];
            Some(tr!("{name} drawn", name))
        }
    }
}

/// Lay the wall clicked so far.
fn finish_wall(doc: &mut Document, tools: &mut ToolState) -> Feedback {
    let points = std::mem::take(&mut tools.settle.points);
    if points.len() < 2 {
        return None;
    }
    let mut s = current(doc);
    let id = s.take_id();
    let village = s.place_of(points[0][0] as f64, points[0][2] as f64).0;
    let mut wall = Wall { id, village, points, height: tools.settle.wall_height, thickness: tools.settle.wall_thickness, locked: false };
    // Each point a block below the land's top, so that it stands on it.
    for p in &mut wall.points {
        p[1] -= 1;
    }
    let n = wall.columns().len();
    s.walls.push(wall);
    commit(doc, tr!("Lay a wall"), s);
    tools.settle.selected = vec![Item::Wall(id)];
    Some(tr!("A wall of {n} blocks laid", n))
}

/// Fill village `vid` with buildings of the preview, on a grid, around
/// those there are.
pub fn fill_village(doc: &mut Document, tools: &mut ToolState, vid: Id) -> Feedback {
    let mut s = current(doc);
    let v = s.village(vid)?.clone();
    let f = bounds(&v.outline)?;
    let step = 16;
    let mut added = 0;
    let saved = (tools.settle.random, tools.settle.styles.clone(), tools.settle.turns);
    tools.settle.random = true;
    if tools.settle.styles.is_empty() {
        tools.settle.styles = vec!["House".into()];
    }
    let mut z = f.min[1] + step / 2;
    while z < f.max[1] {
        let mut x = f.min[0] + step / 2;
        while x < f.max[0] {
            let h = hash(x, z, v.seed as i32);
            let (jx, jz) = ((h % 5) as i32 - 2, (h / 5 % 5) as i32 - 2);
            let (bx, bz) = (x + jx, z + jz);
            if inside(&v.outline, bx as f64, bz as f64) {
                tools.settle.turns = (h / 25 % 4) as u8;
                let id = s.take_id();
                let b = next_building(doc, tools, id, bx, bz);
                let fp = b.footprint();
                let corners_in = [fp.min, fp.max, [fp.min[0], fp.max[1]], [fp.max[0], fp.min[1]]].iter().all(|c| inside(&v.outline, c[0] as f64 + 0.5, c[1] as f64 + 0.5));
                if corners_in && !s.buildings.iter().any(|o| o.footprint().grown(2).overlaps(&fp)) {
                    s.buildings.push(b);
                    s.settle(id);
                    added += 1;
                }
                tools.settle.draw = tools.settle.draw.wrapping_add(1);
            }
            x += step;
        }
        z += step;
    }
    (tools.settle.random, tools.settle.styles, tools.settle.turns) = saved;
    commit(doc, &tr!("Fill {name}", name = v.name.clone()), s);
    Some(tr!("{n} buildings placed in {name} (preview)", n = added, name = v.name))
}

/// Keys over the map: R turns, Delete deletes, copy and paste, Escape lets
/// go, Enter ends a wall.
pub fn keys(ctx: &egui::Context, doc: &mut Document, tools: &mut ToolState, hover: Option<(f64, f64)>) -> Feedback {
    if ctx.memory(|m| m.focused().is_some()) {
        return None;
    }
    let turn = if crate::keymap::take(ctx, crate::keymap::Action::ObjectTurn).is_some() {
        1
    } else if crate::keymap::take(ctx, crate::keymap::Action::ObjectTurnBack).is_some() {
        3
    } else {
        0
    };
    let (del, esc, enter, copy, cut, paste) = ctx.input(|i| {
        let copy = i.events.iter().any(|e| matches!(e, egui::Event::Copy));
        let cut = i.events.iter().any(|e| matches!(e, egui::Event::Cut));
        let paste = i.events.iter().any(|e| matches!(e, egui::Event::Paste(_)));
        (i.key_pressed(egui::Key::Delete) || i.key_pressed(egui::Key::Backspace), i.key_pressed(egui::Key::Escape), i.key_pressed(egui::Key::Enter), copy, cut, paste)
    });
    let r_key = ctx.input(|i| i.key_pressed(egui::Key::R) && !i.modifiers.any());
    match tools.tool {
        Tool::BuildingPlace => {
            if turn > 0 || r_key {
                tools.settle.turns = (tools.settle.turns + if turn > 0 { turn } else { 1 }) % 4;
            }
            if esc {
                tools.settle.points.clear();
            }
            if enter {
                return finish_wall(doc, tools);
            }
            None
        }
        Tool::Selection | Tool::VillagePlan => {
            if esc {
                if tools.settle.gesture.take().is_none() {
                    tools.settle.selected.clear();
                }
                return None;
            }
            if tools.tool == Tool::VillagePlan {
                return if del { delete(doc, tools) } else { None };
            }
            if (turn > 0 || r_key) && !tools.settle.selected.is_empty() {
                let mut s = current(doc);
                s.rotate(&buildings_of(&s, &tools.settle.selected), if turn > 0 { turn } else { 1 });
                commit(doc, tr!("Turn"), s);
                return Some(tr!("Turned a quarter").into());
            }
            if copy || cut {
                let s = current(doc);
                let ids = buildings_of(&s, &tools.settle.selected);
                let walls: Vec<Wall> = tools.settle.selected.iter().filter_map(|i| if let Item::Wall(w) = i { s.wall(*w).cloned() } else { None }).collect();
                tools.settle.clipboard = (ids.iter().filter_map(|id| s.building(*id).cloned()).collect(), walls);
                let n = tools.settle.clipboard.0.len() + tools.settle.clipboard.1.len();
                if cut {
                    return delete(doc, tools);
                }
                return Some(tr!("{n} copied", n));
            }
            if paste {
                return paste_at(doc, tools, hover);
            }
            if del {
                return delete(doc, tools);
            }
            None
        }
        _ => None,
    }
}

/// Paste what was copied, its middle at `at` (or beside where it was).
pub fn paste_at(doc: &mut Document, tools: &mut ToolState, at: Option<(f64, f64)>) -> Feedback {
    let (bs, ws) = tools.settle.clipboard.clone();
    if bs.is_empty() && ws.is_empty() {
        return None;
    }
    let corners: Vec<[i32; 2]> = bs.iter().map(|b| b.footprint()).chain(ws.iter().filter_map(|w| w.footprint())).flat_map(|f| [f.min, f.max]).collect();
    let f = bounds(&corners)?;
    let c = f.centre();
    let (dx, dz) = match at {
        Some((x, z)) => ((x - c[0]).round() as i32, (z - c[1]).round() as i32),
        None => (f.max[0] - f.min[0] + 4, 0),
    };
    let mut s = current(doc);
    let items = s.duplicate(&bs, &ws, dx, dz);
    for i in &items {
        if let Item::Building(id) = *i {
            let c = s.building(id).map(|b| b.footprint().centre());
            if let (Some(c), Some(b)) = (c, s.building_mut(id)) {
                b.origin[1] = ground(doc, c[0] as i32, c[1] as i32);
            }
        }
    }
    let n = items.len();
    commit(doc, tr!("Paste"), s);
    tools.settle.selected = items;
    Some(tr!("{n} pasted", n))
}

/// Delete what is selected (locked items stay).
pub fn delete(doc: &mut Document, tools: &mut ToolState) -> Feedback {
    if tools.settle.selected.is_empty() {
        return None;
    }
    let mut s = current(doc);
    let n = s.remove(&tools.settle.selected);
    let kept = tools.settle.selected.len() - n;
    tools.settle.selected.retain(|i| s.is_locked(*i));
    if n > 0 {
        commit(doc, tr!("Delete"), s);
    }
    Some(if kept > 0 { tr!("{n} deleted, {kept} locked kept", n, kept) } else { tr!("{n} deleted", n) })
}

// ------------------------------------------------------------- drawing --

/// The villages, districts, buildings and walls over the 2D map, the
/// selection and its transform box, and what the tool in hand would do.
pub fn draw(ui: &Ui, painter: &egui::Painter, screen: &dyn Fn(f64, f64) -> Pos2, hover: Option<(f64, f64)>, doc: &Document, tools: &ToolState) {
    let pal = Palette::of(ui);
    let s = &doc.dimension().settlements;
    let active = is_settle(tools.tool);
    let accent = pal.accent;
    let line = |pts: &[[i32; 2]]| -> Vec<Pos2> { pts.iter().map(|p| screen(p[0] as f64, p[1] as f64)).collect() };
    let font = egui::FontId::proportional(12.0);
    let selected = |i: Item| tools.settle.selected.contains(&i) && active;
    for v in &s.villages {
        let pts = line(&v.outline);
        let width = if selected(Item::Village(v.id)) { 2.5 } else { 1.5 };
        let col = if active { accent } else { accent.gamma_multiply(0.6) };
        painter.add(egui::Shape::closed_line(pts.clone(), Stroke::new(width, col)));
        for d in &v.districts {
            let dp = line(&d.outline);
            let w = if selected(Item::District(d.id)) { 2.0 } else { 1.0 };
            painter.add(egui::Shape::dashed_line(&[dp.clone(), vec![dp[0]]].concat(), Stroke::new(w, col.gamma_multiply(0.8)), 6.0, 4.0));
            if let Some(f) = bounds(&d.outline) {
                let c = f.centre();
                painter.text(screen(c[0], c[1]), egui::Align2::CENTER_CENTER, &d.name, egui::FontId::proportional(11.0), col.gamma_multiply(0.9));
            }
        }
        if let Some(top) = pts.iter().min_by(|a, b| (a.y, a.x).partial_cmp(&(b.y, b.x)).unwrap_or(std::cmp::Ordering::Equal)) {
            let mut name = v.name.clone();
            if v.locked {
                name = format!("{} {name}", theme::glyph(Icon::Lock));
            }
            let galley = painter.layout_no_wrap(name, font.clone(), pal.text);
            let r = Rect::from_min_size(*top - vec2(0.0, galley.size().y + 8.0), galley.size() + vec2(12.0, 4.0));
            painter.rect_filled(r, theme::MIN_RADIUS, pal.panel.gamma_multiply(0.9));
            painter.galley(r.min + vec2(6.0, 2.0), galley, pal.text);
        }
    }
    // Buildings and walls as the gesture would leave them.
    let moved = transformed(doc, tools);
    let shown: &Settlements = moved.as_ref().unwrap_or(s);
    for b in &shown.buildings {
        let f = b.footprint();
        let r = Rect::from_two_pos(screen(f.min[0] as f64, f.min[1] as f64), screen(f.max[0] as f64 + 1.0, f.max[1] as f64 + 1.0));
        let sel = selected(Item::Building(b.id));
        painter.rect(r, 1.0, accent.gamma_multiply(if sel { 0.45 } else { 0.18 }), Stroke::new(if sel { 2.0 } else { 1.0 }, accent), StrokeKind::Inside);
        // Its front: where the door is (the cells' north side before turning).
        let (lo, _) = b.cell_bounds();
        if let Some(c) = b.cells.iter().filter(|c| c.at[1] == lo[1] && c.kind == CellKind::Room).min_by_key(|c| (c.at[2], c.at[0])) {
            let lx = (c.at[0] - lo[0]) * b.cell[0] + b.cell[0] / 2;
            let lz = (c.at[2] - lo[2]) * b.cell[2];
            let [x, z] = b.to_world(lx, lz);
            painter.circle_filled(screen(x as f64 + 0.5, z as f64 + 0.5), (r.width().min(r.height()) * 0.08).clamp(2.0, 5.0), pal.text);
        }
        if b.locked && r.width() > 18.0 {
            painter.text(r.center(), egui::Align2::CENTER_CENTER, theme::glyph(Icon::Lock), egui::FontId::proportional(11.0), pal.text);
        }
    }
    for w in &shown.walls {
        let pts: Vec<Pos2> = w.points.iter().map(|p| screen(p[0] as f64 + 0.5, p[2] as f64 + 0.5)).collect();
        let sel = selected(Item::Wall(w.id));
        painter.add(egui::Shape::line(pts, Stroke::new(if sel { 5.0 } else { 3.5 }, if sel { accent } else { pal.text.gamma_multiply(0.75) })));
    }
    if !active {
        return;
    }
    // The transform box.
    if tools.tool == Tool::Selection && let Some(f) = selection_bounds(shown, &tools.settle.selected) {
        let r = screen_rect(screen, f).expand(4.0);
        painter.rect_stroke(r, theme::MIN_RADIUS, Stroke::new(1.0, accent), StrokeKind::Outside);
        for q in [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom()] {
            let h = Rect::from_center_size(q, vec2(8.0, 8.0));
            painter.rect(h, 2.0, pal.panel, Stroke::new(1.5, accent), StrokeKind::Inside);
        }
        let rh = rotate_handle(r);
        painter.line_segment([r.center_top(), rh], Stroke::new(1.0, accent));
        painter.circle(rh, 5.5, pal.panel, Stroke::new(1.5, accent));
        if let Some(Gesture::Rotate { from, now, .. }) = &tools.settle.gesture {
            painter.text(rh - vec2(0.0, 14.0), egui::Align2::CENTER_CENTER, format!("{}°", quarter_turns(*from, *now) as u32 * 90), font.clone(), pal.text);
        }
    }
    match &tools.settle.gesture {
        Some(Gesture::Area { from, to } | Gesture::Pick { from, to, .. }) => {
            let r = Rect::from_two_pos(screen(from[0], from[1]), screen(to[0], to[1]));
            painter.rect(r, 0.0, accent.gamma_multiply(0.08), Stroke::new(1.5, accent), StrokeKind::Inside);
        }
        Some(Gesture::Lasso(points)) => {
            painter.add(egui::Shape::line(line(points), Stroke::new(1.5, accent)));
        }
        _ => {}
    }
    // The building in hand, under the pointer.
    if tools.tool == Tool::BuildingPlace {
        match tools.settle.places {
            Places::Building => {
                if let Some((x, z)) = hover {
                    let b = next_building(doc, tools, u32::MAX, x.floor() as i32, z.floor() as i32);
                    let f = b.footprint();
                    let clash = s.buildings.iter().any(|o| o.footprint().overlaps(&f));
                    let col = if clash { pal.danger } else { accent };
                    let r = screen_rect(screen, f);
                    painter.rect(r, 1.0, col.gamma_multiply(0.25), Stroke::new(1.5, col), StrokeKind::Inside);
                    // Its cells' grid.
                    let [cw, _, cd] = b.cell;
                    let (w, d) = ((f.max[0] - f.min[0] + 1) / cw.max(1), (f.max[1] - f.min[1] + 1) / cd.max(1));
                    let (w, d) = if b.turns % 2 == 1 { ((f.max[0] - f.min[0] + 1) / cd.max(1), (f.max[1] - f.min[1] + 1) / cw.max(1)) } else { (w, d) };
                    for i in 1..w {
                        let xx = r.left() + r.width() * i as f32 / w as f32;
                        painter.line_segment([pos2(xx, r.top()), pos2(xx, r.bottom())], Stroke::new(0.5, col.gamma_multiply(0.6)));
                    }
                    for i in 1..d {
                        let zz = r.top() + r.height() * i as f32 / d as f32;
                        painter.line_segment([pos2(r.left(), zz), pos2(r.right(), zz)], Stroke::new(0.5, col.gamma_multiply(0.6)));
                    }
                    let label = format!("{} · {}×{}", b.source.label(), f.max[0] - f.min[0] + 1, f.max[1] - f.min[1] + 1);
                    painter.text(r.center_bottom() + vec2(0.0, 10.0), egui::Align2::CENTER_CENTER, label, font, pal.text);
                }
            }
            Places::Wall => {
                let mut pts: Vec<Pos2> = tools.settle.points.iter().map(|p| screen(p[0] as f64 + 0.5, p[2] as f64 + 0.5)).collect();
                if let (Some((x, z)), false) = (hover, pts.is_empty()) {
                    pts.push(screen(x.floor() + 0.5, z.floor() + 0.5));
                }
                for p in &pts {
                    painter.circle_filled(*p, 3.0, accent);
                }
                painter.add(egui::Shape::line(pts, Stroke::new(3.0, accent.gamma_multiply(0.8))));
            }
        }
    }
}

// ------------------------------------------------------- tool settings --

/// "Preview": what the engine does behind this is a placeholder.
pub fn preview_chip(ui: &mut Ui) {
    let pal = Palette::of(ui);
    egui::Frame::new().fill(pal.header).corner_radius(theme::MIN_RADIUS).inner_margin(egui::Margin::symmetric(6, 1)).show(ui, |ui| {
        ui.label(RichText::new(tr!("Preview")).size(10.5).color(pal.weak));
    });
}

fn heading(ui: &mut Ui, icon: Icon, title: &str) {
    ui.horizontal_wrapped(|ui| {
        section(ui, icon, title);
        preview_chip(ui);
    });
}

/// The Architecture Packs installed, Massif's Preview pack first.
fn arch_packs() -> Vec<(String, String)> {
    let mut out = vec![(PREVIEW_PACK.to_owned(), tr!("Massif Preview").to_owned())];
    out.extend(crate::workshop::installed(massif_core::package::Kind::ArchitecturePack).into_iter().map(|i| (i.id.to_string(), i.name)));
    out
}

/// The Village Packs: the game's own, then those installed.
fn village_packs() -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = GAME_VILLAGES.iter().map(|n| (n.to_string(), format!("{n} ({})", tr!("game")))).collect();
    out.extend(crate::workshop::installed(massif_core::package::Kind::VillagePack).into_iter().map(|i| (i.id.to_string(), i.name)));
    out
}

fn pack_label(list: &[(String, String)], id: &str) -> String {
    list.iter().find(|p| p.0 == id).map_or_else(|| id.to_owned(), |p| p.1.clone())
}

/// Tool Settings of the Village, Building and Selection tools.
pub fn settings(ui: &mut Ui, tools: &mut ToolState, doc: &mut Document) -> Feedback {
    match tools.tool {
        Tool::VillagePlan => village_settings(ui, tools, doc),
        Tool::BuildingPlace => building_settings(ui, tools, doc),
        _ => selection_settings(ui, tools, doc),
    }
}

fn village_settings(ui: &mut Ui, tools: &mut ToolState, doc: &mut Document) -> Feedback {
    heading(ui, Icon::Castle, tr!("Village"));
    let mut note = None;
    widgets::well(ui, |ui| {
        widgets::row(ui, tr!("Draw"), |ui| {
            let on = [tools.settle.draws == Draws::Village, tools.settle.draws == Draws::District];
            if let Some(k) = widgets::button_group(ui, "village draws", &[tr!("Village"), tr!("District")], &on) {
                tools.settle.draws = [Draws::Village, Draws::District][k];
            }
        });
        widgets::row(ui, tr!("Area"), |ui| {
            let on = [tools.settle.area == AreaMode::Rectangle, tools.settle.area == AreaMode::Lasso];
            if let Some(k) = widgets::button_group(ui, "village area", &[tr!("Rectangle"), tr!("Lasso")], &on) {
                tools.settle.area = [AreaMode::Rectangle, AreaMode::Lasso][k];
            }
        });
        widgets::row(ui, tr!("Pack"), |ui| {
            let packs = village_packs();
            widgets::combo("village pack").selected_text(pack_label(&packs, &tools.settle.village_pack)).width((ui.available_width() - ui.spacing().item_spacing.x).clamp(60.0, 170.0)).truncate().show_ui(ui, |ui| {
                for (id, name) in &packs {
                    ui.selectable_value(&mut tools.settle.village_pack, id.clone(), name);
                }
            });
        });
    });
    hint(ui, match (tools.settle.draws, tools.settle.area) {
        (Draws::Village, AreaMode::Rectangle) => tr!("Drag on the map to draw a village. Click one to list its districts and buildings."),
        (Draws::Village, AreaMode::Lasso) => tr!("Draw the village's outline, holding the button."),
        (Draws::District, _) => tr!("Draw a district inside the village selected."),
    });
    let vid = village_of(doc, &tools.settle.selected);
    if let Some(vid) = vid {
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if button(ui, theme::with_icon(Icon::House, tr!("Fill with buildings"))).on_hover_text(tr!("Places buildings of the Preview pack on a grid, around those there are")).clicked() {
                note = fill_village(doc, tools, vid);
            }
            if button(ui, theme::with_icon(Icon::Trash2, tr!("Delete"))).clicked() {
                tools.settle.selected = vec![Item::Village(vid)];
                note = delete(doc, tools);
            }
        });
    }
    ui.add_space(6.0);
    if let Some(n) = outline_tree(ui, tools, doc) {
        note = Some(n);
    }
    note
}

/// The village of the first village or district selected, or of the
/// building selected.
fn village_of(doc: &Document, items: &[Item]) -> Option<Id> {
    let s = &doc.dimension().settlements;
    items.iter().find_map(|i| match *i {
        Item::Village(v) => Some(v),
        Item::District(d) => s.district(d).map(|(v, _)| v.id),
        Item::Building(b) => s.building(b).and_then(|b| b.village),
        Item::Wall(w) => s.wall(w).and_then(|w| w.village),
    })
}

/// The villages of the map as a tree: village → district → building,
/// buildings on their own last. A row clicked selects it.
pub fn outline_tree(ui: &mut Ui, tools: &mut ToolState, doc: &Document) -> Feedback {
    let s = doc.dimension().settlements.clone();
    section(ui, Icon::ListTree, tr!("Villages"));
    if s.is_empty() {
        hint(ui, tr!("No village or building on this map yet."));
        return None;
    }
    let pal = Palette::of(ui);
    let mut pick: Option<(Item, bool)> = None;
    let shift = ui.input(|i| i.modifiers.shift || i.modifiers.command);
    let mut row = |ui: &mut Ui, depth: usize, icon: Icon, text: String, detail: String, item: Item| {
        let on = tools.settle.selected.contains(&item);
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 22.0), egui::Sense::click());
        if on || resp.hovered() {
            ui.painter().rect_filled(r, theme::MIN_RADIUS, widgets::menu_row_fill(ui, on, resp.hovered()));
        }
        let x = r.left() + 6.0 + depth as f32 * 14.0;
        ui.painter().text(pos2(x, r.center().y), egui::Align2::LEFT_CENTER, theme::glyph(icon), egui::FontId::proportional(12.0), pal.weak);
        ui.painter().text(pos2(x + 18.0, r.center().y), egui::Align2::LEFT_CENTER, text, egui::FontId::proportional(12.5), pal.text);
        ui.painter().text(pos2(r.right() - 6.0, r.center().y), egui::Align2::RIGHT_CENTER, detail, egui::FontId::proportional(11.0), pal.weak);
        if resp.clicked() {
            pick = Some((item, shift));
        }
    };
    let name_of = |b: &Building| if b.name.is_empty() { b.source.label().to_owned() } else { b.name.clone() };
    for v in &s.villages {
        let n = s.buildings.iter().filter(|b| b.village == Some(v.id)).count();
        row(ui, 0, Icon::Castle, v.name.clone(), tr!("{n} buildings", n), Item::Village(v.id));
        for d in &v.districts {
            let n = s.buildings.iter().filter(|b| b.district == Some(d.id)).count();
            row(ui, 1, Icon::Landmark, d.name.clone(), n.to_string(), Item::District(d.id));
            for b in s.buildings.iter().filter(|b| b.district == Some(d.id)) {
                row(ui, 2, Icon::House, name_of(b), size_text(b), Item::Building(b.id));
            }
        }
        for b in s.buildings.iter().filter(|b| b.village == Some(v.id) && b.district.is_none()) {
            row(ui, 1, Icon::House, name_of(b), size_text(b), Item::Building(b.id));
        }
        for w in s.walls.iter().filter(|w| w.village == Some(v.id)) {
            row(ui, 1, Icon::BrickWall, tr!("Wall").to_owned(), tr!("{n} blocks", n = w.columns().len()), Item::Wall(w.id));
        }
    }
    let alone: Vec<&Building> = s.buildings.iter().filter(|b| b.village.is_none()).collect();
    let walls: Vec<&Wall> = s.walls.iter().filter(|w| w.village.is_none()).collect();
    if !alone.is_empty() || !walls.is_empty() {
        ui.label(RichText::new(tr!("On their own")).size(11.0).color(pal.weak));
        for b in alone {
            row(ui, 0, Icon::House, name_of(b), size_text(b), Item::Building(b.id));
        }
        for w in walls {
            row(ui, 0, Icon::BrickWall, tr!("Wall").to_owned(), tr!("{n} blocks", n = w.columns().len()), Item::Wall(w.id));
        }
    }
    let (item, add) = pick?;
    if add {
        if let Some(k) = tools.settle.selected.iter().position(|i| *i == item) {
            tools.settle.selected.remove(k);
        } else {
            tools.settle.selected.push(item);
        }
    } else {
        tools.settle.selected = vec![item];
    }
    None
}

fn size_text(b: &Building) -> String {
    let f = b.footprint();
    format!("{}×{}", f.max[0] - f.min[0] + 1, f.max[1] - f.min[1] + 1)
}

fn building_settings(ui: &mut Ui, tools: &mut ToolState, doc: &mut Document) -> Feedback {
    heading(ui, Icon::House, tr!("Building"));
    let st = &mut tools.settle;
    widgets::well(ui, |ui| {
        widgets::row(ui, tr!("Place"), |ui| {
            let on = [st.places == Places::Building, st.places == Places::Wall];
            if let Some(k) = widgets::button_group(ui, "building places", &[tr!("Building"), tr!("Wall")], &on) {
                st.places = [Places::Building, Places::Wall][k];
                st.points.clear();
            }
        });
    });
    ui.add_space(4.0);
    if st.places == Places::Wall {
        widgets::well(ui, |ui| {
            widgets::row(ui, tr!("Height"), |ui| {
                ui.add(Field::new(&mut st.wall_height, 2..=24).suffix(" blocks"));
            });
            widgets::row(ui, tr!("Thickness"), |ui| {
                ui.add(Field::new(&mut st.wall_thickness, 1..=5).suffix(" blocks"));
            });
        });
        hint(ui, tr!("Click the wall's points on the map; click the last again, right-click or press Enter to lay it. Escape drops it."));
        return None;
    }
    let packs = arch_packs();
    let structures: Vec<(String, String)> = crate::workshop::installed(massif_core::package::Kind::Structure).into_iter().map(|i| (format!("structure:{}", i.id), i.name)).collect();
    widgets::well(ui, |ui| {
        widgets::row(ui, tr!("Pack"), |ui| {
            let all: Vec<(String, String)> = packs.iter().chain(structures.iter()).cloned().collect();
            widgets::combo("arch pack").selected_text(pack_label(&all, &st.arch_pack)).width((ui.available_width() - ui.spacing().item_spacing.x).clamp(60.0, 170.0)).truncate().show_ui(ui, |ui| {
                for (id, name) in &packs {
                    ui.selectable_value(&mut st.arch_pack, id.clone(), name);
                }
                if !structures.is_empty() {
                    ui.separator();
                    for (id, name) in &structures {
                        ui.selectable_value(&mut st.arch_pack, id.clone(), name);
                    }
                }
            });
        });
        widgets::row(ui, tr!("Type"), |ui| {
            let on = [!st.random, st.random];
            if let Some(k) = widgets::button_group(ui, "building type mode", &[tr!("One"), tr!("Random")], &on) {
                st.random = k == 1;
            }
        });
        if !st.random {
            widgets::row(ui, "", |ui| {
                widgets::combo("building style").selected_text(tr_style(&st.style)).width((ui.available_width() - ui.spacing().item_spacing.x).clamp(60.0, 170.0)).truncate().show_ui(ui, |ui| {
                    for s in STYLES {
                        ui.selectable_value(&mut st.style, s.to_owned(), tr_style(s));
                    }
                });
            });
        }
    });
    if st.random {
        ui.add_space(4.0);
        hint(ui, tr!("Each building placed takes one of these types at random:"));
        ui.horizontal_wrapped(|ui| {
            for s in STYLES {
                let mut on = st.styles.iter().any(|x| x == s);
                if widgets::checkbox(ui, &mut on, tr_style(s)).changed() {
                    if on {
                        st.styles.push(s.to_owned());
                    } else {
                        st.styles.retain(|x| x != s);
                    }
                }
            }
        });
    }
    ui.add_space(4.0);
    widgets::well(ui, |ui| {
        widgets::row(ui, tr!("Across"), |ui| {
            ui.add(Field::new(&mut st.across, 1..=6).suffix(" cells"));
        });
        widgets::row(ui, tr!("Deep"), |ui| {
            ui.add(Field::new(&mut st.deep, 1..=6).suffix(" cells"));
        });
        widgets::row(ui, tr!("Floors"), |ui| {
            ui.add(Field::new(&mut st.floors, 1..=6));
        });
        widgets::row(ui, tr!("Wealth"), |ui| {
            ui.add(Field::new(&mut st.wealth, 1.0..=5.0).max_decimals(0));
        });
        widgets::row(ui, tr!("Turn"), |ui| {
            ui.label(format!("{}°", st.turns as u32 * 90));
            if button(ui, theme::with_icon(Icon::RotateCw, "")).on_hover_text(tr!("A quarter turn (R)")).clicked() {
                st.turns = (st.turns + 1) % 4;
            }
        });
    });
    hint(ui, tr!("Click the map to place it; R turns it. A building placed inside a village joins it, and its district."));
    ui.add_space(6.0);
    outline_tree(ui, tools, doc)
}

/// A Preview type's name, translated.
pub fn tr_style(s: &str) -> &'static str {
    match s {
        "House" => tr!("House"),
        "Farmhouse" => tr!("Farmhouse"),
        "Tower" => tr!("Tower"),
        "Chapel" => tr!("Chapel"),
        "Workshop" => tr!("Workshop"),
        "Market stall" => tr!("Market stall"),
        _ => tr!("Building"),
    }
}

fn selection_settings(ui: &mut Ui, tools: &mut ToolState, doc: &mut Document) -> Feedback {
    let s = current(doc);
    tools.settle.selected.retain(|i| s.bounds_of(*i).is_some() || matches!(i, Item::Village(_) | Item::District(_)) && s.bounds_of(*i).is_some());
    let sel = tools.settle.selected.clone();
    heading(ui, Icon::MousePointer2, tr!("Selection"));
    let mut note = None;
    if sel.is_empty() {
        hint(ui, tr!("Click a building, a wall or a village to select it; Shift adds to the selection; drag on free land for a box. The box's corners spread the selection, its round handle turns it. Copy, paste and Delete work over the map."));
        ui.add_space(6.0);
        return outline_tree(ui, tools, doc);
    }
    let mut next = s.clone();
    let mut label: Option<&str> = None;
    if let [item] = sel[..] {
        match item {
            Item::Building(id) => {
                let b = next.building_mut(id)?;
                let place = match (b.village.and_then(|v| s.village(v)), b.district.and_then(|d| s.district(d))) {
                    (Some(v), Some((_, d))) => format!("{} · {}", v.name, d.name),
                    (Some(v), None) => v.name.clone(),
                    _ => tr!("On its own").to_owned(),
                };
                ui.label(RichText::new(&place).size(11.5).color(Palette::of(ui).weak));
                let locked = b.locked;
                widgets::well(ui, |ui| {
                    widgets::row(ui, tr!("Name"), |ui| {
                        let mut name = b.name.clone();
                        if ui.add_enabled(!locked, egui::TextEdit::singleline(&mut name).hint_text(b.source.label().to_owned()).desired_width(160.0)).changed() {
                            b.name = name;
                            label = Some(tr!("Rename"));
                        }
                    });
                    widgets::row(ui, tr!("Type"), |ui| {
                        if let BuildingSource::Architecture { style, .. } = &mut b.source {
                            let mut chosen = style.clone();
                            ui.add_enabled_ui(!locked, |ui| {
                                widgets::combo("selected style").selected_text(tr_style(&chosen)).width((ui.available_width() - ui.spacing().item_spacing.x).clamp(60.0, 150.0)).truncate().show_ui(ui, |ui| {
                                    for s in STYLES {
                                        ui.selectable_value(&mut chosen, s.to_owned(), tr_style(s));
                                    }
                                });
                            });
                            if chosen != *style {
                                *style = chosen.clone();
                                let (lo, hi) = b.cell_bounds();
                                b.cells = style_cells(&chosen, hi[0] - lo[0] + 1, (hi[2] - lo[2] + 1).max(1), hi[1] - lo[1] + 1);
                                label = Some(tr!("Change type"));
                            }
                        } else {
                            ui.label(b.source.label().to_owned());
                        }
                    });
                    widgets::row(ui, tr!("Wealth"), |ui| {
                        let mut w = b.params.get("wealth").copied().unwrap_or(2.0);
                        if ui.add_enabled(!locked, Field::new(&mut w, 1.0..=5.0).max_decimals(0)).changed() {
                            b.params.insert("wealth".into(), w);
                            label = Some(tr!("Wealth"));
                        }
                    });
                    widgets::row(ui, tr!("Seed"), |ui| {
                        let mut seed = b.seed as u32;
                        ui.add_enabled_ui(!locked, |ui| {
                            if widgets::seed(ui, &mut seed, u32::MAX, 120.0) {
                                b.seed = seed as u64;
                                label = Some(tr!("Reroll"));
                            }
                        });
                    });
                    widgets::row(ui, tr!("Locked"), |ui| {
                        let mut on = b.locked;
                        if widgets::switch(ui, &mut on).changed() {
                            b.locked = on;
                            label = Some(if on { tr!("Lock") } else { tr!("Unlock") });
                        }
                    });
                });
                let f = b.footprint();
                hint(ui, &tr!("{w} × {d} blocks, {n} cells · floor at {y}", w = f.max[0] - f.min[0] + 1, d = f.max[1] - f.min[1] + 1, n = b.cells.len(), y = b.origin[1]));
                ui.horizontal_wrapped(|ui| {
                    if button(ui, theme::with_icon(Icon::Building2, tr!("Building Designer…"))).clicked() {
                        tools.settle.open_designer = Some(id);
                    }
                    if button(ui, theme::with_icon(Icon::Dices, tr!("Reroll"))).clicked() && !locked {
                        b.seed = hash(b.seed as i32, 91, id as i32) as u64;
                        label = Some(tr!("Reroll"));
                    }
                    if b.village.is_some() && button(ui, tr!("Leave the village")).clicked() && !locked {
                        (b.village, b.district) = (None, None);
                        label = Some(tr!("Leave the village"));
                    }
                });
            }
            Item::Wall(id) => {
                let w = next.walls.iter_mut().find(|w| w.id == id)?;
                widgets::well(ui, |ui| {
                    widgets::row(ui, tr!("Height"), |ui| {
                        if ui.add_enabled(!w.locked, Field::new(&mut w.height, 2..=24).suffix(" blocks")).changed() {
                            label = Some(tr!("Wall height"));
                        }
                    });
                    widgets::row(ui, tr!("Thickness"), |ui| {
                        if ui.add_enabled(!w.locked, Field::new(&mut w.thickness, 1..=5).suffix(" blocks")).changed() {
                            label = Some(tr!("Wall thickness"));
                        }
                    });
                    widgets::row(ui, tr!("Locked"), |ui| {
                        if widgets::switch(ui, &mut w.locked).changed() {
                            label = Some(tr!("Lock"));
                        }
                    });
                });
            }
            Item::Village(id) | Item::District(id) => {
                let is_village = matches!(item, Item::Village(_));
                let vid = if is_village { id } else { s.district(id).map(|(v, _)| v.id).unwrap_or(id) };
                let v = next.village_mut(vid)?;
                widgets::well(ui, |ui| {
                    widgets::row(ui, tr!("Name"), |ui| {
                        let name = if is_village { &mut v.name } else { match v.districts.iter_mut().find(|d| d.id == id) { Some(d) => &mut d.name, None => &mut v.name } };
                        if ui.add(egui::TextEdit::singleline(name).desired_width(160.0)).changed() {
                            label = Some(tr!("Rename"));
                        }
                    });
                    if is_village {
                        widgets::row(ui, tr!("Pack"), |ui| {
                            let packs = village_packs();
                            let mut pack = v.pack.clone().unwrap_or_default();
                            widgets::combo("selected village pack").selected_text(pack_label(&packs, &pack)).width(160.0).show_ui(ui, |ui| {
                                for (pid, name) in &packs {
                                    ui.selectable_value(&mut pack, pid.clone(), name);
                                }
                            });
                            if Some(&pack) != v.pack.as_ref() {
                                v.pack = Some(pack);
                                label = Some(tr!("Village Pack"));
                            }
                        });
                        widgets::row(ui, tr!("Locked"), |ui| {
                            if widgets::switch(ui, &mut v.locked).changed() {
                                label = Some(tr!("Lock"));
                            }
                        });
                    }
                });
                if is_village {
                    hint(ui, tr!("A locked village keeps its whole area when a terrain is applied, the land between its houses too."));
                }
                ui.horizontal(|ui| {
                    if button(ui, theme::with_icon(Icon::House, tr!("Fill with buildings"))).clicked() {
                        note = Some(vid);
                    }
                });
            }
        }
    } else {
        let n = sel.len();
        ui.label(RichText::new(tr!("{n} selected", n)).strong());
        let ids = buildings_of(&next, &sel);
        ui.horizontal_wrapped(|ui| {
            if button(ui, theme::with_icon(Icon::RotateCw, tr!("Turn"))).clicked() {
                next.rotate(&ids, 1);
                label = Some(tr!("Turn"));
            }
            if button(ui, theme::with_icon(Icon::Expand, tr!("Spread"))).on_hover_text(tr!("Further apart; the box's corners spread them by hand")).clicked() {
                next.spread(&ids, 1.25);
                label = Some(tr!("Spread"));
            }
            if button(ui, theme::with_icon(Icon::Scaling, tr!("Gather"))).clicked() {
                next.spread(&ids, 0.8);
                label = Some(tr!("Gather"));
            }
        });
        ui.horizontal_wrapped(|ui| {
            if button(ui, theme::with_icon(Icon::Lock, tr!("Lock all"))).clicked() {
                for id in &ids {
                    if let Some(b) = next.building_mut(*id) {
                        b.locked = true;
                    }
                }
                label = Some(tr!("Lock"));
            }
            if button(ui, theme::with_icon(Icon::LockOpen, tr!("Unlock all"))).clicked() {
                for id in &ids {
                    if let Some(b) = next.building_mut(*id) {
                        b.locked = false;
                    }
                }
                label = Some(tr!("Unlock"));
            }
        });
        // The type they share, or "Mixed".
        let styles: Vec<String> = ids.iter().filter_map(|id| next.building(*id)).filter_map(|b| if let BuildingSource::Architecture { style, .. } = &b.source { Some(style.clone()) } else { None }).collect();
        let shared = styles.first().filter(|f| styles.iter().all(|s| s == *f)).cloned();
        widgets::well(ui, |ui| {
            widgets::row(ui, tr!("Type"), |ui| {
                let mut chosen = shared.clone().unwrap_or_default();
                widgets::combo("selection style").selected_text(shared.as_deref().map_or(tr!("Mixed"), tr_style)).width(150.0).show_ui(ui, |ui| {
                    for s in STYLES {
                        ui.selectable_value(&mut chosen, s.to_owned(), tr_style(s));
                    }
                });
                if !chosen.is_empty() && Some(&chosen) != shared.as_ref() {
                    for id in &ids {
                        if let Some(b) = next.building_mut(*id).filter(|b| !b.locked) {
                            let (lo, hi) = b.cell_bounds();
                            if let BuildingSource::Architecture { style, .. } = &mut b.source {
                                *style = chosen.clone();
                            }
                            b.cells = style_cells(&chosen, hi[0] - lo[0] + 1, hi[2] - lo[2] + 1, hi[1] - lo[1] + 1);
                        }
                    }
                    label = Some(tr!("Change type"));
                }
            });
        });
    }
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        if button(ui, theme::with_icon(Icon::Copy, tr!("Copy"))).clicked() {
            let ids = buildings_of(&s, &sel);
            let walls: Vec<Wall> = sel.iter().filter_map(|i| if let Item::Wall(w) = i { s.wall(*w).cloned() } else { None }).collect();
            tools.settle.clipboard = (ids.iter().filter_map(|id| s.building(*id).cloned()).collect(), walls);
        }
        if button(ui, theme::with_icon(Icon::ClipboardPaste, tr!("Paste"))).clicked() {
            label = Some("paste");
        }
        if button(ui, theme::with_icon(Icon::Trash2, tr!("Delete"))).clicked() {
            label = Some("delete");
        }
    });
    let mut said: Feedback = None;
    match label {
        Some("delete") => said = delete(doc, tools),
        Some("paste") => said = paste_at(doc, tools, None),
        Some(l) => {
            // Buildings that changed sit on the land again.
            for b in &mut next.buildings {
                let c = b.footprint().centre();
                if s.building(b.id) != Some(b) {
                    b.origin[1] = ground(doc, c[0] as i32, c[1] as i32);
                }
            }
            commit(doc, l, next);
        }
        None => {}
    }
    if let Some(vid) = note {
        said = fill_village(doc, tools, vid);
    }
    ui.add_space(6.0);
    let tree = outline_tree(ui, tools, doc);
    said.or(tree)
}

// ------------------------------------------------- Building Designer --

/// The Building Designer: one building's cells and settings, edited apart
/// from the map until Apply.
#[derive(Debug, Clone)]
pub struct Designer {
    pub building: Building,
    pub floor: i32,
    pub kind: CellKind,
    /// What it was before each change, to undo in the window.
    pub undo: Vec<Building>,
}

/// What the Designer's buttons asked for.
pub enum DesignerAction {
    Keep,
    Close,
    Apply,
}

impl Designer {
    pub fn new(b: Building) -> Self {
        Self { building: b, floor: 0, kind: CellKind::Room, undo: Vec::new() }
    }

    fn change(&mut self, f: impl FnOnce(&mut Building)) {
        let before = self.building.clone();
        f(&mut self.building);
        if self.building != before {
            self.undo.push(before);
        }
    }

    /// The window's content.
    pub fn ui(&mut self, ui: &mut Ui) -> DesignerAction {
        let pal = Palette::of(ui);
        let mut action = DesignerAction::Keep;
        ui.horizontal(|ui| {
            ui.label(RichText::new(theme::glyph(Icon::Building2).to_string()).size(17.0).color(pal.accent));
            ui.label(RichText::new(tr!("Building Designer")).strong().size(15.0));
            preview_chip(ui);
        });
        hint(ui, tr!("Click a square to add a cell of the kind chosen on this floor, click a cell to take it away. The blocks are the Preview pack's placeholder: walls, floors, windows, a door, a roof."));
        ui.add_space(6.0);
        ui.horizontal_top(|ui| {
            // Left: the floor's grid of cells, and the kinds.
            ui.vertical(|ui| {
                ui.set_width(300.0);
                let (lo, hi) = self.building.cell_bounds();
                ui.horizontal(|ui| {
                    ui.label(tr!("Floor"));
                    let top = (hi[1] + 1).max(self.floor + 1).min(7);
                    let labels: Vec<String> = (0..=top.max(0)).map(|f| f.to_string()).collect();
                    let refs: Vec<&str> = labels.iter().map(String::as_str).collect();
                    let on: Vec<bool> = (0..=top.max(0)).map(|f| f == self.floor).collect();
                    if let Some(k) = widgets::button_group(ui, "designer floor", &refs, &on) {
                        self.floor = k as i32;
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    for k in CellKind::ALL {
                        if widgets::toggle_button(ui, cell_label(k), self.kind == k).clicked() {
                            self.kind = k;
                        }
                    }
                });
                ui.add_space(4.0);
                // The grid: the cells' box and one more on every side.
                let (x0, x1, z0, z1) = (lo[0] - 1, hi[0] + 1, lo[2] - 1, hi[2] + 1);
                let (nx, nz) = ((x1 - x0 + 1).min(9), (z1 - z0 + 1).min(9));
                let cell = (280.0 / nx.max(nz) as f32).min(40.0);
                let (rect, resp) = ui.allocate_exact_size(vec2(nx as f32 * cell, nz as f32 * cell), egui::Sense::click());
                let p = ui.painter_at(rect);
                let mut clicked: Option<[i32; 3]> = None;
                for ix in 0..nx {
                    for iz in 0..nz {
                        let at = [x0 + ix, self.floor, z0 + iz];
                        let r = Rect::from_min_size(rect.min + vec2(ix as f32 * cell, iz as f32 * cell), vec2(cell, cell)).shrink(1.5);
                        let here = self.building.cells.iter().find(|c| c.at == at);
                        let below = self.building.cells.iter().any(|c| c.at == [at[0], at[1] - 1, at[2]]);
                        let fill = match here {
                            Some(c) => kind_colour(c.kind, &pal),
                            None if below => pal.header,
                            None => Color32::TRANSPARENT,
                        };
                        p.rect(r, theme::MIN_RADIUS, fill, Stroke::new(1.0, pal.border), StrokeKind::Inside);
                        if let Some(c) = here {
                            p.text(r.center(), egui::Align2::CENTER_CENTER, &cell_label(c.kind)[..1], egui::FontId::proportional(12.0), pal.text);
                        }
                        if resp.clicked() && resp.interact_pointer_pos().is_some_and(|q| r.contains(q)) {
                            clicked = Some(at);
                        }
                    }
                }
                if let Some(at) = clicked {
                    let kind = self.kind;
                    self.change(|b| {
                        if let Some(k) = b.cells.iter().position(|c| c.at == at) {
                            if b.cells.len() > 1 {
                                b.cells.remove(k);
                            }
                        } else {
                            b.cells.push(Cell { at, kind });
                        }
                    });
                }
                ui.add_space(6.0);
                let locked = self.building.locked;
                widgets::well(ui, |ui| {
                    widgets::row(ui, tr!("Type"), |ui| {
                        if let BuildingSource::Architecture { style, .. } = &self.building.source {
                            ui.label(tr_style(style));
                        }
                    });
                    widgets::row(ui, tr!("Wealth"), |ui| {
                        let mut w = self.building.params.get("wealth").copied().unwrap_or(2.0);
                        if ui.add(Field::new(&mut w, 1.0..=5.0).max_decimals(0)).changed() {
                            self.change(|b| {
                                b.params.insert("wealth".into(), w);
                            });
                        }
                    });
                    widgets::row(ui, tr!("Seed"), |ui| {
                        let mut seed = self.building.seed as u32;
                        if widgets::seed(ui, &mut seed, u32::MAX, 120.0) {
                            self.change(|b| b.seed = seed as u64);
                        }
                    });
                });
                if locked {
                    hint(ui, tr!("This building is locked: unlock it in Tool Settings to apply changes."));
                }
            });
            // Right: the building's blocks, seen from above at an angle.
            let (rect, _) = ui.allocate_exact_size(vec2(360.0, 330.0), egui::Sense::hover());
            ui.painter().rect_filled(rect, theme::TILE_RADIUS, pal.canvas);
            draw_blocks(&ui.painter_at(rect), rect, &self.building);
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let can_undo = !self.undo.is_empty();
            if ui.add_enabled(can_undo, egui::Button::new(theme::with_icon(Icon::Undo2, tr!("Undo")))).clicked()
                && let Some(b) = self.undo.pop()
            {
                self.building = b;
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.add_enabled(!self.building.locked, egui::Button::new(tr!("Apply to the building"))).clicked() {
                    action = DesignerAction::Apply;
                }
                if button(ui, tr!("Close")).clicked() {
                    action = DesignerAction::Close;
                }
            });
        });
        action
    }
}

fn cell_label(k: CellKind) -> &'static str {
    match k {
        CellKind::Room => tr!("Room"),
        CellKind::Canopy => tr!("Canopy"),
        CellKind::Arch => tr!("Arch"),
        CellKind::Garden => tr!("Garden"),
        CellKind::Terrace => tr!("Terrace"),
    }
}

fn kind_colour(k: CellKind, pal: &Palette) -> Color32 {
    let a = pal.accent;
    match k {
        CellKind::Room => a.gamma_multiply(0.55),
        CellKind::Canopy => a.gamma_multiply(0.35),
        CellKind::Arch => pal.weak.gamma_multiply(0.6),
        CellKind::Garden => Color32::from_rgb(96, 150, 80),
        CellKind::Terrace => pal.weak.gamma_multiply(0.35),
    }
}

/// The blocks of building `b` drawn in `rect`, seen from the south-east
/// above (an isometric view, each block its three visible faces), on a
/// flat stage of grass.
pub fn draw_blocks(p: &egui::Painter, rect: Rect, b: &Building) {
    let mut blocks = b.blocks();
    let size = b.size();
    // The stage: a plate of grass a block under the floor, two blocks wider.
    for x in -2..size[0] + 2 {
        for z in -2..size[2] + 2 {
            blocks.push(([x, -1, z], "minecraft:grass_block"));
        }
    }
    let span = (size[0] + size[2] + 4) as f32;
    let s = (rect.width() / (span * 0.9)).min(rect.height() / (span * 0.5 + size[1] as f32 + 4.0)).clamp(2.0, 14.0);
    let (hx, hy, hz) = (s * 0.866, s * 0.5, s);
    let origin = pos2(rect.center().x - (size[0] - size[2]) as f32 * hx * 0.5, rect.center().y + (size[1] as f32 * hz) * 0.45 - (size[0] + size[2]) as f32 * hy * 0.5);
    let proj = |x: f32, y: f32, z: f32| pos2(origin.x + (x - z) * hx, origin.y + (x + z) * hy - y * hz);
    blocks.sort_by_key(|(q, _)| (q[0] + q[2] + q[1], q[1]));
    let solid: std::collections::HashSet<[i32; 3]> = blocks.iter().filter(|(_, st)| !st.contains("pane") && !st.contains("fence") && !st.contains("poppy") && !st.contains("door")).map(|(q, _)| *q).collect();
    for (q, state) in &blocks {
        let [r, g, bl] = massif_core::objects::guess_color(state);
        let base = Color32::from_rgb(r, g, bl);
        let (x, y, z) = (q[0] as f32, q[1] as f32, q[2] as f32);
        let thin = !solid.contains(q);
        let shade = |c: Color32, k: f32| Color32::from_rgb((c.r() as f32 * k) as u8, (c.g() as f32 * k) as u8, (c.b() as f32 * k) as u8);
        let base = if thin { base.gamma_multiply(0.8) } else { base };
        // Top, then the south (+z) and east (+x) faces, where nothing hides them.
        if !solid.contains(&[q[0], q[1] + 1, q[2]]) {
            p.add(egui::Shape::convex_polygon(vec![proj(x, y + 1.0, z), proj(x + 1.0, y + 1.0, z), proj(x + 1.0, y + 1.0, z + 1.0), proj(x, y + 1.0, z + 1.0)], base, Stroke::NONE));
        }
        if !solid.contains(&[q[0], q[1], q[2] + 1]) {
            p.add(egui::Shape::convex_polygon(vec![proj(x, y + 1.0, z + 1.0), proj(x + 1.0, y + 1.0, z + 1.0), proj(x + 1.0, y, z + 1.0), proj(x, y, z + 1.0)], shade(base, 0.72), Stroke::NONE));
        }
        if !solid.contains(&[q[0] + 1, q[1], q[2]]) {
            p.add(egui::Shape::convex_polygon(vec![proj(x + 1.0, y + 1.0, z), proj(x + 1.0, y + 1.0, z + 1.0), proj(x + 1.0, y, z + 1.0), proj(x + 1.0, y, z)], shade(base, 0.55), Stroke::NONE));
        }
    }
}

/// Put the Designer's building in place of the map's, as one step to undo.
pub fn apply_designer(doc: &mut Document, d: &Designer) -> Feedback {
    let mut s = current(doc);
    let b = s.building_mut(d.building.id)?;
    if b.locked {
        return Some(tr!("Locked: not changed").into());
    }
    let origin = b.origin;
    *b = d.building.clone();
    b.origin = origin;
    let name = b.source.label().to_owned();
    commit(doc, &tr!("Design {name}", name = name.clone()), s);
    Some(tr!("{name} changed", name))
}

// ------------------------------------------------------ Asset Library --

/// One entry of the Asset Library's Villages tab.
pub struct AssetEntry {
    pub icon: Icon,
    pub name: String,
    pub detail: String,
}

/// The Village Packs, Architecture Packs and Structures available, by kind,
/// with where they come from.
pub fn assets() -> Vec<(&'static str, crate::asset_library::Source, Vec<AssetEntry>)> {
    use crate::asset_library::Source;
    use massif_core::package::Kind;
    let mut out = Vec::new();
    out.push((tr!("Village Packs"), Source::BuiltIn, GAME_VILLAGES.iter().map(|n| AssetEntry { icon: Icon::Castle, name: n.to_string(), detail: tr!("The game's").to_owned() }).collect()));
    let installed = |kind: Kind, icon: Icon| -> Vec<AssetEntry> { crate::workshop::installed(kind).into_iter().map(|i| AssetEntry { icon, name: i.name, detail: tr!("Workshop").to_owned() }).collect() };
    let v = installed(Kind::VillagePack, Icon::Castle);
    if !v.is_empty() {
        out.push((tr!("Village Packs"), Source::Workshop { id: String::new(), name: tr!("installed").to_owned() }, v));
    }
    out.push((tr!("Architecture Packs"), Source::BuiltIn, vec![AssetEntry { icon: Icon::Building2, name: tr!("Massif Preview").to_owned(), detail: tr!("{n} types", n = STYLES.len()) }]));
    let a = installed(Kind::ArchitecturePack, Icon::Building2);
    if !a.is_empty() {
        out.push((tr!("Architecture Packs"), Source::Workshop { id: String::new(), name: tr!("installed").to_owned() }, a));
    }
    let st = installed(Kind::Structure, Icon::Landmark);
    out.push((tr!("Structures"), Source::Workshop { id: String::new(), name: tr!("installed").to_owned() }, st));
    out
}
