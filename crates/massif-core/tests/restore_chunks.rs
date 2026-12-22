//! Restore a zone: chunks of the map put back as a version holds them, the
//! rest untouched, one step to undo.

use massif_core::coords::{TILE_AREA, TilePos, local_index};
use massif_core::history::History;
use massif_core::tile::{NO_FLUID, Tile};
use massif_core::versions::SavePoint;
use massif_core::world::{Dimension, DimensionKind, World, WorldMeta};

/// Two tiles of grass at 64, a point made of them, then the land raised to
/// 80 with water over it and another terrain everywhere.
fn changed() -> (World, std::sync::Arc<World>, History) {
    let mut world = World::new(WorldMeta::default());
    let grass = world.registry.terrain_by_name("Grass").unwrap().0;
    let sand = world.registry.terrain_by_name("Sand").unwrap().0;
    let mut dim = Dimension::new(DimensionKind::Overworld, -64, 320);
    for tx in 0..2 {
        dim.ground_mut().insert(TilePos::new(tx, 0), Tile::ground(64.0, grass, NO_FLUID));
    }
    world.dims = vec![dim];
    let point = SavePoint::new(&mut world, "Before", 0).world;
    let mut history = History::new(100);
    history.begin("Raise", 0);
    for tx in 0..2 {
        let mut edit = history.edit(&mut world, 0);
        let tile = edit.tile_mut(TilePos::new(tx, 0)).unwrap();
        for i in 0..TILE_AREA {
            tile.top.set(i, 80.0);
            tile.terrain.set(i, sand);
            tile.fluid.set(i, 82);
            tile.cover.set(i, 3);
        }
    }
    history.commit();
    (world, point, history)
}

fn column(world: &mut World, x: i32, z: i32) -> (f32, u16, i16, u16) {
    let level = &mut world.dims[0].levels[0];
    let t = level.view(TilePos::new(x.div_euclid(128), z.div_euclid(128))).unwrap();
    let i = local_index(x, z);
    (t.top.get(i), t.terrain.get(i), t.fluid.get(i), t.cover.get(i))
}

#[test]
fn two_chunks_come_back_and_the_rest_stays() {
    let (mut world, point, mut history) = changed();
    let grass = world.registry.terrain_by_name("Grass").unwrap().0;
    let sand = world.registry.terrain_by_name("Sand").unwrap().0;
    let then = (64.0, grass, NO_FLUID, 0);
    let now = (80.0, sand, 82, 3);
    // Chunk (1, 2), in the first tile, and (9, 0), in the second.
    assert!(history.restore_chunks(&mut world, &point, 0, &[(1, 2), (9, 0)], "Restore a zone"));
    for (x, z) in [(16, 32), (31, 47), (20, 40), (144, 0), (159, 15)] {
        assert_eq!(column(&mut world, x, z), then, "restored at {x}, {z}");
    }
    for (x, z) in [(15, 32), (32, 32), (16, 31), (16, 48), (143, 0), (160, 0), (144, 16), (0, 0), (255, 127)] {
        assert_eq!(column(&mut world, x, z), now, "untouched at {x}, {z}");
    }
    assert_eq!(history.undo_label(), Some("Restore a zone"));
    history.undo(&mut world);
    for (x, z) in [(16, 32), (144, 0), (0, 0)] {
        assert_eq!(column(&mut world, x, z), now, "undone at {x}, {z}");
    }
    history.redo(&mut world);
    assert_eq!(column(&mut world, 20, 40), then, "redone");
    // Nothing chosen: no step.
    assert!(!history.restore_chunks(&mut world, &point, 0, &[], "Restore a zone"));
}
