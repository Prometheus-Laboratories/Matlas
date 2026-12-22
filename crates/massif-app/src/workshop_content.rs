//! The content of Massif's official Workshop packages, made with Massif's
//! own tools: trees grown by Grow trees, terrains and ground covers as the
//! Layers panel makes them, grounds of the Pattern tool, and structures
//! written as schematics by the same writer as Objects ▸ Save as schematic.
//!
//! `MASSIF_WORKSHOP_CONTENT=<Massif-extensions>/packages/massif cargo test -p massif-app workshop_content`
//! writes each package's content into its folder; the same bytes each time.
//! Without the variable, the test checks that everything is made and reads
//! back as Massif reads an installed package.

use massif_core::Registry;
use massif_core::objects::ObjectLayerDef;
use massif_core::pack_file::{Content, Pack};
use massif_core::packs::{Lay, MaterialMix};
use massif_core::registry::CoverDef;
use massif_core::treegen::TreePreset;
use std::path::{Path, PathBuf};

/// The game's data version the structures are written for (1.21.4).
const DATA_VERSION: i32 = 4189;

fn out() -> Option<PathBuf> {
    std::env::var_os("MASSIF_WORKSHOP_CONTENT").map(PathBuf::from)
}

fn write(dir: &Path, rel: &str, bytes: &[u8]) {
    let p = dir.join(rel);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, bytes).unwrap();
}

fn pack(name: &str, description: &str, content: Content) -> Vec<u8> {
    let mut pack = Pack { name: name.into(), author: "Massif".into(), description: description.into(), made_with: "1.4.0".into(), preview: None, content };
    pack.preview = Some(pack.draw_preview());
    pack.to_bytes()
}

// ------------------------------------------------------------------ trees

/// One object layer of grown trees, as Grow trees adds it: `count` trees
/// and their smaller ones for Tree sizes.
fn grow_layer(reg: &mut Registry, layer: &str, preset: TreePreset, edit: impl Fn(&mut massif_core::treegen::TreeParams), count: usize, seed: u64) -> u16 {
    let mut p = preset.params();
    p.seed = seed;
    // The official packs keep the full look they were published with.
    p.survival = false;
    edit(&mut p);
    let (full, small) = crate::grow_trees::trees(&p, layer, count);
    let first = reg.objects.len() as u32;
    let (n_full, n_small) = (full.len() as u32, small.len() as u32);
    reg.objects.extend(full);
    reg.objects.extend(small);
    let objects: Vec<(u32, u16)> = (first..first + n_full).map(|k| (k, 1)).chain((first + n_full..first + n_full + n_small).map(|k| (k, 0))).collect();
    let indices: Vec<u32> = objects.iter().map(|o| o.0).collect();
    let mut def = ObjectLayerDef::new(layer, &indices, reg);
    def.objects = objects;
    let reach = (first..first + n_full).map(|k| reg.objects[k as usize].reach()).max().unwrap_or(2);
    def.spacing = ((reach as f32 * 1.3) as u16 + 2).clamp(3, 256);
    def.density = 0.75;
    let leaves = if p.leaf_density > 0.0 { format!("minecraft:{}_leaves", p.leaves) } else { format!("minecraft:{}_log", p.wood) };
    def.color = massif_core::objects::guess_color(&leaves);
    reg.add_object_layer(def)
}

/// Northern Woods: the trees of a winter map.
pub fn northern_woods() -> Vec<u8> {
    let (reg, layers) = northern_registry();
    pack("Northern Woods", "Spruces tall and bent by snow, winter birches, frozen snags and old firs, grown by Grow trees.", Pack::gather(&reg, &[], &[], &layers))
}

/// The registry Northern Woods is gathered from, and its layers.
fn northern_registry() -> (Registry, Vec<u16>) {
    let mut reg = Registry::vanilla();
    let layers = vec![
        grow_layer(&mut reg, "Tall spruce", TreePreset::Spruce, |p| p.height *= 1.25, 8, 11),
        grow_layer(&mut reg, "Snow-bent spruce", TreePreset::Spruce, |p| {
            p.gravity = (p.gravity + 0.35).min(1.0);
            p.crook = (p.crook + 0.2).min(1.0);
        }, 6, 23),
        grow_layer(&mut reg, "Winter birch", TreePreset::Birch, |p| p.leaf_density *= 0.55, 6, 37),
        grow_layer(&mut reg, "Frozen snag", TreePreset::Dead, |p| p.wood = "spruce".into(), 6, 41),
        grow_layer(&mut reg, "Old fir", TreePreset::GiantSequoia, |p| {
            p.wood = "spruce".into();
            p.leaves = "spruce".into();
            p.height *= 0.7;
        }, 4, 53),
    ];
    (reg, layers)
}

// -------------------------------------------------------------- materials

const WINTER_MIXES: &[MaterialMix] = &[
    MaterialMix { name: "Wind-packed snow", family: "Winter Ground", color: 0xeef2f6, lay: Lay::Patches(0.5), blocks: &[("snow_block", 72), ("calcite", 14), ("diorite", 8), ("packed_ice", 6)] },
    MaterialMix { name: "Frozen scree", family: "Winter Ground", color: 0x9aa0a6, lay: Lay::Grain, blocks: &[("gravel", 32), ("stone", 24), ("andesite", 16), ("snow_block", 18), ("tuff", 10)] },
    MaterialMix { name: "Frost-bitten tundra", family: "Winter Ground", color: 0x8a8a6e, lay: Lay::Patches(0.6), blocks: &[("coarse_dirt", 28), ("podzol", 20), ("snow_block", 26), ("gravel", 14), ("moss_block", 12)] },
    MaterialMix { name: "Lake ice", family: "Winter Ground", color: 0xa8cbe8, lay: Lay::Patches(0.7), blocks: &[("ice", 50), ("packed_ice", 38), ("blue_ice", 12)] },
    MaterialMix { name: "Icy cliff strata", family: "Winter Ground", color: 0xb4bcc4, lay: Lay::Beds, blocks: &[("stone", 3), ("calcite", 1), ("deepslate", 2), ("packed_ice", 1), ("snow_block", 1)] },
];

/// Winter Ground: terrains and ground covers for snow and ice.
pub fn winter_ground() -> Vec<u8> {
    let mut reg = Registry::vanilla();
    let terrains: Vec<u16> = WINTER_MIXES.iter().map(|m| m.install(&mut reg).0).collect();
    let mut snow = CoverDef::new("Drifted snow", [240, 244, 248], &[("minecraft:snow[layers=1]", 6), ("minecraft:snow[layers=2]", 3), ("minecraft:snow[layers=3]", 1)], 1.0);
    snow.opacity = 0.7;
    let mut shrubs = CoverDef::new("Frozen shrubs", [122, 112, 86], &[("minecraft:dead_bush", 4), ("minecraft:fern", 2), ("minecraft:sweet_berry_bush[age=1]", 1)], 0.06);
    shrubs.soil_only = true;
    let mut frost = CoverDef::new("Hoarfrost", [214, 232, 246], &[("minecraft:snow[layers=1]", 1)], 0.35);
    frost.frost = true;
    let covers: Vec<u16> = [snow, shrubs, frost].into_iter().map(|c| reg.add_cover(c)).collect();
    pack("Winter Ground", "Wind-packed snow, frozen scree, tundra, lake ice and icy cliff strata; drifted snow, frozen shrubs and hoarfrost to paint over them.", Pack::gather(&reg, &covers, &terrains, &[]))
}

// ---------------------------------------------------------------- presets

/// Winter Grounds: the Pattern tool's grounds for snow and ice, of the
/// terrains every map has.
pub fn winter_grounds() -> Vec<(String, crate::tools::PatternPreset)> {
    use massif_core::noise::Basis;
    use massif_core::pattern::{Pattern, PatternKind};
    let base = Pattern::default();
    let preset = |file: &str, name: &str, pattern: Pattern, terrains: &[(&str, f32)]| {
        (file.to_owned(), crate::tools::PatternPreset { name: name.to_owned(), pattern, terrains: terrains.iter().map(|(n, w)| ((*n).to_owned(), *w)).collect(), palette: String::new() })
    };
    vec![
        preset("snowfield", "Snowfield", Pattern { kind: PatternKind::Patches, scale: 26.0, octaves: 5, softness: 0.5, seed: 101, ..base.clone() }, &[("Snow", 0.78), ("Powder Snow", 0.12), ("Stone", 0.1)]),
        preset("tundra", "Tundra", Pattern { kind: PatternKind::Blobs, scale: 30.0, octaves: 4, gain: 0.5, seed: 102, ..base.clone() }, &[("Podzol", 0.25), ("Coarse Dirt", 0.25), ("Snow", 0.35), ("Gravel", 0.15)]),
        preset("windswept-ridge", "Windswept ridge", Pattern { kind: PatternKind::Stripes, noise: Basis::Perlin, scale: 12.0, octaves: 4, stretch: 4.0, angle: 35.0, softness: 0.3, seed: 103, ..base.clone() }, &[("Stone", 0.4), ("Snow", 0.45), ("Gravel", 0.15)]),
        preset("thaw", "Thaw", Pattern { kind: PatternKind::Patches, scale: 24.0, octaves: 4, gain: 0.5, softness: 0.4, seed: 104, ..base.clone() }, &[("Grass", 0.35), ("Snow", 0.4), ("Coarse Dirt", 0.15), ("Moss", 0.1)]),
        preset("ice-floes", "Ice floes", Pattern { kind: PatternKind::Cells, scale: 18.0, softness: 0.05, seed: 105, ..base.clone() }, &[("Ice", 0.5), ("Snow", 0.35), ("Blue Ice", 0.15)]),
        preset("frozen-path", "Frozen path", Pattern { kind: PatternKind::Veins, scale: 40.0, octaves: 3, softness: 0.1, seed: 106, ..base }, &[("Gravel", 0.1), ("Ice", 0.05), ("Snow", 0.85)]),
    ]
}

// ------------------------------------------------------------- structures

/// A box of blocks drawn by hand, written as a schematic.
struct Build {
    size: [u32; 3],
    palette: Vec<String>,
    blocks: Vec<u16>,
}

impl Build {
    fn new(w: u32, h: u32, l: u32) -> Self {
        Self { size: [w, h, l], palette: vec!["minecraft:air".into()], blocks: vec![0; (w * h * l) as usize] }
    }

    fn set(&mut self, x: i32, y: i32, z: i32, state: &str) {
        let [w, h, l] = self.size.map(|s| s as i32);
        if x < 0 || y < 0 || z < 0 || x >= w || y >= h || z >= l {
            return;
        }
        let k = match self.palette.iter().position(|p| p == state) {
            Some(k) => k,
            None => {
                self.palette.push(state.to_owned());
                self.palette.len() - 1
            }
        };
        self.blocks[(x + z * w + y * w * l) as usize] = k as u16;
    }

    fn get(&self, x: i32, y: i32, z: i32) -> &str {
        let [w, _, l] = self.size.map(|s| s as i32);
        &self.palette[self.blocks[(x + z * w + y * w * l) as usize] as usize]
    }

    fn fill(&mut self, a: [i32; 3], b: [i32; 3], state: &str) {
        for y in a[1]..=b[1] {
            for z in a[2]..=b[2] {
                for x in a[0]..=b[0] {
                    self.set(x, y, z, state);
                }
            }
        }
    }

    /// Snow on whatever is open to the sky and stands on a full block.
    fn snow_over(&mut self) {
        let [w, h, l] = self.size.map(|s| s as i32);
        for z in 0..l {
            for x in 0..w {
                for y in (0..h - 1).rev() {
                    let s = self.get(x, y, z).to_owned();
                    if s == "minecraft:air" {
                        continue;
                    }
                    let full = !["slab", "stairs", "fence", "lantern", "ladder", "torch", "door", "trapdoor", "campfire", "chain", "snow", "carpet", "wall", "pane", "bars"].iter().any(|t| s.contains(t));
                    if full && self.get(x, y + 1, z) == "minecraft:air" {
                        self.set(x, y + 1, z, "minecraft:snow[layers=1]");
                    }
                    break;
                }
            }
        }
    }

    fn schematic(&self, name: &str) -> Vec<u8> {
        let v = massif_objects::write::Volume {
            name: name.to_owned(),
            author: "Massif".into(),
            size: self.size,
            palette: self.palette.clone(),
            blocks: self.blocks.clone(),
            origin: [self.size[0] as i32 / 2, 0, self.size[2] as i32 / 2],
            block_entities: Vec::new(),
            biomes: None,
            data_version: DATA_VERSION,
        };
        massif_objects::write::write(&v, massif_objects::write::Format::Sponge3).unwrap()
    }
}

/// A trapper's cabin of spruce logs, its roof under snow, a chimney.
fn cabin() -> Build {
    let mut b = Build::new(9, 9, 7);
    b.fill([0, 0, 0], [8, 0, 6], "minecraft:cobblestone");
    b.fill([1, 1, 1], [7, 3, 5], "minecraft:spruce_planks");
    b.fill([2, 1, 2], [6, 3, 4], "minecraft:air");
    for (x, z) in [(1, 1), (7, 1), (1, 5), (7, 5)] {
        b.fill([x, 1, z], [x, 3, z], "minecraft:stripped_spruce_log[axis=y]");
    }
    b.fill([2, 1, 1], [6, 3, 1], "minecraft:spruce_log[axis=x]");
    b.fill([2, 1, 5], [6, 3, 5], "minecraft:spruce_log[axis=x]");
    b.fill([1, 1, 2], [1, 3, 4], "minecraft:spruce_log[axis=z]");
    b.fill([7, 1, 2], [7, 3, 4], "minecraft:spruce_log[axis=z]");
    b.fill([2, 1, 2], [6, 1, 4], "minecraft:air");
    b.set(4, 1, 1, "minecraft:spruce_door[facing=south,half=lower,hinge=left]");
    b.set(4, 2, 1, "minecraft:spruce_door[facing=south,half=upper,hinge=left]");
    b.set(2, 2, 1, "minecraft:glass_pane[east=true,west=true]");
    b.set(6, 2, 1, "minecraft:glass_pane[east=true,west=true]");
    b.set(1, 2, 3, "minecraft:glass_pane[north=true,south=true]");
    b.set(5, 1, 4, "minecraft:barrel[facing=up]");
    b.set(2, 1, 4, "minecraft:red_bed[facing=east,part=foot]");
    b.set(3, 1, 4, "minecraft:red_bed[facing=east,part=head]");
    b.set(4, 3, 3, "minecraft:lantern[hanging=true]");
    b.fill([2, 1, 2], [3, 1, 2], "minecraft:brown_carpet");
    // A gable roof of stairs along x.
    for (k, y) in [(0, 4), (1, 5), (2, 6)] {
        b.fill([0, y, k], [8, y, k], "minecraft:spruce_stairs[facing=south,half=bottom,shape=straight]");
        b.fill([0, y, 6 - k], [8, y, 6 - k], "minecraft:spruce_stairs[facing=north,half=bottom,shape=straight]");
        if k > 0 {
            b.fill([1, y - 1, k], [1, y - 1, 6 - k], "minecraft:spruce_planks");
            b.fill([7, y - 1, k], [7, y - 1, 6 - k], "minecraft:spruce_planks");
        }
    }
    b.fill([0, 7, 3], [8, 7, 3], "minecraft:spruce_slab[type=bottom]");
    b.fill([7, 1, 3], [7, 7, 3], "minecraft:cobblestone");
    b.set(7, 8, 3, "minecraft:campfire[lit=false,facing=north]");
    b.snow_over();
    b
}

/// A watchtower of spruce on stilts, a ladder, a lantern.
fn watchtower() -> Build {
    let mut b = Build::new(5, 14, 5);
    for (x, z) in [(0, 0), (4, 0), (0, 4), (4, 4)] {
        b.fill([x, 0, z], [x, 12, z], "minecraft:spruce_log[axis=y]");
    }
    b.fill([0, 0, 0], [4, 0, 4], "minecraft:cobblestone");
    b.fill([1, 0, 1], [3, 0, 3], "minecraft:air");
    for y in [4, 8] {
        b.fill([1, y, 0], [3, y, 0], "minecraft:spruce_fence[east=true,west=true]");
        b.fill([1, y, 4], [3, y, 4], "minecraft:spruce_fence[east=true,west=true]");
    }
    b.fill([0, 9, 0], [4, 9, 4], "minecraft:spruce_planks");
    b.set(2, 9, 2, "minecraft:air");
    b.fill([2, 1, 2], [2, 9, 2], "minecraft:ladder[facing=north]");
    for x in 1..4 {
        b.set(x, 10, 0, "minecraft:spruce_fence[east=true,west=true]");
        b.set(x, 10, 4, "minecraft:spruce_fence[east=true,west=true]");
        b.set(0, 10, x, "minecraft:spruce_fence[north=true,south=true]");
        b.set(4, 10, x, "minecraft:spruce_fence[north=true,south=true]");
    }
    b.fill([0, 13, 0], [4, 13, 4], "minecraft:spruce_slab[type=bottom]");
    b.fill([1, 13, 1], [3, 13, 3], "minecraft:spruce_planks");
    b.set(2, 12, 2, "minecraft:lantern[hanging=true]");
    b.snow_over();
    b
}

/// A cairn of stones to mark a pass.
fn cairn() -> Build {
    let mut b = Build::new(5, 5, 5);
    b.fill([0, 0, 1], [4, 0, 3], "minecraft:cobblestone");
    b.fill([1, 0, 0], [3, 0, 4], "minecraft:cobblestone");
    b.fill([1, 1, 1], [3, 1, 3], "minecraft:stone");
    b.set(1, 1, 1, "minecraft:mossy_cobblestone");
    b.set(3, 1, 3, "minecraft:andesite");
    b.set(2, 2, 2, "minecraft:cobblestone_wall[up=true]");
    b.set(2, 3, 2, "minecraft:stone_brick_wall[up=true]");
    b.set(1, 2, 2, "minecraft:stone_slab[type=bottom]");
    b.set(3, 2, 1, "minecraft:cobblestone_slab[type=bottom]");
    b.snow_over();
    b
}

/// A hut on the ice of a lake, its fishing hole beside it.
fn ice_fishing_hut() -> Build {
    let mut b = Build::new(7, 6, 6);
    b.fill([0, 0, 0], [6, 0, 5], "minecraft:packed_ice");
    b.set(5, 0, 1, "minecraft:water");
    b.fill([0, 1, 1], [3, 3, 4], "minecraft:spruce_planks");
    b.fill([1, 1, 2], [2, 3, 3], "minecraft:air");
    b.set(3, 1, 2, "minecraft:spruce_door[facing=east,half=lower,hinge=left]");
    b.set(3, 2, 2, "minecraft:spruce_door[facing=east,half=upper,hinge=left]");
    b.set(1, 1, 3, "minecraft:barrel[facing=up]");
    b.set(2, 3, 3, "minecraft:lantern[hanging=true]");
    b.fill([0, 4, 1], [3, 4, 4], "minecraft:spruce_slab[type=bottom]");
    b.set(5, 1, 2, "minecraft:spruce_fence");
    b.set(4, 1, 1, "minecraft:spruce_trapdoor[facing=north,half=bottom,open=false]");
    b.snow_over();
    b
}

/// What is left of a stone hut: low walls, a fallen lintel.
fn frozen_ruin() -> Build {
    let mut b = Build::new(9, 5, 8);
    let wall = |b: &mut Build, x: i32, z: i32, h: i32| {
        for y in 0..h {
            let s = if (x * 7 + z * 3 + y) % 4 == 0 { "minecraft:mossy_cobblestone" } else if (x + z + y) % 5 == 0 { "minecraft:cracked_stone_bricks" } else { "minecraft:cobblestone" };
            b.set(x, y, z, s);
        }
    };
    let heights = [3, 3, 2, 4, 4, 1, 2, 3, 3];
    for x in 0..9 {
        wall(&mut b, x, 0, heights[x as usize]);
        if x != 4 {
            wall(&mut b, x, 7, heights[(8 - x) as usize].min(3));
        }
    }
    for z in 1..7 {
        wall(&mut b, 0, z, [2, 3, 1, 2, 3, 2][(z - 1) as usize]);
        wall(&mut b, 8, z, [1, 1, 2, 0, 1, 2][(z - 1) as usize]);
    }
    b.fill([3, 0, 7], [5, 0, 7], "minecraft:cobblestone");
    b.set(3, 1, 7, "minecraft:stone_brick_stairs[facing=east,half=bottom,shape=straight]");
    b.set(5, 1, 7, "minecraft:stone_brick_stairs[facing=west,half=bottom,shape=straight]");
    b.fill([3, 0, 3], [5, 0, 3], "minecraft:spruce_log[axis=x]");
    b.set(2, 0, 5, "minecraft:cobblestone_slab[type=bottom]");
    b.set(6, 0, 2, "minecraft:mossy_cobblestone_slab[type=bottom]");
    b.snow_over();
    b
}

/// A wayside shrine: a stone post, a roof, a lantern.
fn wayside_shrine() -> Build {
    let mut b = Build::new(3, 6, 3);
    b.fill([0, 0, 0], [2, 0, 2], "minecraft:stone_bricks");
    b.fill([1, 1, 1], [1, 3, 1], "minecraft:stone_brick_wall[up=true]");
    b.set(1, 4, 1, "minecraft:chiseled_stone_bricks");
    b.fill([0, 5, 0], [2, 5, 2], "minecraft:spruce_slab[type=bottom]");
    b.set(0, 4, 1, "minecraft:lantern[hanging=false]");
    b.set(2, 4, 1, "minecraft:lantern[hanging=false]");
    b.snow_over();
    b
}

/// Winter Outpost's structures: file stem, name, the box.
pub fn winter_outpost() -> Vec<(&'static str, &'static str, Vec<u8>)> {
    vec![
        ("trapper-cabin", "Trapper's cabin", cabin().schematic("Trapper's cabin")),
        ("watchtower", "Watchtower", watchtower().schematic("Watchtower")),
        ("ice-fishing-hut", "Ice fishing hut", ice_fishing_hut().schematic("Ice fishing hut")),
        ("frozen-ruin", "Frozen ruin", frozen_ruin().schematic("Frozen ruin")),
        ("cairn", "Cairn", cairn().schematic("Cairn")),
        ("wayside-shrine", "Wayside shrine", wayside_shrine().schematic("Wayside shrine")),
    ]
}

#[test]
fn workshop_content() {
    // Trees and materials read back as an installed pack is.
    let trees = northern_woods();
    let p = Pack::from_bytes(&trees).expect("Northern Woods reads");
    assert_eq!(p.content.object_layers.len(), 5);
    assert!(p.content.object_layers.iter().all(|l| !l.objects.is_empty()));
    let ground = winter_ground();
    let g = Pack::from_bytes(&ground).expect("Winter Ground reads");
    assert_eq!((g.content.terrains.len(), g.content.covers.len()), (5, 3));
    // Each terrain and cover installs into a map's registry.
    let mut reg = Registry::vanilla();
    for k in 0..g.content.terrains.len() {
        g.install(massif_core::pack_file::ItemKind::Terrain, k, &mut reg);
    }
    for k in 0..g.content.covers.len() {
        g.install(massif_core::pack_file::ItemKind::Cover, k, &mut reg);
    }
    for m in WINTER_MIXES {
        assert!(reg.terrain_by_name(m.name).is_some(), "{} installed", m.name);
    }
    // The grounds name only terrains every map has.
    let vanilla = Registry::vanilla();
    let grounds = winter_grounds();
    for (_, p) in &grounds {
        for (t, _) in &p.terrains {
            assert!(vanilla.terrain_by_name(t).is_some(), "{}: no terrain {t} among {:?}", p.name, vanilla.terrains.iter().map(|t| t.name.as_str()).collect::<Vec<_>>());
        }
        assert!((p.terrains.iter().map(|t| t.1).sum::<f32>() - 1.0).abs() < 1e-3, "{}", p.name);
    }
    // The structures read back as objects.
    let structures = winter_outpost();
    for (stem, name, bytes) in &structures {
        let dir = std::env::temp_dir().join(format!("massif-outpost-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join(format!("{stem}.schem"));
        std::fs::write(&f, bytes).unwrap();
        let read = massif_objects::read(&f).unwrap_or_else(|e| panic!("{name}: {e}"));
        assert!(read.object.blocks.iter().filter(|&&b| b != 0).count() > 10, "{name}");
        assert_eq!(read.left_out, 0, "{name}");
        let _ = std::fs::remove_dir_all(dir);
    }
    let Some(out) = out() else { return };
    write(&out.join("northern-woods"), "pack.massifpack", &trees);
    {
        // Two trees of each layer, as Objects draws them.
        let (reg, layers) = northern_registry();
        let trees: Vec<massif_core::objects::ObjectDef> = layers.iter().flat_map(|&n| reg.object_layer(n).unwrap().objects.iter().filter(|o| o.1 > 0).take(2).map(|o| reg.objects[o.0 as usize].clone())).collect();
        std::fs::create_dir_all(out.join("northern-woods/previews")).unwrap();
        sheet(&trees, 5, 220).save(out.join("northern-woods/previews/1.png")).unwrap();
    }
    write(&out.join("winter-ground"), "pack.massifpack", &ground);
    write(&out.join("winter-ground"), "previews/1.png", g.preview.as_ref().expect("a picture"));
    for (file, p) in &grounds {
        write(&out.join("winter-patterns"), &format!("presets/pattern/{file}.json"), &serde_json::to_vec_pretty(p).unwrap());
    }
    std::fs::create_dir_all(out.join("winter-patterns/previews")).unwrap();
    std::fs::create_dir_all(out.join("winter-outpost/previews")).unwrap();
    pattern_sheet(&grounds).save(out.join("winter-patterns/previews/1.png")).unwrap();
    for (stem, _, bytes) in &structures {
        write(&out.join("winter-outpost"), &format!("structures/{stem}.schem"), bytes);
    }
    structure_sheet(&out.join("winter-outpost/structures")).save(out.join("winter-outpost/previews/1.png")).unwrap();
}

/// The grounds side by side, each a square of 240 blocks in its terrains'
/// colours, three a row.
fn pattern_sheet(grounds: &[(String, crate::tools::PatternPreset)]) -> image::RgbImage {
    let reg = Registry::vanilla();
    let (side, gap, cols) = (240u32, 8u32, 3u32);
    let rows = (grounds.len() as u32).div_ceil(cols);
    let mut img = image::RgbImage::from_pixel(cols * side + (cols - 1) * gap, rows * side + (rows - 1) * gap, image::Rgb([24, 26, 30]));
    for (k, (_, p)) in grounds.iter().enumerate() {
        let terrains: Vec<(massif_core::TerrainId, f32)> = p.terrains.iter().map(|(n, w)| (reg.terrain_by_name(n).unwrap(), *w)).collect();
        let sampler = p.pattern.sampler(&terrains);
        let (ox, oy) = ((k as u32 % cols) * (side + gap), (k as u32 / cols) * (side + gap));
        for z in 0..side {
            for x in 0..side {
                let c = sampler.terrain(x as i32, z as i32).map_or([0, 0, 0], |t| reg.terrain(t).color);
                img.put_pixel(ox + x, oy + z, image::Rgb(c));
            }
        }
    }
    img
}

/// The structures drawn as Objects draws them, three a row.
fn structure_sheet(dir: &Path) -> image::RgbImage {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()).collect();
    files.sort();
    let objects: Vec<massif_core::objects::ObjectDef> = files.iter().map(|f| massif_objects::read(f).unwrap().object).collect();
    sheet(&objects, 3, 300)
}

/// Objects drawn as Objects draws them, `cols` a row in cells of `cell`
/// pixels, each as large as its cell allows.
fn sheet(objects: &[massif_core::objects::ObjectDef], cols: u32, cell: u32) -> image::RgbImage {
    let gap = 8u32;
    let rows = (objects.len() as u32).div_ceil(cols);
    let mut img = image::RgbImage::from_pixel(cols * cell + (cols - 1) * gap, rows * cell + (rows - 1) * gap, image::Rgb([24, 26, 30]));
    for (k, o) in objects.iter().enumerate() {
        let mut o = o.clone();
        o.colors = o.palette.iter().map(|s| massif_core::objects::guess_color(s)).collect();
        let pic = crate::panels::object_picture(&o);
        let [w, h] = pic.size;
        let scale = (cell as f32 * 0.92 / w.max(h) as f32).min(12.0);
        let (sw, sh) = ((w as f32 * scale) as u32, (h as f32 * scale) as u32);
        let (ox, oy) = ((k as u32 % cols) * (cell + gap) + (cell - sw) / 2, (k as u32 / cols) * (cell + gap) + (cell - sh) / 2);
        for y in 0..sh {
            for x in 0..sw {
                let c = pic.pixels[((y as f32 / scale) as usize).min(h - 1) * w + ((x as f32 / scale) as usize).min(w - 1)];
                if c.a() > 0 {
                    img.put_pixel(ox + x, oy + y, image::Rgb([c.r(), c.g(), c.b()]));
                }
            }
        }
    }
    img
}

/// Winter Colours (its composites read from MASSIF_WORKSHOP_CONTENT's
/// `winter-colours/composites`): each colours an eroded range, and its
/// Terrain, wired to the Map Output's, makes Apply lay natural blocks, snow
/// on the heights. Writes the package's preview, the three side by side.
#[test]
fn winter_colours_colour_and_apply() {
    use massif_terrain::engine::{Engine, never};
    use massif_terrain::model::{Component, Graph};
    use std::sync::Arc;
    let Some(out) = out() else { return };
    let dir = out.join("winter-colours");
    let engine = Arc::new(Engine::new(Default::default()));
    let blocks = crate::blocks::BlockLibrary::default();
    let mut panels = Vec::new();
    for stem in ["snowfield", "frozen-coast", "taiga-night"] {
        let component: Component = serde_json::from_slice(&std::fs::read(dir.join(format!("composites/{stem}.json"))).unwrap()).unwrap();
        let mut graph = Graph::from_json(r#"{ "nodes": {
            "range": { "type": "mountain.range", "params": { "seed": 7 } },
            "erode": { "type": "erosion.stream@3", "inputs": { "height": "range" } },
            "colours": { "type": "project:winter", "inputs": { "height": "erode.height", "flow": "erode.flow", "wear": "erode.wear", "deposition": "erode.deposition" } },
            "out": { "type": "output.map", "inputs": { "height": "erode.height", "albedo": "colours.color", "terrain": "colours.terrain" } } } }"#).unwrap();
        graph.components.insert("project:winter".into(), component);
        graph.terrain.size = 1024;
        // The picture: shaded heights in its colours.
        let (c, diags) = massif_terrain::compile::compile(&graph, massif_terrain::space::Space::new(1024), 512);
        assert!(diags.iter().all(|d| d.severity != massif_terrain::compile::Severity::Error), "{stem}: {diags:?}");
        let lod = c.space.lod_for(640);
        let rect = c.space.whole(lod);
        let heights = engine.region(&c, c.output("height").unwrap(), lod, rect, &never).unwrap();
        let albedo = engine.region(&c, c.output("albedo").expect("an albedo"), lod, rect, &never).unwrap();
        panels.push((heights.rect.w, massif_terrain::preview::shade_with(&heights, c.space.sea_level, Some(&albedo))));
        // Applied: the ground's blocks.
        let world = massif_core::generate::generate(&massif_core::generate::GenParams { tiles_x: 8, tiles_z: 8, landform: massif_core::generate::Landform::Flat, ..Default::default() });
        let mut doc = crate::doc::Document::new(world, None, 1);
        let env: Arc<dyn massif_terrain::kernel::Env> = Arc::new(massif_terrain::world::MapEnv::new(&doc.world, 0, 1, "."));
        let mut a = crate::terrain::apply::Applying::start(engine.clone(), &graph, &mut doc, env, 1, false, None).unwrap();
        loop {
            if let Some(r) = a.step(&mut doc, &blocks, None) {
                r.unwrap();
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let mut counts: std::collections::BTreeMap<String, usize> = Default::default();
        let ground = doc.dimension().ground();
        for p in ground.positions().collect::<Vec<_>>() {
            let t = ground.view(p).unwrap();
            for i in 0..massif_core::coords::TILE_AREA {
                *counts.entry(doc.world.registry.terrain(massif_core::TerrainId(t.terrain.get(i))).name.clone()).or_default() += 1;
            }
        }
        let total: usize = counts.values().sum();
        let mut list: Vec<_> = counts.iter().collect();
        list.sort_by(|a, b| b.1.cmp(a.1));
        eprintln!("{stem}: {}", list.iter().map(|(n, c)| format!("{n} {:.1}%", **c as f64 * 100.0 / total as f64)).collect::<Vec<_>>().join(", "));
        let snow: usize = counts.iter().filter(|(n, _)| n.to_lowercase().contains("snow")).map(|(_, c)| c).sum();
        assert!(snow * 20 > total, "{stem}: snow on the heights");
        for n in counts.keys() {
            let n = n.to_lowercase();
            assert!(!["wool", "concrete", "glass", "quartz", "diamond", "terracotta"].iter().any(|w| n.contains(w)), "{stem}: {n} is no natural ground");
        }
    }
    // Three panels side by side, a dark gap between.
    let w = panels[0].0 as usize;
    let gap = 8;
    let width = w * 3 + gap * 2;
    let mut img = image::RgbImage::from_pixel(width as u32, w as u32, image::Rgb([24, 26, 30]));
    for (k, (_, rgb)) in panels.iter().enumerate() {
        for (i, px) in rgb.iter().enumerate() {
            img.put_pixel((k * (w + gap) + i % w) as u32, (i / w) as u32, image::Rgb(*px));
        }
    }
    img.save(dir.join("previews/1.png")).unwrap();
}

/// Every package of the index at MASSIF_WORKSHOP_INDEX (a local one, made by
/// the extensions repository's `massif_pkg.py index --local`) installs through
/// the store as Massif 1.4.0 and does what its page says: the brushes are
/// listed, the packs read, the Pattern grounds offered, the composites and
/// graphs compile, the map opens and the structures are in the Structure tool's list.
#[test]
fn published_packages_install_and_work() {
    use massif_core::package::Kind;
    let Some(index_path) = std::env::var_os("MASSIF_WORKSHOP_INDEX").map(PathBuf::from) else { return };
    let index = massif_packages::Index::parse(&std::fs::read(&index_path).unwrap()).unwrap();
    let root = std::env::temp_dir().join(format!("massif-published-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let mut store = massif_packages::Store::open(root.clone()).unwrap();
    let running = massif_core::package::parse_version("1.4.0").unwrap();
    let location = index_path.to_string_lossy().into_owned();
    let mut kinds = std::collections::BTreeSet::new();
    for p in index.packages.iter().filter(|p| !p.versions.iter().all(|v| v.yanked)) {
        assert!(p.kind.listed(), "{}: a {:?} is not listed in 1.4", p.id, p.kind);
        let plan = store.plan(&index, &p.id, None, &running).unwrap_or_else(|e| panic!("{e}"));
        store.install(&plan, &location, &mut |_| {}).unwrap_or_else(|e| panic!("{}: {e}", p.id));
        kinds.insert(p.kind);
    }
    crate::workshop::refresh_installed(&store);
    for e in store.entries() {
        let (id, dir) = (e.manifest.id.as_str().to_owned(), e.dir.clone());
        match e.manifest.kind {
            Kind::BrushPack => {
                let n = crate::workshop::brush_dirs().iter().filter(|(_, d)| d.starts_with(&dir)).map(|(_, d)| std::fs::read_dir(d).unwrap().count()).sum::<usize>();
                assert!(n >= 3, "{id}: {n} brushes");
            }
            Kind::TreePack | Kind::MaterialPack => {
                let f = crate::workshop::layer_pack_files().into_iter().find(|f| f.starts_with(&dir)).unwrap_or_else(|| panic!("{id}: no pack offered"));
                let pack = Pack::from_bytes(&std::fs::read(f).unwrap()).unwrap();
                if e.manifest.kind == Kind::TreePack {
                    assert!(pack.content.object_layers.len() >= 3, "{id}");
                } else {
                    assert!(pack.content.terrains.len() + pack.content.covers.len() >= 3, "{id}");
                }
            }
            Kind::Preset => {
                let groups = crate::workshop::pattern_presets();
                let (_, grounds) = groups.iter().find(|(n, _)| *n == e.manifest.name).unwrap_or_else(|| panic!("{id}: no Pattern grounds"));
                assert!(grounds.len() >= 3, "{id}");
            }
            Kind::GraphTemplate => {
                let comps = crate::workshop::composites().into_iter().filter(|c| c.key.contains(&id)).count();
                let graphs: Vec<_> = crate::workshop::graphs().into_iter().filter(|g| g.key.contains(&id)).collect();
                assert!(comps + graphs.len() > 0, "{id}: nothing for the generator");
                for g in graphs {
                    let graph = massif_terrain::model::Graph::from_json(&g.json).unwrap_or_else(|e| panic!("{}: {e}", g.name));
                    let (_, diags) = massif_terrain::compile::compile(&graph, massif_terrain::space::Space::new(1024), 256);
                    assert!(diags.iter().all(|d| d.severity != massif_terrain::compile::Severity::Error), "{}: {diags:?}", g.name);
                }
            }
            Kind::Map => {
                let file = std::fs::read_dir(&dir).unwrap().flatten().map(|f| f.path()).find(|f| f.extension().is_some_and(|x| x == "massif")).unwrap();
                let world = massif_format::load(&file).unwrap_or_else(|e| panic!("{id}: {e}"));
                let doc = crate::doc::Document::new(world, None, 1);
                assert!(doc.dimension().ground().positions().count() > 0, "{id}: an empty map");
            }
            Kind::Structure => {
                let files = crate::workshop::schematics_of(&dir);
                assert!(!files.is_empty(), "{id}");
                // In the Structure tool's list, each placing as a structure.
                crate::structure_tool::refresh_list();
                let list = crate::structure_tool::list_sections();
                let sec = list.iter().find(|s| s.key == format!("pkg:{id}")).unwrap_or_else(|| panic!("{id}: not in the Structure tool's list"));
                assert_eq!(sec.files.len(), files.len(), "{id}");
                let ground = massif_structures::ground::Flat { height: 64, water: None };
                for f in &files {
                    let def = crate::structure_tool::schematic_def(f).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
                    massif_structures::schematic::build(&def, &ground, [0, 0], 0, true, 1, 1, 0).unwrap_or_else(|e| panic!("{}: {e}", f.display()));
                }
            }
            k => panic!("{id}: {k:?} is not published in 1.4"),
        }
        eprintln!("{id} {}: installs and works", e.record.version);
    }
    eprintln!("kinds: {kinds:?}");
    let _ = std::fs::remove_dir_all(&root);
}
