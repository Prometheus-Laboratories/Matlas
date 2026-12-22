//! A gradient laid by slope: flat ground the first band, the steepest the
//! last; bands' highest lines; over the whole map, the selection or under
//! the brush, the same ground each way, one undo.

use massif_core::gradient::{FlatGround, Gradient, Layout, Sides, SlopeLayout, Transition};
use massif_core::history::History;
use massif_core::ops;
use massif_core::registry::TerrainId;
use massif_core::selection::{Selection, Shape};
use massif_core::{BlockRect, Brush, BrushShape, Profile, Tile, TilePos, World, WorldMeta};

/// The ground's height at `x`: flat to x 128, a 25° slope to 256, a 70°
/// slope to 320, then a flat plateau.
fn height(x: i32) -> f32 {
    let x = x as f32;
    let (a, b) = (25f32.to_radians().tan(), 70f32.to_radians().tan());
    64.0 + a * (x - 128.0).clamp(0.0, 128.0) + b * (x - 256.0).clamp(0.0, 64.0)
}

/// Sand over that relief, four tiles east, two each way north and south.
fn map() -> (World, TerrainId) {
    let mut w = World::new(WorldMeta { seed: 5, ..WorldMeta::default() });
    let sand = w.registry.terrain_by_name("Sand").unwrap();
    for tz in -2..2 {
        for tx in 0..4 {
            let pos = TilePos::new(tx, tz);
            let mut tile = Tile::ground(64.0, sand.0, -64);
            let r = pos.rect();
            for z in r.z0..r.z1 {
                for x in r.x0..r.x1 {
                    tile.top.set(massif_core::coords::local_index(x, z), height(x));
                }
            }
            w.dims[0].ground_mut().insert(pos, tile);
        }
    }
    (w, sand)
}

fn terrain(w: &World, x: i32, z: i32) -> TerrainId {
    let tile = w.dims[0].ground().view(TilePos::containing(x, z)).unwrap();
    TerrainId(tile.terrain.get(massif_core::coords::local_index(x, z)))
}

/// Grass, gravel, stone, a third of 10° to 50° each, hard cuts.
fn three() -> Gradient {
    let mut g = Gradient::by_slope("three", &[("Grass", 4.0, None), ("Gravel", 4.0, None), ("Stone", 4.0, None)], &[Transition::hard(), Transition::hard()], 10.0, 50.0, 0.0);
    g.slope = Some(SlopeLayout { min: 10.0, max: 50.0, curve: 0.0, flat: FlatGround::FirstBand });
    g
}

fn fill(w: &mut World, g: &Gradient) -> (History, usize) {
    let sampler = g.sampler(&w.registry, w.meta.seed).unwrap();
    let mut history = History::default();
    history.begin("Gradient by slope", 0);
    let n = ops::fill_gradient_by_slope(&mut history.edit(w, 0), &sampler);
    history.commit();
    (history, n)
}

fn id(w: &World, name: &str) -> TerrainId {
    w.registry.terrain_by_name(name).unwrap()
}

#[test]
fn each_column_takes_the_band_of_its_slope() {
    let (mut w, _) = map();
    let (_, n) = fill(&mut w, &three());
    assert!(n > 0);
    // Flat → grass; 25° (three eighths of 10°–50°) → gravel; 70° → stone.
    for z in [-40, 0, 40] {
        assert_eq!(terrain(&w, 60, z), id(&w, "Grass"));
        assert_eq!(terrain(&w, 190, z), id(&w, "Gravel"));
        assert_eq!(terrain(&w, 290, z), id(&w, "Stone"));
        assert_eq!(terrain(&w, 400, z), id(&w, "Grass"), "the plateau is flat");
    }
}

#[test]
fn flat_ground_can_be_left_as_it_is_and_the_curve_moves_the_bands() {
    let (mut w, sand) = map();
    let mut g = three();
    g.slope.as_mut().unwrap().flat = FlatGround::Untouched;
    fill(&mut w, &g);
    assert_eq!(terrain(&w, 60, 0), sand);
    assert_eq!(terrain(&w, 190, 0), id(&w, "Gravel"));
    // Bent towards the gentle bands, 25° is still grass.
    let (mut w, _) = map();
    let mut g = three();
    g.slope.as_mut().unwrap().curve = -1.0;
    fill(&mut w, &g);
    assert_eq!(terrain(&w, 190, 0), id(&w, "Grass"));
    // The share of the slopes follows the curve.
    let s = SlopeLayout { curve: 0.5, ..SlopeLayout::default() };
    assert!(s.share(30.0).unwrap() > SlopeLayout::default().share(30.0).unwrap());
}

#[test]
fn above_its_highest_line_a_band_yields_to_the_next() {
    let (mut w, sand) = map();
    let mut g = three();
    // Grass only below y 100: the plateau (y ≈ 300) takes gravel.
    g.bands[0].max_height = Some(100);
    // Stone only below y 200: steep ground above it is left as it is.
    g.bands[2].max_height = Some(200);
    fill(&mut w, &g);
    assert_eq!(terrain(&w, 60, 0), id(&w, "Grass"));
    assert_eq!(terrain(&w, 400, 0), id(&w, "Gravel"));
    let steep_low = (264..320).find(|&x| height(x) < 190.0).unwrap();
    let steep_high = (264..316).find(|&x| height(x) > 210.0).unwrap();
    assert_eq!(terrain(&w, steep_low, 0), id(&w, "Stone"));
    assert_eq!(terrain(&w, steep_high, 0), sand);
    // The line is ragged, but no more than a few blocks.
    let r = w.registry.clone();
    let s = g.sampler(&r, 5).unwrap();
    for x in 0..200 {
        assert_eq!(s.terrain_at(0.0, x, 0, 96.0), Some(id(&w, "Grass")));
        assert_eq!(s.terrain_at(0.0, x, 0, 104.0), Some(id(&w, "Gravel")));
    }
}

#[test]
fn transitions_blend_between_slope_bands() {
    let (mut w, _) = map();
    let g = Gradient::by_slope("blend", &[("Grass", 4.0, None), ("Stone", 4.0, None)], &[Transition::noise(16.0, 0.9, 4.0)], 0.0, 50.0, 0.0);
    fill(&mut w, &g);
    // On the 25° slope, the middle of the transition: both terrains.
    let (grass, stone) = (id(&w, "Grass"), id(&w, "Stone"));
    let cells: Vec<TerrainId> = (-100..100).flat_map(|z| (150..240).map(move |x| (x, z))).map(|(x, z)| terrain(&w, x, z)).collect();
    let g_share = cells.iter().filter(|&&t| t == grass).count() as f32 / cells.len() as f32;
    assert!(cells.iter().all(|&t| t == grass || t == stone));
    assert!((0.2..0.8).contains(&g_share), "{g_share}");
}

#[test]
fn the_same_ground_each_time_one_undo() {
    let (mut a, sand) = map();
    let (mut b, _) = map();
    let g = massif_core::gradient::built_in().into_iter().find(|g| g.name == "Alpine").unwrap();
    let (mut history, _) = fill(&mut a, &g);
    fill(&mut b, &g);
    for z in (-256..256).step_by(7) {
        for x in (0..512).step_by(5) {
            assert_eq!(terrain(&a, x, z), terrain(&b, x, z), "({x}, {z})");
        }
    }
    assert_eq!(history.undo_count(), 1);
    history.undo(&mut a);
    assert!((0..512).step_by(9).all(|x| terrain(&a, x, 3) == sand));
}

#[test]
fn brush_selection_and_whole_map_lay_the_same_ground() {
    let g = Gradient::by_slope("blend", &[("Grass", 6.0, Some(150)), ("Gravel", 3.0, None), ("Stone", 4.0, None)], &[Transition::noise(6.0, 0.8, 5.0), Transition::blobs(5.0, 0.7, 4.0)], 10.0, 50.0, 0.0);
    let (mut whole, sand) = map();
    fill(&mut whole, &g);
    // Within a selection: the same inside, untouched outside.
    let (mut sel, _) = map();
    let rect = BlockRect::new(100, -60, 330, 60);
    sel.dims[0].selection = Some(std::sync::Arc::new(Selection::shape(&Shape::Rect(rect))));
    fill(&mut sel, &g);
    // Under the brush, in small dabs and one large one.
    let (mut small, _) = map();
    let (mut large, _) = map();
    let sampler = g.sampler(&small.registry, small.meta.seed).unwrap();
    for (w, dabs, r) in [(&mut small, (0..12).map(|k| (110.0 + k as f32 * 20.0, 0.0)).collect::<Vec<_>>(), 20.0), (&mut large, vec![(215.0, 0.0)], 130.0)] {
        let mut history = History::default();
        history.begin("Gradient", 0);
        let mut edit = history.edit(w, 0);
        let brush = Brush::symmetric(BrushShape::Square, Profile::Constant, r);
        for (k, &(x, z)) in dabs.iter().enumerate() {
            ops::paint_gradient(&mut edit, &brush, x, z, k as u64, &sampler, Layout::Slope, &mut Sides::new());
        }
        history.commit();
    }
    for z in -10..10 {
        for x in 100..330 {
            let t = terrain(&whole, x, z);
            assert_eq!(terrain(&sel, x, z), t, "selection ({x}, {z})");
            assert_eq!(terrain(&small, x, z), t, "small dabs ({x}, {z})");
            assert_eq!(terrain(&large, x, z), t, "large dab ({x}, {z})");
        }
    }
    assert_eq!(terrain(&sel, 50, 0), sand);
    assert_eq!(terrain(&sel, 200, 100), sand);
}

#[test]
fn slope_gradients_read_back_and_old_ones_have_none() {
    for g in massif_core::gradient::built_in() {
        let json = serde_json::to_string(&g).unwrap();
        assert_eq!(serde_json::from_str::<Gradient>(&json).unwrap(), g);
    }
    let old: Gradient = serde_json::from_str(r#"{"name":"x","bands":[{"terrain":"Sand","width":3}]}"#).unwrap();
    assert!(old.slope.is_none() && old.bands[0].max_height.is_none());
    let alpine = massif_core::gradient::built_in().into_iter().find(|g| g.name == "Alpine").unwrap();
    assert_eq!(alpine.bands[0].max_height, Some(150));
}
