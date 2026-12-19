//! The players of the linked game, live: each frame it draws, the game sends
//! where its players stand and the faces of their model as it draws them,
//! posed (turned, crouching, swimming, lying), over a socket on this
//! computer whose port it writes in the link's folder (`players.port`, see
//! the mod's `Players`). Their skins are beside it, in `skins`. The 3D views
//! draw the players with their skin, the 2D maps their head where they
//! stand, both with their name.

use egui::epaint::Vertex;
use egui::{Color32, FontId, Mesh, Painter, Pos2, Rect, TextureHandle, TextureId, pos2, vec2};
use serde::Deserialize;
use std::borrow::Cow;
use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::net::{Shutdown, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// A player as the game draws it this frame.
#[derive(Debug, Clone, Deserialize)]
pub struct Player {
    pub name: String,
    /// Its skin's file in `skins`, without `.png`.
    pub skin: String,
    /// Where they stand, in blocks.
    pub at: [f64; 3],
    /// The faces of their model, 4 corners each of x, y, z (in blocks from
    /// `at`), u, v (0 to 1 across the skin).
    pub quads: Vec<f32>,
}

/// A frame of the game: the dimension it shows, and its players there.
#[derive(Debug, Deserialize)]
struct Frame {
    dimension: String,
    players: Vec<Player>,
}

/// What the views draw this frame: the players, and their skins loaded.
pub struct Shown {
    frame: Arc<Frame>,
    skins: HashMap<String, TextureId>,
}

impl Shown {
    pub fn players(&self) -> &[Player] {
        &self.frame.players
    }
}

/// The connection's socket, to shut down with the [`Players`]; `closed` once
/// they are gone, for a connection still being made to be let go.
#[derive(Default)]
struct Socket {
    stream: Option<TcpStream>,
    closed: bool,
}

/// The socket to the game, connected while the game listens.
pub struct Players {
    dir: PathBuf,
    /// The last frame read, `None` while not connected.
    frame: Arc<Mutex<Option<Arc<Frame>>>>,
    socket: Arc<Mutex<Socket>>,
    /// Connects, then reads the frames, off the interface's thread: a closed
    /// port takes seconds to refuse on Windows.
    thread: Option<std::thread::JoinHandle<()>>,
    tried: Option<Instant>,
    /// Since when no connection could be made.
    lost: Option<Instant>,
    /// When the game wrote its port: written again, it is tried anew.
    written: Option<std::time::SystemTime>,
    skins: HashMap<String, Option<TextureHandle>>,
}

impl Players {
    pub fn new(dir: PathBuf) -> Players {
        Players { dir, frame: Arc::default(), socket: Arc::default(), thread: None, tried: None, lost: None, written: None, skins: HashMap::new() }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Connects to the game, once a second while not connected, and gives up
    /// after `give_up` without a connection, until the game writes its port
    /// again (started again).
    pub fn poll(&mut self, ctx: &egui::Context, give_up: Duration) {
        if self.frame.lock().is_ok_and(|f| f.is_some()) {
            self.lost = None;
            return;
        }
        if self.thread.as_ref().is_some_and(|t| !t.is_finished()) || self.tried.is_some_and(|t| t.elapsed() < Duration::from_secs(1)) {
            return;
        }
        self.tried = Some(Instant::now());
        let file = self.dir.join("players.port");
        let written = std::fs::metadata(&file).and_then(|m| m.modified()).ok();
        if written != self.written {
            (self.written, self.lost) = (written, None);
        }
        if self.lost.get_or_insert_with(Instant::now).elapsed() >= give_up {
            return;
        }
        let Some(port) = std::fs::read_to_string(file).ok().and_then(|p| p.trim().parse::<u16>().ok()) else { return };
        let (frame, socket, ctx) = (self.frame.clone(), self.socket.clone(), ctx.clone());
        // shortcut: a thread per attempt and connection, ended by the game closing the socket or `Drop`; fine for one game at a time.
        self.thread = std::thread::Builder::new()
            .name("game players".into())
            .spawn(move || {
                let Ok(stream) = TcpStream::connect_timeout(&(std::net::Ipv4Addr::LOCALHOST, port).into(), Duration::from_millis(200)) else { return };
                let Ok(read) = stream.try_clone() else { return };
                let _ = stream.set_nodelay(true);
                {
                    let Ok(mut socket) = socket.lock() else { return };
                    if socket.closed {
                        return;
                    }
                    socket.stream = Some(stream);
                }
                *frame.lock().unwrap() = Some(Arc::new(Frame { dimension: String::new(), players: Vec::new() }));
                for line in BufReader::new(read).lines() {
                    let Ok(line) = line else { break };
                    if let Ok(f) = serde_json::from_str::<Frame>(&line) {
                        *frame.lock().unwrap() = Some(Arc::new(f));
                        ctx.request_repaint();
                    }
                }
                *frame.lock().unwrap() = None;
                ctx.request_repaint();
            })
            .ok();
    }

    /// The players in `dimension` (the game's name of it, `overworld`, …),
    /// their skins loaded as they come; `None` when there are none.
    pub fn shown(&mut self, ctx: &egui::Context, dimension: &str) -> Option<Arc<Shown>> {
        let frame = self.frame.lock().ok()?.clone()?;
        if frame.dimension != dimension || frame.players.is_empty() {
            return None;
        }
        for p in &frame.players {
            if !self.skins.contains_key(&p.skin) {
                // shortcut: a skin that does not read is not tried again; the game writes it before the frame naming it.
                let texture = load_skin(&self.dir, &p.skin).map(|image| ctx.load_texture(format!("skin {}", p.skin), image, egui::TextureOptions::NEAREST));
                self.skins.insert(p.skin.clone(), texture);
            }
        }
        let skins = self.skins.iter().filter_map(|(k, t)| Some((k.clone(), t.as_ref()?.id()))).collect();
        Some(Arc::new(Shown { frame, skins }))
    }
}

impl Drop for Players {
    fn drop(&mut self) {
        if let Ok(mut socket) = self.socket.lock() {
            socket.closed = true;
            if let Some(s) = &socket.stream {
                let _ = s.shutdown(Shutdown::Both);
            }
        }
    }
}

/// `skins/<name>.png`, the name as the game makes it (letters, digits, `._-`).
fn load_skin(dir: &Path, name: &str) -> Option<egui::ColorImage> {
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c)) {
        return None;
    }
    let image = image::load_from_memory(&std::fs::read(dir.join("skins").join(format!("{name}.png"))).ok()?).ok()?.to_rgba8();
    Some(egui::ColorImage::from_rgba_unmultiplied([image.width() as usize, image.height() as usize], image.as_raw()))
}

type V3 = [f64; 3];

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The faces of a player's model turned to `eye`, farthest first: their
/// corners on the screen, their skin's, and their light (the game's: tops
/// lit, sides less, bottoms least). Faces with a corner behind the eyes are
/// left out.
fn faces(p: &Player, eye: V3, to_screen: &impl Fn(V3) -> Option<Pos2>) -> Vec<([Pos2; 4], [Pos2; 4], u8)> {
    let mut faces: Vec<(f64, [Pos2; 4], [Pos2; 4], u8)> = Vec::new();
    for q in p.quads.as_chunks::<20>().0 {
        let corner = |i: usize| [p.at[0] + q[i * 5] as f64, p.at[1] + q[i * 5 + 1] as f64, p.at[2] + q[i * 5 + 2] as f64];
        let w = [corner(0), corner(1), corner(2), corner(3)];
        // The game's corners go round counterclockwise seen from outside.
        let n = cross(sub(w[1], w[0]), sub(w[2], w[0]));
        let len = dot(n, n).sqrt();
        if len < 1e-12 || dot(n, sub(eye, w[0])) <= 0.0 {
            continue;
        }
        let uv = [0, 1, 2, 3].map(|i| pos2(q[i * 5 + 3], q[i * 5 + 4]));
        let (ny, nx) = (n[1] / len, n[0] / len);
        let light = ((0.8 + 0.2 * ny - 0.1 * nx.abs()) * 255.0).round() as u8;
        // The screen's triangles stretch a skin without perspective, and are
        // ordered whole: near the eyes, a face is drawn in small pieces.
        let side = dot(sub(w[1], w[0]), sub(w[1], w[0])).max(dot(sub(w[3], w[0]), sub(w[3], w[0]))).sqrt();
        let near = w.iter().map(|&c| dot(sub(c, eye), sub(c, eye))).fold(f64::MAX, f64::min).sqrt();
        let cuts = (side / near.max(0.1) * 8.0).ceil().clamp(1.0, 12.0) as usize;
        // The point, on the face and on the skin, `s` along its first side and `t` along its last.
        let at = |s: f64, t: f64| {
            let p: V3 = std::array::from_fn(|k| (w[0][k] * (1.0 - s) + w[1][k] * s) * (1.0 - t) + (w[3][k] * (1.0 - s) + w[2][k] * s) * t);
            let skin = uv[0].lerp(uv[1], s as f32).lerp(uv[3].lerp(uv[2], s as f32), t as f32);
            (p, skin)
        };
        for i in 0..cuts * cuts {
            let (x, y) = ((i % cuts) as f64, (i / cuts) as f64);
            let n = cuts as f64;
            let piece = [at(x / n, y / n), at((x + 1.0) / n, y / n), at((x + 1.0) / n, (y + 1.0) / n), at(x / n, (y + 1.0) / n)];
            let [Some(a), Some(b), Some(c), Some(d)] = piece.map(|(p, _)| to_screen(p)) else { continue };
            let middle: V3 = std::array::from_fn(|k| (piece[0].0[k] + piece[2].0[k]) / 2.0);
            let d2 = dot(sub(middle, eye), sub(middle, eye));
            faces.push((d2, [a, b, c, d], piece.map(|(_, skin)| skin), light));
        }
    }
    faces.sort_by(|a, b| b.0.total_cmp(&a.0));
    faces.into_iter().map(|(_, s, uv, light)| (s, uv, light)).collect()
}

/// Beyond this many blocks from the eyes, a player's name gives way to a
/// half-seen head; near the pointer, the head comes back whole and the name
/// with it.
const FAR_NAME: f64 = 32.0;
const HEAD_SIDE: f32 = 16.0;

/// Draws the players over a 3D view whose eyes are at `eye`, `to_screen`
/// placing a point in blocks on the screen (`None` behind the eyes): their
/// model with its skin, farthest player first, and over them, near, their
/// name; far, a dim head that `pointer` (in screen space) brings back
/// whole, name included.
// shortcut: drawn over the land, seen through hills too; a depth test against the 3D view if that misleads.
pub fn draw_3d(painter: &Painter, shown: &Shown, eye: V3, pointer: Option<Pos2>, to_screen: impl Fn(V3) -> Option<Pos2>) {
    let mut players: Vec<&Player> = shown.players().iter().collect();
    players.sort_by(|a, b| dot(sub(b.at, eye), sub(b.at, eye)).total_cmp(&dot(sub(a.at, eye), sub(a.at, eye))));
    for p in players {
        let skin = shown.skins.get(&p.skin).copied();
        let mut mesh = Mesh::with_texture(skin.unwrap_or_default());
        for (s, uv, light) in faces(p, eye, &to_screen) {
            let i = mesh.vertices.len() as u32;
            for k in 0..4 {
                // Without its skin yet, the model in grey.
                let uv = if skin.is_some() { uv[k] } else { egui::epaint::WHITE_UV };
                mesh.vertices.push(Vertex { pos: s[k], uv, color: Color32::from_gray(if skin.is_some() { light } else { light / 2 }) });
            }
            mesh.indices.extend_from_slice(&[i, i + 1, i + 2, i, i + 2, i + 3]);
        }
        painter.add(mesh);
        let Some(at) = to_screen([p.at[0], p.at[1] + 2.2, p.at[2]]) else { continue };
        let name = short_name(&p.name);
        if dot(sub(p.at, eye), sub(p.at, eye)) <= FAR_NAME * FAR_NAME {
            name_tag(painter, &name, at);
            continue;
        }
        let badge = Rect::from_center_size(at, vec2(HEAD_SIDE, HEAD_SIDE));
        let hovered = pointer.is_some_and(|p| badge.contains(p));
        head(painter, skin, badge, if hovered { 255 } else { 120 });
        if hovered {
            name_tag(painter, &name, at + vec2(0.0, HEAD_SIDE));
        }
    }
}

/// Draws the players over a 2D map, `to_screen` placing block coordinates
/// `(x, z)` on it: their face where they stand, their name under it.
pub fn draw_heads(painter: &Painter, shown: &Shown, to_screen: impl Fn(f64, f64) -> Pos2) {
    const SIDE: f32 = 18.0;
    for p in shown.players() {
        let at = to_screen(p.at[0], p.at[2]);
        let face = Rect::from_center_size(at, vec2(SIDE, SIDE));
        painter.rect_filled(face.expand(1.5), crate::theme::MIN_RADIUS / 2, Color32::from_black_alpha(160));
        head(painter, shown.skins.get(&p.skin).copied(), face, 255);
        name_tag(painter, &short_name(&p.name), at + vec2(0.0, SIDE / 2.0 + 10.0));
    }
}

/// A player's face, then its hat over it, tinted by `alpha` (255 whole, less
/// half-seen); grey, at `alpha`, without a skin yet.
fn head(painter: &Painter, skin: Option<TextureId>, rect: Rect, alpha: u8) {
    match skin {
        Some(id) => {
            let px = |x: f32, y: f32| Rect::from_min_size(pos2(x / 64.0, y / 64.0), vec2(8.0 / 64.0, 8.0 / 64.0));
            let tint = Color32::from_white_alpha(alpha);
            painter.image(id, rect, px(8.0, 8.0), tint);
            painter.image(id, rect, px(40.0, 8.0), tint);
        }
        None => {
            painter.rect_filled(rect, 0, Color32::from_gray(128).gamma_multiply(alpha as f32 / 255.0));
        }
    }
}

/// `name`, up to 14 letters, then `…`: short enough not to crowd the screen,
/// long enough to still tell players apart.
fn short_name(name: &str) -> Cow<'_, str> {
    if name.chars().count() <= 14 { Cow::Borrowed(name) } else { Cow::Owned(format!("{}…", name.chars().take(13).collect::<String>())) }
}

/// A name on a dark tag, centred on `at`, as the game shows it.
fn name_tag(painter: &Painter, name: &str, at: Pos2) {
    let galley = painter.layout_no_wrap(name.to_owned(), FontId::proportional(12.0), Color32::WHITE);
    let tag = Rect::from_center_size(at, galley.size() + vec2(8.0, 2.0));
    painter.rect_filled(tag, crate::theme::MIN_RADIUS / 2, Color32::from_black_alpha(140));
    painter.galley(tag.min + vec2(4.0, 1.0), galley, Color32::WHITE);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_short_enough_for_the_screen() {
        assert_eq!(short_name("Steve"), "Steve");
        let long = short_name("AVeryLongPlayerNameIndeed");
        assert_eq!(long.chars().count(), 14, "13 letters and the ellipsis: {long}");
        assert!(long.ends_with('…'));
    }

    #[test]
    fn frames_come_live_and_faces_turned_away_are_left_out() {
        let dir = std::env::temp_dir().join(format!("massif-players-test-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("skins")).unwrap();
        image::RgbaImage::from_pixel(64, 64, image::Rgba([200, 100, 50, 255])).save(dir.join("skins").join("steve.png")).unwrap();
        let game = std::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0)).unwrap();
        std::fs::write(dir.join("players.port"), game.local_addr().unwrap().port().to_string()).unwrap();
        let ctx = egui::Context::default();
        let mut players = Players::new(dir.clone());
        // Given up: no connection is tried.
        game.set_nonblocking(true).unwrap();
        players.poll(&ctx, Duration::ZERO);
        assert!(players.thread.is_none() && game.accept().is_err());
        game.set_nonblocking(false).unwrap();
        players.tried = None;
        players.poll(&ctx, Duration::from_secs(60));
        let (mut socket, _) = game.accept().unwrap();
        // A face of a block at the player's feet, its corners counterclockwise seen from above.
        let up = "0,1,0,0,0, 0,1,1,0,1, 1,1,1,1,1, 1,1,0,1,0";
        use std::io::Write;
        writeln!(socket, r#"{{"dimension":"overworld","players":[{{"id":"x","name":"Steve","skin":"steve","at":[10,64,20],"quads":[{up}]}}]}}"#).unwrap();
        let start = Instant::now();
        let shown = loop {
            if let Some(shown) = players.shown(&ctx, "overworld") {
                break shown;
            }
            assert!(start.elapsed() < Duration::from_secs(5), "no frame came");
            std::thread::sleep(Duration::from_millis(10));
        };
        assert!(players.shown(&ctx, "the_nether").is_none());
        let p = &shown.players()[0];
        assert_eq!((p.name.as_str(), p.at), ("Steve", [10.0, 64.0, 20.0]));
        assert!(shown.skins.contains_key("steve"));
        let flat = |v: V3| Some(pos2(v[0] as f32, v[2] as f32));
        // Seen from above it shows, lit full; from below it does not.
        let above = faces(p, [10.5, 100.0, 20.5], &flat);
        assert_eq!((above.len(), above[0].2), (1, 255));
        assert!(faces(p, [10.5, 0.0, 20.5], &flat).is_empty());
        assert_eq!(faces(p, [10.5, 65.5, 20.5], &flat).len(), 100, "near, a face is cut into pieces");
        // The game gone: no players.
        drop(socket);
        drop(game);
        let start = Instant::now();
        while players.shown(&ctx, "overworld").is_some() {
            assert!(start.elapsed() < Duration::from_secs(5), "the players stayed after the game left");
            std::thread::sleep(Duration::from_millis(10));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A player as the game sent them (a frame of the mod's client test,
    /// standing), drawn as a 3D view would from the front, the side, the
    /// back and above, and their head as on a map, for the eye
    /// (MASSIF_SNAPSHOT_DIR). The skin is a pattern: the face pale with dark
    /// eyes, the rest of the head brown, the body green, the arms yellow,
    /// the legs blue, a red band round the hat.
    #[test]
    fn a_player_drawn() {
        let Some(out) = std::env::var_os("MASSIF_SNAPSHOT_DIR").map(PathBuf::from) else { return };
        let frame: Frame = serde_json::from_str(include_str!("testdata/player-frame.json")).unwrap();
        let mut skin = image::RgbaImage::new(64, 64);
        let mut fill = |x0: u32, y0: u32, x1: u32, y1: u32, c: [u8; 4]| (x0..x1).for_each(|x| (y0..y1).for_each(|y| skin.put_pixel(x, y, image::Rgba(c))));
        fill(0, 0, 32, 16, [110, 70, 40, 255]);
        fill(8, 8, 16, 16, [230, 190, 150, 255]);
        fill(9, 12, 11, 13, [30, 30, 80, 255]);
        fill(13, 12, 15, 13, [30, 30, 80, 255]);
        fill(32, 9, 64, 10, [200, 30, 30, 255]);
        fill(16, 16, 40, 32, [60, 150, 60, 255]);
        fill(40, 16, 56, 32, [220, 200, 60, 255]);
        fill(32, 48, 48, 64, [220, 200, 60, 255]);
        fill(0, 16, 16, 32, [50, 70, 170, 255]);
        fill(16, 48, 32, 64, [50, 70, 170, 255]);
        let skin = egui::ColorImage::from_rgba_unmultiplied([64, 64], skin.as_raw());
        let frame = Arc::new(frame);
        let mut texture: Option<TextureHandle> = None;
        let mut h = egui_kittest::Harness::builder().with_size(vec2(1000.0, 300.0)).wgpu().build_ui(move |ui| {
            let id = texture.get_or_insert_with(|| ui.ctx().load_texture("skin", skin.clone(), egui::TextureOptions::NEAREST)).id();
            let shown = Shown { frame: frame.clone(), skins: HashMap::from([(frame.players[0].skin.clone(), id)]) };
            let p = &frame.players[0];
            let painter = ui.painter();
            painter.rect_filled(ui.max_rect(), 0, Color32::from_rgb(120, 160, 220));
            for (k, yaw) in [0.0, std::f32::consts::FRAC_PI_2, std::f32::consts::PI, -0.8].into_iter().enumerate() {
                let rect = Rect::from_min_size(pos2(k as f32 * 200.0, 0.0), vec2(200.0, 300.0));
                let pitch = if k == 3 { 0.9 } else { 0.1 };
                let camera = crate::view3d::Camera { target: [p.at[0], p.at[1] + 0.9, p.at[2]], yaw, pitch, distance: 3.5 };
                let origin = (camera.target[0].floor() as i32, camera.target[2].floor() as i32);
                let g = camera.globals(origin, rect.width() / rect.height(), 512.0, crate::view3d::Sky::flat([0; 3]), 300);
                let m = glam::Mat4::from_cols_array_2d(&g.view_proj);
                draw_3d(&ui.painter_at(rect), &shown, camera.eye(), None, |q| {
                    let v = m * glam::Vec4::new((q[0] - origin.0 as f64) as f32, q[1] as f32, (q[2] - origin.1 as f64) as f32, 1.0);
                    (v.w > 0.1).then(|| pos2(rect.center().x + v.x / v.w * rect.width() * 0.5, rect.center().y - v.y / v.w * rect.height() * 0.5))
                });
            }
            draw_heads(&ui.painter_at(Rect::from_min_size(pos2(800.0, 0.0), vec2(200.0, 300.0))), &shown, |x, z| pos2(900.0 + (x - p.at[0]) as f32, 150.0 + (z - p.at[2]) as f32));
        });
        h.run_steps(2);
        h.render().unwrap().save(out.join("game-player.png")).unwrap();
    }
}
