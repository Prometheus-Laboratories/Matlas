//! The Workshop: the top bar's Workshop button and File ▸ Workshop…, the
//! window where the community's content is discovered and installed
//! (brushes, trees, materials, node graphs, structures, maps; village and
//! architecture packs with 1.5), updated
//! and removed (see `docs/packages.md` and `docs/workshop-design.md`). What is
//! installed is used through the tools (and, later, the shared Asset
//! Library), not from here: Installed only lists it, to update or remove.
//!
//! The index and the downloads come on threads of their own; the window
//! only shows what has arrived. The tools find what is installed through
//! [`installed`], a list kept in memory and read again after each change.

use crate::theme::{self, Icon, Palette, RichTextExt};
use egui::{Color32, ColorImage, Rect, RichText, Sense, TextureHandle, Ui, vec2};
use massif_core::package::{Id, Kind, Permission};
use massif_packages::{Index, IndexPackage, IndexVersion, Plan, Store, fetch};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::sync::Arc;
#[cfg(not(test))]
use std::sync::RwLock;

/// How long the index read is fresh, in seconds.
const FRESH: u64 = 60 * 60;
/// The largest picture read for a card or a page.
const MAX_PICTURE_BYTES: u64 = 8 << 20;
const CACHE: &str = "index-cache.json";

/// A picture of the index (a URL or a file), its bytes; for the covers.
pub fn fetch_picture(location: &str) -> Option<Vec<u8>> {
    fetch::fetch(location, MAX_PICTURE_BYTES, &mut |_| {}).ok()
}

/// The packages folder of this installation (none in tests).
pub fn root() -> Option<PathBuf> {
    if cfg!(test) { None } else { eframe::storage_dir("massif").map(|d| d.join("packages")) }
}

// ------------------------------------------------------------ for the tools

/// A package installed, as the tools see it.
#[derive(Debug, Clone)]
pub struct Installed {
    pub id: Id,
    pub kind: Kind,
    pub name: String,
    pub dir: PathBuf,
}

/// A composite node of an installed node-graph package, for the Node
/// Library.
#[derive(Debug, Clone)]
pub struct InstalledComposite {
    /// `workshop:<package id>/<file stem>`: how the library names it.
    pub key: String,
    /// The package's name, shown in its summary.
    pub package: String,
    /// The package's id: the Asset Library's category.
    pub package_id: String,
    pub component: massif_terrain::model::Component,
    /// Its picture: `composites/<stem>.png` or `.jpg` beside it, else the
    /// package's first preview.
    pub picture: Option<PathBuf>,
}

impl InstalledComposite {
    /// Whether the document's composite `d` is a copy of this one, whole,
    /// settings and ports with the nodes, so that a copy of an older version
    /// of the package is not taken for this one: whatever its own version
    /// and the source it names, its nodes either as the package has them
    /// or brought to their latest versions, as a pick or an update brings
    /// them.
    pub fn is_copied_as(&self, d: &massif_terrain::model::Component) -> bool {
        let mut c = self.component.clone();
        c.version = d.version;
        c.source.clone_from(&d.source);
        if c == *d {
            return true;
        }
        for n in c.nodes.values_mut() {
            massif_terrain::update::node(n);
        }
        c == *d
    }
}

/// A SatMap palette of an installed node-graph package
/// (`palettes/<stem>.json`), offered in SatMap's Palette list: picking it
/// sets the node to Custom with its colours and its blocks.
#[derive(Debug, Clone, serde::Deserialize)]
pub struct InstalledPalette {
    /// `workshop:<package id>/<file stem>`.
    #[serde(skip)]
    pub key: String,
    /// The package's name.
    #[serde(skip)]
    pub package: String,
    /// The package's id: its group in the Node Library.
    #[serde(skip)]
    pub package_id: String,
    pub label: String,
    #[serde(default)]
    pub help: String,
    /// The ground's and the rock's gradients over the height, sRGB stops.
    #[serde(deserialize_with = "stops")]
    pub ground: Vec<(f64, String)>,
    #[serde(deserialize_with = "stops")]
    pub rock: Vec<(f64, String)>,
    pub sediment: String,
    pub gully: String,
    /// The blocks Apply lays: one of SatMap's Blocks (a palette Massif
    /// ships), else those nearest to the colours.
    #[serde(default)]
    pub blocks: Option<String>,
    /// SatMap's Shift it is made for (negative: snow lower), if any.
    #[serde(default)]
    pub shift: Option<f64>,
    /// The slopes where rock starts to show and where only rock shows, in
    /// degrees, if it sets them.
    #[serde(default)]
    pub rock_from: Option<f64>,
    #[serde(default)]
    pub rock_to: Option<f64>,
}

fn stops<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Vec<(f64, String)>, D::Error> {
    #[derive(serde::Deserialize)]
    struct Stop {
        at: f64,
        color: String,
    }
    let v: Vec<Stop> = serde::Deserialize::deserialize(d)?;
    Ok(v.into_iter().map(|s| (s.at, s.color)).collect())
}

impl InstalledPalette {
    pub fn colours(&self) -> massif_terrain::satmap::Colours<'_> {
        massif_terrain::satmap::Colours { ground: &self.ground, rock: &self.rock, sediment: &self.sediment, gully: &self.gully }
    }

    /// The SatMap settings that make it: Custom, its colours and blocks,
    /// and the Shift and rock slopes it sets.
    pub fn settings(&self) -> Vec<(&'static str, serde_json::Value)> {
        let grad = |g: &[(f64, String)]| serde_json::Value::Array(g.iter().map(|(at, c)| serde_json::json!({ "at": at, "color": c })).collect());
        let blocks = self.blocks.clone().filter(|b| massif_terrain::satmap::blocks_of(b).is_some()).unwrap_or_else(|| "colours".into());
        let mut out = vec![("palette", "custom".into()), ("ground", grad(&self.ground)), ("rock", grad(&self.rock)), ("sediment", self.sediment.clone().into()), ("gully", self.gully.clone().into()), ("blocks", blocks.into())];
        out.extend(self.shift.filter(|s| s.is_finite()).map(|s| ("shift", s.clamp(-1.0, 1.0).into())));
        out.extend(self.rock_from.filter(|s| s.is_finite()).map(|s| ("rock_from", s.clamp(0.0, 90.0).into())));
        out.extend(self.rock_to.filter(|s| s.is_finite()).map(|s| ("rock_to", s.clamp(0.0, 90.0).into())));
        out
    }

    /// What the Node Library adds for it: a SatMap with its settings.
    pub fn library_id(&self) -> String {
        format!("{PALETTE_ENTRY}{}", self.key)
    }
}

/// The start of a Node Library entry that adds a SatMap with an installed
/// palette.
pub const PALETTE_ENTRY: &str = "satmap-palette:";

/// A whole terrain graph of an installed node-graph package, for the
/// Library's examples.
#[derive(Debug, Clone)]
pub struct InstalledGraph {
    /// `workshop:<package id>/<file stem>`.
    pub key: String,
    /// The package's name.
    pub package: String,
    /// The graph's name: its file's, as the package's README would say it.
    pub name: String,
    /// What it makes: the package's summary.
    pub summary: String,
    pub json: String,
    /// Its picture: the package's first preview, else its icon.
    pub picture: Option<PathBuf>,
}

#[derive(Debug, Clone, Default)]
struct Snapshot {
    items: Vec<Installed>,
    extensions: Vec<InstalledExtension>,
    composites: Vec<InstalledComposite>,
    palettes: Vec<InstalledPalette>,
    graphs: Vec<InstalledGraph>,
    /// The Pattern tool's grounds of the preset packages, by package name.
    patterns: Vec<(String, Vec<crate::tools::PatternPreset>)>,
}

#[cfg(not(test))]
static INSTALLED: RwLock<Option<Snapshot>> = RwLock::new(None);

// Tests run side by side in one process: each keeps its own list.
#[cfg(test)]
thread_local! {
    static INSTALLED: std::cell::RefCell<Option<Snapshot>> = const { std::cell::RefCell::new(None) };
}

// How many times what is installed was read: a graph open follows its
// packages again when it changes.
#[cfg(not(test))]
static REVISION: AtomicU32 = AtomicU32::new(0);

#[cfg(test)]
thread_local! {
    static REVISION: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// Changes each time what is installed is read again (a package installed,
/// updated or removed).
pub fn revision() -> u32 {
    #[cfg(not(test))]
    return REVISION.load(Ordering::Relaxed);
    #[cfg(test)]
    REVISION.with(|r| r.get())
}

fn bump_revision() {
    #[cfg(not(test))]
    REVISION.fetch_add(1, Ordering::Relaxed);
    #[cfg(test)]
    REVISION.with(|r| r.set(r.get() + 1));
}

/// The composites installed, as a test wants them.
#[cfg(test)]
pub fn set_composites(composites: Vec<InstalledComposite>) {
    INSTALLED.with(|i| *i.borrow_mut() = Some(Snapshot { composites, ..Snapshot::default() }));
    bump_revision();
}

fn snapshot() -> Snapshot {
    #[cfg(not(test))]
    let s = INSTALLED.read().unwrap_or_else(|e| e.into_inner()).clone();
    #[cfg(test)]
    let s = INSTALLED.with(|i| i.borrow().clone());
    s.unwrap_or_default()
}

/// The composites of the node-graph packages in `items`.
fn read_composites(items: &[Installed], pictures: &HashMap<String, PathBuf>) -> Vec<InstalledComposite> {
    let mut out = Vec::new();
    for i in items.iter().filter(|i| i.kind == Kind::GraphTemplate) {
        let Ok(read) = std::fs::read_dir(i.dir.join("composites")) else { continue };
        let mut files: Vec<PathBuf> = read.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "json")).collect();
        files.sort();
        for f in files {
            let stem = f.file_stem().and_then(|s| s.to_str()).unwrap_or("composite").to_owned();
            match std::fs::read(&f).map_err(|e| e.to_string()).and_then(|b| serde_json::from_slice::<massif_terrain::model::Component>(&b).map_err(|e| e.to_string())) {
                Ok(component) => {
                    let own = ["png", "jpg"].iter().map(|x| f.with_extension(x)).find(|p| p.is_file());
                    let picture = own.or_else(|| pictures.get(i.id.as_str()).cloned());
                    out.push(InstalledComposite { key: format!("workshop:{}/{stem}", i.id), package: i.name.clone(), package_id: i.id.to_string(), component, picture })
                }
                Err(e) => log::warn!("{}: {e}", f.display()),
            }
        }
    }
    out
}

/// The SatMap palettes of the node-graph packages installed.
fn read_palettes(items: &[Installed]) -> Vec<InstalledPalette> {
    let mut out = Vec::new();
    for i in items.iter().filter(|i| i.kind == Kind::GraphTemplate) {
        for f in json_files(&i.dir.join("palettes"), ".json") {
            let stem = f.file_stem().and_then(|s| s.to_str()).unwrap_or("palette").to_owned();
            match std::fs::read(&f).map_err(|e| e.to_string()).and_then(|b| serde_json::from_slice::<InstalledPalette>(&b).map_err(|e| e.to_string())) {
                Ok(mut p) => {
                    p.key = format!("workshop:{}/{stem}", i.id);
                    p.package = i.name.clone();
                    p.package_id = i.id.to_string();
                    out.push(p);
                }
                Err(e) => log::warn!("{}: {e}", f.display()),
            }
        }
    }
    out
}

/// The JSON files of `dir`, sorted.
fn json_files(dir: &std::path::Path, suffix: &str) -> Vec<PathBuf> {
    let Ok(read) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut files: Vec<PathBuf> = read.flatten().map(|e| e.path()).filter(|p| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.ends_with(suffix))).collect();
    files.sort();
    files
}

/// "snowy-taiga" → "Snowy taiga".
fn title_of(stem: &str) -> String {
    let s = stem.replace(['-', '_'], " ");
    let mut c = s.chars();
    c.next().map_or(String::new(), |f| f.to_uppercase().collect::<String>() + c.as_str())
}

/// The whole graphs of the node-graph packages in `entries`.
fn read_graphs(entries: &[&massif_packages::Entry]) -> Vec<InstalledGraph> {
    let mut out = Vec::new();
    for e in entries.iter().filter(|e| e.manifest.kind == Kind::GraphTemplate) {
        let picture = e.manifest.previews.first().or(e.manifest.icon.as_ref()).map(|p| e.dir.join(p)).filter(|p| p.is_file());
        for f in json_files(&e.dir.join("graphs"), ".terrain.json") {
            let stem = f.file_name().and_then(|n| n.to_str()).unwrap_or("graph").trim_end_matches(".terrain.json").to_owned();
            match std::fs::read_to_string(&f) {
                Ok(json) if massif_terrain::model::Graph::from_json(&json).is_ok() => out.push(InstalledGraph {
                    key: format!("workshop:{}/{stem}", e.manifest.id),
                    package: e.manifest.name.clone(),
                    name: title_of(&stem),
                    summary: e.manifest.summary.clone(),
                    json,
                    picture: picture.clone(),
                }),
                _ => log::warn!("{}: not a terrain graph", f.display()),
            }
        }
    }
    out
}

/// The Pattern tool's grounds of the preset packages in `items`.
fn read_patterns(items: &[Installed]) -> Vec<(String, Vec<crate::tools::PatternPreset>)> {
    let mut out = Vec::new();
    for i in items.iter().filter(|i| i.kind == Kind::Preset) {
        let presets: Vec<crate::tools::PatternPreset> = json_files(&i.dir.join("presets/pattern"), ".json")
            .into_iter()
            .filter_map(|f| match std::fs::read(&f).map_err(|e| e.to_string()).and_then(|b| serde_json::from_slice::<crate::tools::PatternPreset>(&b).map_err(|e| e.to_string())) {
                Ok(mut p) => {
                    p.palette.clear();
                    Some(p)
                }
                Err(e) => {
                    log::warn!("{}: {e}", f.display());
                    None
                }
            })
            .collect();
        if !presets.is_empty() {
            out.push((i.name.clone(), presets));
        }
    }
    out
}

/// Read again what is installed, for [`installed`].
pub fn refresh_installed(store: &Store) {
    let items: Vec<Installed> = store.entries().map(|e| Installed { id: e.manifest.id.clone(), kind: e.manifest.kind, name: e.manifest.name.clone(), dir: e.dir.clone() }).collect();
    let entries: Vec<&massif_packages::Entry> = store.entries().collect();
    let extensions = entries
        .iter()
        .filter(|e| e.manifest.kind == Kind::Extension)
        .map(|e| InstalledExtension {
            id: e.manifest.id.clone(),
            name: e.manifest.name.clone(),
            version: e.manifest.version.clone(),
            summary: e.manifest.summary.clone(),
            dir: e.dir.clone(),
            entry: e.manifest.entry.clone(),
            export_hooks: e.record.permissions.contains(&massif_core::package::Permission::ExportHooks),
        })
        .collect();
    let pictures: HashMap<String, PathBuf> = entries.iter().filter_map(|e| e.manifest.previews.first().or(e.manifest.icon.as_ref()).map(|p| (e.manifest.id.as_str().to_owned(), e.dir.join(p)))).filter(|(_, p)| p.is_file()).collect();
    let snap = Snapshot { composites: read_composites(&items, &pictures), palettes: read_palettes(&items), graphs: read_graphs(&entries), patterns: read_patterns(&items), items, extensions };
    #[cfg(not(test))]
    {
        *INSTALLED.write().unwrap_or_else(|e| e.into_inner()) = Some(snap);
    }
    #[cfg(test)]
    INSTALLED.with(|i| *i.borrow_mut() = Some(snap));
    bump_revision();
}

/// An extension installed, for Settings ▸ Extensions and the export.
#[derive(Debug, Clone)]
pub struct InstalledExtension {
    pub id: Id,
    pub name: String,
    pub version: String,
    pub summary: String,
    pub dir: PathBuf,
    pub entry: Option<String>,
    /// Whether the user let it run during exports (`export.hooks`).
    pub export_hooks: bool,
}

/// The extensions installed.
pub fn extensions() -> Vec<InstalledExtension> {
    snapshot().extensions
}

/// The export hooks of the extensions installed and not switched `off`
/// (by id). One that cannot start gives a hook that fails the export,
/// saying why, rather than leaving its work out unseen.
pub fn export_hooks(off: &[String]) -> massif_anvil::hooks::Hooks {
    struct Broken(String, String);
    impl massif_anvil::hooks::ChunkHook for Broken {
        fn name(&self) -> &str {
            &self.0
        }
        fn chunk(&self, _: &massif_anvil::hooks::ChunkView) -> Result<Vec<(String, massif_anvil::hooks::Tag)>, String> {
            Err(format!("{} (switch it off in Settings ▸ Extensions to export without it)", self.1))
        }
    }
    let mut hooks = massif_anvil::hooks::Hooks::default();
    for x in extensions().into_iter().filter(|x| x.export_hooks && !off.iter().any(|o| *o == x.id.to_string())) {
        let Some(entry) = &x.entry else { continue };
        match massif_script::extension::Extension::load(&x.id.to_string(), &x.name, &x.dir, entry).and_then(|e| e.export_hook()) {
            Ok(Some(h)) => hooks.0.push(h),
            Ok(None) => {}
            Err(e) => hooks.0.push(std::sync::Arc::new(Broken(x.name.clone(), e))),
        }
    }
    hooks
}

/// The packages of `kind` installed.
pub fn installed(kind: Kind) -> Vec<Installed> {
    snapshot().items.into_iter().filter(|i| i.kind == kind).collect()
}

/// The composite nodes of the node graphs installed.
pub fn composites() -> Vec<InstalledComposite> {
    snapshot().composites
}

/// Brings the graph's copies of Workshop composites up to the versions
/// `installed`, as its nodes are when it is opened: a copy whose package
/// now has a later version of it becomes that version (its nodes at their
/// latest), under its name in the graph. A copy taken before copies said
/// where they came from is known by its label, its nodes and its settings.
/// How many changed.
pub fn follow_packages(graph: &mut massif_terrain::model::Graph, installed: &[InstalledComposite]) -> usize {
    let mut changed = 0;
    for comp in graph.components.values_mut() {
        let (from, had) = match comp.source.rsplit_once('@') {
            Some((key, v)) => (installed.iter().find(|c| c.key == key), v.parse::<u16>().unwrap_or(1)),
            None if comp.source.is_empty() => {
                let names = |c: &massif_terrain::model::Component| (c.nodes.keys().cloned().collect::<Vec<_>>(), c.exposed.iter().map(|e| e.name.clone()).collect::<Vec<_>>());
                (installed.iter().find(|c| c.component.label == comp.label && names(&c.component) == names(comp)), 1)
            }
            None => (None, 1),
        };
        let Some(from) = from.filter(|c| c.component.version > had) else { continue };
        let mut new = from.component.clone();
        new.source = format!("{}@{}", from.key, from.component.version);
        new.version = comp.version;
        for n in new.nodes.values_mut() {
            massif_terrain::update::node(n);
        }
        *comp = new;
        changed += 1;
    }
    changed
}

/// The SatMap palettes of the node graphs installed.
pub fn palettes() -> Vec<InstalledPalette> {
    snapshot().palettes
}

/// The whole graphs of the node graphs installed.
pub fn graphs() -> Vec<InstalledGraph> {
    snapshot().graphs
}

/// The Pattern tool's grounds installed, by package.
pub fn pattern_presets() -> Vec<(String, Vec<crate::tools::PatternPreset>)> {
    snapshot().patterns
}

/// The brush packs' folders of brushes, named after their package.
pub fn brush_dirs() -> Vec<(String, PathBuf)> {
    installed(Kind::BrushPack).into_iter().map(|i| (i.name, i.dir.join("brushes"))).filter(|(_, d)| d.is_dir()).collect()
}

/// The trees' and materials' `.massifpack` files, for the Packs panel.
pub fn layer_pack_files() -> Vec<PathBuf> {
    let mut all = installed(Kind::TreePack);
    all.extend(installed(Kind::MaterialPack));
    all.into_iter().map(|i| i.dir.join("pack.massifpack")).filter(|p| p.is_file()).collect()
}

/// Whether `path` lies in the packages folder (the Workshop's to remove).
pub fn is_installed_file(path: &std::path::Path) -> bool {
    root().is_some_and(|r| path.starts_with(r))
}

// ------------------------------------------------------------------- state

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Section {
    #[default]
    Browse,
    Installed,
    Updates,
}

/// A download and install running.
struct Job {
    id: Id,
    progress: Arc<AtomicU32>,
    rx: Receiver<Result<String, String>>,
}

enum Picture {
    Loading(Receiver<Option<ColorImage>>),
    Ready(TextureHandle),
    Failed,
}

/// A tree pack's trees, for its page: name, layer, picture.
enum Trees {
    Loading(Receiver<Vec<(String, String, ColorImage)>>),
    Ready(Vec<(String, String, TextureHandle)>),
}

enum Readme {
    Loading(Receiver<Option<String>>),
    Ready(Vec<crate::help::Block>),
    Failed,
}

/// What the user asked to do with a package installed, done by the app
/// once the Workshop is closed.
#[derive(Debug, Clone, PartialEq)]
pub enum Use {
    /// Open a copy of a map package's map.
    OpenMap(PathBuf),
}

/// The schematics of a structures package, sorted.
pub fn schematics_of(dir: &std::path::Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![dir.join("structures")];
    while let Some(d) = stack.pop() {
        let Ok(read) = std::fs::read_dir(&d) else { continue };
        for e in read.flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().and_then(|x| x.to_str()).is_some_and(|x| massif_objects::EXTENSIONS.contains(&x.to_ascii_lowercase().as_str())) {
                out.push(p);
            }
        }
    }
    out.sort();
    out
}

/// What waits for the user's yes.
enum Confirm {
    Install(Id, Plan),
    Remove(Id),
}

#[derive(serde::Serialize, serde::Deserialize)]
struct Cached {
    location: String,
    read_at: u64,
    index: Index,
}

/// How Browse orders its cards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sort {
    /// As the index lists them.
    #[default]
    Featured,
    /// Their latest version first.
    Updated,
    /// The newest packages first.
    Created,
    /// The best rated first, those without enough votes last.
    Rating,
}

/// The fewest votes a rating is shown with.
pub const MIN_VOTES: u32 = 5;

/// A package's rating as a card and its page say it: `70 %`, or that it
/// has too few votes.
pub fn rating_text(p: &IndexPackage) -> String {
    match p.rating.filter(|_| p.votes >= MIN_VOTES) {
        Some(r) => format!("{} %", (r * 100.0).round() as u32),
        None => tr!("No votes yet").to_owned(),
    }
}

/// When a package came out: its first version's date (`2026-12-04`).
pub fn created(p: &IndexPackage) -> String {
    let first = p.versions.iter().map(|v| v.published.as_str()).filter(|d| !d.is_empty()).min().unwrap_or("");
    let d = if p.created.is_empty() { first } else { &p.created };
    d.chars().take(10).collect()
}

/// When a package's latest version came out.
fn updated(p: &IndexPackage) -> &str {
    p.versions.iter().find(|v| v.version == p.latest).or(p.versions.first()).map_or("", |v| v.published.as_str())
}

#[derive(Default)]
pub struct Workshop {
    root: Option<PathBuf>,
    store: Option<Store>,
    store_error: Option<String>,
    /// Where the index is read (a URL or a file).
    pub location: String,
    index: Option<Index>,
    read_at: Option<u64>,
    /// Why the index could not be read now (the cached one shown).
    offline: Option<String>,
    refreshing: Option<Receiver<Result<Index, String>>>,
    /// When the index was last asked for, so that a check that fails is not
    /// tried again at once.
    asked_at: Option<std::time::Instant>,
    job: Option<Job>,
    pictures: HashMap<String, Picture>,
    readmes: HashMap<String, Readme>,
    trees: HashMap<String, Trees>,
    /// Where the trees' carousel is to slide to (its arrows).
    trees_to: Option<f32>,
    confirm: Option<Confirm>,
    pub section: Section,
    pub kind: Option<Kind>,
    pub query: String,
    /// How Browse orders the cards, and whether it shows only the well
    /// rated.
    pub sort: Sort,
    pub well_rated: bool,
    /// The package whose page is shown.
    pub page: Option<Id>,
    preview: usize,
    /// Something was installed or removed: the tools read their lists again.
    changed: bool,
    /// What to tell the user: the text, whether it is an error.
    messages: Vec<(String, bool)>,
    /// The cards' covers, drawn from the packages' metadata.
    pub(crate) covers: crate::workshop_cover::Covers,
    /// What the user asked to do with a package installed.
    pub wanted: Option<Use>,
}

impl Workshop {
    /// The Workshop of this installation, its index read in the background
    /// when it is older than an hour, so that the header's dot tells of an
    /// update published since.
    pub fn start(&mut self, ctx: &egui::Context, setting: &str) {
        self.open_at(root(), setting);
        if self.read_at.is_none_or(|t| massif_packages::now_secs().saturating_sub(t) > FRESH) {
            self.refresh(ctx);
        }
    }

    /// The Workshop of the packages folder `root` (tests give their own).
    pub fn open_at(&mut self, root: Option<PathBuf>, setting: &str) {
        self.root = root;
        self.covers.dir = self.root.as_ref().map(|r| r.join("covers"));
        self.location = massif_packages::index_location(setting);
        self.reload_store();
        if let Some(cached) = self.root.as_ref().and_then(|r| std::fs::read(r.join(CACHE)).ok()).and_then(|b| serde_json::from_slice::<Cached>(&b).ok()).filter(|c| c.location == self.location) {
            self.index = Some(cached.index);
            self.read_at = Some(cached.read_at);
        }
    }

    fn reload_store(&mut self) {
        let Some(root) = &self.root else { return };
        match Store::open(root.clone()) {
            Ok(store) => {
                for p in &store.problems {
                    log::warn!("package: {p}");
                }
                refresh_installed(&store);
                self.store = Some(store);
                self.store_error = None;
            }
            Err(e) => self.store_error = Some(e),
        }
    }

    /// The window was opened: read the index again if it is not fresh.
    pub fn opened(&mut self, ctx: &egui::Context) {
        if self.read_at.is_none_or(|t| massif_packages::now_secs().saturating_sub(t) > FRESH) {
            self.refresh(ctx);
        }
    }

    /// Read the index again, on a thread.
    pub fn refresh(&mut self, ctx: &egui::Context) {
        if self.refreshing.is_some() {
            return;
        }
        self.asked_at = Some(std::time::Instant::now());
        let (tx, rx) = channel();
        let (location, ctx) = (self.location.clone(), ctx.clone());
        std::thread::spawn(move || {
            let r = fetch::fetch(&location, massif_packages::index::MAX_INDEX_BYTES, &mut |_| {}).and_then(|b| Index::parse(&b));
            let _ = tx.send(r);
            ctx.request_repaint();
        });
        self.refreshing = Some(rx);
    }

    /// Take what the threads brought. Call every frame. While Massif stays
    /// open, the index is read again every few hours, for the header's dot.
    pub fn poll(&mut self, ctx: &egui::Context) {
        // Never from the tests, which read their own indexes.
        #[cfg(not(test))]
        let stale = self.read_at.is_some_and(|t| massif_packages::now_secs().saturating_sub(t) > 6 * 60 * 60);
        #[cfg(test)]
        let stale = false;
        if stale && self.root.is_some() && self.asked_at.is_none_or(|t| t.elapsed().as_secs() > FRESH) {
            self.refresh(ctx);
        }
        if let Some(rx) = &self.refreshing {
            match rx.try_recv() {
                Ok(Ok(index)) => {
                    let now = massif_packages::now_secs();
                    if let Some(root) = &self.root {
                        let cached = Cached { location: self.location.clone(), read_at: now, index: index.clone() };
                        let _ = std::fs::create_dir_all(root);
                        let _ = massif_core::atomic::write(&root.join(CACHE), &serde_json::to_vec(&cached).expect("JSON"), false);
                    }
                    self.index = Some(index);
                    self.read_at = Some(now);
                    self.offline = None;
                    self.refreshing = None;
                }
                Ok(Err(e)) => {
                    log::warn!("the extensions' index: {e}");
                    self.offline = Some(e);
                    self.refreshing = None;
                }
                Err(TryRecvError::Disconnected) => self.refreshing = None,
                Err(TryRecvError::Empty) => {}
            }
        }
        if let Some(job) = &self.job {
            match job.rx.try_recv() {
                Ok(result) => {
                    let id = self.job.take().map(|j| j.id);
                    if let Some(id) = id {
                        self.covers.forget(id.as_str());
                    }
                    match result {
                        Ok(text) => self.messages.push((text, false)),
                        Err(e) => self.messages.push((e, true)),
                    }
                    self.reload_store();
                    self.changed = true;
                }
                Err(TryRecvError::Disconnected) => self.job = None,
                Err(TryRecvError::Empty) => ctx.request_repaint_after(std::time::Duration::from_millis(100)),
            }
        }
    }

    /// Whether an index was read (now or before).
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn has_index(&self) -> bool {
        self.index.is_some()
    }

    /// Whether the index could not be read the last time it was asked.
    #[cfg_attr(not(test), allow(dead_code))]
    pub fn is_offline(&self) -> bool {
        self.offline.is_some() && self.refreshing.is_none()
    }

    /// Remove `id` without asking (tests).
    #[cfg(test)]
    pub fn remove_now(&mut self, id: &Id) {
        self.remove(id);
    }

    /// Whether installed packages changed since asked last.
    pub fn take_changed(&mut self) -> bool {
        std::mem::take(&mut self.changed)
    }

    pub fn take_messages(&mut self) -> Vec<(String, bool)> {
        std::mem::take(&mut self.messages)
    }

    /// How many installed packages have an update.
    pub fn update_count(&self) -> usize {
        match (&self.store, &self.index) {
            (Some(s), Some(i)) => s.updates(i, &massif_packages::running()).len(),
            _ => 0,
        }
    }

    fn installed_version(&self, id: &Id) -> Option<String> {
        self.store.as_ref()?.get(id).map(|e| e.record.version.clone())
    }

    fn busy_with(&self, id: &Id) -> Option<f32> {
        self.job.as_ref().filter(|j| &j.id == id).map(|j| f32::from_bits(j.progress.load(Ordering::Relaxed)))
    }

    /// Ask to install `id` (its best version): straight away, or once the
    /// user agrees to what its code may do.
    fn ask_install(&mut self, id: &Id) {
        let (Some(store), Some(index)) = (&self.store, &self.index) else { return };
        match store.plan(index, id, None, &massif_packages::running()) {
            Ok(plan) if plan.permissions().is_empty() => self.install(id.clone(), plan),
            Ok(plan) => self.confirm = Some(Confirm::Install(id.clone(), plan)),
            Err(e) => self.messages.push((e, true)),
        }
    }

    fn install(&mut self, id: Id, plan: Plan) {
        if self.job.is_some() {
            return;
        }
        let Some(root) = self.root.clone() else { return };
        let (tx, rx) = channel();
        let progress = Arc::new(AtomicU32::new(0f32.to_bits()));
        let (p, location) = (progress.clone(), self.location.clone());
        let name = plan.steps.last().map_or_else(|| id.to_string(), |(_, v)| v.name.clone());
        std::thread::spawn(move || {
            let r = Store::open(root).and_then(|mut s| s.install(&plan, &location, &mut |f| p.store(f.to_bits(), Ordering::Relaxed)));
            let _ = tx.send(r.map(|()| crate::i18n::fill(tr!("{name} is installed."), &[("name", &name)])).map_err(|e| crate::i18n::fill(tr!("{name} could not be installed: {e}"), &[("name", &name), ("e", &e)])));
        });
        self.job = Some(Job { id, progress, rx });
    }

    fn remove(&mut self, id: &Id) {
        let Some(store) = &mut self.store else { return };
        let name = store.get(id).map_or_else(|| id.to_string(), |e| e.manifest.name.clone());
        let data = self.root.as_ref().and_then(|r| r.parent()).map(|d| d.join("package-data"));
        self.covers.forget(id.as_str());
        match store.remove(id, data.as_deref()) {
            Ok(()) => self.messages.push((crate::i18n::fill(tr!("{name} is removed."), &[("name", &name)]), false)),
            Err(e) => self.messages.push((crate::i18n::fill(tr!("{name} could not be removed: {e}"), &[("name", &name), ("e", &e)]), true)),
        }
        self.reload_store();
        self.changed = true;
    }

    fn picture(&mut self, ctx: &egui::Context, url: &str) -> Option<TextureHandle> {
        let location = fetch::resolve(url, &self.location);
        let entry = self.pictures.entry(location.clone()).or_insert_with(|| {
            let (tx, rx) = channel();
            let ctx = ctx.clone();
            let at = location.clone();
            std::thread::spawn(move || {
                let image = fetch::fetch(&at, MAX_PICTURE_BYTES, &mut |_| {}).ok().and_then(|b| image::load_from_memory(&b).ok()).map(|img| {
                    let img = if img.width().max(img.height()) > 1024 { img.thumbnail(1024, 1024) } else { img };
                    let rgba = img.to_rgba8();
                    ColorImage::from_rgba_unmultiplied([rgba.width() as usize, rgba.height() as usize], rgba.as_raw())
                });
                let _ = tx.send(image);
                ctx.request_repaint();
            });
            Picture::Loading(rx)
        });
        if let Picture::Loading(rx) = entry {
            match rx.try_recv() {
                Ok(Some(img)) => *entry = Picture::Ready(ctx.load_texture(format!("package {location}"), img, egui::TextureOptions::LINEAR)),
                Ok(None) | Err(TryRecvError::Disconnected) => *entry = Picture::Failed,
                Err(TryRecvError::Empty) => {}
            }
        }
        match entry {
            Picture::Ready(t) => Some(t.clone()),
            _ => None,
        }
    }

    fn readme(&mut self, ctx: &egui::Context, url: &str) -> Option<Result<&[crate::help::Block], ()>> {
        let location = fetch::resolve(url, &self.location);
        let entry = self.readmes.entry(location.clone()).or_insert_with(|| {
            let (tx, rx) = channel();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let text = fetch::fetch(&location, 256 << 10, &mut |_| {}).ok().and_then(|b| String::from_utf8(b).ok());
                let _ = tx.send(text);
                ctx.request_repaint();
            });
            Readme::Loading(rx)
        });
        if let Readme::Loading(rx) = entry {
            match rx.try_recv() {
                Ok(Some(text)) => *entry = Readme::Ready(readme_blocks(&text)),
                Ok(None) | Err(TryRecvError::Disconnected) => *entry = Readme::Failed,
                Err(TryRecvError::Empty) => {}
            }
        }
        match entry {
            Readme::Ready(b) => Some(Ok(b)),
            Readme::Failed => Some(Err(())),
            Readme::Loading(_) => None,
        }
    }
}

impl Workshop {
    /// The trees of the tree pack `p` (none yet: read in the background).
    fn trees(&mut self, ctx: &egui::Context, p: &IndexPackage) -> Option<&[(String, String, TextureHandle)]> {
        let spec = self.cover_spec(p);
        let entry = self.trees.entry(spec.key.clone()).or_insert_with(|| {
            let (tx, rx) = channel();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let _ = tx.send(crate::workshop_cover::trees(&spec));
                ctx.request_repaint();
            });
            Trees::Loading(rx)
        });
        if let Trees::Loading(rx) = entry {
            match rx.try_recv() {
                Ok(list) => *entry = Trees::Ready(list.into_iter().enumerate().map(|(i, (n, l, img))| (n, l, ctx.load_texture(format!("workshop-tree-{i}"), img, egui::TextureOptions::NEAREST))).collect()),
                Err(TryRecvError::Disconnected) => *entry = Trees::Ready(Vec::new()),
                Err(TryRecvError::Empty) => {}
            }
        }
        match entry {
            Trees::Ready(list) => Some(list),
            Trees::Loading(_) => None,
        }
    }

    /// What the cover of `p` says and draws: the installed manifest's
    /// `cover` first, then the index's.
    fn cover_spec(&self, p: &IndexPackage) -> crate::workshop_cover::Spec {
        use crate::workshop_cover::{Source, Spec, short_licence, short_range};
        let running = massif_packages::running();
        let v = p.best_for(&running).or(p.newest());
        let entry = self.store.as_ref().and_then(|s| s.get(&p.id));
        let manifest = entry.map(|e| &e.manifest);
        let version = entry.map(|e| e.record.version.clone()).or_else(|| v.map(|v| v.version.clone())).unwrap_or_else(|| p.latest.clone());
        let mine = manifest.and_then(|m| m.cover.as_ref());
        let index = v.and_then(|v| v.cover.as_ref());
        let facts = mine.map(|c| c.facts.clone()).filter(|f| !f.is_empty()).or_else(|| index.map(|c| c.facts.clone())).unwrap_or_default();
        let minecraft = manifest.and_then(|m| m.minecraft.clone()).or_else(|| v.and_then(|v| v.minecraft.clone()));
        let massif = manifest.map(|m| m.massif.clone()).or_else(|| v.map(|v| v.massif.clone()));
        let mut extra = Vec::new();
        if let Some(m) = v.and_then(|v| v.mods.iter().find(|m| m.required)) {
            extra.push(m.name.clone());
        } else if let Some(mc) = minecraft {
            extra.push(format!("Java {}", short_range(&mc)));
        } else if let Some(m) = massif {
            extra.push(format!("Massif {}", short_range(&m)));
        }
        if !p.licence.is_empty() {
            extra.push(short_licence(&p.licence));
        }
        let mut about = vec![format!("v{version}")];
        let made = created(p);
        if !made.is_empty() {
            about.push(made);
        }
        about.push(rating_text(p));
        let shown = mine.and_then(|c| c.show.clone()).or_else(|| index.and_then(|c| c.show.clone()));
        let hint = shown.clone().filter(|_| p.kind == Kind::TreePack).unwrap_or_else(|| format!("{} {}", p.name, p.tags.join(" ")));
        let resolve = |u: &String| fetch::resolve(u, &self.location);
        Spec {
            key: format!("{}@{version}", p.id),
            kind: p.kind,
            title: p.name.clone(),
            creator: p.authors.first().map_or_else(|| p.id.namespace().to_owned(), |a| a.name.clone()),
            facts,
            extra,
            hint,
            blurb: if p.summary.trim().is_empty() { v.and_then(|v| v.description.clone()).unwrap_or_default() } else { p.summary.clone() },
            about,
            art: Source {
                dir: entry.map(|e| e.dir.clone()),
                show: mine.and_then(|c| c.show.clone()).filter(|_| massif_core::package::Cover::shows_file(p.kind)),
                url: index.and_then(|c| c.art.as_ref()).map(resolve),
                icon: v.and_then(|v| v.icon.as_ref()).map(resolve),
                archive: v.map(|v| resolve(&v.url)),
                archive_size: v.map_or(0, |v| v.size),
                picture: v.and_then(|v| v.previews.first()).map(resolve),
            },
        }
    }
}

/// A tree pack's trees on its page: small portrait cards side by side,
/// about five in view, each with its name and layer, slid with the arrows
/// or scrolled.
fn trees_ui(ui: &mut Ui, w: &mut Workshop, p: &IndexPackage) {
    const GAP: f32 = 8.0;
    const ARROW: f32 = 26.0;
    let pal = Palette::of(ui);
    let Some(list) = w.trees(ui.ctx(), p).map(<[_]>::to_vec) else {
        ui.label(RichText::new(tr!("Reading…")).size(12.0).color(pal.weak));
        ui.add_space(12.0);
        return;
    };
    if list.is_empty() {
        return;
    }
    ui.label(RichText::new(format!("{} · {}", tr!("Trees"), list.len())).size(13.0).strong());
    ui.add_space(6.0);
    let width = ui.available_width();
    let view = width - 2.0 * (ARROW + GAP);
    let card = ((view - 4.0 * GAP) / 5.0).clamp(84.0, 150.0);
    let name_h = 34.0;
    let height = card + name_h;
    let step = card + GAP;
    let total = list.len() as f32 * step - GAP;
    let id = ui.scope_id().with("workshop-trees").with(&p.id);
    let at: f32 = ui.data(|d| d.get_temp(id)).unwrap_or(0.0);
    let most = (total - view).max(0.0);
    let mut slide = None;
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let left = Rect::from_min_size(rect.min, vec2(ARROW, height));
    let right = Rect::from_min_size(egui::pos2(rect.right() - ARROW, rect.top()), vec2(ARROW, height));
    let shown = Rect::from_min_max(egui::pos2(left.right() + GAP, rect.top()), egui::pos2(right.left() - GAP, rect.bottom()));
    let arrow = |ui: &mut Ui, r: Rect, icon: Icon, on: bool| ui.put(r, |ui: &mut Ui| ui.add_enabled(on, egui::Button::new(theme::glyph(icon).to_string()).corner_radius(theme::TILE_RADIUS).min_size(r.size()))).clicked();
    if arrow(ui, left, Icon::ChevronLeft, at > 0.5) {
        slide = Some((at - step * 4.0).max(0.0));
    }
    if arrow(ui, right, Icon::ChevronRight, at < most - 0.5) {
        slide = Some((at + step * 4.0).min(most));
    }
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(shown).layout(egui::Layout::left_to_right(egui::Align::Min)));
    let mut area = egui::ScrollArea::horizontal().id_salt(id).max_width(view).max_height(height).scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
    if let Some(to) = w.trees_to.take() {
        area = area.horizontal_scroll_offset(to);
    }
    let out = area.show(&mut child, |ui| {
        let (all, _) = ui.allocate_exact_size(vec2(total, height), Sense::hover());
        for (i, (name, layer, tex)) in list.iter().enumerate() {
            let rect = Rect::from_min_size(all.min + vec2(i as f32 * step, 0.0), vec2(card, height));
            if !ui.clip_rect().intersects(rect) {
                continue;
            }
            let resp = ui.interact(rect, id.with(i), Sense::hover());
            let pic = Rect::from_min_size(rect.min, vec2(card, card));
            ui.painter().rect(pic, theme::TILE_RADIUS, pal.header, egui::Stroke::new(1.0, if resp.hovered() { pal.accent } else { pal.border }), egui::StrokeKind::Inside);
            let t = tex.size_vec2();
            let inner = pic.shrink(8.0);
            let scale = (inner.width() / t.x).min(inner.height() / t.y);
            egui::Image::new((tex.id(), t * scale)).paint_at(ui, Rect::from_center_size(inner.center(), t * scale));
            let text = |s: &str, size: f32, color: Color32| ui.fonts_mut(|f| f.layout_no_wrap(s.to_owned(), egui::FontId::proportional(size), color));
            let n = text(name, 12.0, pal.text);
            let n_h = n.size().y;
            let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
            painter.galley(egui::pos2(rect.left() + 2.0, pic.bottom() + 3.0), n, pal.text);
            if !layer.is_empty() {
                painter.galley(egui::pos2(rect.left() + 2.0, pic.bottom() + 3.0 + n_h), text(layer, 11.0, pal.weak), pal.weak);
            }
            resp.on_hover_text(if layer.is_empty() { name.clone() } else { format!("{name} · {layer}") });
        }
    });
    ui.data_mut(|d| d.insert_temp(id, out.state.clamped_offset().x));
    if let Some(to) = slide {
        w.trees_to = Some(to);
        ui.ctx().request_repaint();
    }
    ui.add_space(12.0);
}

/// A README as the help's blocks: its first title left out (the page shows
/// the name), deeper titles as headings.
fn readme_blocks(text: &str) -> Vec<crate::help::Block> {
    let mut lines: Vec<String> = Vec::new();
    let mut first = true;
    for line in text.lines() {
        if let Some(t) = line.strip_prefix("# ") {
            if !first {
                lines.push(format!("## {t}"));
            }
            first = false;
        } else if let Some(t) = line.strip_prefix("### ") {
            lines.push(format!("## {t}"));
        } else {
            lines.push(line.to_owned());
        }
    }
    crate::help::blocks(&lines.join("\n"))
}

// ---------------------------------------------------------------------- ui

/// The Workshop window's content. Returns whether it is to be closed.
pub fn ui(ui: &mut Ui, w: &mut Workshop) -> bool {
    let pal = Palette::of(ui);
    let mut close = false;
    let screen = ui.ctx().content_rect();
    let size = vec2((screen.width() - 80.0).clamp(600.0, 1040.0), (screen.height() - 80.0).clamp(380.0, 720.0));
    ui.set_width(size.x);
    if let Some(c) = w.confirm.take() {
        return confirm_ui(ui, w, c);
    }
    ui.horizontal(|ui| {
        // As high with the search field as without it, so the sections do
        // not move from Browse to a page.
        ui.set_min_height(30.0);
        ui.label(RichText::new(theme::glyph(Icon::Hammer).to_string()).size(17.0).color(pal.accent));
        ui.label(RichText::new(tr!("Workshop")).size(17.0).medium());
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let x = egui::Button::new(RichText::new(theme::glyph(Icon::X).to_string()).color(pal.weak)).fill(Color32::TRANSPARENT).stroke(egui::Stroke::NONE);
            if ui.add(x).on_hover_text(tr!("Close (Esc)")).clicked() {
                close = true;
            }
            if w.page.is_none() && w.section == Section::Browse {
                crate::widgets::search(ui, &mut w.query, tr!("Search the Workshop"), 240.0);
            }
        });
    });
    ui.add_space(10.0);
    let body = size.y - 60.0;
    ui.horizontal_top(|ui| {
        sections_ui(ui, w, body);
        ui.add_space(8.0);
        let x = ui.cursor().min.x;
        ui.painter().vline(x, ui.cursor().min.y..=ui.cursor().min.y + body, egui::Stroke::new(1.0, pal.border));
        ui.add_space(20.0);
        ui.vertical(|ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(body);
            if let Some(id) = w.page.clone() {
                page_ui(ui, w, &id, body);
            } else {
                match w.section {
                    Section::Browse => browse_ui(ui, w, body),
                    Section::Installed => installed_ui(ui, w, body),
                    Section::Updates => updates_ui(ui, w, body),
                }
            }
        });
    });
    close
}

fn nav_button(ui: &mut Ui, label: &str, count: Option<usize>, on: bool) -> bool {
    let pal = Palette::of(ui);
    let text = match count {
        Some(n) if n > 0 => format!("{label}  {n}"),
        _ => label.to_owned(),
    };
    let text = RichText::new(text).size(13.0).color(if on { pal.text } else { pal.weak });
    let button = egui::Button::new(if on { text.medium() } else { text }).fill(if on { pal.accent_soft } else { Color32::TRANSPARENT }).stroke(egui::Stroke::NONE).corner_radius(theme::PILL).min_size(vec2(190.0, 28.0));
    ui.add(button).clicked()
}

fn sections_ui(ui: &mut Ui, w: &mut Workshop, body: f32) {
    let pal = Palette::of(ui);
    ui.vertical(|ui| {
        ui.set_width(190.0);
        ui.set_min_height(body);
        ui.spacing_mut().item_spacing.y = 2.0;
        let installed = w.store.as_ref().map_or(0, |s| s.entries().count());
        let updates = w.update_count();
        for (section, label, count) in [(Section::Browse, tr!("Browse"), None), (Section::Installed, tr!("Installed"), Some(installed)), (Section::Updates, tr!("Updates"), Some(updates))] {
            if section == Section::Updates && updates == 0 && w.section != Section::Updates {
                continue;
            }
            if nav_button(ui, label, count, w.page.is_none() && w.section == section && (section != Section::Browse || w.kind.is_none())) {
                w.section = section;
                w.kind = None;
                w.page = None;
            }
        }
        ui.add_space(10.0);
        ui.label(RichText::new(tr!("Categories")).size(11.0).color(pal.weak));
        ui.add_space(2.0);
        for kind in Kind::ALL.into_iter().filter(|k| k.listed()) {
            if nav_button(ui, crate::i18n::tr_name(kind.plural()), None, w.page.is_none() && w.section == Section::Browse && w.kind == Some(kind)) {
                w.section = Section::Browse;
                w.kind = Some(kind);
                w.page = None;
            }
        }
        ui.add_space(12.0);
        // When the list was read, and a way to read it again.
        ui.horizontal(|ui| {
            let text = if w.refreshing.is_some() {
                tr!("Reading the list…").to_owned()
            } else if w.offline.is_some() && w.index.is_some() {
                crate::i18n::fill(tr!("Offline: the list is from {when}"), &[("when", &ago(w.read_at))])
            } else if w.offline.is_some() {
                tr!("The list could not be read").to_owned()
            } else {
                crate::i18n::fill(tr!("Updated {when}"), &[("when", &ago(w.read_at))])
            };
            ui.label(RichText::new(text).size(11.0).color(pal.weak));
            let refresh = egui::Button::new(RichText::new(theme::glyph(Icon::RefreshCw).to_string()).size(11.0).color(pal.weak)).fill(Color32::TRANSPARENT).stroke(egui::Stroke::NONE);
            if ui.add_enabled(w.refreshing.is_none(), refresh).on_hover_text(tr!("Read the list again")).clicked() {
                w.refresh(ui.ctx());
            }
        });
    });
}

fn ago(at: Option<u64>) -> String {
    let Some(at) = at else { return tr!("never").to_owned() };
    let s = massif_packages::now_secs().saturating_sub(at);
    if s < 90 {
        tr!("just now").to_owned()
    } else if s < 90 * 60 {
        crate::i18n::fill(tr!("{n} min ago"), &[("n", &(s / 60))])
    } else if s < 36 * 3600 {
        crate::i18n::fill(tr!("{n} h ago"), &[("n", &(s / 3600))])
    } else {
        crate::i18n::fill(tr!("{n} days ago"), &[("n", &(s / 86400))])
    }
}

/// A message in the middle of the content: nothing to show, an error.
fn empty(ui: &mut Ui, body: f32, text: &str, retry: bool, w: &mut Workshop) {
    let pal = Palette::of(ui);
    ui.add_space(body * 0.3);
    ui.vertical_centered(|ui| {
        ui.label(RichText::new(text).size(13.0).color(pal.weak));
        if retry {
            ui.add_space(8.0);
            if ui.add_enabled(w.refreshing.is_none(), egui::Button::new(tr!("Try again")).truncate()).clicked() {
                w.refresh(ui.ctx());
            }
        }
    });
}

fn browse_ui(ui: &mut Ui, w: &mut Workshop, body: f32) {
    let Some(index) = w.index.clone() else {
        if w.refreshing.is_some() {
            empty(ui, body, tr!("Reading the Workshop\u{2019}s list…"), false, w);
        } else {
            let text = crate::i18n::fill(tr!("The Workshop\u{2019}s list could not be read: {e}"), &[("e", &w.offline.clone().unwrap_or_default())]);
            empty(ui, body, &text, true, w);
        }
        return;
    };
    // Village and architecture packs stay out of sight until 1.5.
    let shown: Vec<&IndexPackage> = index.search(&w.query, w.kind).into_iter().filter(|p| p.kind.listed()).collect();
    if shown.is_empty() {
        let text = match w.kind {
            Some(k) if !k.supported() && w.query.trim().is_empty() => tr!("This category comes with a later version of Massif."),
            _ if w.query.trim().is_empty() => tr!("Nothing in this category yet."),
            _ => tr!("Nothing matches."),
        };
        empty(ui, body, text, false, w);
        return;
    }
    // The order and the filter, in one compact bar.
    let before = ui.cursor().top();
    ui.horizontal(|ui| {
        let sorts = [Sort::Featured, Sort::Updated, Sort::Created, Sort::Rating];
        let labels = [tr!("Featured"), tr!("Updated"), tr!("New"), tr!("Top rated")];
        let on: Vec<bool> = sorts.iter().map(|s| *s == w.sort).collect();
        if let Some(k) = crate::widgets::button_group(ui, "workshop sort", &labels, &on) {
            w.sort = sorts[k];
        }
        ui.add_space(8.0);
        if let Some(k) = crate::widgets::button_group(ui, "workshop rated", &[tr!("All"), tr!("Well rated")], &[!w.well_rated, w.well_rated]) {
            w.well_rated = k == 1;
        }
    });
    ui.add_space(8.0);
    let body = body - (ui.cursor().top() - before);
    let mut shown: Vec<&IndexPackage> = shown.into_iter().filter(|p| !w.well_rated || p.rating.is_some_and(|r| r >= 0.7 && p.votes >= MIN_VOTES)).collect();
    match w.sort {
        Sort::Featured => {}
        Sort::Updated => shown.sort_by(|a, b| updated(b).cmp(updated(a))),
        Sort::Created => shown.sort_by_key(|p| std::cmp::Reverse(created(p))),
        Sort::Rating => shown.sort_by(|a, b| {
            let r = |p: &IndexPackage| p.rating.filter(|_| p.votes >= MIN_VOTES).unwrap_or(-1.0);
            r(b).total_cmp(&r(a)).then(b.votes.cmp(&a.votes))
        }),
    }
    if shown.is_empty() {
        empty(ui, body, tr!("Nothing matches."), false, w);
        return;
    }
    let shown: Vec<(IndexPackage, bool)> = shown.into_iter().map(|p| (p.clone(), false)).collect();
    grid(ui, w, &shown, "extensions browse", body);
}

/// Packages as cards, as many abreast as fit; `bool`: put here by hand.
fn grid(ui: &mut Ui, w: &mut Workshop, shown: &[(IndexPackage, bool)], salt: &str, body: f32) {
    let gap = 14.0;
    let width = ui.available_width() - 12.0;
    let cols = (((width + gap) / (240.0 + gap)).floor() as usize).clamp(1, 4);
    let card_w = (width - gap * (cols - 1) as f32) / cols as f32;
    let card_h = card_w * 9.0 / 16.0 + FOOTER * 0.75;
    egui::ScrollArea::vertical().id_salt(salt).max_height(body).show(ui, |ui| {
        for row in shown.chunks(cols) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (p, local) in row {
                    card_ui(ui, w, p, *local, vec2(card_w, card_h));
                }
            });
            ui.add_space(gap);
        }
    });
}

/// The bottom row of a card, inside it: its marks and its action.
const FOOTER: f32 = 44.0;

/// Small pills before the kind: Official, Certified, Needs mods.
fn marks(p: &IndexPackage, v: Option<&IndexVersion>) -> Vec<&'static str> {
    let mut out = Vec::new();
    if p.official {
        out.push(tr!("Official"));
    }
    if v.is_some_and(|v| v.certified) {
        out.push(tr!("Certified"));
    }
    if v.is_some_and(|v| v.mods.iter().any(|m| m.required)) {
        out.push(tr!("Needs mods"));
    }
    out
}

fn pill(ui: &Ui, pos: egui::Pos2, text: &str) -> f32 {
    let pal = Palette::of(ui);
    let galley = ui.painter().layout_no_wrap(text.to_owned(), egui::FontId::proportional(10.5), pal.text);
    let rect = Rect::from_min_size(pos, galley.size() + vec2(12.0, 4.0));
    ui.painter().rect_filled(rect, theme::PILL, pal.header);
    ui.painter().galley(rect.min + vec2(6.0, 2.0), galley, pal.text);
    rect.width()
}

/// A mark on a card's bottom row, `pos` its left middle: as the cover's
/// chips, light on the dark card, dark on the light one.
fn card_pill(ui: &Ui, pos: egui::Pos2, text: &str) -> f32 {
    let pal = Palette::of(ui);
    let (fill, ink, edge) = match (pal.dark, pal.high) {
        (true, true) => (Color32::BLACK, Color32::WHITE, Color32::WHITE),
        (true, false) => (Color32::from_gray(38), Color32::from_gray(214), Color32::from_gray(62)),
        (false, true) => (Color32::WHITE, Color32::BLACK, Color32::BLACK),
        (false, false) => (Color32::from_gray(244), Color32::from_gray(64), Color32::from_gray(214)),
    };
    let galley = ui.painter().layout_no_wrap(text.to_owned(), egui::FontId::proportional(10.5), ink);
    let rect = Rect::from_min_size(pos - vec2(0.0, (galley.size().y + 4.0) / 2.0), galley.size() + vec2(12.0, 4.0));
    ui.painter().rect(rect, theme::PILL, fill, egui::Stroke::new(1.0, edge), egui::StrokeKind::Inside);
    ui.painter().galley(rect.min + vec2(6.0, 2.0), galley, ink);
    rect.width()
}

fn card_ui(ui: &mut Ui, w: &mut Workshop, p: &IndexPackage, local: bool, size: egui::Vec2) {
    let pal = Palette::of(ui);
    let running = massif_packages::running();
    let best = p.best_for(&running);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &p.name));
    if !ui.is_rect_visible(rect) {
        return;
    }
    // The cover: drawn by Massif from what the package says of itself (the
    // action's hover counts). Hovered a moment, a popover beside the card
    // shows the package's own picture, version, date and rating.
    let spec = w.cover_spec(p);
    let ctx = ui.ctx().clone();
    let hovered = ui.rect_contains_pointer(rect);
    let shown = popover_due(ui, response.id, hovered);
    let (data, picture) = w.covers.get_hovered(&ctx, &spec, shown);
    crate::workshop_cover::paint(ui, rect, FOOTER, &spec, data, ui.visuals().window_fill, hovered);
    if shown {
        popover(ui, rect, &p.name, &spec.blurb, &spec.about, picture);
    }
    // Its bottom row, inside it: the marks, then the action, as far from the
    // edges as the cover's text.
    let inset = crate::workshop_cover::Layout::of(vec2(size.x, size.y - FOOTER)).pad;
    let row = Rect::from_min_max(egui::pos2(rect.left() + inset, rect.bottom() - FOOTER), egui::pos2(rect.right() - inset * 0.6, rect.bottom() - 6.0));
    let mut x = row.left();
    for m in marks(p, best) {
        x += card_pill(ui, egui::pos2(x, row.center().y), m) + 4.0;
    }
    if local {
        card_pill(ui, egui::pos2(x, row.center().y), tr!("Local"));
    }
    let clicked_action = if local { false } else { action_ui(ui, w, p, row) };
    let _ = pal;
    if response.clicked() && !clicked_action {
        w.page = Some(p.id.clone());
        w.preview = 0;
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand);
}

/// How long a card is hovered before its popover shows.
const POPOVER_DELAY: f64 = 0.3;

/// Whether the card `id`, `hovered` or not, has been so long enough for its
/// popover.
fn popover_due(ui: &Ui, id: egui::Id, hovered: bool) -> bool {
    let key = id.with("hovered since");
    let now = ui.input(|i| i.time);
    if !hovered {
        ui.data_mut(|d| d.remove::<f64>(key));
        return false;
    }
    let since = ui.data_mut(|d| *d.get_temp_mut_or_insert_with(key, || now));
    let left = POPOVER_DELAY - (now - since);
    if left > 0.0 {
        ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(left));
    }
    left <= 0.0
}

/// A card's popover, beside `card` (right, else left) and about as wide:
/// the package's picture (a brush pack's brushes), its name, its summary in
/// three lines at most, then its version, date and rating.
fn popover(ui: &Ui, card: Rect, name: &str, blurb: &str, about: &[String], picture: Option<&TextureHandle>) {
    let pal = Palette::of(ui);
    let width = card.width().clamp(260.0, 400.0);
    let screen = ui.ctx().content_rect();
    let gap = 10.0;
    let x = if card.right() + gap + width + 16.0 <= screen.right() { card.right() + gap } else { card.left() - gap - width - 16.0 };
    egui::Area::new(egui::Id::unique("workshop popover")).order(egui::Order::Tooltip).fixed_pos(egui::pos2(x, card.top())).interactable(false).show(ui.ctx(), |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            ui.set_width(width);
            if let Some(t) = picture {
                let [w, h] = t.size().map(|v| v as f32);
                let size = vec2(width, (width * h / w.max(1.0)).min(width));
                let (r, _) = ui.allocate_exact_size(size, Sense::hover());
                // Cropped to the frame, round as the theme's inner radius.
                let (fa, pa) = (size.x / size.y, w / h.max(1.0));
                let uv = if pa > fa { let u = fa / pa; Rect::from_min_max(egui::pos2(0.5 - u / 2.0, 0.0), egui::pos2(0.5 + u / 2.0, 1.0)) } else { let v = pa / fa; Rect::from_min_max(egui::pos2(0.0, 0.5 - v / 2.0), egui::pos2(1.0, 0.5 + v / 2.0)) };
                egui::Image::new((t.id(), size)).uv(uv).corner_radius(theme::GROUP_RADIUS).paint_at(ui, r);
                ui.add_space(6.0);
            }
            ui.label(RichText::new(name).size(13.0).medium().color(pal.text));
            if !blurb.trim().is_empty() {
                let mut job = egui::text::LayoutJob::simple(blurb.trim().to_owned(), egui::FontId::proportional(12.0), pal.text.gamma_multiply(0.85), width);
                job.wrap.max_rows = 3;
                job.wrap.break_anywhere = false;
                let galley = ui.painter().layout_job(job);
                let (r, _) = ui.allocate_exact_size(galley.size(), Sense::hover());
                ui.painter().galley(r.min, galley, pal.text);
                ui.add_space(2.0);
            }
            ui.label(RichText::new(about.join("  ·  ")).size(12.0).color(pal.weak));
        });
    });
}

fn kind_icon(kind: Kind) -> Icon {
    match kind {
        Kind::VillagePack | Kind::ArchitecturePack => Icon::House,
        Kind::Structure => Icon::Castle,
        Kind::BrushPack => Icon::Brush,
        Kind::TreePack => Icon::TreePine,
        Kind::MaterialPack => Icon::Layers,
        Kind::Preset => Icon::SlidersHorizontal,
        Kind::GraphTemplate => Icon::Workflow,
        Kind::Shader => Icon::Sun,
        Kind::Extension => Icon::Puzzle,
        Kind::Map => Icon::Map,
    }
}

/// The package's one action in `rect` (right-aligned): Install, the
/// progress, Installed, Update, or why it cannot be. Returns whether it was
/// clicked.
fn action_ui(ui: &mut Ui, w: &mut Workshop, p: &IndexPackage, rect: Rect) -> bool {
    let pal = Palette::of(ui);
    let running = massif_packages::running();
    let best = p.best_for(&running);
    let installed = w.installed_version(&p.id);
    let mut clicked = false;
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect).layout(egui::Layout::right_to_left(egui::Align::Center)));
    if let Some(f) = w.busy_with(&p.id) {
        crate::widgets::progress(&mut child, Some(f), 110.0);
    } else if !p.kind.supported() {
        child.label(RichText::new(tr!("Coming later")).size(12.0).color(pal.weak));
    } else if let Some(v) = installed {
        let newer = best.is_some_and(|b| b.semver() > massif_core::package::parse_version(&v));
        if newer {
            if child.add_enabled(w.job.is_none(), theme::primary_button(&child, tr!("Update"))).clicked() {
                clicked = true;
                w.ask_install(&p.id);
            }
        } else {
            child.label(RichText::new(format!("{} {}", theme::glyph(Icon::Check), tr!("Installed"))).size(12.0).color(pal.weak));
        }
    } else if best.is_none() {
        let needs = p.newest().map_or(String::new(), |v| v.massif.trim_start_matches(">=").to_owned());
        child.label(RichText::new(crate::i18n::fill(tr!("Needs Massif {v}"), &[("v", &needs)])).size(12.0).color(pal.weak));
    } else if child.add_enabled(w.job.is_none(), theme::primary_button(&child, tr!("Install"))).clicked() {
        clicked = true;
        w.ask_install(&p.id);
    }
    clicked
}

fn back(ui: &mut Ui, w: &mut Workshop) {
    let pal = Palette::of(ui);
    let b = egui::Button::new(RichText::new(theme::glyph(Icon::ArrowLeft).to_string()).size(15.0).color(pal.text)).fill(Color32::TRANSPARENT).stroke(egui::Stroke::NONE);
    if ui.add(b).on_hover_text(tr!("Back to the list")).clicked() {
        w.page = None;
    }
}

/// How far into the window's margin a package page's scroll bar goes.
const PAGE_GUTTER: f32 = 18.0;

fn page_ui(ui: &mut Ui, w: &mut Workshop, id: &Id, body: f32) {
    let pal = Palette::of(ui);
    let from_index = w.index.as_ref().and_then(|i| i.find(id)).cloned();
    let entry = w.store.as_ref().and_then(|s| s.get(id)).cloned();
    let Some(p) = from_index.clone().or_else(|| entry.as_ref().map(index_like)) else {
        w.page = None;
        return;
    };
    let running = massif_packages::running();
    let shown = p.best_for(&running).or(p.newest()).cloned();
    // The scroll bar in the window's margin, clear of the page; the page as
    // wide as before.
    let outer = ui.available_rect_before_wrap();
    let width = outer.width() - 2.0;
    let parent = ui;
    let mut area = parent.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(outer.min, egui::pos2(outer.right() + PAGE_GUTTER, outer.bottom()))));
    area.set_clip_rect(area.clip_rect().union(area.max_rect()));
    egui::ScrollArea::vertical().id_salt(("extension page", id.as_str())).max_height(body).auto_shrink([false, true]).show(&mut area, |ui| {
        // Every block of the page as wide.
        ui.set_width(width);
        let mut indent = 34.0;
        // The Install button ends where the picture and the details do.
        let right = ui.cursor().min.x + ui.available_width();
        ui.horizontal(|ui| {
            back(ui, w);
            // The lines under the title start where its name does.
            indent = ui.cursor().min.x - ui.max_rect().left();
            ui.label(RichText::new(&p.name).size(20.0).medium());
            let rect = Rect::from_min_size(egui::pos2(right - 260.0, ui.min_rect().top()), vec2(260.0, 32.0));
            if from_index.is_some() {
                action_ui(ui, w, &p, rect);
            }
        });
        // Who, what, which licence and version, how large.
        let mut facts = vec![p.authors.iter().map(|a| a.name.clone()).collect::<Vec<_>>().join(", "), crate::i18n::tr_name(p.kind.label()).to_owned(), p.licence.clone()];
        if let Some(v) = &shown {
            facts.push(v.version.clone());
            facts.push(format!("{} KB", v.size.div_ceil(1024)));
        }
        ui.horizontal(|ui| {
            ui.add_space(indent);
            ui.label(RichText::new(facts.join(" · ")).size(12.0).color(pal.weak));
            for m in marks(&p, shown.as_ref()) {
                let r = ui.allocate_exact_size(vec2(ui.fonts_mut(|f| f.layout_no_wrap(m.to_owned(), egui::FontId::proportional(10.5), pal.text).size().x) + 16.0, 18.0), Sense::hover()).0;
                pill(ui, r.min, m);
            }
        });
        if p.kind.has_code() && !shown.as_ref().is_some_and(|v| v.certified) {
            ui.horizontal(|ui| {
                ui.add_space(indent);
                ui.label(RichText::new(tr!("Not reviewed by Massif: it was checked automatically only.")).size(12.0).color(pal.weak));
            });
        }
        ui.add_space(12.0);
        // The pictures, one at a time: a tree pack's trees are in their
        // carousel below instead (its sheet stays its card's cover).
        if let Some(v) = &shown
            && !v.previews.is_empty()
            && p.kind != Kind::TreePack
        {
            let n = v.previews.len();
            w.preview = w.preview.min(n - 1);
            let width = ui.available_width();
            let tex = w.picture(ui.ctx(), &v.previews[w.preview]);
            // As tall as the package's first picture is for its width, so
            // that it fills the frame without bands (16:9 until it is read).
            let first = if w.preview == 0 { tex.clone() } else { w.picture(ui.ctx(), &v.previews[0]) };
            let aspect = first.as_ref().map_or(9.0 / 16.0, |t| (t.size_vec2().y / t.size_vec2().x).clamp(0.2, 1.25));
            let (rect, _) = ui.allocate_exact_size(vec2(width, (width - 8.0) * aspect + 8.0), Sense::hover());
            ui.painter().rect_filled(rect, theme::CARD_RADIUS, pal.header);
            if let Some(tex) = tex {
                let t = tex.size_vec2();
                let inner = rect.shrink(4.0);
                let scale = (inner.width() / t.x).min(inner.height() / t.y);
                let r = Rect::from_center_size(inner.center(), t * scale);
                egui::Image::new((tex.id(), r.size())).corner_radius(theme::TILE_RADIUS).paint_at(ui, r);
            }
            if n > 1 {
                ui.horizontal(|ui| {
                    if ui.add_enabled(w.preview > 0, egui::Button::new(theme::glyph(Icon::ChevronLeft).to_string()).truncate()).clicked() {
                        w.preview -= 1;
                    }
                    ui.label(RichText::new(format!("{} / {n}", w.preview + 1)).size(12.0).color(pal.weak));
                    if ui.add_enabled(w.preview + 1 < n, egui::Button::new(theme::glyph(Icon::ChevronRight).to_string()).truncate()).clicked() {
                        w.preview += 1;
                    }
                });
            }
            ui.add_space(12.0);
        }
        if p.kind == Kind::TreePack {
            trees_ui(ui, w, &p);
        }
        // What it says of itself.
        let readme = shown.as_ref().and_then(|v| v.readme.clone());
        let description = shown.as_ref().and_then(|v| v.description.clone()).or_else(|| entry.as_ref().and_then(|e| e.manifest.description.clone()));
        // The README first: the description only sums it up.
        if let Some(text) = description.filter(|_| readme.is_none()) {
            crate::help::blocks_ui(ui, &readme_blocks(&text));
        } else if let Some(url) = readme {
            match w.readme(ui.ctx(), &url) {
                Some(Ok(blocks)) => {
                    let blocks = blocks.to_vec();
                    crate::help::blocks_ui(ui, &blocks);
                }
                Some(Err(())) => {
                    ui.label(RichText::new(&p.summary).size(13.0));
                }
                None => {
                    ui.label(RichText::new(tr!("Reading…")).size(12.0).color(pal.weak));
                }
            }
        } else if let Some(text) = entry.as_ref().and_then(|e| std::fs::read_to_string(e.dir.join("README.md")).ok()) {
            crate::help::blocks_ui(ui, &readme_blocks(&text));
        } else {
            ui.label(RichText::new(&p.summary).size(13.0));
        }
        if let Some(e) = &entry {
            ui.add_space(10.0);
            use_ui(ui, w, e);
        }
        ui.add_space(14.0);
        details_ui(ui, &p, shown.as_ref(), entry.as_ref());
        // Remove, once installed.
        if let Some(e) = &entry {
            ui.add_space(12.0);
            if e.is_local() {
                ui.label(RichText::new(tr!("Put here by hand (developer mode): remove its dev folder to take it away.")).size(12.0).color(pal.weak));
            } else if ui.add(egui::Button::new(theme::with_icon(Icon::Trash2, tr!("Remove…"))).truncate()).clicked() {
                w.confirm = Some(Confirm::Remove(id.clone()));
            }
        }
    });
    let used = area.min_rect();
    parent.advance_cursor_after_rect(used.with_max_x(used.right().min(outer.right())));
}

/// Where an installed package is used, and the one thing to do with it
/// from here when there is one: open a map.
fn use_ui(ui: &mut Ui, w: &mut Workshop, e: &massif_packages::Entry) {
    let pal = Palette::of(ui);
    let m = &e.manifest;
    let where_ = match m.kind {
        Kind::BrushPack => crate::i18n::fill(tr!("In the Brushes panel, in the section “{name}”."), &[("name", &m.name)]),
        Kind::TreePack | Kind::MaterialPack => tr!("In World ▸ Packs: add its layers and terrains to the map.").to_owned(),
        Kind::Preset => tr!("In World ▸ Pattern ▸ Preset, under its name.").to_owned(),
        Kind::GraphTemplate => tr!("On the Terrain side: its composites in the Node Library, its graphs among the Library’s examples, From the Workshop.").to_owned(),
        Kind::Map => tr!("Opened as a copy: the package stays as it was installed.").to_owned(),
        Kind::Structure => crate::i18n::fill(tr!("In the Structure tool’s list, in the section “{name}”: pick one and click on the map."), &[("name", &m.name)]),
        _ => return,
    };
    ui.horizontal_wrapped(|ui| {
        if m.kind == Kind::Map {
            let file = e.dir.join("map.massif");
            if ui.add_enabled(file.is_file(), theme::primary_button(ui, tr!("Open the map"))).clicked() {
                w.wanted = Some(Use::OpenMap(file));
            }
        }
        ui.label(RichText::new(where_).size(12.0).color(pal.weak));
    });
}

/// An installed package not (or no longer) in the index, as one of it.
fn index_like(e: &massif_packages::Entry) -> IndexPackage {
    let m = &e.manifest;
    IndexPackage {
        id: m.id.clone(),
        name: m.name.clone(),
        summary: m.summary.clone(),
        kind: m.kind,
        authors: m.authors.clone(),
        licence: m.licence.clone(),
        tags: m.tags.clone(),
        homepage: m.homepage.clone(),
        source: m.source.clone(),
        latest: m.version.clone(),
        official: m.id.is_official(),
        created: String::new(),
        rating: None,
        votes: 0,
        rate: None,
        versions: Vec::new(),
    }
}

fn details_ui(ui: &mut Ui, p: &IndexPackage, v: Option<&IndexVersion>, entry: Option<&massif_packages::Entry>) {
    use crate::widgets::{row, well};
    let pal = Palette::of(ui);
    let weak = |ui: &mut Ui, t: String| {
        ui.label(RichText::new(t).color(pal.text));
    };
    well(ui, |ui| {
        if let Some(v) = v {
            row(ui, tr!("Works with"), |ui| weak(ui, crate::i18n::fill(tr!("Massif {range}"), &[("range", &v.massif)])));
            if let Some(mc) = &v.minecraft {
                row(ui, tr!("Minecraft"), |ui| weak(ui, mc.clone()));
            }
            if !v.dependencies.is_empty() {
                let deps = v.dependencies.iter().map(|(id, r)| format!("{id} {r}")).collect::<Vec<_>>().join(", ");
                row(ui, tr!("Needs"), |ui| weak(ui, deps));
            }
            if !v.mods.is_empty() {
                row(ui, tr!("Mods"), |ui| {
                    for m in &v.mods {
                        match &m.url {
                            Some(url) => {
                                ui.hyperlink_to(&m.name, url);
                            }
                            None => weak(ui, m.name.clone()),
                        }
                    }
                });
            }
            if p.kind.has_code() {
                let may = if v.permissions.is_empty() { tr!("Nothing beyond its own folder").to_owned() } else { v.permissions.iter().map(|x| crate::i18n::tr_name(x.describe())).collect::<Vec<_>>().join(" · ") };
                row(ui, tr!("May"), |ui| weak(ui, may));
            }
        }
        if let Some(e) = entry {
            row(ui, tr!("Installed"), |ui| weak(ui, e.record.version.clone()));
        }
        if !p.tags.is_empty() {
            row(ui, tr!("Tags"), |ui| weak(ui, p.tags.join(", ")));
        }
        if !p.versions.is_empty() {
            let made = created(p);
            if !made.is_empty() {
                row(ui, tr!("Created"), |ui| weak(ui, made));
            }
            row(ui, tr!("Rating"), |ui| {
                let votes = if p.votes >= MIN_VOTES { format!("{} ({})", rating_text(p), crate::i18n::fill(tr!("{n} votes"), &[("n", &p.votes)])) } else { rating_text(p) };
                weak(ui, votes);
                if let Some(url) = &p.rate {
                    ui.hyperlink_to(tr!("Rate on GitHub"), url);
                }
            });
        }
        for (label, link) in [(tr!("Source"), &p.source), (tr!("Homepage"), &p.homepage)] {
            if let Some(url) = link {
                row(ui, label, |ui| {
                    ui.hyperlink_to(url.trim_start_matches("https://"), url);
                });
            }
        }
    });
}

fn list_row(ui: &mut Ui, w: &mut Workshop, p: &IndexPackage, version: &str, local: bool) {
    let pal = Palette::of(ui);
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width() - 12.0, 52.0), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &p.name));
    if response.hovered() {
        ui.painter().rect_filled(rect, theme::GROUP_RADIUS, pal.header);
    }
    let icon = Rect::from_min_size(rect.min + vec2(8.0, 8.0), vec2(36.0, 36.0));
    match w.index.as_ref().and_then(|i| i.find(&p.id)).and_then(|x| x.newest()).and_then(|v| v.icon.clone()).and_then(|u| w.picture(ui.ctx(), &u)) {
        Some(tex) => {
            egui::Image::new((tex.id(), icon.size())).corner_radius(theme::TILE_RADIUS).paint_at(ui, icon);
        }
        None => {
            ui.painter().rect_filled(icon, theme::TILE_RADIUS, pal.header);
            ui.painter().text(icon.center(), egui::Align2::CENTER_CENTER, theme::glyph(kind_icon(p.kind)), egui::FontId::proportional(16.0), pal.weak);
        }
    }
    let x = icon.right() + 12.0;
    ui.painter().text(egui::pos2(x, rect.top() + 9.0), egui::Align2::LEFT_TOP, &p.name, egui::FontId::proportional(14.0), pal.text);
    let mut sub = format!("{version} · {}", crate::i18n::tr_name(p.kind.label()));
    if local {
        sub.push_str(&format!(" · {}", tr!("Local")));
    }
    ui.painter().text(egui::pos2(x, rect.top() + 29.0), egui::Align2::LEFT_TOP, sub, egui::FontId::proportional(11.5), pal.weak);
    let action = Rect::from_min_max(egui::pos2(rect.right() - 160.0, rect.top() + 10.0), rect.max - vec2(8.0, 10.0));
    let clicked = if local { false } else { action_ui(ui, w, p, action) };
    if response.clicked() && !clicked {
        w.page = Some(p.id.clone());
        w.preview = 0;
    }
}

fn installed_ui(ui: &mut Ui, w: &mut Workshop, body: f32) {
    if let Some(e) = &w.store_error {
        let e = e.clone();
        empty(ui, body, &e, false, w);
        return;
    }
    let entries: Vec<massif_packages::Entry> = w.store.as_ref().map(|s| s.entries().cloned().collect()).unwrap_or_default();
    if entries.is_empty() {
        empty(ui, body, tr!("Nothing installed yet. What you install is used from the tools: brushes in the brushes panel, trees and materials in the Packs panel, composite nodes in the Node Library."), false, w);
        return;
    }
    let shown: Vec<(IndexPackage, bool)> = entries.iter().map(|e| (w.index.as_ref().and_then(|i| i.find(&e.manifest.id)).cloned().unwrap_or_else(|| index_like(e)), e.is_local())).collect();
    grid(ui, w, &shown, "extensions installed", body);
}

fn updates_ui(ui: &mut Ui, w: &mut Workshop, body: f32) {
    let pal = Palette::of(ui);
    let (Some(store), Some(index)) = (&w.store, &w.index) else {
        empty(ui, body, tr!("Everything is up to date."), false, w);
        return;
    };
    let ups: Vec<(IndexPackage, String, String)> = store.updates(index, &massif_packages::running()).into_iter().filter_map(|(e, v)| Some((index.find(&e.manifest.id)?.clone(), e.record.version.clone(), v.version.clone()))).collect();
    if ups.is_empty() {
        empty(ui, body, tr!("Everything is up to date."), false, w);
        return;
    }
    ui.horizontal(|ui| {
        ui.label(RichText::new(crate::i18n::fill(tr!("{n} updates"), &[("n", &ups.len())])).size(13.0).color(pal.weak));
    });
    ui.add_space(6.0);
    egui::ScrollArea::vertical().id_salt("extensions updates").max_height(body - 30.0).show(ui, |ui| {
        for (p, from, to) in &ups {
            list_row(ui, w, p, &format!("{from} → {to}"), false);
        }
    });
}

/// Ask before installing code or removing a package.
fn confirm_ui(ui: &mut Ui, w: &mut Workshop, c: Confirm) -> bool {
    let pal = Palette::of(ui);
    let mut keep = Some(c);
    match keep.as_ref().expect("asked") {
        Confirm::Install(id, plan) => {
            let name = plan.steps.last().map_or_else(|| id.to_string(), |(_, v)| v.name.clone());
            ui.label(RichText::new(crate::i18n::fill(tr!("Install {name}?"), &[("name", &name)])).size(17.0).medium());
            ui.add_space(8.0);
            ui.label(RichText::new(tr!("It holds code that will be allowed to:")).color(pal.weak));
            ui.add_space(4.0);
            for perm in plan.permissions() {
                ui.label(format!("•  {}", crate::i18n::tr_name(perm.describe())));
            }
            ui.add_space(6.0);
            ui.label(RichText::new(tr!("It never reaches the network, other programs or your other files.")).size(12.0).color(pal.weak));
        }
        Confirm::Remove(id) => {
            let name = w.store.as_ref().and_then(|s| s.get(id)).map_or_else(|| id.to_string(), |e| e.manifest.name.clone());
            ui.label(RichText::new(crate::i18n::fill(tr!("Remove {name}?"), &[("name", &name)])).size(17.0).medium());
            ui.add_space(8.0);
            ui.label(RichText::new(tr!("Maps that use it keep what they hold.")).color(pal.weak));
        }
    }
    ui.add_space(16.0);
    ui.horizontal(|ui| {
        let yes = match keep.as_ref().expect("asked") {
            Confirm::Install(..) => tr!("Install"),
            Confirm::Remove(_) => tr!("Remove"),
        };
        if ui.add(theme::primary_button(ui, yes)).clicked() {
            match keep.take().expect("asked") {
                Confirm::Install(id, plan) => w.install(id, plan),
                Confirm::Remove(id) => {
                    w.remove(&id);
                    w.page = None;
                }
            }
        }
        if ui.add(egui::Button::new(tr!("Cancel")).truncate()).clicked() {
            keep = None;
        }
    });
    w.confirm = keep;
    false
}

/// Every permission, for the language files.
#[allow(dead_code)]
const PERMISSIONS: [Permission; 7] = [Permission::MapRead, Permission::MapWrite, Permission::TerrainNodes, Permission::WorldTools, Permission::ExportHooks, Permission::FilesPick, Permission::FilesSaves];
