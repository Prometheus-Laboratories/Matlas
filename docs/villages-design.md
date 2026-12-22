# Villages and buildings in 1.5 — design

Status: design for Massif 1.5, nothing built yet. It turns the direction
note's sections on villages, buildings, packs, protection, the Workshop and
the Asset Library (§6–§25, §29) into one plan. Where the note decides, this
page only names the decision and says how it is built; where the note
leaves a choice open, this page makes it and says so (marked **Decided
here**).

What 1.5 replaces: the village brush of 1.2–1.4 (`structure_tool.rs`,
`building_tool.rs`) and its folder format (`docs/village-packs.md`, format
1). What it keeps: the six village stages of `massif-structures::village`
(site, roads, walls, plots, buildings, props) as the engine behind the new
tools, the `Structure` type as what is drawn and exported, the Workshop's
store and index, the Luau sandbox, graph areas and Apply.

**Built in the 1.6 preview** (`docs/villages.md`): the Village, Building and
Selection tools, villages with districts (a level this page did not have:
village → district → building), buildings of cells, walls along a line,
the transform box, copy and paste, the Building Designer, Apply keeping
placed buildings' land and the Asset Library's Villages tab, over
`massif_core::settlements` (saved in the map's metadata, each building and
wall built into a `Structure` with `owner`). Two choices differ from this
page: a building placed inside a village **joins it** (and its district)
by itself, **Leave the village** making it one on its own, since the
preview has no regeneration for that to upset; and the hierarchy is shown
as a tree in the Village and Selection tools' Tool Settings. Generation is
a placeholder (plain blocks per cell) until Architecture Packs come.

## 1. The entity model

### 1.1 Entities and their results

A map's dimension gains a list of **entities**: what the user placed and
can select, edit, lock and build again. Each entity's blocks stay a
`massif_core::structures::Structure` (the type the map, the 3D view and the
export already handle), which now names its owner.

```rust
// massif-core::entities
pub struct EntityId(u32);            // never given twice in a map, like Structure::id

pub enum Entity {
    Village(Village),
    Building(Building),
    Component(Component),            // a road, a field or pasture, a wall of a village
}

pub struct Village {
    pub id: EntityId,
    pub name: String,
    pub pack: PackRef,               // the Village Pack, `<id>@<version>`
    pub area: VillageArea,           // its outline (§2.2)
    pub density: Option<MaskRef>,    // the painted density, if any
    pub axes: Vec<Polyline>,         // roads drawn before generating (Road mode)
    pub params: ParamValues,         // the pack's settings, as set on the village
    pub seed: u64,
    pub lock: Lock,
}

pub struct Building {
    pub id: EntityId,
    pub parent: Option<EntityId>,    // its village, or none: a building on its own
    pub source: BuildingSource,
    pub placement: Placement,        // origin, quarter turns, footprint (overhangs included)
    pub overrides: ParamValues,      // only what was set on this building (§1.3)
    pub seed: u64,
    pub category: Option<String>,    // the village's category it fills (`house`, `school`)
    pub pinned: bool,                // changed by hand: a regeneration keeps it (§1.4)
    pub lock: Lock,
}

pub enum BuildingSource {
    /// A schematic placed as it is: a Structure package's, a Village Pack's, a file.
    Static { asset: AssetRef },
    /// Cells interpreted by an Architecture Pack.
    Procedural { pack: PackRef, cells: Cells, style: Option<String> },
}

pub struct Component {
    pub id: EntityId,
    pub parent: EntityId,            // always a village
    pub kind: ComponentKind,         // MainRoad, SideRoad, Path, Field, Pasture, Enclosure, Wall
    pub shape: Shape,                // a polyline (roads, walls) or a polygon (fields)
    pub overrides: ParamValues,
    pub pinned: bool,
    pub lock: Lock,
}
```

- `Structure` gains `owner: Option<EntityId>`. One structure per building,
  one per component, one for a village's own leftovers (its square
  pieces). The existing draw, export, 3D and "is it the graph's" code goes
  on working on structures; selection goes from a structure to its owner.
- `PackRef` is `<package id>@<version>` for a Workshop package and
  `folder:<path>` for a pack in a folder (for its maker). `AssetRef` is a
  `PackRef` plus the file inside it.
- `ParamValues` is a map from a pack's parameter id to a value (number,
  bool, choice, block); it is checked against the pack's declarations when
  read (§4.4), and a value the pack no longer declares is kept, unused, and
  shown greyed.

**Decided here — an entity list beside the structures, not inside them.**
The `Structure` stays the resolved blocks (fast to draw and export, already
in every map); the entity is the small editable description. This keeps
maps of 1.4 readable unchanged and keeps the history's edits of structures
(`Edit::structures`) as they are; an entity edit is a history step carrying
both the entity and its new structures.

### 1.2 Parents and what is not an entity

- A building's `parent` is optional (note §8): a house, a farm, a tower
  placed alone has none; nothing makes a village of one house.
- A component always has a village parent. A road or a river outside a
  village is not an entity (note §7).
- Lampposts, barrels, fences, gardens, interior decoration are not entities
  (note §7): they are blocks of their parent's structure — a lamppost of
  its road's, a garden of its house's, a field's fence of its field's. They
  are never selected alone.
- No outliner. The hierarchy is two levels deep (village → buildings and
  components) and is shown only in Tool Settings ("Part of Northbrook ·
  Select the village").

### 1.3 Inheritance

A building's settings are its village's, with its own on top:

- **Effective value** = `building.overrides[k]` if set, else
  `village.params[k]` if the village's pack passes it down (its
  declarations say which parameters reach its buildings), else the
  Architecture Pack's default.
- Tool Settings shows an inherited value plain and an overridden one with
  a dot and a reset arrow; **Reset** on one setting removes it from
  `overrides`, **Reset all** empties them.
- Changing the village changes every building through what it did not
  override: a building with `overrides = {roof: flat}` keeps its flat roof
  when the village goes from Wealth 2 to 4, and takes the new wealth.
- Changing a building's style or source by hand pins it (§1.4).

### 1.4 Pinned and locked

Two levels, so that the note's two wishes (§10: hand-made changes survive
a regeneration by default; §23: an explicit protection) do not get in each
other's way.

| | Pinned | Locked |
|---|---|---|
| How | Set by itself when the user changes the entity by hand (moved, replaced, overridden, cells edited); a toggle can unpin. | The lock toggle in Tool Settings (and Ctrl+L). Any entity. |
| Village regeneration, Reroll of the village | Keeps it as it is. | Keeps it as it is. |
| Its own Reroll, edits in Tool Settings | Allowed. | Refused; the controls are shown disabled with "Locked". |
| Move, resize, delete | Allowed. | Refused until unlocked (Delete says so instead of acting). |
| Tools on the map: sculpt, raise/lower, flatten, erase, fill, Populate | Allowed. | Do nothing on its footprint (the brush outline hatches it, as Keep away does). |
| Paint terrain, biomes, layers around and under it | Allowed. | Allowed (note §23): a lock protects shape and blocks, not colours. |
| Terrain Apply | Its land is kept (§5). | Its land is kept (§5). |

**Decided here — what a lock covers:** position, shape, parameters and
generated content together, as one toggle. Separate locks per aspect were
weighed and dropped: four toggles per building is the kind of UI the note
asks to avoid, and none of the note's cases needs them apart.

A village's lock locks the village entity (its area, parameters, seed)
and, for the tools and Apply, its whole area; its buildings keep their own
locks (a locked village can still have one unlocked house re-rolled).

When keeping a pinned or locked entity makes an operation impossible (a
regeneration whose new roads would cross a pinned house), the operation
goes ahead around it and says what it could not do, listing the entities
("2 houses kept where the new main road runs: the road goes round them"),
never deleting them silently (note §10).

## 2. The Village Tool

### 2.1 Where it is

World's toolbar gets three tools in place of the village brush and the
Building tool of 1.2: **Select** (by the hand and the eyedropper), **Village**
and **Building**. Tool Settings shows the active tool's settings, or the
selection's when something is selected (note §6). Brush Settings is unused
by them.

### 2.2 Making a village

Tool Settings, top to bottom:

1. **Pack** — the Asset Library's picker filtered to Village Packs (§6):
   installed ones, folders added, and the game's own villages, which come as
   built-in Village Packs.
2. **Area** — a segmented control: **Rectangle** (as today), **Lasso**,
   **Road**, with **Density** as a toggle under them.
   - Rectangle: drag on the map.
   - Lasso: draw an outline. The area is the outline's columns that pass
     World's filters (Only on, Except at, height range): the existing
     `Filter` decides each column, as it does for brushes.
   - Road: draw the main axes as polylines (click points, double-click to
     end); the village's main roads follow them, its area is the axes'
     surroundings out to the pack's reach.
   - Density: after the area, paint a density mask over it (the selection
     brush, its strength the density). The pack reads it per plot.
3. **The pack's own settings** — generated from its declarations (§4.4).
4. **Seed** and **Generate**.

The village is built on a job, off the interface thread, as one World
history step. There is no preview step before it (note §9): Ctrl+Z, or
editing it, is how one changes one's mind.

**Under an overhang (note §9)** — **Decided here:** a village's area gets a
height band: by default the surface (topmost floor) of each column; with
the Lasso, holding Alt while drawing takes the floor nearest the height
under the cursor's first click instead, so that a cave floor or the land
under an arch can be the area. The plot finder (`Ground::floor`) is asked
for the floor within that band. The 3D view's picking already gives the
hit height.

### 2.3 Editing a village

Selected (by its outline or its name label on the map), its Tool Settings
show its pack, its settings, seed and these actions:

- **Area**: the rectangle's handles, or **Add to area** / **Take from
  area** with the lasso. Growing builds in the new land only: existing
  buildings, roads and fields stay; new plots are taken from the new roads
  and the old roads' free sides. Shrinking removes the unpinned entities
  outside the new area and lists the pinned and locked ones it kept.
- **Density**: paint again; applies on the next Regenerate.
- **Pack**: changing it is a regeneration with the new pack (pinned
  buildings stay, with their own sources).
- **Regenerate** (same seed, new settings) and **Reroll** (new seed): every
  unpinned, unlocked child is built again; pinned and locked ones stay and
  the new layout keeps clear of them.
- **Merge**: with two or more villages selected (Ctrl+click). **Decided
  here:** the merged village takes the pack and settings of the village
  selected first; the others' buildings become its children, pinned, with
  their sources unchanged (so a building of another pack stays as it was);
  their areas are joined; roads are rejoined on the next Regenerate. Merging
  never rebuilds by itself.
- **Lock**, **Delete** (the village and its unpinned children; asks when it
  has pinned ones: delete them too, or keep them as buildings on their
  own).

Moving a single house with its roads, foundations and paths rebuilt is not
in 1.5 (note §10, §30).

## 3. The Building Tool and the Building Designer

### 3.1 Placing

Tool Settings show the Asset Library filtered to what can be a building:
Structure packages and Village Packs' schematics (static), Architecture
Packs and local models (procedural). Picking one shows its footprint under
the cursor, snapped to the floor; **R** turns it a quarter turn (unless the
pack forbids turning, note §21); a click places it. Its foundation is sunk
and the land levelled round it as villages do today (`buildings::fit`,
`level_under`). A procedural pick starts from the pack's default cells, or
from the model picked.

**Decided here — joining a village:** a building placed inside a village's
area is placed on its own (`parent: None`) and Tool Settings offers **Join
Northbrook**; joining makes it a pinned child. Joining by itself would make
a regeneration of that village treat it as its own when the user meant a
lone building.

### 3.2 Editing a building

As the note's §21 lists, by source:

- **Static**: preview, **Replace** (another schematic of the same category
  or any), turn, the placement settings the pack declares.
- **Procedural**: its parameters (inherited and overridden, §1.3), style,
  **Reroll** (new seed; cells, pack and explicit settings kept — note §19),
  **Open in Building Designer**, **Make static** (asks: it cannot be edited
  as cells afterwards), **Export as schematic** (`.schem`, `.nbt`,
  `.litematic`, the formats `massif-structures` writes).
- Both: Lock, Delete, the parent line ("Part of Northbrook · Select it ·
  Leave the village").

Several buildings selected: the settings they share (same pack, same
declaration) with mixed values shown as "—"; no Reroll for several (note
§19).

### 3.3 The Building Designer

A window of its own (`egui` viewport, as the Object window is), not a
workspace (note §20). It opens from the Building Tool, from a selected
procedural building, from the Asset Library's local models, and from the
home screen without a map.

- Its view is the 3D viewer's renderer over a scene of its own: a flat
  stage (grass, sand, or neutral), never the map.
- Cells are edited like blocks in the game, one cell at a time: click a
  face to add a cell there, Alt+click to remove, the cell type from a strip
  of the types the pack declares. A ghost cell follows the cursor.
- The pack's settings in a side column, Reroll, and three actions: **Apply
  to the building** (one World history step), **Save as model** (to the
  local Asset Library), **Close**.
- It has its own undo (cells and settings), apart from World's (note §4).
- No block editing in it, ever (note §20).

## 4. Pack formats

Both are Workshop packages (`docs/packages.md`), each with a
`massif-package.json` of its kind, `"massif": ">=1.5.0"`. The Workshop's
check accepts them from 1.5 (1.4 refuses them, "come with Massif 1.5").

### 4.1 Village Pack — `kind: "village-pack"`

```
example.harbour-town/
  massif-package.json      kind "village-pack"; dependencies: its Architecture Pack, Structure packages
  village.json             format 2: categories, rules, infrastructure, parameters
  structures/              static buildings by category
    house/cottage_1.nbt …
    school/school_1.nbt
  parts/                   pieces the infrastructure uses
    lamppost.nbt  bridge_pillar.nbt  wall_tower.nbt  wall_gate.nbt
  scripts/village.luau     optional: rules beyond what village.json says
  README.md  icon.png  previews/
```

`village.json` (format 2):

```json
{
  "format": 2,
  "architecture": "example.harbour-architecture",
  "parameters": [
    { "id": "wealth", "type": "slider", "min": 1, "max": 5, "default": 3, "label": "Wealth", "inherit": true },
    { "id": "walls", "type": "bool", "default": false, "label": "Walls" }
  ],
  "categories": {
    "house":  { "kind": "residential", "sizes": ["small", "medium"],
                "buildings": { "structures": "structures/house", "procedural": { "cells": [[2, 2], [3, 4]] } } },
    "school": { "per": { "category": "house", "every": 50 }, "min": 0, "max": 3,
                "buildings": { "structures": "structures/school" } },
    "market": { "place": "square", "count": [2, 6] },
    "fish_shop": { "share": 0.04, "near": { "water": 12 } }
  },
  "infrastructure": {
    "roads": {
      "main": { "width": 3, "blocks": { "minecraft:cobblestone": 3, "minecraft:andesite": 1 } },
      "side": { "width": 2 },
      "path": { "width": 1 },
      "over_water": { "pillars": "parts/bridge_pillar.nbt", "rails": "minecraft:spruce_fence", "deck": "minecraft:spruce_planks" },
      "props": { "every": [14, 40], "parts": ["parts/lamppost.nbt"] }
    },
    "fields": { "share": 0.1, "crops": ["wheat", "carrots"], "pastures": 0.3 },
    "walls": { "when": "walls", "block": "minecraft:stone_bricks", "height": 6,
               "tower": "parts/wall_tower.nbt", "gate": "parts/wall_gate.nbt", "around": "built" }
  }
}
```

- **Categories are the pack's own** (note §14): any name; `kind` (one of
  residential, civic, commercial, farm, infrastructure, decoration) only
  tells Massif how to count it (residential ones are the "houses" a size
  asks for). Each category draws from static structures, from procedural
  buildings of the pack's Architecture Pack, or both.
- **Distribution** by `share`, `per` (one for every N of another category),
  `min`/`max`/`count`, and the placement primitives `place` (`square`,
  `edge`, `centre`, `corner`, `street`), `near` (another category, water,
  forest, high ground: Massif's primitives, note §14), `avoid`. These are
  the 1.2 rules (`share`, `max`, `centre`, `edge`, `near`, `prefer`)
  generalised; anything beyond them goes in `scripts/village.luau`.
- **One Architecture Pack at most** (note §13), named by id; it is a
  dependency in `massif-package.json`.
- **Infrastructure behaviour comes from the pack** (note §11): what a road
  does over water, what a wall is made of, where props go. Massif gives the
  environment (water, slope, forest, heights) and the primitives; it codes
  no style.
- Format 1 packs (the 1.2 folders, the game's villages) are read as format
  2 by a converter in `massif-structures::village::pack`: their type folders
  become categories with the 1.2 rules, their `props/` become road parts.
  Nothing a 1.4 user made stops working.

### 4.2 Architecture Pack — `kind: "architecture-pack"`

```
example.harbour-architecture/
  massif-package.json        kind "architecture-pack"; entry "scripts/building.luau"
  architecture.json          cell size and types, parameters, material sets
  scripts/building.luau      the generator
  parts/                     optional schematic fragments (a door frame, a dormer)
  models/                    optional ready models (cells + settings) the library lists
```

`architecture.json`:

```json
{
  "format": 1,
  "cell": [5, 5, 5],
  "cell_types": ["room", "canopy", "arch", "garden", "terrace", "balcony"],
  "turn": true,
  "parameters": [
    { "id": "wealth", "type": "slider", "min": 1, "max": 5, "default": 3, "label": "Wealth" },
    { "id": "occupation", "type": "select", "options": ["farmer", "merchant", "blacksmith"], "default": "farmer" },
    { "id": "roof", "type": "select", "options": ["auto", "gabled", "flat"], "default": "auto", "label": "Roof type" },
    { "id": "interior", "type": "bool", "default": true }
  ],
  "materials": [
    { "weight": 3, "roof": "minecraft:bricks", "beams": "minecraft:spruce_log", "walls": "minecraft:white_terracotta" },
    { "weight": 2, "roof": "minecraft:deepslate_tiles", "beams": "minecraft:oak_log", "walls": "minecraft:calcite" }
  ]
}
```

- The cell size is the pack's (note §15); cell types are a fixed set of
  Massif's primitives plus the pack's own names mapped onto them
  (`"shop_front": "canopy"`), so the Designer can show and place them.
- **Material sets** are drawn as wholes, by weight (note §17), not block by
  block.
- `scripts/building.luau` exports `generate(cells, params, rng, materials,
  api)`. It sees cells with their neighbours (shared walls, which side is
  outside, what is above and below), and writes through grouped primitives
  (`api.wall(face, spec)`, `api.roof(cells, spec)`, `api.fill(box, block)`,
  `api.place(part, at, turn)`, `api.stairs_between(a, b)`), so that Rust does
  the block work and Luau the decisions (note §26). Blocks may overhang the
  cells (roofs, balconies, foundations, note §15); the footprint used for
  collisions is what was written, not the cells.
- Generation needs no permission: it receives the cells and settings and
  returns blocks into a buffer; it cannot read or change the map, the
  disk or the network. The sandbox's time and memory budget per call
  applies (a building that takes too long is reported, not hung on).

### 4.3 Scripts in village packs

`scripts/village.luau` may export hooks, each optional, called with the
stage's data and the same grouped API: `choose_category(plot, counts,
env)`, `accept_plot(plot, category, env)`, `road_over_water(span, env)`,
`decorate_road(road, env)`. Without a script the pack is data only.
Developer mode's **Reload scripts** reads them again (note §27).

### 4.4 Parameter declarations

One schema for both packs, from which Tool Settings and the Designer make
their controls (note §18): `id`, `type` (`slider`, `int`, `float`, `bool`,
`select`, `block`), `min`/`max`/`step`, `options`, `default`, `label`,
`help`, and for a Village Pack `inherit` (whether its buildings receive
it). Controls are the existing widgets (`widgets::Field`, `switch`,
`button_group`, the block picker); no pack draws its own UI.

### 4.5 Versions in maps

Maps keep references, not packs (note §29):

- every entity keeps the `PackRef` (`<id>@<version>`) it was built with;
- an update installed never changes a built entity by itself: its blocks
  stay until the user regenerates it, and its Tool Settings say "Built with
  1.0.0 — 1.1.0 installed · Rebuild with 1.1.0";
- generation is deterministic for the same pack version, settings and seed
  (a test, §7);
- a pack not installed: the map opens, everything built stays as it is, a
  notice names the missing packages with a button to the Workshop, and the
  entities that need them show the same in Tool Settings and cannot be
  regenerated;
- the Workshop keeps every published version (they never change), so
  "install the version this map was made with" is possible; **Decided
  here:** Massif offers it only when the installed version cannot open the
  entity's settings, not as a routine step;
- no packs inside `.massif` files. A later "Share with its packages" export
  can put them beside the map in a zip.

## 5. Apply and placed buildings

Today Apply rewrites the land everywhere but in protected graph areas,
replaces the structures the graph laid (`StructureSource::Graph`), and
leaves the user's structures at their heights: a house placed by hand ends
up floating or buried when the graph changes the land under it.

In 1.5:

- **Every user entity keeps its land**: a building's footprint plus its
  levelled margin (what its `Structure::ground` records), a component's
  shape, and, for a village, its buildings' and components' footprints.
  Together they are a protection mask, built as `areas::Weights` and taken
  out of what Apply writes (`Weights::without`), as protected areas already
  are, with a fade of 6 blocks so that no wall shows at the edge.
- **A locked village keeps its whole area** (the land between its houses
  too), and so does a protected graph area.
- **Decided here — default for an unlocked village:** keep only what is
  built (footprints), so that a regraded valley can still reshape the
  meadows between farms. Locking is the way to keep all of it.
- **Before writing**, Apply measures each kept entity's seam (the height
  difference between the kept land and the new land round its edge) and,
  when any is over 4 blocks, says so in its confirmation: "3 buildings sit
  more than 4 blocks off the new land: Northbrook's church, …". Apply goes
  ahead on confirm.
- Apply stays one World history step (note §4): Ctrl+Z restores the land
  and the graph's structures.
- The graph's own villages (Village Generator) stay the graph's: replaced
  by each Apply, never protected. **Take over** on one (Tool Settings)
  turns it into a user village entity with its pack and settings, which
  Apply then protects.

## 6. Asset Library and Workshop

- The Workshop finds and installs (1.4). The **Asset Library** is a picker
  of what is available locally (note §25), one component used by every
  tool with a filter: the Village Tool shows Village Packs, the Building
  Tool Structures, Architecture Packs and local models, the brushes panel
  brush packs, the Node Library composites.
- Sources: Workshop packages (the store), folders added by the user (for
  pack makers, with Reload), Massif's built-ins (the game's villages), and
  local models (saved from the Designer, in the app's data folder).
- Each card: picture, name, source (Workshop · folder · built-in · local),
  version, and the mods it needs, visible before use (note §28).

## 7. Test plan

Unit (`massif-core`, `massif-structures`):

- entity serialisation: a map with villages, buildings, components and
  locks saves and opens the same; a 1.4 map opens with no entity and the
  same export bytes;
- migration: a 1.2–1.4 village (`Recipe::Village`, pieces with `key`)
  becomes a village entity with one static building per piece, and its
  export is byte for byte the same;
- inheritance: effective values for set, unset, reset and removed
  parameters; a village change reaches only non-overridden values;
- pinned and locked: a regeneration keeps pinned and locked children at
  the same blocks; a locked entity refuses move, delete, edit; a pinned one
  allows them;
- determinism: the same pack version, settings and seed give the same
  blocks (hash of the structures), for static and procedural buildings and
  whole villages, on two runs and two threads;
- format 2 parsing and the format 1 converter, with the pack check's
  messages for each mistake (unknown category kind, bad parameter type,
  missing Architecture Pack, schematic missing);
- Apply protection: heights under a kept footprint unchanged to the bit;
  outside the fade, the graph's heights; the seam measure on a known
  slope;
- Luau: a generator in a loop is stopped by the budget; `io`, `os.execute`,
  `require` outside the package fail; the grouped API writes the expected
  blocks.

App (`massif-app`, kittest, offscreen renders):

- the Select tool: building over component over village at one point;
  Ctrl+click adds; an empty click clears; Tool Settings switch with the
  selection;
- Tool Settings generated from a pack's declarations (each control type),
  inherited and overridden values shown and reset;
- Village Tool: rectangle, lasso with a filter (Only on), road axes; grow,
  shrink, merge; regeneration keeps a pinned house;
- Building Tool: place, turn, join a village, make static, export;
- Building Designer: add and remove cells, undo inside it, apply to the
  map as one step;
- Workshop: install a village pack → it is in the Village Tool's list
  without restart; remove → gone, and a map using it shows the notice;
  an update leaves a built village unchanged;
- renders (`MASSIF_SNAPSHOT_DIR`, and `MASSIF_SNAPSHOT_PPP=2`) of each
  tool's Tool Settings, the Designer, a village on a hilly map before and
  after an Apply.

Timings (`MASSIF_PERF=1`, best of several runs, CPU time):

- a 300 × 300 village of a static pack built in under 2 s; one procedural
  building of 12 cells in under 50 ms; a 1000 × 1000 town under 15 s;
- Apply with 200 kept buildings no more than 10 % slower than without;
- selection hit test under 1 ms with 2,000 entities.

In the game (`tools/minecraft_check.py --structures`): a village of each
reference pack exported and loaded on the 1.21 server, its blocks,
villagers and chests as placed.

## 8. Order of work for 1.5

Each step lands on its own and leaves Massif usable.

1. **Entities**: the model, saving, the 1.4 migration, `Structure::owner`.
   Unlocks everything else.
2. **Select tool** and entity Tool Settings, lock and pin. The old village
   brush still places villages, now as entities.
3. **Village Pack format 2** (static buildings), the converter, the
   Asset Library component, the **Village Tool** with Rectangle and Lasso,
   grow and shrink.
4. **Apply protection** and the seam warning.
5. **Architecture Packs**: the Luau generator API, `architecture.json`, a
   reference pack, the **Building Tool** and the **Building Designer**.
6. **Village scripts** (hooks), Road and Density modes, Merge.

Later than 1.5: moving a house with its roads rebuilt, joining a village's
roads to roads outside it, block substitutes for missing mods, the
"Share with its packages" export.
