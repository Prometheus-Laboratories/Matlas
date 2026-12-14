
//! The live link with Minecraft: Massif's mod for Fabric opens Massif on
//! the land around the player, or on all of its world, and every change
//! made to the map then shows in the game as it is made, written into the
//! world being played or shown there as a preview.
//!
//! The game and Massif talk through a folder of the game's
//! (`massif-link`). G in the game writes `request.massiflink` there and
//! opens Massif on it, or a Massif linked already sees the file change.
//! Massif imports the area as File ▸ Import Minecraft World does, keeping
//! what stands on the ground and lies under it block for block. Each change
//! of the map is then exported to `sent-<seq>-<n>`: only the tiles it
//! changed and those around them it reaches, with, in `base-<seq>-<n>`, the
//! land as imported of those the game is sent for the first time. The
//! send's `send.json`, also written as `sent.json` to tell the game, names
//! both and the chunks to compare (see [`ToSend`]). The game takes each send
//! in turn, and only the blocks and biomes that differ from what it was
//! sent before: the changes made in Massif, whatever tool made them, and
//! never what an import and an export round off on their way.
//!
//! Massif also tells the game where it looks (`view.json`, see [`Pov`]):
//! the game shows it as an eye over its land. The game's Undo and Redo step
//! Massif's history (`history.json`, see [`History`]), whose change then
//! goes to the game as any other.

use massif_anvil::{ExportError, ExportOptions, ExportStats, Progress, Target};
use massif_core::TilePos;
use massif_core::live::TileDelta;
use massif_core::versions::SavePoint;
use massif_core::world::{DimensionKind, World};
use massif_legacy::minecraft::{Above, McWorld, Options};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

/// The extension of the file the game writes.
pub const EXTENSION: &str = "massiflink";

/// What the game asks for, each time G is pressed.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct Request {
    /// Counted up by the game at each G.
    pub seq: u64,
    /// The world's save folder.
    pub world: PathBuf,
    /// The dimension the player is in: `overworld`, `the_nether` or `the_end`.
    pub dimension: String,
    /// The chunks around the player, `[x0, z0, x1, z1]` inclusive.
    pub area: [i32; 4],
    /// The game's version, as Massif names releases (`26.3`).
    pub version: String,
}

/// What Massif tells the game of a send once it is written, in the send's
/// folder (`send.json`) and as `sent.json`: the game takes each send in
/// turn, reading those it did not see told in their folders.
#[derive(Serialize)]
struct Told<'a> {
    seq: u64,
    n: u64,
    /// The land as imported of the chunks the game is sent for the first
    /// time; `None` when there are none.
    base: Option<&'a Path>,
    sent: &'a Path,
    /// The chunks to compare, `[x0, z0, x1, z1]` inclusive each; `None`:
    /// all those of the area.
    chunks: Option<&'a [[i32; 4]]>,
    /// The chunks taken from the game since the last send (see
    /// `game_sync`): compared from then on with the land as taken in, in
    /// `base` when compared, no longer with what they were sent before.
    rebased: &'a [(i32, i32)],
}

/// The chunks of a tile, a side.
const TILE_CHUNKS: i32 = massif_core::TILE_SIZE / 16;

fn tile_of((x, z): (i32, i32)) -> TilePos {
    TilePos::new(x.div_euclid(TILE_CHUNKS), z.div_euclid(TILE_CHUNKS))
}

/// The tiles of dimension `dim` whose land may differ between the maps `a`
/// and `b`: those changed, and those under a structure placed, taken away
/// or put in another order. `None` when the change reaches all of the map:
/// its settings, its blocks, its levels, the dimension's height, its caves,
/// the areas of its terrain graphs.
pub fn changed(a: &World, b: &World, dim: usize) -> Option<BTreeSet<TilePos>> {
    let (da, db) = (a.dims.get(dim)?, b.dims.get(dim)?);
    let levels = |d: &massif_core::Dimension| d.levels.iter().map(|l| (l.id, l.kind)).collect::<Vec<_>>();
    if a.meta != b.meta || a.registry != b.registry || (da.kind, da.min_y, da.max_y) != (db.kind, db.min_y, db.max_y) || levels(da) != levels(db) || da.caves != db.caves || da.areas != db.areas {
        return None;
    }
    let mut tiles: BTreeSet<TilePos> = SavePoint::changed_tiles(a, b, dim).into_iter().collect();
    for k in 0..da.structures.len().max(db.structures.len()) {
        let (sa, sb) = (da.structures.get(k), db.structures.get(k));
        if sa == sb {
            continue;
        }
        for s in sa.into_iter().chain(sb) {
            let (lo, hi) = (TilePos::containing(s.min[0], s.min[2]), TilePos::containing(s.max[0], s.max[2]));
            tiles.extend((lo.z..=hi.z).flat_map(|z| (lo.x..=hi.x).map(move |x| TilePos::new(x, z))));
        }
    }
    Some(tiles)
}

/// A send to make, away from the frames: the map now, and what the game
/// has of it.
pub struct ToSend {
    seq: u64,
    n: u64,
    dir: PathBuf,
    map: World,
    last: World,
    imported: World,
    known: HashSet<(i32, i32)>,
    rebased: Vec<(i32, i32)>,
    options: ExportOptions,
}

/// A send made.
pub struct Sent {
    seq: u64,
    n: u64,
    /// The map as sent.
    map: World,
    /// What was written; `None`: nothing of the land changed, and the game
    /// was told nothing.
    pub stats: Option<ExportStats>,
    /// The chunks the game compares for it.
    compared: Vec<(i32, i32)>,
}

impl ToSend {
    /// Exports the tiles changed since the last send, and those around them
    /// they change too (their neighbours, whose edges are smoothed with
    /// theirs, and as far as their objects reach), with the land as
    /// imported of the chunks the game compares for the first time; then
    /// tells the game.
    pub fn run(self, progress: &Progress) -> Result<Sent, String> {
        let ToSend { seq, n, dir, map, last, imported, known, rebased, options } = self;
        let changed = changed(&last, &map, options.dimension);
        let mut done = Sent { seq, n, map, stats: None, compared: Vec::new() };
        if changed.as_ref().is_some_and(BTreeSet::is_empty) {
            return Ok(done);
        }
        let reach = massif_anvil::chunk::object_reach(&done.map.registry);
        let ring = ((reach + massif_core::TILE_SIZE - 1) / massif_core::TILE_SIZE).max(1);
        let tiles = changed.as_ref().map(|t| t.iter().flat_map(|p| (-ring..=ring).flat_map(move |dz| (-ring..=ring).map(move |dx| p.offset(dx, dz)))).collect());
        let sent = dir.join(format!("sent-{seq}-{n}"));
        // What a send that failed left there is not this one's.
        let _ = std::fs::remove_dir_all(&sent);
        let stats = match massif_anvil::export(&done.map, &sent, &ExportOptions { tiles, ..options.clone() }, progress) {
            Ok(stats) => stats,
            // The tiles changed are gone from the map: nothing to write.
            Err(ExportError::Empty) => return Ok(done),
            Err(e) => return Err(tr!("Export failed: {e}", e)),
        };
        // The chunks to compare: those of the tiles changed, and as far
        // around as their objects reach (a chunk at least, for the edges),
        // of the tiles written.
        let written: HashSet<TilePos> = stats.tiles.iter().copied().collect();
        let margin = (reach.max(1) + 15) / 16;
        let rects: Option<Vec<[i32; 4]>> = changed.map(|t| t.iter().map(|p| [p.x * TILE_CHUNKS - margin, p.z * TILE_CHUNKS - margin, (p.x + 1) * TILE_CHUNKS - 1 + margin, (p.z + 1) * TILE_CHUNKS - 1 + margin]).collect());
        let compared: HashSet<(i32, i32)> = match &rects {
            Some(rects) => rects.iter().flat_map(|&[x0, z0, x1, z1]| (z0..=z1).flat_map(move |z| (x0..=x1).map(move |x| (x, z)))).filter(|&c| written.contains(&tile_of(c))).collect(),
            None => written.iter().flat_map(|p| (0..TILE_CHUNKS).flat_map(move |z| (0..TILE_CHUNKS).map(move |x| (p.x * TILE_CHUNKS + x, p.z * TILE_CHUNKS + z)))).collect(),
        };
        // The land as imported of the chunks met for the first time, which
        // the game compares the send with.
        let first: BTreeSet<TilePos> = compared.iter().filter(|c| !known.contains(c)).map(|&c| tile_of(c)).collect();
        let base = dir.join(format!("base-{seq}-{n}"));
        let _ = std::fs::remove_dir_all(&base);
        let based = !first.is_empty()
            && match massif_anvil::export(&imported, &base, &ExportOptions { tiles: Some(first), ..options }, &Progress::default()) {
                Ok(_) => true,
                // Land made in Massif: the game takes nothing of what it has
                // no land as imported of.
                Err(ExportError::Empty) => false,
                Err(e) => return Err(tr!("Export failed: {e}", e)),
            };
        let told = Told { seq, n, base: based.then_some(base.as_path()), sent: &sent, chunks: rects.as_deref(), rebased: &rebased };
        let json = serde_json::to_vec_pretty(&told).map_err(|e| e.to_string())?;
        massif_core::atomic::write(&sent.join("send.json"), &json, false).map_err(|e| massif_core::atomic::describe(&e, &sent))?;
        massif_core::atomic::write(&dir.join("sent.json"), &json, false).map_err(|e| massif_core::atomic::describe(&e, &dir))?;
        done.stats = Some(stats);
        done.compared = compared.into_iter().collect();
        Ok(done)
    }
}

/// Where Massif looks, shown in the game as an eye over its land: above the
/// middle of the 2D map, looking at the block under the pointer, or a 3D
/// view's camera. In blocks, the game's coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Pov {
    pub eye: [f64; 3],
    /// The point looked at: the block under the pointer, or what the view
    /// is turned to.
    pub target: [f64; 3],
    /// The blocks the 2D map shows, `[x0, z0, x1, z1]`.
    pub area: Option<[f64; 4]>,
    /// The point in the middle of a 3D view, which the game draws what the
    /// view sees towards; none for the 2D map.
    pub center: Option<[f64; 3]>,
    /// How the game sends back what changes (Settings ▸ Minecraft Sync):
    /// no sooner than this many milliseconds apart (0: at once), and this
    /// many chunks at most every 5 s.
    pub every: u32,
    pub limit: u32,
}

/// The land the game is receiving from its server for Massif, as it says
/// in `progress.json` while it comes: the request's `seq`, the chunks in,
/// of `total`. The game removes the file once all is in.
#[derive(Deserialize)]
struct Receiving {
    seq: u64,
    sent: usize,
    total: usize,
}

/// The game says how far the land is four times a second: unsaid for
/// longer, it is gone.
const RECEIVING_ALIVE: Duration = Duration::from_secs(10);

fn receiving(dir: &Path) -> Option<Receiving> {
    let file = dir.join("progress.json");
    let age = std::fs::metadata(&file).and_then(|m| m.modified()).ok()?.elapsed().unwrap_or_default();
    let r: Receiving = serde_json::from_slice(&std::fs::read(&file).ok()?).ok()?;
    (age < RECEIVING_ALIVE && r.sent < r.total).then_some(r)
}

/// Follows the land the game receives until all is in, `progress` saying
/// how far; cancelled (`progress.cancel`), asks the game to stop
/// (`cancel.json`) and says so. Blocks: on a thread of its own.
pub fn follow_receiving(dir: &Path, progress: &Progress) -> bool {
    use std::sync::atomic::Ordering::Relaxed;
    while let Some(r) = receiving(dir) {
        progress.total.store(r.total, Relaxed);
        progress.done.store(r.sent, Relaxed);
        if progress.cancel.load(Relaxed) {
            let _ = massif_core::atomic::write(&dir.join("cancel.json"), format!(r#"{{"seq": {}}}"#, r.seq).as_bytes(), false);
            return true;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    false
}

/// The player's place on the game's server: their role (`owner` for an
/// admin, `editor`, `viewer`), and whether others play there (a server,
/// or a world opened to LAN), where sessions go through the game.
#[derive(Debug, Clone, PartialEq, serde::Deserialize)]
pub struct Standing {
    pub role: String,
    pub multiplayer: bool,
}

/// Unsaid for longer than this, the game's Live collab is off.
const LIVE_ALIVE: Duration = Duration::from_secs(5);

/// What the game brings of a live session.
#[derive(Debug, PartialEq)]
pub enum Incoming {
    /// Another editor's change (see `massif_core::live`).
    Other(Vec<u8>),
    /// Ours, by its number, come back from the server.
    Own(u64),
}

/// How often at most where Massif looks goes to the game, and how often it
/// goes all the same: older, the game takes Massif for gone.
const VIEW_EVERY: Duration = Duration::from_millis(100);
const VIEW_ALIVE: Duration = Duration::from_secs(2);

pub fn is_request(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case(EXTENSION))
}

impl Request {
    pub fn read(file: &Path) -> Result<Request, String> {
        let text = std::fs::read_to_string(file).map_err(|e| e.to_string())?;
        serde_json::from_str(&text).map_err(|e| e.to_string())
    }

    pub fn kind(&self) -> DimensionKind {
        match self.dimension.as_str() {
            "the_nether" => DimensionKind::Nether,
            "the_end" => DimensionKind::End,
            _ => DimensionKind::Overworld,
        }
    }

    /// What of the world to import: the area, with what stands on the
    /// ground and lies under it kept block for block, so that it comes back
    /// as it was.
    pub fn import_options(&self, world: &McWorld) -> Options {
        let mut opts = Options::new(world, self.kind());
        opts.area = Some(self.area);
        opts.above = Above::Keep;
        opts.caves = true;
        opts
    }

    /// The export of the imported dimension for the game's version, from the
    /// options of the export dialog (the blocks of the mods read, the
    /// extensions' hooks).
    pub fn export_options(&self, world: &World, base: ExportOptions) -> Result<ExportOptions, String> {
        let target = Target::release(&self.version).ok_or_else(|| tr!("Massif cannot write worlds for Minecraft {version}", version = self.version.clone()).to_owned())?;
        let kind = self.kind();
        let dimension = world.dims.iter().position(|d| d.kind == kind).unwrap_or(0);
        Ok(ExportOptions { dimension, target, overwrite: true, ..base })
    }
}

/// The game Massif is linked with: its request, and the sends made for it.
#[derive(Debug, Clone)]
pub struct Link {
    pub file: PathBuf,
    pub request: Request,
    modified: Option<SystemTime>,
    checked: Instant,
    /// Sends made for this request.
    pub sends: u64,
    /// The map's generation and revision as last sent (or imported): a new
    /// request replaces the map without asking to save it then.
    pub sent: Option<(u64, u64)>,
    /// Its land is being imported: the map that comes in is the game's.
    pub importing: bool,
    /// A send is being exported.
    pub sending: bool,
    /// The revision the map was last seen at, and since when: sent once it
    /// rests.
    pub seen: Option<(u64, Instant)>,
    /// Where Massif looked as last told to the game, and when.
    shown: Option<(Pov, Instant)>,
    /// The steps back the game asked for ([`History`]) as last read, and
    /// when its file was written then.
    back: (i64, Option<SystemTime>),
    /// The map as imported: the land the game compares the chunks it is
    /// sent for the first time with.
    imported: Option<World>,
    /// The map as last sent: what changed since goes with the next send.
    last: Option<World>,
    /// The chunks the game compared already, each with the last send that
    /// compared it.
    known: HashMap<(i32, i32), u64>,
    /// The chunks taken from the game since the last send told (see
    /// [`Told::rebased`]).
    rebased: BTreeSet<(i32, i32)>,
    /// A job follows the land the game receives (see [`Link::incoming`]),
    /// and when that was last looked for.
    following: std::sync::Arc<std::sync::atomic::AtomicBool>,
    incoming_checked: Instant,
}

/// The game's Undo and Redo, in `history.json`: how many steps back they
/// asked of Massif's map in all, for the request `seq` (an undo counts one,
/// a redo takes one off).
#[derive(Deserialize)]
struct History {
    seq: u64,
    back: i64,
}

impl Link {
    pub fn new(file: PathBuf, request: Request) -> Link {
        let modified = std::fs::metadata(&file).and_then(|m| m.modified()).ok();
        let mut link = Link { file, request, modified, checked: Instant::now(), sends: 0, sent: None, importing: false, sending: false, seen: None, shown: None, back: (0, None), imported: None, last: None, known: HashMap::new(), rebased: BTreeSet::new(), following: Default::default(), incoming_checked: Instant::now() };
        // Asked of a Massif before, opened again on the same request: done
        // then, and its sends go on after those it made.
        link.history_steps();
        let made = format!("sent-{}-", link.request.seq);
        link.sends = std::fs::read_dir(link.dir()).into_iter().flatten().flatten().filter_map(|e| e.file_name().to_str()?.strip_prefix(&made)?.parse().ok()).max().unwrap_or(0);
        link
    }

    /// The map as imported, which the game has: sends are of what changes
    /// of it.
    pub fn imported(&mut self, map: World) {
        self.last = Some(map.clone());
        self.imported = Some(map);
        self.known.clear();
        self.rebased.clear();
    }

    /// The map with the chunks `taken` from the game come in (see
    /// `game_sync`), everything before sent: the game has it all, so
    /// nothing of it is sent back, and the chunks met for the first time,
    /// and those taken, are compared with it. Compared with what was sent
    /// before, a chunk taken would send back what its import and export
    /// round off, over what the game built.
    pub fn synced(&mut self, map: World, taken: &[(i32, i32)]) {
        self.last = Some(map.clone());
        self.imported = Some(map);
        for c in taken {
            self.known.remove(c);
            self.rebased.insert(*c);
        }
    }

    /// The last send that compared chunk `c`; 0 for none: what the game
    /// writes of it before it had that send is older than the map.
    pub fn sent_to(&self, c: (i32, i32)) -> u64 {
        self.known.get(&c).copied().unwrap_or(0)
    }

    /// The next send, of the map as it is now, once its land is imported.
    pub fn send(&self, map: World, options: ExportOptions) -> Option<ToSend> {
        Some(ToSend { seq: self.request.seq, n: self.sends + 1, dir: self.dir().to_owned(), last: self.last.clone()?, imported: self.imported.clone()?, known: self.known.keys().copied().collect(), rebased: self.rebased.iter().copied().collect(), map, options })
    }

    /// A send made: the next is of what changes since.
    pub fn done(&mut self, sent: Sent) {
        if sent.seq != self.request.seq {
            return;
        }
        if sent.stats.is_some() {
            self.sends = sent.n;
            // Told: no sync comes in while a send is made, so these are the ones it named.
            self.rebased.clear();
        }
        self.known.extend(sent.compared.into_iter().map(|c| (c, sent.n)));
        self.last = Some(sent.map);
    }

    /// The steps of the map's history the game asked for since last read:
    /// as many undos when more than zero, redos when less.
    pub fn history_steps(&mut self) -> i64 {
        let file = self.dir().join("history.json");
        let modified = std::fs::metadata(&file).and_then(|m| m.modified()).ok();
        if modified == self.back.1 {
            return 0;
        }
        self.back.1 = modified;
        let Some(asked) = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice::<History>(&b).ok()).filter(|h| h.seq == self.request.seq) else { return 0 };
        let steps = asked.back - self.back.0;
        self.back.0 = asked.back;
        steps
    }

    /// The game started receiving land for Massif, looked for once a
    /// second while no job follows it: its folder, and the flag the job
    /// clears once over.
    pub fn incoming(&mut self) -> Option<(PathBuf, std::sync::Arc<std::sync::atomic::AtomicBool>)> {
        use std::sync::atomic::Ordering::Relaxed;
        if self.following.load(Relaxed) || self.incoming_checked.elapsed() < Duration::from_secs(1) {
            return None;
        }
        self.incoming_checked = Instant::now();
        receiving(self.dir())?;
        self.following.store(true, Relaxed);
        Some((self.dir().to_owned(), self.following.clone()))
    }

    fn dir(&self) -> &Path {
        self.file.parent().unwrap_or(Path::new("."))
    }

    /// How long until where Massif looks may go to the game again; `None`:
    /// now.
    pub fn view_wait(&self) -> Option<Duration> {
        let since = self.shown?.1.elapsed();
        (since < VIEW_EVERY).then(|| VIEW_EVERY - since)
    }

    /// Whether the game's Live collab is on (`live.on`, which it writes
    /// every second).
    pub fn live_on(&self) -> bool {
        std::fs::metadata(self.dir().join("live.on")).and_then(|m| m.modified()).is_ok_and(|at| at.elapsed().unwrap_or_default() < LIVE_ALIVE)
    }

    /// A change of the map for the other editors, for the game to send on
    /// (`live-out/<seq>.mdlt`).
    pub fn live_send(&self, seq: u64, message: &[u8]) -> Result<(), String> {
        let dir = self.dir().join("live-out");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let file = dir.join(format!("{seq}.mdlt"));
        massif_core::atomic::write(&file, message, false).map_err(|e| massif_core::atomic::describe(&e, &file))
    }

    /// What came from the server since last read, in its order, taken from
    /// `live-in`.
    pub fn live_incoming(&self) -> Vec<Incoming> {
        let mut files: Vec<(u64, PathBuf)> = std::fs::read_dir(self.dir().join("live-in"))
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|e| {
                let path = e.path();
                let n = path.file_stem()?.to_str()?.split('-').next()?.parse().ok()?;
                matches!(path.extension()?.to_str()?, "mdlt" | "ack").then_some((n, path))
            })
            .collect();
        files.sort_unstable();
        files
            .into_iter()
            .filter_map(|(_, path)| {
                let incoming = if path.extension()? == "ack" { Incoming::Own(path.file_stem()?.to_str()?.split_once('-')?.1.parse().ok()?) } else { Incoming::Other(std::fs::read(&path).ok()?) };
                std::fs::remove_file(&path).ok()?;
                Some(incoming)
            })
            .collect()
    }

    /// Another editor's changes put into the map: they are in the world
    /// already, written by their author, so the game is not to be sent them.
    /// The land they are compared with takes them too, and their chunks are
    /// compared from then on with it, as those synced from the world.
    pub fn live_taken(&mut self, deltas: &[TileDelta]) {
        for d in deltas {
            for map in [&mut self.last, &mut self.imported].into_iter().flatten() {
                massif_core::live::put(map, d, &Default::default());
            }
            for z in 0..TILE_CHUNKS {
                for x in 0..TILE_CHUNKS {
                    let c = (d.pos.x * TILE_CHUNKS + x, d.pos.z * TILE_CHUNKS + z);
                    self.known.remove(&c);
                    self.rebased.insert(c);
                }
            }
        }
    }

    /// Asks the game to send its player to the column at `x`, `z`
    /// (`teleport.json`, which the game takes and removes).
    /// What the game's server says of the player (`standing.json`, which
    /// the game writes as it learns it): none before it has.
    pub fn standing(&self) -> Option<Standing> {
        serde_json::from_slice(&std::fs::read(self.dir().join("standing.json")).ok()?).ok()
    }

    pub fn teleport(&self, x: i32, z: i32) {
        // shortcut: a failed write (the game's folder gone) is not said; the menu item would simply do nothing.
        let _ = massif_core::atomic::write(&self.dir().join("teleport.json"), format!(r#"{{"x": {x}, "z": {z}}}"#).as_bytes(), false);
    }

    /// Tells the game where Massif looks, in `view.json`, when it moved or
    /// to say Massif is still there; how long until it is to be told again.
    pub fn show(&mut self, pov: Pov) -> Duration {
        if let Some((p, at)) = self.shown
            && p == pov
            && at.elapsed() < VIEW_ALIVE
        {
            return VIEW_ALIVE - at.elapsed();
        }
        // shortcut: a write that fails (the game's folder gone) is tried again at the next move, unsaid.
        if let Ok(json) = serde_json::to_vec(&pov) {
            let _ = massif_core::atomic::write(&self.dir().join("view.json"), &json, false);
        }
        self.shown = Some((pov, Instant::now()));
        VIEW_ALIVE
    }

    /// A new request the game wrote since (G pressed again), looked for
    /// once a second; the same `seq` over a wider area when the game's Whole
    /// world sent only the chunks new or changed into the land already here.
    pub fn poll(&mut self) -> Option<(PathBuf, Request)> {
        if self.checked.elapsed() < Duration::from_secs(1) {
            return None;
        }
        self.checked = Instant::now();
        let modified = std::fs::metadata(&self.file).and_then(|m| m.modified()).ok();
        if modified == self.modified {
            return None;
        }
        self.modified = modified;
        let request = Request::read(&self.file).ok()?;
        (request.seq != self.request.seq || request.area != self.request.area).then(|| (self.file.clone(), request))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_reads_and_a_new_one_is_seen() {
        let dir = std::env::temp_dir().join(format!("massif-link-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("request.massiflink");
        let write = |seq: u64| std::fs::write(&file, format!(r#"{{"seq": {seq}, "world": "C:/saves/New World", "dimension": "the_nether", "area": [-16, -16, 15, 15], "version": "26.3"}}"#)).unwrap();
        write(1);
        assert!(is_request(&file));
        let request = Request::read(&file).unwrap();
        assert_eq!((request.seq, request.kind(), request.area), (1, DimensionKind::Nether, [-16, -16, 15, 15]));
        // Sends a Massif made before on the same request: the next goes on
        // after them.
        std::fs::create_dir_all(dir.join("sent-1-4")).unwrap();
        std::fs::create_dir_all(dir.join("sent-12-9")).unwrap();
        let mut link = Link::new(file.clone(), request);
        assert_eq!(link.sends, 4);
        // Written again by the game: seen once a second has gone by.
        write(2);
        link.checked -= Duration::from_secs(2);
        link.modified = None;
        assert_eq!(link.poll().map(|(_, r)| r.seq), Some(2));
        // Nothing new: nothing seen.
        link.checked -= Duration::from_secs(2);
        assert_eq!(link.poll(), None);
        // Where Massif looks: written, then not again until it moves and a
        // tenth of a second has gone by.
        let pov = Pov { eye: [-800.5, 300.0, -400.5], target: [-790.5, 70.0, -380.5], area: Some([-1000.0, -600.0, -600.0, -200.0]), center: None, every: 0, limit: 200 };
        assert_eq!(link.view_wait(), None);
        assert_eq!(link.show(pov), VIEW_ALIVE);
        let seen: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join("view.json")).unwrap()).unwrap();
        assert_eq!((seen["eye"][1].as_f64(), seen["area"][3].as_f64()), (Some(300.0), Some(-200.0)));
        assert!(link.view_wait().is_some());
        assert!(link.show(pov) < VIEW_ALIVE);
        // The game's Undo and Redo: the steps asked since last read, once.
        let history = |seq: u64, back: i64| std::fs::write(dir.join("history.json"), format!(r#"{{"seq": {seq}, "back": {back}}}"#)).unwrap();
        history(1, 2);
        assert_eq!(link.history_steps(), 2);
        assert_eq!(link.history_steps(), 0);
        history(1, 1);
        link.back.1 = None;
        assert_eq!(link.history_steps(), -1);
        // Another request's, or asked before Massif opened on it again:
        // nothing to do.
        history(7, 5);
        link.back.1 = None;
        assert_eq!(link.history_steps(), 0);
        history(1, 3);
        assert_eq!(Link::new(file.clone(), link.request.clone()).history_steps(), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The land the game receives is seen once, followed, and cancelled
    /// with `cancel.json` naming its request.
    #[test]
    fn the_land_coming_in_is_followed_and_cancelled() {
        let dir = std::env::temp_dir().join(format!("massif-link-progress-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("request.massiflink");
        std::fs::write(&file, r#"{"seq": 3, "world": "C:/saves/New World", "dimension": "overworld", "area": [0, 0, 31, 31], "version": "26.3"}"#).unwrap();
        let mut link = Link::new(file.clone(), Request::read(&file).unwrap());
        link.incoming_checked -= Duration::from_secs(2);
        assert!(link.incoming().is_none(), "nothing coming");
        std::fs::write(dir.join("progress.json"), r#"{"seq": 5, "sent": 64, "total": 1089}"#).unwrap();
        link.incoming_checked -= Duration::from_secs(2);
        let (at, following) = link.incoming().unwrap();
        link.incoming_checked -= Duration::from_secs(2);
        assert!(link.incoming().is_none(), "followed once");
        let progress = Progress::default();
        progress.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        assert!(follow_receiving(&at, &progress));
        assert_eq!(progress.done.load(std::sync::atomic::Ordering::Relaxed), 64);
        assert_eq!(std::fs::read_to_string(dir.join("cancel.json")).unwrap(), r#"{"seq": 5}"#);
        following.store(false, std::sync::atomic::Ordering::Relaxed);
        // All in: the game removed the file, nothing to follow.
        std::fs::remove_file(dir.join("progress.json")).unwrap();
        assert!(!follow_receiving(&at, &Progress::default()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The session's files: on while the game says so; what comes is read
    /// once, in the server's order.
    #[test]
    fn live_files_go_and_come_in_order() {
        let dir = std::env::temp_dir().join(format!("massif-link-live-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("live-in")).unwrap();
        let file = dir.join("request.massiflink");
        std::fs::write(&file, r#"{"seq": 3, "world": "C:/saves/New World", "dimension": "overworld", "area": [0, 0, 31, 31], "version": "26.3"}"#).unwrap();
        let link = Link::new(file.clone(), Request::read(&file).unwrap());
        assert!(!link.live_on());
        std::fs::write(dir.join("live.on"), "").unwrap();
        assert!(link.live_on());
        link.live_send(4, b"change").unwrap();
        assert_eq!(std::fs::read(dir.join("live-out/4.mdlt")).unwrap(), b"change");
        std::fs::write(dir.join("live-in/10-4.ack"), "").unwrap();
        std::fs::write(dir.join("live-in/9.mdlt"), "theirs").unwrap();
        std::fs::write(dir.join("live-in/11.tmp"), "half").unwrap();
        assert_eq!(link.live_incoming(), vec![Incoming::Other(b"theirs".to_vec()), Incoming::Own(4)]);
        assert_eq!(link.live_incoming(), vec![]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A send writes the tiles changed since the last and their neighbours,
    /// names the chunks to compare, and the land as imported of those the
    /// game meets for the first time only.
    #[test]
    fn a_send_writes_what_changed_and_the_land_as_imported_once() {
        use massif_core::generate::{GenParams, generate};
        let dir = std::env::temp_dir().join(format!("massif-link-send-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("request.massiflink");
        std::fs::write(&file, r#"{"seq": 3, "world": "C:/saves/New World", "dimension": "overworld", "area": [0, 0, 31, 31], "version": "26.3"}"#).unwrap();
        let mut link = Link::new(file.clone(), Request::read(&file).unwrap());
        let mut map = generate(&GenParams { tiles_x: 4, tiles_z: 4, seed: 5, ..GenParams::default() });
        let options = link.request.export_options(&map, ExportOptions { settle_water: false, ..ExportOptions::default() }).unwrap();
        let read = |p: &Path| serde_json::from_slice::<serde_json::Value>(&std::fs::read(p).unwrap()).unwrap();
        let cold = map.snapshot();
        assert!(link.send(cold.clone(), options.clone()).is_none(), "nothing imported yet");
        link.imported(cold.clone());
        // Nothing changed: nothing written, nothing told.
        let sent = link.send(cold, options.clone()).unwrap().run(&Progress::default()).unwrap();
        assert!(sent.stats.is_none());
        link.done(sent);
        assert_eq!(link.sends, 0);
        assert!(!dir.join("sent.json").exists());
        // A tile raised: it and its neighbours written; its chunks and those
        // around compared, with the land as imported of all of them.
        let corner = map.dims[0].ground().positions().min_by_key(|p| (p.z, p.x)).unwrap();
        let pos = corner.offset(1, 1);
        let raise = |map: &mut World, h: f32| {
            let tile = map.dims[0].ground_mut().tile_mut(pos).unwrap();
            (0..massif_core::TILE_AREA).for_each(|i| tile.top.set(i, h));
        };
        raise(&mut map, 90.0);
        let sent = link.send(map.snapshot(), options.clone()).unwrap().run(&Progress::default()).unwrap();
        assert_eq!(sent.stats.as_ref().map(|s| s.tiles.len()), Some(9));
        link.done(sent);
        assert_eq!(link.sends, 1);
        let told = read(&dir.join("sent.json"));
        assert_eq!(told, read(&dir.join("sent-3-1/send.json")));
        let m = (massif_anvil::chunk::object_reach(&map.registry).max(1) + 15) / 16;
        let (x, z) = (pos.x * TILE_CHUNKS, pos.z * TILE_CHUNKS);
        assert_eq!(told["chunks"], serde_json::json!([[x - m, z - m, x + 7 + m, z + 7 + m]]));
        assert_eq!(told["base"].as_str().map(PathBuf::from), Some(dir.join("base-3-1")));
        // The same tile again: the game knows its land already.
        raise(&mut map, 91.0);
        link.done(link.send(map.snapshot(), options.clone()).unwrap().run(&Progress::default()).unwrap());
        let told = read(&dir.join("sent.json"));
        assert_eq!(told["n"], 2);
        assert!(told["base"].is_null());
        assert_eq!(told["rebased"], serde_json::json!([]));
        // A chunk of it synced from the game: compared again from the land as taken in, which the next send names.
        assert_eq!(link.sent_to((x, z)), 2);
        link.synced(map.snapshot(), &[(x, z)]);
        assert_eq!(link.sent_to((x, z)), 0, "what the game writes of it from then on is newer than the map");
        raise(&mut map, 92.0);
        link.done(link.send(map.snapshot(), options.clone()).unwrap().run(&Progress::default()).unwrap());
        let told = read(&dir.join("sent.json"));
        assert_eq!((told["n"].as_u64(), &told["rebased"]), (Some(3), &serde_json::json!([[x, z]])));
        assert!(!told["base"].is_null(), "the chunk synced compared with the land as taken in");
        raise(&mut map, 93.0);
        link.done(link.send(map.snapshot(), options.clone()).unwrap().run(&Progress::default()).unwrap());
        assert_eq!(read(&dir.join("sent.json"))["rebased"], serde_json::json!([]), "named once");
        // The map's settings changed: all of it sent, compared in full.
        map.meta.sea_level += 1;
        link.done(link.send(map.snapshot(), options).unwrap().run(&Progress::default()).unwrap());
        let told = read(&dir.join("sent.json"));
        assert!(told["chunks"].is_null());
        assert!(!told["base"].is_null(), "the tiles not compared yet");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
