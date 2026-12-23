//! The app joining a real Minecraft server with Massif's mod, as a user
//! does: the address typed in Work Together, the wait, the land opened, a
//! stroke written into the world, someone let in. Ignored: it needs the
//! server, and someone there to let in who comes as `app…`. Run it with
//! `MASSIF_TEST_SERVER=127.0.0.1:25565 cargo test -p massif-app a_server_joined -- --ignored`
//! (`MASSIF_SNAPSHOT_DIR`: the window is rendered at each step).

use super::tests::harness_with;
use super::*;
use crate::server_link::{Hello, ServerLink, Stage};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use std::time::{Duration, Instant};

fn until(h: &mut Harness<'_, MassifApp>, what: &str, done: impl Fn(&MassifApp) -> bool) {
    let start = Instant::now();
    while !done(h.state()) {
        assert!(start.elapsed() < Duration::from_secs(40), "timed out: {what}");
        h.step();
        std::thread::sleep(Duration::from_millis(10));
    }
    h.run_steps(4);
}

fn save(h: &mut Harness<'_, MassifApp>, name: &str) {
    if let Some(dir) = std::env::var_os("MASSIF_SNAPSHOT_DIR") {
        h.render().unwrap().save(PathBuf::from(dir).join(format!("server-{name}.png"))).unwrap();
    }
}

#[test]
#[ignore]
fn a_server_joined_is_drawn_on() {
    let Ok(address) = std::env::var("MASSIF_TEST_SERVER") else { return };
    let mut h = harness_with(ThemeChoice::Dark, 1.0);
    h.state_mut().settings.pack_author = format!("app{}", std::process::id());
    h.state_mut().settings.view_distance = 64;
    h.state_mut().team_ui.open = true;
    h.state_mut().team_ui.link = address.clone();
    h.run_steps(4);
    save(&mut h, "0-join");
    h.get_by_label("Join").click();
    until(&mut h, "the wait", |app| app.server.as_ref().is_some_and(|s| s.stage == Stage::Waiting));
    save(&mut h, "1-waiting");
    until(&mut h, "let in", |app| app.server.as_ref().is_some_and(|s| s.stage == Stage::In("editor".into())));
    until(&mut h, "the land", |app| app.linked_game().is_some());
    h.run_steps(20);
    save(&mut h, "2-land");
    // A stroke in the middle of the land.
    let area = h.state().linked_game().unwrap().request.area;
    let at = ((area[0] + area[2]) as f32 * 8.0 + 8.0, (area[1] + area[3]) as f32 * 8.0 + 8.0);
    let app = h.state_mut();
    app.tools.select(Tool::Raise);
    app.tools.brush.radius = 6.0;
    let (stroke, _) = crate::tools::begin_stroke(&mut app.doc, &app.tools, at, false, false);
    let mut stroke = stroke.expect("a stroke");
    for _ in 0..20 {
        crate::tools::continue_stroke(&mut app.doc, &app.tools, &mut stroke, at, 0.05);
    }
    crate::tools::end_stroke(&mut app.doc, stroke);
    let drawn = (app.doc.generation, app.doc.revision);
    until(&mut h, "the stroke sent", |app| app.linked_game().is_some_and(|l| !l.sending && l.sent == Some(drawn)));
    eprintln!("drawn at {at:?}");
    // Someone else knocks: the window opens, and they are let in from it.
    let mut guest = ServerLink::connect(address.replace("127.0.0.1", "localhost"), Hello { name: format!("guest{}", std::process::id()), secret: massif_core::versions::Id::random().hex().to_string(), whole: false, radius: 2 });
    until(&mut h, "the knock", |app| app.team_ui.open && app.server.as_ref().is_some_and(|s| !s.knocks.is_empty()));
    save(&mut h, "3-knock");
    h.get_by_label("Let in").click();
    let start = Instant::now();
    while guest.stage != Stage::In("editor".into()) {
        assert!(start.elapsed() < Duration::from_secs(10), "the guest is not in: {:?}", guest.stage);
        h.step();
        guest.take();
        std::thread::sleep(Duration::from_millis(10));
    }
    // The window without them, before what is clicked in it.
    until(&mut h, "no one waiting", |app| app.server.as_ref().is_some_and(|s| s.knocks.is_empty()));
    save(&mut h, "4-in");
    h.get_by_label("Leave").click();
    h.run_steps(4);
    assert!(h.state().server.is_none());
}
