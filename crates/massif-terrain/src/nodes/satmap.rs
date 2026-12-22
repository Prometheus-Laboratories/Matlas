//! SatMap (`color.satmap`): the ground coloured as satellite pictures show
//! mountains, from its height, its slope, its hollows and what erosion did
//! to it. A palette is two gradients over the height — the ground's (soil,
//! grass, snow) and the rock's — and two colours: the sediment laid in the
//! valleys and the dark of gullies. Steep ground takes the rock's gradient,
//! gentle ground the ground's; hollows and the water's paths darken toward
//! the gully colour, crests lighten, deposits take the sediment's colour.

use crate::kernel::{Ctx, Footprint, Grid};
use crate::noise::Fbm;
use crate::params::{Params, Value, eval_gradient, parse_color};
use crate::registry::{Choice, Family, Kernel, NodeSpec, ParamSpec, PortKind, PortSpec, Section, Unit};
use crate::space::Space;
use massif_core::graph::materials;

/// A palette: the ground's and the rock's gradients over the height (sRGB
/// stops from the lowest ground at 0 to the highest at 1), the colour of
/// sediment and the colour of gullies.
pub struct Palette {
    pub name: &'static str,
    pub ground: &'static [(f64, &'static str)],
    pub rock: &'static [(f64, &'static str)],
    pub sediment: &'static str,
    pub gully: &'static str,
}

/// The palettes Massif ships, after satellite pictures of real ranges.
pub static PALETTES: &[Palette] = &[
    Palette {
        name: "alpine",
        ground: &[(0.0, "#4a5a2c"), (0.3, "#66693a"), (0.55, "#7a7158"), (0.74, "#8b8780"), (0.82, "#dfe3e7"), (1.0, "#f4f6f8")],
        rock: &[(0.0, "#5c5850"), (0.5, "#74716a"), (0.8, "#8a8883"), (1.0, "#b4b7bb")],
        sediment: "#8b8170",
        gully: "#36332e",
    },
    Palette {
        name: "olive",
        ground: &[(0.0, "#46472a"), (0.45, "#575733"), (0.8, "#666243"), (1.0, "#747059")],
        rock: &[(0.0, "#716d66"), (0.6, "#88847c"), (1.0, "#9c9891")],
        sediment: "#7a735a",
        gully: "#2f2d28",
    },
    Palette {
        name: "ochre",
        ground: &[(0.0, "#6f6146"), (0.35, "#8b7a58"), (0.75, "#9e8c66"), (1.0, "#ad9c78")],
        rock: &[(0.0, "#4e4033"), (0.5, "#604e3c"), (1.0, "#76644e")],
        sediment: "#a99a76",
        gully: "#29241f",
    },
    Palette {
        name: "desert",
        ground: &[(0.0, "#dcc195"), (0.4, "#d2a875"), (0.8, "#c38d5c"), (1.0, "#b57a4d")],
        rock: &[(0.0, "#a5653f"), (0.5, "#8f5236"), (1.0, "#7a4630")],
        sediment: "#e2cda2",
        gully: "#6a4630",
    },
    Palette {
        name: "badlands",
        ground: &[(0.0, "#b5552d"), (0.14, "#d68a4a"), (0.28, "#e8c38a"), (0.42, "#a0432a"), (0.56, "#d9a06a"), (0.7, "#8c3d27"), (0.85, "#e3c9a0"), (1.0, "#b05a35")],
        rock: &[(0.0, "#9a4627"), (0.14, "#b87440"), (0.28, "#caa574"), (0.42, "#843722"), (0.56, "#b9875a"), (0.7, "#723220"), (0.85, "#c4ab86"), (1.0, "#94492b")],
        sediment: "#d8b88c",
        gully: "#5e3222",
    },
    Palette {
        name: "highlands",
        ground: &[(0.0, "#3c6229"), (0.4, "#557634"), (0.75, "#75774a"), (1.0, "#8a8672")],
        rock: &[(0.0, "#67635c"), (0.6, "#7f7c76"), (1.0, "#96938e")],
        sediment: "#857858",
        gully: "#303b26",
    },
    Palette {
        name: "tundra",
        ground: &[(0.0, "#5c6848"), (0.35, "#777a5f"), (0.62, "#96948a"), (0.8, "#dcdfe1"), (1.0, "#f4f6f8")],
        rock: &[(0.0, "#5a5a56"), (0.6, "#767672"), (1.0, "#a3a5a7")],
        sediment: "#8b8878",
        gully: "#383a37",
    },
    Palette {
        name: "volcanic",
        ground: &[(0.0, "#3a3532"), (0.4, "#4a3f38"), (0.75, "#5c4d43"), (1.0, "#776b63")],
        rock: &[(0.0, "#292726"), (0.6, "#383432"), (1.0, "#4d4744")],
        sediment: "#685748",
        gully: "#1b1a1a",
    },
    Palette {
        name: "stone",
        ground: &[(0.0, "#83868a"), (0.6, "#9c9fa3"), (1.0, "#b6b9bd")],
        rock: &[(0.0, "#6a6d71"), (0.6, "#7f8286"), (1.0, "#999ca0")],
        sediment: "#a4a5a5",
        gully: "#45494e",
    },
    Palette {
        name: "tropical",
        ground: &[(0.0, "#e3d3a3"), (0.05, "#3f8a33"), (0.45, "#2c6e2a"), (0.8, "#456137"), (1.0, "#5f6650")],
        rock: &[(0.0, "#55544c"), (0.6, "#66655c"), (1.0, "#7a7a70")],
        sediment: "#8a7b55",
        gully: "#1f3319",
    },
    Palette {
        name: "ice",
        ground: &[(0.0, "#dfe8ef"), (0.4, "#cfdde8"), (0.7, "#e6eef4"), (1.0, "#f6f9fb")],
        rock: &[(0.0, "#7e8a96"), (0.5, "#93a8ba"), (1.0, "#b4cadc")],
        sediment: "#eef3f7",
        gully: "#7fa6c8",
    },
    Palette {
        name: "ultra_ice",
        ground: &[(0.0, "#a9c9ea"), (0.35, "#bcd6f0"), (0.7, "#dce9f6"), (1.0, "#f8fbfd")],
        rock: &[(0.0, "#6f9fd8"), (0.5, "#86b0e2"), (1.0, "#a6c6ec")],
        sediment: "#eaf2f9",
        gully: "#4f86cc",
    },
    Palette {
        name: "martian",
        ground: &[(0.0, "#9a4a2a"), (0.4, "#b8643a"), (0.8, "#c98a5a"), (1.0, "#d6a27a")],
        rock: &[(0.0, "#6e3020"), (0.5, "#843c26"), (1.0, "#9a5a40")],
        sediment: "#c27a4a",
        gully: "#4a2418",
    },
    Palette {
        name: "moon",
        ground: &[(0.0, "#6e6f71"), (0.4, "#808183"), (0.8, "#949597"), (1.0, "#a8a9ab")],
        rock: &[(0.0, "#3e3f42"), (0.6, "#525357"), (1.0, "#68696c")],
        sediment: "#c9cacc",
        gully: "#2c2d2f",
    },
    Palette {
        name: "canyon",
        ground: &[(0.0, "#c46a3a"), (0.5, "#b85c30"), (1.0, "#9a6a48")],
        rock: &[(0.0, "#a3482a"), (0.45, "#b8582e"), (1.0, "#8a4a32")],
        sediment: "#d9b48a",
        gully: "#5c2a1c",
    },
    Palette {
        name: "iceland",
        ground: &[(0.0, "#5e6b38"), (0.45, "#6f7a44"), (0.8, "#7a7564"), (1.0, "#8a8780")],
        rock: &[(0.0, "#2e3034"), (0.6, "#3c3e42"), (1.0, "#4c4e52")],
        sediment: "#4a4a48",
        gully: "#1c1c1e",
    },
    Palette {
        name: "autumn",
        ground: &[(0.0, "#8a6a2a"), (0.35, "#a8742e"), (0.7, "#8e5a2a"), (1.0, "#6e6a5a")],
        rock: &[(0.0, "#6e6a64"), (0.6, "#86827c"), (1.0, "#9a968f")],
        sediment: "#7a6448",
        gully: "#3a2a1c",
    },
    Palette {
        name: "savanna",
        ground: &[(0.0, "#9a9a4a"), (0.45, "#a89a54"), (0.8, "#b08a58"), (1.0, "#a87a50")],
        rock: &[(0.0, "#8a6a54"), (0.6, "#7a6a5e"), (1.0, "#94806e")],
        sediment: "#b8a070",
        gully: "#4a3a28",
    },
    Palette {
        name: "rainforest",
        ground: &[(0.0, "#2e5a24"), (0.4, "#3a6a2c"), (0.8, "#4a5a30"), (1.0, "#56604a")],
        rock: &[(0.0, "#4e5a48"), (0.6, "#626a5c"), (1.0, "#76786e")],
        sediment: "#4a4030",
        gully: "#1a2414",
    },
    Palette {
        name: "chalk",
        ground: &[(0.0, "#5e8a3a"), (0.5, "#6e9440"), (1.0, "#86a050")],
        rock: &[(0.0, "#e8e8e0"), (0.6, "#d8d8cc"), (1.0, "#f0efe8")],
        sediment: "#cfcfc4",
        gully: "#4a5a34",
    },
    Palette {
        name: "salt_flats",
        // The colours of the blocks it lays, band for band, so that the
        // preview shows them: calcite, white terracotta, sand; terracotta
        // and white terracotta on the faces.
        ground: &[(0.0, "#e6e6e1"), (0.31, "#dcdad3"), (0.39, "#d3b5a4"), (0.71, "#cdae9c"), (0.79, "#d9cca2"), (1.0, "#d2c296")],
        rock: &[(0.0, "#94593d"), (0.44, "#a06549"), (0.56, "#cdae9e"), (1.0, "#d8bcac")],
        sediment: "#e2e2dd",
        gully: "#8a6c62",
    },
    Palette {
        name: "dolomites",
        ground: &[(0.0, "#4e7a34"), (0.4, "#6e8048"), (0.62, "#9a9484"), (0.8, "#e8eaec"), (1.0, "#f4f6f8")],
        rock: &[(0.0, "#c8c0b0"), (0.5, "#dcd6ca"), (1.0, "#ece8e0")],
        sediment: "#bab4a8",
        gully: "#6a665e",
    },
];

pub const PALETTE_CHOICES: &[Choice] = &[
    Choice { value: "alpine", label: "Alpine", help: "Green valleys, olive and brown meadows, grey rock, snow on the summits." },
    Choice { value: "olive", label: "Olive ridge", help: "Olive grass on gentle slopes, grey rock on steep ones." },
    Choice { value: "ochre", label: "Ochre", help: "Dry ochre ground, dark brown rock in the gullies and on the cliffs." },
    Choice { value: "desert", label: "Desert", help: "Pale sand on the flats, red rock on the slopes." },
    Choice { value: "badlands", label: "Badlands", help: "Bands of red, orange and cream rock by height." },
    Choice { value: "highlands", label: "Highlands", help: "Green hills, olive moors, grey crags." },
    Choice { value: "tundra", label: "Tundra", help: "Olive moss, grey stone, snow." },
    Choice { value: "volcanic", label: "Volcanic", help: "Black basalt and ash, rusty slopes." },
    Choice { value: "stone", label: "Stone", help: "Bare grey stone, darker in the gullies." },
    Choice { value: "tropical", label: "Tropical", help: "White sand, deep greens, dark rock." },
    Choice { value: "ice", label: "Ice", help: "Frozen land: snow over packed ice, grey-blue rock, frozen streams." },
    Choice { value: "ultra_ice", label: "Ultra ice", help: "Ice everywhere: blue ice, packed ice and snow, even on the faces." },
    Choice { value: "martian", label: "Martian", help: "Rusty dust, red rock, dark gullies." },
    Choice { value: "moon", label: "Moon", help: "Grey regolith, dark rock, bright ejecta around the craters." },
    Choice { value: "canyon", label: "Red rock canyon", help: "Red sand flats, walls of red sandstone and orange rock, pale sandy beds." },
    Choice { value: "iceland", label: "Icelandic moss", help: "Green moss over black basalt, dark sand in the valleys." },
    Choice { value: "autumn", label: "Autumn forest", help: "Russet and gold forest floor, grey rock." },
    Choice { value: "savanna", label: "Savanna", help: "Dry yellow grass, ochre plateaus, warm rock." },
    Choice { value: "rainforest", label: "Mossy rainforest", help: "Deep green moss, wet dark ground, mossy rock." },
    Choice { value: "chalk", label: "Chalk cliffs", help: "Green downs over white chalk faces." },
    Choice { value: "salt_flats", label: "Salt flats", help: "White salt on the flats, pink-beige clay and sand above, red-brown terracotta faces." },
    Choice { value: "dolomites", label: "Dolomites", help: "Green alps under pale limestone towers, grey scree, snow." },
    Choice { value: "custom", label: "Custom", help: "The gradients and colours under Custom palette." },
];

/// The blocks a Custom palette lays: those nearest to its colours, or
/// those of one of the palettes Massif ships.
pub const BLOCK_CHOICES: &[Choice] = &[
    Choice { value: "colours", label: "Nearest to the colours", help: "The blocks whose colours are nearest to the palette's." },
    Choice { value: "alpine", label: "Alpine", help: "The blocks Alpine lays." },
    Choice { value: "olive", label: "Olive ridge", help: "The blocks Olive ridge lays." },
    Choice { value: "ochre", label: "Ochre", help: "The blocks Ochre lays." },
    Choice { value: "desert", label: "Desert", help: "The blocks Desert lays." },
    Choice { value: "badlands", label: "Badlands", help: "The blocks Badlands lays." },
    Choice { value: "highlands", label: "Highlands", help: "The blocks Highlands lays." },
    Choice { value: "tundra", label: "Tundra", help: "The blocks Tundra lays." },
    Choice { value: "volcanic", label: "Volcanic", help: "The blocks Volcanic lays." },
    Choice { value: "stone", label: "Stone", help: "The blocks Stone lays." },
    Choice { value: "tropical", label: "Tropical", help: "The blocks Tropical lays." },
    Choice { value: "ice", label: "Ice", help: "The blocks Ice lays." },
    Choice { value: "ultra_ice", label: "Ultra ice", help: "The blocks Ultra ice lays." },
    Choice { value: "martian", label: "Martian", help: "The blocks Martian lays." },
    Choice { value: "moon", label: "Moon", help: "The blocks Moon lays." },
    Choice { value: "canyon", label: "Red rock canyon", help: "The blocks Red rock canyon lays." },
    Choice { value: "iceland", label: "Icelandic moss", help: "The blocks Icelandic moss lays." },
    Choice { value: "autumn", label: "Autumn forest", help: "The blocks Autumn forest lays." },
    Choice { value: "savanna", label: "Savanna", help: "The blocks Savanna lays." },
    Choice { value: "rainforest", label: "Mossy rainforest", help: "The blocks Mossy rainforest lays." },
    Choice { value: "chalk", label: "Chalk cliffs", help: "The blocks Chalk cliffs lays." },
    Choice { value: "salt_flats", label: "Salt flats", help: "The blocks Salt flats lays." },
    Choice { value: "dolomites", label: "Dolomites", help: "The blocks Dolomites lays." },
];

/// The real blocks a palette lays, zone by zone: the ground's over the
/// height (as its colours, from 0 to 1), the rock's, thin beds of rock by
/// height in turn (badlands), and the blocks of scree, deposits and the
/// water's paths. Minecraft ids, all of them in [`materials::MATERIALS`].
pub struct Blocks<'a> {
    pub ground: &'a [(f32, &'static str)],
    pub rock: &'a [(f32, &'static str)],
    pub strata: &'a [&'static str],
    pub scree: &'static str,
    pub sediment: &'static str,
    pub gully: &'static str,
}

const fn b(ground: &'static [(f32, &'static str)], rock: &'static [(f32, &'static str)], strata: &'static [&'static str], scree: &'static str, sediment: &'static str, gully: &'static str) -> Blocks<'static> {
    Blocks { ground, rock, strata, scree, sediment, gully }
}

/// Each palette's blocks, by its name (Custom has none: its colours become
/// the nearest blocks, see [`Nearest`]).
pub static PALETTE_BLOCKS: &[(&str, Blocks<'static>)] = &[
    ("alpine", b(&[(0.0, "minecraft:grass_block"), (0.52, "minecraft:coarse_dirt"), (0.7, "minecraft:stone"), (0.8, "minecraft:snow_block")], &[(0.0, "minecraft:stone"), (0.45, "minecraft:andesite"), (0.88, "minecraft:calcite")], &[], "minecraft:gravel", "minecraft:coarse_dirt", "minecraft:gravel")),
    ("olive", b(&[(0.0, "minecraft:grass_block"), (0.8, "minecraft:coarse_dirt")], &[(0.0, "minecraft:andesite"), (0.6, "minecraft:stone")], &[], "minecraft:gravel", "minecraft:coarse_dirt", "minecraft:coarse_dirt")),
    ("ochre", b(&[(0.0, "minecraft:coarse_dirt"), (0.45, "minecraft:packed_mud"), (0.85, "minecraft:sandstone")], &[(0.0, "minecraft:brown_terracotta"), (0.5, "minecraft:dripstone_block"), (0.9, "minecraft:granite")], &[], "minecraft:gravel", "minecraft:sand", "minecraft:mud")),
    ("desert", b(&[(0.0, "minecraft:sand"), (0.4, "minecraft:sandstone"), (0.75, "minecraft:red_sand")], &[(0.0, "minecraft:sandstone"), (0.35, "minecraft:orange_terracotta"), (0.7, "minecraft:terracotta")], &[], "minecraft:sand", "minecraft:sand", "minecraft:terracotta")),
    (
        "badlands",
        b(
            &[(0.0, "minecraft:red_sand"), (0.9, "minecraft:coarse_dirt")],
            &[(0.0, "minecraft:terracotta")],
            &["minecraft:terracotta", "minecraft:orange_terracotta", "minecraft:terracotta", "minecraft:red_terracotta", "minecraft:yellow_terracotta", "minecraft:terracotta", "minecraft:white_terracotta", "minecraft:orange_terracotta", "minecraft:brown_terracotta", "minecraft:light_gray_terracotta", "minecraft:red_terracotta"],
            "minecraft:red_sand",
            "minecraft:red_sand",
            "minecraft:coarse_dirt",
        ),
    ),
    ("highlands", b(&[(0.0, "minecraft:grass_block"), (0.75, "minecraft:coarse_dirt")], &[(0.0, "minecraft:andesite"), (0.6, "minecraft:stone")], &[], "minecraft:gravel", "minecraft:coarse_dirt", "minecraft:dirt")),
    ("tundra", b(&[(0.0, "minecraft:grass_block"), (0.35, "minecraft:coarse_dirt"), (0.62, "minecraft:stone"), (0.8, "minecraft:snow_block")], &[(0.0, "minecraft:stone"), (0.6, "minecraft:andesite"), (0.9, "minecraft:calcite")], &[], "minecraft:gravel", "minecraft:gravel", "minecraft:coarse_dirt")),
    ("volcanic", b(&[(0.0, "minecraft:smooth_basalt"), (0.4, "minecraft:tuff")], &[(0.0, "minecraft:blackstone"), (0.6, "minecraft:basalt")], &[], "minecraft:gravel", "minecraft:coarse_dirt", "minecraft:blackstone")),
    ("stone", b(&[(0.0, "minecraft:stone"), (0.6, "minecraft:andesite")], &[(0.0, "minecraft:stone"), (0.6, "minecraft:andesite")], &[], "minecraft:gravel", "minecraft:gravel", "minecraft:tuff")),
    ("tropical", b(&[(0.0, "minecraft:sand"), (0.05, "minecraft:grass_block"), (0.45, "minecraft:moss_block"), (0.8, "minecraft:coarse_dirt")], &[(0.0, "minecraft:stone"), (0.6, "minecraft:andesite")], &[], "minecraft:gravel", "minecraft:coarse_dirt", "minecraft:mud")),
    ("ice", b(&[(0.0, "minecraft:snow_block"), (0.45, "minecraft:packed_ice"), (0.75, "minecraft:snow_block")], &[(0.0, "minecraft:stone"), (0.5, "minecraft:packed_ice")], &[], "minecraft:packed_ice", "minecraft:snow_block", "minecraft:ice")),
    ("ultra_ice", b(&[(0.0, "minecraft:packed_ice"), (0.35, "minecraft:blue_ice"), (0.7, "minecraft:snow_block")], &[(0.0, "minecraft:blue_ice"), (0.6, "minecraft:packed_ice")], &[], "minecraft:packed_ice", "minecraft:snow_block", "minecraft:blue_ice")),
    ("martian", b(&[(0.0, "minecraft:red_sand"), (0.75, "minecraft:orange_terracotta")], &[(0.0, "minecraft:red_terracotta"), (0.5, "minecraft:granite"), (0.85, "minecraft:terracotta")], &[], "minecraft:granite", "minecraft:red_sand", "minecraft:brown_terracotta")),
    ("moon", b(&[(0.0, "minecraft:andesite"), (0.6, "minecraft:stone")], &[(0.0, "minecraft:deepslate"), (0.6, "minecraft:tuff")], &[], "minecraft:calcite", "minecraft:diorite", "minecraft:deepslate")),
    ("canyon", b(&[(0.0, "minecraft:red_sand"), (0.8, "minecraft:coarse_dirt")], &[(0.0, "minecraft:red_sandstone"), (0.4, "minecraft:orange_terracotta"), (0.75, "minecraft:terracotta")], &[], "minecraft:red_sand", "minecraft:sand", "minecraft:red_terracotta")),
    ("iceland", b(&[(0.0, "minecraft:moss_block"), (0.55, "minecraft:coarse_dirt"), (0.8, "minecraft:tuff")], &[(0.0, "minecraft:basalt"), (0.5, "minecraft:smooth_basalt")], &[], "minecraft:gravel", "minecraft:tuff", "minecraft:blackstone")),
    ("autumn", b(&[(0.0, "minecraft:podzol"), (0.45, "minecraft:coarse_dirt"), (0.75, "minecraft:podzol")], &[(0.0, "minecraft:stone"), (0.6, "minecraft:andesite")], &[], "minecraft:gravel", "minecraft:dirt", "minecraft:mud")),
    ("savanna", b(&[(0.0, "minecraft:grass_block"), (0.4, "minecraft:coarse_dirt"), (0.8, "minecraft:red_sand")], &[(0.0, "minecraft:granite"), (0.5, "minecraft:terracotta")], &[], "minecraft:gravel", "minecraft:coarse_dirt", "minecraft:dirt")),
    ("rainforest", b(&[(0.0, "minecraft:moss_block"), (0.4, "minecraft:grass_block"), (0.8, "minecraft:podzol")], &[(0.0, "minecraft:mossy_cobblestone"), (0.5, "minecraft:stone")], &[], "minecraft:gravel", "minecraft:mud", "minecraft:mud")),
    ("chalk", b(&[(0.0, "minecraft:grass_block")], &[(0.0, "minecraft:calcite"), (0.6, "minecraft:diorite")], &[], "minecraft:calcite", "minecraft:gravel", "minecraft:dirt")),
    ("salt_flats", b(&[(0.0, "minecraft:calcite"), (0.35, "minecraft:white_terracotta"), (0.75, "minecraft:sand")], &[(0.0, "minecraft:terracotta"), (0.5, "minecraft:white_terracotta")], &[], "minecraft:sand", "minecraft:calcite", "minecraft:light_gray_terracotta")),
    ("dolomites", b(&[(0.0, "minecraft:grass_block"), (0.5, "minecraft:gravel"), (0.8, "minecraft:snow_block")], &[(0.0, "minecraft:diorite"), (0.5, "minecraft:calcite")], &[], "minecraft:gravel", "minecraft:gravel", "minecraft:andesite")),
];

/// The blocks of the palette named `name`.
pub fn blocks_of(name: &str) -> Option<&'static Blocks<'static>> {
    PALETTE_BLOCKS.iter().find(|(n, _)| *n == name).map(|(_, b)| b)
}

/// The blocks a SatMap with settings `p` lays: its palette's, or for
/// Custom those its Blocks names (none when it says the nearest to the
/// colours).
pub fn blocks_for(p: &crate::params::Params) -> Option<&'static Blocks<'static>> {
    match p.choice("palette") {
        "custom" => p.spec().param("blocks").and_then(|_| blocks_of(p.choice("blocks"))),
        name => blocks_of(name),
    }
}

pub static SATMAP: NodeSpec = SATMAP_1;

/// Version 2: without Deposition, the gentle floors of valleys take the
/// sediment's colour (and its block), worked out from the relief.
pub static SATMAP_2: NodeSpec = NodeSpec {
    version: 2,
    help: HELP_2,
    inputs: &[HEIGHT_IN, FLOW_IN, WEAR_IN, PortSpec::new("deposition", "Deposition", PortKind::Mask, DEPOSITION_HELP).or("worked out from the relief: gentle valley floors"), SCREE_IN, ROCK_IN],
    ..SATMAP_1
};

/// Version 3: the blocks follow the ground's shape rather than its height
/// ([`Shape`]): the rock lighter on crests and spurs, darker in gullies,
/// scree in steep hollows, the ground's zones a little higher on crests and
/// lower in hollows, every zone's edge by height wavering over many blocks
/// ([`Dither`]) rather than along a contour. The colours follow alike.
pub static SATMAP_3: NodeSpec = NodeSpec { version: 3, help: HELP_3, ..SATMAP_2 };

const HEIGHT_IN: PortSpec = PortSpec::new("height", "Height", PortKind::Height, "The relief to colour.");
const FLOW_IN: PortSpec = PortSpec::new("flow", "Flow", PortKind::Mask, "Where water runs (an Erosion node's Flow): darkened toward the gully colour.").or("none: hollows darken by Cavity alone");
const WEAR_IN: PortSpec = PortSpec::new("wear", "Wear", PortKind::Mask, "Where the ground was worn away (an Erosion node's Wear): rock shows.").or("none: the slope alone shows rock");
const DEPOSITION_HELP: &str = "Where sediment settled (an Erosion node's Deposition): the sediment colour.";
const SCREE_IN: PortSpec = PortSpec::new("scree", "Scree", PortKind::Mask, "Where scree lies (a Rock slide's or Thermal erosion's Scree): broken rock, paler than the faces.").or("none");
const ROCK_IN: PortSpec = PortSpec::new("cliffs", "Rock", PortKind::Mask, "Bare faces (a Rock slide's Rock): the rock's colours, whatever the slope.").or("none: the slope alone shows rock");

const HELP_1: &str = "Connect the relief to Height; connect an Erosion or Micro erosion node's Flow, Wear and Deposition masks too, and a Rock slide's (or Thermal erosion's) Scree and Rock, for colours that follow its gullies, fans, scree and faces. Without them, the slope and the hollows come from the relief itself. The palette gives the ground's colours over the height (soil, grass, snow) and the rock's: slopes steeper than Rock from take the rock's, frayed by Variation. Hollows and the water's paths darken toward the gully colour, crests lighten (Cavity, Flow), worn ground shows rock (Wear), deposits take the sediment's colour (Deposition), scree a paler broken rock (Scree), and bare faces the rock's (Rock). Detail darkens and lightens the finest rills and ribs; Tones gives the rock beds and grain and the colours warmer and cooler patches. Auto spreads the palette from the relief's lowest to its highest ground. Custom uses the gradients and colours of Custom palette: start from a palette you like and change them. The colours are the preview's; the blocks follow the palette: Terrain gives each place the palette's block for its zone (the ground's by height, rock, thin beds of terracotta for Badlands, scree, deposits, the water's paths), in areas with organic edges. Feed the Map Output's Albedo with the colours: when its Terrain is left empty, it takes this node's Terrain: Apply lays this palette's blocks (Custom lays those its Blocks names, by default for each zone the block nearest to its colour). Palettes installed from the Workshop are in the Palette list too: picking one sets Custom to its colours and its blocks. The Rock output is a mask of where rock shows, for Terrain layers.";
const HELP_2: &str = "Connect the relief to Height; connect an Erosion or Micro erosion node's Flow, Wear and Deposition masks too, and a Rock slide's (or Thermal erosion's) Scree and Rock, for colours that follow its gullies, fans, scree and faces. Without them, the slope and the hollows come from the relief itself, and so do deposits: the gentle floors of valleys take the sediment's colour. The palette gives the ground's colours over the height (soil, grass, snow) and the rock's: slopes steeper than Rock from take the rock's, frayed by Variation. Hollows and the water's paths darken toward the gully colour, crests lighten (Cavity, Flow), worn ground shows rock (Wear), deposits take the sediment's colour (Deposition), scree a paler broken rock (Scree), and bare faces the rock's (Rock). Detail darkens and lightens the finest rills and ribs; Tones gives the rock beds and grain and the colours warmer and cooler patches. Auto spreads the palette from the relief's lowest to its highest ground. Custom uses the gradients and colours of Custom palette: start from a palette you like and change them. The colours are the preview's; the blocks follow the palette: Terrain gives each place the palette's block for its zone (the ground's by height, rock, thin beds of terracotta for Badlands, scree, deposits, the water's paths), in areas with organic edges. Feed the Map Output's Albedo with the colours: when its Terrain is left empty, it takes this node's Terrain: Apply lays this palette's blocks (Custom lays those its Blocks names, by default for each zone the block nearest to its colour). Palettes installed from the Workshop are in the Palette list too: picking one sets Custom to its colours and its blocks. The Rock output is a mask of where rock shows, for Terrain layers.";
const HELP_3: &str = "Connect the relief to Height; connect an Erosion or Micro erosion node's Flow, Wear and Deposition masks too, and a Rock slide's (or Thermal erosion's) Scree and Rock, for colours that follow its gullies, fans, scree and faces. Without them, the slope and the hollows come from the relief itself, and so do deposits: the gentle floors of valleys take the sediment's colour. The palette gives the ground's colours over the height (soil, grass, snow) and the rock's: slopes steeper than Rock from take the rock's, frayed by Variation. Hollows and the water's paths darken toward the gully colour, crests lighten (Cavity, Flow), worn ground shows rock (Wear), deposits take the sediment's colour (Deposition), scree a paler broken rock (Scree), and bare faces the rock's (Rock). Detail darkens and lightens the finest rills and ribs; Tones gives the rock beds and grain and the colours warmer and cooler patches. Auto spreads the palette from the relief's lowest to its highest ground. Custom uses the gradients and colours of Custom palette: start from a palette you like and change them. The colours are the preview's; the blocks follow the palette: Terrain gives each place the palette's block for its zone, chosen by the ground's shape more than by its height: the rock's lighter blocks on crests and spurs and its darker ones in gullies, scree in steep hollows, the ground's zones (by height) climbing the crests and coming down the hollows, thin beds of terracotta for Badlands, deposits, the water's paths; where zones meet by height, they mingle over many blocks rather than along a contour. Feed the Map Output's Albedo with the colours: when its Terrain is left empty, it takes this node's Terrain: Apply lays this palette's blocks (Custom lays those its Blocks names, by default for each zone the block nearest to its colour). Palettes installed from the Workshop are in the Palette list too: picking one sets Custom to its colours and its blocks. The Rock output is a mask of where rock shows, for Terrain layers.";

const SATMAP_1: NodeSpec = NodeSpec {
    id: "color.satmap",
    label: "SatMap",
    family: Family::Color,
    summary: "Colours the ground as satellite pictures of mountains do: by height and slope, darker in gullies and where water runs, sediment in the valleys, from a palette.",
    help: HELP_1,
    keywords: &["satmap", "satellite", "colour", "color", "albedo", "palette", "texture", "lut", "gradient", "colorize", "colourize"],
    inputs: &[
        HEIGHT_IN,
        FLOW_IN,
        WEAR_IN,
        PortSpec::new("deposition", "Deposition", PortKind::Mask, DEPOSITION_HELP).or("none"),
        SCREE_IN,
        ROCK_IN,
    ],
    outputs: &[
        PortSpec::new("color", "Colour", PortKind::Color, "The colours, for the preview."),
        PortSpec::new("rock", "Rock", PortKind::Mask, "1 where the rock's colours show."),
        PortSpec::new("terrain", "Terrain", PortKind::Terrain, "The palette's blocks, zone by zone: what Apply lays."),
    ],
    params: &[
        ParamSpec::choice("palette", "Palette", PALETTE_CHOICES, "alpine", "The colours, after satellite pictures of real ranges, or Custom."),
        ParamSpec::flag("auto", "Auto", true, "Spread the palette from the relief's lowest to its highest ground."),
        ParamSpec::float("low", "Low", Unit::Blocks, 62.0, -4096.0, 4096.0, "The height that takes the palette's first colours, when Auto is off.").soft(-64.0, 320.0),
        ParamSpec::float("high", "High", Unit::Blocks, 300.0, -4096.0, 4096.0, "The height that takes its last colours, when Auto is off.").soft(-64.0, 320.0),
        ParamSpec::float("shift", "Shift", Unit::Ratio, 0.0, -1.0, 1.0, "Moves every colour up (negative) or down the slopes: snow lower, grass higher."),
        ParamSpec::float("rock_from", "Rock from", Unit::Degrees, 32.0, 0.0, 90.0, "The slope where the rock starts to show.").section(Section::Shape),
        ParamSpec::float("rock_to", "Rock at", Unit::Degrees, 48.0, 0.0, 90.0, "The slope where only rock shows.").section(Section::Shape),
        ParamSpec::float("follow", "Follow ground", Unit::Ratio, 0.0, 0.0, 1.0, "How much the ground's colours follow its shape rather than its height alone: grass climbing the valleys, snow lying on flats and crests but off steep slopes and more on north faces, the rock showing sooner, along an irregular edge.").section(Section::Shape),
        ParamSpec::float("cavity", "Cavity", Unit::Ratio, 0.8, 0.0, 2.0, "How much hollows darken and crests lighten.").section(Section::Shape),
        ParamSpec::float("cavity_size", "Cavity size", Unit::Blocks, 10.0, 1.0, 64.0, "The size of the hollows and crests measured.").section(Section::Shape),
        ParamSpec::float("detail", "Detail", Unit::Ratio, 0.6, 0.0, 2.0, "How much the finest hollows and crests, a block or two across, darken and lighten: every rill and rib.").section(Section::Shape),
        ParamSpec::float("flow_strength", "Flow", Unit::Ratio, 0.6, 0.0, 1.0, "How dark the water's paths are, from the Flow input.").section(Section::Shape),
        ParamSpec::float("wear_strength", "Wear", Unit::Ratio, 0.5, 0.0, 1.0, "How much worn ground shows rock, from the Wear input.").section(Section::Shape),
        ParamSpec::float("deposition_strength", "Deposition", Unit::Ratio, 0.7, 0.0, 1.0, "How much deposits take the sediment colour, from the Deposition input.").section(Section::Shape),
        ParamSpec::float("scree_strength", "Scree", Unit::Ratio, 0.7, 0.0, 1.0, "How much scree takes its paler colour, from the Scree input.").section(Section::Shape),
        ParamSpec::float("variation", "Variation", Unit::Ratio, 0.4, 0.0, 1.0, "How much the colours and the rock's edge vary from place to place.").section(Section::Detail),
        ParamSpec::float("variation_size", "Variation size", Unit::Blocks, 96.0, 8.0, 1024.0, "The size of the patches the colours vary in.").section(Section::Detail),
        ParamSpec::float("tones", "Tones", Unit::Ratio, 0.5, 0.0, 1.0, "How many tones the rock and the ground take: beds across the faces, a fine grain, warmer and cooler patches.").section(Section::Detail),
        ParamSpec::seed(),
        ParamSpec::gradient("ground", "Ground", &[(0.0, "#4a5a2c"), (0.3, "#66693a"), (0.55, "#7a7158"), (0.74, "#8b8780"), (0.82, "#dfe3e7"), (1.0, "#f4f6f8")], "The ground's colours over the height, when Palette is Custom.").section(Section::Advanced),
        ParamSpec::gradient("rock", "Rock", &[(0.0, "#5c5850"), (0.5, "#74716a"), (0.8, "#8a8883"), (1.0, "#b4b7bb")], "The rock's colours over the height, when Palette is Custom.").section(Section::Advanced),
        ParamSpec::color("sediment", "Sediment", "#8b8170", "The colour of deposits, when Palette is Custom.").section(Section::Advanced),
        ParamSpec::color("gully", "Gully", "#36332e", "The colour hollows and the water's paths darken toward, when Palette is Custom.").section(Section::Advanced),
        ParamSpec::choice("blocks", "Blocks", BLOCK_CHOICES, "colours", "The blocks Apply lays when Palette is Custom: those nearest to its colours, or those of one of Massif's palettes.").section(Section::Advanced),
    ],
    kernel: Kernel::Local { cpu: satmap_cpu, gpu: None, footprint: satmap_footprint },
    ..NodeSpec::BASE
};

/// The ground's colours moved along the gradient by the ground's shape:
/// lower in hollows (grass climbs the valleys), higher on crests, lower
/// on steep slopes (snow does not hold there), higher on north faces,
/// along an edge that wavers.
struct Follow {
    k: f32,
    r: i32,
    edge: Fbm,
    fine: Fbm,
}

impl Follow {
    /// Blocks around the valleys and crests are measured over.
    const REACH: f64 = 48.0;
    /// Blocks under the ground around where a hollow counts in full.
    const DEPTH: f32 = 14.0;

    fn radius(params: &Params, lod: i8) -> u32 {
        if params.f("follow") > 0.0 { ((Self::REACH / Space::spacing(lod)).round() as u32).clamp(2, 48) } else { 0 }
    }

    fn new(ctx: &Ctx) -> Option<Self> {
        let k = ctx.params.f("follow");
        (k > 0.0).then(|| Self {
            k,
            r: Self::radius(ctx.params, ctx.lod) as i32,
            edge: Fbm::new(36.0, 3, 0.5, ctx.seed ^ 0x0f01_10e5),
            fine: Fbm::new(7.0, 2, 0.5, ctx.seed ^ 0x0f01_f14e),
        })
    }

    /// How far along the gradient the colours move at `(x, z)`, of
    /// height `v`, with the slope's gradient `(dx, dz)`.
    fn shift(&self, heights: &Boxed, x: i32, z: i32, v: f32, (dx, dz): (f32, f32), (wx, wz): (f64, f64)) -> f32 {
        let d = ((v - heights.mean(x, z, self.r)) / Self::DEPTH).clamp(-1.0, 1.0);
        let g = (dx * dx + dz * dz).sqrt();
        let slope = g.atan().to_degrees();
        // A face turned north (to -z) rises toward +z.
        let north = if g > 1e-4 { dz / g } else { 0.0 } * smoothstep(6.0, 25.0, slope);
        let wave = 0.7 * self.edge.at(wx, wz) + 0.3 * self.fine.at(wx, wz);
        self.k * (0.16 * d - 0.10 * smoothstep(14.0, 38.0, slope) + 0.04 * north + 0.06 * wave)
    }

    /// Degrees the rock's edge comes down by.
    fn rock(&self) -> f32 {
        6.0 * self.k
    }
}

/// Samples a side the cavity is measured over at `lod`.
fn cavity_radius(params: &Params, lod: i8) -> u32 {
    ((params.f("cavity_size") as f64 / Space::spacing(lod)).round() as u32).clamp(1, 12)
}

fn satmap_footprint(params: &Params, lod: i8, input: usize) -> Footprint {
    // The erosion's masks come from a coarser simulation: read a little
    // around, to smooth its steps.
    // Blocks are chosen a sample around too, to drop lone ones.
    // Version 3 cleans the blocks twice: two samples around.
    let twice = if params.spec().version >= 3 { 2 } else { 0 };
    let halo = if input == 0 { cavity_radius(params, lod).max(3).max(Follow::radius(params, lod)).max(deposit_radius(lod)) + twice } else { MASK_RADIUS as u32 + 2 + twice / 2 };
    Footprint { lod, halo, map: None }
}

/// Samples around a mask's sample it is averaged over.
const MASK_RADIUS: i32 = 1;

/// Samples around the valleys whose floors take deposits are measured
/// over, when Deposition is left empty.
fn deposit_radius(lod: i8) -> u32 {
    ((24.0 / Space::spacing(lod)).round() as u32).clamp(2, 24)
}

/// Where deposits lie when Deposition is left empty: on the gentle floors
/// of valleys, the more the lower they lie under the ground around (in
/// full 6 blocks under it), from 0 to 0.8.
#[inline]
fn derived_deposit(heights: &Boxed, x: i32, z: i32, r: i32, v: f32, slope: f32) -> f32 {
    let under = ((heights.mean(x, z, r) - v) / 6.0).clamp(0.0, 1.0);
    0.8 * under * under * (3.0 - 2.0 * under) * (1.0 - smoothstep(3.0, 12.0, slope))
}

/// Entries of a gradient's table.
const LUT: usize = 256;

/// A gradient as a table of linear colours.
fn table(stops: &[(f64, [f32; 3])]) -> Vec<[f32; 3]> {
    (0..LUT).map(|k| eval_gradient(stops, k as f64 / (LUT - 1) as f64)).collect()
}

fn stops(s: &[(f64, &str)]) -> Vec<(f64, [f32; 3])> {
    s.iter().map(|(at, c)| (*at, parse_color(c).unwrap_or([0.5; 3]))).collect()
}

/// The palette's tables and colours, linear.
pub(crate) struct Lut {
    ground: Vec<[f32; 3]>,
    rock: Vec<[f32; 3]>,
    sediment: [f32; 3],
    gully: [f32; 3],
}

impl Lut {
    fn of(p: &Params) -> Self {
        match PALETTES.iter().find(|pal| pal.name == p.choice("palette")) {
            Some(pal) => Self::from_palette(pal),
            None => {
                let grad = |name: &str| match p.spec().param(name).map(|(i, _)| &p.values()[i]) {
                    Some(Value::Gradient(g)) => g.clone(),
                    _ => vec![(0.0, [0.5; 3]), (1.0, [0.5; 3])],
                };
                Self { ground: table(&grad("ground")), rock: table(&grad("rock")), sediment: p.color("sediment"), gully: p.color("gully") }
            }
        }
    }

    pub(crate) fn from_palette(pal: &Palette) -> Self {
        let lin = |c: &str| crate::params::linear(parse_color(c).unwrap_or([0.5; 3]));
        Self { ground: table(&stops(pal.ground)), rock: table(&stops(pal.rock)), sediment: lin(pal.sediment), gully: lin(pal.gully) }
    }

    #[inline]
    fn at(t: &[[f32; 3]], v: f32) -> [f32; 3] {
        let f = v.clamp(0.0, 1.0) * (LUT - 1) as f32;
        let i = (f as usize).min(LUT - 2);
        let w = f - i as f32;
        let (a, b) = (t[i], t[i + 1]);
        [a[0] + (b[0] - a[0]) * w, a[1] + (b[1] - a[1]) * w, a[2] + (b[2] - a[2]) * w]
    }
}

#[inline]
fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a).max(1e-6)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

/// Summed areas of `g`'s first plane: `(w + 1) × (h + 1)` sums.
fn summed(g: &Grid) -> Vec<f64> {
    let (w, h) = (g.rect.w as usize, g.rect.h as usize);
    let mut s = vec![0.0f64; (w + 1) * (h + 1)];
    let d = g.plane(0);
    for j in 0..h {
        let mut row = 0.0f64;
        for i in 0..w {
            row += d[j * w + i] as f64;
            s[(j + 1) * (w + 1) + i + 1] = s[j * (w + 1) + i + 1] + row;
        }
    }
    s
}

/// A grid's box means of radius `r` around absolute samples.
struct Boxed<'a> {
    g: &'a Grid,
    sums: Vec<f64>,
}

impl<'a> Boxed<'a> {
    fn new(g: &'a Grid) -> Self {
        Self { g, sums: summed(g) }
    }

    #[inline]
    fn mean(&self, x: i32, z: i32, r: i32) -> f32 {
        let rect = self.g.rect;
        let (w, h) = (rect.w as i32, rect.h as i32);
        let (i0, j0) = ((x - r - rect.x).clamp(0, w) as usize, (z - r - rect.z).clamp(0, h) as usize);
        let (i1, j1) = ((x + r + 1 - rect.x).clamp(0, w) as usize, (z + r + 1 - rect.z).clamp(0, h) as usize);
        let gw = w as usize + 1;
        let count = ((i1 - i0) * (j1 - j0)).max(1) as f64;
        let s = &self.sums;
        ((s[j1 * gw + i1] - s[j0 * gw + i1] - s[j1 * gw + i0] + s[j0 * gw + i0]) / count) as f32
    }
}

fn satmap_cpu(ctx: &Ctx, inputs: &[Option<&Grid>], out: &mut [Vec<f32>]) {
    let h = inputs[0].expect("the satmap has its relief");
    let p = ctx.params;
    let lut = Lut::of(p);
    let (lo, hi) = match (p.flag("auto"), ctx.stats.first().copied().flatten()) {
        (true, Some(s)) => (s.min, s.max),
        _ => (p.f("low"), p.f("high")),
    };
    let span = if (hi - lo).abs() < 1e-6 { 1e-6 } else { hi - lo };
    let shift = p.f("shift");
    let (rock_from, rock_to) = (p.f("rock_from"), p.f("rock_to").max(p.f("rock_from") + 0.5));
    let (cavity, flow_k, wear_k, dep_k) = (p.f("cavity"), p.f("flow_strength"), p.f("wear_strength"), p.f("deposition_strength"));
    let var = p.f("variation");
    let vsize = p.f("variation_size").max(1.0) as f64;
    // Large patches move the colours along the gradient and the rock's
    // edge; finer ones vary the brightness.
    let patches = Fbm::new(vsize, 3, 0.5, ctx.seed);
    let grain = Fbm::new(vsize * 0.15, 2, 0.5, ctx.seed ^ 0x5a7e_11a5);
    // The rock's beds and the finest grain, in blocks.
    let beds = Fbm::new(40.0, 2, 0.5, ctx.seed ^ 0x0bed_5eed);
    let fine = Fbm::new(3.0, 2, 0.5, ctx.seed ^ 0x00f1_4e55);
    let (detail, tones, scree_k) = (p.f("detail"), p.f("tones"), p.f("scree_strength"));
    let spacing = ctx.spacing() as f32;
    let fine_depth = spacing * 0.75;
    let r = cavity_radius(p, ctx.lod) as i32;
    let follow = Follow::new(ctx);
    let heights = Boxed::new(h);
    let masks: Vec<Option<Boxed>> = inputs[1..6].iter().map(|m| m.map(Boxed::new)).collect();
    let mask = |m: usize, x: i32, z: i32| masks[m].as_ref().map(|b| b.mean(x, z, MASK_RADIUS).clamp(0.0, 1.0));
    let dep_r = deposit_radius(ctx.lod) as i32;
    // Version 2 works deposits out from the relief when Deposition is empty.
    let derive = p.spec().version >= 2;
    // Version 3's colours follow its blocks: by the ground's shape.
    let by_shape = (p.spec().version >= 3).then(|| (Shape::new(ctx.lod), Dither::new(ctx.seed)));
    // Hollows reach their darkest a quarter of the cavity's size deep.
    let depth = (p.f("cavity_size") * 0.25).max(spacing * 0.5);
    let n = ctx.rect.area();
    let w = ctx.rect.w as usize;
    let (o_col, rest) = out.split_at_mut(1);
    let (o_rock, o_terrain) = rest.split_at_mut(1);
    let (col, rock_out) = (&mut o_col[0], &mut o_rock[0]);
    if let Some(t) = o_terrain.first_mut() {
        materials_cpu(ctx, inputs, lo, span, t);
    }
    for k in 0..n {
        let (x, z) = (ctx.rect.x + (k % w) as i32, ctx.rect.z + (k / w) as i32);
        let v = h.at(x, z);
        let (wx, wz) = ctx.world(x, z);
        let (pv, gv) = if var > 0.0 { (patches.at(wx, wz), grain.at(wx, wz)) } else { (0.0, 0.0) };
        let mut t = (v - lo) / span - shift + var * 0.06 * pv;
        let dx = (h.at(x + 1, z) - h.at(x - 1, z)) / (2.0 * spacing);
        let dz = (h.at(x, z + 1) - h.at(x, z - 1)) / (2.0 * spacing);
        let slope = (dx * dx + dz * dz).sqrt().atan().to_degrees();
        // The rock's edge frays: some grass holds on steep ledges, some
        // rock shows through gentle ground.
        let mut jitter = var * (9.0 * pv + 6.0 * gv);
        if let Some(f) = &follow {
            t += f.shift(&heights, x, z, v, (dx, dz), (wx, wz));
            jitter += f.rock();
        }
        let mut rock = smoothstep(rock_from, rock_to, slope + jitter);
        if let Some(wear) = mask(1, x, z) {
            rock = rock.max(wear * wear_k);
        }
        if let Some(cl) = mask(4, x, z) {
            rock = rock.max(cl);
        }
        let (rock_t, ground_t) = match &by_shape {
            Some((shape, dither)) => {
                let s = shape.at(&heights, x, z, v);
                let t = t + dither.at(wx, wz) * 0.5;
                (Shape::rock(s, t), Shape::ground(s, t))
            }
            None => (t, t),
        };
        let mut stone = Lut::at(&lut.rock, rock_t);
        let fv = if tones > 0.0 { fine.at(wx, wz) } else { 0.0 };
        if tones > 0.0 {
            // Beds across the faces, wavering; a fine grain on them.
            let b = ((v + 6.0 * beds.at(wx, wz)) * (std::f32::consts::TAU / 7.0)).sin();
            let lit = 1.0 + tones * (0.14 * b + 0.12 * fv);
            stone = stone.map(|q| q * lit);
        }
        let mut ground = Lut::at(&lut.ground, ground_t);
        if tones > 0.0 {
            let lit = 1.0 + tones * 0.07 * fv;
            ground = ground.map(|q| q * lit);
        }
        let mut c = mix(ground, stone, rock);
        if let Some(sc) = mask(3, x, z) {
            let broken = mix(stone, lut.sediment, 0.45).map(|q| q * 1.08);
            c = mix(c, broken, (sc * scree_k).min(1.0));
        }
        let dep = mask(2, x, z).unwrap_or_else(|| if derive { derived_deposit(&heights, x, z, dep_r, v, slope) } else { 0.0 });
        if dep > 0.0 {
            c = mix(c, lut.sediment, (dep * dep_k * (1.0 - 0.6 * rock)).min(1.0));
        }
        if cavity > 0.0 {
            // Height over the mean around: crests above, hollows below.
            let d = (v - heights.mean(x, z, r)) / depth;
            let d = d.clamp(-1.0, 1.0);
            if d < 0.0 {
                c = mix(c, lut.gully, (-d * 0.55 * cavity).min(1.0));
            } else {
                let lift = 1.0 + 0.25 * cavity * d;
                c = c.map(|q| q * lift);
            }
        }
        if detail > 0.0 {
            // The finest hollows and ribs: every rill and crest.
            let d = ((v - heights.mean(x, z, 1)) / fine_depth).clamp(-1.0, 1.0);
            if d < 0.0 {
                c = mix(c, lut.gully, (-d * 0.4 * detail).min(1.0));
            } else {
                let lift = 1.0 + 0.2 * detail * d;
                c = c.map(|q| q * lift);
            }
        }
        if let Some(f) = mask(0, x, z) {
            // Gullies on slopes; on the flats, rivers only faintly.
            let on_slope = 0.3 + 0.7 * smoothstep(4.0, 20.0, slope);
            c = mix(c, lut.gully, (f * flow_k * on_slope).min(1.0));
        }
        let shade = 1.0 + var * 0.12 * gv;
        // Warmer and cooler patches.
        let warm = tones * 0.06 * pv;
        let tint = [shade * (1.0 + warm), shade, shade * (1.0 - warm)];
        for q in 0..3 {
            col[q * n + k] = (c[q] * tint[q]).max(0.0);
        }
        rock_out[k] = rock;
    }
}

/// sRGB, 0 to 255, of a linear colour.
fn srgb(c: [f32; 3]) -> [u8; 3] {
    c.map(|v| {
        let v = v.clamp(0.0, 1.0);
        let e = if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 };
        (e * 255.0).round() as u8
    })
}

/// The five main colours of palette `name` (sRGB), as its list shows
/// them: its low, middle and high ground, its rock, its sediment.
pub fn swatches(name: &str) -> Option<[[u8; 3]; 5]> {
    Some(swatches_lut(&Lut::from_palette(PALETTES.iter().find(|p| p.name == name)?)))
}

/// A palette given by its colours (as a Custom SatMap's settings: the
/// ground's and the rock's gradients, sRGB stops, the sediment's and the
/// gullies' colours), as an installed palette is.
pub struct Colours<'a> {
    pub ground: &'a [(f64, String)],
    pub rock: &'a [(f64, String)],
    pub sediment: &'a str,
    pub gully: &'a str,
}

impl Colours<'_> {
    fn lut(&self) -> Lut {
        let lin = |c: &str| crate::params::linear(parse_color(c).unwrap_or([0.5; 3]));
        let tab = |g: &[(f64, String)]| table(&g.iter().map(|(at, c)| (*at, parse_color(c).unwrap_or([0.5; 3]))).collect::<Vec<_>>());
        Lut { ground: tab(self.ground), rock: tab(self.rock), sediment: lin(self.sediment), gully: lin(self.gully) }
    }

    /// Its five main colours, as [`swatches`].
    pub fn swatches(&self) -> [[u8; 3]; 5] {
        swatches_lut(&self.lut())
    }

    /// Its patch of mountains, as [`preview`].
    pub fn preview(&self, n: usize) -> Vec<[u8; 3]> {
        preview_lut(&self.lut(), n)
    }
}

fn swatches_lut(lut: &Lut) -> [[u8; 3]; 5] {
    [Lut::at(&lut.ground, 0.1), Lut::at(&lut.ground, 0.5), Lut::at(&lut.ground, 0.95), Lut::at(&lut.rock, 0.5), lut.sediment].map(srgb)
}

/// A patch of mountains `n` samples a side coloured by palette `name` as
/// SatMap colours them (ground and rock by height and slope, hollows
/// darker, crests lighter), lit from the north-west: sRGB, row by row.
/// The same relief for every palette, to compare them.
pub fn preview(name: &str, n: usize) -> Option<Vec<[u8; 3]>> {
    Some(preview_lut(&Lut::from_palette(PALETTES.iter().find(|p| p.name == name)?), n))
}

fn preview_lut(lut: &Lut, n: usize) -> Vec<[u8; 3]> {
    // Four blocks a sample: a ridge of a few hundred blocks.
    let spacing = 4.0f32;
    let ridges = Fbm::new(260.0, 5, 0.5, 0x5a7_3a9);
    let fine = Fbm::new(40.0, 3, 0.5, 0x0f1_4e55);
    let h: Vec<f32> = (0..n * n)
        .map(|k| {
            let (x, z) = ((k % n) as f64 * spacing as f64, (k / n) as f64 * spacing as f64);
            let (u, v) = ((k % n) as f32 / n as f32 - 0.5, (k / n) as f32 / n as f32 - 0.5);
            let dome = (1.0 - (u * u + v * v).sqrt() * 1.6).max(0.0);
            let r = 1.0 - ridges.at(x, z).abs();
            70.0 + 150.0 * dome * (0.55 + 0.45 * r) + 18.0 * r + 5.0 * fine.at(x, z)
        })
        .collect();
    let at = |i: i32, j: i32| h[(j.clamp(0, n as i32 - 1) as usize) * n + i.clamp(0, n as i32 - 1) as usize];
    let (lo, hi) = h.iter().fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
    let span = (hi - lo).max(1.0);
    let sun = [-0.55f32, 0.62, -0.55];
    let mut out = Vec::with_capacity(n * n);
    for j in 0..n as i32 {
        for i in 0..n as i32 {
            let v = at(i, j);
            let dx = (at(i + 1, j) - at(i - 1, j)) / (2.0 * spacing);
            let dz = (at(i, j + 1) - at(i, j - 1)) / (2.0 * spacing);
            let slope = (dx * dx + dz * dz).sqrt().atan().to_degrees();
            let t = (v - lo) / span;
            let rock = smoothstep(32.0, 48.0, slope);
            let mut c = mix(Lut::at(&lut.ground, t), Lut::at(&lut.rock, t), rock);
            let mean = (at(i - 2, j) + at(i + 2, j) + at(i, j - 2) + at(i, j + 2)) / 4.0;
            let d = ((v - mean) / 4.0).clamp(-1.0, 1.0);
            c = if d < 0.0 { mix(c, lut.gully, -d * 0.5) } else { c.map(|q| q * (1.0 + 0.2 * d)) };
            let len = (dx * dx + 1.0 + dz * dz).sqrt();
            let light = ((-dx * sun[0] + sun[1] - dz * sun[2]) / len).max(0.0);
            out.push(srgb(c.map(|q| q * (0.35 + 0.9 * light))));
        }
    }
    out
}

/// A palette's blocks as terrain ids: the world's terrain of each block,
/// or its pending id ([`materials::PENDING`]) for Apply to make.
struct Ids {
    names: Vec<&'static str>,
    ids: Vec<f32>,
}

impl Ids {
    fn new(ctx: &Ctx, b: &Blocks) -> Self {
        let mut names: Vec<&'static str> = Vec::new();
        for n in b.ground.iter().map(|g| g.1).chain(b.rock.iter().map(|r| r.1)).chain(b.strata.iter().copied()).chain([b.scree, b.sediment, b.gully]) {
            if !names.contains(&n) {
                names.push(n);
            }
        }
        let ids = names.iter().map(|n| ctx.env.block_terrain(n).or_else(|| materials::pending(n)).unwrap_or(0) as f32).collect();
        Self { names, ids }
    }

    fn of(&self, name: &str) -> u8 {
        self.names.iter().position(|n| *n == name).unwrap_or(0) as u8
    }
}

/// A Custom palette's blocks when its Blocks says the nearest to its
/// colours: for each zone, the block of [`materials::MATERIALS`] whose
/// colour is the nearest to the zone's (in OKLab), the gradients sampled
/// every 1/32 and alike neighbours merged into one band.
struct Nearest {
    ground: Vec<(f32, &'static str)>,
    rock: Vec<(f32, &'static str)>,
    scree: &'static str,
    sediment: &'static str,
    gully: &'static str,
}

impl Nearest {
    fn of(p: &Params) -> Self {
        let lut = Lut::of(p);
        let bands = |t: &[[f32; 3]]| {
            let mut out: Vec<(f32, &'static str)> = Vec::new();
            for k in 0..=32 {
                let at = k as f32 / 32.0;
                let b = nearest_block(Lut::at(t, at));
                if out.last().is_none_or(|l| l.1 != b) {
                    // The band starts halfway from the sample before.
                    out.push((if out.is_empty() { 0.0 } else { at - 1.0 / 64.0 }, b));
                }
            }
            out
        };
        let broken = mix(Lut::at(&lut.rock, 0.5), lut.sediment, 0.45).map(|q| q * 1.08);
        Self { ground: bands(&lut.ground), rock: bands(&lut.rock), scree: nearest_block(broken), sediment: nearest_block(lut.sediment), gully: nearest_block(lut.gully) }
    }

    fn blocks(&self) -> Blocks<'_> {
        Blocks { ground: &self.ground, rock: &self.rock, strata: &[], scree: self.scree, sediment: self.sediment, gully: self.gully }
    }
}

/// OKLab of a linear colour.
fn oklab(c: [f32; 3]) -> [f32; 3] {
    let l = (0.412_221_47 * c[0] + 0.536_332_55 * c[1] + 0.051_445_99 * c[2]).cbrt();
    let m = (0.211_903_5 * c[0] + 0.680_699_5 * c[1] + 0.107_396_96 * c[2]).cbrt();
    let s = (0.088_302_46 * c[0] + 0.281_718_85 * c[1] + 0.629_978_7 * c[2]).cbrt();
    [0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s, 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s, 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s]
}

/// The block palettes lay whose colour is the nearest to linear colour `c`.
fn nearest_block(c: [f32; 3]) -> &'static str {
    let want = oklab(c.map(|v| v.max(0.0)));
    let dist = |m: &materials::Material| {
        let o = oklab(crate::params::linear(m.color.map(|v| v as f32 / 255.0)));
        (0..3).map(|k| (o[k] - want[k]).powi(2)).sum::<f32>()
    };
    materials::MATERIALS.iter().min_by(|a, b| dist(a).total_cmp(&dist(b))).map_or("minecraft:stone", |m| m.block)
}

/// The ground's shape at a sample, from -1 (a hollow, a gully) to 1 (a
/// crest, a spur): its height over the mean a few blocks around, and over
/// the mean a valley's width around, in blocks.
struct Shape {
    near: i32,
    far: i32,
    near_depth: f32,
    far_depth: f32,
}

impl Shape {
    fn new(lod: i8) -> Self {
        let spacing = Space::spacing(lod) as f32;
        Self { near: ((6.0 / spacing).round() as i32).clamp(1, 6), far: deposit_radius(lod) as i32, near_depth: (3.0f32).max(spacing * 0.5), far_depth: (8.0f32).max(spacing) }
    }

    fn at(&self, heights: &Boxed, x: i32, z: i32, v: f32) -> f32 {
        let near = ((v - heights.mean(x, z, self.near)) / self.near_depth).clamp(-1.0, 1.0);
        let far = ((v - heights.mean(x, z, self.far)) / self.far_depth).clamp(-1.0, 1.0);
        0.55 * near + 0.45 * far
    }

    /// Where the rock's list is read, from 0 (its first, darker blocks) to
    /// 1: by the shape, and a little by the height. The top of the list
    /// (Alpine's calcite) is drawn in, so that it stays on the highest
    /// crests rather than capping every knob down the slope.
    fn rock(shape: f32, t: f32) -> f32 {
        let at = 0.25 + 0.3 * shape + 0.45 * t;
        (if at > 0.8 { 0.8 + (at - 0.8) * 0.5 } else { at }).clamp(0.0, 1.0)
    }

    /// Where the ground's list is read: by the height, higher on crests.
    fn ground(shape: f32, t: f32) -> f32 {
        t + 0.04 * shape
    }
}

/// How far a place's height in the palette wavers: patches some fifty
/// blocks across, finer ones, and blots a few blocks across, so that zones
/// by height mingle over many blocks without scattering lone blocks.
struct Dither {
    broad: Fbm,
    mid: Fbm,
    fine: Fbm,
}

impl Dither {
    fn new(seed: u32) -> Self {
        Self { broad: Fbm::new(48.0, 3, 0.5, seed ^ 0x0d17_4e5a), mid: Fbm::new(9.0, 2, 0.5, seed ^ 0x0d17_0b1d), fine: Fbm::new(3.0, 1, 0.5, seed ^ 0x0d17_9a1e) }
    }

    fn at(&self, wx: f64, wz: f64) -> f32 {
        0.07 * self.broad.at(wx, wz) + 0.05 * self.mid.at(wx, wz) + 0.04 * self.fine.at(wx, wz)
    }
}

/// The block of a band list at `t`: the last whose start `t` passed.
fn band(list: &[(f32, &'static str)], t: f32) -> &'static str {
    list.iter().rev().find(|(at, _)| t >= *at).or(list.first()).map_or("minecraft:stone", |b| b.1)
}

/// Thin beds by height, as the game's badlands have them: one to five
/// blocks thick, each of the list's blocks in turn, never twice running.
/// Indices into `list`, from Y = -64 up.
fn beds(list: &[&str], seed: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(BEDS);
    let (mut k, mut last) = (0u32, usize::MAX);
    while out.len() < BEDS {
        let h = crate::noise::hash2(k, 0x5eed, seed);
        let thick = 1 + (h % 5) as usize;
        let mut pick = (h >> 8) as usize % list.len();
        if pick == last {
            pick = (pick + 1) % list.len();
        }
        last = pick;
        out.extend(std::iter::repeat_n(pick as u8, thick));
        k += 1;
    }
    out.truncate(BEDS);
    out
}

/// Heights the beds cover, from Y = -64.
const BEDS: usize = 640;

/// The palette's block for each place, by zone: scree, deposits and the
/// water's paths where their masks are strong, rock where the slope (of the
/// relief a little smoothed) or the masks say, the ground's by height
/// elsewhere. Thresholds waver with a noise a few blocks across, so that
/// zones meet along organic edges; a slight grain frays only the edges;
/// a block alike none of its four neighbours then takes its neighbours'.
fn materials_cpu(ctx: &Ctx, inputs: &[Option<&Grid>], lo: f32, span: f32, out: &mut [f32]) {
    let p = ctx.params;
    let (nearest, custom);
    let blocks: &Blocks = match blocks_for(p) {
        Some(b) => b,
        None => {
            // Custom, its Blocks the nearest to its colours.
            nearest = Nearest::of(p);
            custom = nearest.blocks();
            &custom
        }
    };
    let ids = Ids::new(ctx, blocks);
    let h = inputs[0].expect("the satmap has its relief");
    let heights = Boxed::new(h);
    let masks: Vec<Option<Boxed>> = inputs[1..6].iter().map(|m| m.map(Boxed::new)).collect();
    let mask = |m: usize, x: i32, z: i32| masks[m].as_ref().map(|b| b.mean(x, z, MASK_RADIUS).clamp(0.0, 1.0));
    let dep_r = deposit_radius(ctx.lod) as i32;
    // Version 2 works deposits out from the relief when Deposition is empty.
    let derive = p.spec().version >= 2;
    let shift = p.f("shift");
    let (rock_from, rock_to) = (p.f("rock_from"), p.f("rock_to").max(p.f("rock_from") + 0.5));
    let (flow_k, wear_k, dep_k, scree_k) = (p.f("flow_strength"), p.f("wear_strength"), p.f("deposition_strength"), p.f("scree_strength"));
    let var = p.f("variation");
    let patches = Fbm::new(p.f("variation_size").max(1.0) as f64, 3, 0.5, ctx.seed);
    let grain = Fbm::new(p.f("variation_size").max(1.0) as f64 * 0.15, 2, 0.5, ctx.seed ^ 0x5a7e_11a5);
    let wave = Fbm::new(40.0, 2, 0.5, ctx.seed ^ 0x0bed_5eed);
    let edge = Fbm::new(7.0, 2, 0.5, ctx.seed ^ 0x00ed_6e5a);
    let follow = Follow::new(ctx);
    // Version 3 chooses by the ground's shape, the height dithered.
    let by_shape = (p.spec().version >= 3).then(|| (Shape::new(ctx.lod), Dither::new(ctx.seed)));
    let strata: Vec<u8> = if blocks.strata.is_empty() { Vec::new() } else { beds(blocks.strata, ctx.seed).into_iter().map(|k| ids.of(blocks.strata[k as usize])).collect() };
    let spacing = ctx.spacing() as f32;
    let (scree, sediment, gully) = (ids.of(blocks.scree), ids.of(blocks.sediment), ids.of(blocks.gully));
    // Chosen a sample around the rect too, for the neighbours (two for
    // version 3, which cleans twice).
    let r = ctx.rect;
    let m = if by_shape.is_some() { 2 } else { 1 };
    let (w, d) = (r.w as usize + 2 * m, r.h as usize + 2 * m);
    let mut chosen = vec![0u8; w * d];
    for j in 0..d {
        for i in 0..w {
            let (x, z) = (r.x + i as i32 - m as i32, r.z + j as i32 - m as i32);
            let (wx, wz) = ctx.world(x, z);
            let v = h.at(x, z);
            // The edges of zones: a wavering of a few blocks, and a slight
            // grain that only tips places near an edge.
            // (Version 3 frays by the edge alone: a grain a block across
            // scattered lone blocks.)
            let grain_k = if by_shape.is_some() { 0.0 } else { (crate::noise::hash2(wx as i64 as u32, wz as i64 as u32, ctx.seed ^ 0x6ea1) & 0xffff) as f32 / 65535.0 - 0.5 };
            let fray = 0.16 * edge.at(wx, wz) + 0.06 * grain_k;
            let (pv, gv) = if var > 0.0 { (patches.at(wx, wz), grain.at(wx, wz)) } else { (0.0, 0.0) };
            let mean = |dx: i32, dz: i32| heights.mean(x + dx, z + dz, 1);
            let dx = (mean(1, 0) - mean(-1, 0)) / (2.0 * spacing);
            let dz = (mean(0, 1) - mean(0, -1)) / (2.0 * spacing);
            let slope = (dx * dx + dz * dz).sqrt().atan().to_degrees();
            let lifted = follow.as_ref().map_or(0.0, Follow::rock);
            let mut rock = smoothstep(rock_from, rock_to, slope + var * (9.0 * pv + 6.0 * gv) + lifted);
            if let Some(wear) = mask(1, x, z) {
                rock = rock.max(wear * wear_k);
            }
            if let Some(cl) = mask(4, x, z) {
                rock = rock.max(cl);
            }
            let followed = follow.as_ref().map_or(0.0, |f| f.shift(&heights, x, z, v, (dx, dz), (wx, wz)));
            let t = (v - lo) / span - shift + var * 0.06 * pv + 0.02 * fray + followed;
            let sc = mask(3, x, z).map_or(0.0, |m| m * scree_k);
            let dep = mask(2, x, z).unwrap_or_else(|| if derive { derived_deposit(&heights, x, z, dep_r, v, slope) } else { 0.0 }) * dep_k * (1.0 - 0.6 * rock);
            let on_slope = 0.3 + 0.7 * smoothstep(4.0, 20.0, slope);
            let fl = mask(0, x, z).map_or(0.0, |m| m * flow_k * on_slope);
            if let Some((shape, dither)) = &by_shape {
                let s = shape.at(&heights, x, z, v);
                let t = t + dither.at(wx, wz);
                chosen[j * w + i] = if sc > 0.5 + fray {
                    scree
                } else if dep > 0.45 + fray {
                    sediment
                } else if fl > 0.55 + fray {
                    gully
                } else if rock > 0.5 + fray {
                    if !strata.is_empty() {
                        let y = v + 4.0 * wave.at(wx, wz) + 64.0;
                        strata[(y.floor().max(0.0) as usize).min(BEDS - 1)]
                    } else if s < -0.4 + 0.5 * fray && slope < 52.0 {
                        // Broken rock gathers in the steep hollows.
                        scree
                    } else {
                        ids.of(band(blocks.rock, Shape::rock(s, t)))
                    }
                } else {
                    ids.of(band(blocks.ground, Shape::ground(s, t)))
                };
                continue;
            }
            chosen[j * w + i] = if sc > 0.5 + fray {
                scree
            } else if dep > 0.45 + fray {
                sediment
            } else if fl > 0.55 + fray {
                gully
            } else if rock > 0.5 + fray {
                if strata.is_empty() {
                    ids.of(band(blocks.rock, t))
                } else {
                    // The beds waver a few blocks over the faces.
                    let y = v + 4.0 * wave.at(wx, wz) + 64.0;
                    strata[(y.floor().max(0.0) as usize).min(BEDS - 1)]
                }
            } else {
                ids.of(band(blocks.ground, t))
            };
        }
    }
    // Version 3 first takes in pairs and lone blocks touching by a corner
    // (a line a block wide stays), then, as version 2, blocks alone.
    let (chosen, w) = if m == 2 { (clean(&chosen, w, d, 2), w - 2) } else { (chosen, w) };
    let chosen = clean(&chosen, w, r.h as usize + 2, 1);
    for (o, k) in out.iter_mut().zip(chosen) {
        *o = ids.ids[k as usize];
    }
}

/// Chosen blocks `w` × `d` cleaned of those with fewer than `like` of their
/// eight neighbours alike (with `like` 1, of those unlike their four
/// nearest), each taking the block most of its neighbours are, the edge
/// dropped.
fn clean(chosen: &[u8], w: usize, d: usize, like: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity((w - 2) * (d - 2));
    for j in 0..d - 2 {
        for i in 0..w - 2 {
            let at = |di: usize, dj: usize| chosen[(j + dj) * w + i + di];
            let c = at(1, 1);
            let four = [at(0, 1), at(2, 1), at(1, 0), at(1, 2)];
            let around = [at(0, 0), at(1, 0), at(2, 0), at(0, 1), at(2, 1), at(0, 2), at(1, 2), at(2, 2)];
            let kept = if like == 1 { four.contains(&c) } else { around.iter().filter(|a| **a == c).count() >= like };
            out.push(if kept {
                c
            } else {
                // Alone: the block most of its eight neighbours are.
                *around.iter().max_by_key(|a| around.iter().filter(|b| b == a).count()).unwrap_or(&c)
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every palette shows, band by band, about the colour of the blocks it
    /// lays there: the preview is the blocks' (Salt flats showed white where
    /// it laid pink white terracotta and red-brown terracotta).
    #[test]
    fn palettes_show_the_colours_of_their_blocks() {
        fn oklab(c: [f32; 3]) -> [f32; 3] {
            let lin = c.map(|v| { let v = v / 255.0; if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } });
            let l = (0.412_221_46 * lin[0] + 0.536_332_55 * lin[1] + 0.051_445_995 * lin[2]).cbrt();
            let m = (0.211_903_5 * lin[0] + 0.680_699_5 * lin[1] + 0.107_396_96 * lin[2]).cbrt();
            let s = (0.088_302_46 * lin[0] + 0.281_718_85 * lin[1] + 0.629_978_7 * lin[2]).cbrt();
            [0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s, 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s, 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s]
        }
        // As Apply matches colours: the hue counts for more than lightness.
        let apart = |a: [f32; 3], b: [f32; 3]| {
            let (a, b) = (oklab(a), oklab(b));
            (((a[0] - b[0]) * 0.55).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
        };
        let mut worst = Vec::new();
        for pal in PALETTES {
            let Some(blocks) = blocks_of(pal.name) else { continue };
            let lut = Lut::from_palette(pal);
            for (bands, table) in [(blocks.ground, &lut.ground), (blocks.rock, &lut.rock)] {
                for (k, (from, block)) in bands.iter().enumerate() {
                    let to = bands.get(k + 1).map_or(1.0, |b| b.0);
                    let mean = (0..=20).fold([0.0f32; 3], |m, i| { let c = Lut::at(table, from + (to - from) * i as f32 / 20.0); [m[0] + c[0] / 21.0, m[1] + c[1] / 21.0, m[2] + c[2] / 21.0] });
                    let shown = srgb(mean).map(|v| v as f32);
                    let laid = materials::MATERIALS.iter().find(|m| m.block == *block).expect("a known block").color.map(|v| v as f32);
                    let d = apart(shown, laid);
                    // The tinted grass and the ices' blues are the
                    // furthest: a mismatch shows as a hue across the band.
                    assert!(d < 0.18, "{}: {block} from {from} shows {shown:?}, lays {laid:?} ({d:.3})", pal.name);
                    if pal.name == "salt_flats" {
                        assert!(d < 0.03, "salt flats: {block} from {from} shows {shown:?}, lays {laid:?} ({d:.3})");
                    }
                    worst.push((d, pal.name, *block));
                }
            }
        }
        worst.sort_by(|a, b| b.0.total_cmp(&a.0));
        eprintln!("furthest: {:?}", &worst[..5]);
    }
    use crate::compile::compile;
    use crate::engine::{Engine, never};
    use crate::model::Graph;
    use crate::space::Space;

    fn graph(palette: &str, extra: &str) -> Graph {
        let json = format!(
            r#"{{ "terrain": {{ "size": 2048, "seed": 7 }},
  "nodes": {{
    "m": {{ "type": "mountain.single" }},
    "e": {{ "type": "erosion.stream", "inputs": {{ "height": "m" }} }},
    "sat": {{ "type": "color.satmap", "inputs": {{ "height": "e", "flow": "e.flow", "wear": "e.wear", "deposition": "e.deposition" }}, "params": {{ "palette": "{palette}" {extra} }} }},
    "out": {{ "type": "output.map", "inputs": {{ "height": "e", "albedo": "sat" }} }}
  }} }}"#
        );
        Graph::from_json(&json).expect("the graph reads")
    }

    /// A Custom palette whose Blocks says the nearest to its colours lays
    /// blocks of its own, zone by zone, and the Map Output's empty Terrain
    /// takes them (the user's Lena Winter palette: a whole map of grass
    /// before, the Map Output matching each column against its list).
    #[test]
    fn a_custom_palette_lays_the_blocks_nearest_to_its_colours() {
        let g = graph("custom", r##", "blocks": "colours", "ground": [{ "at": 0.5, "color": "#6e5232" }, { "at": 0.9, "color": "#dfe3e6" }, { "at": 1.0, "color": "#f6f8fa" }], "rock": [{ "at": 0.5, "color": "#5c4a38" }, { "at": 1.0, "color": "#8a7660" }], "sediment": "#c9c2b4", "gully": "#2a2018""##);
        let p = crate::params::Params::decode(crate::registry::spec("color.satmap").unwrap(), "sat", &g.nodes["sat"].params, "sat", &mut Vec::new());
        let n = Nearest::of(&p);
        assert_eq!(n.ground.first().map(|b| b.1), Some("minecraft:coarse_dirt"), "{:?}", n.ground);
        assert_eq!(n.ground.last().map(|b| b.1), Some("minecraft:snow_block"), "{:?}", n.ground);
        assert!(!n.ground.iter().any(|b| b.1 == "minecraft:grass_block"), "{:?}", n.ground);
        let (c, d) = compile(&g, Space::new(2048), 256);
        assert!(d.is_empty(), "{d:?}");
        let ((node, port), own) = crate::world::terrain_source(&c).expect("the Map Output's Terrain follows SatMap");
        assert!(own);
        assert_eq!(c.nodes[node].spec.outputs[port as usize].name, "terrain");
        let engine = Engine::new(Default::default());
        let t = engine.whole(&c, (node, port), 3, &never).unwrap();
        let mut ids: Vec<u16> = t.data.iter().map(|v| *v as u16).collect();
        ids.sort_unstable();
        ids.dedup();
        assert!(ids.len() >= 3 && !ids.contains(&0), "{ids:?}");
    }

    /// Version 2 lays deposits on the valleys' floors when Deposition is
    /// left empty; version 1 leaves its colours as they were.
    #[test]
    fn version_2_works_deposits_out_from_the_relief() {
        let sediment = |kind: &str| {
            let json = format!(r#"{{ "terrain": {{ "size": 2048, "seed": 7 }}, "nodes": {{ "m": {{ "type": "mountain.single" }}, "e": {{ "type": "erosion.stream", "inputs": {{ "height": "m" }} }}, "sat": {{ "type": "{kind}", "inputs": {{ "height": "e" }}, "params": {{ "palette": "alpine" }} }}, "out": {{ "type": "output.map", "inputs": {{ "height": "e", "albedo": "sat" }} }} }} }}"#);
            let g = Graph::from_json(&json).unwrap();
            let (c, _) = compile(&g, Space::new(2048), 256);
            let (node, _) = c.output("albedo").unwrap();
            let t = Engine::new(Default::default()).whole(&c, (node, 2), 3, &never).unwrap();
            let id = materials::pending("minecraft:coarse_dirt").unwrap() as f32;
            t.data.iter().filter(|v| **v == id).count()
        };
        let (one, two) = (sediment("color.satmap"), sediment("color.satmap@2"));
        assert!(two > one, "coarse dirt (Alpine's sediment) in valleys: {one} → {two}");
    }

    /// Version 3 lays the rock's lighter blocks on crests and its darker
    /// ones in gullies, where version 2 laid them by height alone (a band
    /// across the ridges at one level), and leaves no lone blocks.
    #[test]
    fn version_3_lays_the_rock_by_the_ground_s_shape() {
        let lay = |kind: &str| {
            let json = format!(r#"{{ "terrain": {{ "size": 2048, "seed": 7 }}, "nodes": {{ "m": {{ "type": "mountain.single" }}, "e": {{ "type": "erosion.stream", "inputs": {{ "height": "m" }} }}, "sat": {{ "type": "{kind}", "inputs": {{ "height": "e" }}, "params": {{ "palette": "alpine" }} }}, "out": {{ "type": "output.map", "inputs": {{ "height": "e", "albedo": "sat" }} }} }} }}"#);
            let g = Graph::from_json(&json).unwrap();
            let (c, _) = compile(&g, Space::new(2048), 256);
            let engine = Engine::new(Default::default());
            let (node, _) = c.output("albedo").unwrap();
            let t = engine.whole(&c, (node, 2), 2, &never).unwrap();
            let h = engine.whole(&c, c.output("height").unwrap(), 2, &never).unwrap();
            (t, h)
        };
        let (stone, andesite) = (materials::pending("minecraft:stone").unwrap() as f32, materials::pending("minecraft:andesite").unwrap() as f32);
        // The share of andesite in the rock on crests less that in hollows,
        // and the blocks unlike all eight neighbours.
        let measure = |(t, h): &(Grid, Grid)| {
            let r = t.rect;
            let (mut crest, mut hollow, mut alone) = ([0usize; 2], [0usize; 2], 0);
            for z in r.z + 3..r.z + r.h as i32 - 3 {
                for x in r.x + 3..r.x + r.w as i32 - 3 {
                    let b = t.at(x, z);
                    if (-1..=1).flat_map(|j| (-1..=1).map(move |i| (i, j))).filter(|&(i, j)| (i, j) != (0, 0)).all(|(i, j)| t.at(x + i, z + j) != b) {
                        alone += 1;
                    }
                    if b != stone && b != andesite {
                        continue;
                    }
                    let mean = (-3..=3).flat_map(|j| (-3..=3).map(move |i| (i, j))).map(|(i, j)| h.at(x + i, z + j)).sum::<f32>() / 49.0;
                    let side = if h.at(x, z) > mean { &mut crest } else { &mut hollow };
                    side[(b == andesite) as usize] += 1;
                }
            }
            let share = |s: [usize; 2]| s[1] as f32 / (s[0] + s[1]).max(1) as f32;
            (share(crest) - share(hollow), alone)
        };
        let (two, three) = (measure(&lay("color.satmap@2")), measure(&lay("color.satmap@3")));
        assert!(three.0 > 0.2 && three.0 > two.0 + 0.15, "andesite on crests over hollows: {:.2} → {:.2}", two.0, three.0);
        assert_eq!(three.1, 0, "lone blocks ({} with version 2, of {} rock shares {:.2} → {:.2})", two.1, three.1, two.0, three.0);
    }

    #[test]
    fn every_palette_is_listed_and_reads() {
        for pal in PALETTES {
            assert!(PALETTE_CHOICES.iter().any(|c| c.value == pal.name), "{}", pal.name);
            let l = Lut::from_palette(pal);
            assert!(l.ground.iter().chain(&l.rock).all(|c| c.iter().all(|v| (0.0..=1.0).contains(v))));
        }
    }

    #[test]
    fn every_palette_has_blocks_swatches_and_a_preview() {
        for pal in PALETTES {
            let b = blocks_of(pal.name).unwrap_or_else(|| panic!("{} has blocks", pal.name));
            for n in b.ground.iter().map(|g| g.1).chain(b.rock.iter().map(|r| r.1)).chain(b.strata.iter().copied()).chain([b.scree, b.sediment, b.gully]) {
                assert!(materials::pending(n).is_some(), "{}: {n} is a material", pal.name);
            }
            assert!(swatches(pal.name).is_some());
            let img = preview(pal.name, 48).unwrap();
            assert_eq!(img.len(), 48 * 48);
            let spread = img.iter().map(|c| c[0] as i32 + c[1] as i32 + c[2] as i32).fold((i32::MAX, 0), |(a, b), v| (a.min(v), b.max(v)));
            assert!(spread.1 - spread.0 > 60, "{}: a lit relief, not flat: {spread:?}", pal.name);
        }
        assert!(swatches("custom").is_none());
    }

    #[test]
    fn olive_ground_is_green_and_its_rock_grey() {
        let lut = Lut::from_palette(PALETTES.iter().find(|p| p.name == "olive").unwrap());
        let (gr, rk) = (Lut::at(&lut.ground, 0.5), Lut::at(&lut.rock, 0.5));
        assert!(gr[1] > gr[2] + 0.01, "olive ground is green-yellow: {gr:?}");
        assert!((rk[0] - rk[2]).abs() < 0.05, "rock is grey: {rk:?}");
    }

    #[test]
    fn colours_follow_slope_and_gullies_on_an_eroded_mountain() {
        let engine = Engine::new(Default::default());
        let (c, diags) = compile(&graph("olive", ""), Space::new(2048), 512);
        assert!(diags.iter().all(|d| d.severity != crate::compile::Severity::Error), "{diags:?}");
        let lod = c.space.lod_for(512);
        let col = engine.whole(&c, c.output("albedo").unwrap(), lod, &never).unwrap();
        let sat = c.node("sat").unwrap();
        let rock = engine.whole(&c, (sat, 1), lod, &never).unwrap();
        let n = col.rect.area();
        let share = rock.data.iter().filter(|&&r| r > 0.5).count() as f32 / n as f32;
        assert!(share > 0.02 && share < 0.9, "some rock, not all: {share}");
        assert!(col.data.iter().all(|v| v.is_finite() && *v >= 0.0));
    }

    /// Colouring a 2048 × 2048 map at full detail, its relief and masks
    /// made first: `cargo test --release -p massif-terrain satmap_speed -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn satmap_speed() {
        let engine = Engine::new(Default::default());
        let (c, _) = compile(&graph("ochre", ""), Space::new(2048), 512);
        let (e, sat) = (c.node("e").unwrap(), c.node("sat").unwrap());
        for p in 0..4 {
            engine.whole(&c, (e, p), 0, &never).unwrap();
        }
        let t0 = std::time::Instant::now();
        let col = engine.whole(&c, (sat, 0), 0, &never).unwrap();
        eprintln!("satmap 2048²: {:.0} ms ({} samples)", t0.elapsed().as_secs_f64() * 1000.0, col.rect.area());
    }
}
