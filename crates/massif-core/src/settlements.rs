//! Villages, their districts and their buildings, placed by hand on
//! World's map (1.6, a preview): the small editable description of what
//! the Village, Building and Selection tools work on, kept with the map.
//!
//! A village is an outline on the map with districts inside it; a
//! building stands at a place, turned by quarter turns, made of cells
//! (rooms, canopies, gardens…) an Architecture Pack interprets, or a
//! Structure placed as it is. Walls run along a line. Each building and
//! wall is built into a [`Structure`] of its own (see [`build`]), tagged
//! with its owner, which the map, the 3D view and the export already
//! draw. The blocks a building gets are a placeholder for now — plain
//! walls, a roof and a door per cell — until Architecture Packs' Luau
//! generators come.

use crate::structures::{Section, Structure};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The number of a village, a district, a building or a wall in its map:
/// never given twice.
pub type Id = u32;

/// The villages, buildings and walls of a dimension.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Settlements {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub villages: Vec<Village>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub buildings: Vec<Building>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub walls: Vec<Wall>,
    /// The next number to give.
    #[serde(default)]
    pub next_id: Id,
}

/// A village: an outline on the map, its districts, and the Village Pack
/// it is made with.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Village {
    pub id: Id,
    pub name: String,
    /// Its outline, a polygon of block columns (a rectangle is four).
    pub outline: Vec<[i32; 2]>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub districts: Vec<District>,
    /// The Village Pack, `<package id>@<version>` or `folder:<path>`;
    /// none: Massif's preview pack.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pack: Option<String>,
    #[serde(default)]
    pub seed: u64,
    /// Locked: not moved, changed or deleted, and Apply keeps its whole
    /// area.
    #[serde(default)]
    pub locked: bool,
}

/// A district of a village: a part of its outline with a name of its own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct District {
    pub id: Id,
    pub name: String,
    pub outline: Vec<[i32; 2]>,
}

/// What a building is made from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum BuildingSource {
    /// Cells interpreted by an Architecture Pack (`style`: one of its
    /// building types, "House", "Tower").
    Architecture { pack: String, style: String },
    /// A Structure (a schematic) placed as it is.
    Structure { asset: String },
}

impl BuildingSource {
    pub fn label(&self) -> &str {
        match self {
            BuildingSource::Architecture { style, .. } => style,
            BuildingSource::Structure { asset } => asset.rsplit('/').next().unwrap_or(asset),
        }
    }
}

/// The kinds of cell a building is made of (the direction note's §16).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub enum CellKind {
    /// A room one lives in: walls, floor, windows.
    #[default]
    Room,
    /// A covered open space: posts and a roof.
    Canopy,
    /// A passage through: an arch.
    Arch,
    /// A garden: grass and a fence.
    Garden,
    /// A floor in the open on top of a room below.
    Terrace,
}

impl CellKind {
    pub const ALL: [CellKind; 5] = [CellKind::Room, CellKind::Canopy, CellKind::Arch, CellKind::Garden, CellKind::Terrace];

    pub fn label(self) -> &'static str {
        match self {
            CellKind::Room => "Room",
            CellKind::Canopy => "Canopy",
            CellKind::Arch => "Arch",
            CellKind::Garden => "Garden",
            CellKind::Terrace => "Terrace",
        }
    }
}

/// One cell of a building, at its place in the building's grid of cells
/// (x across, y up, z deep, before the building is turned).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cell {
    pub at: [i32; 3],
    #[serde(default)]
    pub kind: CellKind,
}

/// A building placed on the map, on its own or in a village.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Building {
    pub id: Id,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// Its village and district, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub village: Option<Id>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub district: Option<Id>,
    /// The north-west column of its footprint and the height of its floor.
    pub origin: [i32; 3],
    /// Quarter turns clockwise seen from above.
    #[serde(default)]
    pub turns: u8,
    pub source: BuildingSource,
    /// A cell's size in blocks (across, up, deep): the Architecture Pack's.
    #[serde(default = "default_cell")]
    pub cell: [i32; 3],
    pub cells: Vec<Cell>,
    /// The pack's settings as set on this building (Wealth, Roof…).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub params: BTreeMap<String, f32>,
    #[serde(default)]
    pub seed: u64,
    #[serde(default)]
    pub locked: bool,
}

fn default_cell() -> [i32; 3] {
    [5, 5, 5]
}

/// A wall along a line: its points, its height and thickness.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Wall {
    pub id: Id,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub village: Option<Id>,
    /// Its line, columns with the height of the land under each.
    pub points: Vec<[i32; 3]>,
    pub height: i32,
    #[serde(default = "one")]
    pub thickness: i32,
    #[serde(default)]
    pub locked: bool,
}

fn one() -> i32 {
    1
}

/// Something of a map's settlements, as the Selection tool picks it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Item {
    Village(Id),
    District(Id),
    Building(Id),
    Wall(Id),
}

/// A rectangle of columns, both corners inclusive.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Footprint {
    pub min: [i32; 2],
    pub max: [i32; 2],
}

impl Footprint {
    pub fn contains(&self, x: i32, z: i32) -> bool {
        x >= self.min[0] && x <= self.max[0] && z >= self.min[1] && z <= self.max[1]
    }

    pub fn overlaps(&self, o: &Footprint) -> bool {
        self.min[0] <= o.max[0] && o.min[0] <= self.max[0] && self.min[1] <= o.max[1] && o.min[1] <= self.max[1]
    }

    pub fn centre(&self) -> [f64; 2] {
        [(self.min[0] + self.max[0] + 1) as f64 / 2.0, (self.min[1] + self.max[1] + 1) as f64 / 2.0]
    }

    /// The footprint grown by `n` columns on every side.
    pub fn grown(&self, n: i32) -> Footprint {
        Footprint { min: [self.min[0] - n, self.min[1] - n], max: [self.max[0] + n, self.max[1] + n] }
    }
}

/// Whether column `(x, z)` lies inside polygon `outline`.
pub fn inside(outline: &[[i32; 2]], x: f64, z: f64) -> bool {
    let n = outline.len();
    if n < 3 {
        return false;
    }
    let mut c = false;
    let mut j = n - 1;
    for i in 0..n {
        let (xi, zi) = (outline[i][0] as f64, outline[i][1] as f64);
        let (xj, zj) = (outline[j][0] as f64, outline[j][1] as f64);
        if (zi > z) != (zj > z) && x < (xj - xi) * (z - zi) / (zj - zi) + xi {
            c = !c;
        }
        j = i;
    }
    c
}

/// The box of a polygon's points.
pub fn bounds(outline: &[[i32; 2]]) -> Option<Footprint> {
    let first = outline.first()?;
    let mut f = Footprint { min: *first, max: *first };
    for p in outline {
        f.min = [f.min[0].min(p[0]), f.min[1].min(p[1])];
        f.max = [f.max[0].max(p[0]), f.max[1].max(p[1])];
    }
    Some(f)
}

impl Village {
    /// The district column `(x, z)` lies in, if any.
    pub fn district_at(&self, x: f64, z: f64) -> Option<&District> {
        self.districts.iter().rev().find(|d| inside(&d.outline, x, z))
    }
}

impl Building {
    /// A building of `source` of one room at `origin`.
    pub fn new(id: Id, origin: [i32; 3], source: BuildingSource) -> Self {
        Building { id, name: String::new(), village: None, district: None, origin, turns: 0, source, cell: default_cell(), cells: vec![Cell { at: [0, 0, 0], kind: CellKind::Room }], params: BTreeMap::new(), seed: id as u64, locked: false }
    }

    /// The box of its cells in the grid of cells: lowest and highest.
    pub fn cell_bounds(&self) -> ([i32; 3], [i32; 3]) {
        let mut lo = [i32::MAX; 3];
        let mut hi = [i32::MIN; 3];
        for c in &self.cells {
            for a in 0..3 {
                lo[a] = lo[a].min(c.at[a]);
                hi[a] = hi[a].max(c.at[a]);
            }
        }
        if self.cells.is_empty() {
            return ([0; 3], [0; 3]);
        }
        (lo, hi)
    }

    /// Its size in blocks before it is turned: across, up, deep.
    pub fn size(&self) -> [i32; 3] {
        let (lo, hi) = self.cell_bounds();
        [(hi[0] - lo[0] + 1) * self.cell[0], (hi[1] - lo[1] + 1) * self.cell[1], (hi[2] - lo[2] + 1) * self.cell[2]]
    }

    /// The columns it stands on.
    pub fn footprint(&self) -> Footprint {
        let [w, _, d] = self.size();
        let (w, d) = if self.turns % 2 == 1 { (d, w) } else { (w, d) };
        Footprint { min: [self.origin[0], self.origin[2]], max: [self.origin[0] + w - 1, self.origin[2] + d - 1] }
    }

    /// The column of block `(lx, lz)` of the building before it is turned.
    pub fn to_world(&self, lx: i32, lz: i32) -> [i32; 2] {
        let [w, _, d] = self.size();
        let (x, z) = (self.origin[0], self.origin[2]);
        match self.turns % 4 {
            0 => [x + lx, z + lz],
            1 => [x + (d - 1 - lz), z + lx],
            2 => [x + (w - 1 - lx), z + (d - 1 - lz)],
            _ => [x + lz, z + (w - 1 - lx)],
        }
    }

    /// Its blocks before it is turned, `(x, y, z)` from its corner, with
    /// their state: the preview generator, a few plain blocks per cell —
    /// walls, a floor, windows, a door at the front, a roof where nothing
    /// stands above.
    pub fn blocks(&self) -> Vec<([i32; 3], &'static str)> {
        let (lo, _) = self.cell_bounds();
        let [cw, ch, cd] = self.cell;
        let wealth = self.params.get("wealth").copied().unwrap_or(2.0);
        let wall = if wealth >= 4.0 { "minecraft:stone_bricks" } else if wealth >= 2.5 { "minecraft:spruce_planks" } else { "minecraft:oak_planks" };
        let roof = if self.seed.is_multiple_of(2) { "minecraft:dark_oak_planks" } else { "minecraft:bricks" };
        let has = |at: [i32; 3]| self.cells.iter().find(|c| c.at == at).map(|c| c.kind);
        let mut out = Vec::new();
        for c in &self.cells {
            let bx = (c.at[0] - lo[0]) * cw;
            let by = (c.at[1] - lo[1]) * ch;
            let bz = (c.at[2] - lo[2]) * cd;
            let above = has([c.at[0], c.at[1] + 1, c.at[2]]);
            let side = |dx: i32, dz: i32| has([c.at[0] + dx, c.at[1], c.at[2] + dz]).is_some_and(|k| matches!(k, CellKind::Room | CellKind::Arch));
            let open_w = side(-1, 0);
            let open_e = side(1, 0);
            let open_n = side(0, -1);
            let open_s = side(0, 1);
            let ground = c.at[1] == lo[1];
            for x in 0..cw {
                for z in 0..cd {
                    let edge_w = x == 0;
                    let edge_e = x == cw - 1;
                    let edge_n = z == 0;
                    let edge_s = z == cd - 1;
                    let corner = (edge_w || edge_e) && (edge_n || edge_s);
                    let wall_here = (edge_w && !open_w) || (edge_e && !open_e) || (edge_n && !open_n) || (edge_s && !open_s);
                    let p = |y: i32| [bx + x, by + y, bz + z];
                    match c.kind {
                        CellKind::Room => {
                            out.push((p(0), if ground { "minecraft:cobblestone" } else { "minecraft:oak_planks" }));
                            for y in 1..ch {
                                if corner {
                                    out.push((p(y), "minecraft:oak_log"));
                                } else if wall_here {
                                    let window = y == 2 && (x == cw / 2 || z == cd / 2);
                                    out.push((p(y), if window { "minecraft:glass_pane" } else { wall }));
                                }
                            }
                        }
                        CellKind::Canopy => {
                            if ground {
                                out.push((p(0), "minecraft:smooth_stone"));
                            }
                            if corner {
                                for y in 1..ch {
                                    out.push((p(y), "minecraft:oak_fence"));
                                }
                            }
                        }
                        CellKind::Arch => {
                            out.push((p(0), "minecraft:stone_bricks"));
                            for y in 1..ch {
                                let top = y >= ch - 2;
                                if (edge_w || edge_e) && !(edge_w && open_w || edge_e && open_e) || top && (edge_w || edge_e || edge_n || edge_s) {
                                    out.push((p(y), "minecraft:stone_bricks"));
                                }
                            }
                        }
                        CellKind::Garden => {
                            out.push((p(0), "minecraft:grass_block"));
                            if edge_w || edge_e || edge_n || edge_s {
                                out.push((p(1), "minecraft:oak_fence"));
                            } else if (x + z + self.seed as i32) % 3 == 0 {
                                out.push((p(1), "minecraft:poppy"));
                            }
                        }
                        CellKind::Terrace => {
                            out.push((p(0), "minecraft:smooth_stone_slab"));
                            if edge_w || edge_e || edge_n || edge_s {
                                out.push((p(1), "minecraft:oak_fence"));
                            }
                        }
                    }
                    // A roof where nothing stands above a room, a canopy or an arch.
                    if above.is_none() && matches!(c.kind, CellKind::Room | CellKind::Canopy | CellKind::Arch) {
                        out.push((p(ch), roof));
                    }
                }
            }
        }
        // A door in the middle of the front of the first room on the ground.
        if let Some(c) = self.cells.iter().filter(|c| c.at[1] == lo[1] && c.kind == CellKind::Room).min_by_key(|c| (c.at[2], c.at[0])) {
            let bx = (c.at[0] - lo[0]) * cw + cw / 2;
            let bz = (c.at[2] - lo[2]) * cd;
            out.retain(|(p, _)| !(p[0] == bx && p[2] == bz && (p[1] == 1 || p[1] == 2)));
            out.push(([bx, 1, bz], "minecraft:oak_door[half=lower,facing=north]"));
            out.push(([bx, 2, bz], "minecraft:oak_door[half=upper,facing=north]"));
        }
        out
    }

    /// Its blocks in the world.
    pub fn world_blocks(&self) -> Vec<([i32; 3], &'static str)> {
        self.blocks().into_iter().map(|([x, y, z], s)| {
            let [wx, wz] = self.to_world(x, z);
            ([wx, self.origin[1] + y, wz], s)
        }).collect()
    }
}

impl Wall {
    /// Its columns, one wide along its line (Bresenham between points),
    /// each with the height of the land there.
    pub fn columns(&self) -> Vec<[i32; 3]> {
        let mut out: Vec<[i32; 3]> = Vec::new();
        for w in self.points.windows(2) {
            let ([x0, y0, z0], [x1, y1, z1]) = (w[0], w[1]);
            let n = (x1 - x0).abs().max((z1 - z0).abs()).max(1);
            for i in 0..=n {
                let t = i as f64 / n as f64;
                let p = [x0 + ((x1 - x0) as f64 * t).round() as i32, y0 + ((y1 - y0) as f64 * t).round() as i32, z0 + ((z1 - z0) as f64 * t).round() as i32];
                if out.last().is_none_or(|l| l[0] != p[0] || l[2] != p[2]) {
                    out.push(p);
                }
            }
        }
        if self.points.len() == 1 {
            out.push(self.points[0]);
        }
        out
    }

    pub fn footprint(&self) -> Option<Footprint> {
        let pts: Vec<[i32; 2]> = self.points.iter().map(|p| [p[0], p[2]]).collect();
        bounds(&pts).map(|f| f.grown(self.thickness / 2))
    }

    /// Its blocks: stone bricks up to its height, crenels on top.
    pub fn world_blocks(&self) -> Vec<([i32; 3], &'static str)> {
        let mut out = Vec::new();
        let r = self.thickness.max(1);
        let mut seen = std::collections::HashSet::new();
        for (i, [x, y, z]) in self.columns().into_iter().enumerate() {
            for dx in -(r / 2)..r - r / 2 {
                for dz in -(r / 2)..r - r / 2 {
                    if !seen.insert((x + dx, z + dz)) {
                        continue;
                    }
                    for h in 0..self.height {
                        out.push(([x + dx, y + h, z + dz], "minecraft:stone_bricks"));
                    }
                    if i % 2 == 0 {
                        out.push(([x + dx, y + self.height, z + dz], "minecraft:stone_brick_wall"));
                    }
                }
            }
        }
        out
    }
}

/// A structure of `blocks`, numbered `id`, named `name`, owned by `owner`.
pub fn structure_of(id: u32, name: &str, owner: Item, blocks: &[([i32; 3], &'static str)]) -> Structure {
    let mut palette: Vec<String> = Vec::new();
    let mut index: std::collections::HashMap<&str, u16> = std::collections::HashMap::new();
    let mut sections: BTreeMap<[i32; 3], BTreeMap<u16, u16>> = BTreeMap::new();
    for &([x, y, z], state) in blocks {
        let k = *index.entry(state).or_insert_with(|| {
            palette.push(state.to_string());
            (palette.len() - 1) as u16
        });
        sections.entry([x.div_euclid(16), y.div_euclid(16), z.div_euclid(16)]).or_default().insert(Section::index(x, y, z), k);
    }
    let mut s = Structure {
        id,
        name: name.to_string(),
        kind: String::new(),
        seed: 0,
        palette,
        sections: sections.into_iter().map(|(pos, b)| Section { pos, blocks: b.into_iter().collect() }).collect(),
        block_entities: Vec::new(),
        entities: Vec::new(),
        pieces: Vec::new(),
        min: [0; 3],
        max: [0; 3],
        waterlog: false,
        biome: None,
        data_version: 0,
        colors: Vec::new(),
        source: Default::default(),
        recipe: None,
        ground: Vec::new(),
        owner: Some(owner),
    };
    s.finish();
    s
}

impl Settlements {
    pub fn is_empty(&self) -> bool {
        self.villages.is_empty() && self.buildings.is_empty() && self.walls.is_empty()
    }

    /// A new number.
    pub fn take_id(&mut self) -> Id {
        let used = self.villages.iter().map(|v| v.id).chain(self.villages.iter().flat_map(|v| v.districts.iter().map(|d| d.id))).chain(self.buildings.iter().map(|b| b.id)).chain(self.walls.iter().map(|w| w.id)).max().map_or(0, |m| m + 1);
        let id = self.next_id.max(used).max(1);
        self.next_id = id + 1;
        id
    }

    pub fn village(&self, id: Id) -> Option<&Village> {
        self.villages.iter().find(|v| v.id == id)
    }

    pub fn village_mut(&mut self, id: Id) -> Option<&mut Village> {
        self.villages.iter_mut().find(|v| v.id == id)
    }

    pub fn building(&self, id: Id) -> Option<&Building> {
        self.buildings.iter().find(|b| b.id == id)
    }

    pub fn building_mut(&mut self, id: Id) -> Option<&mut Building> {
        self.buildings.iter_mut().find(|b| b.id == id)
    }

    pub fn wall(&self, id: Id) -> Option<&Wall> {
        self.walls.iter().find(|w| w.id == id)
    }

    /// The village and district a district number names.
    pub fn district(&self, id: Id) -> Option<(&Village, &District)> {
        self.villages.iter().find_map(|v| v.districts.iter().find(|d| d.id == id).map(|d| (v, d)))
    }

    /// The village column `(x, z)` lies in (the last drawn on top).
    pub fn village_at(&self, x: f64, z: f64) -> Option<&Village> {
        self.villages.iter().rev().find(|v| inside(&v.outline, x, z))
    }

    /// The village and district of column `(x, z)`.
    pub fn place_of(&self, x: f64, z: f64) -> (Option<Id>, Option<Id>) {
        match self.village_at(x, z) {
            Some(v) => (Some(v.id), v.district_at(x, z).map(|d| d.id)),
            None => (None, None),
        }
    }

    /// Give building `id` the village and district its footprint's centre
    /// lies in.
    pub fn settle(&mut self, id: Id) {
        let Some(c) = self.building(id).map(|b| b.footprint().centre()) else { return };
        let (v, d) = self.place_of(c[0], c[1]);
        if let Some(b) = self.building_mut(id) {
            (b.village, b.district) = (v, d);
        }
    }

    /// What is at column `(x, z)`: a building or a wall before a district,
    /// before a village.
    pub fn hit(&self, x: f64, z: f64) -> Option<Item> {
        let (xi, zi) = (x.floor() as i32, z.floor() as i32);
        if let Some(b) = self.buildings.iter().rev().find(|b| b.footprint().contains(xi, zi)) {
            return Some(Item::Building(b.id));
        }
        if let Some(w) = self.walls.iter().rev().find(|w| w.columns().iter().any(|c| (c[0] - xi).abs() <= w.thickness / 2 + 1 && (c[2] - zi).abs() <= w.thickness / 2 + 1)) {
            return Some(Item::Wall(w.id));
        }
        let v = self.village_at(x, z)?;
        Some(v.district_at(x, z).map_or(Item::Village(v.id), |d| Item::District(d.id)))
    }

    /// The columns an item stands on, roughly: its box.
    pub fn bounds_of(&self, item: Item) -> Option<Footprint> {
        match item {
            Item::Village(id) => bounds(&self.village(id)?.outline),
            Item::District(id) => bounds(&self.district(id)?.1.outline),
            Item::Building(id) => Some(self.building(id)?.footprint()),
            Item::Wall(id) => self.wall(id)?.footprint(),
        }
    }

    pub fn is_locked(&self, item: Item) -> bool {
        match item {
            Item::Village(id) => self.village(id).is_some_and(|v| v.locked),
            Item::District(id) => self.district(id).is_some_and(|(v, _)| v.locked),
            Item::Building(id) => self.building(id).is_some_and(|b| b.locked),
            Item::Wall(id) => self.wall(id).is_some_and(|w| w.locked),
        }
    }

    /// Take away, locked or not, the villages, buildings and walls with no
    /// column where `keep(x, z)` holds: what a map made smaller leaves of
    /// them. Returns how many were taken.
    pub fn keep_within(&mut self, keep: impl Fn(i32, i32) -> bool) -> usize {
        let mut gone = Vec::new();
        gone.extend(self.villages.iter().filter(|v| !v.outline.iter().any(|p| keep(p[0], p[1]))).map(|v| Item::Village(v.id)));
        gone.extend(self.buildings.iter().filter(|b| !keep(b.origin[0], b.origin[2])).map(|b| Item::Building(b.id)));
        gone.extend(self.walls.iter().filter(|w| !w.points.iter().any(|p| keep(p[0], p[2]))).map(|w| Item::Wall(w.id)));
        for &item in &gone {
            match item {
                Item::Village(id) => self.villages.iter_mut().filter(|v| v.id == id).for_each(|v| v.locked = false),
                Item::Building(id) => self.buildings.iter_mut().filter(|b| b.id == id).for_each(|b| b.locked = false),
                Item::Wall(id) => self.walls.iter_mut().filter(|w| w.id == id).for_each(|w| w.locked = false),
                Item::District(_) => {}
            }
        }
        self.remove(&gone)
    }

    /// Take items away: a village takes its districts, and its buildings
    /// and walls leave it (they stay on their own); locked ones stay.
    /// Returns how many were taken.
    pub fn remove(&mut self, items: &[Item]) -> usize {
        let mut n = 0;
        for &item in items {
            if self.is_locked(item) {
                continue;
            }
            match item {
                Item::Village(id) => {
                    let before = self.villages.len();
                    self.villages.retain(|v| v.id != id);
                    if self.villages.len() < before {
                        n += 1;
                        for b in self.buildings.iter_mut().filter(|b| b.village == Some(id)) {
                            (b.village, b.district) = (None, None);
                        }
                        for w in self.walls.iter_mut().filter(|w| w.village == Some(id)) {
                            w.village = None;
                        }
                    }
                }
                Item::District(id) => {
                    for v in &mut self.villages {
                        let before = v.districts.len();
                        v.districts.retain(|d| d.id != id);
                        n += before - v.districts.len();
                    }
                    for b in self.buildings.iter_mut().filter(|b| b.district == Some(id)) {
                        b.district = None;
                    }
                }
                Item::Building(id) => {
                    let before = self.buildings.len();
                    self.buildings.retain(|b| b.id != id);
                    n += before - self.buildings.len();
                }
                Item::Wall(id) => {
                    let before = self.walls.len();
                    self.walls.retain(|w| w.id != id);
                    n += before - self.walls.len();
                }
            }
        }
        n
    }

    /// Move items by `(dx, dz)` columns (`dy` for each building and wall:
    /// see [`Settlements::translate_with`]).
    pub fn translate(&mut self, items: &[Item], dx: i32, dz: i32) {
        self.translate_with(items, dx, dz, |_, _| None);
    }

    /// Move items by `(dx, dz)`; `ground(x, z)` gives the land's height at
    /// a column, for buildings and walls to sit on it where they land.
    pub fn translate_with(&mut self, items: &[Item], dx: i32, dz: i32, ground: impl Fn(i32, i32) -> Option<i32>) {
        let mut buildings: Vec<Id> = Vec::new();
        let mut walls: Vec<Id> = Vec::new();
        for &item in items {
            match item {
                Item::Village(id) => {
                    if let Some(v) = self.village_mut(id) {
                        for p in v.outline.iter_mut().chain(v.districts.iter_mut().flat_map(|d| d.outline.iter_mut())) {
                            *p = [p[0] + dx, p[1] + dz];
                        }
                    }
                    buildings.extend(self.buildings.iter().filter(|b| b.village == Some(id)).map(|b| b.id));
                    walls.extend(self.walls.iter().filter(|w| w.village == Some(id)).map(|w| w.id));
                }
                Item::District(id) => {
                    for v in &mut self.villages {
                        if let Some(d) = v.districts.iter_mut().find(|d| d.id == id) {
                            for p in &mut d.outline {
                                *p = [p[0] + dx, p[1] + dz];
                            }
                        }
                    }
                    buildings.extend(self.buildings.iter().filter(|b| b.district == Some(id)).map(|b| b.id));
                }
                Item::Building(id) => buildings.push(id),
                Item::Wall(id) => walls.push(id),
            }
        }
        buildings.sort_unstable();
        buildings.dedup();
        walls.sort_unstable();
        walls.dedup();
        let moved_villages = items.iter().any(|i| matches!(i, Item::Village(_) | Item::District(_)));
        for id in &buildings {
            if let Some(b) = self.building_mut(*id) {
                b.origin[0] += dx;
                b.origin[2] += dz;
                let c = b.footprint().centre();
                if let Some(y) = ground(c[0] as i32, c[1] as i32) {
                    b.origin[1] = y;
                }
            }
            if !moved_villages {
                self.settle(*id);
            }
        }
        for id in walls {
            if let Some(w) = self.walls.iter_mut().find(|w| w.id == id) {
                for p in &mut w.points {
                    p[0] += dx;
                    p[2] += dz;
                    if let Some(y) = ground(p[0], p[2]) {
                        p[1] = y;
                    }
                }
            }
        }
    }

    /// Turn buildings a quarter turn clockwise `turns` times about the
    /// centre of their group, each building turned on itself too.
    pub fn rotate(&mut self, ids: &[Id], turns: u8) {
        let fps: Vec<Footprint> = ids.iter().filter_map(|id| self.building(*id).map(|b| b.footprint())).collect();
        let Some(all) = bounds(&fps.iter().flat_map(|f| [f.min, f.max]).collect::<Vec<_>>()) else { return };
        let c = all.centre();
        for id in ids {
            let Some(b) = self.building_mut(*id) else { continue };
            if b.locked {
                continue;
            }
            for _ in 0..turns % 4 {
                let f = b.footprint();
                let m = f.centre();
                // The centre turned a quarter clockwise about the group's.
                let (rx, rz) = (c[0] - (m[1] - c[1]), c[1] + (m[0] - c[0]));
                b.turns = (b.turns + 1) % 4;
                let g = b.footprint();
                let (w, d) = ((g.max[0] - g.min[0] + 1) as f64, (g.max[1] - g.min[1] + 1) as f64);
                b.origin[0] = (rx - w / 2.0).round() as i32;
                b.origin[2] = (rz - d / 2.0).round() as i32;
            }
        }
    }

    /// Spread buildings apart from (or draw them towards) the centre of
    /// their group by `factor` (1: as they are).
    pub fn spread(&mut self, ids: &[Id], factor: f64) {
        let fps: Vec<Footprint> = ids.iter().filter_map(|id| self.building(*id).map(|b| b.footprint())).collect();
        let Some(all) = bounds(&fps.iter().flat_map(|f| [f.min, f.max]).collect::<Vec<_>>()) else { return };
        let c = all.centre();
        for id in ids {
            let Some(b) = self.building_mut(*id) else { continue };
            if b.locked {
                continue;
            }
            let m = b.footprint().centre();
            let (nx, nz) = (c[0] + (m[0] - c[0]) * factor, c[1] + (m[1] - c[1]) * factor);
            b.origin[0] += (nx - m[0]).round() as i32;
            b.origin[2] += (nz - m[1]).round() as i32;
        }
    }

    /// Copies of buildings and walls, moved by `(dx, dz)`, with new
    /// numbers, settled where they land: their items.
    pub fn duplicate(&mut self, buildings: &[Building], walls: &[Wall], dx: i32, dz: i32) -> Vec<Item> {
        let mut out = Vec::new();
        for b in buildings {
            let mut b = b.clone();
            b.id = self.take_id();
            b.locked = false;
            b.origin[0] += dx;
            b.origin[2] += dz;
            let id = b.id;
            self.buildings.push(b);
            self.settle(id);
            out.push(Item::Building(id));
        }
        for w in walls {
            let mut w = w.clone();
            w.id = self.take_id();
            w.locked = false;
            for p in &mut w.points {
                p[0] += dx;
                p[2] += dz;
            }
            w.village = self.place_of(w.points[0][0] as f64, w.points[0][2] as f64).0;
            out.push(Item::Wall(w.id));
            self.walls.push(w);
        }
        out
    }

    /// The structures its buildings and walls are built into, numbered
    /// from `first_id`.
    pub fn structures(&self, first_id: u32) -> Vec<Structure> {
        let mut out = Vec::new();
        let mut id = first_id;
        for b in &self.buildings {
            let name = if b.name.is_empty() { b.source.label().to_string() } else { b.name.clone() };
            out.push(structure_of(id, &name, Item::Building(b.id), &b.world_blocks()));
            id += 1;
        }
        for w in &self.walls {
            out.push(structure_of(id, "Wall", Item::Wall(w.id), &w.world_blocks()));
            id += 1;
        }
        out
    }

    /// The columns Apply leaves as they are: each building's footprint
    /// and wall's line grown by `margin`, and a locked village's whole
    /// outline (as boxes).
    pub fn protected(&self, margin: i32) -> Vec<Footprint> {
        let mut out: Vec<Footprint> = self.buildings.iter().map(|b| b.footprint().grown(margin)).collect();
        out.extend(self.walls.iter().filter_map(|w| w.footprint()).map(|f| f.grown(margin)));
        out.extend(self.villages.iter().filter(|v| v.locked).filter_map(|v| bounds(&v.outline)));
        out
    }

    /// Whether column `(x, z)` is protected from Apply (see
    /// [`Settlements::protected`]): a locked village's outline is followed
    /// exactly.
    pub fn protects(&self, x: i32, z: i32, margin: i32) -> bool {
        self.buildings.iter().any(|b| b.footprint().grown(margin).contains(x, z))
            || self.walls.iter().any(|w| w.columns().iter().any(|c| (c[0] - x).abs() <= w.thickness / 2 + margin && (c[2] - z).abs() <= w.thickness / 2 + margin))
            || self.villages.iter().any(|v| v.locked && inside(&v.outline, x as f64 + 0.5, z as f64 + 0.5))
    }
}

impl Settlements {
    /// The columns Apply keeps (see [`Settlements::protects`]) as a
    /// selection, `margin` columns round each building and wall; none when
    /// there is nothing to keep.
    pub fn coverage(&self, margin: i32) -> Option<crate::selection::Selection> {
        let boxes = self.protected(margin);
        let all = bounds(&boxes.iter().flat_map(|f| [f.min, f.max]).collect::<Vec<_>>())?;
        let rect = crate::coords::BlockRect::new(all.min[0], all.min[1], all.max[0] + 1, all.max[1] + 1);
        let mut walls: std::collections::HashSet<(i32, i32)> = std::collections::HashSet::new();
        for w in &self.walls {
            let r = w.thickness / 2 + margin;
            for c in w.columns() {
                for dz in -r..=r {
                    for dx in -r..=r {
                        walls.insert((c[0] + dx, c[2] + dz));
                    }
                }
            }
        }
        let feet: Vec<Footprint> = self.buildings.iter().map(|b| b.footprint().grown(margin)).collect();
        let locked: Vec<&Village> = self.villages.iter().filter(|v| v.locked).collect();
        let sel = crate::selection::Selection::rasterize(rect, |z, x0, row| {
            for (i, w) in row.iter_mut().enumerate() {
                let x = x0 + i as i32;
                if feet.iter().any(|f| f.contains(x, z)) || walls.contains(&(x, z)) || locked.iter().any(|v| inside(&v.outline, x as f64 + 0.5, z as f64 + 0.5)) {
                    *w = 255;
                }
            }
        });
        (!sel.is_empty()).then_some(sel)
    }
}

/// Make the structures of `dim` follow its settlements: those they own
/// built again, the others kept.
pub fn rebuild(structures: &mut Vec<std::sync::Arc<Structure>>, settlements: &Settlements) {
    structures.retain(|s| s.owner.is_none());
    let first = structures.iter().map(|s| s.id + 1).max().unwrap_or(1).max(1);
    structures.extend(settlements.structures(first).into_iter().map(std::sync::Arc::new));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn town() -> Settlements {
        let mut s = Settlements::default();
        let vid = s.take_id();
        let did = s.take_id();
        s.villages.push(Village { id: vid, name: "Northbrook".into(), outline: vec![[0, 0], [100, 0], [100, 100], [0, 100]], districts: vec![District { id: did, name: "Market".into(), outline: vec![[0, 0], [50, 0], [50, 50], [0, 50]] }], pack: None, seed: 1, locked: false });
        let bid = s.take_id();
        s.buildings.push(Building::new(bid, [10, 64, 10], BuildingSource::Architecture { pack: "preview".into(), style: "House".into() }));
        s.settle(bid);
        s
    }

    #[test]
    fn a_building_joins_the_village_and_district_it_stands_in() {
        let s = town();
        let b = &s.buildings[0];
        assert_eq!(b.village, Some(1));
        assert_eq!(b.district, Some(2));
        assert_eq!(s.hit(12.0, 12.0), Some(Item::Building(3)));
        assert_eq!(s.hit(30.0, 30.0), Some(Item::District(2)));
        assert_eq!(s.hit(80.0, 80.0), Some(Item::Village(1)));
        assert_eq!(s.hit(180.0, 80.0), None);
    }

    #[test]
    fn turning_swaps_the_footprint_and_keeps_the_blocks_inside_it() {
        let mut b = Building::new(1, [0, 64, 0], BuildingSource::Architecture { pack: "p".into(), style: "House".into() });
        b.cells.push(Cell { at: [1, 0, 0], kind: CellKind::Room });
        assert_eq!(b.footprint(), Footprint { min: [0, 0], max: [9, 4] });
        for t in 0..4 {
            b.turns = t;
            let f = b.footprint();
            for (p, _) in b.world_blocks() {
                assert!(f.contains(p[0], p[2]), "turn {t}: {p:?} outside {f:?}");
            }
        }
        b.turns = 1;
        assert_eq!(b.footprint(), Footprint { min: [0, 0], max: [4, 9] });
    }

    #[test]
    fn the_preview_has_a_door_and_a_roof() {
        let b = Building::new(1, [0, 64, 0], BuildingSource::Architecture { pack: "p".into(), style: "House".into() });
        let blocks = b.blocks();
        assert!(blocks.iter().any(|(_, s)| s.starts_with("minecraft:oak_door")));
        assert!(blocks.iter().any(|(p, _)| p[1] == 5));
        let st = structure_of(7, "House", Item::Building(1), &b.world_blocks());
        assert_eq!(st.owner, Some(Item::Building(1)));
        assert_eq!(st.min[1], 64);
    }

    #[test]
    fn deleting_a_village_leaves_its_buildings_on_their_own() {
        let mut s = town();
        s.remove(&[Item::Village(1)]);
        assert!(s.villages.is_empty());
        assert_eq!(s.buildings[0].village, None);
        assert_eq!(s.buildings[0].district, None);
    }

    #[test]
    fn locked_items_are_kept() {
        let mut s = town();
        s.buildings[0].locked = true;
        assert_eq!(s.remove(&[Item::Building(3)]), 0);
        assert_eq!(s.buildings.len(), 1);
    }

    #[test]
    fn moving_spreading_turning_and_copying() {
        let mut s = town();
        let b2 = s.take_id();
        s.buildings.push(Building::new(b2, [30, 64, 10], BuildingSource::Structure { asset: "x".into() }));
        s.translate(&[Item::Building(3)], 5, 0);
        assert_eq!(s.building(3).unwrap().origin, [15, 64, 10]);
        s.spread(&[3, b2], 2.0);
        let (a, b) = (s.building(3).unwrap().footprint().centre(), s.building(b2).unwrap().footprint().centre());
        assert!((b[0] - a[0] - 30.0).abs() <= 1.0, "{a:?} {b:?}");
        s.rotate(&[3, b2], 1);
        let (a, b) = (s.building(3).unwrap().footprint().centre(), s.building(b2).unwrap().footprint().centre());
        assert!((a[0] - b[0]).abs() <= 1.0 && (b[1] - a[1] - 30.0).abs() <= 2.0, "{a:?} {b:?}");
        let copies = s.duplicate(&[s.building(3).unwrap().clone()], &[], 200, 0);
        assert_eq!(copies.len(), 1);
        assert_eq!(s.buildings.len(), 3);
        let Item::Building(c) = copies[0] else { panic!() };
        assert_eq!(s.building(c).unwrap().village, None);
    }

    #[test]
    fn walls_follow_their_line_and_round_trip() {
        let mut s = town();
        let id = s.take_id();
        s.walls.push(Wall { id, village: Some(1), points: vec![[0, 64, 0], [10, 64, 0], [10, 66, 10]], height: 4, thickness: 1, locked: false });
        let cols = s.walls[0].columns();
        assert_eq!(cols.len(), 21);
        assert!(s.protects(10, 5, 0));
        let json = serde_json::to_string(&s).unwrap();
        let back: Settlements = serde_json::from_str(&json).unwrap();
        assert_eq!(back, s);
        let mut list = Vec::new();
        rebuild(&mut list, &s);
        assert_eq!(list.len(), 2);
        let c = s.coverage(2).unwrap();
        assert_eq!(c.get(12, 12), 255, "a building's footprint is kept");
        assert_eq!(c.get(10, 5), 255, "a wall's line is kept");
        assert_eq!(c.get(60, 60), 0, "the land between, in an unlocked village, is not");
        s.villages[0].locked = true;
        assert_eq!(s.coverage(2).unwrap().get(60, 60), 255, "a locked village keeps its whole area");
    }
}
