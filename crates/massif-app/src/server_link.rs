//! Joining a Minecraft server that runs Massif's mod straight from Massif,
//! through the server's own port: no game runs beside it. The server
//! answers as a player's game does (see `game_link`): this module keeps a
//! folder that mirrors the one the server keeps for this Massif, so that the
//! link with the game works on it unchanged. What the server writes there
//! (the land, as a world of its own, the request, `standing.json`,
//! `peers.json`, the others' live changes) comes into the folder here; what
//! Massif writes (its exports, `view.json`, its live changes, a Cancel) goes
//! to the server.
//!
//! Who one is: the first time, the server asks the player one names (the
//! name in Work Together) to confirm it in their chat; it then knows this
//! Massif by its public key. The secret (`Settings::server_key`) never leaves
//! this computer: the server gives a new challenge each time, signed here
//! (Ed25519), with a key of its own for each server's address, so that a
//! server cannot pass for this Massif on another. An operator gets in at
//! once; anyone else waits until an operator or an editor lets them in.
//!
//! On the wire, after [`MAGIC`] each way, frames as `team`'s: JSON, a file
//! (its path, a `u16` length first, then its bytes) or a file removed.

use crate::team::{read_frame, write_frame};
use ring::signature::{Ed25519KeyPair, KeyPair};
use serde_json::{Value, json};
use std::collections::HashSet;
use std::io::{BufReader, BufWriter, Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, SystemTime};

/// What each side says first: no Minecraft packet starts so.
pub const MAGIC: &[u8; 7] = b"MASSIF\x01";
/// A Minecraft server's port, when none is typed.
pub const MINECRAFT_PORT: u16 = 25565;
const JSON: u8 = 0;
const FILE: u8 = 1;
const DELETE: u8 = 2;

/// A frame: its kind and payload.
type Frame = (u8, Vec<u8>);

/// Where one is with the server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stage {
    Connecting,
    /// The player named is asked in the game to confirm this Massif is theirs.
    Confirm,
    /// Waiting for an operator or an editor to let one in.
    Waiting,
    /// In, as the server's role: `owner` (an operator), `editor` or `viewer`.
    In(String),
}

/// Someone waiting to get in, for those who may let them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Knock {
    pub id: u32,
    pub name: String,
    /// The player they name confirmed it is them.
    pub confirmed: bool,
}

pub enum Event {
    /// No Massif's mod answered there: perhaps a Massif hosting instead.
    NotServer,
    Stage(Stage),
    Knocks(Vec<Knock>),
    Say(String),
    /// The land came: the request to open (the first), or a new one.
    Request(PathBuf),
    Closed(String),
}

/// What one says to the server first.
pub struct Hello {
    pub name: String,
    /// This Massif's secret: never sent.
    pub secret: String,
    /// All the world's land, or ([`Hello::radius`]) the chunks around.
    pub whole: bool,
    pub radius: u32,
}

pub struct ServerLink {
    pub address: String,
    pub stage: Stage,
    pub knocks: Vec<Knock>,
    events: Receiver<Event>,
    out: Sender<Frame>,
    stop: Arc<AtomicBool>,
}

/// The folder kept for a server: one of its own each, under the system's temporary folder.
pub fn folder(address: &str) -> PathBuf {
    let name: String = address.chars().map(|c| if c.is_ascii_alphanumeric() || c == '.' || c == '-' { c } else { '_' }).collect();
    std::env::temp_dir().join("massif-servers").join(name)
}

/// A file's path in the folder as the other side names it: relative, with
/// `/`, never out of it.
fn inside(dir: &Path, path: &str) -> Option<PathBuf> {
    let ok = !path.is_empty() && !path.starts_with('/') && !path.contains('\\') && !path.contains(':') && path.split('/').all(|p| !p.is_empty() && p != "." && p != "..");
    ok.then(|| dir.join(path))
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// This Massif's public key for `address`, and `challenge` signed with it.
fn prove(secret: &str, address: &str, challenge: &str) -> (String, String) {
    let seed = ring::digest::digest(&ring::digest::SHA256, format!("massif-server-key:{secret}:{}", address.to_ascii_lowercase()).as_bytes());
    let pair = Ed25519KeyPair::from_seed_unchecked(seed.as_ref()).expect("a seed of 32 bytes");
    (hex(pair.public_key().as_ref()), hex(pair.sign(format!("massif-server:{challenge}").as_bytes()).as_ref()))
}

fn file_frame(path: &str, data: &[u8]) -> Frame {
    let mut p = (path.len() as u16).to_le_bytes().to_vec();
    p.extend_from_slice(path.as_bytes());
    p.extend_from_slice(data);
    (FILE, p)
}

/// Writes a file at once: a reader sees the old or the new, never a part.
fn write_whole(file: &Path, data: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent)?;
    }
    massif_core::atomic::write(file, data, false)
}

impl ServerLink {
    /// Connects to `address` (`host:port`) and says hello; [`Event::NotServer`]
    /// if no Massif's mod answers there.
    pub fn connect(address: String, hello: Hello) -> ServerLink {
        let dir = folder(&address);
        let (events_tx, events) = channel();
        let (out, out_rx) = channel::<Frame>();
        let stop = Arc::new(AtomicBool::new(false));
        let (a, d, s) = (address.clone(), dir.clone(), stop.clone());
        let (tx, o) = (events_tx.clone(), out.clone());
        std::thread::Builder::new()
            .name("massif server link".into())
            .spawn(move || {
                let reason = run(&a, &d, hello, &tx, (o, out_rx), &s);
                if !s.load(Ordering::Relaxed) {
                    let _ = tx.send(reason);
                }
            })
            .expect("a thread");
        ServerLink { address, stage: Stage::Connecting, knocks: Vec::new(), events, out, stop }
    }

    /// What happened since, the stage and the knocks kept up to date.
    pub fn take(&mut self) -> Vec<Event> {
        let events: Vec<Event> = self.events.try_iter().collect();
        for e in &events {
            match e {
                Event::Stage(s) => self.stage = s.clone(),
                Event::Knocks(k) => self.knocks = k.clone(),
                _ => {}
            }
        }
        events
    }

    /// Lets someone waiting in, as an editor or a viewer, or not (none).
    pub fn answer(&mut self, id: u32, viewer: Option<bool>) {
        let role = viewer.map(|v| if v { "viewer" } else { "editor" });
        let _ = self.out.send((JSON, json!({"t": "answer", "id": id, "role": role}).to_string().into_bytes()));
        self.knocks.retain(|k| k.id != id);
    }
}

impl Drop for ServerLink {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let _ = self.out.send((u8::MAX, Vec::new()));
    }
}

/// The connection, until it ends: what ended it.
fn run(address: &str, dir: &Path, hello: Hello, tx: &Sender<Event>, (out, out_rx): (Sender<Frame>, Receiver<Frame>), stop: &Arc<AtomicBool>) -> Event {
    let Some(addr) = address.to_socket_addrs().ok().and_then(|mut a| a.next()) else { return Event::NotServer };
    let Ok(stream) = TcpStream::connect_timeout(&addr, Duration::from_secs(6)) else { return Event::NotServer };
    let _ = stream.set_nodelay(true);
    let mut answer = [0u8; 7];
    let greeted = stream.set_read_timeout(Some(Duration::from_secs(5))).is_ok() && (&stream).write_all(MAGIC).is_ok() && (&stream).read_exact(&mut answer).is_ok() && &answer == MAGIC;
    if !greeted {
        return Event::NotServer;
    }
    let _ = stream.set_read_timeout(None);
    let _ = std::fs::remove_dir_all(dir);
    if let Err(e) = std::fs::create_dir_all(dir) {
        return Event::Closed(e.to_string());
    }
    let Ok(writing) = stream.try_clone() else { return Event::Closed(tr!("The connection to the server was lost").into()) };
    writer(writing, out_rx);
    {
        let (dir, out, stop) = (dir.to_path_buf(), out.clone(), stop.clone());
        std::thread::Builder::new().name("massif server uploads".into()).spawn(move || uploads(&dir, &out, &stop)).expect("a thread");
    }
    let mut r = BufReader::new(&stream);
    loop {
        let (kind, payload) = match read_frame(&mut r, u32::MAX as usize) {
            Ok(f) => f,
            Err(_) => return Event::Closed(tr!("The connection to the server was lost").into()),
        };
        match kind {
            JSON => {
                let Ok(v) = serde_json::from_slice::<Value>(&payload) else { continue };
                let text = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default().to_string();
                let event = match text("t").as_str() {
                    "prove" => {
                        let (key, proof) = prove(&hello.secret, address, &text("challenge"));
                        let hello = json!({"t": "hello", "name": hello.name, "key": key, "proof": proof, "whole": hello.whole, "radius": hello.radius});
                        let _ = out.send((JSON, hello.to_string().into_bytes()));
                        continue;
                    }
                    "wait" if text("why") == "confirm" => Event::Stage(Stage::Confirm),
                    "wait" => Event::Stage(Stage::Waiting),
                    "in" => Event::Stage(Stage::In(text("role"))),
                    "say" => Event::Say(text("text")),
                    "bye" => {
                        stop.store(true, Ordering::Relaxed);
                        return Event::Closed(text("reason"));
                    }
                    "knocks" => Event::Knocks(
                        v.get("list")
                            .and_then(Value::as_array)
                            .into_iter()
                            .flatten()
                            .filter_map(|k| Some(Knock { id: k.get("id")?.as_u64()? as u32, name: k.get("name")?.as_str()?.to_string(), confirmed: k.get("confirmed").and_then(Value::as_bool).unwrap_or(false) }))
                            .collect(),
                    ),
                    _ => continue,
                };
                let _ = tx.send(event);
            }
            FILE if payload.len() >= 2 => {
                let n = u16::from_le_bytes([payload[0], payload[1]]) as usize;
                let Some(path) = payload.get(2..2 + n).and_then(|p| std::str::from_utf8(p).ok()) else { continue };
                let Some(file) = inside(dir, path) else { continue };
                let data = &payload[2 + n..];
                if path == "request.massiflink" {
                    match request(dir, data) {
                        Ok(json) if write_whole(&file, &json).is_ok() => {
                            let _ = tx.send(Event::Request(file));
                        }
                        _ => {}
                    }
                } else {
                    // shortcut: a file that cannot be written here (a full disk) is left out unsaid; the link then shows what it lacks.
                    let _ = write_whole(&file, data);
                }
            }
            DELETE => {
                if let Some(file) = std::str::from_utf8(&payload).ok().and_then(|p| inside(dir, p)) {
                    let _ = std::fs::remove_file(file);
                }
            }
            _ => {}
        }
    }
}

/// The request as the server wrote it, its world (named by its folder)
/// here; the folders of the requests before removed, as the game does.
fn request(dir: &Path, data: &[u8]) -> Result<Vec<u8>, String> {
    let mut v: Value = serde_json::from_slice(data).map_err(|e| e.to_string())?;
    let world = v.get("world").and_then(Value::as_str).and_then(|w| inside(dir, w)).ok_or("no world")?;
    let keep = world.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if ["world-", "sent-", "base-"].iter().any(|p| name.starts_with(p)) && name != keep {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
    let _ = std::fs::remove_file(dir.join("sent.json"));
    v["world"] = Value::String(world.to_string_lossy().into_owned());
    serde_json::to_vec_pretty(&v).map_err(|e| e.to_string())
}

/// The writing end: frames written in order on a thread of its own, until
/// told to stop (kind `u8::MAX`), which ends the connection.
fn writer(stream: TcpStream, rx: Receiver<Frame>) {
    std::thread::Builder::new()
        .name("massif server writer".into())
        .spawn(move || {
            let mut w = BufWriter::new(&stream);
            for (kind, payload) in rx {
                if kind == u8::MAX || write_frame(&mut w, kind, &payload).is_err() {
                    break;
                }
            }
            let _ = stream.shutdown(std::net::Shutdown::Both);
        })
        .expect("a thread");
}

fn modified(path: &Path) -> Option<SystemTime> {
    std::fs::metadata(path).and_then(|m| m.modified()).ok()
}

/// What Massif writes into the folder, sent to the server as it comes:
/// where it looks, its live changes, a Cancel, and each export once whole
/// (its `send.json` written), in order, then `sent.json`.
fn uploads(dir: &Path, out: &Sender<Frame>, stop: &AtomicBool) {
    let mut view = None;
    let mut sent = None;
    let mut done: HashSet<String> = HashSet::new();
    let send = |path: &str, data: Vec<u8>| out.send(file_frame(path, &data)).is_ok();
    while !stop.load(Ordering::Relaxed) {
        std::thread::sleep(Duration::from_millis(100));
        let at = modified(&dir.join("view.json"));
        if at.is_some() && at != view {
            view = at;
            if let Ok(data) = std::fs::read(dir.join("view.json"))
                && !send("view.json", data)
            {
                return;
            }
        }
        let mut live: Vec<(u64, PathBuf)> = std::fs::read_dir(dir.join("live-out"))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let p = e.path();
                (p.extension()? == "mdlt").then_some(())?;
                Some((p.file_stem()?.to_str()?.parse().ok()?, p))
            })
            .collect();
        live.sort_unstable();
        for (seq, p) in live {
            if let Ok(data) = std::fs::read(&p) {
                let _ = std::fs::remove_file(&p);
                if !send(&format!("live-out/{seq}.mdlt"), data) {
                    return;
                }
            }
        }
        if let Ok(data) = std::fs::read(dir.join("cancel.json")) {
            let _ = std::fs::remove_file(dir.join("cancel.json"));
            send("cancel.json", data);
        }
        // Massif's map sends no player anywhere here: no game.
        let _ = std::fs::remove_file(dir.join("teleport.json"));
        let at = modified(&dir.join("sent.json"));
        if at.is_none() || at == sent {
            continue;
        }
        sent = at;
        let mut sends: Vec<(u64, u64, String)> = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                let (seq, n) = name.strip_prefix("sent-")?.split_once('-')?;
                (e.path().join("send.json").is_file() && !done.contains(&name)).then_some(())?;
                Some((seq.parse().ok()?, n.parse().ok()?, name))
            })
            .collect();
        sends.sort_unstable();
        for (_, _, name) in sends {
            let told: Value = std::fs::read(dir.join(&name).join("send.json")).ok().and_then(|d| serde_json::from_slice(&d).ok()).unwrap_or_default();
            let base = told.get("base").and_then(Value::as_str).and_then(|b| Path::new(b).file_name()).map(|b| b.to_string_lossy().into_owned());
            for folder in base.iter().chain(std::iter::once(&name)) {
                let root = dir.join(folder);
                let mut files = Vec::new();
                walk(&root, &mut files);
                // Its send.json last: the server takes the send once it is there.
                files.sort_by_key(|f| f.file_name().is_some_and(|n| n == "send.json"));
                for f in files {
                    let Ok(rel) = f.strip_prefix(dir) else { continue };
                    let rel = rel.to_string_lossy().replace('\\', "/");
                    if let Ok(data) = std::fs::read(&f)
                        && !send(&rel, data)
                    {
                        return;
                    }
                }
            }
            done.insert(name);
        }
        if let Ok(data) = std::fs::read(dir.join("sent.json"))
            && !send("sent.json", data)
        {
            return;
        }
    }
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, out);
        } else {
            out.push(p);
        }
    }
}

/// The address to try a Minecraft server at: as typed, with Minecraft's
/// port when none is.
pub fn address(typed: &str) -> Option<String> {
    let invite = crate::team::Invite::read(typed)?;
    if !invite.key.is_empty() {
        return None;
    }
    let t = typed.trim();
    let has_port = if let Some(rest) = t.strip_prefix('[') { rest.contains("]:") } else { t.matches(':').count() == 1 };
    Some(if has_port { t.to_string() } else if t.contains(':') { format!("[{t}]:{MINECRAFT_PORT}") } else { format!("{t}:{MINECRAFT_PORT}") })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_stay_in_the_folder() {
        let dir = Path::new("/tmp/x");
        assert_eq!(inside(dir, "world-1/region/r.0.0.mca"), Some(dir.join("world-1/region/r.0.0.mca")));
        for bad in ["", "/etc/passwd", "../x", "a/../../x", "a\\b", "C:/x", "a//b"] {
            assert_eq!(inside(dir, bad), None, "{bad}");
        }
    }

    #[test]
    fn a_typed_server_gets_minecraft_s_port() {
        assert_eq!(address("play.example.org").as_deref(), Some("play.example.org:25565"));
        assert_eq!(address("e-fal-9.folium.host:25173").as_deref(), Some("e-fal-9.folium.host:25173"));
        assert_eq!(address("massif://join/1.2.3.4:47150/0123456789abcdef0123456789abcdef"), None);
    }

    #[test]
    fn a_challenge_is_signed_with_a_key_of_its_own_for_each_server() {
        let (key, proof) = prove("secret", "play.example.org:25565", "c1");
        let bytes = |h: &str| (0..h.len()).step_by(2).map(|i| u8::from_str_radix(&h[i..i + 2], 16).unwrap()).collect::<Vec<u8>>();
        let public = ring::signature::UnparsedPublicKey::new(&ring::signature::ED25519, bytes(&key));
        assert!(public.verify(b"massif-server:c1", &bytes(&proof)).is_ok());
        assert!(public.verify(b"massif-server:c2", &bytes(&proof)).is_err(), "a proof answers one challenge");
        assert_eq!(prove("secret", "PLAY.example.org:25565", "c1").0, key);
        assert_ne!(prove("secret", "other.example.org:25565", "c1").0, key);
    }

    /// A stand-in for the server's mod: greets, takes the hello, lets in,
    /// sends a request and a file, and reads an export back.
    #[test]
    fn a_server_lets_in_and_its_land_and_one_s_exports_cross() {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let server = std::thread::spawn(move || {
            let (s, _) = listener.accept().unwrap();
            let mut r = BufReader::new(s.try_clone().unwrap());
            let mut w = s;
            let mut magic = [0; 7];
            r.read_exact(&mut magic).unwrap();
            assert_eq!(&magic, MAGIC);
            w.write_all(MAGIC).unwrap();
            write_frame(&mut w, JSON, br#"{"t":"prove","challenge":"c1"}"#).unwrap();
            let (kind, hello) = read_frame(&mut r, 1 << 20).unwrap();
            assert_eq!(kind, JSON);
            let hello: Value = serde_json::from_slice(&hello).unwrap();
            assert_eq!(hello["name"], "Ann");
            assert!(!hello.to_string().contains("a secret"));
            write_frame(&mut w, JSON, br#"{"t":"in","role":"editor"}"#).unwrap();
            let (k, p) = file_frame("world-7/region/r.0.0.mca", b"land");
            write_frame(&mut w, k, &p).unwrap();
            let (k, p) = file_frame("request.massiflink", br#"{"seq":7,"world":"world-7","dimension":"overworld","area":[0,0,1,1],"version":"26.4"}"#);
            write_frame(&mut w, k, &p).unwrap();
            // Massif's export, back.
            loop {
                let (kind, p) = read_frame(&mut r, 1 << 20).unwrap();
                if kind != FILE {
                    continue;
                }
                let n = u16::from_le_bytes([p[0], p[1]]) as usize;
                if std::str::from_utf8(&p[2..2 + n]).unwrap() == "sent.json" {
                    return;
                }
            }
        });
        let mut link = ServerLink::connect(address, Hello { name: "Ann".into(), secret: "a secret".into(), whole: true, radius: 16 });
        let mut request = None;
        let start = std::time::Instant::now();
        while request.is_none() {
            assert!(start.elapsed() < Duration::from_secs(10), "no request");
            for e in link.take() {
                if let Event::Request(p) = e {
                    request = Some(p);
                }
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(link.stage, Stage::In("editor".into()));
        let request = request.unwrap();
        let r: Value = serde_json::from_slice(&std::fs::read(&request).unwrap()).unwrap();
        let world = PathBuf::from(r["world"].as_str().unwrap());
        assert_eq!(std::fs::read(world.join("region/r.0.0.mca")).unwrap(), b"land");
        // An export, as Massif writes it.
        let dir = folder(&link.address);
        let send = dir.join("sent-7-1");
        std::fs::create_dir_all(&send).unwrap();
        std::fs::write(send.join("r.0.0.mca"), b"changed").unwrap();
        let told = json!({"seq": 7, "n": 1, "base": null, "sent": send, "chunks": null, "rebased": []}).to_string();
        std::fs::write(send.join("send.json"), &told).unwrap();
        std::fs::write(dir.join("sent.json"), &told).unwrap();
        server.join().unwrap();
    }
}
