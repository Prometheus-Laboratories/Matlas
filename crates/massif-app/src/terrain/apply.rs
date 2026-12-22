//! Apply: the graph written into the map, everything its Map Output
//! carries, in one step that can be undone. A thread of its own makes the
//! terrain window after window (never the whole map at once), then the
//! geometry; the app writes each window as it comes into one open step of
//! the map's history, then what the graph puts underground (caves, cave
//! biomes, volumes) and its villages (structures and roads), and closes the
//! step. A dialog shows how far it is; Cancel takes back what was written.

use super::panel::TerrainPanel;
use crate::doc::Document;
use crate::theme::Palette;
use crate::widgets;
use massif_core::geometry::{Instances, Points, Splines};
use massif_core::graph::{ClimateTable, Extent, GroundWrite, Outputs, Painting};
use massif_core::{BlockRect, TILE_SIZE, TerrainId, TilePos};
use massif_terrain::compile::Compiled;
use massif_terrain::engine::Engine;
use massif_terrain::kernel::Geo;
use massif_terrain::space::Rect;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError, sync_channel};
use std::sync::Arc;
use std::time::Instant;

/// The side of a window, in blocks (a whole number of tiles).
pub const WINDOW: u32 = 1024;

/// What the thread sends.
enum Msg {
    /// A window of the terrain made: where its samples lie, what they are,
    /// the tiles of the map it writes.
    Window(Extent, Box<Outputs>, Vec<TilePos>),
    /// The Map Output's structures, roads and trees, once every window is
    /// sent.
    Geometry(Option<Instances>, Option<Splines>, Option<Points>),
    Failed(String),
}

/// Where Apply is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Terrain,
    Underground,
    Villages,
}

/// How far the making of the windows is: the engine's work on the window
/// under way, and the work the first window planned (all of it, and the
/// part simulations over the whole terrain weigh, found in the cache by
/// the next windows).
#[derive(Default)]
struct Gauge {
    meter: Arc<massif_terrain::engine::Meter>,
    first: (std::sync::atomic::AtomicU64, std::sync::atomic::AtomicU64),
    /// Nanoseconds the first window took.
    first_ns: std::sync::atomic::AtomicU64,
}

/// An Apply under way.
pub struct Applying {
    rx: Receiver<Msg>,
    cancel: Arc<AtomicBool>,
    made: Arc<AtomicUsize>,
    /// How far the window being made is, and what the first one weighed.
    gauge: Arc<Gauge>,
    /// Nanoseconds the thread took making the windows.
    making: Arc<std::sync::atomic::AtomicU64>,
    /// The share of the simulations' work that is refined window by window
    /// (0 when the map is no finer than the simulations).
    refined: f64,
    /// The most progress shown, in millionths: the bar never goes back.
    shown: std::sync::atomic::AtomicU32,
    timings: Timings,
    /// When the phase underground began.
    under_from: Option<Instant>,
    pub windows: usize,
    pub written: usize,
    pub phase: Phase,
    started: Instant,
    engine: Arc<Engine>,
    compiled: Arc<Compiled>,
    /// The folder pack paths are read from.
    folder: PathBuf,
    revision: u64,
    geometry: Option<(Option<Instances>, Option<Splines>)>,
    /// The Map Output's trees, from a Forest.
    trees: Option<Points>,
    /// What Apply has to say once done.
    notes: Vec<String>,
    /// Whether the graph makes heights (sculpted chunks on the old ground
    /// then go).
    heights: bool,
    /// The levels of rock written, by slot, made at the first window.
    levels: Option<Vec<usize>>,
    /// Over the map rather than into it: what the graph digs and raises
    /// goes into levels of their own (dug, raised), the map's ground left
    /// as it was. Their indices, made at the first window.
    over: bool,
    overlay: Option<(usize, usize)>,
    /// What went underground.
    under: Option<massif_terrain::underground::Applied>,
    /// The caves, cave biomes and volumes being worked out on a thread of
    /// their own, over the map as the ground now is.
    prepared: Option<Receiver<Result<massif_terrain::underground::Prepared, String>>>,
    /// The blocks edited by hand before anything was written, kept through
    /// the Apply (see [`massif_terrain::underground::HandEdits`]).
    kept: Option<massif_terrain::underground::HandEdits>,
    /// The part of the map written, when not all of it: a graph area's,
    /// or the map less its protected areas.
    clip: Option<Clip>,
    /// The engine's cache budget before Apply raised it, given back when
    /// Apply ends.
    budget: usize,
}

/// Where an Apply writes, when not over the whole map (see
/// [`massif_core::areas`]).
pub struct Clip {
    /// The area applied (0: the whole map, less its protected areas).
    pub area: u32,
    pub weights: Arc<massif_core::areas::Weights>,
    /// The ground as it was under the area, which the result blends into.
    pub base: Arc<std::collections::HashMap<TilePos, massif_core::tile::Tile>>,
}

/// The weights of the protected areas of `areas` together, if any.
pub fn protected(areas: &[Arc<massif_core::areas::GraphArea>], but: u32) -> Option<massif_core::areas::Weights> {
    let mut out: Option<massif_core::areas::Weights> = None;
    for a in areas.iter().filter(|a| a.kind == massif_core::areas::AreaKind::Protected && a.id != but) {
        let w = a.weights();
        out = Some(match out {
            // Kept from both: one less the product of what each lets in.
            Some(o) => {
                let lets = massif_core::areas::Weights::everywhere().without(&o).without(&w);
                massif_core::areas::Weights::everywhere().without(&lets)
            }
            None => w,
        });
    }
    out
}

/// How far round a placed building or wall Apply's land fades into the
/// land kept under it.
pub const SETTLEMENT_FADE: u32 = 6;

/// The weights Apply keeps the land of: the protected areas but `but`,
/// and the villages' buildings and walls (a locked village whole), each
/// with a fade of [`SETTLEMENT_FADE`] blocks round it.
pub fn kept(doc: &Document, but: u32) -> Option<massif_core::areas::Weights> {
    let dim = doc.dimension();
    let areas = protected(&dim.areas, but);
    let fade = SETTLEMENT_FADE as i32;
    let built = dim.settlements.coverage(fade).map(|c| massif_core::areas::Weights::of(&c, SETTLEMENT_FADE, massif_core::areas::Falloff::Smooth));
    match (areas, built) {
        (Some(a), Some(b)) => {
            let lets = massif_core::areas::Weights::everywhere().without(&a).without(&b);
            Some(massif_core::areas::Weights::everywhere().without(&lets))
        }
        (a, b) => a.or(b),
    }
}

/// The weights area `id` of `doc`'s map writes with: its own, less the
/// protected areas and what the villages keep.
pub fn area_weights(doc: &Document, id: u32) -> Option<massif_core::areas::Weights> {
    let areas = &doc.dimension().areas;
    let area = areas.iter().find(|a| a.id == id)?;
    let w = area.weights();
    Some(match kept(doc, id) {
        Some(p) => w.without(&p),
        None => w,
    })
}

/// How much further out an eroded border's result reaches before it is
/// blended (see [`border_graph`]): the graph blends itself into the map,
/// so the writer takes it almost whole, past the first blocks of the
/// border.
pub const ERODED_REACH: f32 = 20.0;

/// How much deeper than the water cut them the border's valleys are made.
const INCISION: f32 = 2.5;

/// The prefix of the nodes [`border_graph`] adds.
const BORDER: &str = "area_border_";

/// `graph` as an area with an eroded border applies it: its Map Outputs'
/// height set in the map around it by the area's falloff (the Map node's
/// map, as it was under the area), then carved by running water over the
/// area's whole square, the map outside it included, so that the area's
/// slopes drain out through the border into the map's valleys. The cut is
/// taken whole across the border band (the Map node's Border), fading to
/// nothing at the outline and where the area is whole: the graph's own
/// relief in the middle, valleys going on from it across the border. The
/// graph unchanged when it makes no height. The valleys' widths are the
/// map's blocks: `scale` is the map's blocks a block of the terrain.
pub fn border_graph(graph: &massif_terrain::model::Graph, scale: f64) -> massif_terrain::model::Graph {
    use massif_terrain::model::Node;
    let mut g = graph.clone();
    let outs: Vec<String> = g.nodes.iter().filter(|(_, n)| n.kind == "output.map" && n.inputs.contains_key("height")).map(|(k, _)| k.clone()).collect();
    for (k, out) in outs.iter().enumerate() {
        let src = g.nodes[out].inputs["height"].clone();
        let id = |name: &str| format!("{BORDER}{k}_{name}");
        let node = |kind: &str, inputs: &[(&str, String)], params: &[(&str, serde_json::Value)]| {
            let mut n = Node::new(kind);
            n.inputs = inputs.iter().map(|(a, b)| (a.to_string(), b.clone())).collect();
            n.params = params.iter().map(|(a, b)| (a.to_string(), b.clone())).collect();
            n
        };
        let map = id("map");
        g.nodes.insert(map.clone(), node("input.map", &[], &[]));
        // The graph's relief set in the map's, by the area's falloff.
        g.nodes.insert(id("set"), node("combine.blend", &[("a", format!("{map}.height")), ("b", src.clone()), ("mask", format!("{map}.area"))], &[("mode", "replace".into())]));
        // Carved by rivers, down from the relief as it is (nothing rebuilt).
        g.nodes.insert(id("carved"), node("erosion.stream", &[("height", id("set"))], &[("rebuild", 0.0.into()), ("strength", 6.0.into()), ("iterations", 400.into()), ("channel", (8.0 / scale).into()), ("talus", 40.0.into())]));
        // What the water cut, less the broad lowering around (its blur):
        // the valleys alone, never a rise.
        g.nodes.insert(id("cut"), node("combine.blend", &[("a", id("carved")), ("b", id("set"))], &[("mode", "subtract".into())]));
        g.nodes.insert(id("broad"), node("adjust.blur", &[("in", id("cut"))], &[("radius", (24.0 / scale).into())]));
        g.nodes.insert(id("valleys"), node("combine.blend", &[("a", id("cut")), ("b", id("broad"))], &[("mode", "subtract".into())]));
        g.nodes.insert(id("zero"), node("pattern.constant", &[], &[("value", 0.0.into())]));
        g.nodes.insert(id("below"), node("combine.blend", &[("a", id("valleys")), ("b", id("zero"))], &[("mode", "min".into())]));
        // Deepened, so that the valleys read in blocks.
        g.nodes.insert(id("deeper"), node("pattern.constant", &[], &[("value", INCISION.into())]));
        g.nodes.insert(id("incised"), node("combine.blend", &[("a", id("below")), ("b", id("deeper"))], &[("mode", "multiply".into())]));
        // Taken whole across the border band.
        g.nodes.insert(id("height"), node("combine.blend", &[("a", id("set")), ("b", id("incised")), ("mask", format!("{map}.border"))], &[("mode", "add".into())]));
        g.nodes.get_mut(out).expect("listed").inputs.insert("height".into(), id("height"));
    }
    g
}

/// Whether area `area` of `doc`'s map has an eroded border.
pub fn erodes(doc: &Document, area: Option<u32>) -> bool {
    area.and_then(|id| doc.dimension().areas.iter().find(|a| a.id == id)).is_some_and(|a| a.erode && a.border > 0)
}

/// Where a graph's terrain lies: over area `area`'s square (see
/// [`massif_core::areas::GraphArea::square`]) or, without one, the map's,
/// stretched over it or at its own scale (see
/// [`massif_terrain::world::place`]). Its size is its own either way.
pub fn space_for(doc: &Document, graph: &massif_terrain::model::Graph, area: Option<u32>) -> massif_terrain::space::Space {
    let mut space = massif_terrain::world::space_of(&doc.world, doc.dim, graph);
    if let Some(a) = area.and_then(|id| doc.dimension().areas.iter().find(|a| a.id == id)) {
        let (x0, z0, side) = a.square();
        massif_terrain::world::place(&mut space, x0, z0, x0 + side as i32, z0 + side as i32, graph.terrain.at_scale);
    }
    space
}

/// Where Apply's time went, in seconds: the thread making the windows'
/// terrain, the interface's thread writing them, what goes underground,
/// the villages, the step closed.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Timings {
    pub make: f64,
    pub write: f64,
    pub underground: f64,
    pub villages: f64,
    /// Growing and standing the trees of a Forest.
    pub forest: f64,
    pub commit: f64,
}

/// What Apply did, to say.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Done {
    pub windows: usize,
    pub seconds: f64,
    pub timings: Timings,
    pub caves: massif_terrain::underground::Applied,
    pub villages: usize,
    /// Trees a Forest stood.
    pub trees: usize,
    pub notes: Vec<String>,
}

impl Done {
    /// What Apply did, in a sentence.
    pub fn summary(&self) -> String {
        let mut text = t!("Applied the terrain graph in {s} s", s = format!("{:.1}", self.seconds));
        match self.caves.cave_layers {
            0 => {}
            1 => text.push_str(t!(", a cave layer")),
            n => text.push_str(&t!(", {n} cave layers", n = n)),
        }
        if self.caves.chunks > 0 {
            text.push_str(&t!(", {n} sculpted chunks", n = self.caves.chunks));
        }
        match self.villages {
            0 => {}
            1 => text.push_str(t!(", a village")),
            n => text.push_str(&t!(", {n} villages", n = n)),
        }
        if self.trees > 0 {
            text.push_str(&t!(", {n} trees", n = self.trees));
        }
        if let Some(first) = self.notes.first() {
            text.push_str(&format!(" · {first}"));
        }
        text
    }
}

impl Applying {
    /// Starts writing `graph` (the document's) over `doc`'s map: the step
    /// of the map's history opens, the thread starts.
    /// `over`: over the map, its ground left as it is (see `over`).
    /// `area`: the graph area to write (see [`massif_core::areas`]); none,
    /// the whole map less its protected areas.
    #[allow(clippy::too_many_arguments)]
    pub fn start(engine: Arc<Engine>, graph: &massif_terrain::model::Graph, doc: &mut Document, env: Arc<dyn massif_terrain::kernel::Env>, revision: u64, over: bool, area: Option<u32>) -> Result<Self, String> {
        let eroded = erodes(doc, area);
        let space = space_for(doc, graph, area);
        let wrapped;
        let graph = if eroded {
            wrapped = border_graph(graph, space.scale);
            &wrapped
        } else {
            graph
        };
        let sim = space.size.min(4096);
        let (c, diags) = massif_terrain::compile::compile_in(graph, space, sim, env);
        if let Some(d) = diags.iter().find(|d| d.severity == massif_terrain::compile::Severity::Error) {
            return Err(d.to_string());
        }
        let Some(_) = c.map_output() else { return Err(t!("The graph has no Map Output: add one (the button over the graph) for Apply to write into the map").to_owned()) };
        let compiled = Arc::new(c);
        let heights = compiled.output("height").is_some();
        // Where it writes: the area, less the protected areas; the whole
        // map less them; or all of it.
        let clip = match area {
            Some(id) => {
                let weights = area_weights(doc, id).ok_or_else(|| t!("The graph area is gone").to_owned())?;
                // An eroded border's result meets the map itself: taken
                // whole sooner.
                Some((id, if eroded { weights.boosted(ERODED_REACH) } else { weights }))
            }
            None => kept(doc, 0).map(|p| (0, massif_core::areas::Weights::everywhere().without(&p))),
        };
        let folder = doc.path.as_ref().and_then(|p| p.parent().map(|d| d.to_path_buf())).unwrap_or_default();
        let cancel = Arc::new(AtomicBool::new(false));
        let made = Arc::new(AtomicUsize::new(0));
        // A terrain stretched over the map covers a square as wide as the
        // map's longer side: on a map longer than wide, only the windows
        // over the map are made and only its tiles written, so that the map
        // keeps its shape. A terrain at its own scale fills its square.
        let only = match (graph.terrain.at_scale, area, doc.dimension().bounds()) {
            (false, None, Some(_)) => Some(massif_terrain::world::map_rect(doc.dimension())),
            _ => None,
        };
        let cells = windows_of(&compiled.space, only);
        let windows = cells.len();
        // Two windows waiting at most: memory stays at a few windows.
        let (tx, rx) = sync_channel::<Msg>(2);
        let kept = Some(massif_terrain::underground::HandEdits::capture_in(&compiled, doc.dimension(), clip.as_ref().map(|c| &c.1)));
        doc.history.begin(if area.is_some() { t!("Apply the graph area") } else { t!("Apply the terrain graph") }, doc.dim);
        // An area keeps the ground under it as it was before its first
        // Apply: the result blends into that again.
        let clip = clip.map(|(id, weights)| {
            let mut base = std::collections::HashMap::new();
            if id != 0 {
                let space = compiled.space;
                let (x1, z1) = space.world_end();
                let square = BlockRect::new(space.x0, space.z0, x1, z1);
                let reached = weights.tiles_in(square.tiles());
                let dim = doc.dim;
                let ground = doc.world.dims[dim].ground_mut();
                let blobs: Vec<(TilePos, Option<massif_core::level::Blob>)> = reached.iter().map(|&p| (p, ground.blob(p))).collect();
                let edit = &mut doc.history.edit(&mut doc.world, 0);
                let areas = edit.areas_mut();
                if let Some(k) = areas.iter().position(|a| a.id == id) {
                    let kept = areas[k].with_base(&reached, |p| blobs.iter().find(|b| b.0 == p).and_then(|b| b.1.clone()));
                    base = kept.base_tiles();
                    if kept != *areas[k] {
                        areas[k] = Arc::new(kept);
                    }
                }
            }
            Clip { area: id, weights: Arc::new(weights), base: Arc::new(base) }
        });
        // Past the simulations' level, every window of the map reads the
        // simulations' refinement windows around it, made again when the
        // cache let them go (a window of 2,304² of Caldera's erosion takes
        // 15 to 20 s): the cache holds as many as the computer can.
        let budget = engine.set_cache_budget(apply_budget(engine.cache_budget()));
        let making = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let gauge = Arc::new(Gauge::default());
        let refined = {
            let sims: Vec<_> = compiled.nodes.iter().filter(|n| n.broken.is_none() && matches!(n.spec.kernel, massif_terrain::registry::Kernel::Global { .. })).collect();
            if compiled.sim_lod() == 0 || sims.is_empty() { 0.0 } else { sims.iter().filter(|n| n.spec.refines_at(&n.params, massif_terrain::space::Space::spacing(compiled.sim_lod()))).count() as f64 / sims.len() as f64 }
        };
        let (e, c, stop, count, took, g) = (engine.clone(), compiled.clone(), cancel.clone(), made.clone(), making.clone(), gauge.clone());
        std::thread::Builder::new()
            .name("terrain apply".into())
            .spawn(move || {
                // A node that breaks says so, rather than Apply stopping
                // with no reason.
                let said = tx.clone();
                if let Err(why) = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(e, c, cells, tx, stop, count, took, g))) {
                    let why = why.downcast_ref::<String>().cloned().or_else(|| why.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
                    let _ = said.send(Msg::Failed(format!("{}: {why}", t!("The terrain could not be made"))));
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Applying { rx, cancel, made, gauge, making, refined, shown: Default::default(), timings: Timings::default(), under_from: None, windows, written: 0, phase: Phase::Terrain, started: Instant::now(), engine, compiled, folder, revision, geometry: None, trees: None, notes: Vec::new(), heights, levels: None, over: over && heights, overlay: None, under: None, prepared: None, kept, clip, budget })
    }

    /// Stops it: what was written is taken back.
    pub fn cancel(self, doc: &mut Document) {
        self.cancel.store(true, Ordering::Relaxed);
        doc.history.abandon(&mut doc.world);
    }

    /// How far it is, from 0 to 1.
    pub fn progress(&self) -> f32 {
        let windows = self.windows.max(1) as f64;
        let made = self.made.load(Ordering::Relaxed);
        let meter = &self.gauge.meter;
        // The first window makes the simulations over the whole terrain as
        // well: it weighs its work, the next ones their own. A sample of a
        // simulation takes about a hundred times as long as a sample of a
        // local node (measured: 21 s of Caldera's 22 at 4096² are its
        // simulations); past the simulations' level each window also
        // refines its share of them, a sixteenth of the whole run's work a
        // window of 1024² (the run being at 4096²).
        let (w1, g1) = match made {
            0 => (meter.total.load(Ordering::Relaxed), meter.whole.load(Ordering::Relaxed)),
            _ => (self.gauge.first.0.load(Ordering::Relaxed), self.gauge.first.1.load(Ordering::Relaxed)),
        };
        let (sims, local) = (100.0 * g1 as f64, w1.saturating_sub(g1) as f64);
        let next = local + self.refined * sims / 16.0;
        let first = if windows <= 1.0 || w1 == 0 { 1.0 / windows } else { (sims + local) / (sims + local + (windows - 1.0) * next.max(1.0)) };
        let within = if (made as f64) < windows { meter.fraction() as f64 } else { 0.0 };
        // Two windows made, by time: the first one's, and the mean of the
        // others'.
        let t1 = self.gauge.first_ns.load(Ordering::Relaxed) as f64;
        let took = self.making.load(Ordering::Relaxed) as f64;
        let rest = if windows > 1.0 { (1.0 - first) / (windows - 1.0) } else { 0.0 };
        let making = match made {
            0 => first * within,
            1 => first + rest * within,
            m if t1 > 0.0 && windows > 1.0 => {
                let rest = ((took - t1) / (m - 1) as f64).max(1.0);
                (took + rest * within) / (t1 + (windows - 1.0) * rest)
            }
            m => m as f64 / windows,
        }
        .min(1.0);
        // Making takes most of the time, writing on the interface's thread
        // the rest (as measured: 5.1 s and 0.6 s at 4096², 9.4 s and 3.1 s
        // at 8192², side by side).
        let terrain = (0.8 * making + 0.2 * self.written as f64 / windows) as f32;
        let p = match self.phase {
            Phase::Terrain => 0.85 * terrain.min(1.0),
            Phase::Underground => 0.88,
            Phase::Villages => 0.96,
        };
        let most = (p * 1e6) as u32;
        self.shown.fetch_max(most, Ordering::Relaxed).max(most) as f32 / 1e6
    }

    /// Writes what has come, for at most a few hundredths of a second:
    /// `Some` once it is all written (or failed: `Err`).
    pub fn step(&mut self, doc: &mut Document, blocks: &crate::blocks::BlockLibrary, lib: Option<&massif_structures::Library>) -> Option<Result<Done, String>> {
        let t0 = Instant::now();
        while self.phase == Phase::Terrain && t0.elapsed().as_millis() < 40 {
            match self.rx.try_recv() {
                Ok(Msg::Window(extent, mut outputs, tiles)) => {
                    let t = Instant::now();
                    crate::graph_kit::resolve_materials(doc, blocks, &mut outputs);
                    self.write_window(doc, blocks, &extent, &outputs, &tiles);
                    self.timings.write += t.elapsed().as_secs_f64();
                    self.written += 1;
                }
                Ok(Msg::Geometry(s, r, f)) => {
                    self.geometry = Some((s, r));
                    self.trees = f;
                    self.phase = Phase::Underground;
                    self.under_from = Some(Instant::now());
                    // What goes underground, worked out off the interface's
                    // thread on the map as its ground now is; written next.
                    let dim = doc.world.dims[doc.dim].snapshot();
                    let (engine, c, cancel) = (self.engine.clone(), self.compiled.clone(), self.cancel.clone());
                    let (tx, rx) = std::sync::mpsc::channel();
                    self.prepared = Some(rx);
                    let _ = std::thread::Builder::new().name("terrain apply underground".into()).spawn(move || {
                        let stop = move || cancel.load(Ordering::Relaxed);
                        let _ = tx.send(massif_terrain::underground::prepare(&engine, &c, &dim, &stop).map_err(|e| e.to_string()));
                    });
                    // The dialog shows the next phase before it runs.
                    return None;
                }
                Ok(Msg::Failed(e)) => {
                    doc.history.abandon(&mut doc.world);
                    return Some(Err(e));
                }
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Disconnected) => {
                    doc.history.abandon(&mut doc.world);
                    return Some(Err(t!("Apply stopped").to_owned()));
                }
            }
        }
        match self.phase {
            Phase::Terrain => None,
            Phase::Underground => {
                // Caves, cave biomes and volumes, on the ground as written.
                let reg = doc.world.registry.clone();
                let dim = doc.dim;
                let cancel = self.cancel.clone();
                let stop = move || cancel.load(Ordering::Relaxed);
                let prepared = match self.prepared.as_ref().map(|rx| rx.try_recv()) {
                    Some(Err(TryRecvError::Empty)) => return None,
                    Some(Ok(Ok(p))) => Some(p),
                    Some(Ok(Err(e))) => {
                        doc.history.abandon(&mut doc.world);
                        return Some(Err(e));
                    }
                    // No thread: worked out while writing.
                    _ => None,
                };
                self.prepared = None;
                let kept = self.kept.take();
                let scope = self.clip.as_ref().map(|c| massif_terrain::underground::Scope { area: c.area, weights: &c.weights });
                let under = massif_terrain::underground::apply_scoped(&self.engine, &self.compiled, &reg, &mut doc.history.edit(&mut doc.world, 0), prepared.as_ref(), kept, scope.as_ref(), &stop);
                match under {
                    Ok(u) => {
                        if u != Default::default() {
                            doc.caves_changed = true;
                        }
                        let _ = dim;
                        self.phase = Phase::Villages;
                        self.timings.underground = self.under_from.map_or(0.0, |t| t.elapsed().as_secs_f64());
                        self.under = Some(u);
                        None
                    }
                    Err(e) => {
                        doc.history.abandon(&mut doc.world);
                        Some(Err(e.to_string()))
                    }
                }
            }
            Phase::Villages => {
                let t = Instant::now();
                let villages = self.write_villages(doc, lib);
                self.timings.villages = t.elapsed().as_secs_f64();
                let t = Instant::now();
                let trees = self.write_forest(doc);
                self.timings.forest = t.elapsed().as_secs_f64();
                let t = Instant::now();
                doc.commit();
                doc.clamp_active_level();
                self.timings.commit = t.elapsed().as_secs_f64();
                self.timings.make = self.making.load(Ordering::Relaxed) as f64 / 1e9;
                let caves = self.under.take().unwrap_or_default();
                let notes: Vec<String> = std::mem::take(&mut self.notes);
                let seconds = self.started.elapsed().as_secs_f64();
                log::info!("terrain apply: {seconds:.2} s, {:?}", self.timings);
                Some(Ok(Done { windows: self.written, seconds, timings: self.timings, caves, villages, trees, notes }))
            }
        }
    }

    /// The sea Apply lays where the graph has no water of its own: the
    /// world's, none for a graph without a sea.
    fn sea(&self, doc: &Document) -> i32 {
        if self.compiled.space.has_sea() { doc.world.meta.sea_level } else { massif_core::tile::NO_FLUID as i32 }
    }

    /// One window of the terrain into the open step: its ground, rock,
    /// biomes, the old sculpted chunks over it gone.
    fn write_window(&mut self, doc: &mut Document, blocks: &crate::blocks::BlockLibrary, extent: &Extent, outputs: &Outputs, tiles: &[TilePos]) {
        if let Some(clip) = &self.clip {
            let (weights, base) = (clip.weights.clone(), clip.base.clone());
            let tiles = weights.tiles_in(tiles.iter().copied());
            if !tiles.is_empty() {
                self.write_blended(doc, blocks, extent, outputs, &tiles, &massif_core::areas::Blend { weights: &weights, base: &base });
            }
            return;
        }
        let palette = match &outputs.colors {
            Some((colors, set)) => crate::graph_kit::block_palette(doc, blocks, *set, colors),
            None => Vec::new(),
        };
        if self.levels.is_none() {
            self.levels = Some(crate::graph_kit::layer_levels(doc, &outputs.layers, false));
        }
        let seed = doc.world.meta.seed as u64;
        let sea = self.sea(doc);
        let grass = doc.world.registry.terrain_by_name("Grass").unwrap_or(TerrainId::ROCK);
        let climate = ClimateTable::new(&doc.world.registry);
        let paint = Painting { palette: &palette, climate: Some(&climate) };
        if self.over {
            // Over the map: the tiles it adds take the graph's ground, the
            // others keep theirs, what the graph digs and raises going into
            // levels of their own, the map's surfaces painted.
            if self.overlay.is_none() {
                self.overlay = crate::graph_kit::overlay_levels(doc, true);
            }
            let (dug, raised) = self.overlay.expect("made above");
            let own: Vec<String> = (1..=4).map(|k| massif_core::graph::LayerOut::level_name("", k)).collect();
            let missing: Vec<TilePos> = tiles.iter().copied().filter(|p| !doc.dimension().ground().contains(*p)).collect();
            if !missing.is_empty() {
                let edit = &mut doc.history.edit(&mut doc.world, 0);
                massif_core::graph::apply(edit, extent, outputs, seed, &paint, &GroundWrite { tiles: &missing, create: true, map: None, sea, blank: grass });
            }
            for (index, side) in [(dug, massif_core::graph::Overlay::Dug), (raised, massif_core::graph::Overlay::Raised)] {
                let edit = &mut doc.history.edit(&mut doc.world, index);
                massif_core::graph::apply_overlay(edit, side, extent, outputs, seed, &paint, &own, tiles);
            }
            let painted: Vec<usize> = doc.dimension().levels.iter().enumerate().filter(|(k, l)| *k == 0 || massif_core::graph::reads_level(l, &own)).map(|(k, _)| k).collect();
            for index in painted {
                let edit = &mut doc.history.edit(&mut doc.world, index);
                massif_core::graph::paint_surface(edit, extent, outputs, seed, &paint, tiles);
            }
            if outputs.biomes.is_some() {
                let edit = &mut doc.history.edit(&mut doc.world, 0);
                massif_core::graph::apply_biomes(edit, extent, outputs, &climate, tiles);
            }
        } else {
            let write = GroundWrite { tiles, create: true, map: None, sea, blank: grass };
            let edit = &mut doc.history.edit(&mut doc.world, 0);
            massif_core::graph::apply(edit, extent, outputs, seed, &paint, &write);
            if self.heights {
                edit.clear_voxels(tiles);
            }
            if outputs.biomes.is_some() {
                massif_core::graph::apply_biomes(edit, extent, outputs, &climate, tiles);
            }
        }
        let levels = self.levels.clone().unwrap_or_default();
        for (layer, index) in outputs.layers.iter().zip(&levels) {
            let layer_palette = match &layer.colors {
                Some((colors, set)) => crate::graph_kit::block_palette(doc, blocks, *set, colors),
                None => Vec::new(),
            };
            let edit = &mut doc.history.edit(&mut doc.world, *index);
            massif_core::graph::apply_layer(edit, extent, layer, seed, &layer_palette, grass, tiles);
        }
    }

    /// [`Self::write_window`] kept to a part of the map: what is outside
    /// left as it is, what is across the border blended into it.
    fn write_blended(&mut self, doc: &mut Document, blocks: &crate::blocks::BlockLibrary, extent: &Extent, outputs: &Outputs, tiles: &[TilePos], blend: &massif_core::areas::Blend) {
        let palette = match &outputs.colors {
            Some((colors, set)) => crate::graph_kit::block_palette(doc, blocks, *set, colors),
            None => Vec::new(),
        };
        if self.levels.is_none() {
            self.levels = Some(crate::graph_kit::layer_levels(doc, &outputs.layers, false));
        }
        let seed = doc.world.meta.seed as u64;
        let sea = self.sea(doc);
        let grass = doc.world.registry.terrain_by_name("Grass").unwrap_or(TerrainId::ROCK);
        let climate = ClimateTable::new(&doc.world.registry);
        let paint = Painting { palette: &palette, climate: Some(&climate) };
        let write = GroundWrite { tiles, create: true, map: None, sea, blank: grass };
        let edit = &mut doc.history.edit(&mut doc.world, 0);
        massif_core::graph::apply_blended(edit, extent, outputs, seed, &paint, &write, Some(blend));
        if self.heights {
            // What was sculpted where the ground is written anew goes;
            // across the border, it stays (and follows the ground).
            let size = massif_core::voxel::SIZE;
            let whole: Vec<massif_core::voxel::ChunkPos> = tiles
                .iter()
                .flat_map(|t| edit.dim().voxels.in_tile(*t).map(|(p, _)| p).collect::<Vec<_>>())
                .filter(|p| {
                    let (x0, _, z0) = p.origin();
                    (0..size).all(|k| (0..size).all(|i| blend.weight(x0 + i, z0 + k) >= 1.0))
                })
                .collect();
            edit.remove_chunks(&whole);
        }
        if outputs.biomes.is_some() {
            massif_core::graph::apply_biomes_blended(edit, extent, outputs, &climate, tiles, Some(blend));
        }
        let levels = self.levels.clone().unwrap_or_default();
        for (layer, index) in outputs.layers.iter().zip(&levels) {
            let layer_palette = match &layer.colors {
                Some((colors, set)) => crate::graph_kit::block_palette(doc, blocks, *set, colors),
                None => Vec::new(),
            };
            let edit = &mut doc.history.edit(&mut doc.world, *index);
            massif_core::graph::apply_layer_blended(edit, extent, layer, seed, &layer_palette, grass, tiles, Some(blend));
        }
    }

    /// The graph's villages: laid on the ground as written, the graph's
    /// earlier ones replaced, those placed by hand kept. Gives how many.
    fn write_villages(&mut self, doc: &mut Document, lib: Option<&massif_structures::Library>) -> usize {
        let area = self.clip.as_ref().map_or(0, |c| c.area);
        let Some((Some(mut structures), roads)) = self.geometry.take() else {
            // No structures: those the graph laid before go.
            let edit = &mut doc.history.edit(&mut doc.world, 0);
            massif_structures::village::graph::apply_graph_of(edit, &[], area);
            return 0;
        };
        // Kept to the part of the map written: what stands at least half
        // inside.
        if let Some(c) = &self.clip {
            structures.items.retain(|i| c.weights.get(i.origin[0], i.origin[2]) >= 0.5);
        }
        let roads = roads.unwrap_or_default();
        let packs: Vec<PathBuf> = self
            .compiled
            .nodes
            .iter()
            .filter(|n| n.spec.id.starts_with("village."))
            .filter_map(|n| n.spec.param("pack").map(|_| n.params.text("pack").to_owned()))
            .filter(|p| !p.is_empty())
            .map(|p| {
                let p = PathBuf::from(p);
                if p.is_relative() { self.folder.join(p) } else { p }
            })
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect();
        let (themes, unread) = massif_structures::village::graph::themes_of(&packs);
        self.notes.extend(unread);
        let first = massif_core::structures::next_id(&doc.dimension().structures);
        let seed = doc.world.meta.seed as u64;
        let laid = {
            let ground = massif_structures::ground::MapGround::new(&doc.world, doc.dim);
            massif_structures::village::graph::lay_graph(lib, &massif_structures::village::lay::DiskPlans::default(), &ground, &structures, &roads, &themes, seed, first, self.revision)
        };
        match laid {
            Ok((built, notes)) => {
                self.notes.extend(notes);
                let edit = &mut doc.history.edit(&mut doc.world, 0);
                massif_structures::village::graph::apply_graph_of(edit, &built, area);
                built.len()
            }
            Err(e) => {
                self.notes.push(e);
                0
            }
        }
    }
}

impl Applying {
    /// The graph's trees: each species of the Forest feeding the Map
    /// Output grown with the tree generator (its variants become objects
    /// of an object layer of its own, made again each time), then stood at
    /// their trunks, replacing the trees the graph stood before over the
    /// part of the map written. Gives how many.
    fn write_forest(&mut self, doc: &mut Document) -> usize {
        let points = self.trees.take().map(|p| on_its_ground(&self.compiled, p, &doc.world, doc.dim));
        let made = points.as_ref().map(|p| forest_trees(&self.compiled, p, &doc.world.registry, doc.world.meta.seed as u64));
        let mut forest = (*doc.dimension().forest).clone();
        // The graph's trees over the part written go.
        match &self.clip {
            Some(c) => forest.retain(|t| c.weights.get(t.x, t.z) < 0.5),
            None => forest = Default::default(),
        }
        let mut count = 0;
        let mut floor = None;
        if let Some((mut reg, mut trees)) = made {
            if let Some(c) = &self.clip {
                trees.retain(|t| c.weights.get(t.x, t.z) >= 0.5);
            }
            count = trees.len();
            forest.extend(massif_core::forest::Forest::new(trees));
            if let Some(p) = &points {
                let sea = self.sea(doc);
                floor = forest_floor(&self.compiled, p, &mut reg, doc.world.meta.seed as u64, sea);
            }
            doc.history.set_settings(&mut doc.world, None, Some(reg));
        }
        let edit = &mut doc.history.edit(&mut doc.world, 0);
        edit.set_forest(forest);
        // The forest's floor, around the trunks kept.
        if let Some((mut trunks, floor, ours, bushes)) = floor {
            let clip = self.clip.as_ref().map(|c| c.weights.clone());
            if let Some(w) = &clip {
                trunks.retain(|t| w.get(t.x as i32, t.z as i32) >= 0.5);
            }
            let inside = move |x: i32, z: i32| clip.as_ref().is_none_or(|w| w.get(x, z) >= 0.5);
            massif_core::undergrowth::lay(edit, &trunks, &floor, &inside, &ours, &bushes);
        }
        count
    }
}

/// The trees of `points` (the Forest feeding the Map Output's) that may
/// stand where they are, by the Forest's Grows on: the block at the top of
/// the ground of dimension `dim` of `world`, as written, under their
/// trunks and around them.
pub fn on_its_ground(c: &Compiled, mut points: Points, world: &massif_core::world::World, dim: usize) -> Points {
    let Some(node) = c.output("forest").map(|o| massif_terrain::engine::resolve(c, o).0).map(|n| &c.nodes[n]).filter(|n| n.spec.id == "points.forest") else { return points };
    let rule = massif_terrain::forest::grows_on(&node.params);
    if rule.is_any() {
        return points;
    }
    let mut crowns = [4.0f32; massif_terrain::forest::SPECIES];
    for s in massif_terrain::forest::species_of(&node.params, |k| massif_core::species::find(&world.registry.species, k)) {
        crowns[s.slot] = s.crown();
    }
    let mut tops = massif_core::soil::Tops::new(&world.dims[dim], &world.registry, world.meta.seed);
    points.items.retain(|p| {
        let (x, z) = (p.pos[0].floor() as i32, p.pos[2].floor() as i32);
        rule.keeps(x, z, crowns[massif_terrain::forest::slot_of(p)] * p.scale, |x, z| tops.at(x, z))
    });
    points
}

/// A forest's floor: its trunks, the floor, the covers and the sub-canopy
/// layers a floor laid before may have left.
pub type ForestFloor = (Vec<massif_core::undergrowth::Trunk>, massif_core::undergrowth::Floor, Vec<u16>, Vec<u16>);

/// The floor of the Forest feeding the Map Output, around the trunks of
/// `points`: each trunk with the reach of its species' crown and the
/// climate it stands in, the floor's plants installed in `reg` as covers,
/// its bushes as a sub-canopy layer, and the covers and layers a floor
/// laid before may have left (to take off first). None when the Forest
/// grows no floor.
pub fn forest_floor(c: &Compiled, points: &Points, reg: &mut massif_core::registry::Registry, seed: u64, sea_level: i32) -> Option<ForestFloor> {
    use massif_core::undergrowth::{Floor, Plant, Trunk};
    let node = c.output("forest").map(|o| massif_terrain::engine::resolve(c, o).0).map(|n| &c.nodes[n]).filter(|n| n.spec.id == "points.forest")?;
    let p = &node.params;
    let (density, bushes) = (p.f("undergrowth").clamp(0.0, 1.0), p.f("bushes").clamp(0.0, 1.0));
    let mut plants = Vec::new();
    let mut ours = Vec::new();
    for k in 1..=massif_terrain::forest::FLOOR {
        let name = p.text(&format!("floor.{k}")).to_owned();
        if let Some(cover) = massif_core::populate::cover_named(&name, reg) {
            ours.push(cover);
            plants.push(Plant { cover, share: p.f(&format!("floor_share.{k}")).max(0.0), wet: p.f(&format!("floor_wet.{k}")).clamp(0.0, 1.0) });
        }
    }
    let bush = massif_core::species::find(&reg.species, "bushes");
    let bush_layer = (bushes > 0.0).then(|| bush.as_ref().map(|b| massif_core::species::install(b, reg))).flatten();
    let our_bushes: Vec<u16> = bush_layer.into_iter().collect();
    if (density <= 0.0 || plants.is_empty()) && bush_layer.is_none() {
        // A floor laid before stays until the Forest grows one again.
        return None;
    }
    let find = |k: &str| massif_core::species::find(&reg.species, k);
    let mut crowns: std::collections::HashMap<String, (f32, bool)> = Default::default();
    let trunks = points
        .items
        .iter()
        .map(|t| {
            let (crown, grown) = *crowns.entry(t.kind.clone()).or_insert_with(|| find(&t.kind).map_or((4.0, true), |s| (s.crown(), s.is_grown())));
            let scale = if grown { t.scale } else { 1.0 };
            let attr = |k: &str| t.attrs.get(k).map(|v| *v as f32);
            Trunk { x: t.pos[0] as f32 + 0.5, z: t.pos[2] as f32 + 0.5, reach: crown * scale * 1.4 + 3.0, humidity: attr("humidity"), temperature: attr("temperature") }
        })
        .collect();
    let max_slope = p.f("slope").clamp(0.0, 89.0).to_radians().tan();
    Some((trunks, Floor { density, plants, bushes, bush_layer, max_slope, sea_level, seed: seed ^ 0x0f10_0e5e }, ours, our_bushes))
}

/// The trees of points `points` (from a Forest, else all oaks): the
/// registry `reg` given the objects and layers of their species, and each
/// tree's object, turn and mirror. The same points and seed give the same
/// trees.
pub fn forest_trees(c: &Compiled, points: &Points, reg: &massif_core::registry::Registry, seed: u64) -> (massif_core::registry::Registry, Vec<massif_core::forest::Tree>) {
    let mut reg = reg.clone();
    let reg = &mut reg;
    use massif_terrain::forest::{slot_of, species_of};
    use rayon::prelude::*;
    let node = c.output("forest").map(|o| massif_terrain::engine::resolve(c, o).0).map(|n| &c.nodes[n]).filter(|n| n.spec.id == "points.forest");
    let find = |k: &str| massif_core::species::find(&reg.species, k);
    let (species, variants, variation) = match node {
        Some(n) => (species_of(&n.params, find), n.params.int("variants").clamp(1, 64) as usize, n.params.f("variation").clamp(0.0, 0.9)),
        None => (Vec::new(), 12, 0.25),
    };
    // A tree's species: its slot's, or an oak where the points carry none.
    let mut kinds: Vec<(usize, massif_core::species::Species, f32)> = species.iter().map(|s| (s.slot, s.def.clone(), if s.def.is_grown() { s.size } else { 1.0 })).collect();
    if kinds.is_empty() {
        kinds.push((0, find("oak").expect("a built-in species"), 1.0));
    }
    // Each species' variants: a few sizes spread over its variation, three
    // shapes of each (each its own seed); the tree pack's trees as the
    // pack has them.
    let sizes = variants.div_ceil(3);
    let scales: Vec<f32> = (0..variants).map(|k| if sizes == 1 { 1.0 } else { 1.0 - variation + 2.0 * variation * (k % sizes) as f32 / (sizes - 1) as f32 }).collect();
    let grown: Vec<Vec<massif_core::objects::ObjectDef>> = kinds
        .par_iter()
        .map(|(slot, s, size)| {
            (0..variants)
                .into_par_iter()
                .map(|k| {
                    let scale = if s.is_grown() { size * scales[k] } else { 1.0 };
                    let seed = seed.wrapping_mul(0x9E37_79B9).wrapping_add((*slot as u64) << 20 | k as u64);
                    let mut def = s.grow(&massif_core::species::Origin { species: s.id.clone(), variant: k as u16, scale, shrink: 1.0, seed });
                    def.name = format!("Forest {} {}", s.name, k + 1);
                    def
                })
                .collect()
        })
        .collect();
    // Their layers, found again by name: the graph's, made again.
    let mut layer_of: Vec<Option<(u16, Vec<u32>)>> = vec![None; massif_terrain::forest::SPECIES];
    for ((slot, s, _), defs) in kinds.iter().zip(grown) {
        let name = &s.name;
        let mut label = format!("Forest · {name}");
        if kinds.iter().filter(|k| k.1.name == *name).count() > 1 {
            label = format!("{label} {}", slot + 1);
        }
        let found = reg.object_layers.iter().position(|l| l.name == label && !l.removed);
        // Its objects: those it had, given the new trees, then more.
        let mut had: Vec<u32> = found.map(|k| reg.object_layers[k].objects.iter().map(|o| o.0).collect()).unwrap_or_default();
        had.retain(|&o| reg.objects.get(o as usize).is_some_and(|d| d.origin.is_some() || d.source == massif_core::treegen::SOURCE));
        let mut objects = Vec::with_capacity(defs.len());
        for (k, def) in defs.into_iter().enumerate() {
            match had.get(k) {
                Some(&o) => {
                    reg.objects[o as usize] = def;
                    objects.push(o);
                }
                None => {
                    reg.objects.push(def);
                    objects.push(reg.objects.len() as u32 - 1);
                }
            }
        }
        let n = match found {
            Some(k) => {
                reg.object_layers[k].objects = objects.iter().map(|&o| (o, 1)).collect();
                k as u16 + 1
            }
            None => {
                let mut layer = massif_core::objects::ObjectLayerDef::new(&label, &objects, reg);
                layer.color = s.color();
                // Painted by hand, it spreads trees as the Forest's spacing.
                layer.density = 0.5;
                reg.add_object_layer(layer)
            }
        };
        layer_of[*slot] = Some((n, objects));
    }
    let fallback = layer_of.iter().flatten().next().cloned();
    let trees = points
        .items
        .iter()
        .filter_map(|p| {
            let (layer, objects) = layer_of.get(slot_of(p)).cloned().flatten().or_else(|| fallback.clone())?;
            // A variant of the size nearest its own, by its id among those.
            let best = scales.iter().map(|s| (s - p.scale).abs()).fold(f32::MAX, f32::min);
            let near: Vec<usize> = (0..scales.len()).filter(|&k| (scales[k] - p.scale).abs() <= best + 1e-4).collect();
            let k = near[(p.id >> 3) as usize % near.len()];
            let turn = ((p.turn / 90.0).round() as i32).rem_euclid(4) as u8;
            Some(massif_core::forest::Tree { x: p.pos[0].floor() as i32, z: p.pos[2].floor() as i32, object: objects[k.min(objects.len() - 1)], layer, turn, mirror: p.id >> 2 & 1 == 1 })
        })
        .collect();
    (reg.clone(), trees)
}

impl Drop for Applying {
    fn drop(&mut self) {
        self.engine.set_cache_budget(self.budget);
    }
}

/// The engine's cache budget while Apply runs, in bytes: half the
/// computer's memory, never less than it had.
fn apply_budget(had: usize) -> usize {
    let ram = crate::report::ram_bytes().unwrap_or(0) as usize;
    had.max(ram / 2)
}

/// A window Apply makes: its samples (a square, at `lod`) and the map's
/// tiles it writes.
pub(super) struct Cell {
    pub lod: massif_terrain::space::Lod,
    pub rect: Rect,
    pub tiles: Vec<TilePos>,
}

/// The windows Apply makes, writing the map's tiles under the terrain (in
/// `only` too, when given) each once.
pub(super) fn windows_of(space: &massif_terrain::space::Space, only: Option<BlockRect>) -> Vec<Cell> {
    let in_only = |t: &TilePos| {
        let (bx, bz) = (t.x * TILE_SIZE, t.z * TILE_SIZE);
        only.is_none_or(|m| bx >= m.x0 && bz >= m.z0 && bx < m.x1 && bz < m.z1)
    };
    if space.scale != 1.0 {
        return stretched_windows(space, only, in_only);
    }
    // Windows aligned on the map's tiles, so that each tile is written
    // whole by one window; a terrain off the tiles is one window.
    let n = space.samples(0);
    let aligned = space.x0.rem_euclid(TILE_SIZE) == 0 && space.z0.rem_euclid(TILE_SIZE) == 0;
    let side = if aligned { WINDOW.min(n) } else { n };
    let per_row = n.div_ceil(side);
    let mut cells = Vec::new();
    for wz in 0..per_row {
        for wx in 0..per_row {
            // The blocks the window writes: its own tiles.
            let own = BlockRect::new(space.x0 + (wx * side) as i32, space.z0 + (wz * side) as i32, space.x0 + ((wx + 1) * side).min(n) as i32, space.z0 + ((wz + 1) * side).min(n) as i32);
            if only.is_some_and(|m| own.intersect(&m).is_empty()) {
                continue;
            }
            // The last windows are moved back inside the terrain (square
            // windows, overlapping their neighbours rather than past the
            // edge); each tile is written by the window it starts in.
            let (x, z) = ((wx * side).min(n - side), (wz * side).min(n - side));
            let tiles = own.tiles().filter(|t| {
                let (bx, bz) = (t.x * TILE_SIZE, t.z * TILE_SIZE);
                bx >= own.x0 && bz >= own.z0 && bx < own.x1 && bz < own.z1 && in_only(t)
            });
            cells.push(Cell { lod: 0, rect: Rect::new(x as i32, z as i32, side, side), tiles: tiles.collect() });
        }
    }
    cells
}

/// The windows of a terrain stretched over the map: squares of the map's
/// tiles, [`WINDOW`] blocks a side, each made at about a sample a block
/// (see [`massif_terrain::space::Space::apply_lod`]) over the samples its
/// blocks lie between.
fn stretched_windows(space: &massif_terrain::space::Space, only: Option<BlockRect>, in_only: impl Fn(&TilePos) -> bool) -> Vec<Cell> {
    let lod = space.apply_lod();
    let step = massif_terrain::space::Space::spacing(lod);
    let (x1, z1) = space.world_end();
    let reach = BlockRect::new(space.x0, space.z0, x1, z1);
    let reach = only.map_or(reach, |m| reach.intersect(&m));
    let w = WINDOW as i32;
    // From the first tile it covers, as the map's own windows are: a map
    // of 1,024 × 3,072 blocks takes three windows wherever it lies.
    let (ox, oz) = (reach.x0.div_euclid(TILE_SIZE) * TILE_SIZE, reach.z0.div_euclid(TILE_SIZE) * TILE_SIZE);
    // The sample before the block's middle (bilinear: the next one too).
    let sample = |x: i32, z: i32| {
        let (u, v) = space.terrain(x as f64 + 0.5, z as f64 + 0.5);
        ((u / step).floor() as i32, (v / step).floor() as i32)
    };
    let mut cells = Vec::new();
    for wz in 0..=(reach.z1 - 1 - oz).div_euclid(w) {
        for wx in 0..=(reach.x1 - 1 - ox).div_euclid(w) {
            let own = BlockRect::new(ox + wx * w, oz + wz * w, ox + (wx + 1) * w, oz + (wz + 1) * w).intersect(&reach);
            if own.is_empty() {
                continue;
            }
            // Whole tiles: those starting under the terrain.
            let tiles: Vec<TilePos> = own.tiles().filter(|t| {
                let (bx, bz) = (t.x * TILE_SIZE, t.z * TILE_SIZE);
                bx + TILE_SIZE > reach.x0 && bz + TILE_SIZE > reach.z0 && bx < reach.x1 && bz < reach.z1 && in_only(t)
            }).collect();
            if tiles.is_empty() {
                continue;
            }
            let lo = tiles.iter().fold((i32::MAX, i32::MAX), |a, t| (a.0.min(t.x * TILE_SIZE), a.1.min(t.z * TILE_SIZE)));
            let hi = tiles.iter().fold((i32::MIN, i32::MIN), |a, t| (a.0.max((t.x + 1) * TILE_SIZE), a.1.max((t.z + 1) * TILE_SIZE)));
            let (a, b) = sample(lo.0, lo.1);
            let (c, d) = sample(hi.0 - 1, hi.1 - 1);
            // Square, as the nodes' kernels take their windows.
            let n = ((c - a).max(d - b) + 2).max(1) as u32;
            cells.push(Cell { lod, rect: Rect::new(a, b, n, n), tiles });
        }
    }
    cells
}

/// The thread: each window's terrain, then the geometry.
#[allow(clippy::too_many_arguments)]
fn work(engine: Arc<Engine>, c: Arc<Compiled>, cells: Vec<Cell>, tx: SyncSender<Msg>, stop: Arc<AtomicBool>, made: Arc<AtomicUsize>, took: Arc<std::sync::atomic::AtomicU64>, gauge: Arc<Gauge>) {
    let cancel = || stop.load(Ordering::Relaxed);
    for (k, cell) in cells.into_iter().enumerate() {
        if cancel() {
            return;
        }
        let t = Instant::now();
        gauge.meter.reset();
        let out = match massif_terrain::world::outputs_in_metered(&engine, &c, cell.lod, cell.rect, &cancel, Some(&gauge.meter)) {
            Ok((extent, out)) => (extent, out),
            Err(e) => {
                let _ = tx.send(Msg::Failed(e.to_string()));
                return;
            }
        };
        let tiles = cell.tiles;
        took.fetch_add(t.elapsed().as_nanos() as u64, Ordering::Relaxed);
        if k == 0 {
            gauge.first.0.store(gauge.meter.total.load(Ordering::Relaxed), Ordering::Relaxed);
            gauge.first.1.store(gauge.meter.whole.load(Ordering::Relaxed), Ordering::Relaxed);
            gauge.first_ns.store(took.load(Ordering::Relaxed), Ordering::Relaxed);
        }
        made.fetch_add(1, Ordering::Relaxed);
        if tx.send(Msg::Window(out.0, Box::new(out.1), tiles)).is_err() {
            return;
        }
    }
    // The Map Output's geometry, made whole.
    let geo = |name: &str| -> Result<Option<Geo>, String> {
        match c.output(name) {
            Some(src) => engine.geometry(&c, src, &cancel).map(|g| Some((*g).clone())).map_err(|e| e.to_string()),
            None => Ok(None),
        }
    };
    let structures = match geo("structures") {
        Ok(Some(Geo::Instances(i))) => Some(i),
        Ok(_) => None,
        Err(e) => {
            let _ = tx.send(Msg::Failed(e));
            return;
        }
    };
    let roads = match geo("roads") {
        Ok(Some(Geo::Splines(s))) => Some(s),
        Ok(_) => None,
        Err(e) => {
            let _ = tx.send(Msg::Failed(e));
            return;
        }
    };
    let forest = match geo("forest") {
        Ok(Some(Geo::Points(p))) => Some(p),
        Ok(_) => None,
        Err(e) => {
            let _ = tx.send(Msg::Failed(e));
            return;
        }
    };
    let _ = tx.send(Msg::Geometry(structures, roads, forest));
}

/// The dialog over the window while Apply runs: how far, Cancel.
pub fn dialog(a: &Applying, ctx: &egui::Context) -> bool {
    let mut cancel = false;
    crate::app::modal(ctx, "terrain apply").show(ctx, |ui| {
        let pal = Palette::of(ui);
        ui.set_width(380.0);
        ui.label(egui::RichText::new(t!("Applying the terrain graph")).size(15.0).strong());
        ui.add_space(4.0);
        let what = match a.phase {
            Phase::Terrain => t!("The terrain, window {k} of {n}", k = (a.written + 1).min(a.windows), n = a.windows),
            Phase::Underground => t!("Caves, cave biomes and volumes").to_owned(),
            Phase::Villages => t!("Villages and roads").to_owned(),
        };
        ui.label(egui::RichText::new(what).size(12.0).color(pal.weak));
        ui.add_space(10.0);
        let bar = widgets::progress(ui, Some(a.progress()), ui.available_width());
        ui.add_space(8.0);
        let mut line = t!("{s} s · one step you can undo", s = format!("{:.0}", a.started.elapsed().as_secs_f64()));
        if let Some(left) = widgets::progress_left(ui, &bar) {
            line = format!("{line} · {left}");
        }
        ui.label(egui::RichText::new(line).size(11.0).color(pal.weak));
        ui.add_space(12.0);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if widgets::button(ui, t!("Cancel")).clicked() {
                cancel = true;
            }
        });
    });
    cancel
}

impl TerrainPanel {
    /// What Apply has to do this frame, from the app: started when asked,
    /// written as it comes, said once done. Whether the map changed.
    pub fn tick_apply(&mut self, ctx: &egui::Context, doc: &mut Document, blocks: &crate::blocks::BlockLibrary, lib: Option<&massif_structures::Library>) -> Option<Result<Done, String>> {
        if self.apply_asked && self.applying.is_none() {
            self.apply_asked = false;
            let graph = self.document();
            let engine = self.engine().cloned()?;
            match Applying::start(engine, &graph, doc, self.env.clone(), self.revision, self.apply_over, self.graph_area) {
                Ok(a) => self.applying = Some(a),
                Err(e) => return Some(Err(e)),
            }
        }
        let a = self.applying.as_mut()?;
        if dialog(a, ctx) {
            let a = self.applying.take().expect("applying");
            a.cancel(doc);
            return Some(Err(t!("Apply cancelled: the map is as it was").to_owned()));
        }
        let out = a.step(doc, blocks, lib);
        // Keeps going while the thread works.
        ctx.request_repaint_after(std::time::Duration::from_millis(30));
        if out.is_some() {
            self.applying = None;
        }
        out
    }
}
