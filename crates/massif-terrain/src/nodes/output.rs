//! The Map Output: what the graph gives the map, as Blender's Material
//! Output takes what a material gives a surface.

use crate::registry::{Choice, Family, Kernel, NodeSpec, ParamSpec, PortKind, PortSpec};

/// The node types of this family, in the library's order.
pub static NODES: &[&NodeSpec] = &[&MAP];

const fn input(name: &'static str, label: &'static str, kind: PortKind, help: &'static str, default: &'static str) -> PortSpec {
    PortSpec::new(name, label, kind, help).or(default)
}

const LAYER_TOP: &str = "The top of a level of rock over the ground (a Solid level of its own): floating islands, overhangs, arches.";
const LAYER_BOTTOM: &str = "The underside of that level: where it is above the ground, the void lies between.";
const LAYER_COLOR: &str = "The colour of that level's rock: the blocks nearest to it are chosen, from the Albedo palette.";

const PALETTES: &[Choice] = &[
    Choice { value: "natural", label: "Natural", help: "Soils, stone, sand, snow: the blocks of a natural landscape." },
    Choice { value: "rock", label: "Rock", help: "Stones only." },
    Choice { value: "desert", label: "Desert", help: "Sands, sandstones, terracottas." },
    Choice { value: "snowy", label: "Snowy", help: "Snow, ice, pale stone." },
    Choice { value: "every", label: "Every block", help: "Every full block of the game." },
];

/// How the Map Output lays the graph's heights in the world.
const HEIGHTS: &[Choice] = &[
    Choice { value: "proportions", label: "Keep proportions", help: "The terrain's heights shrunk about the sea level as much as its width when Apply lays it over a smaller map, so that its slopes stay as steep and what stood over the sea still does; never stretched taller than its own (a world stops at 320)." },
    Choice { value: "range", label: "World range", help: "The terrain's height range from Ground from to Ground to, whatever the map's size (graphs made before 1.5.2: 0 to 320, a unit a block)." },
];

pub static MAP: NodeSpec = NodeSpec {
    id: "output.map",
    label: "Map output",
    family: Family::Output,
    summary: "What the graph gives the map: its ground, water, surface, climate, life, underground and masks, each input optional.",
    help: "The graph's final node, like a material output in Blender: one node with an input for each thing the map can take. Connect only what the graph makes; an input left empty keeps what the map has (or takes the default it shows). A graph can keep several Map Outputs to compare variants: the one marked Active is used.",
    keywords: &["output", "result", "final", "material", "map", "ground", "terrain"],
    inputs: &[
        input("height", "Height", PortKind::Height, "The ground's height, in blocks.", "the map's ground as it is"),
        input("water", "Water", PortKind::Height, "The surface of rivers and lakes, in blocks: where it lies above the ground, water fills up to it.", "none: the graph's sea, if it has one (its settings' Sea), else no water"),
        input("albedo", "Albedo", PortKind::Color, "The colour of the ground, for the preview. When Terrain is left empty, Apply lays the blocks of the node that made it (a SatMap's Terrain), else the blocks nearest to it.", "none"),
        input("terrain", "Terrain", PortKind::Terrain, "The terrain (the block material) of each column.", "the Terrain of the node feeding Albedo (a SatMap's blocks), else the blocks nearest to Albedo's colours, else the map's terrains"),
        input("biome", "Biome", PortKind::Biome, "The game's biome of each column.", "from Temperature and Humidity when given, else the map's biomes"),
        input("temperature", "Temperature", PortKind::Mask, "The climate's temperature: 0 is −30 °C, 1 is +45 °C.", "none"),
        input("humidity", "Humidity", PortKind::Mask, "How wet the climate is, from 0 to 1.", "none"),
        input("level.1.top", "Level 1 top", PortKind::Height, LAYER_TOP, "none"),
        input("level.1.bottom", "Level 1 bottom", PortKind::Height, LAYER_BOTTOM, "none"),
        input("level.1.color", "Level 1 colour", PortKind::Color, LAYER_COLOR, "the colour of the rock"),
        input("level.2.top", "Level 2 top", PortKind::Height, LAYER_TOP, "none"),
        input("level.2.bottom", "Level 2 bottom", PortKind::Height, LAYER_BOTTOM, "none"),
        input("level.2.color", "Level 2 colour", PortKind::Color, LAYER_COLOR, "the colour of the rock"),
        input("level.3.top", "Level 3 top", PortKind::Height, LAYER_TOP, "none"),
        input("level.3.bottom", "Level 3 bottom", PortKind::Height, LAYER_BOTTOM, "none"),
        input("level.3.color", "Level 3 colour", PortKind::Color, LAYER_COLOR, "the colour of the rock"),
        input("level.4.top", "Level 4 top", PortKind::Height, LAYER_TOP, "none"),
        input("level.4.bottom", "Level 4 bottom", PortKind::Height, LAYER_BOTTOM, "none"),
        input("level.4.color", "Level 4 colour", PortKind::Color, LAYER_COLOR, "the colour of the rock"),
        input("cover", "Ground cover", PortKind::Layer, "The ground cover layer of each column (grass, flowers, moss…), by its number among the world's covers, and how strongly.", "the map's"),
        input("objects", "Objects", PortKind::Layer, "The object layer of each column (trees, rocks…), and how dense.", "the map's"),
        input("understory", "Understory", PortKind::Layer, "The understory layer of each column (bushes, ferns…), and how dense.", "the map's"),
        input("pockets", "Pockets", PortKind::Layer, "The pocket layer of each column (ores, clay, gravel in the rock), and how strongly.", "the map's"),
        input("caves", "Caves", PortKind::Layer, "The caves of each column, from Cave Layer nodes: its first plane is the key of a Cave Layer node's settings (not a number among the map's layers), its second how much of the area the layer takes. Apply makes each node's layer one of the map's, marked as the graph's.", "the map's"),
        input("cave_biomes", "Cave biomes", PortKind::Layer, "Cave biomes (lush, dripstone, deep dark) between their heights, from Cave Biome nodes: its first plane is the key of a Cave Biome node's settings (or of two merged with Both), its second how much of the area takes them.", "the map's"),
        input("annotations", "Annotations", PortKind::Layer, "The annotation colour of each column.", "the map's"),
        input("structures", "Structures", PortKind::Instances, "Buildings, villages and the game's structures to place, each built on the generated ground; a re-Apply replaces those the graph placed, never those placed by hand.", "none"),
        input("forest", "Forest", PortKind::Points, "Trees to stand, from a Forest node: Apply grows each species with the tree generator and stands them on the ground as written; a re-Apply replaces those the graph stood.", "none"),
        input("roads", "Roads", PortKind::Splines, "Roads and paths laid along their lines, with their width and kind.", "none"),
        input("volume.carve", "Volume carve", PortKind::Density, "A volume cut out of the ground: where its value (about the distance to its surface, in blocks) is negative, air, written into the map's sculpted blocks.", "none"),
        input("volume.add", "Volume add", PortKind::Density, "A volume of rock added: where its value (about the distance to its surface, in blocks) is negative, rock of the column's terrain (arches, overhangs, floating rock), written into the map's sculpted blocks.", "none"),
        input("mask.flow", "Flow", PortKind::Mask, "Where water runs, written to the map as the mask “flow”.", "none"),
        input("mask.wear", "Wear", PortKind::Mask, "Where the ground was worn away, written as the mask “wear”.", "none"),
        input("mask.deposition", "Deposition", PortKind::Mask, "Where sediment settled, written as the mask “deposition”.", "none"),
        input("mask.snow", "Snow", PortKind::Mask, "Where snow lies, written as the mask “snow”.", "none"),
    ],
    open_inputs: Some(input("mask.", "Mask", PortKind::Mask, "Any other mask, written to the map under its name (mask.moss writes “moss”).", "none")),
    outputs: &[],
    params: &[
        ParamSpec::flag("active", "Active", true, "Whether the map takes this output, when the graph has several."),
        ParamSpec::choice("albedo_palette", "Albedo blocks", PALETTES, "natural", "The blocks Albedo and the levels' colours turn into."),
        ParamSpec::flag("paint_biomes", "Paint biomes", false, "Paints the ground to suit the biomes: sand in the deserts, snow in the tundra."),
        ParamSpec::choice("heights", "Heights", HEIGHTS, "proportions", "How the graph's heights stand in the world. Its heights are shares of the terrain's height range, its lengths of its side, so that it keeps its look whatever the map's size."),
        ParamSpec::float("y_min", "Ground from Y", crate::registry::Unit::Blocks, 0.0, -64.0, 320.0, "With World range: the world height the bottom of the terrain's height range (0 %) stands at.").soft(-64.0, 320.0),
        ParamSpec::float("y_max", "Ground to Y", crate::registry::Unit::Blocks, 320.0, -64.0, 320.0, "With World range: the world height the top of the terrain's height range (100 %) stands at; lower it for a gentler relief.").soft(-64.0, 320.0),
    ],
    kernel: Kernel::Output,
    ..NodeSpec::BASE
};
