//! Working on one map with other Massifs over the network, without
//! Minecraft: one Massif *hosts* the map, the others *join* it with an
//! invite link (`massif://join/<address>:<port>/<key>`), sent on Discord or
//! anywhere else.
//!
//! The host's Massif is the session's server. It listens on a port, gives
//! each person who joins the whole map as it is, then relays every change
//! drawn (the tile changes of `massif_core::live`) to everyone in the one
//! order all apply them in, as the Minecraft mod does for its players. Its
//! owner gives each person a role: an **editor** draws, a **viewer** only
//! watches. Each link carries the key of one role. Everyone sees the others'
//! eye, name and what their view shows (see [`Peer`]).
//!
//! On the wire, each frame is a `u32` length (little endian), a kind byte and
//! its payload: [`Msg`] as JSON, a change (`u64` number and the message), a
//! change of another's, or the map (a `.massif` file). What the host reads
//! from a guest is capped, so a guest cannot make it hold more than
//! [`GUEST_FRAME`] at once.

use massif_core::live::Session;
use massif_core::world::World;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{BufReader, BufWriter, Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream, ToSocketAddrs, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The port a host listens on unless told otherwise.
pub const PORT: u16 = 47150;
/// The most a guest's frame may weigh: a change of many tiles fits.
pub const GUEST_FRAME: usize = 64 << 20;
/// The most the host's frame may weigh: the map.
const HOST_FRAME: usize = u32::MAX as usize;
const SCHEME: &str = "massif://join/";

const JSON: u8 = 0;
/// A guest's change: its number, then the message.
const CHANGE: u8 = 1;
/// Another person's change, relayed by the host.
const OTHERS: u8 = 2;
const MAP: u8 = 3;

/// What a person may do in the session.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Role {
    /// The host: everything, and who may do what.
    Owner,
    Editor,
    Viewer,
}

impl Role {
    pub fn label(self) -> &'static str {
        match self {
            Role::Owner => tr!("Owner"),
            Role::Editor => tr!("Editor"),
            Role::Viewer => tr!("Viewer"),
        }
    }
}

/// What a person's Massif looks at: where its eye is, the point it looks at,
/// and the blocks its 2D map shows (`[x0, z0, x1, z1]`) or the point in the
/// middle of its 3D view.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct View {
    pub eye: [f64; 3],
    pub target: [f64; 3],
    pub area: Option<[f64; 4]>,
    pub center: Option<[f64; 3]>,
}

impl From<&crate::game_link::Pov> for View {
    fn from(p: &crate::game_link::Pov) -> View {
        View { eye: p.eye, target: p.target, area: p.area, center: p.center }
    }
}

/// Another person at work on the map, as the views draw them.
#[derive(Clone, Debug, PartialEq)]
pub struct Peer {
    pub name: String,
    pub color: [u8; 3],
    pub view: View,
}

/// A person in the session.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Member {
    pub id: u32,
    pub name: String,
    pub color: [u8; 3],
    pub role: Role,
    pub view: Option<View>,
}

/// The colours given out in turn, the owner's first.
const COLORS: [[u8; 3]; 8] = [[79, 163, 255], [255, 140, 66], [102, 204, 102], [230, 92, 160], [250, 210, 70], [150, 110, 240], [70, 210, 200], [235, 80, 80]];

/// What Massifs say to each other.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t")]
pub enum Msg {
    /// A guest's first word: the key of its link, its name and Massif's
    /// version (changes are read only by the same version).
    Hello { key: String, name: String, version: String },
    /// The host's answer; the map follows.
    Welcome { you: u32, role: Role },
    /// Everyone in the session, roles and views.
    Roster { members: Vec<Member> },
    /// Where a guest looks now; none once it looks at nothing.
    View { view: Option<View> },
    /// The guest's change `seq` is in the host's order.
    Ack { seq: u64 },
    /// The session is over for this guest.
    Bye { reason: String },
}

/// An invite: where the host is, and the key of the role it gives.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invite {
    pub address: String,
    pub key: String,
}

impl Invite {
    /// Reads a link, with spaces, quotes or angle brackets around it (as
    /// Discord leaves them) taken off.
    pub fn parse(text: &str) -> Option<Invite> {
        let text = text.trim().trim_matches(|c: char| c == '<' || c == '>' || c == '"' || c == '\'' || c.is_whitespace());
        let rest = text.strip_prefix(SCHEME)?.trim_end_matches('/');
        let (address, key) = rest.rsplit_once('/')?;
        let ok = !address.is_empty() && key.len() == 32 && key.bytes().all(|b| b.is_ascii_hexdigit());
        ok.then(|| Invite { address: address.to_string(), key: key.to_ascii_lowercase() })
    }

    pub fn link(&self) -> String {
        format!("{SCHEME}{}/{}", self.address, self.key)
    }
}

pub fn write_frame(w: &mut impl Write, kind: u8, payload: &[u8]) -> std::io::Result<()> {
    let len = u32::try_from(payload.len() + 1).map_err(|_| std::io::Error::other("a frame of more than 4 GB"))?;
    w.write_all(&len.to_le_bytes())?;
    w.write_all(&[kind])?;
    w.write_all(payload)?;
    w.flush()
}

pub fn read_frame(r: &mut impl Read, max: usize) -> std::io::Result<(u8, Vec<u8>)> {
    let mut len = [0; 4];
    r.read_exact(&mut len)?;
    let len = u32::from_le_bytes(len) as usize;
    if len == 0 || len > max.saturating_add(1) {
        return Err(std::io::Error::other(format!("a frame of {len} bytes")));
    }
    let mut kind = [0];
    r.read_exact(&mut kind)?;
    let mut payload = vec![0; len - 1];
    r.read_exact(&mut payload)?;
    Ok((kind[0], payload))
}

fn json(msg: &Msg) -> (u8, Vec<u8>) {
    (JSON, serde_json::to_vec(msg).unwrap_or_default())
}

fn change(seq: u64, message: &[u8]) -> (u8, Vec<u8>) {
    let mut p = seq.to_le_bytes().to_vec();
    p.extend_from_slice(message);
    (CHANGE, p)
}

/// What a connection's writer sends: a frame, or the map, written as a
/// `.massif` file on the writer's thread so that the app never waits on it.
enum Out {
    Frame(u8, Vec<u8>),
    Map(Box<World>),
    Close,
}

/// A connection's writing end: frames queued, written in order on a thread.
fn writer(stream: TcpStream) -> Sender<Out> {
    let (tx, rx) = channel::<Out>();
    std::thread::Builder::new()
        .name("massif team writer".into())
        .spawn(move || {
            let mut w = BufWriter::new(&stream);
            for out in rx {
                let done = match out {
                    Out::Frame(kind, payload) => write_frame(&mut w, kind, &payload),
                    Out::Map(world) => {
                        let mut bytes = Vec::new();
                        massif_format::write(&world, &mut bytes).map_err(|e| std::io::Error::other(e.to_string())).and_then(|_| write_frame(&mut w, MAP, &bytes))
                    }
                    Out::Close => break,
                };
                if done.is_err() {
                    break;
                }
            }
            let _ = w.flush();
            let _ = stream.shutdown(std::net::Shutdown::Both);
        })
        .expect("a thread");
    tx
}

/// This computer's address on its network, as others on it reach it (no
/// packet is sent to find it).
pub fn local_address() -> Option<String> {
    let s = UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("8.8.8.8:80").ok()?;
    Some(s.local_addr().ok()?.ip().to_string())
}

fn new_key() -> String {
    massif_core::versions::Id::random().hex()
}

/// What happens on the host's connections, for the app to take each frame.
enum HostEvent {
    Open(u32, Sender<Out>),
    Frame(u32, u8, Vec<u8>),
    Gone(u32),
}

struct Conn {
    out: Sender<Out>,
    /// Said hello with a good key.
    member: bool,
}

/// The session as its host runs it.
pub struct Host {
    pub port: u16,
    /// The address the links name, as others reach this computer: its
    /// network's by default, or another (a VPN's, a forwarded port's).
    pub address: String,
    /// The keys of the editors' and viewers' links.
    keys: [String; 2],
    events: Receiver<HostEvent>,
    conns: HashMap<u32, Conn>,
    pub members: Vec<Member>,
    stop: Arc<AtomicBool>,
    roster_dirty: bool,
    roster_at: Instant,
}

/// What a frame of the session did.
#[derive(Default)]
pub struct Polled {
    /// Others' changes came into the map.
    pub changed: bool,
    /// Who came and went, and what went wrong, to say.
    pub notes: Vec<String>,
}

impl Host {
    /// Listens for guests on `port` (all of this computer's addresses).
    pub fn start(port: u16, owner: &str) -> std::io::Result<Host> {
        let listener = TcpListener::bind(("0.0.0.0", port))?;
        let port = listener.local_addr()?.port();
        let (tx, events) = channel();
        let stop = Arc::new(AtomicBool::new(false));
        let stopped = stop.clone();
        std::thread::Builder::new().name("massif team host".into()).spawn(move || {
            let mut next = 1;
            for stream in listener.incoming() {
                if stopped.load(Ordering::Relaxed) {
                    break;
                }
                let Ok(stream) = stream else { continue };
                let (id, tx) = (next, tx.clone());
                next += 1;
                let _ = stream.set_nodelay(true);
                let Ok(write) = stream.try_clone() else { continue };
                if tx.send(HostEvent::Open(id, writer(write))).is_err() {
                    break;
                }
                let _ = std::thread::Builder::new().name("massif team reader".into()).spawn(move || {
                    // A guest says hello soon, or is dropped.
                    let _ = stream.set_read_timeout(Some(Duration::from_secs(15)));
                    let mut r = BufReader::new(&stream);
                    let mut first = true;
                    while let Ok((kind, payload)) = read_frame(&mut r, GUEST_FRAME) {
                        if first {
                            let _ = stream.set_read_timeout(None);
                            first = false;
                        }
                        if tx.send(HostEvent::Frame(id, kind, payload)).is_err() {
                            break;
                        }
                    }
                    let _ = tx.send(HostEvent::Gone(id));
                });
            }
        })?;
        Ok(Host {
            port,
            address: local_address().unwrap_or_else(|| "127.0.0.1".into()),
            keys: [new_key(), new_key()],
            events,
            conns: HashMap::new(),
            members: vec![Member { id: 0, name: owner.to_string(), color: COLORS[0], role: Role::Owner, view: None }],
            stop,
            roster_dirty: true,
            roster_at: Instant::now(),
        })
    }

    pub fn invite(&self, role: Role) -> Invite {
        let key = if role == Role::Viewer { &self.keys[1] } else { &self.keys[0] };
        Invite { address: format!("{}:{}", self.address, self.port), key: key.clone() }
    }

    /// New keys: the links given before no longer let anyone in.
    pub fn new_links(&mut self) {
        self.keys = [new_key(), new_key()];
    }

    fn send(&self, id: u32, (kind, payload): (u8, Vec<u8>)) {
        if let Some(c) = self.conns.get(&id) {
            let _ = c.out.send(Out::Frame(kind, payload));
        }
    }

    /// To every guest in the session but `except`.
    fn broadcast(&self, kind: u8, payload: &[u8], except: Option<u32>) {
        for (id, c) in &self.conns {
            if c.member && Some(*id) != except {
                let _ = c.out.send(Out::Frame(kind, payload.to_vec()));
            }
        }
    }

    /// The owner's own changes, numbered by `session`: they are the
    /// session's order as they are made.
    pub fn publish(&mut self, session: &mut Session, messages: Vec<(u64, Vec<u8>)>) {
        for (seq, message) in messages {
            session.confirmed(seq);
            self.broadcast(OTHERS, &message, None);
        }
    }

    /// Where the owner looks.
    pub fn show(&mut self, view: Option<View>) {
        if self.members[0].view != view {
            self.members[0].view = view;
            self.roster_dirty = true;
        }
    }

    pub fn set_role(&mut self, id: u32, role: Role) {
        if let Some(m) = self.members.iter_mut().find(|m| m.id == id && m.role != Role::Owner) {
            m.role = role;
            self.roster_dirty = true;
        }
    }

    pub fn kick(&mut self, id: u32) {
        if id == 0 {
            return;
        }
        self.send(id, json(&Msg::Bye { reason: tr!("The owner removed you from the session").into() }));
        self.drop_conn(id);
    }

    fn drop_conn(&mut self, id: u32) -> Option<String> {
        if let Some(c) = self.conns.remove(&id) {
            let _ = c.out.send(Out::Close);
        }
        let at = self.members.iter().position(|m| m.id == id)?;
        self.roster_dirty = true;
        Some(self.members.remove(at).name)
    }

    /// What came since the last frame: guests let in (and given `world`),
    /// their changes put into it and passed on, their views.
    pub fn poll(&mut self, world: &mut World, session: &mut Session) -> Polled {
        let mut polled = Polled::default();
        while let Ok(event) = self.events.try_recv() {
            match event {
                HostEvent::Open(id, out) => {
                    self.conns.insert(id, Conn { out, member: false });
                }
                HostEvent::Gone(id) => {
                    if let Some(name) = self.drop_conn(id) {
                        polled.notes.push(tr!("{name} left the session", name));
                    }
                }
                HostEvent::Frame(id, kind, payload) => self.frame(id, kind, payload, world, session, &mut polled),
            }
        }
        if self.roster_dirty && self.roster_at.elapsed() >= Duration::from_millis(100) {
            self.roster_dirty = false;
            self.roster_at = Instant::now();
            let (kind, payload) = json(&Msg::Roster { members: self.members.clone() });
            self.broadcast(kind, &payload, None);
        }
        polled
    }

    fn frame(&mut self, id: u32, kind: u8, payload: Vec<u8>, world: &mut World, session: &mut Session, polled: &mut Polled) {
        let member = self.conns.get(&id).is_some_and(|c| c.member);
        let msg = (kind == JSON).then(|| serde_json::from_slice::<Msg>(&payload).ok()).flatten();
        match (member, kind, msg) {
            (false, JSON, Some(Msg::Hello { key, name, version })) => {
                let role = if key == self.keys[0] {
                    Role::Editor
                } else if key == self.keys[1] {
                    Role::Viewer
                } else {
                    self.send(id, json(&Msg::Bye { reason: tr!("This invite link is no longer valid: ask for a new one").into() }));
                    return self.close(id);
                };
                if version != env!("CARGO_PKG_VERSION") {
                    let host = env!("CARGO_PKG_VERSION");
                    self.send(id, json(&Msg::Bye { reason: tr!("The host has Massif {host}, you have {version}: use the same version", host, version) }));
                    return self.close(id);
                }
                let name: String = name.trim().chars().filter(|c| !c.is_control()).take(32).collect();
                let name = if name.is_empty() { tr!("Guest {id}", id) } else { name };
                let color = COLORS[self.members.len() % COLORS.len()];
                self.members.push(Member { id, name: name.clone(), color, role, view: None });
                self.roster_dirty = true;
                if let Some(c) = self.conns.get_mut(&id) {
                    c.member = true;
                    let _ = c.out.send(Out::Frame(JSON, json(&Msg::Welcome { you: id, role }).1));
                    // The map as it is: what changes from now on is sent after it.
                    let _ = c.out.send(Out::Map(Box::new(world.snapshot())));
                }
                let role = role.label();
                polled.notes.push(tr!("{name} joined as {role}", name, role));
            }
            (true, CHANGE, None) if payload.len() >= 8 => {
                let seq = u64::from_le_bytes(payload[..8].try_into().unwrap_or_default());
                let message = &payload[8..];
                let role = self.members.iter().find(|m| m.id == id).map(|m| m.role);
                // A viewer's change is not taken; its number comes back all the same.
                if role != Some(Role::Viewer) {
                    match session.receive(world, message) {
                        Ok(_) => {
                            polled.changed = true;
                            self.broadcast(OTHERS, message, Some(id));
                        }
                        Err(e) => polled.notes.push(e.to_string()),
                    }
                }
                self.send(id, json(&Msg::Ack { seq }));
            }
            (true, JSON, Some(Msg::View { view })) => {
                if let Some(m) = self.members.iter_mut().find(|m| m.id == id)
                    && m.view != view
                {
                    m.view = view;
                    self.roster_dirty = true;
                }
            }
            // Anything else from a guest not in: it goes.
            (false, ..) => self.close(id),
            _ => {}
        }
    }

    fn close(&mut self, id: u32) {
        if let Some(c) = self.conns.remove(&id) {
            let _ = c.out.send(Out::Close);
        }
    }

    pub fn peers(&self) -> Vec<Peer> {
        peers(&self.members, 0)
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        for c in self.conns.values() {
            let _ = c.out.send(Out::Frame(JSON, json(&Msg::Bye { reason: tr!("The host ended the session").into() }).1));
            let _ = c.out.send(Out::Close);
        }
        // The listener waits on its next guest: one that comes now ends it.
        let _ = TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], self.port)), Duration::from_millis(200));
    }
}

fn peers(members: &[Member], me: u32) -> Vec<Peer> {
    members.iter().filter(|m| m.id != me).filter_map(|m| Some(Peer { name: m.name.clone(), color: m.color, view: m.view? })).collect()
}

/// What a guest's connection brings.
pub enum GuestEvent {
    Welcome { you: u32, role: Role },
    Map(Box<World>),
    Others(Vec<u8>),
    Ack(u64),
    Roster(Vec<Member>),
    Closed(String),
}

/// The session as a guest is in it.
pub struct Guest {
    pub invite: Invite,
    out: Arc<Mutex<Option<Sender<Out>>>>,
    events: Receiver<GuestEvent>,
    pub you: Option<u32>,
    pub role: Role,
    pub members: Vec<Member>,
    /// The map came and was opened.
    pub joined: bool,
    view_at: Option<Instant>,
}

impl Guest {
    /// Connects to the host on a thread of its own, says hello, and reads
    /// what comes.
    pub fn connect(invite: Invite, name: &str) -> Guest {
        let (tx, events) = channel();
        let out = Arc::new(Mutex::new(None));
        let (writer_slot, hello) = (out.clone(), Msg::Hello { key: invite.key.clone(), name: name.to_string(), version: env!("CARGO_PKG_VERSION").to_string() });
        let address = invite.address.clone();
        let _ = std::thread::Builder::new().name("massif team guest".into()).spawn(move || {
            let reason = (|| -> Result<String, String> {
                let addr = address.to_socket_addrs().map_err(|e| tr!("{address}: {e}", address, e))?.next().ok_or_else(|| tr!("{address}: no such address", address))?;
                let stream = TcpStream::connect_timeout(&addr, Duration::from_secs(10)).map_err(|e| tr!("Could not reach the host ({address}): {e}", address, e))?;
                let _ = stream.set_nodelay(true);
                let w = writer(stream.try_clone().map_err(|e| e.to_string())?);
                let (kind, payload) = json(&hello);
                let _ = w.send(Out::Frame(kind, payload));
                *writer_slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(w);
                let mut r = BufReader::new(&stream);
                loop {
                    let (kind, payload) = read_frame(&mut r, HOST_FRAME).map_err(|_| tr!("The connection to the host was lost"))?;
                    let event = match kind {
                        JSON => match serde_json::from_slice::<Msg>(&payload) {
                            Ok(Msg::Welcome { you, role }) => GuestEvent::Welcome { you, role },
                            Ok(Msg::Roster { members }) => GuestEvent::Roster(members),
                            Ok(Msg::Ack { seq }) => GuestEvent::Ack(seq),
                            Ok(Msg::Bye { reason }) => return Ok(reason),
                            _ => continue,
                        },
                        MAP => GuestEvent::Map(Box::new(massif_format::read(&payload).map_err(|e| tr!("The host's map could not be read: {e}", e))?)),
                        OTHERS => GuestEvent::Others(payload),
                        _ => continue,
                    };
                    if tx.send(event).is_err() {
                        return Ok(String::new());
                    }
                }
            })()
            .unwrap_or_else(|e| e);
            let _ = tx.send(GuestEvent::Closed(reason));
        });
        Guest { invite, out, events, you: None, role: Role::Viewer, members: Vec::new(), joined: false, view_at: None }
    }

    fn send(&self, frame: (u8, Vec<u8>)) {
        if let Some(w) = self.out.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            let _ = w.send(Out::Frame(frame.0, frame.1));
        }
    }

    /// One's own changes, for the host to put in its order.
    pub fn publish(&self, messages: Vec<(u64, Vec<u8>)>) {
        for (seq, message) in messages {
            self.send(change(seq, &message));
        }
    }

    /// Where one looks, ten times a second at most.
    pub fn show(&mut self, view: Option<View>) {
        if self.view_at.is_some_and(|t| t.elapsed() < Duration::from_millis(100)) {
            return;
        }
        self.view_at = Some(Instant::now());
        self.send(json(&Msg::View { view }));
    }

    pub fn take(&mut self) -> Vec<GuestEvent> {
        let events: Vec<GuestEvent> = self.events.try_iter().collect();
        for e in &events {
            match e {
                GuestEvent::Welcome { you, role } => {
                    self.you = Some(*you);
                    self.role = *role;
                }
                GuestEvent::Roster(members) => {
                    self.members = members.clone();
                    if let Some(me) = members.iter().find(|m| Some(m.id) == self.you) {
                        self.role = me.role;
                    }
                }
                _ => {}
            }
        }
        events
    }

    pub fn peers(&self) -> Vec<Peer> {
        self.you.map(|me| peers(&self.members, me)).unwrap_or_default()
    }
}

impl Drop for Guest {
    fn drop(&mut self) {
        if let Some(w) = self.out.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = w.send(Out::Close);
        }
    }
}

/// The session one is in: hosting it, or a guest of it.
pub enum Team {
    Host(Host),
    Guest(Guest),
}

impl Team {
    pub fn peers(&self) -> Vec<Peer> {
        match self {
            Team::Host(h) => h.peers(),
            Team::Guest(g) => g.peers(),
        }
    }

    pub fn role(&self) -> Role {
        match self {
            Team::Host(_) => Role::Owner,
            Team::Guest(g) => g.role,
        }
    }
}

/// Where their mouse is on the land; none while their view names only its
/// middle. The game sends whole blocks, hence the margin.
fn pointer(v: &View) -> Option<[f64; 3]> {
    let middle = v.center.map(|m| [m[0], m[2]]).or(v.area.map(|[x0, z0, x1, z1]| [(x0 + x1) / 2.0, (z0 + z1) / 2.0]))?;
    ((v.target[0] - middle[0]).abs() > 1.5 || (v.target[2] - middle[1]).abs() > 1.5).then_some(v.target)
}

/// Their mouse pointer, its tip at `at`, in their colour with their name.
fn cursor(painter: &egui::Painter, at: egui::Pos2, c: egui::Color32, name: &str) {
    use egui::{Align2, Color32, FontId, Shape, Stroke, vec2};
    let p = |x: f32, y: f32| at + vec2(x, y);
    painter.add(Shape::convex_polygon(vec![p(0.0, 0.0), p(12.0, 11.0), p(0.0, 16.0)], c, Stroke::NONE));
    painter.add(Shape::convex_polygon(vec![p(3.0, 12.0), p(7.0, 11.0), p(10.0, 18.0), p(6.5, 19.5)], c, Stroke::NONE));
    painter.add(Shape::closed_line(vec![p(0.0, 0.0), p(12.0, 11.0), p(7.0, 11.5), p(10.0, 18.0), p(6.5, 19.5), p(3.5, 13.0), p(0.0, 16.0)], Stroke::new(1.5, Color32::from_black_alpha(200))));
    let galley = painter.layout_no_wrap(name.to_owned(), FontId::proportional(12.0), Color32::WHITE);
    let label = p(12.0, 18.0);
    painter.rect_filled(Align2::LEFT_TOP.anchor_size(label, galley.size()).expand2(vec2(4.0, 1.0)), 3.0, c.gamma_multiply(0.55));
    painter.text(label, Align2::LEFT_TOP, name, FontId::proportional(12.0), Color32::WHITE);
}

/// The others' eye, name and view on the 2D map: the view's outline (the
/// blocks a 2D map shows), or for a 3D view a wedge from the eye to where
/// it looks; the eye a sphere in their colour with their name under it.
pub fn draw_2d(painter: &egui::Painter, peers: &[Peer], to_screen: impl Fn(f64, f64) -> egui::Pos2) {
    use egui::{Align2, Color32, FontId, Stroke};
    for p in peers {
        let c = Color32::from_rgb(p.color[0], p.color[1], p.color[2]);
        let v = &p.view;
        let eye = to_screen(v.eye[0], v.eye[2]);
        if let Some([x0, z0, x1, z1]) = v.area {
            let r = egui::Rect::from_two_pos(to_screen(x0, z0), to_screen(x1, z1));
            painter.rect_stroke(r, 0.0, Stroke::new(2.0, c), egui::StrokeKind::Middle);
            painter.rect_filled(r, 0.0, c.gamma_multiply(0.06));
        } else if let Some(m) = v.center {
            let to = to_screen(m[0], m[2]);
            let d = to - eye;
            let side = egui::vec2(-d.y, d.x) * 0.35;
            painter.add(egui::Shape::convex_polygon(vec![eye, to + side, to - side], c.gamma_multiply(0.12), Stroke::new(1.5, c)));
        }
        painter.line_segment([eye, to_screen(v.target[0], v.target[2])], Stroke::new(1.0, c.gamma_multiply(0.7)));
        sphere(painter, eye, 7.0, c);
        let galley = painter.layout_no_wrap(p.name.clone(), FontId::proportional(12.0), Color32::WHITE);
        let at = eye + egui::vec2(0.0, 11.0);
        painter.rect_filled(Align2::CENTER_TOP.anchor_size(at, galley.size()).expand2(egui::vec2(4.0, 1.0)), 3.0, Color32::from_black_alpha(150));
        painter.text(at, Align2::CENTER_TOP, &p.name, FontId::proportional(12.0), Color32::WHITE);
        if let Some(t) = pointer(v) {
            cursor(painter, to_screen(t[0], t[2]), c, &p.name);
        }
    }
}

/// A sphere in `c`, lit from above.
fn sphere(painter: &egui::Painter, at: egui::Pos2, r: f32, c: egui::Color32) {
    painter.circle(at, r, c, egui::Stroke::new(1.5, egui::Color32::from_black_alpha(180)));
    painter.circle_filled(at + egui::vec2(-r * 0.3, -r * 0.3), r * 0.35, egui::Color32::from_white_alpha(140));
}

/// The others in a 3D view: their eye a sphere where their camera is, sized
/// by its distance, their name over it, a line to what they look at, and
/// the outline on the land of what their 2D map shows. `to_screen` is none
/// for a point behind the camera.
pub fn draw_3d(painter: &egui::Painter, peers: &[Peer], eye: [f64; 3], to_screen: impl Fn([f64; 3]) -> Option<egui::Pos2>) {
    use egui::{Align2, Color32, FontId, Stroke};
    for p in peers {
        let c = Color32::from_rgb(p.color[0], p.color[1], p.color[2]);
        let v = &p.view;
        if let Some([x0, z0, x1, z1]) = v.area {
            let y = v.target[1];
            let corners = [[x0, y, z0], [x1, y, z0], [x1, y, z1], [x0, y, z1]];
            for k in 0..4 {
                if let (Some(a), Some(b)) = (to_screen(corners[k]), to_screen(corners[(k + 1) % 4])) {
                    painter.line_segment([a, b], Stroke::new(2.0, c));
                }
                if let (Some(a), Some(b)) = (to_screen(v.eye), to_screen(corners[k])) {
                    painter.line_segment([a, b], Stroke::new(1.0, c.gamma_multiply(0.5)));
                }
            }
        }
        if let Some(at) = pointer(v).and_then(&to_screen) {
            cursor(painter, at, c, &p.name);
        }
        let Some(at) = to_screen(v.eye) else { continue };
        if let Some(t) = to_screen(v.target) {
            painter.line_segment([at, t], Stroke::new(1.5, c.gamma_multiply(0.8)));
        }
        let d = (0..3).map(|k| (v.eye[k] - eye[k]).powi(2)).sum::<f64>().sqrt().max(1.0);
        let r = (600.0 / d as f32).clamp(5.0, 40.0);
        sphere(painter, at, r, c);
        let label = at - egui::vec2(0.0, r + 4.0);
        let galley = painter.layout_no_wrap(p.name.clone(), FontId::proportional(13.0), Color32::WHITE);
        painter.rect_filled(Align2::CENTER_BOTTOM.anchor_size(label, galley.size()).expand2(egui::vec2(4.0, 1.0)), 3.0, Color32::from_black_alpha(150));
        painter.text(label, Align2::CENTER_BOTTOM, &p.name, FontId::proportional(13.0), Color32::WHITE);
    }
}

/// The people of the linked game's server at work in their Massif, as the
/// game writes them (`peers.json`, see the mod's `Bridge`): no older than a
/// few seconds.
pub fn game_peers(dir: &std::path::Path) -> Vec<Peer> {
    #[derive(Deserialize)]
    struct One {
        name: String,
        color: u32,
        view: View,
    }
    let file = dir.join("peers.json");
    let fresh = std::fs::metadata(&file).and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().unwrap_or_default() < Duration::from_secs(5));
    if !fresh {
        return Vec::new();
    }
    let list: Vec<One> = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    list.into_iter().map(|o| Peer { name: o.name, color: [(o.color >> 16) as u8, (o.color >> 8) as u8, o.color as u8], view: o.view }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pointer_shows_only_off_the_middle_of_their_view() {
        let mut v = View { eye: [0.0; 3], target: [8.0, 64.0, 8.0], area: Some([0.0, 0.0, 16.0, 16.0]), center: None };
        assert_eq!(pointer(&v), None);
        v.target = [2.5, 64.0, 8.5];
        assert_eq!(pointer(&v), Some(v.target));
        v.center = Some([2.0, 64.0, 8.0]);
        assert_eq!(pointer(&v), None);
    }

    #[test]
    fn links_are_read_back_and_bad_ones_refused() {
        let invite = Invite { address: "192.168.1.20:47150".into(), key: "0123456789abcdef0123456789abcdef".into() };
        assert_eq!(Invite::parse(&invite.link()), Some(invite.clone()));
        // As Discord quotes it, with spaces around.
        assert_eq!(Invite::parse(&format!("  <{}>\n", invite.link())), Some(invite.clone()));
        assert_eq!(Invite::parse("https://example.com/0123456789abcdef0123456789abcdef"), None);
        assert_eq!(Invite::parse("massif://join/host:1/short"), None);
        assert_eq!(Invite::parse("massif://join//0123456789abcdef0123456789abcdef"), None);
    }

    #[test]
    fn frames_round_trip_and_oversized_ones_are_refused() {
        let mut bytes = Vec::new();
        write_frame(&mut bytes, CHANGE, b"abc").unwrap();
        assert_eq!(read_frame(&mut bytes.as_slice(), 16).unwrap(), (CHANGE, b"abc".to_vec()));
        assert!(read_frame(&mut bytes.as_slice(), 2).is_err());
        assert!(read_frame(&mut [0u8, 0, 0, 0].as_slice(), 16).is_err());
    }

    fn wait_for(mut f: impl FnMut() -> bool) {
        let t = Instant::now();
        while !f() {
            assert!(t.elapsed() < Duration::from_secs(20), "timed out");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn map() -> World {
        let mut w = World::new(massif_core::world::WorldMeta::default());
        for x in 0..2 {
            w.dims[0].ground_mut().insert(massif_core::TilePos::new(x, 0), massif_core::tile::Tile::ground(64.0, 1, massif_core::tile::NO_FLUID));
        }
        w.snapshot()
    }

    /// Column `i` of tile (0, 0) raised to `h`.
    fn painted(world: &mut World, i: usize, h: f32) {
        world.dims[0].ground_mut().tile_mut(massif_core::TilePos::new(0, 0)).unwrap().top.set(i, h);
    }

    fn height(world: &World, i: usize) -> f32 {
        world.dims[0].ground().view(massif_core::TilePos::new(0, 0)).unwrap().top.get(i)
    }

    /// A host and two guests on this computer: each gets the map, a change
    /// of one comes to the others, a viewer's change is refused, and the
    /// guests see the others' views.
    #[test]
    fn host_and_guests_share_changes_views_and_roles() {
        let mut world = map();
        let mut host = Host::start(0, "Owner").unwrap();
        host.address = "127.0.0.1".into();
        let mut host_session = Session::new(&mut world);
        let mut editor = Guest::connect(host.invite(Role::Editor), "Ed");
        let mut viewer = Guest::connect(host.invite(Role::Viewer), "Vi");
        let guest = |g: &mut Guest, host: &mut Host, world: &mut World, session: &mut Session| -> Option<World> {
            let mut map = None;
            wait_for(|| {
                host.poll(world, session);
                for e in g.take() {
                    if let GuestEvent::Map(w) = e {
                        map = Some(*w);
                    }
                }
                map.is_some()
            });
            map
        };
        let mut ed_map = guest(&mut editor, &mut host, &mut world, &mut host_session).unwrap();
        let mut vi_map = guest(&mut viewer, &mut host, &mut world, &mut host_session).unwrap();
        assert_eq!((editor.role, viewer.role), (Role::Editor, Role::Viewer));
        let mut ed_session = Session::new(&mut ed_map);
        let mut vi_session = Session::new(&mut vi_map);

        // The editor paints: the host and the viewer get it, the editor its number back.
        painted(&mut ed_map, 10, 80.0);
        editor.publish(ed_session.send(&mut ed_map));
        let mut acked = false;
        wait_for(|| {
            host.poll(&mut world, &mut host_session);
            for e in editor.take() {
                if let GuestEvent::Ack(seq) = e {
                    ed_session.confirmed(seq);
                    acked = true;
                }
            }
            for e in viewer.take() {
                if let GuestEvent::Others(m) = e {
                    vi_session.receive(&mut vi_map, &m).unwrap();
                }
            }
            acked && height(&vi_map, 10) == 80.0
        });
        assert_eq!(height(&world, 10), 80.0);

        // The viewer's change is not taken.
        painted(&mut vi_map, 300, 90.0);
        viewer.publish(vi_session.send(&mut vi_map));
        let mut acked = false;
        wait_for(|| {
            host.poll(&mut world, &mut host_session);
            acked |= viewer.take().iter().any(|e| matches!(e, GuestEvent::Ack(_)));
            acked
        });
        assert_eq!(height(&world, 300), 64.0);

        // Views go round.
        editor.show(Some(View { eye: [1.0, 2.0, 3.0], target: [0.0; 3], area: None, center: None }));
        host.show(Some(View { eye: [9.0, 9.0, 9.0], target: [0.0; 3], area: Some([0.0, 0.0, 8.0, 8.0]), center: None }));
        wait_for(|| {
            host.poll(&mut world, &mut host_session);
            viewer.take();
            let names: Vec<String> = viewer.peers().into_iter().map(|p| p.name).collect();
            names.contains(&"Ed".to_string()) && names.contains(&"Owner".to_string())
        });
        assert!(viewer.peers().iter().all(|p| p.name != "Vi"));

        // A kicked guest is told why.
        let id = viewer.you.unwrap();
        host.kick(id);
        let mut closed = None;
        wait_for(|| {
            for e in viewer.take() {
                if let GuestEvent::Closed(r) = e {
                    closed = Some(r);
                }
            }
            closed.is_some()
        });
        assert!(closed.unwrap().contains("removed"));
    }

    #[test]
    fn a_stale_link_is_refused() {
        let mut world = map();
        let mut host = Host::start(0, "Owner").unwrap();
        host.address = "127.0.0.1".into();
        let mut session = Session::new(&mut world);
        let old = host.invite(Role::Editor);
        host.new_links();
        let mut guest = Guest::connect(old, "Late");
        let mut closed = None;
        wait_for(|| {
            host.poll(&mut world, &mut session);
            for e in guest.take() {
                if let GuestEvent::Closed(r) = e {
                    closed = Some(r);
                }
            }
            closed.is_some()
        });
        assert!(closed.unwrap().contains("no longer valid"));
    }
}
