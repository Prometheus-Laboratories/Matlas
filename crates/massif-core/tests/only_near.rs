//! The filter on a shore: "Dry land" counts a bank at the water's level as
//! dry, as the game has it, and "Only nearby" keeps a brush within a
//! distance of the water.

use massif_core::coords::{BlockRect, TILE_AREA, TilePos};
use massif_core::filter::{Filter, Match};
use massif_core::keep_away::{KeepAway, Near};
use massif_core::tile::{NO_FLUID, Tile};
use massif_core::world::{Dimension, DimensionKind, World, WorldMeta};

/// One tile: a lake at y 63 over x < 40 (its bed at 58), then a bank whose
/// top block is at the water's level (62.6 and 63.0 at x 40 and 41, the
/// lake's water reaching over them as a level, as an imported map keeps
/// it), then land rising a block every 8.
fn shore() -> World {
    let mut world = World::new(WorldMeta::default());
    let grass = world.registry.terrain_by_name("Grass").unwrap().0;
    let mut dim = Dimension::new(DimensionKind::Overworld, -64, 320);
    let mut tile = Tile::ground(66.0, grass, NO_FLUID);
    for i in 0..TILE_AREA {
        let x = (i % 128) as i32;
        let (top, fluid) = match x {
            0..40 => (58.0, 63),
            40 => (62.6, 63),
            41 => (63.0, 63),
            _ => (63.0 + (x - 41) as f32 / 8.0, NO_FLUID),
        };
        tile.top.set(i, top);
        tile.fluid.set(i, fluid);
    }
    dim.ground_mut().insert(TilePos::new(0, 0), tile);
    world.dims = vec![dim];
    world
}

#[test]
fn dry_land_counts_a_bank_at_the_waters_level_as_dry() {
    let world = shore();
    let dim = &world.dims[0];
    let rect = BlockRect::new(0, 0, 128, 128);
    let dry = Filter { only_on: Some(vec![Match::Land]), ..Filter::default() }.mask(dim, rect);
    let wet = Filter { only_on: Some(vec![Match::Water]), ..Filter::default() }.mask(dim, rect);
    for x in [0, 20, 39] {
        assert_eq!((dry.get(x, 64), wet.get(x, 64)), (0.0, 1.0), "the lake at x {x}");
    }
    // Top blocks at y 63 hold no water under a surface at 63: dry, as the
    // export and the game have them (62.6 was counted wet, being under 63).
    for x in [40, 41, 42, 80] {
        assert_eq!((dry.get(x, 64), wet.get(x, 64)), (1.0, 0.0), "the bank at x {x}");
    }
}

#[test]
fn only_nearby_keeps_the_brush_within_rings_of_the_water() {
    let world = shore();
    let dim = &world.dims[0];
    let rect = BlockRect::new(0, 0, 128, 128);
    let near = |distance: f32, soft: f32| Filter { only_near: Some(KeepAway { near: vec![Near::Column(Match::Water)], distance, soft }), ..Filter::default() }.mask(dim, rect);
    let (hard, soft) = (near(6.0, 0.0), near(6.0, 4.0));
    // The last water is at x 39: x 40 is 1 block from it.
    for x in 0..128 {
        let d = (x - 39).max(0) as f32;
        assert_eq!(hard.get(x, 64), if d <= 6.0 { 1.0 } else { 0.0 }, "x {x}, {d} blocks from the water");
        let want = 1.0 - ((d - 6.0) / 4.0).clamp(0.0, 1.0);
        assert!((soft.get(x, 64) - want).abs() < 0.01, "x {x}: {} for {want}", soft.get(x, 64));
    }
    // With "Dry land", a ring of the shore only: the bank and 5 more.
    let shore_ring = Filter { only_on: Some(vec![Match::Land]), only_near: Some(KeepAway { near: vec![Near::Column(Match::Water)], distance: 6.0, soft: 0.0 }), ..Filter::default() }.mask(dim, rect);
    let on: Vec<i32> = (0..128).filter(|&x| shore_ring.get(x, 64) > 0.0).collect();
    assert_eq!(on, (40..=45).collect::<Vec<_>>());
    // Nothing chosen: everything passes, as with no test.
    let none = Filter { only_near: Some(KeepAway::default()), ..Filter::default() };
    assert!(!none.is_active());
}
