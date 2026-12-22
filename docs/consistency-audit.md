# Consistency audit (1.5.1)

Massif grew its tools one at a time, and several of them keep their own copy
of the same resource. This page lists, for each resource, where it is
defined and every place that reads or writes it, so that each can be given
one source of truth. Part 1 covers trees and vegetation; the last section
notes other duplicates found on the way, for later passes.

## 1. Trees and vegetation, as of 1.5.0

### 1.1 Two tree generators

| Resource | Defined in | What it is |
|---|---|---|
| **Tree pack kinds** (`TreeKind`, 16) | `massif-core/src/treepack.rs` | WorldPainter-Modernised-style procedural trees: Tall spruces, Slender spruces, Firs, Larches, Giant redwoods, Big oaks, Pale oaks, Birches, Cherry trees, Acacias, Willows, Rainforest giants, Palm trees, Dead trees, Bushes, Azalea bushes. Each makes 8 full-grown variants plus bushes and small trees (`trees_and_sizes`), source `"Massif tree pack"`. Fixed: nothing about them can be edited. |
| **Tree generator presets** (`TreePreset`, 10) and **settings** (`TreeParams`) | `massif-core/src/treegen.rs` | The space-colonisation generator: Oak, Spruce, Birch, Cherry, Palm, Willow, Acacia, Dead tree, Great oak, Giant sequoia, each a `TreeParams` (height, trunk, limbs, droop, reach for the sun, leaves…). Source `treegen::SOURCE`, rooted trees. |

The two share no names: "Birch" (generator) and "Birches" (pack) are two
different trees, and nothing lets a tool built on one use the other.

### 1.2 Where trees are made, by tool

| Place | Reads | Writes | Generator |
|---|---|---|---|
| **Objects ▸ Grow trees** (the tree editor, `massif-app/src/grow_trees.rs`) | a `TreePreset` to start from, its `TreeParams` edited in the dialog | ObjectDefs added to an object layer (new or picked); the settings themselves are **not kept** anywhere | treegen |
| **Forest node** (`massif-terrain/src/nodes/forest.rs`) | `species.1..4`: a **fixed choice** of the 10 preset ids (`oak`…`giant_sequoia`), with share, size, climate and biome ranges | trunks as Points, `kind` = preset name; Coverage mask | treegen (preset only, no custom settings) |
| **Apply** of a Forest (`massif-app/src/terrain/apply.rs`, `forest_trees`) | the Forest node's species slots | object layers **"Forest · {Preset}"** (made again at each Apply, found by name), objects `"Forest {Preset} n"`, and the dimension's `Forest` (trunk positions, `massif-core/src/forest.rs`) | treegen |
| **Edit ▸ Populate** (`massif-core/src/populate.rs`, `populate_ui.rs`) | `TREE_SETS` (14 mixes of `TreeKind` with weights: "Oak and birch forest", "Taiga forest"…), the biome tunings, the vegetation groups | object layers of the sets' names (`treepack::install_mix`), ground covers (`COVERS`), painted per column | tree pack |
| **Vegetation groups** (`massif-core/src/vegetation.rs`) | `Source::Tree(TreeKind name)`, `Source::Layer(object layer name)`, `Source::Plant(block)`; presets in code, the map's in `Registry::vegetation_groups`, the user's in a presets file of the app (`populate_ui::user_groups`) | an object layer and a ground cover named after the group | tree pack (or the map's layers) |
| **Packs panel** (`massif-app/src/packs.rs`) | the 16 `TreeKind`s | an object layer named after the kind (`TreeKind::install`) | tree pack |
| **Workshop tree packs** (`Kind::TreePack`, `.massifpack`; official "Northern Woods" in `workshop_content.rs`) | object layers and their objects, as data | object layers added to the map on install | treegen (at publishing time), then plain data |
| **WorldPainter import** (`massif-legacy/src/layers.rs`) | WP tree layers | object layers through `treepack::install_mix` | tree pack |
| **MassifScript sessions** (`massif-script/src/session.rs`) | tree names → `TreeKind` | object layers | tree pack |
| **Diorama / renders / tests** (`massif-render/src/diorama_sample.rs`, `treegen_render.rs`) | `TreeKind`, `TreePreset` | pictures | both |

### 1.3 Data the trees end up as

| Data | Kept in | Read by |
|---|---|---|
| `ObjectDef` (blocks of one tree) | `Registry::objects` | map render, 3D view (`view3d.rs`, roots by `treegen::SOURCE`), export (`massif-anvil/src/chunk.rs`, rooted trees), Tree sizes, Keep away, packs |
| `ObjectLayerDef` (a species or a mix, its spacing, density, sizes, rules) | `Registry::object_layers` | Objects brush, Layers panel, Populate, export |
| `Forest` (graph trunks) | `Dimension::forest` | map, 3D view, export through `objects::tile_placements` |
| Tree sizes | `Registry::tree_sizes`, `ObjectDef::tree_size` | Tree sizes tool, layers' `size_density` |
| Ground covers (`CoverDef`) | `Registry::covers` (a new map's own: Grass, Tall grass, Ferns…; `packs::PLANT_PRESETS`) | Cover brush, Populate, vegetation groups, export |

### 1.4 Global settings

- The user's vegetation groups (app presets file) — global, outside the map.
- Populate's biome tunings (`Settings::biomes`) — kept per dialog session.
- Nothing global names a default species: each tool has its own defaults
  (Grow trees: Oak; Forest: oak, spruce, birch; Populate: its sets).

### 1.5 The conflicts

1. **Three species lists**: 16 pack kinds (Populate, Packs, groups, WP
   import, scripts), 10 presets (Forest, Grow trees), and whatever Grow
   trees made by hand (an object layer, its settings lost).
2. **A tree edited in Grow trees reaches nothing else**: the Forest node
   cannot pick it, Populate cannot either, and changing it means growing a
   new layer.
3. **Same names, different trees**: "Birch" and "Birches", "Spruce" and
   "Tall spruces" look the same in lists and are not.
4. **The Map Output's Ground cover, Objects and Understory inputs are not
   written by Apply** (only Forest, structures, roads, caves): a graph
   cannot lay plants today.
5. The Forest node's Coverage says "for the ground cover or the
   understory", but nothing turns it into one.

Since the third step of 1.5.1, the Forest node lays its own floor on
Apply (tall grass, ferns, flowers as Populate's covers by name, and the
tree pack's Bushes as a sub-canopy layer: `massif-core/src/undergrowth.rs`),
so a graph can grow plants under its trees. The Map Output's Ground cover,
Objects and Understory inputs are still not written: a later pass can
lay them through the same covers.

## 2. Decision for 1.5.1: species

One catalogue of **species** (`massif-core/src/species.rs`) is the source
every tool picks trees from:

- **Built-in species** are the 10 generator presets (ids `oak`, `spruce`,
  `birch`, `cherry`, `palm`, `willow`, `acacia`, `dead`, `great_oak`,
  `giant_sequoia`) and the 16 pack kinds (ids from their names:
  `tall_spruces`, `big_oaks`, `birches`…).
- **The map's species** (`Registry::species`) are the user's own, made in
  Grow trees, and built-ins edited there (same id, kept in the map).
- A species is found by its id, or by an old name (`Big oaks`, `Oak`), so
  old maps, graphs, groups and scripts keep working.
- **Every tree made from a species remembers it** (`ObjectDef::species`):
  saving a species in Grow trees grows again every tree of the map made
  from it — Forest layers, Populate's layers, groups' layers, Packs' layers.
- The Forest node's species slots, Populate's groups and the Packs panel
  list the same catalogue, and MassifScript accepts a species id or an old
  name (`species.1: "spruce"`, `species.1: "my_fir"`).

## 3. Other duplicates noticed (for later passes)

| Resource | Copies | Note |
|---|---|---|
| Plants / ground covers | a new map's covers (`registry::vanilla_covers`), `packs::PLANT_PRESETS`, Populate's `COVERS` names, vegetation groups' `Plant` members (blocks, no cover) | a group's plants make a cover of its own name rather than reusing a preset |
| Block mixes | `packs::MATERIAL_MIXES`, Workshop material packs, SatMap palettes, the Map Output's Albedo palettes | three ways to say "a mix of blocks for this ground" |
| Biomes | the climate node's `TABLE`, the map's biome list, Populate's `Group::of` families, `auto` rules | names matched by string in each |
| Keep away / filters | brush filter, Populate's `keep_away`, layer rules (`ObjectRules`) | same distances, three settings |
| Villages | village brush, Populate's village sites, Workshop village packs, graph `structures` | the base for 1.6 |
| Tree sizes | built-in 4 + map's own, and each layer's `size_density`, and groups' `sizes` (1–3) | groups count sizes differently |
