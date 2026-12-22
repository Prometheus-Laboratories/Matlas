//! "Keep away from…": a fence, and nothing painted, populated or selected
//! within the distance asked of it.

use massif_core::auto::{AutoRules, Steps};
use massif_core::coords::{BlockRect, TILE_AREA, TilePos, local_index};
use massif_core::filter::{Filter, Match};
use massif_core::history::History;
use massif_core::keep_away::{KeepAway, Near};
use massif_core::populate::{self, Settings};
use massif_core::selection::Selection;
use massif_core::structures::{Section, Structure};
use massif_core::tile::{NO_FLUID, Tile};
use massif_core::world::{Dimension, DimensionKind, World, WorldMeta};
use massif_core::{Brush, Profile, ops};
use std::sync::Arc;

/// A structure of the blocks given, as `(x, y, z, state)`.
fn structure(blocks: &[(i32, i32, i32, &str)]) -> Structure {
    let mut palette: Vec<String> = vec!["minecraft:air".into()];
    let mut sections: Vec<Section> = Vec::new();
    let mut sorted: Vec<(i32, i32, i32, &str)> = blocks.to_vec();
    sorted.sort_by_key(|&(x, y, z, _)| (x.div_euclid(16), z.div_euclid(16), y.div_euclid(16), Section::index(x, y, z)));
    for (x, y, z, state) in sorted {
        let k = palette.iter().position(|p| p == state).unwrap_or_else(|| {
            palette.push(state.into());
            palette.len() - 1
        }) as u16;
        let pos = [x.div_euclid(16), y.div_euclid(16), z.div_euclid(16)];
        if sections.last().is_none_or(|s| s.pos != pos) {
            sections.push(Section { pos, blocks: Vec::new() });
        }
        sections.last_mut().unwrap().blocks.push((Section::index(x, y, z), k));
    }
    Structure {
        id: 1,
        name: "Fence".into(),
        kind: String::new(),
        seed: 0,
        palette,
        sections,
        block_entities: Vec::new(),
        entities: Vec::new(),
        pieces: Vec::new(),
        min: [blocks.iter().map(|b| b.0).min().unwrap(), blocks.iter().map(|b| b.1).min().unwrap(), blocks.iter().map(|b| b.2).min().unwrap()],
        max: [blocks.iter().map(|b| b.0).max().unwrap(), blocks.iter().map(|b| b.1).max().unwrap(), blocks.iter().map(|b| b.2).max().unwrap()],
        waterlog: false,
        biome: None,
        data_version: 0,
        colors: Vec::new(),
        source: Default::default(),
        recipe: None,
        ground: Vec::new(),
        owner: None,
    }
}

/// The fence's posts: a line along x from 140 to 220 at z 64, on the
/// ground (at 66), with a gate.
fn fence() -> Vec<(i32, i32)> {
    (140..=220).map(|x| (x, 64)).collect()
}

/// Two tiles of forest at height 66, a fence on the second, and a cellar
/// of stone bricks under the first, well below the ground.
fn world() -> World {
    let mut world = World::new(WorldMeta::default());
    let reg = world.registry.clone();
    let grass = reg.terrain_by_name("Grass").unwrap().0;
    let forest = reg.biome_by_id("minecraft:forest").unwrap().0;
    let mut dim = Dimension::new(DimensionKind::Overworld, -64, 320);
    for tx in 0..2 {
        let mut tile = Tile::ground(66.0, grass, NO_FLUID);
        for i in 0..TILE_AREA {
            tile.biome.set(i, forest);
        }
        dim.ground_mut().insert(TilePos::new(tx, 0), tile);
    }
    let mut blocks: Vec<(i32, i32, i32, &str)> = fence().into_iter().map(|(x, z)| (x, 67, z, if x == 180 { "minecraft:oak_fence_gate[facing=south]" } else { "minecraft:oak_fence[east=true,west=true]" })).collect();
    // A cellar under the first tile, 20 blocks down.
    for x in 40..60 {
        blocks.push((x, 46, 40, "minecraft:stone_bricks"));
    }
    dim.structures.push(Arc::new(structure(&blocks)));
    world.dims = vec![dim];
    world
}

/// The distance from `(x, z)` to the nearest fence post.
fn to_fence(x: i32, z: i32) -> f32 {
    fence().into_iter().map(|(fx, fz)| (((x - fx).pow(2) + (z - fz).pow(2)) as f32).sqrt()).fold(f32::INFINITY, f32::min)
}

fn keep(distance: f32) -> KeepAway {
    KeepAway { near: vec![Near::Block("fence".into())], distance, soft: 0.0 }
}

#[test]
fn a_tree_brush_plants_nothing_within_five_blocks_of_a_fence() {
    let mut world = world();
    let layer = massif_core::treepack::TreeKind::BigOak.install(&mut world.registry);
    let brush = Brush { radius: 40.0, strength: 1.0, profile: Profile::Constant, filter: Some(Arc::new(Filter { keep_away: Some(keep(5.0)), ..Filter::default() })), ..Brush::default() };
    let mut history = History::new(4);
    history.begin("Trees", 0);
    for (k, x) in [150.0, 180.0, 210.0].into_iter().enumerate() {
        ops::paint_objects(&mut history.edit(&mut world, 0), &brush, x, 64.0, layer, k as u64);
    }
    history.commit();
    let tile = world.dims[0].ground().view(TilePos::new(1, 0)).unwrap();
    let (mut near, mut far) = (0, 0);
    for z in 0..128 {
        for x in 128..256 {
            if tile.objects.get(local_index(x, z)) == 0 {
                continue;
            }
            if to_fence(x, z) <= 5.0 {
                near += 1;
            } else {
                far += 1;
            }
        }
    }
    assert_eq!(near, 0, "trees within 5 blocks of the fence");
    assert!(far > 1000, "{far} trees beyond");
}

#[test]
fn the_filter_weighs_by_distance_and_softens() {
    let world = world();
    let dim = &world.dims[0];
    let rect = BlockRect::new(128, 0, 256, 128);
    let hard = Filter { keep_away: Some(keep(5.0)), ..Filter::default() }.mask(dim, rect);
    let soft = Filter { keep_away: Some(KeepAway { soft: 4.0, ..keep(5.0) }), ..Filter::default() }.mask(dim, rect);
    for z in 0..128 {
        for x in 128..256 {
            let d = to_fence(x, z);
            assert_eq!(hard.get(x, z) == 0.0, d <= 5.0, "{x},{z} at {d}");
            let want = ((d - 5.0) / 4.0).clamp(0.0, 1.0);
            assert!((soft.get(x, z) - want).abs() < 0.01, "{x},{z} at {d}: {} for {want}", soft.get(x, z));
        }
    }
    // By its id alone, the gate is not a fence.
    let exact = KeepAway { near: vec![Near::Block("minecraft:oak_fence".into())], distance: 0.0, soft: 0.0 };
    let w = exact.weights(dim, BlockRect::new(175, 64, 186, 65));
    assert_eq!(w, [0, 0, 0, 0, 0, 255, 0, 0, 0, 0, 0]);
}

#[test]
fn any_structure_counts_what_stands_over_the_ground() {
    let world = world();
    let dim = &world.dims[0];
    let any = KeepAway { near: vec![Near::Structures], distance: 3.0, soft: 0.0 };
    // The fence keeps away; the cellar 20 blocks under the ground does not.
    assert_eq!(any.weights(dim, BlockRect::new(160, 66, 161, 67)), [0]);
    assert_eq!(any.weights(dim, BlockRect::new(50, 41, 51, 42)), [255]);
    // Water and terrains are sources too.
    let none = KeepAway { near: vec![Near::Column(Match::Water)], distance: 3.0, soft: 0.0 };
    assert!(none.weights(dim, BlockRect::new(0, 0, 128, 128)).iter().all(|&w| w == 255));
}

#[test]
fn populate_lays_nothing_near_the_fence() {
    let mut world = world();
    let reg = world.registry.clone();
    let sea = world.meta.sea_level;
    let settings = Settings { keep_away: Some(keep(5.0)), ..Settings::default() };
    let mut history = History::new(4);
    history.begin("Populate", 0);
    let laid = populate::lay(&mut history.edit(&mut world, 0), &reg, &AutoRules::default(), sea, &settings, None, &Steps::default());
    history.commit();
    assert!(laid.trees > 500, "{} trees", laid.trees);
    let tile = world.dims[0].ground().view(TilePos::new(1, 0)).unwrap();
    for z in 0..128 {
        for x in 128..256 {
            let i = local_index(x, z);
            if to_fence(x, z) <= 5.0 {
                assert_eq!((tile.objects.get(i), tile.understory.get(i), tile.cover.get(i)), (0, 0, 0), "{x},{z}");
            }
        }
    }
}

#[test]
fn the_selection_grows_around_the_fence() {
    let world = world();
    let near = Selection::near(&world.dims[0], &keep(5.0));
    for z in 0..128 {
        for x in 0..256 {
            assert_eq!(near.weight(x, z) > 0.0, to_fence(x, z) <= 5.0, "{x},{z}");
        }
    }
}
