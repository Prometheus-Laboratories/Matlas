//! The panel's previews, made on a thread of their own: each node's
//! thumbnail and the viewer's picture, from the engine's tiles, lit on the
//! graphics card. The viewer comes first and coarse, then the selected
//! node's thumbnail, then the viewer sharp, then the other thumbnails; a
//! newer version of the graph stops the older one's work at its next node.

use super::shade::{self, Camera, Look, Overlay, Relief, Surface};
use massif_terrain::compile::{Compiled, compile_in};
use massif_terrain::engine::Engine;
use massif_terrain::kernel::{Env, Grid, NoEnv};
use massif_terrain::model::Graph;
use massif_terrain::registry::PortKind;
use massif_terrain::space::Space;
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Instant;

/// Samples a side of a thumbnail's terrain.
pub const THUMB_SAMPLES: u32 = 128;
/// Its pixels a side.
pub const THUMB_PX: usize = 128;

/// What a node output is shown as.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Shown {
    pub node: String,
    /// Its output, by name (the first when `None`); for a Map Output, the
    /// input shown (`None`: the map as a whole: height and albedo).
    pub port: Option<String>,
}

/// How the viewer looks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewerLook {
    pub three_d: bool,
    pub surface: Surface,
    pub sun: [f32; 2],
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    /// Times the automatic exaggeration.
    pub relief: f32,
    pub contours: bool,
    /// In 2D, arrows showing a wind (a node's Vector output) over it.
    pub wind: bool,
    /// The mask laid over the relief, 0 to 1.
    pub overlay: f32,
    /// Pixels.
    pub size: [usize; 2],
    pub back: [u8; 3],
    /// In 2D: the part of the terrain shown, as fractions (x0, z0, x1, z1).
    pub window: [f32; 4],
    /// In 2D: the centre of the view (fractions of the terrain), and how
    /// much of the terrain the shorter side shows.
    pub center: [f32; 2],
    pub span: f32,
    /// In 3D, the sky beyond the terrain; else the plain `back`, as in Gaea.
    pub sky: bool,
    /// In 3D, the relief's sides down to its base; else its surface alone.
    pub sides: bool,
    /// Samples a side the viewer's terrain is made with when sharp: 0 for
    /// as many as its pixels need (at most 1024), else this many (up to
    /// 8192, slow and heavy).
    pub resolution: u32,
}

impl Default for ViewerLook {
    fn default() -> Self {
        Self { three_d: true, surface: Surface::Colour, sun: [315.0, 40.0], yaw: 25.0, pitch: 34.0, distance: 1.0, relief: 1.0, contours: false, wind: true, overlay: 0.85, size: [640, 400], back: [20, 20, 21], window: [0.0, 0.0, 1.0, 1.0], center: [0.5, 0.5], span: 1.0, sky: true, sides: true, resolution: 0 }
    }
}

/// Colours of the categories, by id: the world's terrains and biomes.
#[derive(Debug, Clone, Default)]
pub struct Categories {
    pub terrains: Vec<[u8; 3]>,
    pub biomes: Vec<[u8; 3]>,
}

impl Categories {
    pub fn of(reg: &massif_core::registry::Registry) -> Self {
        Self { terrains: reg.terrains.iter().map(|t| t.color).collect(), biomes: reg.biomes.iter().map(|b| b.color).collect() }
    }
}

/// What the panel asks for.
#[derive(Clone)]
pub struct Request {
    pub revision: u64,
    pub graph: Graph,
    pub space: Space,
    pub sim_res: u32,
    pub env: Arc<dyn Env>,
    /// Thumbnails wanted, the selected first.
    pub thumbs: Vec<Shown>,
    /// Their pixels a side.
    pub thumb_px: usize,
    /// The graph as Live compiled it, when Live shows it: evaluated as it
    /// is, its tiles are Live's.
    pub compiled: Option<Arc<Compiled>>,
    pub thumb_surface: Surface,
    /// The viewers' pictures wanted, by viewer (its panel's slot).
    pub viewers: Vec<(u64, Shown, ViewerLook)>,
    pub categories: Arc<Categories>,
}

/// A picture made.
pub struct Picture {
    pub revision: u64,
    pub what: Shown,
    /// The viewer's, by its slot (rather than a thumbnail).
    pub viewer: Option<u64>,
    /// Sharp (rather than the coarse first one).
    pub sharp: bool,
    pub size: [usize; 2],
    pub rgba: Vec<u8>,
    /// Lowest and highest value shown, and its unit's type.
    pub range: (f32, f32),
    pub kind: Option<PortKind>,
    pub ms: f64,
    /// In 3D: the relief for the graphics card's view, in place of `rgba`,
    /// and the exaggeration it reads best at (times the look's relief).
    pub relief: Option<Arc<crate::terrain_view::ViewData>>,
    pub auto: f32,
    /// In 2D, the part of the terrain the picture shows (the look's
    /// window when it was asked for), so that it is drawn where it lies
    /// while a newer one is made.
    pub window: [f32; 4],
    /// Samples a side over the whole terrain the picture was made at (as
    /// asked, whatever the terrain's size in blocks, unless this computer's
    /// memory cannot give it), and the simulations'
    /// whole run; 0 for a thumbnail.
    pub made: u32,
    pub sims: u32,
    /// The viewer's resolution asked (0 for Auto and thumbnails): finer
    /// than `made` when this computer's memory could not give it.
    pub asked: u32,
    /// The planes the graph's simulations hold, their outputs a plane a
    /// value: what its memory grows with (see viewer::memory_gb).
    pub sim_planes: usize,
}

/// What a thread reports of its work.
#[derive(Debug, Clone, Default)]
pub struct Status {
    pub revision: u64,
    pub busy: bool,
    /// When the work under way began.
    pub since: Option<std::time::Instant>,
    pub doing: String,
    pub error: Option<(String, String)>,
    /// Per node: why it cannot be computed.
    pub broken: HashMap<String, String>,
    pub diagnostics: Vec<String>,
    pub last_ms: f64,
    /// Regions of a picture made by regions: done, of how many.
    pub regions: Option<(usize, usize)>,
    pub cache_mb: f64,
    pub gpu: Option<String>,
}

struct Shared {
    job: Mutex<Option<Request>>,
    wake: Condvar,
    done: Mutex<VecDeque<Picture>>,
    status: Mutex<Status>,
    generation: AtomicU64,
    repaint: Mutex<Option<egui::Context>>,
}

/// The thread that makes the previews.
pub struct Previews {
    shared: Arc<Shared>,
    engine: Arc<Engine>,
}

impl Previews {
    pub fn new(engine: Arc<Engine>) -> Self {
        let shared = Arc::new(Shared { job: Mutex::new(None), wake: Condvar::new(), done: Mutex::default(), status: Mutex::default(), generation: AtomicU64::new(0), repaint: Mutex::new(None) });
        let (s, e) = (shared.clone(), engine.clone());
        std::thread::Builder::new().name("terrain previews".into()).spawn(move || run(s, e)).expect("a thread");
        Self { shared, engine }
    }

    pub fn engine(&self) -> &Arc<Engine> {
        &self.engine
    }

    /// Asks for `req`, dropping what an older request still had to do.
    pub fn ask(&self, req: Request, ctx: &egui::Context) {
        *self.shared.repaint.lock().expect("lock") = Some(ctx.clone());
        self.shared.generation.store(req.revision, Ordering::SeqCst);
        *self.shared.job.lock().expect("lock") = Some(req);
        self.shared.wake.notify_one();
    }

    /// Drops what was asked: the work under way stops at its next node,
    /// or as soon as the engine checks (a simulation between its steps).
    pub fn stop(&self) {
        self.shared.generation.store(u64::MAX - 1, Ordering::SeqCst);
        *self.shared.job.lock().expect("lock") = None;
    }

    /// The pictures made since the last call.
    pub fn take(&self) -> Vec<Picture> {
        self.shared.done.lock().expect("lock").drain(..).collect()
    }

    pub fn status(&self) -> Status {
        self.shared.status.lock().expect("lock").clone()
    }

    /// Whether everything asked is made (for tests).
    pub fn idle(&self) -> bool {
        self.shared.job.lock().expect("lock").is_none() && !self.shared.status.lock().expect("lock").busy
    }
}

impl Drop for Previews {
    fn drop(&mut self) {
        self.shared.generation.store(u64::MAX, Ordering::SeqCst);
        *self.shared.job.lock().expect("lock") = None;
        self.shared.wake.notify_one();
    }
}

fn run(shared: Arc<Shared>, engine: Arc<Engine>) {
    loop {
        let req = {
            let mut job = shared.job.lock().expect("lock");
            while job.is_none() {
                if shared.generation.load(Ordering::SeqCst) == u64::MAX {
                    return;
                }
                job = shared.wake.wait(job).expect("lock");
            }
            let r = job.take().expect("a job");
            let mut s = shared.status.lock().expect("lock");
            s.busy = true;
            s.since = Some(std::time::Instant::now());
            r
        };
        if shared.generation.load(Ordering::SeqCst) == u64::MAX {
            return;
        }
        work(&shared, &engine, req);
        let mut s = shared.status.lock().expect("lock");
        s.busy = false;
        s.since = None;
        s.cache_mb = engine.cache_bytes() as f64 / 1048576.0;
        s.gpu = engine.gpu_name().map(str::to_owned);
        drop(s);
        if let Some(ctx) = shared.repaint.lock().expect("lock").as_ref() {
            ctx.request_repaint();
        }
    }
}

/// What a step of the work makes.
enum Step {
    Viewer { k: usize, sharp: bool },
    Thumb(usize),
}

fn work(shared: &Shared, engine: &Engine, req: Request) {
    let revision = req.revision;
    let cancel = || shared.generation.load(Ordering::SeqCst) != revision;
    let (own, diags) = match &req.compiled {
        Some(c) if c.space == req.space => (None, Vec::new()),
        _ => {
            let (mut c, mut d) = compile_in(&req.graph, req.space, req.sim_res, req.env.clone());
            // The viewer's simulations may run finer than a block: its
            // resolution is the terrain's own, apart from its size.
            c.fine = true;
            // Simulations whole at the viewer's resolution take memory
            // with the samples: coarser, down to the graph's own setting,
            // until they fit this computer beside the picture's samples.
            let mut sim_res = req.sim_res;
            let planes = sim_planes(&c);
            let made = req.viewers.iter().map(|v| c.space.samples(c.space.lod_for_fine(v.2.resolution.clamp(256, MAX_RESOLUTION)))).max().unwrap_or(0);
            while sim_res > 1024 && super::viewer::memory_allowed().is_some_and(|most| super::viewer::memory_gb_with(made.max(c.space.samples(c.sim_lod())), c.space.samples(c.sim_lod()), planes) > most) {
                sim_res /= 2;
                (c, d) = compile_in(&req.graph, req.space, sim_res, req.env.clone());
                c.fine = true;
            }
            (Some(c), d)
        }
    };
    let c: &Compiled = match (&own, &req.compiled) {
        (Some(c), _) => c,
        (None, Some(c)) => c,
        (None, None) => unreachable!("compiled one way or the other"),
    };
    {
        let mut s = shared.status.lock().expect("lock");
        s.revision = revision;
        s.broken = c.nodes.iter().filter_map(|n| n.broken.clone().map(|b| (n.id.clone(), b))).collect();
        // A composite without its Height says so, not the node inside the
        // error ends up at.
        s.broken.extend(massif_terrain::lower::unwired(&req.graph));
        s.diagnostics = diags.iter().map(|d| d.to_string()).collect();
        s.error = None;
    }
    let mut steps = Vec::new();
    steps.extend((0..req.viewers.len()).map(|k| Step::Viewer { k, sharp: false }));
    if !req.thumbs.is_empty() {
        steps.push(Step::Thumb(0));
    }
    steps.extend((0..req.viewers.len()).map(|k| Step::Viewer { k, sharp: true }));
    steps.extend((1..req.thumbs.len()).map(Step::Thumb));
    let push = |p: Picture| {
        shared.done.lock().expect("lock").push_back(p);
        if let Some(ctx) = shared.repaint.lock().expect("lock").as_ref() {
            ctx.request_repaint();
        }
    };
    let mut seen = HashSet::new();
    // Two viewers that want the same picture (the same output, look and
    // samples) get it made once.
    let mut made_for: Vec<(Shown, ViewerLook, u32, Picture)> = Vec::new();
    for step in steps {
        if cancel() {
            return;
        }
        let t0 = Instant::now();
        let mut relief_x = 1.0;
        let mut window = [0.0, 0.0, 1.0, 1.0];
        let mut at = (0, 0);
        let mut asked = 0;
        let (what, viewer, sharp, made) = match step {
            Step::Viewer { k, sharp } => {
                let (slot, what, look) = req.viewers[k].clone();
                relief_x = look.relief;
                asked = look.resolution;
                if !look.three_d {
                    window = look.window;
                }
                let samples = match (sharp, look.resolution) {
                    (false, _) => 160,
                    (true, 0) => (look.size[0].max(look.size[1]) as u32).clamp(256, 1024),
                    (true, r) => r.clamp(256, MAX_RESOLUTION),
                };
                // Never more memory than this computer can give, whatever
                // was asked (a map kept 8K, made on a larger computer):
                // the finest level that fits, as the viewer offers.
                let planes = sim_planes(c);
                let mut samples = samples;
                while samples > 1024 && super::viewer::memory_allowed().is_some_and(|most| super::viewer::memory_gb_with(c.space.samples(c.space.lod_for_fine(samples)), c.space.samples(c.sim_lod()), planes) > most) {
                    samples /= 2;
                }
                at = (c.space.samples(c.space.lod_for_fine(samples)), c.space.samples(c.sim_lod()));
                if let Some((.., p)) = made_for.iter().find(|m| m.0 == what && m.1 == look && m.2 == samples) {
                    push(Picture { viewer: Some(slot), rgba: p.rgba.clone(), relief: p.relief.clone(), what: p.what.clone(), ..*p });
                    continue;
                }
                shared.status.lock().expect("lock").doing = format!("{}{}", what.node, if sharp { "" } else { " (coarse)" });
                let regions = |k: usize, n: usize| shared.status.lock().expect("lock").regions = (k < n).then_some((k, n));
                let made = picture(engine, c, &what, samples, Some(&look), &req, &cancel, &regions);
                shared.status.lock().expect("lock").regions = None;
                if let Ok(Some((size, rgba, range, kind, relief))) = &made
                    && req.viewers.iter().skip(k + 1).any(|v| v.1 == what && v.2 == look)
                {
                    let auto = relief.as_ref().map_or(1.0, |r| r.exaggeration / look.relief);
                    let ms = t0.elapsed().as_secs_f64() * 1000.0;
                    made_for.push((what.clone(), look, samples, Picture { revision, what: what.clone(), viewer: None, sharp, size: *size, rgba: rgba.clone(), range: *range, kind: *kind, ms, relief: relief.clone(), auto, window, made: at.0, sims: at.1, asked, sim_planes: sim_planes(c) }));
                }
                (what.clone(), Some(slot), sharp, made)
            }
            Step::Thumb(k) => {
                let what = req.thumbs[k].clone();
                if !seen.insert(what.clone()) {
                    continue;
                }
                shared.status.lock().expect("lock").doing = what.node.clone();
                (what.clone(), None, true, picture(engine, c, &what, req.thumb_px as u32, None, &req, &cancel, &|_, _| {}))
            }
        };
        match made {
            Ok(Some((size, rgba, range, kind, relief))) => {
                let ms = t0.elapsed().as_secs_f64() * 1000.0;
                shared.status.lock().expect("lock").last_ms = ms;
                let auto = relief.as_ref().map_or(1.0, |r| r.exaggeration / relief_x);
                push(Picture { revision, what, viewer, sharp, size, rgba, range, kind, ms, relief, auto, window, made: at.0, sims: at.1, asked, sim_planes: sim_planes(c) });
            }
            Ok(None) => {}
            Err(e) => {
                if cancel() {
                    return;
                }
                shared.status.lock().expect("lock").error = Some((what.node.clone(), e));
            }
        }
    }
}

type Made = Option<([usize; 2], Vec<u8>, (f32, f32), Option<PortKind>, Option<Arc<crate::terrain_view::ViewData>>)>;

/// The node output feeding `what`, and its type.
fn source(c: &Compiled, what: &Shown) -> Option<((usize, u8), PortKind)> {
    let n = c.node(&what.node)?;
    let spec = c.nodes[n].spec;
    if spec.is_output() {
        let name = what.port.as_deref().unwrap_or("height");
        let mo = c.map_output().filter(|m| m.node == n);
        // Another Map Output than the active one: its inputs as they are.
        let src = match mo {
            Some(m) => m.get(name),
            None => {
                let k = spec.input(name)?;
                c.nodes[n].inputs.get(k).copied().flatten().or_else(|| c.nodes[n].open.iter().find(|o| o.0 == name).map(|o| o.1))
            }
        }?;
        return Some((src, c.kind(src)));
    }
    let port = match &what.port {
        Some(p) => spec.output(p)? as u8,
        None => 0,
    };
    Some(((n, port), c.kind((n, port))))
}

/// The nearest height upstream of `src`, the relief a mask or colour is
/// laid on; the Map Output's height when there is none.
fn relief_of(c: &Compiled, src: (usize, u8)) -> Option<(usize, u8)> {
    let mut queue = VecDeque::from([src.0]);
    let mut seen = HashSet::new();
    while let Some(n) = queue.pop_front() {
        if !seen.insert(n) {
            continue;
        }
        for i in c.nodes[n].inputs.iter().flatten().chain(c.nodes[n].driven.iter().flatten()) {
            if c.kind(*i) == PortKind::Height {
                return Some(*i);
            }
            queue.push_back(i.0);
        }
    }
    c.output("height")
}

/// The relief lit, what colours it, and the mask over it with its colour.
type Shading = (Grid, Option<Grid>, Option<(Grid, [u8; 3])>);

/// The planes the simulations of `c` hold, their outputs a plane a value.
pub(super) fn sim_planes(c: &Compiled) -> usize {
    c.nodes.iter().filter(|n| n.broken.is_none() && matches!(n.spec.kernel, massif_terrain::registry::Kernel::Global { .. })).map(|n| n.spec.outputs.iter().map(|o| o.kind.planes()).sum::<usize>()).sum()
}

/// The most samples a side the viewer can be asked for. Past it the
/// regions' time is hours (see docs/viewer-high-res.md).
pub const MAX_RESOLUTION: u32 = 32_768;
/// The most samples a side a picture keeps: a terrain made finer is made
/// by regions and each region averaged down to this, so that it takes
/// the same memory at 16K as at 32K. The simulations run whole at most
/// this fine, and refine their result region by region past it.
pub const SHOWN_MAX: u32 = 8192;
/// Samples a side of the regions a terrain finer than [`SHOWN_MAX`] is
/// made by.
pub const REGION: u32 = 4096;

/// How a region's samples are brought down to the picture's.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Reduce {
    /// Their mean: heights, masks, colours.
    Mean,
    /// One of them: terrains and biomes, which do not average.
    Pick,
    /// Water: the mean of the wet ones where at least half are wet, else
    /// none (under the mean ground).
    Water,
}

/// The sources `wanted`, made at `lod` over the whole terrain by regions of
/// [`REGION`] samples a side, each brought down to `shown` as it comes:
/// at most one region's samples are held at a time. `ground` is the index
/// in `wanted` of the heights the water stands on.
#[allow(clippy::too_many_arguments)]
pub(super) fn by_regions(engine: &Engine, c: &Compiled, wanted: &[((usize, u8), Reduce)], ground: Option<usize>, lod: i8, shown: i8, cancel: &(dyn Fn() -> bool + Sync), regions: &dyn Fn(usize, usize)) -> Result<HashMap<(usize, u8), Grid>, String> {
    let f = 1usize << (shown - lod) as u32;
    let (n, m) = (c.space.samples(lod) as usize, c.space.samples(shown) as usize);
    let srcs: Vec<(usize, u8)> = wanted.iter().map(|w| w.0).collect();
    // Sums in place of the picture's samples (at most 16 × 16 = 256 each:
    // f32 holds them closely enough, u16 counts them).
    let mut sums: Vec<Option<Vec<f32>>> = vec![None; wanted.len()];
    let mut count = vec![0u16; m * m];
    let mut wet = vec![0u16; m * m];
    let side = REGION as usize;
    let per = n.div_ceil(side);
    let total = per * per;
    for k in 0..total {
        if cancel() {
            return Err("cancelled".into());
        }
        regions(k, total);
        let (x0, z0) = ((k % per) * side, (k / per) * side);
        let rect = massif_terrain::space::Rect::new(x0 as i32, z0 as i32, side.min(n - x0) as u32, side.min(n - z0) as u32);
        let made = engine.regions(c, &srcs, lod, rect, cancel).map_err(|e| e.to_string())?;
        let (w, h) = (rect.w as usize, rect.h as usize);
        let cell = |i: usize| ((z0 + i / w) / f).min(m - 1) * m + ((x0 + i % w) / f).min(m - 1);
        for i in 0..w * h {
            count[cell(i)] += 1;
        }
        let below = ground.map(|gi| &made[gi].data[..w * h]);
        for (j, (g, (_, how))) in made.iter().zip(wanted).enumerate() {
            let planes = g.planes;
            let sum = sums[j].get_or_insert_with(|| vec![0.0; m * m * planes]);
            for p in 0..planes {
                let plane = &g.data[p * w * h..(p + 1) * w * h];
                let out = &mut sum[p * m * m..(p + 1) * m * m];
                match how {
                    Reduce::Mean => plane.iter().enumerate().for_each(|(i, v)| out[cell(i)] += v),
                    Reduce::Pick => plane.iter().enumerate().filter(|(i, _)| (x0 + i % w) % f == 0 && (z0 + i / w) % f == 0).for_each(|(i, v)| out[cell(i)] = *v),
                    Reduce::Water => {
                        for (i, v) in plane.iter().enumerate() {
                            if below.is_none_or(|b| *v > b[i] + 0.01) {
                                out[cell(i)] += v;
                                if p == 0 {
                                    wet[cell(i)] += 1;
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    regions(total, total);
    let whole = c.space.whole(shown);
    let mean_ground: Option<Vec<f32>> = ground.and_then(|gi| sums[gi].as_ref()).map(|s| s[..m * m].iter().zip(&count).map(|(v, c)| v / (*c).max(1) as f32).collect());
    let mut out = HashMap::new();
    for ((src, how), sum) in wanted.iter().zip(sums) {
        let Some(mut data) = sum else { continue };
        for (i, v) in data.iter_mut().enumerate() {
            let k = i % (m * m);
            *v = match how {
                Reduce::Mean => *v / count[k].max(1) as f32,
                Reduce::Pick => *v,
                Reduce::Water if wet[k] > 0 && wet[k] * 2 >= count[k] => *v / wet[k] as f32,
                Reduce::Water => mean_ground.as_ref().map_or(-1.0e4, |g| g[k] - 1.0),
            };
        }
        out.insert(*src, Grid::new(shown, whole, data));
    }
    Ok(out)
}

#[allow(clippy::too_many_arguments)]
fn picture(engine: &Engine, c: &Compiled, what: &Shown, samples: u32, look: Option<&ViewerLook>, req: &Request, cancel: &(dyn Fn() -> bool + Sync), regions: &dyn Fn(usize, usize)) -> Result<Made, String> {
    let (thumb_surface, cats) = (req.thumb_surface, &*req.categories);
    let n = c.node(&what.node).ok_or("no such node")?;
    let whole_map = c.nodes[n].spec.is_output() && what.port.is_none();
    let Some((src, kind)) = (if whole_map { c.output("height").map(|s| (s, PortKind::Height)) } else { source(c, what) }) else {
        return Ok(None);
    };
    // The viewer's levels go finer than a block when asked for more
    // samples than the terrain has blocks; a thumbnail's stop at a block.
    let lod_for = |s: u32| if look.is_some() { c.space.lod_for_fine(s) } else { c.space.lod_for(s) };
    let lod = lod_for(samples);
    let window = look.map_or([0.0, 0.0, 1.0, 1.0], |l| if l.three_d { [0.0, 0.0, 1.0, 1.0] } else { l.window });
    let whole = c.space.whole(lod);
    // The samples the 2D viewer's window covers, at a level sharp for it.
    let (lod, rect) = if look.is_some_and(|l| !l.three_d) && window != [0.0, 0.0, 1.0, 1.0] {
        let span = (window[2] - window[0]).max(window[3] - window[1]).max(1e-3);
        // As sharp as asked, the window holding at most the samples a
        // picture keeps: zoomed in, a terrain made finer shows its detail.
        let lod = lod_for((samples as f32 / span) as u32).max(lod_for((SHOWN_MAX as f32 / span) as u32));
        let n = c.space.samples(lod) as f32;
        // Only the terrain: beyond its edges the picture shows the ground
        // of the card.
        let x0 = ((window[0] * n).floor() as i32 - 1).max(0);
        let z0 = ((window[1] * n).floor() as i32 - 1).max(0);
        let x1 = ((window[2] * n).ceil() as i32 + 1).min(n as i32);
        let z1 = ((window[3] * n).ceil() as i32 + 1).min(n as i32);
        if x1 - x0 < 2 || z1 - z0 < 2 {
            return Ok(None);
        }
        (lod, massif_terrain::space::Rect { x: x0, z: z0, w: (x1 - x0) as u32, h: (z1 - z0) as u32 })
    } else {
        (lod, whole)
    };
    // Finer than a picture keeps, over the whole terrain: made by regions,
    // brought down to the picture's samples.
    let shown = lod_for(SHOWN_MAX);
    let by_region = rect == whole && lod < shown;
    let (lod, rect, whole) = if by_region { (shown, c.space.whole(shown), c.space.whole(shown)) } else { (lod, rect, whole) };
    let mut made: HashMap<(usize, u8), Grid> = HashMap::new();
    if by_region {
        let full = lod_for(samples);
        let raster = if kind.is_raster() { Some(src) } else { relief_of(c, src) };
        let mut wanted: Vec<((usize, u8), Reduce)> = Vec::new();
        let mut want = |s: Option<(usize, u8)>, how: Reduce| {
            if let Some(s) = s
                && !wanted.iter().any(|w| w.0 == s)
            {
                wanted.push((s, how));
            }
        };
        let main_kind = if kind.is_raster() { kind } else { PortKind::Height };
        want(raster, if matches!(main_kind, PortKind::Terrain | PortKind::Biome) { Reduce::Pick } else { Reduce::Mean });
        if let Some(r) = raster {
            want(relief_of(c, r), Reduce::Mean);
        }
        if whole_map {
            // Its colours as given (SatMap's, as its preview shows them),
            // else the blocks Apply lays.
            match (c.output("albedo"), massif_terrain::world::terrain_source(c)) {
                (Some(a), _) => want(Some(a), Reduce::Mean),
                (None, Some((t, _))) => want(Some(t), Reduce::Pick),
                (None, None) => {}
            }
            want(c.output("water"), Reduce::Water);
            for k in 1..=crate::terrain_view::MAX_SLABS + 2 {
                for part in ["top", "bottom", "color"] {
                    want(c.output(&format!("level.{k}.{part}")), Reduce::Mean);
                }
            }
        } else if what.port.as_deref() == Some("height") {
            want(c.output("albedo"), Reduce::Mean);
        }
        let ground = whole_map.then(|| c.output("height")).flatten().and_then(|g| wanted.iter().position(|w| w.0 == g));
        made = by_regions(engine, c, &wanted, ground, full, shown, cancel, regions)?;
    }
    let eval = |s: (usize, u8)| match made.get(&s) {
        Some(g) => Ok(g.clone()),
        None => engine.region(c, s, lod, rect, cancel).map_err(|e| e.to_string()),
    };
    // Geometry is drawn over the relief it stands on; a volume shows as its
    // cut under the sea's level, laid on that relief.
    let (geo, volume) = (kind.is_geometry().then_some(src), kind.is_volume().then_some(src));
    let shown_kind = kind;
    let (src, kind) = match kind.is_raster() {
        true => (src, kind),
        false => match relief_of(c, src) {
            Some(r) => (r, PortKind::Height),
            None => return Err(t!("Nothing to show here yet").to_owned()),
        },
    };
    let main = eval(src)?;
    // Without a sea, none is drawn: its level under the lowest ground.
    let sea = if c.space.has_sea() { c.space.sea_level } else { main.range().0 - 1.0 };
    let cut = match volume {
        Some(v) => Some(volume_cut(engine, c, v, (sea as i32) - 16, lod, rect, cancel).map_err(|e| e.to_string())?),
        None => None,
    };
    let range = main.range();
    // Heights that are not a relief (a mask kept as heights, all under the
    // sea, all flat) are shown as a field: stretched over a relief, dry.
    let field = kind == PortKind::Height && (range.1 - range.0 < 6.0 || range.1 < sea - 1.0);
    // The map as a whole: its colours (its Albedo, as SatMap's own preview
    // shows them), else the blocks Apply lays (its Terrain). The blocks'
    // colours, drawn instead of SatMap's, washed its deep blues out to the
    // pale greys of snow and ice.
    let map_colors = || -> Result<Option<Grid>, String> {
        if kind != PortKind::Height {
            return Ok(None);
        }
        let blocks = if whole_map && c.output("albedo").is_none() { massif_terrain::world::terrain_source(c).map(|(t, _)| eval(t)).transpose()? } else { None };
        Ok(match blocks {
            Some(t) => Some(category_colors(&t, &cats.terrains)),
            None if whole_map || what.port.as_deref() == Some("height") => c.output("albedo").map(eval).transpose()?,
            None => None,
        })
    };
    let (heights, colors, overlay): Shading = match kind {
        PortKind::Height if field => {
            let side = c.space.size as f32;
            let span = (range.1 - range.0).max(1e-6);
            let lifted = Grid { data: main.data.iter().map(|h| sea + 2.0 + (h - range.0) / span * side * 0.02).collect(), ..main.clone() };
            // A map whose relief spans a few blocks keeps its colours: a
            // strong Eroded noise flattened to 121–127 lost SatMap's.
            (lifted, map_colors()?, None)
        }
        PortKind::Height => (main, map_colors()?, None),
        PortKind::Mask => {
            let h = relief_of(c, src).map(eval).transpose()?.unwrap_or_else(|| shade::flat_like(&main, sea));
            let tint = super::sockets::color(PortKind::Mask).to_array();
            (h, None, Some((main, [tint[0], tint[1], tint[2]])))
        }
        PortKind::Color => {
            let h = relief_of(c, src).map(eval).transpose()?.unwrap_or_else(|| shade::flat_like(&main, sea));
            (h, Some(main), None)
        }
        PortKind::Vector => {
            let h = relief_of(c, src).map(eval).transpose()?.unwrap_or_else(|| shade::flat_like(&main, sea));
            (h, Some(vector_colors(&main)), None)
        }
        PortKind::Layer => {
            // The layer's strength, over the relief.
            let h = relief_of(c, src).map(eval).transpose()?.unwrap_or_else(|| shade::flat_like(&main, sea));
            let strength = Grid { planes: 1, data: main.plane(1).to_vec(), ..main.clone() };
            let tint = super::sockets::color(PortKind::Layer).to_array();
            (h, None, Some((strength, [tint[0], tint[1], tint[2]])))
        }
        PortKind::Points | PortKind::Splines | PortKind::Footprints | PortKind::Instances | PortKind::Density => unreachable!("shown above"),
        PortKind::Terrain | PortKind::Biome => {
            let h = relief_of(c, src).map(eval).transpose()?.unwrap_or_else(|| shade::flat_like(&main, sea));
            let table = if kind == PortKind::Terrain { &cats.terrains } else { &cats.biomes };
            (h, Some(category_colors(&main, table)), None)
        }
    };
    if cancel() {
        return Ok(None);
    }
    let surface = match (look, kind) {
        (_, PortKind::Color | PortKind::Terrain | PortKind::Biome | PortKind::Vector) => Surface::Colour,
        (Some(l), _) => l.surface,
        // The Map Output's thumbnail is the map as it comes out: its
        // colours, even with the thumbnails in clay.
        (None, _) if whole_map && colors.is_some() => Surface::Colour,
        (None, _) => thumb_surface,
    };
    // No colour wired, none shown: the clay, not tints nobody asked for.
    let surface = if colors.is_none() { Surface::Clay } else { surface };
    let relief = Relief { heights: &heights, colors: colors.as_ref(), sea };
    let overlay = match cut {
        Some(m) => {
            let tint = super::sockets::color(PortKind::Density).to_array();
            Some((m, [tint[0], tint[1], tint[2]]))
        }
        None => overlay,
    };
    let ov = overlay.as_ref().map(|(m, col)| Overlay { mask: m, color: *col, opacity: look.map_or(0.9, |l| l.overlay) });
    // In 3D, the relief itself, for the view the graph's viewport draws.
    if let Some(l) = look.filter(|l| l.three_d) {
        let kind = if shown_kind.is_raster() { kind } else { shown_kind };
        let exaggeration = shade::auto_exaggeration(&heights, sea) * l.relief;
        // The map's whole result: its rivers and lakes, and its layers of
        // rock over the ground, as the map will have them.
        let mut extra = Extra::default();
        if whole_map && !field {
            extra.water = c.output("water").map(eval).transpose()?;
            for k in 1..=crate::terrain_view::MAX_SLABS + 2 {
                let out = |part: &str| c.output(&format!("level.{k}.{part}"));
                if let (Some(top), Some(bottom)) = (out("top"), out("bottom")) {
                    extra.layers.push((eval(top)?, eval(bottom)?, out("color").map(eval).transpose()?));
                }
            }
        }
        let mut data = relief_3d(&heights, colors.as_ref(), ov, surface, sea, c.space.size as f32, exaggeration, &extra);
        // What the view works out as it shows it, here rather than on the
        // app's thread.
        data.prepare();
        return Ok(Some(([0, 0], Vec::new(), range, Some(kind), Some(Arc::new(data)))));
    }
    let (size, shade_look) = match look {
        None => ([samples as usize, samples as usize], Look { exaggeration: shade::auto_exaggeration(&heights, sea) * 1.6, camera: Camera::Top { view: view_of(&heights, rect, whole, [0.0, 0.0, 1.0, 1.0], c.space.samples(lod)) }, back: [0, 0, 0], water: !field, ..Look::default() }),
        Some(l) => {
            let camera = if l.three_d { Camera::Orbit { yaw: l.yaw, pitch: l.pitch, distance: l.distance } } else { Camera::Top { view: view_of(&heights, rect, whole, window, c.space.samples(lod)) } };
            let exaggeration = if l.three_d { shade::auto_exaggeration_3d(&heights, sea) } else { shade::auto_exaggeration(&heights, sea) } * l.relief;
            let contours = if l.contours { contour_step(range) } else { 0.0 };
            (l.size, Look { sun: l.sun, exaggeration, camera, contours, back: l.back, sky: l.sky, water: !field, ..Look::default() })
        }
    };
    let mut rgba = shade::shade(engine.gpu().map(|g| &**g), &relief, ov, surface, &shade_look, size);
    // Geometry, drawn over the picture seen from above.
    if let Some(g) = geo
        && look.is_none_or(|l| !l.three_d)
    {
        let mut shown = engine.geometry(c, g, cancel).map_err(|e| e.to_string())?;
        // A Forest's trees where its Grows on lets them stand, on the map's
        // ground as it is, as Apply keeps them on the ground it writes.
        let node = &c.nodes[massif_terrain::engine::resolve(c, g).0];
        if node.spec.id == "points.forest"
            && let massif_terrain::kernel::Geo::Points(p) = &*shown
        {
            let rule = massif_terrain::forest::grows_on(&node.params);
            if !rule.is_any() {
                let mut crowns = [4.0f32; massif_terrain::forest::SPECIES];
                for s in massif_terrain::forest::species_of(&node.params, |k| req.env.species(k)) {
                    crowns[s.slot] = s.crown();
                }
                let mut kept = p.clone();
                kept.items.retain(|q| rule.keeps(q.pos[0].floor() as i32, q.pos[2].floor() as i32, crowns[massif_terrain::forest::slot_of(q)] * q.scale, |x, z| req.env.ground_block(x, z)));
                shown = Arc::new(massif_terrain::kernel::Geo::Points(kept));
            }
        }
        let win = look.map_or([0.0, 0.0, 1.0, 1.0], |l| l.window);
        draw_geometry(&mut rgba, size, &shown, c, win, super::sockets::color(shown_kind).to_array());
    }
    // The wind, as arrows over the picture seen from above.
    if look.is_some_and(|l| !l.three_d && l.wind)
        && let Some(v) = wind_source(c, n)
    {
        let field = eval(v)?;
        if field.planes >= 2 {
            draw_wind(&mut rgba, size, &field, view_of(&heights, rect, whole, window, c.space.samples(lod)), rect);
        }
    }
    let kind = if shown_kind.is_raster() { kind } else { shown_kind };
    Ok(Some((size, rgba, range, Some(kind), None)))
}

/// The relief as the 3D view draws it: heights in blocks, sRGB colours
/// (clay, the height's tints or the colours given, the mask laid over),
/// openness to the sky for `exaggeration`.
/// What the 3D view shows of the map's whole result besides its relief:
/// the level of its water, and its layers of rock (top, bottom, colours).
#[derive(Default)]
struct Extra {
    water: Option<Grid>,
    layers: Vec<(Grid, Grid, Option<Grid>)>,
}

/// sRGB, 0 to 255, of a linear value.
fn srgb8(v: f32) -> u8 {
    let v = v.clamp(0.0, 1.0);
    ((if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }) * 255.0 + 0.5) as u8
}

/// Layers of rock as the 3D view takes them: the first ones each a slab,
/// the others laid into the last where it has no rock.
fn slabs_of(layers: &[(Grid, Grid, Option<Grid>)], n: usize) -> Vec<crate::terrain_view::Slab> {
    let mut slabs: Vec<crate::terrain_view::Slab> = Vec::new();
    for (top, bottom, colors) in layers {
        let w = top.rect.w as usize;
        if (top.rect.w as usize) < n || (top.rect.h as usize) < n || bottom.rect.w != top.rect.w {
            continue;
        }
        let shape: Vec<[f32; 2]> = (0..n * n)
            .map(|i| {
                let k = (i / n) * w + i % n;
                let (t, b) = (top.data[k], bottom.data[k]);
                if t - b > 0.5 { [t, b] } else { [t, t] }
            })
            .collect();
        let paint: Vec<[u8; 4]> = (0..n * n)
            .map(|i| match colors {
                Some(c) if c.rect.w == top.rect.w => {
                    let k = (i / n) * w + i % n;
                    [srgb8(c.plane(0)[k]), srgb8(c.plane(1.min(c.planes - 1))[k]), srgb8(c.plane(2.min(c.planes - 1))[k]), 255]
                }
                _ => [150, 143, 132, 255],
            })
            .collect();
        if slabs.len() < crate::terrain_view::MAX_SLABS {
            slabs.push(crate::terrain_view::Slab { top_bottom: shape, colors: paint });
        } else if let Some(last) = slabs.last_mut() {
            for i in 0..n * n {
                let [t, b] = last.top_bottom[i];
                if t - b <= 0.5 && shape[i][0] - shape[i][1] > 0.5 {
                    last.top_bottom[i] = shape[i];
                    last.colors[i] = paint[i];
                }
            }
        }
    }
    slabs
}

#[allow(clippy::too_many_arguments)]
fn relief_3d(heights: &Grid, colors: Option<&Grid>, overlay: Option<Overlay>, surface: Surface, sea: f32, side: f32, exaggeration: f32, extra: &Extra) -> crate::terrain_view::ViewData {
    let (w, h) = (heights.rect.w as usize, heights.rect.h as usize);
    let n = w.min(h);
    let at = |x: usize, z: usize| heights.data[z * w + x];
    let hs: Vec<f32> = (0..n * n).map(|i| at(i % n, i / n)).collect();
    let (lo, hi) = hs.iter().fold((f32::MAX, f32::MIN), |(a, b), &v| (a.min(v), b.max(v)));
    let spacing = side / n as f32;
    let srgb = |v: f32| {
        let v = v.clamp(0.0, 1.0);
        ((if v <= 0.003_130_8 { v * 12.92 } else { 1.055 * v.powf(1.0 / 2.4) - 0.055 }) * 255.0 + 0.5) as u8
    };
    let mix3 = |a: [f32; 3], b: [f32; 3], t: f32| [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t.clamp(0.0, 1.0));
    let smooth = |a: f32, b: f32, x: f32| {
        let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let given = colors.filter(|_| surface == Surface::Colour);
    let mut rgb: Vec<[u8; 3]> = (0..n * n)
        .map(|i| {
            let (x, z) = (i % n, i / n);
            if let Some(c) = given {
                let k = z * w + x;
                return [srgb(c.plane(0)[k]), srgb(c.plane(1.min(c.planes - 1))[k]), srgb(c.plane(2.min(c.planes - 1))[k])];
            }
            let y = hs[i];
            if surface == Surface::Clay {
                let t = (y - lo) / (hi - lo).max(1e-3);
                return mix3([150.0, 143.0, 132.0], [204.0, 198.0, 188.0], t).map(|v| v as u8);
            }
            // The height's tints, as the 2D viewer's: sand at the shore,
            // grass, forest, rock, snow on the tops.
            let (x0, x1, z0, z1) = (x.saturating_sub(1), (x + 1).min(n - 1), z.saturating_sub(1), (z + 1).min(n - 1));
            let dx = (hs[z * n + x1] - hs[z * n + x0]) / (spacing * (x1 - x0).max(1) as f32);
            let dz = (hs[z1 * n + x] - hs[z0 * n + x]) / (spacing * (z1 - z0).max(1) as f32);
            let steep = (1.0 - 1.0 / (1.0 + dx * dx + dz * dz).sqrt()) * 2.2;
            let t = ((y - sea) / (hi - sea).max(1.0)).clamp(0.0, 1.0);
            let mut c = mix3([0.62, 0.55, 0.38], [0.20, 0.30, 0.10], smooth(0.0, 0.03, t));
            c = mix3(c, [0.11, 0.19, 0.08], smooth(0.15, 0.45, t));
            c = mix3(c, [0.30, 0.27, 0.24], smooth(0.5, 0.75, t));
            c = mix3(c, [0.30, 0.27, 0.24], smooth(0.55, 0.9, steep.min(1.0)));
            c = mix3(c, [0.86, 0.88, 0.92], smooth(0.8, 0.9, t) * (1.0 - smooth(0.75, 1.0, steep.min(1.0))));
            c.map(srgb)
        })
        .collect();
    if let Some(o) = overlay {
        let mask = Grid { lod: o.mask.lod, rect: massif_terrain::space::Rect { x: 0, z: 0, w: n as u32, h: n as u32 }, planes: 1, data: (0..n * n).map(|i| o.mask.data[(i / n) * o.mask.rect.w as usize + i % n]).collect() };
        massif_terrain::preview::overlay(&mut rgb, &mask, o.color, o.opacity);
    }
    crate::terrain_view::ViewData {
        n,
        colors: rgb.iter().map(|c| [c[0], c[1], c[2], 255]).collect(),
        light: crate::terrain_view::occlusion(&hs, n, spacing, exaggeration),
        heights: hs,
        size: side,
        exaggeration,
        slabs: slabs_of(&extra.layers, n),
        // Water where it lies over the ground (far under it elsewhere).
        water: extra
            .water
            .as_ref()
            .filter(|g| g.rect.w == heights.rect.w)
            .map(|g| (0..n * n).map(|i| { let k = (i / n) * w + i % n; if g.data[k] > heights.data[k] + 0.01 { g.data[k] } else { -1.0e4 } }).collect())
            .unwrap_or_default(),
        coarse: Vec::new(),
        extent: None,
    }
}

/// A volume cut at height `y`, one sample of it under each sample of
/// `rect` at `lod` (1 inside, 0 outside): the bricks under them only, not
/// every block, so that a thumbnail of a large terrain stays quick.
fn volume_cut(engine: &Engine, c: &Compiled, src: (usize, u8), y: i32, lod: i8, rect: massif_terrain::space::Rect, cancel: &(dyn Fn() -> bool + Sync)) -> Result<Grid, massif_terrain::engine::EvalError> {
    use massif_terrain::kernel::BRICK;
    // Volumes lie in the map's blocks.
    let step = massif_terrain::space::Space::spacing(lod) * c.space.scale;
    let at = |i: u32, k: u32| -> [i32; 2] { [c.space.x0 + ((rect.x as f64 + i as f64 + 0.5) * step) as i32, c.space.z0 + ((rect.z as f64 + k as f64 + 0.5) * step) as i32] };
    let by = y.div_euclid(BRICK) * BRICK;
    let mut origins: Vec<[i32; 3]> = Vec::new();
    let mut index: std::collections::HashMap<[i32; 3], usize> = std::collections::HashMap::new();
    let mut which = Vec::with_capacity(rect.area());
    for k in 0..rect.h {
        for i in 0..rect.w {
            let [x, z] = at(i, k);
            let o = [x.div_euclid(BRICK) * BRICK, by, z.div_euclid(BRICK) * BRICK];
            let n = *index.entry(o).or_insert_with(|| {
                origins.push(o);
                origins.len() - 1
            });
            which.push((n, x, z));
        }
    }
    let bricks = engine.bricks(c, src, &origins, cancel)?;
    let mut out = Grid::filled(0, rect, 0.0);
    for (s, (n, x, z)) in which.into_iter().enumerate() {
        out.data[s] = massif_terrain::underground::fill(bricks[n].at(x, y, z)) as f32 / 255.0;
    }
    Ok(out)
}

/// Points, lines, footprints or instances drawn over a picture of the
/// terrain seen from above (`window`: the part of the terrain it shows, as
/// fractions), in `color`.
fn draw_geometry(rgba: &mut [u8], size: [usize; 2], geo: &massif_terrain::kernel::Geo, c: &Compiled, window: [f32; 4], color: [u8; 4]) {
    use massif_terrain::kernel::Geo;
    let (w, h) = (size[0] as f64, size[1] as f64);
    // Geometry lies in the map's blocks.
    let side = c.space.world_side();
    let (wx, wz) = ((window[2] - window[0]).max(1e-6) as f64, (window[3] - window[1]).max(1e-6) as f64);
    // The picture keeps the terrain's square in its middle.
    let fit = (w / wx).min(h / wz);
    let (ox, oz) = ((w - wx * fit) / 2.0, (h - wz * fit) / 2.0);
    let px = |x: f64, z: f64| -> (f64, f64) { (ox + ((x - c.space.x0 as f64) / side - window[0] as f64) * fit, oz + ((z - c.space.z0 as f64) / side - window[1] as f64) * fit) };
    let mut plot = |x: f64, y: f64, a: f32| {
        if x < 0.0 || y < 0.0 || x >= w || y >= h {
            return;
        }
        let k = (y as usize * size[0] + x as usize) * 4;
        for ch in 0..3 {
            rgba[k + ch] = (rgba[k + ch] as f32 * (1.0 - a) + color[ch] as f32 * a) as u8;
        }
    };
    let line = |a: (f64, f64), b: (f64, f64), plot: &mut dyn FnMut(f64, f64, f32)| {
        let n = ((b.0 - a.0).abs().max((b.1 - a.1).abs()).ceil() as usize).max(1);
        for k in 0..=n {
            let t = k as f64 / n as f64;
            plot(a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t, 1.0);
        }
    };
    let rect = |a: (f64, f64), b: (f64, f64), plot: &mut dyn FnMut(f64, f64, f32)| {
        line(a, (b.0, a.1), plot);
        line((b.0, a.1), b, plot);
        line(b, (a.0, b.1), plot);
        line((a.0, b.1), a, plot);
    };
    match geo {
        Geo::Points(p) if p.items.iter().any(|q| species_color(&q.kind).is_some()) => {
            // A Forest's trees: a small disc each, of its species' colour,
            // its crown's size where the picture is close enough.
            let scale = fit / side;
            for q in &p.items {
                let (x, y) = px(q.pos[0], q.pos[2]);
                if x < -8.0 || y < -8.0 || x >= w + 8.0 || y >= h + 8.0 {
                    continue;
                }
                let tint = species_color(&q.kind).unwrap_or([color[0], color[1], color[2]]);
                let r = (scale * 3.5 * q.scale as f64).clamp(1.1, 9.0);
                let ri = r.ceil() as i32 + 1;
                for dz in -ri..=ri {
                    for dx in -ri..=ri {
                        let d = ((dx * dx + dz * dz) as f64).sqrt();
                        let (fx, fy) = (x + dx as f64, y + dz as f64);
                        if fx < 0.0 || fy < 0.0 || fx >= w || fy >= h || d > r + 0.8 {
                            continue;
                        }
                        // A dark rim round a disc large enough reads over any
                        // ground; a dot is its colour alone.
                        let (c, a) = if r >= 2.5 && d > r - 0.3 { ([12u8, 16, 12], 0.55) } else if d > r { (tint, 0.5) } else { (tint, 1.0) };
                        let k = (fy as usize * size[0] + fx as usize) * 4;
                        for ch in 0..3 {
                            rgba[k + ch] = (rgba[k + ch] as f32 * (1.0 - a) + c[ch] as f32 * a) as u8;
                        }
                    }
                }
            }
        }
        Geo::Points(p) => {
            let r = (fit / side * 3.0).clamp(1.0, 3.0);
            for q in &p.items {
                let (x, y) = px(q.pos[0], q.pos[2]);
                let ri = r.ceil() as i32;
                for dz in -ri..=ri {
                    for dx in -ri..=ri {
                        let d = ((dx * dx + dz * dz) as f64).sqrt();
                        if d <= r {
                            plot(x + dx as f64, y + dz as f64, if d > r - 1.0 { 0.6 } else { 1.0 });
                        }
                    }
                }
            }
        }
        Geo::Splines(s) => {
            for l in &s.lines {
                let pts: Vec<(f64, f64)> = l.points.iter().map(|p| px(p[0], p[2])).collect();
                for pair in pts.windows(2) {
                    line(pair[0], pair[1], &mut plot);
                }
                if l.closed && pts.len() > 2 {
                    line(pts[pts.len() - 1], pts[0], &mut plot);
                }
            }
        }
        Geo::Footprints(f) => {
            for q in &f.items {
                rect(px(q.min[0] as f64, q.min[1] as f64), px(q.max[0] as f64, q.max[1] as f64), &mut plot);
            }
        }
        Geo::Instances(i) => {
            for q in &i.items {
                rect(px(q.bbox.0[0] as f64, q.bbox.0[2] as f64), px(q.bbox.1[0] as f64 + 1.0, q.bbox.1[2] as f64 + 1.0), &mut plot);
            }
        }
    }
}

/// The colour a Forest's species is drawn in, by the tree generator's
/// name of its kind; `None` for points of anything else.
pub(crate) fn species_color(kind: &str) -> Option<[u8; 3]> {
    Some(match kind {
        "Oak" => [104, 178, 74],
        "Spruce" => [38, 118, 98],
        "Birch" => [206, 220, 120],
        "Cherry" => [240, 150, 196],
        "Palm" => [170, 214, 64],
        "Willow" => [128, 196, 160],
        "Acacia" => [218, 160, 64],
        "Dead tree" => [150, 116, 84],
        "Great oak" => [58, 144, 52],
        "Giant sequoia" => [184, 92, 56],
        _ => return None,
    })
}

/// The first Vector output of node `n`: a wind the 2D viewer draws as
/// arrows over whichever of the node's outputs it shows.
fn wind_source(c: &Compiled, n: usize) -> Option<(usize, u8)> {
    let spec = c.nodes[n].spec;
    if spec.is_output() {
        return None;
    }
    spec.outputs.iter().position(|o| o.kind == PortKind::Vector).map(|p| (n, p as u8))
}

/// Arrows along the vector field `v` (its samples `rect`) over a picture
/// of `size` pixels showing `view` (samples from `rect`'s corner), as the
/// relief is fitted in it: each points the way the wind blows, longer
/// where it blows harder. Drawn once into the picture, they never move.
fn draw_wind(rgba: &mut [u8], size: [usize; 2], v: &Grid, view: [f32; 4], rect: massif_terrain::space::Rect) {
    let (w, h) = (size[0] as f32, size[1] as f32);
    let (vw, vh) = ((view[2] - view[0]).max(1e-6), (view[3] - view[1]).max(1e-6));
    let fit = (w / vw).min(h / vh);
    let (ox, oz) = ((w - vw * fit) / 2.0, (h - vh * fit) / 2.0);
    let (xs, zs) = (v.plane(0), v.plane(1));
    let top = xs.iter().zip(zs).map(|(a, b)| (a * a + b * b).sqrt()).fold(1e-6f32, f32::max);
    let step = (w.min(h) / 20.0).clamp(22.0, 44.0);
    let mut plot = |x: f32, y: f32, r: f32, color: [u8; 3], alpha: f32| {
        let ri = r.ceil() as i32;
        for dy in -ri..=ri {
            for dx in -ri..=ri {
                let (px, py) = (x.round() as i32 + dx, y.round() as i32 + dy);
                let d = ((px as f32 - x).powi(2) + (py as f32 - y).powi(2)).sqrt();
                if px < 0 || py < 0 || px >= size[0] as i32 || py >= size[1] as i32 || d > r + 0.5 {
                    continue;
                }
                let a = alpha * (r + 0.5 - d).clamp(0.0, 1.0);
                let k = (py as usize * size[0] + px as usize) * 4;
                for ch in 0..3 {
                    rgba[k + ch] = (rgba[k + ch] as f32 * (1.0 - a) + color[ch] as f32 * a) as u8;
                }
            }
        }
    };
    let mut line = |a: (f32, f32), b: (f32, f32), r: f32, color: [u8; 3], alpha: f32| {
        let n = ((b.0 - a.0).abs().max((b.1 - a.1).abs()) * 2.0).ceil().max(1.0) as usize;
        for k in 0..=n {
            let t = k as f32 / n as f32;
            plot(a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t, r, color, alpha);
        }
    };
    let (cols, rows) = ((w / step) as i32, (h / step) as i32);
    let (x0, y0) = ((w - cols as f32 * step) / 2.0 + step / 2.0, (h - rows as f32 * step) / 2.0 + step / 2.0);
    let mut arrows = Vec::new();
    let (g0, g1) = (Grid { lod: v.lod, rect: v.rect, planes: 1, data: xs.to_vec() }, Grid { lod: v.lod, rect: v.rect, planes: 1, data: zs.to_vec() });
    for j in 0..rows {
        for i in 0..cols {
            let (px, py) = (x0 + i as f32 * step, y0 + j as f32 * step);
            // The sample under the arrow's middle.
            let (u, s) = (view[0] + (px - ox) / fit, view[1] + (py - oz) / fit);
            if u < 0.0 || s < 0.0 || u > rect.w as f32 - 1.0 || s > rect.h as f32 - 1.0 {
                continue;
            }
            let (gu, gs) = (rect.x as f64 + u as f64, rect.z as f64 + s as f64);
            arrows.push((px, py, g0.bilinear(gu, gs), g1.bilinear(gu, gs)));
            if arrows.len() > 4000 {
                break;
            }
        }
    }
    for (px, py, dx, dz) in arrows {
        let l = (dx * dx + dz * dz).sqrt();
        if l < 1e-6 {
            continue;
        }
        let (ux, uz) = (dx / l, dz / l);
        let len = step * 0.42 * (0.3 + 0.7 * (l / top).min(1.0));
        let (a, b) = ((px - ux * len, py - uz * len), (px + ux * len, py + uz * len));
        let head = (len * 0.5).clamp(3.0, 7.0);
        let wings = [(b.0 - (ux * 0.87 - uz * 0.5) * head, b.1 - (uz * 0.87 + ux * 0.5) * head), (b.0 - (ux * 0.87 + uz * 0.5) * head, b.1 - (uz * 0.87 - ux * 0.5) * head)];
        // A dark edge under a light line reads over any ground.
        for (r, color, alpha) in [(1.6, [10u8, 12, 14], 0.55), (0.7, [250u8, 250, 248], 0.95)] {
            line(a, b, r, color, alpha);
            for wing in wings {
                line(b, wing, r, color, alpha);
            }
        }
    }
}

/// The window, in fractions of the terrain, as samples of `grid` (whose
/// rect is `rect` among `n` samples a side).
fn view_of(grid: &Grid, rect: massif_terrain::space::Rect, _whole: massif_terrain::space::Rect, window: [f32; 4], n: u32) -> [f32; 4] {
    let _ = grid;
    let n = n as f32;
    [window[0] * n - rect.x as f32, window[1] * n - rect.z as f32, window[2] * n - rect.x as f32, window[3] * n - rect.z as f32]
}

/// Contour lines a sensible number of blocks apart for a range of heights.
fn contour_step(range: (f32, f32)) -> f32 {
    let span = (range.1 - range.0).max(1.0);
    [4.0, 8.0, 16.0, 25.0, 50.0, 100.0].into_iter().find(|s| span / s <= 24.0).unwrap_or(200.0)
}

/// A vector field as colours: its direction as the hue, its strength as
/// the saturation (linear light).
fn vector_colors(v: &Grid) -> Grid {
    let n = v.rect.area();
    let (x, z) = (v.plane(0), if v.planes > 1 { v.plane(1) } else { v.plane(0) });
    let max = x.iter().zip(z).map(|(a, b)| (a * a + b * b).sqrt()).fold(1e-6f32, f32::max);
    let mut out = vec![0.0; 3 * n];
    for i in 0..n {
        let a = z[i].atan2(x[i]);
        let s = ((x[i] * x[i] + z[i] * z[i]).sqrt() / max).clamp(0.0, 1.0);
        let h = (a / std::f32::consts::TAU).rem_euclid(1.0) * 6.0;
        let f = |k: f32| {
            let t = ((h + k) % 6.0 - 3.0).abs() - 1.0;
            t.clamp(0.0, 1.0)
        };
        let rgb = [f(0.0), f(4.0), f(2.0)];
        for q in 0..3 {
            let c = 0.5 + (rgb[q] - 0.5) * s;
            out[q * n + i] = (c * c).max(0.0);
        }
    }
    Grid { lod: v.lod, rect: v.rect, planes: 3, data: out }
}

/// Ids as their colours (linear light); an id with no colour gets one of
/// its own.
fn category_colors(ids: &Grid, table: &[[u8; 3]]) -> Grid {
    let n = ids.rect.area();
    let lin = |b: u8| {
        let v = b as f32 / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    let mut out = vec![0.0; 3 * n];
    for (i, v) in ids.plane(0).iter().enumerate() {
        let id = v.round().max(0.0) as usize;
        // A palette's block not yet a terrain of the world: its colour.
        let pending = u16::try_from(id).ok().and_then(massif_core::graph::materials::material).map(|m| m.color);
        let c = table.get(id).copied().or(pending).unwrap_or_else(|| {
            let h = (id as u32).wrapping_mul(2654435761);
            [(h >> 24) as u8 | 64, (h >> 16) as u8 | 64, (h >> 8) as u8 | 64]
        });
        for q in 0..3 {
            out[q * n + i] = lin(c[q]);
        }
    }
    Grid { lod: ids.lod, rect: ids.rect, planes: 3, data: out }
}

/// For callers with no map.
pub fn no_env() -> Arc<dyn Env> {
    Arc::new(NoEnv)
}
