//! Maps wider than 65,536 blocks (Settings ▸ Experimental ▸ Larger maps):
//! a sparse map with tiles only at its corners and middle, as wide as
//! the largest a new map may be, goes through the app as a real one does
//! (shown in the map and 3D views, saved, opened, exported in part)
//! without a fault and without memory that grows with its width.

use crate::app::MassifApp;
use massif_core::world::{World, WorldMeta};
use massif_core::{TILE_SIZE, Tile, TilePos};

/// A map `side` blocks a side, centred on the origin as a new map is,
/// with only its four corner tiles and the middle one.
fn sparse(side: i32) -> World {
    let mut world = World::new(WorldMeta { name: "Sparse".into(), ..Default::default() });
    let half = side / TILE_SIZE / 2;
    let ground = world.dims[0].ground_mut();
    for pos in [TilePos::new(-half, -half), TilePos::new(half - 1, -half), TilePos::new(-half, half - 1), TilePos::new(half - 1, half - 1), TilePos::new(0, 0)] {
        ground.insert(pos, Tile::ground(70.0, 0, 62));
    }
    world
}

#[test]
fn a_map_wider_than_the_old_limit_goes_through_the_app() {
    // MASSIF_BIG_SIDE=<blocks>: another width, to compare what it costs.
    let side = std::env::var("MASSIF_BIG_SIDE").ok().and_then(|v| v.parse().ok()).unwrap_or(*crate::home::LARGE_MAP_SIDES.end());
    let world = sparse(side);
    let (lo, hi) = world.dims[0].bounds().unwrap();
    assert_eq!((hi.x - lo.x + 1) * TILE_SIZE, side);
    let before = crate::memory_tests::resident();
    let mut h = egui_kittest::Harness::builder()
        .with_size(egui::vec2(1200.0, 800.0))
        .with_accessibility_check(false)
        .wgpu()
        .build_eframe(move |cc| {
            crate::theme::install(&cc.egui_ctx);
            MassifApp::for_tests(world)
        });
    for _ in 0..20 {
        h.run_steps(5);
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    let shown = crate::memory_tests::resident();
    println!("shown: {:.0} MB more ({:.0} MB at most)", shown.0 - before.0, shown.1);

    let dir = std::env::temp_dir().join(format!("massif-big-map-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let snapshot = h.state_mut().doc_for_tests().world.snapshot();
    massif_format::save(&snapshot, &dir.join("big.massif")).unwrap();
    let opened = massif_format::load(&dir.join("big.massif")).unwrap();
    assert_eq!(opened.dims[0].bounds(), Some((lo, hi)));
    assert_eq!(opened.dims[0].ground().len(), 5);

    // The far corner exported, in its region of the game's files.
    let options = massif_anvil::ExportOptions { area: Some((hi, hi)), overwrite: true, ..Default::default() };
    let stats = massif_anvil::export(&snapshot, &dir.join("export"), &options, &massif_anvil::Progress::default()).unwrap();
    assert!(stats.bytes > 0);
    let region = format!("r.{}.{}.mca", (hi.x * TILE_SIZE).div_euclid(512), (hi.z * TILE_SIZE).div_euclid(512));
    assert!(dir.join("export").join("region").join(&region).exists(), "{region}");
    let _ = std::fs::remove_dir_all(&dir);
    let after = crate::memory_tests::resident();
    println!("saved, opened and exported: {:.0} MB more than before it was shown", after.0 - before.0);
}

/// A stroke of Raise / Lower 10,000 blocks in radius over a map wider than
/// it, going far faster than the usual 120 blocks a second: the time it
/// takes and the memory it reaches.
/// `MASSIF_BIG_BRUSH=<tiles a side> cargo test --release -p massif-app a_huge_brush -- --nocapture`
#[test]
fn a_huge_brush_stroke_ends() {
    let Some(tiles) = std::env::var("MASSIF_BIG_BRUSH").ok().and_then(|v| v.parse::<i32>().ok()) else {
        return;
    };
    let t = std::time::Instant::now();
    let world = massif_core::generate::generate(&massif_core::generate::GenParams { tiles_x: tiles, tiles_z: tiles, ..Default::default() });
    println!("{tiles} × {tiles} tiles made in {:.1} s", t.elapsed().as_secs_f64());
    let mut app = MassifApp::for_tests(world);
    let mut tools = app.tools_for_tests().clone();
    tools.tool = crate::tools::Tool::Raise;
    tools.brush.radius = crate::tools::LARGE_MAX_RADIUS;
    tools.raise_speed = crate::tools::LARGE_MAX_RAISE_SPEED;
    let doc = app.doc_for_tests();
    let before = crate::memory_tests::resident();
    let cpu = cpu_seconds();
    let t = std::time::Instant::now();
    let (Some(mut stroke), _) = crate::tools::begin_stroke(doc, &tools, (0.0, 0.0), false, false) else { panic!("no stroke") };
    println!("first dab: {:.2} s", t.elapsed().as_secs_f64());
    for s in 1..=10 {
        let at = std::time::Instant::now();
        crate::tools::continue_stroke(doc, &tools, &mut stroke, (500.0 * s as f32, 0.0), 1.0 / 60.0);
        println!("move {s}: {:.2} s", at.elapsed().as_secs_f64());
    }
    crate::tools::end_stroke(doc, stroke);
    doc.commit();
    let after = crate::memory_tests::resident();
    println!(
        "a stroke of 11 moves, radius 10,000: {:.1} s ({:.1} s of processor), {:.0} MB more, {:.0} MB at most",
        t.elapsed().as_secs_f64(),
        cpu_seconds() - cpu,
        after.0 - before.0,
        after.1
    );
}

/// The processor time the process took so far, in seconds.
#[cfg(not(unix))]
pub(crate) fn cpu_seconds() -> f64 {
    0.0
}

/// The processor time the process took so far, in seconds.
#[cfg(unix)]
pub(crate) fn cpu_seconds() -> f64 {
    let mut usage = std::mem::MaybeUninit::<libc::rusage>::uninit();
    // SAFETY: getrusage fills the struct it is given.
    let usage = unsafe {
        libc::getrusage(libc::RUSAGE_SELF, usage.as_mut_ptr());
        usage.assume_init()
    };
    let s = |t: libc::timeval| t.tv_sec as f64 + t.tv_usec as f64 / 1e6;
    s(usage.ru_utime) + s(usage.ru_stime)
}
